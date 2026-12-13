//! pim-embed: the Rust embedding API for pim, a binding-neutral JSON facade
//! over `pim-app`.
//!
//! Copyright (c) 2026 James Dixson (dixson3). MIT License.
//!
//! The Node binding (`pim-node`, napi) and the Python binding (`pim-py`,
//! pyo3) both forward to this crate; it has no napi or pyo3 dependency.
//! The layers:
//!
//! * [`Pim`] (in `verbs`) — the envelope mirror over `pim-app`: generic
//!   verbs, app commands and builtins against LadybugDB stores (`ladybug:`,
//!   `ladybug-memory:`), an `edn:` file store or read-only `offline:`
//!   inspection. Each call that executes a command returns an [`Outcome`]:
//!   the CLI's `--json` `data` value, the human rendering the CLI prints
//!   without `--json`, and the receipt of the command the call committed.
//!   [`ReadSession::execute`] returns `data` only: it reads a captured view
//!   and never commits.
//! * [`doc`] and [`capabilities`] return `data` only (their human rendering
//!   is dropped, as before). Neither opens a store handle, so neither has a
//!   receipt to report; [`doc_value`] keeps the CLI's error body.
//! * [`doc`] (in `doc`) — PIM EDN document operations, the mirror of
//!   `pim --json doc ...`: strict JSON arguments, the CLI's `data`, and the
//!   CLI's error envelope body ([`DocError`]). Store-free (files only).
//! * [`Facade`] — the original low-level API (raw mutations, point reads,
//!   simple queries), now over LadybugDB: `":memory:"` is a store owned by
//!   the handle, a path (or `ladybug:PATH`) is a persistent store reached
//!   through its owner (described below).
//! * [`bundle`] — the bundled, verified owner executable of an installed
//!   package and the binding's native identity.
//! * [`front`] — what the CLI does around a command, for a front end that
//!   behaves like it: the global options ([`front::GlobalArgs`]), local
//!   config discovery, store resolution, the refused-store check, the
//!   opt-in environment actor, the bound app's commands and the
//!   unknown-verb answers, the envelope and the document error envelope,
//!   and compress-on-close. Its table maps each CLI step to its function.
//!
//! # Typed entries
//!
//! Each operation has one typed function that takes the argument struct
//! the CLI parses ([`args`]) and returns an [`Outcome`]; the JSON entry a
//! binding calls decodes into the same struct and calls it. Each operation
//! has exactly one `pim-app` call site in this crate (crate-private module
//! `ops`), shared by the handle and the read session.
//!
//! | Operation | Typed function | JSON entry | `pim-app` call |
//! |---|---|---|---|
//! | node, guard | [`Pim::node`] (`NodeCommand`, guard = `NodeCommand::Guard`) | [`Pim::verb`] `node_*`, `guard_*` | `node::run_in` |
//! | edge | [`Pim::edge`] | `edge_*` | `dag::run_edge_in` |
//! | label | [`Pim::label`] | `label_*` | `dag::run_label_in` |
//! | comment | [`Pim::comment`] | `comment` | `dag::run_comment_in` |
//! | ref | [`Pim::refs`] | `ref_add`, `ref_list` | `ref_cmd::run_in` |
//! | app | [`Pim::app`] | `app_bind`, `app_show` | `app::run_in` |
//! | namespace | [`Pim::namespaces`] | `namespace_list` | `app::run_namespace_in` |
//! | graph mount | [`Pim::mount`] | `graph_mount` | `mount::run_in` |
//! | graph mounts | [`Pim::mounts`] | `graph_mounts` | `mount::run_list_in` |
//! | init | [`Pim::init_with`] (dir, app name, `InitArgs`, [`InitCommit`]) | [`Pim::init`] | `init::run_on` |
//! | batch | [`Pim::batch_ops`] (parsed operations) | [`Pim::batch`] | `batch::run_in` |
//! | compress | [`Pim::compress_with`] | [`Pim::compress`] | `compress::run` |
//! | app command | [`Pim::run`] (name, argument map, actor) | [`coerce_args`] + [`Pim::run`] | `appcmd::run_command` |
//! | builtin | [`Pim::builtin`] (id, argument map) | [`coerce_args`] + [`Pim::builtin`] | `builtins::run_builtin` |
//! | doc | [`doc_run`] (`DocArgs`, global options, cwd) | [`doc`], [`doc_value`] | `doccmd::run` |
//! | capabilities | [`capabilities_run`] | [`capabilities`] | `capabilities::run` |
//! | read session `node_show`, `node_list`, `ref_list`, `graph_mounts`, `guard_show` | (the node, ref and mounts functions above) | [`ReadSession::execute`] | as above |
//! | read session `ref_show` | — | [`ReadSession::execute`] | `ref_cmd::show_in` |
//! | read session `readiness` | — | [`ReadSession::execute`] | `builtins::run_builtin` (as builtin) |
//! | read session `rounds`, `invocations`, `run_ready`, `run_show` | — | [`ReadSession::execute`] | `appcmd::run_command` (as app command) |
//!
//! Known divergence, kept unchanged: `pim init` runs without a transaction
//! (each write is its own command and no receipt is reported), while the
//! bindings' `init` runs as one command with one receipt. [`Pim::init_with`]
//! takes the choice as [`InitCommit`]: `Steps` for the CLI, `OneCommand`
//! for the bindings ([`Pim::init`]).
//!
//! # CLI-only store operations
//!
//! Operations the CLI has and the bindings do not call (no [`VERBS`]
//! entry), with the shape each needs:
//!
//! | Operation | Function | Shape |
//! |---|---|---|
//! | `status` | [`status`] (front end's version) | free function; reads no store |
//! | `prime` | [`prime`] (`PrimeArgs`, global options, cwd, front end's version) | free function; opens the store read-only itself and works before any store exists |
//! | `app import` | [`Pim::app`] (`AppCommand::Import`) | handle method; create mode: open the handle with `create` ([`app_open_mode`]) |
//! | `app export`, `app list` | [`Pim::app`] | handle method; read-only |
//! | `app unbind` | [`Pim::app`] | handle method; existing store |
//! | `namespace create`, `namespace default` | [`Pim::namespaces`] | handle method; create mode ([`namespace_open_mode`]) |
//! | `ref rm` | [`Pim::refs`] (`RefCommand::Rm`) | handle method; existing store |
//! | `graph export` | [`graph_export`] (global options, cwd, `file:` DSN) | free function; opens the store itself; an existing file is refused |
//! | `graph import` | [`graph_import`] | free function; restores identity and command chain |
//! | `graph import --fork` | [`graph_fork`] | free function; a fresh store identity |
//! | `owner ...` | [`owner::owner`] (`OwnerCmd`, owner command) | free function over a store directory or project discovery; returns the envelope, human text and exit code the CLI prints ([`owner::OwnerOutput`]); the variants without a data comparison are listed in [`owner`] |
//!
//! The graph functions return the receipt of the command they committed,
//! as the CLI attaches it to the envelope (`ladybug-memory:` serves no
//! graph export; on `edn:` there is no receipt).
//!
//! The handle methods are the typed entries above: the operations are
//! variants of the command enums they already take, so each still has one
//! `pim-app` call site.
//!
//! # Opening a handle
//!
//! [`Pim::open`] takes a store string and [`OpenOpts`] (the bindings' path);
//! [`Pim::open_global`] takes the CLI's global options, so the store,
//! namespace and `--app` binding check resolve as the CLI resolves them.
//! Owner of a `ladybug:` store: [`OpenOpts::owner`] / `GlobalArgs::owner`
//! when the caller supplies one (used as given, not verified; the CLI passes
//! `<its own executable> owner serve`), else the bundled owner of a binding
//! package, verified before use ([`OpenOpts::owner_dir`], else next to the
//! loaded native library). A Rust embedder that is neither the CLI nor a
//! binding package has no bundle and must supply the owner command;
//! without one the open fails with `owner_unavailable` before anything is
//! created. `owner` and `owner_dir` are Rust-only: the Node and Python
//! option objects cannot set them. The actor is used as given; the CLI's
//! environment default is opt-in ([`front::env_actor`]).
//!
//! [`Pim::open`] opens the store at once (a missing store is refused when
//! the handle is opened). [`Pim::open_global`] resolves the store and opens
//! it with the first call, in that call's mode, as the CLI opens a store
//! once per command. [`Pim::app_commands`] keeps the bound app's spec on
//! the handle, so a following app command opens an `edn:` store once, in
//! its row's mode. A handle from [`Pim::open_global`] checks
//! `--compress-on-close` (refused off `edn:`) but leaves the compression
//! to the front end ([`front::compress_on_close`], once per command); a
//! handle from [`Pim::open`] compresses after each successful call.
//!
//! [`Pim::call`] is a raw path outside the one-function-per-operation
//! rule: it hands the open `pim_app::Context` to a closure, for Rust
//! callers and tests that need a context the typed entries do not offer
//! (crates/pim-node/tests/app_verbs.rs and verbs_roundtrip.rs). Front ends
//! do not use it; the CLI does not.
//!
//! # Open modes
//!
//! An `edn:` store is opened per call, in the mode the CLI uses for the
//! same operation: read-only (a shared file lock) for `node_show`,
//! `node_list`, `edge_list`, `ref_list`, `app_show`, `namespace_list`,
//! `graph_mounts`, `guard_show` and app commands whose row reads
//! (`appcmd::open_mode`); create for `init`; existing (the exclusive lock)
//! for every other operation (`compress` runs `pim compress` itself). Other
//! stores (`ladybug:`, `ladybug-memory:`, `offline:`) keep one context,
//! opened once (by [`Pim::open`], or by the first call of a handle from
//! [`Pim::open_global`], in that call's mode); only whether a missing
//! `ladybug:` store is created depends on the mode.
//!
//! # Receipts
//!
//! Only journal-authority LadybugDB stores issue one: `ladybug:` (through
//! its owner) and `ladybug-memory:`. An `edn:` store and `offline:`
//! inspection commit through pim-core's journal-less store, whose commit
//! report carries no receipt, so [`Outcome::receipt`] is always `None`
//! there (the capability manifest's per-backend `receipts` flag says the
//! same). A read or a failed call returns no receipt, and
//! [`Pim::last_command`] is cleared by it. The receipt is handed back by
//! the call itself; this crate does not expose pim-app's thread-local
//! receipt slot. [`Outcome::envelope`] is the CLI's `--json` envelope for
//! the call.
//!
//! # Wire format
//!
//! Every language binding (napi in `pim-node`, pyo3 in `pim-py`) speaks the same
//! JSON shapes across the FFI boundary, so the binding layers stay thin and
//! the wire format is defined once:
//!
//! * a **mutation** is `{"target"?: "<64 hex>", "by"?: "<actor>", "op": <Op>}`
//!   where `<Op>` is pim-core's `"op"`-tagged [`Op`] JSON. For `edge_add` and
//!   `ref_add` the derived `id` (and the edge's `from`) may be omitted; the
//!   store fills them in. The envelope accepts exactly the keys `op`,
//!   `target` and `by`: any other key is refused, `target` must be a string
//!   that parses as a node id and `by` must be a string. An absent key and
//!   JSON `null` mean the same thing (no target, default actor). A refusal is
//!   `invalid_args` and names the key and the mutation's zero-based index in
//!   the batch.
//! * an **apply report** is `{"created": ["<hex>", ...], "iotas": n}`.
//! * a **node** is pim-core's [`Node`] JSON.
//! * a **query** is `{"kind"?, "status"?, "label"?, "ids"?: [..], "props"?: {..}, "limit"?}`;
//!   every present key must match. The result is an array of nodes in id order.
//!   Any other key is refused, and JSON `null` for a key means absent.
//!   `kind`, `status` and `label` are strings; `limit` is a non-negative
//!   number with no fractional part (larger than the store saturates). Each
//!   `props` entry must equal the stored property by JSON equality with no
//!   coercion (`1` does not match `"1"`); `null` matches a property that is
//!   unset or null.

