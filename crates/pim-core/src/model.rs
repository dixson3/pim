//! Core data model: iotas (journal entries), operations, and the materialized
//! node / edge / reference types.

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::ids::{ActorId, EdgeId, Namespace, NodeId, RefId, ReplicaId};

/// Free-form properties attached to nodes and edges.
pub type Props = BTreeMap<String, serde_json::Value>;

/// Logical timestamp of an iota: `(lamport, replica)`. Its `Ord` is the total
/// order used for last-writer-wins decisions and journal replay.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct Stamp {
    /// Lamport counter.
    pub lamport: u64,
    /// Replica that produced the iota (tie-breaker).
    pub replica: ReplicaId,
}

/// Kind of thing an [`ExternalRef`] points at. Core never resolves these.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum RefKind {
    /// A URL.
    Url,
    /// A filesystem path.
    Path,
    /// Another pim node (possibly in another namespace or store).
    Node,
    /// A VCS commit.
    Commit,
    /// A content-addressed blob.
    Blob,
    /// Anything else, named by the caller.
    Custom(String),
}

/// A pointer from a node to something outside the graph. It is opaque to
/// core: nothing here dereferences `target`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
// Closed journal shape (#21): an unrecognised field is refused, never
// silently dropped, because it may carry identity-bearing data.
#[serde(deny_unknown_fields)]
pub struct ExternalRef {
    /// sha256 of the canonical add iota (see [`Iota`]).
    pub id: RefId,
    /// What kind of target this is.
    pub kind: RefKind,
    /// The pointer itself (URL, path, hash, ...).
    pub target: String,
    /// Optional role of the reference relative to the node (e.g. `"source"`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub role: Option<String>,
}

/// A first-class directed edge between two nodes.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
// Closed journal shape (#21); free-form data belongs in `props`.
#[serde(deny_unknown_fields)]
pub struct Edge {
    /// sha256 of the canonical add iota (see [`Iota`]).
    pub id: EdgeId,
    /// Source node. Equal to the `target` of the iota that added the edge.
    pub from: NodeId,
    /// Destination node.
    pub to: NodeId,
    /// Edge type, e.g. `"blocks"`, `"parent"`.
    #[serde(rename = "type")]
    pub ty: String,
    /// Free-form edge properties.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub props: Props,
}

/// A comment attached to a node.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct Comment {
    /// Logical timestamp of the comment iota; comments are ordered by it.
    pub stamp: Stamp,
    /// Wall-clock time of the comment iota (unix ms, display only).
    pub at: i64,
    /// Actor who wrote the comment.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub by: Option<ActorId>,
    /// Comment text.
    pub body: String,
}

/// An operation applied to a node. Serialized with an `"op"` tag in
/// snake_case, e.g. `{"op":"set","field":"title","value":"x"}`.
///
/// Internal tagging requires every variant payload to be a map, so the
/// label / remove variants carry their single value as a named field
/// (`{"op":"label_add","label":"x"}`, `{"op":"edge_remove","id":".."}`).
/// `EdgeAdd` / `RefAdd` flatten the edge / ref fields next to the tag.
///
/// Decoding is closed (#21): an unrecognised field on any variant is an
/// error (see the manual `Deserialize` impl). The wire form is unchanged.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(tag = "op", rename_all = "snake_case")]
pub enum Op {
    /// Create a node of `kind` with initial `props`.
    Create {
        /// Node kind, e.g. `"issue"`, `"rule"`.
        kind: String,
        /// Initial properties.
        #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
        props: Props,
    },
    /// Set one property. Merge behaviour is governed by the
    /// [`MergeTable`](crate::merge::MergeTable) entry for `field`.
    Set {
        /// Property name.
        field: String,
        /// New value.
        value: serde_json::Value,
    },
    /// Close the node (status becomes `"closed"`).
    Close {
        /// Why the node was closed.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        reason: Option<String>,
    },
    /// Reopen a closed node (status becomes `"open"`).
    Reopen,
    /// Mark the node deleted. Tombstoned nodes reject further operations.
    Tombstone,
    /// Add an outgoing edge. The iota target is the edge's `from` node.
    EdgeAdd(Edge),
    /// Remove an outgoing edge by id. The iota target is the edge's `from`.
    EdgeRemove {
        /// Edge to remove.
        id: EdgeId,
    },
    /// Add a label.
    LabelAdd {
        /// Label text.
        label: String,
    },
    /// Remove a label.
    LabelRemove {
        /// Label text.
        label: String,
    },
    /// Attach an external reference.
    RefAdd(ExternalRef),
    /// Detach an external reference by id.
    RefRemove {
        /// Reference to remove.
        id: RefId,
    },
    /// Append a comment.
    Comment {
        /// Comment text.
        body: String,
    },
    /// Resolve a gate on the node (records who resolved it).
    GateResolve {
        /// Resolver.
        by: ActorId,
    },
}

