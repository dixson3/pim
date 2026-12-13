//! `pim graph mount` / `pim graph mounts`: load a pinned `:definition`
//! document into a populated store, additively and idempotently
//! (ADR 0015).
//!
//! Author: James Dixson (`dixson3`). License: MIT.
//!
//! A **mount** places one compiled definition into its declared namespace
//! of the open store under a mount name `NAME`:
//!
//! * **Content identity.** [`pim_document::mount_digest`]: the semantic
//!   hash (ADR 0015) of the definition with its app pinned to the resolved app
//!   hash. It does not depend on `NAME`.
//! * **Collision-safe aliases.** Every node and edge alias `A` becomes
//!   `NAME#A`. `NAME` is a declaration alias and declaration aliases never
//!   contain `#`, so two mounts never share an alias and no document
//!   declaration can produce one.
//! * **Record.** Every mounted node carries the label
//!   `pim-mount:NAME@DIGEST`. The record is ordinary journal data, so graph
//!   export, import and replay preserve it.
//!
//! **Binding rules.** `NAME` names at most one digest and a digest is
//! mounted under at most one name per namespace. A request with the same
//! (name, digest) returns the existing mount and writes nothing. Without
//! `--as`, an already mounted digest is returned under its existing name;
//! otherwise the default name is `<id>.<digest[..12]>` (header `:id`, else
//! `mount`). Anything else is a conflicting binding, refused with
//! `mount_conflict` (envelope `conflict`) before any write:
//!
//! * `NAME` is bound to another digest;
//! * the digest is already mounted under another explicit `NAME`;
//! * an alias `NAME#…` is already carried by a live node or edge that is not
//!   part of this mount (including a damaged earlier mount);
//! * the namespace is bound to an app other than the one the definition
//!   resolves to, or is unbound and holds nodes stamped by another app.
//!
//! **Atomicity.** A mount is one command ([`Context::transact`]): the app
//! import and namespace binding (when the namespace is unbound) and every
//! node, label, edge and ref commit together or not at all.
//!
//! **Reserved record.** Only a mount writes `pim-mount:` labels and
//! `pim-alias:NAME#A` aliases: every other validated verb and app command
//! refuses to add or remove them (`reserved_label`, envelope
//! `invalid_args`). Raw writes are outside the guarantee.
//!
//! **Runs.** A mount only creates nodes and edges between them, through
//! [`crate::process::guarded_apply`]'s checks. It never changes an earlier mount, so a
//! run started from one revision keeps its pinned definition when another
//! revision is mounted.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use clap::Args;
// Trait methods of the LadybugDB sessions inside `with_store!`.
#[cfg(feature = "ladybug")]
use pim_core::CommandStore;
use pim_core::{Error, GraphRead, Namespace, NodeId, Result};
use pim_document::profile::{MOUNT_LABEL_PREFIX, is_alias};
use pim_document::{AppCatalog, Compiled, Definition, mounted_alias, parse_mount_label};
use serde::Deserialize;
use serde_json::{Value, json};

use crate::config::{self, ConfigView};
use crate::context::Context;
use crate::document::AliasMap;
use crate::store::{GlobalArgs, OpenMode, StoreLocator, with_store};

/// Message prefix (and document code) of a refused conflicting binding.
pub const MOUNT_CONFLICT: &str = "mount_conflict";

/// `pim graph mount` arguments.
#[derive(Debug, Clone, Args, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MountArgs {
    /// `:definition` document: an EDN file DSN (`file:plan.edn`) or a path.
    pub file: PathBuf,
    /// Mount name; aliases become `NAME#ALIAS`. Default: the existing name
    /// of an identical mount, else `<id>.<digest prefix>`.
    #[arg(long = "as", value_name = "NAME")]
    #[serde(default, rename = "as")]
    pub name: Option<String>,
    /// Acting actor.
    #[arg(long)]
    #[serde(default)]
    pub by: Option<String>,
}

/// `pim graph mounts` arguments.
#[derive(Debug, Clone, Default, Args, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MountsArgs {
    /// Only this namespace.
    #[arg(long = "in", value_name = "NAMESPACE")]
    #[serde(default, rename = "in")]
    pub namespace: Option<String>,
}