use std::path::{Path, PathBuf};

use pim_app::store::{OpenMode, OpenOptions, Opened, StoreUri, with_store};
use pim_core::{CommandStore, Error, GraphRead, Mutation, Namespace, Node, NodeId, Op, Result};
use serde_json::{Map, Value, json};

pub mod args;
pub mod bundle;
mod doc;
pub mod front;
mod ops;
pub mod owner;
mod verbs;

pub use doc::{DOC_OPS, DocError, DocOpts, doc, doc_value, parse_args};
pub use ops::{
    InitCommit, app_open_mode, capabilities_run, doc_run, graph_export, graph_fork, graph_import,
    namespace_open_mode, prime, status,
};
pub use verbs::{OpenOpts, Outcome, Pim, ReadSession, VERBS, coerce_args};

/// The capability manifest (ADR 0020) for `args` = `{"require-contract"?:
/// N, "require"?: [CAP...]}` (`null` = no requirement); a requirement this
/// build does not meet is `unsupported` (`contract_unsupported: ...`).
pub fn capabilities(args: serde_json::Value) -> pim_core::Result<serde_json::Value> {
    let args: pim_app::capabilities::CapabilitiesArgs = if args.is_null() {
        Default::default()
    } else {
        pim_app::from_value(args)?
    };
    Ok(ops::capabilities_run(&args)?.data)
}

