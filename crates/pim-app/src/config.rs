//! The reserved `_config` namespace: AppSpec documents, namespace→app
//! bindings, created namespaces and store-level settings live **inside the
//! journal**, so a store is self-describing across clones, syncs and central
//! deployments (plan-002 S2).
//!
//! Every read of `_config` goes through [`fold`] and every write through
//! [`write`]. That single choke point is the reserved seam for
//! encryption-at-rest (plan-003): a payload codec can be inserted here
//! without touching any command. `settings.codec` is read before anything
//! else, and any value other than `"none"` is refused with `unsupported` so
//! an encrypted store is never misread as plaintext (plan-002 S8).
//!
//! # Merge semantics
//!
//! * `appspec` nodes are keyed by content hash (blake2b-256 of the exact
//!   document bytes): importing a document whose hash exists is a no-op, and
//!   two replicas importing the same document converge to nodes with equal
//!   `hash` that resolve identically.
//! * The active binding of a namespace is the **open** `binding` node for it
//!   with the greatest `(created_at, node id)`. A merge that leaves several
//!   open bindings is reported as ambiguous; `pim app bind` repairs it by
//!   closing the losers. `created_at` is replica-local wall-clock time, so
//!   under clock skew the winner is deterministic but not necessarily the
//!   most recent bind (ADR 0012).

use std::path::Path;

use blake2::digest::consts::U32;
use blake2::{Blake2b, Digest};
use pim_core::{
    AppSpec, CommandStore, Error, Mutation, Namespace, Node, NodeId, Op, Props, Result,
};
use serde::Serialize;
use serde_json::{Value, json};

use crate::store::{self, FoundConfig, GlobalArgs, OpenMode, StoreHandle, with_store};

/// The reserved namespace.
pub const CONFIG_NS: &str = "_config";
/// Kind: an AppSpec document.
pub const KIND_APPSPEC: &str = "appspec";
/// Kind: a namespace → appspec binding.
pub const KIND_BINDING: &str = "binding";
/// Kind: store-level settings.
pub const KIND_SETTINGS: &str = "settings";
/// Kind: a created user namespace.
pub const KIND_NAMESPACE: &str = "namespace";
/// The only codec this binary understands.
pub const CODEC_NONE: &str = "none";
/// Node prop: name of the app a node was created under.
pub const STAMP_APP: &str = "app";
/// Node prop: hash of the spec a node was created under.
pub const STAMP_APP_HASH: &str = "app_hash";

/// The built-in spec validating `_config` itself: the metadata storage and
/// binding rules (kinds `appspec`, `binding`, `settings`, `namespace` and
/// their required props), not a schema for every AppSpec field. Compiled
/// once from the bundled `apps/_config.app.edn` ([`pim_document::bundled`]).
pub fn config_spec() -> AppSpec {
    static SPEC: std::sync::OnceLock<AppSpec> = std::sync::OnceLock::new();
    SPEC.get_or_init(|| {
        let spec = pim_document::config_app().spec.clone();
        crate::builtins::check_spec(&spec, &[]).unwrap_or_else(|e| {
            panic!("invariant: apps/_config.app.edn is not a valid _config spec: {e}")
        });
        spec
    })
    .clone()
}

/// The `_config` namespace.
pub fn config_ns() -> Namespace {
    Namespace::new(CONFIG_NS)
}

/// blake2b-256 of a spec document, hex.
pub fn spec_hash(text: &str) -> String {
    let mut h = Blake2b::<U32>::new();
    h.update(text.as_bytes());
    hex(&h.finalize())
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// An `appspec` node.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct SpecEntry {
    /// Node id.
    pub node: NodeId,
    /// App name (the `name` prop; defaults to the document's `[app].name`).
    pub name: String,
    /// `[app].version`.
    pub version: u64,
    /// blake2b-256 of the document.
    pub hash: String,
    /// The document, byte-exact.
    #[serde(skip)]
    pub toml: String,
    /// Import time (replica-local).
    pub created_at: i64,
    /// sha256 of the EDN `:app-definition` this document was compiled from
    /// (optional `edn_source_sha256` prop, plan edn-native-pim P5 Option A).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub edn_source_sha256: Option<String>,
}

impl SpecEntry {
    /// Parse the stored document.
    pub fn spec(&self) -> Result<AppSpec> {
        let spec = AppSpec::from_toml(&self.toml)?;
        crate::builtins::check_spec(&spec, crate::builtins::GENERIC_VERBS)?;
        Ok(spec)
    }

    /// Short hash for display.
    pub fn short_hash(&self) -> &str {
        &self.hash[..self.hash.len().min(12)]
    }
}