/// Decode-only mirror of [`Op`] with closed shapes (#21). Unit variants are
/// empty struct variants so `deny_unknown_fields` applies to them;
/// `EdgeAdd` / `RefAdd` rely on the closed [`Edge`] / [`ExternalRef`].
/// `props` and `Set.value` stay arbitrary JSON.
#[derive(Deserialize)]
#[serde(tag = "op", rename_all = "snake_case", deny_unknown_fields)]
enum OpWire {
    Create {
        kind: String,
        #[serde(default)]
        props: Props,
    },
    Set {
        field: String,
        value: serde_json::Value,
    },
    Close {
        #[serde(default)]
        reason: Option<String>,
    },
    Reopen {},
    Tombstone {},
    EdgeAdd(Edge),
    EdgeRemove {
        id: EdgeId,
    },
    LabelAdd {
        label: String,
    },
    LabelRemove {
        label: String,
    },
    RefAdd(ExternalRef),
    RefRemove {
        id: RefId,
    },
    Comment {
        body: String,
    },
    GateResolve {
        by: ActorId,
    },
}

impl<'de> Deserialize<'de> for Op {
    /// Closed decode through [`OpWire`]: serde's internally tagged unit
    /// variants would otherwise ignore extra fields.
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        OpWire::deserialize(d).map(Op::from)
    }
}

impl From<OpWire> for Op {
    fn from(w: OpWire) -> Self {
        match w {
            OpWire::Create { kind, props } => Op::Create { kind, props },
            OpWire::Set { field, value } => Op::Set { field, value },
            OpWire::Close { reason } => Op::Close { reason },
            OpWire::Reopen {} => Op::Reopen,
            OpWire::Tombstone {} => Op::Tombstone,
            OpWire::EdgeAdd(e) => Op::EdgeAdd(e),
            OpWire::EdgeRemove { id } => Op::EdgeRemove { id },
            OpWire::LabelAdd { label } => Op::LabelAdd { label },
            OpWire::LabelRemove { label } => Op::LabelRemove { label },
            OpWire::RefAdd(r) => Op::RefAdd(r),
            OpWire::RefRemove { id } => Op::RefRemove { id },
            OpWire::Comment { body } => Op::Comment { body },
            OpWire::GateResolve { by } => Op::GateResolve { by },
        }
    }
}

impl Op {
    /// True for [`Op::Create`].
    pub fn is_create(&self) -> bool {
        matches!(self, Op::Create { .. })
    }
}

/// One journal entry: an operation on one node, stamped with a logical and a
/// wall-clock time.
///
/// # Content ids and the canonical form
///
/// [`NodeId`], [`EdgeId`] and [`RefId`] are the sha256 of the *canonical
/// form* of the iota that created the entity:
///
/// * the iota is converted to JSON with the `at` field **excluded** (it is
///   display-only and may differ between replicas);
/// * the id being derived is replaced by the all-zero id: for `Create` the
///   `target` is zeroed, for `EdgeAdd` the embedded `edge.id` is zeroed, for
///   `RefAdd` the embedded `ref.id` is zeroed;
/// * object keys are sorted (recursively), there is no whitespace, and
///   strings/numbers use `serde_json`'s default escaping and formatting.
///
/// Concretely the hashed text for a create looks like
/// `{"by":"alice","lamport":1,"ns":"local","op":{"kind":"issue","op":"create",
/// "props":{...}},"replica":"local","target":"000...0"}`.
/// The `"op"` tag inside the operation keeps the three id kinds from
/// colliding. Because `(lamport, replica)` is unique per journal, two
/// different creates never hash to the same id. See [`Iota::canonical_bytes`]
/// and [`Iota::content_id`].
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
// Closed journal envelope (#21).
#[serde(deny_unknown_fields)]
pub struct Iota {
    /// Lamport counter of the producing replica.
    pub lamport: u64,
    /// Producing replica.
    pub replica: ReplicaId,
    /// Wall-clock time, unix milliseconds. Display only; excluded from ids.
    pub at: i64,
    /// Namespace the iota belongs to.
    pub ns: Namespace,
    /// The node the operation applies to. For `Create`, the id of the node
    /// being created (derived from this iota).
    pub target: NodeId,
    /// Actor on whose behalf the operation was written.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub by: Option<ActorId>,
    /// The operation.
    pub op: Op,
}

/// Serialization shape used for hashing: [`Iota`] minus `at`.
#[derive(Serialize)]
struct HashInput<'a> {
    lamport: u64,
    replica: &'a ReplicaId,
    ns: &'a Namespace,
    target: &'a NodeId,
    #[serde(skip_serializing_if = "Option::is_none")]
    by: &'a Option<ActorId>,
    op: &'a Op,
}

