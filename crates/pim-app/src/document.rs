//! PIM EDN documents in the runtime (docs/plans/edn-native-pim, phase P2):
//! [`instantiate`] a `:definition` document into a fresh private in-memory
//! store, through the existing `_config` and app-dispatch machinery.
//!
//! Shared by the CLI and the bindings; `pim-document` stays free of
//! `pim-app` (it only compiles a document into a plan).
//!
//! **Admission order** (ADR 0014):
//!
//! 1. In a fresh private `Store<MemoryJournal>`, under the built-in
//!    `_config` spec: [`config::import_spec`] with the resolved app's exact
//!    bytes, then [`config::bind`] the namespace.
//! 2. Switch the store's spec to the bound app spec (`set_appspec`), as
//!    resolved by [`config::resolve`] from the `_config` just written.
//! 3. Stamp every planned create with [`config::stamp_props`], then
//!    `predict_create_ids` and **immediately** one `Store::apply` of the
//!    whole namespace plan.
//! 4. Publish the store only on success. On any error it is dropped.
//!
//! **Errors** (C9.5, §D): when step 3 fails, the plan is replayed mutation
//! by mutation on a scratch clone of the (unchanged) private store to find
//! the first failing declaration; the result is one diagnostic with the
//! core code (`appspec_violation` with its `rule`, or `conflict`), that
//! declaration's span and alias.
//!
//! **Repeat-load behaviour** (C5.4): every [`instantiate`] creates a new,
//! independent instance in a new store, never merged with an earlier one.
//! With the default replica (a fresh `pim-doc-<uuid-v4>` per call, C4.7)
//! two loads of the same document have different ids; with the same
//! injected replica they have equal ids (C4.8). Loading into a destination
//! slot that already holds an instance ([`instantiate_into`]) is refused
//! with `destination_not_empty`, and the destination is left unchanged.
//!
//! **Dispatch**: an [`Instance`] runs the app's existing verbs, commands
//! and builtins only through [`Instance::dispatch`], pinned to its own
//! namespace and app hash; a call that swaps the store or changes the
//! pinning is rolled back and refused.
//!
//! **Aliases** (C4.2, C4.3): node aliases are `pim-alias:<alias>` labels
//! and edge aliases the `pim-alias` edge prop, both in the journal. The
//! alias map ([`AliasMap`]) is always derived from the store, never taken
//! from the plan. Node and edge aliases share one space; non-string edge
//! carriers are reported as `invalid_alias` ([`AliasMap::diagnostics`]).
//!
//! **Instance documents** (P3): [`export_instance`] / [`resume`] write and
//! read the verbatim `:instance` journal export (C11.1, C11.3);
//! [`export_definition`] projects a reusable `:definition`; [`update`]
//! applies an alias-keyed additive diff (C8.2); [`file`] runs operations on
//! an instance file under the C10.1 lock with an atomic replace; and
//! [`surface`] maps document errors onto the shared envelope codes (§D).
//!
//! **Process runs** (P6): `run_start`, `run_ready`, `run_show`,
//! `run_claim`, `run_complete` and `run_fail` run the `process` app's
//! `process` builtin through the same pinned dispatch (activation, never
//! dependency readiness; see [`crate::process`]).
//!
//! **Frozen instances** (P4): [`frozen`] restores an instance verbatim into
//! a persistent LadybugDB store (C11.2–C11.5), which then becomes its
//! authority (C7.5), and runs each operation on it as one serialized
//! command under the store's exclusive lock (C10.5).

use std::collections::BTreeMap;
use std::fmt;
use std::path::PathBuf;

use pim_core::{EdgeId, Error, Journal, MemoryJournal, Namespace, NodeId, ReplicaId, Store};
use pim_document::profile::{ALIAS_LABEL_PREFIX, EDGE_ALIAS_PROP};
use pim_document::{Plan, PlanStep, StepKind};
use serde_json::Value;

pub use pim_document::{
    AppCatalog, Code, Compiled, DefinitionRecord, Diagnostic, EditOp, EditOutcome, ResolvedApp,
    Span,
};

pub mod appdef;
pub mod file;
#[cfg(feature = "ladybug")]
pub mod frozen;
/// Frozen instances need the LadybugDB engine: without the `ladybug`
/// feature every operation is `unsupported`.
#[cfg(not(feature = "ladybug"))]
#[path = "document/frozen_off.rs"]
pub mod frozen;
mod ops;
mod persist;
mod process;
pub mod surface;
mod update;