/// A `binding` node.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct BindingEntry {
    /// Node id.
    pub node: NodeId,
    /// Bound namespace.
    pub namespace: String,
    /// The `appspec` node it points at.
    pub appspec: NodeId,
    /// Open and `active = true`.
    pub active: bool,
    /// Bind time (replica-local).
    pub created_at: i64,
}

/// Store-level settings.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct Settings {
    /// Settings node.
    pub node: NodeId,
    /// Namespace used when none is given.
    pub default_namespace: Option<String>,
    /// Payload codec; only `none` is supported.
    pub codec: String,
}

/// Everything `_config` says, folded.
#[derive(Debug, Clone, Default, Serialize)]
pub struct ConfigView {
    /// Imported specs, in `(created_at, id)` order.
    pub specs: Vec<SpecEntry>,
    /// Every binding node (open or closed), in `(created_at, id)` order.
    pub bindings: Vec<BindingEntry>,
    /// The winning settings node, if any.
    pub settings: Option<Settings>,
    /// Created user namespaces (sorted, deduplicated).
    pub namespaces: Vec<String>,
}

fn prop_str(n: &Node, key: &str) -> Option<String> {
    n.props.get(key).and_then(Value::as_str).map(str::to_string)
}

fn order(a: &(i64, NodeId), b: &(i64, NodeId)) -> std::cmp::Ordering {
    a.0.cmp(&b.0).then_with(|| a.1.to_hex().cmp(&b.1.to_hex()))
}

/// Fold `_config` into a [`ConfigView`]. Refuses an unsupported codec.
pub fn fold<R: pim_core::GraphRead + ?Sized>(store: &R) -> Result<ConfigView> {
    let ns = config_ns();
    let mut nodes: Vec<Node> = store
        .nodes_in(&ns)?
        .into_iter()
        .filter(|n| !n.tombstoned)
        .collect();
    nodes.sort_by(|a, b| order(&(a.created_at, a.id), &(b.created_at, b.id)));

    // Settings first: the codec decides whether anything else is readable.
    let settings = nodes
        .iter()
        .rfind(|n| n.kind == KIND_SETTINGS && n.is_open())
        .map(|n| Settings {
            node: n.id,
            default_namespace: prop_str(n, "default_namespace").filter(|s| !s.is_empty()),
            codec: prop_str(n, "codec").unwrap_or_else(|| CODEC_NONE.to_string()),
        });
    if let Some(s) = &settings
        && s.codec != CODEC_NONE
    {
        return Err(Error::Unsupported(format!(
            "store codec {:?} is not supported by this pim (only {CODEC_NONE:?}); \
             refusing to read an encoded store as plaintext",
            s.codec
        )));
    }

    let mut view = ConfigView {
        settings,
        ..ConfigView::default()
    };
    for n in &nodes {
        match n.kind.as_str() {
            KIND_APPSPEC => {
                let (Some(toml), Some(hash)) = (prop_str(n, "toml"), prop_str(n, "hash")) else {
                    continue;
                };
                view.specs.push(SpecEntry {
                    node: n.id,
                    name: prop_str(n, "name").unwrap_or_default(),
                    version: n.props.get("version").and_then(Value::as_u64).unwrap_or(0),
                    hash,
                    toml,
                    created_at: n.created_at,
                    edn_source_sha256: prop_str(n, PROP_EDN_SOURCE_SHA256),
                });
            }
            KIND_BINDING => {
                let (Some(namespace), Some(spec)) =
                    (prop_str(n, "namespace"), prop_str(n, "appspec"))
                else {
                    continue;
                };
                let Ok(appspec) = NodeId::parse(&spec) else {
                    continue;
                };
                let active = n.is_open()
                    && n.props
                        .get("active")
                        .and_then(Value::as_bool)
                        .unwrap_or(false);
                view.bindings.push(BindingEntry {
                    node: n.id,
                    namespace,
                    appspec,
                    active,
                    created_at: n.created_at,
                });
            }
            KIND_NAMESPACE => {
                if let Some(name) = prop_str(n, "name") {
                    view.namespaces.push(name);
                }
            }
            _ => {}
        }
    }
    view.namespaces.sort();
    view.namespaces.dedup();
    Ok(view)
}

impl ConfigView {
    /// Active bindings of `ns`, winner last.
    pub fn active_bindings(&self, ns: &str) -> Vec<&BindingEntry> {
        self.bindings
            .iter()
            .filter(|b| b.active && b.namespace == ns)
            .collect()
    }

    /// The winning active binding of `ns`.
    pub fn binding(&self, ns: &str) -> Option<&BindingEntry> {
        self.active_bindings(ns).into_iter().next_back()
    }

    /// More than one active binding for `ns` (a merge artifact).
    pub fn is_ambiguous(&self, ns: &str) -> bool {
        self.active_bindings(ns).len() > 1
    }