impl Iota {
    /// Logical timestamp `(lamport, replica)`.
    pub fn stamp(&self) -> Stamp {
        Stamp {
            lamport: self.lamport,
            replica: self.replica.clone(),
        }
    }

    /// Canonical bytes of this iota as described in the type-level docs,
    /// *exactly as the fields are* (no zeroing is applied here).
    pub fn canonical_bytes(&self) -> Vec<u8> {
        let input = HashInput {
            lamport: self.lamport,
            replica: &self.replica,
            ns: &self.ns,
            target: &self.target,
            by: &self.by,
            op: &self.op,
        };
        let value = serde_json::to_value(&input).expect("iota is always serializable");
        let mut out = String::new();
        canonical_json(&value, &mut out);
        out.into_bytes()
    }

    /// sha256 of [`Iota::canonical_bytes`] with the id-under-derivation
    /// zeroed (see the type-level docs). Returns the raw digest; callers wrap
    /// it in the appropriate id type.
    pub fn content_id(&self) -> [u8; 32] {
        let mut zeroed = self.clone();
        match &mut zeroed.op {
            Op::Create { .. } => zeroed.target = NodeId::ZERO,
            Op::EdgeAdd(edge) => edge.id = EdgeId::ZERO,
            Op::RefAdd(r) => r.id = RefId::ZERO,
            _ => {}
        }
        let digest = Sha256::digest(zeroed.canonical_bytes());
        digest.into()
    }

    /// Derive the [`NodeId`] for a `Create` iota.
    pub fn derived_node_id(&self) -> NodeId {
        NodeId::from_bytes(self.content_id())
    }

    /// Derive the [`EdgeId`] for an `EdgeAdd` iota.
    pub fn derived_edge_id(&self) -> EdgeId {
        EdgeId::from_bytes(self.content_id())
    }

    /// Derive the [`RefId`] for a `RefAdd` iota.
    pub fn derived_ref_id(&self) -> RefId {
        RefId::from_bytes(self.content_id())
    }
}

/// Write `value` as canonical JSON: sorted object keys, no whitespace.
pub fn canonical_json(value: &serde_json::Value, out: &mut String) {
    use serde_json::Value;
    match value {
        Value::Object(map) => {
            let mut entries: Vec<(&String, &Value)> = map.iter().collect();
            entries.sort_by(|a, b| a.0.cmp(b.0));
            out.push('{');
            for (i, (k, v)) in entries.into_iter().enumerate() {
                if i > 0 {
                    out.push(',');
                }
                out.push_str(&serde_json::to_string(k).expect("string is serializable"));
                out.push(':');
                canonical_json(v, out);
            }
            out.push('}');
        }
        Value::Array(items) => {
            out.push('[');
            for (i, v) in items.iter().enumerate() {
                if i > 0 {
                    out.push(',');
                }
                canonical_json(v, out);
            }
            out.push(']');
        }
        scalar => out.push_str(&serde_json::to_string(scalar).expect("scalar is serializable")),
    }
}

/// Node status while open.
pub const STATUS_OPEN: &str = "open";
/// Node status after a `Close`.
pub const STATUS_CLOSED: &str = "closed";

/// A materialized node: the result of folding every iota targeting it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct Node {
    /// Node id.
    pub id: NodeId,
    /// Namespace.
    pub ns: Namespace,
    /// Node kind.
    pub kind: String,
    /// `"open"` (default) or `"closed"`.
    pub status: String,
    /// Labels.
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    pub labels: BTreeSet<String>,
    /// Properties.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub props: Props,
    /// Outgoing edges, sorted by edge id.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub edges_out: Vec<Edge>,
    /// External references, sorted by ref id.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub refs: Vec<ExternalRef>,
    /// Comments, ordered by stamp.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub comments: Vec<Comment>,
    /// Wall-clock time of the create iota (unix ms).
    pub created_at: i64,
    /// Wall-clock time of the latest iota folded into the node (unix ms):
    /// the greatest `at` over its create, prop, label, edge, ref, comment,
    /// gate, close, reopen and tombstone iotas (#63).
    #[serde(default)]
    pub updated_at: i64,
    /// Wall-clock time of the winning close iota, if closed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub closed_at: Option<i64>,
    /// Reason given by the winning close iota, if closed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub close_reason: Option<String>,
    /// True once a `Tombstone` has been folded.
    #[serde(default)]
    pub tombstoned: bool,
    /// Actors that resolved a gate on this node, in stamp order.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub gate_resolved_by: Vec<ActorId>,
}

