//! Binding-neutral JSON facade.
//!
//! Two layers live here, both free of napi so `pim-py` can reuse them:
//!
//! * [`Pim`] (in `verbs`) — the envelope mirror over `pim-app`: generic
//!   verbs, app commands and builtins against LadybugDB stores (`ladybug:`,
//!   `ladybug-memory:`), an `edn:` file store or read-only `offline:`
//!   inspection,
//!   each returning the CLI's `--json` `data` value.
//! * [`doc`] (in `doc`) — PIM EDN document operations, the mirror of
//!   `pim --json doc ...`: strict JSON arguments, the CLI's `data`, and the
//!   CLI's error envelope body ([`DocError`]). Store-free (files only).
//! * [`Facade`] — the original low-level API (raw mutations, point reads,
//!   simple queries), now over LadybugDB: `":memory:"` is a store owned by
//!   the handle, a path (or `ladybug:PATH`) is a persistent store reached
//!   through its owner (described below).
//! * [`bundle`] — the bundled, verified owner executable of an installed
//!   package and the binding's native identity.
//!
//! Every language binding (napi here, pyo3 in `pim-py`) speaks the same
//! JSON shapes across the FFI boundary, so the binding layers stay thin and
//! the wire format is defined once:
//!
//! * a **mutation** is `{"target"?: "<64 hex>", "by"?: "<actor>", "op": <Op>}`
//!   where `<Op>` is pim-core's `"op"`-tagged [`Op`] JSON. For `edge_add` and
//!   `ref_add` the derived `id` (and the edge's `from`) may be omitted; the
//!   store fills them in.
//! * an **apply report** is `{"created": ["<hex>", ...], "iotas": n}`.
//! * a **node** is pim-core's [`Node`] JSON.
//! * a **query** is `{"kind"?, "status"?, "label"?, "ids"?: [..], "props"?: {..}, "limit"?}`;
//!   every present key must match. The result is an array of nodes in id order.

use std::path::{Path, PathBuf};

use pim_app::store::{OpenMode, OpenOptions, Opened, StoreUri, with_store};
use pim_core::{CommandStore, Error, GraphRead, Mutation, Namespace, Node, NodeId, Op, Result};
use serde_json::{Map, Value, json};

pub mod bundle;
mod doc;
mod verbs;

pub use doc::{DOC_OPS, DocError, DocOpts, doc, doc_value, parse_args};
pub use verbs::{OpenOpts, Pim, ReadSession, VERBS, coerce_args};

/// The capability manifest (ADR 0020) for `args` = `{"require-contract"?:
/// N, "require"?: [CAP...]}` (`null` = no requirement); a requirement this
/// build does not meet is `unsupported` (`contract_unsupported: ...`).
pub fn capabilities(args: serde_json::Value) -> pim_core::Result<serde_json::Value> {
    let args: pim_app::capabilities::CapabilitiesArgs = if args.is_null() {
        Default::default()
    } else {
        pim_app::from_value(args)?
    };
    Ok(pim_app::capabilities::run(&args)?.0)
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
    /// This low-level facade is an unvalidated raw path (as with #47): it
    /// bypasses the app layer, so process run state (runs, occurrences,
    /// attempts and their links) written through it is not guarded.
    pub fn apply(&mut self, mutations: &Value, ns: Option<&str>) -> Result<Value> {
        let items = mutations
            .as_array()
            .ok_or_else(|| Error::InvalidArgs("mutations must be a JSON array".into()))?;
        let muts = items
            .iter()
            .map(parse_mutation)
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
        let field = |k: &str| q.get(k).and_then(Value::as_str);
        let kind = field("kind");
        let status = field("status");
        let label = field("label");
        let ids: Option<Vec<NodeId>> = match q.get("ids") {
            None | Some(Value::Null) => None,
            Some(Value::Array(a)) => Some(
                a.iter()
                    .map(|v| {
                        v.as_str()
                            .ok_or_else(|| Error::InvalidArgs("ids must be strings".into()))
                            .and_then(NodeId::parse)
                    })
                    .collect::<Result<_>>()?,
            ),
            Some(_) => return Err(Error::InvalidArgs("ids must be an array".into())),
        };
        let props: Vec<(&String, &Value)> = match q.get("props") {
            None | Some(Value::Null) => Vec::new(),
            Some(Value::Object(m)) => m.iter().collect(),
            Some(_) => return Err(Error::InvalidArgs("props must be an object".into())),
        };
        let limit = q
            .get("limit")
            .and_then(Value::as_u64)
            .map_or(usize::MAX, |n| usize::try_from(n).unwrap_or(usize::MAX));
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

/// Parse one wire-format mutation (see module docs).
pub fn parse_mutation(v: &Value) -> Result<Mutation> {
    let obj = v
        .as_object()
        .ok_or_else(|| Error::InvalidArgs("mutation must be a JSON object".into()))?;
    let target = obj
        .get("target")
        .and_then(Value::as_str)
        .map(NodeId::parse)
        .transpose()?;
    let by = obj.get("by").and_then(Value::as_str).map(str::to_owned);
    let mut op = obj
        .get("op")
        .cloned()
        .ok_or_else(|| Error::InvalidArgs("mutation is missing \"op\"".into()))?;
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
    let op: Op =
        serde_json::from_value(op).map_err(|e| Error::InvalidArgs(format!("invalid op: {e}")))?;
    Ok(Mutation {
        target,
        by: by.map(Into::into),
        op,
    })
}