    /// Spec entry by node id.
    pub fn spec_by_node(&self, id: &NodeId) -> Option<&SpecEntry> {
        self.specs.iter().find(|s| &s.node == id)
    }

    /// Spec entry by hash (first import wins; equal hashes are equal documents).
    pub fn spec_by_hash(&self, hash: &str) -> Option<&SpecEntry> {
        self.specs.iter().find(|s| s.hash == hash)
    }

    /// Resolve `name` or `name@hashprefix`: the newest import of `name`
    /// (or the one whose hash starts with the prefix).
    pub fn find_spec(&self, reference: &str) -> Result<&SpecEntry> {
        let (name, hash) = match reference.split_once('@') {
            Some((n, h)) => (n, Some(h)),
            None => (reference, None),
        };
        let hits: Vec<&SpecEntry> = self
            .specs
            .iter()
            .filter(|s| s.name == name && hash.is_none_or(|h| s.hash.starts_with(h)))
            .collect();
        match (hits.last(), hash) {
            (None, _) => Err(Error::NotFound(format!(
                "app {reference:?} is not imported"
            ))),
            (Some(_), Some(h)) if hits.iter().any(|s| s.hash != hits[0].hash) => Err(
                Error::InvalidArgs(format!("app hash prefix {h:?} is ambiguous")),
            ),
            (Some(last), _) => Ok(last),
        }
    }

    /// Namespaces known to the store: created ones plus bound ones.
    pub fn known_namespaces(&self) -> Vec<String> {
        let mut out = self.namespaces.clone();
        out.extend(self.bindings.iter().map(|b| b.namespace.clone()));
        out.sort();
        out.dedup();
        out
    }
}

/// A resolved namespace binding.
#[derive(Debug, Clone, Serialize)]
pub struct Binding {
    /// Binding node.
    pub node: NodeId,
    /// App name.
    pub app: String,
    /// Spec hash.
    pub hash: String,
    /// `appspec` node.
    pub appspec: NodeId,
    /// More than one active binding exists (resolved deterministically).
    pub ambiguous: bool,
}

/// The result of resolving namespace and app for one invocation.
#[derive(Debug, Clone)]
pub struct Resolved {
    /// The namespace to operate on.
    pub ns: Namespace,
    /// Its binding, if bound.
    pub binding: Option<Binding>,
    /// The bound spec, if bound.
    pub spec: Option<AppSpec>,
}

impl Resolved {
    /// App name, or `None` in generic mode.
    pub fn app(&self) -> Option<&str> {
        self.binding.as_ref().map(|b| b.app.as_str())
    }
}

/// Stamp create props with the binding's `app` / `app_hash` (no-op in
/// generic mode).
pub fn stamp_props(props: &mut Props, resolved: &Resolved) {
    if let Some(b) = &resolved.binding {
        props.insert(STAMP_APP.into(), json!(b.app));
        props.insert(STAMP_APP_HASH.into(), json!(b.hash));
    }
}

/// `Set` mutations stamping already-planned nodes (used where the create
/// props cannot change without changing the planned ids, e.g. formula pour).
pub fn stamp_sets(
    ids: &[NodeId],
    resolved: &Resolved,
    by: Option<pim_core::ActorId>,
) -> Vec<Mutation> {
    let Some(b) = &resolved.binding else {
        return Vec::new();
    };
    ids.iter()
        .flat_map(|id| {
            [(STAMP_APP, json!(b.app)), (STAMP_APP_HASH, json!(b.hash))].map(|(f, v)| Mutation {
                target: Some(*id),
                by: by.clone(),
                op: Op::Set {
                    field: f.into(),
                    value: v,
                },
            })
        })
        .collect()
}

/// Reject names that cannot be a namespace on every backend.
pub fn validate_user_ns(ns: &str) -> Result<()> {
    if ns == CONFIG_NS {
        return Err(Error::InvalidArgs(format!(
            "namespace {CONFIG_NS:?} is reserved; use `pim app` / `pim namespace`"
        )));
    }
    validate_namespace_name(ns)
}

/// The namespace name rule shared by every backend: `[A-Za-z0-9._-]+`, no
/// leading `.`, not ending in `.lock`.
pub fn validate_namespace_name(ns: &str) -> Result<()> {
    let ok = !ns.is_empty()
        && !ns.starts_with('.')
        && !ns.ends_with(".lock")
        && ns
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'-'));
    if ok {
        Ok(())
    } else {
        Err(Error::InvalidArgs(format!(
            "namespace {ns:?} is not a valid namespace name ([A-Za-z0-9._-]+, no leading '.', not ending in '.lock')"
        )))
    }
}