pub use ops::{SetRequest, Summary};
pub use persist::{
    ResumeOptions, Validated, export_definition, export_instance, resume, resume_checked, validate,
};
pub use process::CompleteRequest;
pub use update::{UpdateReport, update};

use crate::config;
use crate::context::Context;
use crate::store::{Opened, StoreLocator};

/// Prefix of a default writer-session replica id (C4.7).
pub const REPLICA_PREFIX: &str = "pim-doc-";

/// A random RFC 9562 version-4 uuid (lowercase, hyphenated), from OS
/// randomness.
pub fn new_uuid_v4() -> Result<String, DocumentError> {
    let mut b = [0u8; 16];
    getrandom::fill(&mut b)
        .map_err(|e| DocumentError::Core(Error::Internal(format!("uuid: {e}"))))?;
    // RFC 9562 version 4, variant 10.
    b[6] = (b[6] & 0x0f) | 0x40;
    b[8] = (b[8] & 0x3f) | 0x80;
    let h: String = b.iter().map(|x| format!("{x:02x}")).collect();
    Ok(format!(
        "{}-{}-{}-{}-{}",
        &h[0..8],
        &h[8..12],
        &h[12..16],
        &h[16..20],
        &h[20..32]
    ))
}

/// A fresh writer-session replica id, `pim-doc-<uuid-v4>` (C4.7), from OS
/// randomness.
pub fn new_replica_id() -> Result<String, DocumentError> {
    Ok(format!("{REPLICA_PREFIX}{}", new_uuid_v4()?))
}

/// The document to instantiate: source bytes (compiled against the
/// catalog) or an already compiled definition (its own resolved app is
/// used; the catalog is not consulted again).
#[derive(Clone, Copy, Debug)]
pub enum DocumentInput<'a> {
    /// Document bytes.
    Bytes(&'a [u8]),
    /// A compiled `:definition`.
    Compiled(&'a Compiled),
}

impl<'a> From<&'a [u8]> for DocumentInput<'a> {
    fn from(b: &'a [u8]) -> Self {
        DocumentInput::Bytes(b)
    }
}

impl<'a> From<&'a Vec<u8>> for DocumentInput<'a> {
    fn from(b: &'a Vec<u8>) -> Self {
        DocumentInput::Bytes(b)
    }
}

impl<'a> From<&'a str> for DocumentInput<'a> {
    fn from(s: &'a str) -> Self {
        DocumentInput::Bytes(s.as_bytes())
    }
}

impl<'a> From<&'a Compiled> for DocumentInput<'a> {
    fn from(c: &'a Compiled) -> Self {
        DocumentInput::Compiled(c)
    }
}

/// Options for [`instantiate`].
#[derive(Clone, Debug)]
pub struct InstantiateOptions {
    /// Actor written as `by` on every mutation (`_config` and user).
    pub actor: String,
    /// Writer-session replica id. `None`: a fresh [`new_replica_id`].
    /// Inject one only for reproducible ids (tests, C4.8).
    pub replica: Option<String>,
    /// Working directory the instance's app dispatch sees (relative
    /// paths). `None`: `.`. Nothing is read from it during instantiation.
    /// An instance's locator has the default gate-command policy, so it
    /// never spawns a gate command.
    pub cwd: Option<PathBuf>,
    /// Instance id written to the instance header. `None`: a fresh
    /// [`new_uuid_v4`]. Inject one only for reproducible exports (tests).
    pub instance_id: Option<String>,
    /// Source name of the definition (for example its file name), recorded
    /// in the instance header's `:definition :source`.
    pub source: Option<String>,
}

impl InstantiateOptions {
    /// Options for `actor` with a default replica.
    pub fn new(actor: impl Into<String>) -> InstantiateOptions {
        InstantiateOptions {
            actor: actor.into(),
            replica: None,
            cwd: None,
            instance_id: None,
            source: None,
        }
    }

    /// With an injected replica id.
    pub fn with_replica(mut self, replica: impl Into<String>) -> InstantiateOptions {
        self.replica = Some(replica.into());
        self
    }

    /// With an injected instance id.
    pub fn with_instance_id(mut self, id: impl Into<String>) -> InstantiateOptions {
        self.instance_id = Some(id.into());
        self
    }

    /// With a definition source name.
    pub fn with_source(mut self, source: impl Into<String>) -> InstantiateOptions {
        self.source = Some(source.into());
        self
    }
}