fn conflict(msg: impl Into<String>) -> Error {
    Error::Conflict(format!("{MOUNT_CONFLICT}: {}", msg.into()))
}

/// One mount found in a namespace.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct Found {
    /// Digests recorded under this name (one unless damaged).
    digests: Vec<String>,
    /// Live nodes carrying the mount label.
    nodes: Vec<NodeId>,
}

/// Every mount recorded in `ns`, by name.
fn scan<R: GraphRead + ?Sized>(store: &R, ns: &Namespace) -> Result<BTreeMap<String, Found>> {
    let mut out: BTreeMap<String, Found> = BTreeMap::new();
    for n in store.nodes_in(ns)?.into_iter().filter(|n| !n.tombstoned) {
        for l in &n.labels {
            if let Some((name, digest)) = parse_mount_label(l) {
                let f = out.entry(name.to_string()).or_default();
                if !f.digests.iter().any(|d| d == digest) {
                    f.digests.push(digest.to_string());
                }
                f.nodes.push(n.id);
            }
        }
    }
    for f in out.values_mut() {
        f.digests.sort();
        f.nodes.sort();
        f.nodes.dedup();
    }
    Ok(out)
}

fn file_path(file: &Path, cwd: &Path) -> Result<PathBuf> {
    match file.to_str().filter(|s| s.starts_with("file:")) {
        Some(dsn) => Ok(cwd.join(
            pim_document::parse_file_dsn(dsn).map_err(|e| Error::InvalidArgs(e.to_string()))?,
        )),
        None => Ok(cwd.join(file)),
    }
}

fn diagnostics(file: &Path, ds: &[pim_document::Diagnostic]) -> Error {
    let first = ds.first().map_or("invalid_args", |d| d.code.as_str());
    let text: Vec<String> = ds.iter().map(ToString::to_string).collect();
    Error::InvalidArgs(format!("{first}: {}: {}", file.display(), text.join("; ")))
}

/// The namespace a definition declares, read without resolving its app
/// (`None` when the document does not get that far; compilation then
/// reports why).
fn declared_namespace(bytes: &[u8]) -> Option<String> {
    let cst = pim_document::parse(bytes).ok()?;
    let env = pim_document::read_envelope(&cst).ok()?;
    let ns = env
        .body
        .iter()
        .find(|b| cst.head_symbol(**b) == Some("namespace"))?;
    cst.symbol(*cst.children(*ns).get(1)?).map(str::to_string)
}

/// The catalog a mount resolves its app against: the spec the namespace is
/// bound to (so an unpinned definition resolves to it), else the embedded
/// apps and every spec stored in `_config`.
fn catalog(view: &ConfigView, ns: Option<&str>) -> Result<AppCatalog> {
    let mut c = AppCatalog::new();
    let bound = ns
        .and_then(|ns| view.binding(ns))
        .and_then(|b| view.spec_by_node(&b.appspec));
    if let Some(s) = bound {
        c.add(s.toml.as_bytes())
            .map_err(|e| Error::Internal(format!("bound app {}: {e}", s.name)))?;
    }
    let skip = bound.map(|s| s.name.as_str());
    for d in AppCatalog::embedded().entries() {
        if Some(d.name.as_str()) != skip {
            c.add_document(d);
        }
    }
    let embedded = AppCatalog::embedded();
    for s in &view.specs {
        // A stored historical revision stays pin-only (ADR 0020).
        if embedded
            .entries()
            .iter()
            .any(|d| d.pinned_only && d.hash == s.hash)
        {
            continue;
        }
        if Some(s.name.as_str()) != skip
            && let Err(e) = c.add(s.toml.as_bytes())
        {
            return Err(Error::Internal(format!("stored app {}: {e}", s.name)));
        }
    }
    Ok(c)
}

fn default_name(def: &Definition, digest: &str) -> String {
    let base = def
        .id
        .as_deref()
        .filter(|id| is_alias(id) && id.len() <= 51)
        .unwrap_or("mount");
    format!("{base}.{}", &digest[..12])
}

/// Every alias the mount of `def` as `name` carries: (nodes, edges).
fn expected_aliases(def: &Definition, name: &str) -> (Vec<String>, Vec<String>) {
    (
        def.nodes
            .iter()
            .map(|n| mounted_alias(name, &n.alias))
            .collect(),
        def.edges
            .iter()
            .map(|e| mounted_alias(name, &e.alias))
            .collect(),
    )
}