/// Resolve the namespace name: `--namespace` → `pim.json` →
/// `_config/settings.default_namespace` → `invalid_args`.
pub fn resolve_ns_name(
    view: &ConfigView,
    global: &GlobalArgs,
    local: Option<&FoundConfig>,
) -> Result<String> {
    global
        .namespace
        .clone()
        .or_else(|| local.and_then(|f| f.config.default_namespace.clone()))
        .or_else(|| view.settings.as_ref().and_then(|s| s.default_namespace.clone()))
        .ok_or_else(|| {
            Error::InvalidArgs(
                "no namespace: pass --namespace, or set a default with `pim namespace default <ns>` \
                 (or `pim init`)"
                    .into(),
            )
        })
}

/// Resolve namespace, binding and spec for a user-namespace command.
pub fn resolve(
    view: &ConfigView,
    global: &GlobalArgs,
    local: Option<&FoundConfig>,
) -> Result<Resolved> {
    let name = resolve_ns_name(view, global, local)?;
    validate_user_ns(&name)?;
    let ns = Namespace::new(name.as_str());
    let Some(b) = view.binding(&name) else {
        if let Some(app) = &global.app {
            return Err(Error::InvalidArgs(format!(
                "namespace {name:?} is not bound to an app; bind first: pim app bind {name} {app}"
            )));
        }
        return Ok(Resolved {
            ns,
            binding: None,
            spec: None,
        });
    };
    let entry = view.spec_by_node(&b.appspec).ok_or_else(|| {
        Error::NotFound(format!(
            "namespace {name:?} is bound to appspec {} which is not in the store",
            b.appspec.short()
        ))
    })?;
    if let Some(app) = &global.app {
        let (want, hash) = match app.split_once('@') {
            Some((n, h)) => (n, Some(h)),
            None => (app.as_str(), None),
        };
        if want != entry.name || hash.is_some_and(|h| !entry.hash.starts_with(h)) {
            return Err(Error::Conflict(format!(
                "namespace {name:?} is bound to app {}@{}, not {app:?}",
                entry.name,
                entry.short_hash()
            )));
        }
    }
    Ok(Resolved {
        ns,
        binding: Some(Binding {
            node: b.node,
            app: entry.name.clone(),
            hash: entry.hash.clone(),
            appspec: entry.node,
            ambiguous: view.is_ambiguous(&name),
        }),
        spec: Some(entry.spec()?),
    })
}

/// Write `muts` into `_config`. The store must carry the built-in `_config`
/// spec (attach with [`config_spec`] first), so a `_config` write and a
/// user-namespace write can never share one handle unvalidated.
pub fn write<S: CommandStore>(store: &mut S, muts: Vec<Mutation>) -> Result<Vec<NodeId>> {
    if store.appspec().map(|s| s.app.name.as_str()) != Some(CONFIG_NS) {
        return Err(Error::Internal(
            "_config write without the _config spec attached".into(),
        ));
    }
    Ok(store.apply(&config_ns(), muts)?.created)
}

fn props(pairs: &[(&str, Value)]) -> Props {
    pairs
        .iter()
        .map(|(k, v)| ((*k).to_string(), v.clone()))
        .collect()
}

/// Outcome of [`import_spec`].
#[derive(Debug, Clone, Serialize)]
pub struct Imported {
    /// The `appspec` node (new or existing).
    pub node: NodeId,
    /// App name.
    pub name: String,
    /// Document hash.
    pub hash: String,
    /// False when a node with this hash already existed (no-op).
    pub created: bool,
}

/// Optional `appspec` prop: sha256 of the EDN `:app-definition` the
/// imported TOML was compiled from (P5 Option A; contracts.md B-4 (a)).
pub const PROP_EDN_SOURCE_SHA256: &str = "edn_source_sha256";

/// Import a spec document (content-hash dedup). Validates it first.
pub fn import_spec<S: CommandStore>(
    store: &mut S,
    text: &str,
    name: Option<&str>,
    by: Option<&str>,
) -> Result<Imported> {
    import_spec_with(store, text, name, Props::new(), by)
}