/// Why a document operation failed.
#[derive(Debug)]
pub enum DocumentError {
    /// Document diagnostics (§D), sorted; never empty.
    Diagnostics(Vec<Diagnostic>),
    /// The operation is not available in this version (maps to the
    /// `unsupported` envelope code).
    Unsupported(String),
    /// Any other failure, passed through from the runtime.
    Core(Error),
}

impl DocumentError {
    /// The primary code: the first diagnostic's, else the runtime code.
    pub fn code(&self) -> &'static str {
        match self {
            DocumentError::Diagnostics(d) => d.first().map_or("invalid_args", |d| d.code.as_str()),
            DocumentError::Unsupported(_) => "unsupported",
            DocumentError::Core(e) => e.code(),
        }
    }

    /// The diagnostics, if any.
    pub fn diagnostics(&self) -> &[Diagnostic] {
        match self {
            DocumentError::Diagnostics(d) => d,
            _ => &[],
        }
    }

    fn one(d: Diagnostic) -> DocumentError {
        DocumentError::Diagnostics(vec![d])
    }
}

impl fmt::Display for DocumentError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            DocumentError::Diagnostics(ds) => {
                for (i, d) in ds.iter().enumerate() {
                    if i > 0 {
                        f.write_str("\n")?;
                    }
                    write!(f, "{d}")?;
                }
                Ok(())
            }
            DocumentError::Unsupported(m) => write!(f, "unsupported: {m}"),
            DocumentError::Core(e) => write!(f, "{e}"),
        }
    }
}

impl std::error::Error for DocumentError {}

impl From<Error> for DocumentError {
    fn from(e: Error) -> Self {
        DocumentError::Core(e)
    }
}

impl From<Vec<Diagnostic>> for DocumentError {
    fn from(d: Vec<Diagnostic>) -> Self {
        DocumentError::Diagnostics(d)
    }
}

/// What an instantiation produced, besides the store.
#[derive(Clone, Debug)]
pub struct Loaded {
    /// The user namespace.
    pub namespace: String,
    /// The bound app (name, version, hash, exact bytes).
    pub app: ResolvedApp,
    /// Header `:id` of the definition, if any.
    pub definition_id: Option<String>,
    /// Semantic hash of the definition (ADR 0015).
    pub semantic_hash: String,
    /// sha256 of the definition's source bytes.
    pub source_hash: String,
    /// The writer-session replica id used.
    pub replica: String,
    /// The actor used.
    pub actor: String,
    /// Ids of the created user nodes, in plan (alias) order, as reported
    /// by `Store::apply` (for a resumed instance: every user-namespace
    /// create, in stamp order).
    pub created: Vec<NodeId>,
    /// Instance id (header `:id`), stable across resumes.
    pub instance_id: String,
    /// Definition source name, if known.
    pub source: Option<String>,
}

impl Loaded {
    /// The header `:definition` record.
    pub fn definition(&self) -> DefinitionRecord {
        DefinitionRecord {
            id: self.definition_id.clone(),
            semantic_sha256: self.semantic_hash.clone(),
            source_sha256: self.source_hash.clone(),
            source: self.source.clone(),
        }
    }
}

/// An instantiated document: a private in-memory store with its `_config`
/// closure and the namespace plan applied.
///
/// App dispatch (verbs, `[[commands]]`, builtins) runs only through
/// [`Instance::dispatch`] and its wrappers, which hand the closure a
/// [`Context`] over this store **pinned** to the instance: its namespace,
/// its bound app by exact hash (`name@hash`, so a rebinding is refused by
/// `config::resolve`), the actor, and never `raw`. The pinning is rebuilt
/// at every entry, so nothing a closure does to the `Context` survives the
/// call.
pub struct Instance {
    loaded: Loaded,
    store: Store<MemoryJournal>,
    cwd: PathBuf,
}

impl fmt::Debug for Instance {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Instance")
            .field("loaded", &self.loaded)
            .finish_non_exhaustive()
    }
}

/// Every iota of `old` is still in `new`, in order (the journal only grew).
fn extends(old: &MemoryJournal, new: &MemoryJournal) -> bool {
    let Ok(namespaces) = old.namespaces() else {
        return false;
    };
    namespaces
        .iter()
        .all(|ns| match (old.replay(ns), new.replay(ns)) {
            (Ok(a), Ok(b)) => b.len() >= a.len() && b[..a.len()] == a[..],
            _ => false,
        })
}

impl Instance {
    /// Instantiation metadata.
    pub fn loaded(&self) -> &Loaded {
        &self.loaded
    }

    /// The user namespace name.
    pub fn namespace(&self) -> &str {
        &self.loaded.namespace
    }