impl Node {
    /// A node skeleton with no content yet. Used by the materializer when an
    /// iota for a node arrives before its create.
    pub fn skeleton(id: NodeId, ns: Namespace) -> Self {
        Node {
            id,
            ns,
            kind: String::new(),
            status: STATUS_OPEN.to_string(),
            labels: BTreeSet::new(),
            props: Props::new(),
            edges_out: Vec::new(),
            refs: Vec::new(),
            comments: Vec::new(),
            created_at: 0,
            updated_at: 0,
            closed_at: None,
            close_reason: None,
            tombstoned: false,
            gate_resolved_by: Vec::new(),
        }
    }

    /// True if status is `"open"`.
    pub fn is_open(&self) -> bool {
        self.status == STATUS_OPEN
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn create_iota() -> Iota {
        Iota {
            lamport: 1,
            replica: ReplicaId::new("r1"),
            at: 1_700_000_000_000,
            ns: Namespace::default(),
            target: NodeId::ZERO,
            by: Some(ActorId::new("alice")),
            op: Op::Create {
                kind: "issue".into(),
                props: Props::from([("title".to_string(), json!("hello"))]),
            },
        }
    }

    #[test]
    fn canonical_form_is_sorted_and_excludes_at() {
        let iota = create_iota();
        let text = String::from_utf8(iota.canonical_bytes()).unwrap();
        assert_eq!(
            text,
            format!(
                "{{\"by\":\"alice\",\"lamport\":1,\"ns\":\"local\",\"op\":{{\"kind\":\"issue\",\"op\":\"create\",\"props\":{{\"title\":\"hello\"}}}},\"replica\":\"r1\",\"target\":\"{}\"}}",
                "0".repeat(64)
            )
        );
        let mut later = iota.clone();
        later.at += 5;
        assert_eq!(later.content_id(), iota.content_id());
    }

    #[test]
    fn node_id_ignores_target_but_depends_on_content() {
        let iota = create_iota();
        let id = iota.derived_node_id();
        let mut with_target = iota.clone();
        with_target.target = id;
        assert_eq!(with_target.derived_node_id(), id);

        let mut other = iota.clone();
        other.lamport = 2;
        assert_ne!(other.derived_node_id(), id);
        let mut other_ns = iota.clone();
        other_ns.ns = Namespace::new("work");
        assert_ne!(other_ns.derived_node_id(), id);
    }

    #[test]
    fn edge_and_ref_ids_zero_embedded_id() {
        let from = NodeId::from_bytes([1; 32]);
        let to = NodeId::from_bytes([2; 32]);
        let mut iota = create_iota();
        iota.target = from;
        iota.op = Op::EdgeAdd(Edge {
            id: EdgeId::ZERO,
            from,
            to,
            ty: "blocks".into(),
            props: Props::new(),
        });
        let eid = iota.derived_edge_id();
        if let Op::EdgeAdd(e) = &mut iota.op {
            e.id = eid;
        }
        assert_eq!(iota.derived_edge_id(), eid);

        iota.op = Op::RefAdd(ExternalRef {
            id: RefId::ZERO,
            kind: RefKind::Url,
            target: "https://example.com".into(),
            role: None,
        });
        let rid = iota.derived_ref_id();
        assert_ne!(rid.as_bytes(), eid.as_bytes());
    }

    #[test]
    fn op_serde_tagging() {
        let op = Op::Set {
            field: "title".into(),
            value: json!("x"),
        };
        assert_eq!(
            serde_json::to_value(&op).unwrap(),
            json!({"op":"set","field":"title","value":"x"})
        );
        assert_eq!(
            serde_json::to_value(Op::Reopen).unwrap(),
            json!({"op":"reopen"})
        );
        let r = Op::RefAdd(ExternalRef {
            id: RefId::ZERO,
            kind: RefKind::Custom("jira".into()),
            target: "PIM-1".into(),
            role: Some("tracks".into()),
        });
        let v = serde_json::to_value(&r).unwrap();
        assert_eq!(v["op"], "ref_add");
        assert_eq!(v["kind"], json!({"custom": "jira"}));
        let back: Op = serde_json::from_value(v).unwrap();
        assert_eq!(back, r);
        let la = Op::LabelAdd { label: "x".into() };
        assert_eq!(
            serde_json::to_value(&la).unwrap(),
            json!({"op":"label_add","label":"x"})
        );
        let er = Op::EdgeRemove { id: EdgeId::ZERO };
        let v = serde_json::to_value(&er).unwrap();
        assert_eq!(v["op"], "edge_remove");
        let rt: Op = serde_json::from_value(v).unwrap();
        assert_eq!(rt, er);
    }

    #[test]
    fn iota_serde_roundtrip() {
        let iota = create_iota();
        let text = serde_json::to_string(&iota).unwrap();
        let back: Iota = serde_json::from_str(&text).unwrap();
        assert_eq!(back, iota);
    }
}