/// The digest of one submitted result (ADR 0020): `kind` is `complete`
/// (with `outputs` / `result`) or `fail` (with `reason`).
pub fn result_digest(
    kind: &str,
    outputs: serde_json::Value,
    result: serde_json::Value,
    reason: Option<&str>,
) -> String {
    let some = |v: serde_json::Value| (!v.is_null()).then_some(v);
    pim_app::process::result_digest(kind, &some(outputs), &some(result), reason)
}

/// A pim store handle (LadybugDB by default) plus a default namespace.
pub struct Facade {
    store: Option<Opened>,
    backend: &'static str,
    read_only: bool,
    ns: Namespace,
}

/// The store URI the low-level [`Facade::open`] path names: `":memory:"`
/// = `ladybug-memory:`, an explicit `scheme:` URI as given, any other
/// string = a persistent LadybugDB store directory (`ladybug:PATH`).
pub fn facade_uri(path: &str) -> Result<StoreUri> {
    if path == ":memory:" || path.is_empty() {
        return Ok(StoreUri::LadybugMemory);
    }
    // Delegate explicit schemes to the app parser, including unknown ones.
    let has_scheme = path.split_once(':').is_some_and(|(scheme, _)| {
        scheme.starts_with(|c: char| c.is_ascii_alphabetic())
            && scheme
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, '+' | '-' | '.'))
            && !Path::new(path).has_root()
    });
    if has_scheme {
        StoreUri::parse(path, &std::env::current_dir()?)
    } else {
        Ok(StoreUri::Ladybug(absolute(Path::new(path))?))
    }
}