    /// The user namespace.
    pub fn ns(&self) -> Namespace {
        Namespace::new(self.loaded.namespace.as_str())
    }

    /// The bound app.
    pub fn app(&self) -> &ResolvedApp {
        &self.loaded.app
    }

    /// Semantic hash of the definition.
    pub fn semantic_hash(&self) -> &str {
        &self.loaded.semantic_hash
    }

    /// Source hash of the definition.
    pub fn source_hash(&self) -> &str {
        &self.loaded.source_hash
    }

    /// The writer-session replica id.
    pub fn replica(&self) -> &str {
        &self.loaded.replica
    }

    /// The instance id.
    pub fn instance_id(&self) -> &str {
        &self.loaded.instance_id
    }

    /// The current revision (C10.2) of the journal.
    pub fn frontier(&self) -> String {
        persist::frontier_of(&self.store)
    }

    /// The store (read-only).
    pub fn store(&self) -> &Store<MemoryJournal> {
        &self.store
    }

    /// Give up the instance: its store and metadata.
    pub fn into_parts(self) -> (Store<MemoryJournal>, Loaded) {
        (self.store, self.loaded)
    }

    /// The pinned locator for one dispatch.
    fn locator(&self, actor: &str) -> StoreLocator {
        StoreLocator {
            namespace: Some(self.loaded.namespace.clone()),
            app: Some(format!("{}@{}", self.loaded.app.name, self.loaded.app.hash)),
            actor: Some(actor.to_string()),
            ..StoreLocator::default()
        }
    }

    /// Run `f` against the existing app dispatch over this instance, as the
    /// instance's actor. See [`Instance::dispatch_as`].
    pub fn dispatch<T>(
        &mut self,
        f: impl FnOnce(&mut Context) -> pim_core::Result<T>,
    ) -> Result<T, DocumentError> {
        let actor = self.loaded.actor.clone();
        self.dispatch_as(&actor, f)
    }

    /// Run `f` with a [`Context`] over this instance pinned to its
    /// namespace, app (exact hash) and `actor` (C8.1: the same entry points
    /// as an opened LadybugDB store, e.g. `node::run_in`,
    /// `appcmd::run_command`, `builtins::run_builtin`).
    ///
    /// If, when `f` returns, the context no longer holds this instance's
    /// memory store (the handle was replaced, or the journal no longer
    /// extends the one it started from) or its locator was changed
    /// (namespace, app, `raw`, store), the whole call is **rolled back** to
    /// the journal as it was before the call and refused with
    /// `invalid_args`, whatever `f` returned. Otherwise `f`'s result is
    /// returned. `f` runs as one complete command ([`Context::transact`]):
    /// when it fails, none of its writes stand; when it succeeds, all of
    /// them are committed together. Rollback keeps a copy of the journal
    /// for the duration of the call.
    pub fn dispatch_as<T>(
        &mut self,
        actor: &str,
        f: impl FnOnce(&mut Context) -> pim_core::Result<T>,
    ) -> Result<T, DocumentError> {
        let replica = self.store.clock().replica().clone();
        let backup = self.store.journal().clone();
        let pinned = self.locator(actor);
        let store = std::mem::replace(
            &mut self.store,
            Store::new(MemoryJournal::new(), replica.clone()),
        );
        let mut cx = match Context::in_memory(store, &pinned, &self.cwd) {
            Ok(cx) => cx,
            Err(e) => {
                // Folding `_config` failed before `f` ran; nothing was
                // written, but the store moved into the failed call.
                self.store = Store::open(backup, replica)?;
                return Err(e.into());
            }
        };
        let out = cx.transact(f);
        let l = &cx.locator;
        let pinned_ok = l.namespace == pinned.namespace
            && l.app == pinned.app
            && l.store.is_none()
            && !l.raw
            && !cx.raw;
        match cx.handle.opened {
            Opened::Memory(s)
                if pinned_ok
                    && s.clock().replica() == &replica
                    && extends(&backup, s.journal()) =>
            {
                self.store = s;
                Ok(out?)
            }
            _ => {
                self.store = Store::open(backup, replica)?;
                Err(Error::InvalidArgs(
                    "an instance dispatch must not replace the instance store or change its \
                     namespace, app, raw mode or store locator; the call was rolled back"
                        .into(),
                )
                .into())
            }
        }
    }