/// [`import_spec`] with `extra` optional props on a newly created `appspec`
/// node (only [`PROP_EDN_SOURCE_SHA256`] is admitted). Dedup is still by the
/// document hash, so **the first source wins**: when the document is
/// already imported (as TOML, or from another EDN source with the same
/// canonical TOML), nothing is written, `extra` is not added and the
/// existing node keeps whatever `edn_source_sha256` it has (possibly none).
pub fn import_spec_with<S: CommandStore>(
    store: &mut S,
    text: &str,
    name: Option<&str>,
    extra: Props,
    by: Option<&str>,
) -> Result<Imported> {
    if let Some(k) = extra.keys().find(|k| k.as_str() != PROP_EDN_SOURCE_SHA256) {
        return Err(Error::InvalidArgs(format!(
            "appspec prop {k:?} is not an optional import prop"
        )));
    }
    let view = fold(store)?;
    let spec = AppSpec::from_toml(text)?;
    crate::builtins::check_spec(&spec, crate::builtins::GENERIC_VERBS)?;
    let hash = spec_hash(text);
    if let Some(existing) = view.spec_by_hash(&hash) {
        return Ok(Imported {
            node: existing.node,
            name: existing.name.clone(),
            hash,
            created: false,
        });
    }
    let name = name.unwrap_or(&spec.app.name).to_string();
    if name.is_empty() || name.contains('@') {
        return Err(Error::InvalidArgs(format!("invalid app name {name:?}")));
    }
    let mut m = Mutation::create(
        KIND_APPSPEC,
        props(&[
            ("name", json!(name)),
            ("version", json!(spec.app.version)),
            ("toml", json!(text)),
            ("hash", json!(hash)),
        ]),
    );
    if let Op::Create { props, .. } = &mut m.op {
        props.extend(extra);
    }
    m.by = by.map(pim_core::ActorId::new);
    let node = write(store, vec![m])?[0];
    Ok(Imported {
        node,
        name,
        hash,
        created: true,
    })
}

fn retire_binding(b: &BindingEntry, by: Option<&str>) -> Vec<Mutation> {
    let actor = by.map(pim_core::ActorId::new);
    let mut set = Mutation::on(
        b.node,
        Op::Set {
            field: "active".into(),
            value: json!(false),
        },
    );
    set.by = actor.clone();
    let mut close = Mutation::on(
        b.node,
        Op::Close {
            reason: Some("rebound".into()),
        },
    );
    close.by = actor;
    vec![set, close]
}

/// Bind `ns` to the spec node `appspec`, closing every active binding of
/// `ns` (which also repairs an ambiguous merge). Returns the new binding.
pub fn bind<S: CommandStore>(
    store: &mut S,
    ns: &str,
    appspec: NodeId,
    by: Option<&str>,
) -> Result<NodeId> {
    bind_with(store, ns, appspec, Props::new(), by)
}

/// [`bind`] with `extra` props on the new binding node (for example the
/// lineage of an EDN document instance, plan edn-native-pim P3). The
/// built-in `binding` kind only requires `namespace`, `appspec` and
/// `active`; `extra` must not name them.
pub fn bind_with<S: CommandStore>(
    store: &mut S,
    ns: &str,
    appspec: NodeId,
    extra: Props,
    by: Option<&str>,
) -> Result<NodeId> {
    if let Some(k) = extra
        .keys()
        .find(|k| matches!(k.as_str(), "namespace" | "appspec" | "active"))
    {
        return Err(Error::InvalidArgs(format!(
            "binding prop {k:?} is set by bind itself"
        )));
    }
    let view = fold(store)?;
    let mut muts: Vec<Mutation> = view
        .active_bindings(ns)
        .into_iter()
        .flat_map(|b| retire_binding(b, by))
        .collect();
    let mut create = Mutation::create(
        KIND_BINDING,
        props(&[
            ("namespace", json!(ns)),
            ("appspec", json!(appspec.to_hex())),
            ("active", json!(true)),
        ]),
    );
    if let Op::Create { props, .. } = &mut create.op {
        props.extend(extra);
    }
    create.by = by.map(pim_core::ActorId::new);
    muts.push(create);
    let created = write(store, muts)?;
    Ok(created[0])
}

/// Close every active binding of `ns`. Returns how many were closed.
pub fn unbind<S: CommandStore>(store: &mut S, ns: &str, by: Option<&str>) -> Result<usize> {
    let view = fold(store)?;
    let active = view.active_bindings(ns);
    let n = active.len();
    let muts: Vec<Mutation> = active
        .into_iter()
        .flat_map(|b| retire_binding(b, by))
        .collect();
    if !muts.is_empty() {
        write(store, muts)?;
    }
    Ok(n)
}

/// Record a user namespace (idempotent).
pub fn create_namespace<S: CommandStore>(
    store: &mut S,
    ns: &str,
    by: Option<&str>,
) -> Result<bool> {
    let view = fold(store)?;
    validate_user_ns(ns)?;
    if view.namespaces.iter().any(|n| n == ns) {
        return Ok(false);
    }
    let mut m = Mutation::create(KIND_NAMESPACE, props(&[("name", json!(ns))]));
    m.by = by.map(pim_core::ActorId::new);
    write(store, vec![m])?;
    Ok(true)
}

/// Set `settings.default_namespace`, creating the settings node (codec
/// `none`) if absent.
pub fn set_default_namespace<S: CommandStore>(
    store: &mut S,
    ns: &str,
    by: Option<&str>,
) -> Result<()> {
    let view = fold(store)?;
    validate_user_ns(ns)?;
    let actor = by.map(pim_core::ActorId::new);
    let mut m = match &view.settings {
        Some(s) => Mutation::on(
            s.node,
            Op::Set {
                field: "default_namespace".into(),
                value: json!(ns),
            },
        ),
        None => Mutation::create(
            KIND_SETTINGS,
            props(&[
                ("codec", json!(CODEC_NONE)),
                ("default_namespace", json!(ns)),
            ]),
        ),
    };
    m.by = actor;
    write(store, vec![m])?;
    Ok(())
}