/// An existing mount must still be exactly the planned one: every planned
/// alias is carried by exactly one live entity, each node by a node with
/// this mount's label, and the label is on no other node.
fn verify_existing(
    map: &AliasMap,
    def: &Definition,
    name: &str,
    found: &Found,
) -> Result<BTreeMap<String, NodeId>> {
    let damaged = |what: String| conflict(format!("mount `{name}` is damaged: {what}"));
    let (nodes, edges) = expected_aliases(def, name);
    let mut ids = BTreeMap::new();
    for (decl, alias) in def.nodes.iter().zip(&nodes) {
        let id = map.node(alias).map_err(|_| {
            damaged(format!(
                "node alias `{alias}` is not carried by one live node"
            ))
        })?;
        if found.nodes.binary_search(&id).is_err() {
            return Err(damaged(format!("node `{alias}` lacks the mount label")));
        }
        ids.insert(decl.alias.clone(), id);
    }
    for alias in &edges {
        map.edge(alias).map_err(|_| {
            damaged(format!(
                "edge alias `{alias}` is not carried by one live edge"
            ))
        })?;
    }
    if found.nodes.len() != nodes.len() {
        return Err(damaged(format!(
            "{} node(s) carry the mount label, the definition declares {}",
            found.nodes.len(),
            nodes.len()
        )));
    }
    Ok(ids)
}

fn mounted_prefix_taken(map: &AliasMap, name: &str) -> Option<String> {
    let prefix = mounted_alias(name, "");
    map.nodes
        .keys()
        .chain(map.edges.keys())
        .find(|a| a.starts_with(&prefix))
        .cloned()
}

/// Run `pim graph mount`.
pub fn run(args: &MountArgs, global: &GlobalArgs, cwd: &Path) -> Result<(Value, String)> {
    let mut cx = Context::open(global, cwd, OpenMode::Existing)?;
    run_in(args, &mut cx)
}

/// Run `pim graph mount` against an open [`Context`], as one command.
pub fn run_in(args: &MountArgs, cx: &mut Context) -> Result<(Value, String)> {
    cx.transact(|cx| mount(args, cx))
}