    /// Run the bound app's command `name` (template or builtin row), as
    /// `appcmd::run_command` does for the CLI. `by` overrides the actor.
    pub fn run_command(
        &mut self,
        name: &str,
        args: &BTreeMap<String, String>,
        by: Option<&str>,
    ) -> Result<(Value, String), DocumentError> {
        self.dispatch(|cx| crate::appcmd::run_command(cx, name, args, by))
    }

    /// Run builtin `id` (it must be enabled by the bound app), as
    /// `builtins::run_builtin` does for the CLI.
    pub fn run_builtin(
        &mut self,
        id: &str,
        args: &BTreeMap<String, String>,
    ) -> Result<(Value, String), DocumentError> {
        self.dispatch(|cx| crate::builtins::run_builtin(cx, id, args))
    }

    /// The alias map, derived from the store (C4.3), with fallible reads:
    /// a storage read error is returned, never an empty map.
    pub fn try_aliases(&self) -> Result<AliasMap, DocumentError> {
        Ok(AliasMap::derive(&self.store, &self.ns())?)
    }

    /// The alias map, derived from the store (C4.3). An instance holds the
    /// in-memory reference store, whose reads cannot fail; a read error
    /// would be a bug and panics rather than yielding an empty map. Prefer
    /// [`Instance::try_aliases`] on any fallible path.
    pub fn aliases(&self) -> AliasMap {
        self.try_aliases()
            .expect("in-memory instance store reads are infallible")
    }

    /// The live node with `alias` (`ambiguous_alias` / `unresolved_reference`).
    pub fn node_id(&self, alias: &str) -> Result<NodeId, DocumentError> {
        self.try_aliases()?.node(alias)
    }

    /// The live edge with `alias`.
    pub fn edge_id(&self, alias: &str) -> Result<EdgeId, DocumentError> {
        self.try_aliases()?.edge(alias)
    }

    /// Ready node ids, through the bound app's enabled `readiness` builtin
    /// (the same dispatch as `pim ready`), in the builtin's order.
    pub fn ready(&mut self) -> Result<Vec<NodeId>, DocumentError> {
        let (v, _) = self.run_builtin("readiness", &BTreeMap::new())?;
        v["ready"]
            .as_array()
            .ok_or_else(|| Error::Internal("readiness: no `ready` array".into()))?
            .iter()
            .map(|n| {
                n["id"]
                    .as_str()
                    .ok_or_else(|| Error::Internal("readiness: entry without id".into()))
                    .and_then(NodeId::parse)
            })
            .collect::<Result<Vec<_>, Error>>()
            .map_err(DocumentError::Core)
    }

    /// Ready nodes as sorted aliases (nodes without a unique alias are
    /// shown by full id).
    pub fn ready_aliases(&mut self) -> Result<Vec<String>, DocumentError> {
        let ids = self.ready()?;
        let map = self.try_aliases()?;
        let mut out: Vec<String> = ids
            .iter()
            .map(|id| map.alias_of(id).unwrap_or_else(|| id.to_hex()))
            .collect();
        out.sort();
        Ok(out)
    }
}

/// One edge alias entry.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AliasedEdge {
    /// The edge id.
    pub id: EdgeId,
    /// Its source node.
    pub from: NodeId,
    /// Its destination node.
    pub to: NodeId,
}

/// An edge whose reserved `pim-alias` prop is not a string: a malformed
/// alias carrier. It carries no alias and is reported, never ignored.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MalformedCarrier {
    /// The edge.
    pub edge: AliasedEdge,
    /// The offending value.
    pub value: Value,
}

/// The derived alias→id map of one namespace (C4.3): live (non-tombstoned)
/// nodes' `pim-alias:` labels and live edges' `pim-alias` prop.
///
/// Node and edge aliases share **one alias space** (ADR 0014): an alias carried
/// by more than one live entity, of either kind, is ambiguous, and every
/// lookup of it (node or edge) is `ambiguous_alias`. Edges whose
/// `pim-alias` value is not a string are listed in `malformed` and
/// reported by [`AliasMap::diagnostics`] as `invalid_alias`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct AliasMap {
    /// Node alias → node ids (sorted).
    pub nodes: BTreeMap<String, Vec<NodeId>>,
    /// Edge alias → edges (sorted by edge id).
    pub edges: BTreeMap<String, Vec<AliasedEdge>>,
    /// Edges with a non-string `pim-alias` value (sorted by edge id).
    pub malformed: Vec<MalformedCarrier>,
}