fn absolute(p: &Path) -> Result<PathBuf> {
    Ok(if p.is_absolute() {
        p.to_path_buf()
    } else {
        std::env::current_dir()?.join(p)
    })
}

impl Facade {
    /// Open (or create) the store `path` names (see [`facade_uri`]):
    /// `":memory:"` is a LadybugDB store owned by this handle; a directory
    /// path is a persistent LadybugDB store reached through its owner (the
    /// bundled, verified `pim-owner` is started if none is live). `replica` defaults to `"local"`
    /// (this handle's writer replica), `ns` to `"local"`.
    pub fn open(path: &str, replica: Option<&str>, ns: Option<&str>) -> Result<Self> {
        Self::open_with(path, replica, ns, None)
    }

    /// [`Facade::open`] with an explicit bundled-owner directory (Rust
    /// callers only; see [`bundle`]).
    pub fn open_with(
        path: &str,
        replica: Option<&str>,
        ns: Option<&str>,
        owner_dir: Option<&Path>,
    ) -> Result<Self> {
        let uri = facade_uri(path)?;
        let owner = match &uri {
            StoreUri::Ladybug(_) => Some(bundle::owner_command(owner_dir)?),
            _ => None,
        };
        let store = pim_app::store::open_uri_with(
            &uri,
            replica.unwrap_or("local"),
            OpenMode::Create,
            &OpenOptions {
                owner,
                actor: None,
                sidecar_log: false,
            },
        )?;
        Ok(Facade {
            backend: store.backend(),
            read_only: matches!(uri, StoreUri::Offline(_)),
            store: Some(store),
            ns: Namespace::new(ns.unwrap_or("local")),
        })
    }