/// Count nodes in `ns` whose `app` stamp differs from `app` (unstamped
/// nodes do not count).
pub fn foreign_stamps<R: pim_core::GraphRead + ?Sized>(
    store: &R,
    ns: &str,
    app: &str,
) -> Result<usize> {
    let ns = Namespace::new(ns);
    Ok(store
        .nodes_in(&ns)?
        .iter()
        .filter(|n| !n.tombstoned)
        .filter(|n| {
            n.props
                .get(STAMP_APP)
                .and_then(Value::as_str)
                .is_some_and(|a| a != app)
        })
        .count())
}

/// An opened store with `_config` folded, for the one-shot CLI-only paths
/// (`prime`, `formula`, the verb-list pre-resolution). Verbs reachable from
/// the bindings take a [`crate::Context`] instead.
pub struct Ctx {
    /// The store handle.
    pub handle: StoreHandle,
    /// `_config`, folded.
    pub view: ConfigView,
}

impl Ctx {
    /// Open the store and fold `_config` (codec checked first).
    pub fn open(global: &GlobalArgs, cwd: &Path, mode: OpenMode) -> Result<Ctx> {
        let handle = store::open(global, cwd, mode)?;
        let view = with_store!(&handle.opened, s => fold(s))?;
        Ok(Ctx { handle, view })
    }

    /// Resolve the user namespace for this invocation.
    pub fn resolve(&self, global: &GlobalArgs) -> Result<Resolved> {
        resolve(&self.view, global, self.handle.local.as_ref())
    }

    /// Attach the bound spec of `resolved` unless `raw` (before any
    /// user-namespace write). Generic mode attaches nothing.
    pub fn for_user_writes(mut self, resolved: &Resolved, raw: bool) -> Ctx {
        if !raw && let Some(spec) = &resolved.spec {
            self.handle.opened = self.handle.opened.with_spec(spec.clone());
        }
        self
    }
}

/// What a user-namespace command knows besides the store handle.
pub struct UserInfo {
    /// Store URI (for envelopes).
    pub store_uri: String,
    /// Namespace, binding and spec.
    pub resolved: Resolved,
    /// `--raw` was given.
    pub raw: bool,
    /// Default actor injected by the front end (see [`store::actor`]).
    pub actor: Option<String>,
}

impl UserInfo {
    /// The actor to record for `by` (`raw:`-prefixed under `--raw`).
    pub fn actor_for(&self, by: Option<&str>) -> String {
        store::actor_for(by, self.actor.as_deref(), self.raw)
    }

    /// The common envelope head: `{store, ns, app}`.
    pub fn head(&self) -> serde_json::Map<String, Value> {
        let mut m = serde_json::Map::new();
        m.insert("store".into(), json!(self.store_uri));
        m.insert("ns".into(), json!(self.resolved.ns.as_str()));
        m.insert("app".into(), json!(self.resolved.app()));
        m
    }
}

/// A store entered for a user-namespace command (see
/// [`crate::Context::user`]): `_config` re-folded, the namespace resolved,
/// and the bound spec attached unless `--raw`. The two fields are separate
/// so commands can borrow the handle mutably while reading the info.
pub struct UserCtx<'a> {
    /// Resolution results.
    pub info: UserInfo,
    /// The store handle.
    pub opened: &'a mut crate::store::Opened,
}

#[cfg(test)]
mod tests {
    use super::*;
    use pim_core::{Journal, MemoryJournal, ReplicaId, Store};

    const SPEC_A: &str = "[app]\nname = \"alpha\"\nversion = 1\n\n[[kinds]]\nname = \"thing\"\n";
    const SPEC_B: &str = "[app]\nname = \"beta\"\nversion = 2\n\n[[kinds]]\nname = \"other\"\n";

    fn mem(replica: &str) -> Store<MemoryJournal> {
        Store::new(MemoryJournal::new(), ReplicaId::new(replica)).with_appspec(config_spec())
    }

    fn view<S: CommandStore>(s: &S) -> ConfigView {
        fold(s).unwrap()
    }

    fn g(ns: Option<&str>, app: Option<&str>) -> GlobalArgs {
        GlobalArgs {
            namespace: ns.map(str::to_string),
            app: app.map(str::to_string),
            ..GlobalArgs::default()
        }
    }