impl AliasMap {
    /// Fold the carriers in `ns`.
    pub fn derive<R: pim_core::GraphRead + ?Sized>(
        store: &R,
        ns: &Namespace,
    ) -> pim_core::Result<AliasMap> {
        let mut map = AliasMap::default();
        for n in store.nodes_in(ns)?.into_iter().filter(|n| !n.tombstoned) {
            for l in &n.labels {
                if let Some(a) = l.strip_prefix(ALIAS_LABEL_PREFIX) {
                    map.nodes.entry(a.to_string()).or_default().push(n.id);
                }
            }
            for e in store.outgoing(&n.id)? {
                let edge = AliasedEdge {
                    id: e.id,
                    from: e.from,
                    to: e.to,
                };
                match e.props.get(EDGE_ALIAS_PROP) {
                    None => {}
                    Some(Value::String(a)) => map.edges.entry(a.clone()).or_default().push(edge),
                    Some(v) => map.malformed.push(MalformedCarrier {
                        edge,
                        value: v.clone(),
                    }),
                }
            }
        }
        for v in map.nodes.values_mut() {
            v.sort();
            v.dedup();
        }
        for v in map.edges.values_mut() {
            v.sort_by_key(|e| e.id);
            v.dedup();
        }
        map.malformed.sort_by_key(|m| m.edge.id);
        map.malformed.dedup();
        Ok(map)
    }

    /// (live nodes, live edges) carrying `alias`.
    fn counts(&self, alias: &str) -> (usize, usize) {
        (
            self.nodes.get(alias).map_or(0, Vec::len),
            self.edges.get(alias).map_or(0, Vec::len),
        )
    }

    /// The unique live entity with `alias`, which must be a node.
    pub fn node(&self, alias: &str) -> Result<NodeId, DocumentError> {
        match self.counts(alias) {
            (1, 0) => Ok(self.nodes[alias][0]),
            (n, e) => Err(self.lookup_error(alias, "node", n, e)),
        }
    }

    /// The unique live entity with `alias`, which must be an edge.
    pub fn edge(&self, alias: &str) -> Result<EdgeId, DocumentError> {
        match self.counts(alias) {
            (0, 1) => Ok(self.edges[alias][0].id),
            (n, e) => Err(self.lookup_error(alias, "edge", n, e)),
        }
    }

    fn lookup_error(&self, alias: &str, what: &str, n: usize, e: usize) -> DocumentError {
        let d = if n + e > 1 {
            ambiguous(alias, n, e)
        } else {
            let msg = if n + e == 1 {
                let article = if what.starts_with(['a', 'e', 'i', 'o', 'u']) {
                    "an"
                } else {
                    "a"
                };
                format!(
                    "alias `{alias}` names a live {}, not {article} {what}",
                    if n == 1 { "node" } else { "edge" }
                )
            } else {
                format!("no live {what} has alias `{alias}`")
            };
            Diagnostic::error(Code::UnresolvedReference, None, msg).with_alias(alias)
        };
        DocumentError::one(d)
    }

    /// The alias of node `id`, if it carries exactly one alias and no
    /// other live entity (node or edge) carries it.
    pub fn alias_of(&self, id: &NodeId) -> Option<String> {
        let mut found = self
            .nodes
            .iter()
            .filter(|(_, ids)| ids.contains(id))
            .map(|(a, _)| a);
        let a = found.next()?;
        (found.next().is_none() && self.counts(a) == (1, 0)).then(|| a.clone())
    }

    /// Aliases carried by more than one live entity (nodes and edges
    /// together), sorted by alias, as `ambiguous_alias` diagnostics.
    pub fn ambiguous(&self) -> Vec<Diagnostic> {
        let aliases: std::collections::BTreeSet<&String> =
            self.nodes.keys().chain(self.edges.keys()).collect();
        aliases
            .into_iter()
            .filter_map(|a| {
                let (n, e) = self.counts(a);
                (n + e > 1).then(|| ambiguous(a, n, e))
            })
            .collect()
    }

    /// Every carrier problem: [`AliasMap::ambiguous`], then one
    /// `invalid_alias` per malformed edge carrier (by edge id).
    pub fn diagnostics(&self) -> Vec<Diagnostic> {
        let mut out = self.ambiguous();
        out.extend(self.malformed.iter().map(|m| {
            Diagnostic::error(
                Code::InvalidAlias,
                None,
                format!(
                    "edge {} has a non-string `{EDGE_ALIAS_PROP}` value {}; it carries no alias",
                    m.edge.id.to_hex(),
                    m.value
                ),
            )
        }));
        out
    }
}