    /// Backend name (`ladybug`).
    pub fn backend(&self) -> &'static str {
        self.backend
    }

    /// Release the store and any file lock. Repeated calls are harmless.
    pub fn close(&mut self) {
        self.store.take();
    }

    fn closed() -> Error {
        Error::InvalidArgs("store is closed".into())
    }

    /// The default namespace.
    pub fn namespace(&self) -> &str {
        self.ns.as_str()
    }

    fn ns_or_default(&self, ns: Option<&str>) -> Namespace {
        ns.map(Namespace::new).unwrap_or_else(|| self.ns.clone())
    }

    /// Apply a JSON array of mutations atomically. Returns the apply report.
    ///
    /// The whole batch is parsed before the store is touched, so a malformed
    /// mutation anywhere in it (including an envelope refused by
    /// [`parse_mutation`]) writes nothing. Only the envelope is checked here:
    /// this low-level facade bypasses the app layer, so app rules and process
    /// run state (runs, occurrences, attempts and their links) written through
    /// it are not guarded.
    pub fn apply(&mut self, mutations: &Value, ns: Option<&str>) -> Result<Value> {
        let items = mutations
            .as_array()
            .ok_or_else(|| Error::InvalidArgs("mutations must be a JSON array".into()))?;
        let muts = items
            .iter()
            .enumerate()
            .map(|(i, v)| parse_mutation(i, v))
            .collect::<Result<Vec<_>>>()?;
        let ns = self.ns_or_default(ns);
        let store = self.store.as_mut().ok_or_else(Self::closed)?;
        if self.read_only && !muts.is_empty() {
            return Err(Error::Unsupported(
                "read_only: writes need a live store".into(),
            ));
        }
        let report = with_store!(store, s => CommandStore::apply(s, &ns, muts))?;
        Ok(json!({
            "created": report.created.iter().map(NodeId::to_hex).collect::<Vec<_>>(),
            "iotas": report.iotas,
        }))
    }

    /// Convenience: create one node and return its id (hex).
    pub fn create(
        &mut self,
        kind: &str,
        props: Option<&Value>,
        ns: Option<&str>,
    ) -> Result<String> {
        let mut op = Map::new();
        op.insert("op".into(), json!("create"));
        op.insert("kind".into(), json!(kind));
        if let Some(p) = props {
            op.insert("props".into(), p.clone());
        }
        let report = self.apply(&json!([{ "op": Value::Object(op) }]), ns)?;
        report["created"][0]
            .as_str()
            .map(str::to_owned)
            .ok_or_else(|| Error::Internal("create returned no id".into()))
    }

    /// Fetch one node by full hex id.
    pub fn get(&self, id: &str) -> Result<Option<Value>> {
        let id = NodeId::parse(id)?;
        let node = with_store!(self.store.as_ref().ok_or_else(Self::closed)?, s => s.node(&id))?;
        node.as_ref().map(node_json).transpose()
    }

    /// Filter nodes in a namespace. See the module docs for the query shape.
    pub fn query(&self, query: Option<&Value>, ns: Option<&str>) -> Result<Value> {
        let empty = Map::new();
        let q = match query {
            None | Some(Value::Null) => &empty,
            Some(Value::Object(m)) => m,
            Some(_) => return Err(Error::InvalidArgs("query must be a JSON object".into())),
        };
        if let Some(key) = q.keys().find(|k| {
            !matches!(
                k.as_str(),
                "kind" | "status" | "label" | "ids" | "props" | "limit"
            )
        }) {
            return Err(Error::InvalidArgs(format!(
                "query: unknown key {key:?} (expected \"kind\", \"status\", \"label\", \"ids\", \"props\" or \"limit\")"
            )));
        }
        let field = |k: &str| -> Result<Option<&str>> {
            match q.get(k) {
                None | Some(Value::Null) => Ok(None),
                Some(Value::String(s)) => Ok(Some(s.as_str())),
                Some(other) => Err(Error::InvalidArgs(format!(
                    "query: {k:?} must be a string, got {}",
                    json_type(other)
                ))),
            }
        };
        let kind = field("kind")?;
        let status = field("status")?;
        let label = field("label")?;
        let ids: Option<Vec<NodeId>> = match q.get("ids") {
            None | Some(Value::Null) => None,
            Some(Value::Array(a)) => Some(
                a.iter()
                    .map(|v| {
                        v.as_str()
                            .ok_or_else(|| {
                                Error::InvalidArgs("query: \"ids\" must be strings".into())
                            })
                            .and_then(NodeId::parse)
                    })
                    .collect::<Result<_>>()?,
            ),
            Some(_) => return Err(Error::InvalidArgs("query: \"ids\" must be an array".into())),
        };
        let props: Vec<(&String, &Value)> = match q.get("props") {
            None | Some(Value::Null) => Vec::new(),
            Some(Value::Object(m)) => m.iter().collect(),
            Some(_) => {
                return Err(Error::InvalidArgs(
                    "query: \"props\" must be an object".into(),
                ));
            }
        };
        // A whole-valued float is accepted: napi sends a JS integer above
        // u32::MAX as f64, and Python may send `5.0`.
        let limit = match q.get("limit") {
            None | Some(Value::Null) => usize::MAX,
            Some(Value::Number(n)) => match (n.as_u64(), n.as_f64()) {
                (Some(u), _) => usize::try_from(u).unwrap_or(usize::MAX),
                // `as` saturates a float that exceeds usize::MAX.
                (None, Some(f)) if f >= 0.0 && f.fract() == 0.0 => f as usize,
                _ => {
                    return Err(Error::InvalidArgs(format!(
                        "query: \"limit\" must be a non-negative integer, got {n}"
                    )));
                }
            },
            Some(other) => {
                return Err(Error::InvalidArgs(format!(
                    "query: \"limit\" must be a non-negative integer, got {}",
                    json_type(other)
                )));
            }
        };
        let ns = self.ns_or_default(ns);
        let nodes =
            with_store!(self.store.as_ref().ok_or_else(Self::closed)?, s => s.nodes_in(&ns))?;
        let out = nodes
            .iter()
            .filter(|n| !n.tombstoned)
            .filter(|n| kind.is_none_or(|k| n.kind == k))
            .filter(|n| status.is_none_or(|s| n.status == s))
            .filter(|n| label.is_none_or(|l| n.labels.contains(l)))
            .filter(|n| ids.as_ref().is_none_or(|ids| ids.contains(&n.id)))
            .filter(|n| {
                props
                    .iter()
                    .all(|(k, v)| n.props.get(*k).unwrap_or(&Value::Null) == *v)
            })
            .take(limit)
            .map(node_json)
            .collect::<Result<Vec<_>>>()?;
        Ok(Value::Array(out))
    }
}