    fn bound_store() -> Store<MemoryJournal> {
        let mut s = mem("r1");
        let imp = import_spec(&mut s, SPEC_A, None, None).unwrap();
        bind(&mut s, "work", imp.node, None).unwrap();
        set_default_namespace(&mut s, "work", None).unwrap();
        s
    }

    /// `_config` is defined by the bundled EDN and compiles to exactly the
    /// AppSpec of the former built-in TOML (kept as `apps/compat/_config.toml`).
    #[test]
    fn config_spec_is_compiled_from_bundled_edn() {
        let old = include_str!("../../../apps/compat/_config.toml");
        assert_eq!(config_spec(), AppSpec::from_toml(old).unwrap());
        let spec = config_spec();
        let kinds: Vec<&str> = spec.kinds.iter().map(|k| k.name.as_str()).collect();
        assert_eq!(
            kinds,
            [KIND_APPSPEC, KIND_BINDING, KIND_SETTINGS, KIND_NAMESPACE]
        );
    }

    #[test]
    fn config_spec_parses_and_import_dedups_by_hash() {
        let mut s = mem("r1");
        let a = import_spec(&mut s, SPEC_A, None, None).unwrap();
        assert!(a.created);
        assert_eq!(a.hash, spec_hash(SPEC_A));
        let again = import_spec(&mut s, SPEC_A, Some("renamed"), None).unwrap();
        assert!(!again.created);
        assert_eq!(again.node, a.node);
        assert_eq!(view(&s).specs.len(), 1);
        assert_eq!(view(&s).spec_by_node(&a.node).unwrap().toml, SPEC_A);
    }

    #[test]
    fn config_write_requires_config_spec() {
        let mut s = Store::new(MemoryJournal::new(), ReplicaId::new("r1"));
        let err = write(&mut s, vec![]).unwrap_err();
        assert_eq!(err.code(), "internal_error");
    }

    #[test]
    fn resolve_ns_bound() {
        let s = bound_store();
        let r = resolve(&view(&s), &g(None, None), None).unwrap();
        assert_eq!(r.ns.as_str(), "work");
        assert_eq!(r.app(), Some("alpha"));
        assert!(r.spec.is_some());
        let r = resolve(&view(&s), &g(None, Some("alpha")), None).unwrap();
        assert_eq!(r.app(), Some("alpha"));
    }

    #[test]
    fn resolve_ns_unbound_is_generic_mode() {
        let s = bound_store();
        let r = resolve(&view(&s), &g(Some("scratch"), None), None).unwrap();
        assert_eq!(r.ns.as_str(), "scratch");
        assert!(r.binding.is_none() && r.spec.is_none());
        let err = resolve(&view(&s), &g(Some("scratch"), Some("alpha")), None).unwrap_err();
        assert_eq!(err.code(), "invalid_args");
        assert!(err.to_string().contains("bind first"));
    }

    #[test]
    fn resolve_ns_mismatched_app_is_conflict() {
        let s = bound_store();
        let err = resolve(&view(&s), &g(None, Some("beta")), None).unwrap_err();
        assert_eq!(err.code(), "conflict");
        assert_eq!(err.exit_code(), 4);
    }

    #[test]
    fn resolve_ns_missing_default_is_invalid_args() {
        let s = mem("r1");
        let err = resolve(&view(&s), &g(None, None), None).unwrap_err();
        assert_eq!(err.code(), "invalid_args");
        assert!(err.to_string().contains("--namespace"));
    }

    #[test]
    fn resolve_ns_order_flag_then_local_config_then_settings() {
        let s = bound_store();
        let local = FoundConfig {
            root: "/x".into(),
            config: crate::store::LocalConfig {
                default_namespace: Some("fromtoml".into()),
                ..Default::default()
            },
        };
        let v = view(&s);
        assert_eq!(resolve_ns_name(&v, &g(None, None), None).unwrap(), "work");
        assert_eq!(
            resolve_ns_name(&v, &g(None, None), Some(&local)).unwrap(),
            "fromtoml"
        );
        assert_eq!(
            resolve_ns_name(&v, &g(Some("flag"), None), Some(&local)).unwrap(),
            "flag"
        );
    }

    #[test]
    fn resolve_ns_rejects_reserved_config_namespace() {
        let s = bound_store();
        let err = resolve(&view(&s), &g(Some(CONFIG_NS), None), None).unwrap_err();
        assert_eq!(err.code(), "invalid_args");
    }

    #[test]
    fn resolve_ns_rebind_closes_old_binding() {
        let mut s = bound_store();
        let b = import_spec(&mut s, SPEC_B, None, None).unwrap();
        bind(&mut s, "work", b.node, None).unwrap();
        let v = view(&s);
        assert_eq!(v.active_bindings("work").len(), 1);
        assert_eq!(
            resolve(&v, &g(None, None), None).unwrap().app(),
            Some("beta")
        );
        assert_eq!(unbind(&mut s, "work", None).unwrap(), 1);
        assert!(view(&s).binding("work").is_none());
    }