fn ambiguous(alias: &str, nodes: usize, edges: usize) -> Diagnostic {
    Diagnostic::error(
        Code::AmbiguousAlias,
        None,
        format!("alias `{alias}` is carried by {nodes} live node(s) and {edges} live edge(s)"),
    )
    .with_alias(alias)
}

fn compile<'a>(
    input: DocumentInput<'a>,
    catalog: &AppCatalog,
) -> Result<std::borrow::Cow<'a, Compiled>, DocumentError> {
    Ok(match input {
        DocumentInput::Compiled(c) => std::borrow::Cow::Borrowed(c),
        DocumentInput::Bytes(b) => {
            std::borrow::Cow::Owned(pim_document::compile_definition(b, catalog)?)
        }
    })
}

/// Instantiate a `:definition` document into a **new** private in-memory
/// store (C5.2). Any other role is `role_mismatch` (C5.3). On error nothing
/// is published.
pub fn instantiate<'a>(
    input: impl Into<DocumentInput<'a>>,
    catalog: &AppCatalog,
    opts: &InstantiateOptions,
) -> Result<Instance, DocumentError> {
    let compiled = compile(input.into(), catalog)?;
    let (store, loaded) = admit(&compiled, opts)?;
    Ok(Instance {
        loaded,
        store,
        cwd: cwd_of(opts),
    })
}

/// Instantiate into a destination slot (C5.4). An occupied slot (one
/// already holding an instance; an instance is never empty, it always has
/// its `_config` closure) is refused with `destination_not_empty` and left
/// untouched. An empty slot receives a new instance exactly as from
/// [`instantiate`]; on error it stays empty.
///
/// The destination is a slot rather than a caller-built `Store`, so the
/// instance store's configuration (merge policy, blocking edge types,
/// triggers, spec) is always the one admission chose: a caller-configured
/// store could neither be inspected for registered triggers nor have its
/// configuration carried over, so it is not accepted.
pub fn instantiate_into<'a, 'd>(
    dest: &'d mut Option<Instance>,
    input: impl Into<DocumentInput<'a>>,
    catalog: &AppCatalog,
    opts: &InstantiateOptions,
) -> Result<&'d mut Instance, DocumentError> {
    if let Some(held) = dest {
        let n = held.store.journal().len();
        return Err(DocumentError::one(Diagnostic::error(
            Code::DestinationNotEmpty,
            None,
            format!(
                "instantiate needs an empty destination; it holds an instance of `{}` \
                 ({n} event(s)). A definition is never re-imported into an existing instance",
                held.loaded.namespace
            ),
        )));
    }
    Ok(dest.insert(instantiate(input, catalog, opts)?))
}

/// The lineage props of a binding node (ADR 0014;
/// optional props on the existing `_config` `binding` kind).
fn lineage_props(
    instance_id: &str,
    definition_id: Option<&str>,
    semantic_sha256: &str,
    source_sha256: &str,
    source: Option<&str>,
    semantic: &Value,
) -> pim_core::Props {
    use pim_document::instance as i;
    [
        (i::PROP_INSTANCE_ID, Value::from(instance_id)),
        (
            i::PROP_DEFINITION_ID,
            definition_id.map_or(Value::Null, Value::from),
        ),
        (i::PROP_SEMANTIC_SHA256, Value::from(semantic_sha256)),
        (i::PROP_SOURCE_SHA256, Value::from(source_sha256)),
        (i::PROP_SOURCE, source.map_or(Value::Null, Value::from)),
        (i::PROP_DEFINITION, semantic.clone()),
    ]
    .into_iter()
    .map(|(k, v)| (k.to_string(), v))
    .collect()
}

fn cwd_of(opts: &InstantiateOptions) -> PathBuf {
    opts.cwd.clone().unwrap_or_else(|| PathBuf::from("."))
}