fn mount(args: &MountArgs, cx: &mut Context) -> Result<(Value, String)> {
    if cx.raw {
        return Err(Error::InvalidArgs(
            "graph mount writes validated data; --raw does not apply".into(),
        ));
    }
    if let Some(n) = &args.name
        && (!is_alias(n) || n.len() > 63)
    {
        return Err(Error::InvalidArgs(format!(
            "mount name {n:?} must match ^[A-Za-z][A-Za-z0-9_.-]{{0,62}}$"
        )));
    }
    let path = file_path(&args.file, &cx.cwd)?;
    let bytes = match pim_document::read_document_path(&path) {
        Ok(b) => b,
        Err(pim_document::envelope::PathError::Diagnostic(d)) => {
            return Err(diagnostics(&path, &[d]));
        }
        Err(pim_document::envelope::PathError::Io(e)) => return Err(Error::Io(e)),
    };
    cx.refresh()?;
    let view = cx.view.clone();
    let catalog = catalog(&view, declared_namespace(&bytes).as_deref())?;
    let compiled: Compiled =
        pim_document::compile_definition(&bytes, &catalog).map_err(|ds| diagnostics(&path, &ds))?;
    let def = &compiled.definition;
    config::validate_user_ns(&def.namespace)?;
    if let Some(n) = def.nodes.iter().find(|n| {
        n.labels
            .iter()
            .any(|l| l.label.starts_with(MOUNT_LABEL_PREFIX))
    }) {
        return Err(Error::InvalidArgs(format!(
            "reserved_property: node `{}` declares a label starting with `{MOUNT_LABEL_PREFIX}`, which only graph mount writes",
            n.alias
        )));
    }
    if def.nodes.is_empty() {
        return Err(Error::InvalidArgs(
            "a mounted definition must declare at least one node".into(),
        ));
    }
    let digest = pim_document::mount_digest(def);
    let ns = Namespace::new(def.namespace.as_str());

    // Read phase: nothing below writes until every check has passed.
    let (mounts, map, foreign) = with_store!(&cx.handle.opened, s => -> Result<_> {
        Ok((
            scan(s, &ns)?,
            AliasMap::derive(s, &ns)?,
            config::foreign_stamps(s, &def.namespace, &def.app.name)?,
        ))
    })?;
    let holder = |d: &str| {
        mounts
            .iter()
            .filter(|(_, f)| f.digests.iter().any(|x| x == d))
            .map(|(n, _)| n.clone())
            .collect::<Vec<_>>()
    };
    let name = match &args.name {
        Some(n) => {
            let others: Vec<String> = holder(&digest).into_iter().filter(|h| h != n).collect();
            if let Some(o) = others.first() {
                return Err(conflict(format!(
                    "definition {digest} is already mounted in namespace {} as `{o}`, not `{n}`",
                    def.namespace
                )));
            }
            n.clone()
        }
        None => match holder(&digest).as_slice() {
            [] => default_name(def, &digest),
            [one] => one.clone(),
            many => {
                return Err(conflict(format!(
                    "definition {digest} is mounted under several names ({})",
                    many.join(", ")
                )));
            }
        },
    };
    let binding = view
        .binding(&def.namespace)
        .map(|b| {
            view.spec_by_node(&b.appspec).cloned().ok_or_else(|| {
                Error::NotFound(format!(
                    "namespace {:?} is bound to an appspec that is not in the store",
                    def.namespace
                ))
            })
        })
        .transpose()?;
    if view.is_ambiguous(&def.namespace) {
        return Err(conflict(format!(
            "namespace {} has more than one active binding; rebind it first",
            def.namespace
        )));
    }
    match &binding {
        Some(s) if s.hash != def.app.hash => {
            return Err(conflict(format!(
                "namespace {} is bound to app {}@{}; the definition needs {}@{}",
                def.namespace,
                s.name,
                s.short_hash(),
                def.app.name,
                &def.app.hash[..12]
            )));
        }
        None if foreign > 0 => {
            return Err(conflict(format!(
                "namespace {} is unbound and holds {foreign} node(s) created under another app",
                def.namespace
            )));
        }
        _ => {}
    }

    if let Some(found) = mounts.get(&name) {
        if found.digests != [digest.clone()] {
            return Err(conflict(format!(
                "mount name `{name}` in namespace {} is bound to {}, not {digest}",
                def.namespace,
                found.digests.join(", ")
            )));
        }
        let ids = verify_existing(&map, def, &name, found)?;
        return Ok(outcome("existing", &compiled, &name, &digest, &ids, None));
    }
    if let Some(a) = mounted_prefix_taken(&map, &name) {
        return Err(conflict(format!(
            "alias `{a}` in namespace {} already uses the mount prefix of `{name}`",
            def.namespace
        )));
    }

    // Write phase.
    let by = cx.actor_of(args.by.as_deref());
    let mut bound_now = false;
    if binding.is_none() {
        cx.enter_config()?;
        let extra: pim_core::Props = def
            .app
            .source_sha256
            .iter()
            .map(|h| {
                (
                    config::PROP_EDN_SOURCE_SHA256.to_string(),
                    Value::from(h.as_str()),
                )
            })
            .collect();
        with_store!(&mut cx.handle.opened, s => -> Result<()> {
            let imported = config::import_spec_with(s, &def.app.text, Some(&def.app.name), extra, Some(&by))?;
            if imported.hash != def.app.hash {
                return Err(Error::Internal(format!(
                    "app hash drift: catalog {} vs imported {}",
                    def.app.hash, imported.hash
                )));
            }
            config::create_namespace(s, &def.namespace, Some(&by))?;
            config::bind(s, &def.namespace, imported.node, Some(&by))?;
            Ok(())
        })?;
        bound_now = true;
    }
    cx.refresh()?;
    cx.handle.opened.set_spec(None);
    let locator = StoreLocator {
        namespace: Some(def.namespace.clone()),
        app: None,
        ..cx.locator.clone()
    };
    let resolved = config::resolve(&cx.view, &locator, cx.handle.local.as_ref())?;
    if resolved.binding.as_ref().map(|b| b.hash.as_str()) != Some(def.app.hash.as_str()) {
        return Err(Error::Internal(
            "namespace binding differs from the resolved app".into(),
        ));
    }
    cx.handle.opened.set_spec(resolved.spec.clone());
    let mut plan = pim_document::mount_plan(def, &name, &digest, &by);
    for c in &mut plan.creates {
        config::stamp_props(&mut c.props, &resolved);
    }
    let ids = with_store!(&mut cx.handle.opened, s => -> Result<Vec<NodeId>> {
        let ids = s.predict_create_ids(&ns, &plan.create_mutations())?;
        let muts = plan.mutations(&ids).map_err(|e| Error::Internal(e.to_string()))?;
        let report = crate::process::guarded_apply_mount(s, &ns, muts)?;
        if report.created != ids {
            return Err(Error::Internal("applied ids differ from predicted ids".into()));
        }
        Ok(ids)
    })?;
    let ids: BTreeMap<String, NodeId> =
        def.nodes.iter().map(|n| n.alias.clone()).zip(ids).collect();
    Ok(outcome(
        "mounted",
        &compiled,
        &name,
        &digest,
        &ids,
        Some(bound_now),
    ))
}