fn node_json(n: &Node) -> Result<Value> {
    serde_json::to_value(n).map_err(|e| Error::Internal(format!("serialize node: {e}")))
}

/// Parse one wire-format mutation (see module docs). `index` is the
/// mutation's zero-based position in its batch; every refusal names it.
pub fn parse_mutation(index: usize, v: &Value) -> Result<Mutation> {
    let refuse = |msg: String| Error::InvalidArgs(format!("mutation {index}: {msg}"));
    let obj = v
        .as_object()
        .ok_or_else(|| refuse("mutation must be a JSON object".into()))?;
    if let Some(key) = obj
        .keys()
        .find(|k| !matches!(k.as_str(), "op" | "target" | "by"))
    {
        return Err(refuse(format!(
            "unknown key {key:?} (expected \"op\", \"target\" or \"by\")"
        )));
    }
    let target =
        match obj.get("target") {
            None | Some(Value::Null) => None,
            Some(Value::String(s)) => Some(NodeId::parse(s).map_err(|e| {
                refuse(format!("\"target\" is not a node id: {}", error_message(e)))
            })?),
            Some(other) => {
                return Err(refuse(format!(
                    "\"target\" must be a string, got {}",
                    json_type(other)
                )));
            }
        };
    let by = match obj.get("by") {
        None | Some(Value::Null) => None,
        Some(Value::String(s)) => Some(s.clone()),
        Some(other) => {
            return Err(refuse(format!(
                "\"by\" must be a string, got {}",
                json_type(other)
            )));
        }
    };
    let mut op = obj
        .get("op")
        .cloned()
        .ok_or_else(|| refuse("mutation is missing \"op\"".into()))?;
    // Fill the store-derived fields so callers need not send placeholders.
    if let Some(o) = op.as_object_mut() {
        let zero = NodeId::ZERO.to_hex();
        match o.get("op").and_then(Value::as_str) {
            Some("edge_add") => {
                o.entry("id").or_insert_with(|| json!(zero));
                let from = target.map_or_else(|| zero.clone(), |t| t.to_hex());
                o.entry("from").or_insert_with(|| json!(from));
            }
            Some("ref_add") => {
                o.entry("id").or_insert_with(|| json!(zero));
            }
            _ => {}
        }
    }
    let op: Op = serde_json::from_value(op).map_err(|e| refuse(format!("invalid op: {e}")))?;
    Ok(Mutation {
        target,
        by: by.map(Into::into),
        op,
    })
}

/// The message of an `InvalidArgs` error without its variant, for nesting.
fn error_message(e: Error) -> String {
    match e {
        Error::InvalidArgs(m) => m,
        other => other.to_string(),
    }
}

/// The JSON type name of `v`, for refusal messages.
fn json_type(v: &Value) -> &'static str {
    match v {
        Value::Null => "null",
        Value::Bool(_) => "a boolean",
        Value::Number(_) => "a number",
        Value::String(_) => "a string",
        Value::Array(_) => "an array",
        Value::Object(_) => "an object",
    }
}
