//! Binding-neutral JSON facade.
//!
//! Two layers live here, both free of napi so `pim-py` can reuse them:
//!
//! * [`Pim`] (in `verbs`) — the envelope mirror over `pim-app`: generic
//!   verbs, app commands and builtins against `sqlite:` or `git:` stores,
//!   each returning the CLI's `--json` `data` value.
//! * [`doc`] (in `doc`) — PIM EDN document operations, the mirror of
//!   `pim --json doc ...`: strict JSON arguments, the CLI's `data`, and the
//!   CLI's error envelope body ([`DocError`]). Store-free (files only).
//! * [`Facade`] — the original low-level API over `Store<SqliteJournal>`
//!   (kept for compatibility; described below).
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
//! * a **query** is `{"kind"?, "status"?, "label"?, "ids"?: [..], "limit"?}`;
//!   every present key must match. The result is an array of nodes in id order.

use std::path::Path;

use pim_core::{Error, Mutation, Namespace, Node, NodeId, Op, ReplicaId, Result, Store};
use pim_sqlite::SqliteJournal;
use serde_json::{Map, Value, json};

mod doc;
mod verbs;

pub use doc::{DOC_OPS, DocError, DocOpts, doc, doc_value, parse_args};
pub use verbs::{OpenOpts, Pim, VERBS, coerce_args};

/// A SQLite-backed pim store plus a default namespace.
pub struct Facade {
    store: Store<SqliteJournal>,
    ns: Namespace,
}

impl Facade {
    /// Open (or create) a SQLite store at `path`; `":memory:"` opens an
    /// in-memory store. `replica` defaults to `"local"`, `ns` to `"local"`.
    pub fn open(path: &str, replica: Option<&str>, ns: Option<&str>) -> Result<Self> {
        let journal = if path == ":memory:" {
            SqliteJournal::in_memory()?
        } else {
            SqliteJournal::open(Path::new(path))?
        };
        let store = Store::open(journal, ReplicaId::new(replica.unwrap_or("local")))?;
        Ok(Facade {
            store,
            ns: Namespace::new(ns.unwrap_or("local")),
        })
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
        let report = self.store.apply(&ns, muts)?;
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
        self.store.get(&id).map(node_json).transpose()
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
        let limit = q
            .get("limit")
            .and_then(Value::as_u64)
            .map_or(usize::MAX, |n| usize::try_from(n).unwrap_or(usize::MAX));
        let ns = self.ns_or_default(ns);
        let out = self
            .store
            .nodes(&ns)
            .filter(|n| !n.tombstoned)
            .filter(|n| kind.is_none_or(|k| n.kind == k))
            .filter(|n| status.is_none_or(|s| n.status == s))
            .filter(|n| label.is_none_or(|l| n.labels.contains(l)))
            .filter(|n| ids.as_ref().is_none_or(|ids| ids.contains(&n.id)))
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