/// Steps 1–4 of the admission order in a fresh private store.
fn admit(
    compiled: &Compiled,
    opts: &InstantiateOptions,
) -> Result<(Store<MemoryJournal>, Loaded), DocumentError> {
    let replica = match &opts.replica {
        Some(r) => r.clone(),
        None => new_replica_id()?,
    };
    let actor = opts.actor.as_str();
    let def = &compiled.definition;
    let app = &def.app;
    let mut store = Store::new(MemoryJournal::new(), ReplicaId::new(replica.as_str()));

    // (1) `_config` closure under the built-in config spec.
    store.set_appspec(Some(config::config_spec()));
    // An EDN-defined app (P5 Option A) records its EDN source hash as an
    // optional prop of the `appspec` node; the document is the TOML.
    let extra: pim_core::Props = app
        .source_sha256
        .iter()
        .map(|h| {
            (
                config::PROP_EDN_SOURCE_SHA256.to_string(),
                Value::from(h.as_str()),
            )
        })
        .collect();
    let imported =
        config::import_spec_with(&mut store, &app.text, Some(&app.name), extra, Some(actor))?;
    if imported.hash != app.hash {
        return Err(Error::Internal(format!(
            "app hash drift: catalog {} vs imported {}",
            app.hash, imported.hash
        ))
        .into());
    }
    let instance_id = match &opts.instance_id {
        Some(id) => id.clone(),
        None => new_uuid_v4()?,
    };
    // The instance's lineage lives in the journal, on its binding node
    // (digest-protected; the instance header is a view of it).
    let lineage = lineage_props(
        &instance_id,
        def.id.as_deref(),
        &compiled.semantic_hash,
        &compiled.source_hash,
        opts.source.as_deref(),
        &compiled.semantic,
    );
    config::bind_with(
        &mut store,
        &def.namespace,
        imported.node,
        lineage,
        Some(actor),
    )?;

    // (2) The bound spec, resolved from the `_config` just written.
    store.set_appspec(None);
    let view = config::fold(&store)?;
    let locator = StoreLocator {
        namespace: Some(def.namespace.clone()),
        ..StoreLocator::default()
    };
    let resolved = config::resolve(&view, &locator, None)?;
    store.set_appspec(resolved.spec.clone());

    // (3) Stamp, predict, apply — back to back.
    let mut plan: Plan = compiled.plan(actor);
    for c in &mut plan.creates {
        config::stamp_props(&mut c.props, &resolved);
    }
    let ns = plan.ns();
    let ids = store.predict_create_ids(&ns, &plan.create_mutations())?;
    let muts = plan
        .mutations(&ids)
        .map_err(|e| Error::Internal(e.to_string()))?;
    let report = match store.apply(&ns, muts.clone()) {
        Ok(r) => r,
        Err(e) => return Err(locate(&store, &plan, muts, e)),
    };
    if report.created != ids {
        return Err(Error::Internal("applied ids differ from predicted ids".into()).into());
    }

    // (4) Publish.
    let loaded = Loaded {
        namespace: def.namespace.clone(),
        app: app.clone(),
        definition_id: def.id.clone(),
        semantic_hash: compiled.semantic_hash.clone(),
        source_hash: compiled.source_hash.clone(),
        replica,
        actor: actor.to_string(),
        created: report.created,
        instance_id,
        source: opts.source.clone(),
    };
    Ok((store, loaded))
}

/// C9.5: replay `muts` one by one on a scratch clone of `store` (unchanged
/// by the failed batch, K-2) and report the first failing declaration.
fn locate(
    store: &Store<MemoryJournal>,
    plan: &Plan,
    muts: Vec<pim_core::Mutation>,
    batch_err: Error,
) -> DocumentError {
    let scratch = Store::open(store.journal().clone(), store.clock().replica().clone());
    let mut scratch = match scratch {
        Ok(s) => s,
        Err(_) => return passthrough(batch_err, None),
    };
    scratch.set_appspec(store.appspec().cloned());
    let ns = plan.ns();
    for (step, m) in plan.steps().into_iter().zip(muts) {
        if let Err(e) = scratch.apply(&ns, vec![m]) {
            return passthrough(e, Some(&step));
        }
    }
    passthrough(batch_err, None)
}

/// Map a core error to the §D passthrough diagnostic at `step`.
fn passthrough(e: Error, step: Option<&PlanStep>) -> DocumentError {
    let (code, rule, message) = match e {
        Error::AppSpecViolation { rule, message } => (Code::AppspecViolation, Some(rule), message),
        Error::Conflict(message) => (Code::Conflict, None, message),
        other => return DocumentError::Core(other),
    };
    let Some(step) = step else {
        let mut d = Diagnostic::error(code, None, message);
        d.rule = rule;
        return DocumentError::one(d);
    };
    let what = match step.kind {
        StepKind::Create => format!("create {}", step.detail),
        StepKind::LabelAdd => format!("label {:?}", step.detail),
        StepKind::EdgeAdd => format!("edge {}", step.detail),
        StepKind::RefAdd => format!("ref {}", step.detail),
    };
    let mut d = Diagnostic::at(
        code,
        step.span,
        format!("{message} (declaration `{}`, {what})", step.alias),
    )
    .with_alias(step.alias.clone());
    d.rule = rule;
    DocumentError::one(d)
}