fn outcome(
    status: &str,
    compiled: &Compiled,
    name: &str,
    digest: &str,
    ids: &BTreeMap<String, NodeId>,
    bound_now: Option<bool>,
) -> (Value, String) {
    let def = &compiled.definition;
    let nodes: Vec<Value> = def
        .nodes
        .iter()
        .map(|n| {
            json!({
                "alias": n.alias,
                "mounted_alias": mounted_alias(name, &n.alias),
                "kind": n.kind,
                "id": ids.get(&n.alias).map(NodeId::to_hex),
            })
        })
        .collect();
    let mut v = json!({
        "status": status,
        "namespace": def.namespace,
        "name": name,
        "prefix": mounted_alias(name, ""),
        "sha256": digest,
        "semantic_sha256": compiled.semantic_hash,
        "source_sha256": compiled.source_hash,
        "definition_id": def.id,
        "app": def.app.name,
        "app_hash": def.app.hash,
        "nodes": nodes,
        "edge_count": def.edges.len(),
    });
    if let Some(b) = bound_now {
        v["bound"] = json!(b);
    }
    let human = format!(
        "{status} {} as {name} in {} ({} nodes, {} edges, sha256 {})",
        def.id.as_deref().unwrap_or("definition"),
        def.namespace,
        def.nodes.len(),
        def.edges.len(),
        &digest[..12]
    );
    (v, human)
}

/// Run `pim graph mounts`.
pub fn run_list(args: &MountsArgs, global: &GlobalArgs, cwd: &Path) -> Result<(Value, String)> {
    let mut cx = Context::open(global, cwd, OpenMode::ReadOnly)?;
    run_list_in(args, &mut cx)
}

/// Run `pim graph mounts` against an open [`Context`] (read only).
pub fn run_list_in(args: &MountsArgs, cx: &mut Context) -> Result<(Value, String)> {
    cx.transact(|cx| {
        cx.refresh()?;
        let namespaces = match &args.namespace {
            Some(ns) => {
                config::validate_user_ns(ns)?;
                vec![ns.clone()]
            }
            None => cx.view.known_namespaces(),
        };
        let mut out = Vec::new();
        let mut lines = Vec::new();
        for name in namespaces {
            let ns = Namespace::new(name.as_str());
            let found = with_store!(&cx.handle.opened, s => scan(s, &ns))?;
            for (mount, f) in found {
                lines.push(format!(
                    "{name} {mount} {} ({} nodes)",
                    f.digests.join(","),
                    f.nodes.len()
                ));
                out.push(json!({
                    "namespace": name,
                    "name": mount,
                    "prefix": mounted_alias(&mount, ""),
                    "sha256": if f.digests.len() == 1 { json!(f.digests[0]) } else { Value::Null },
                    "digests": f.digests,
                    "node_count": f.nodes.len(),
                    "nodes": f.nodes.iter().map(NodeId::to_hex).collect::<Vec<_>>(),
                }));
            }
        }
        let human = if lines.is_empty() {
            "no mounts".to_string()
        } else {
            lines.join("\n")
        };
        Ok((json!({ "mounts": out }), human))
    })
}