    /// Two replicas bind the same namespace concurrently; after exchanging
    /// journals both resolve the same winner by `(created_at, node id)`,
    /// report the namespace as ambiguous, and `bind` repairs it.
    #[test]
    fn resolve_ns_duplicate_bindings_merge_deterministically() {
        let mut r1 = mem("r1");
        let mut r2 = mem("r2");
        let a = import_spec(&mut r1, SPEC_A, None, None).unwrap();
        let a2 = import_spec(&mut r2, SPEC_A, None, None).unwrap();
        let b = import_spec(&mut r2, SPEC_B, None, None).unwrap();
        // Same document imported on both replicas: equal hash, both resolve.
        assert_eq!(a.hash, a2.hash);
        bind(&mut r1, "work", a.node, None).unwrap();
        bind(&mut r2, "work", b.node, None).unwrap();

        let ns = config_ns();
        let merged = |first: &Store<MemoryJournal>, second: &Store<MemoryJournal>| {
            let mut j = MemoryJournal::new();
            j.append(&ns, &first.journal().replay(&ns).unwrap())
                .unwrap();
            j.append(&ns, &second.journal().replay(&ns).unwrap())
                .unwrap();
            Store::open(j, ReplicaId::new("m")).unwrap()
        };
        let m12 = merged(&r1, &r2);
        let m21 = merged(&r2, &r1);
        let (v12, v21) = (view(&m12), view(&m21));
        assert!(v12.is_ambiguous("work"));
        let w12 = v12.binding("work").unwrap();
        let w21 = v21.binding("work").unwrap();
        assert_eq!(w12.node, w21.node, "winner independent of merge order");
        let expected = v12
            .active_bindings("work")
            .into_iter()
            .max_by(|x, y| order(&(x.created_at, x.node), &(y.created_at, y.node)))
            .unwrap();
        assert_eq!(w12.node, expected.node);
        let r = resolve(&v12, &g(Some("work"), None), None).unwrap();
        assert!(r.binding.unwrap().ambiguous);
        assert_eq!(v12.specs.iter().filter(|s| s.hash == a.hash).count(), 2);

        // Repair: bind closes both losers and the old winner.
        let mut m = m12.with_appspec(config_spec());
        bind(&mut m, "work", a.node, None).unwrap();
        let v = view(&m);
        assert!(!v.is_ambiguous("work"));
        assert_eq!(v.binding("work").unwrap().appspec, a.node);
    }

    #[test]
    fn resolve_ns_refuses_unsupported_codec() {
        let mut s = mem("r1");
        write(
            &mut s,
            vec![Mutation::create(
                KIND_SETTINGS,
                props(&[("codec", json!("age-v1"))]),
            )],
        )
        .unwrap();
        let err = fold(&s).unwrap_err();
        assert_eq!(err.code(), "unsupported");
    }

    #[test]
    fn resolve_ns_find_spec_by_name_and_hash_prefix() {
        let mut s = mem("r1");
        let a = import_spec(&mut s, SPEC_A, None, None).unwrap();
        let v = view(&s);
        assert_eq!(v.find_spec("alpha").unwrap().node, a.node);
        assert_eq!(
            v.find_spec(&format!("alpha@{}", &a.hash[..8]))
                .unwrap()
                .node,
            a.node
        );
        assert_eq!(v.find_spec("alpha@ffff").unwrap_err().code(), "not_found");
        assert_eq!(v.find_spec("nope").unwrap_err().code(), "not_found");
    }

    /// R2: `_config` is folded on every open. Measure it on a store whose
    /// user namespace holds 2,000 nodes (recorded in ADR 0012).
    #[test]
    fn resolve_ns_config_fold_cost_is_small() {
        let mut s = bound_store();
        let user = Namespace::new("work");
        let mut plain = Store::new(MemoryJournal::new(), ReplicaId::new("r1"));
        let muts: Vec<Mutation> = (0..2000)
            .map(|i| Mutation::create("thing", props(&[("i", json!(i))])))
            .collect();
        plain.apply(&user, muts).unwrap();
        let ns = config_ns();
        let mut j = MemoryJournal::new();
        j.append(&ns, &s.journal().replay(&ns).unwrap()).unwrap();
        j.append(&user, &plain.journal().replay(&user).unwrap())
            .unwrap();
        s = Store::open(j, ReplicaId::new("r1")).unwrap();
        let t = std::time::Instant::now();
        let v = fold(&s).unwrap();
        let elapsed = t.elapsed();
        assert_eq!(v.specs.len(), 1);
        eprintln!("_config fold over 2000 user nodes: {elapsed:?}");
        assert!(elapsed.as_millis() < 250, "fold took {elapsed:?}");
    }
}
