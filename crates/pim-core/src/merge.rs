//! Merge policies and the in-memory materializer ([`Projection`]).
//!
//! Every decision in the fold is keyed on the iota's [`Stamp`]
//! `(lamport, replica)`, never on arrival order, so folding the same set of
//! iotas in any order converges on the same projection.

use std::collections::{BTreeMap, BTreeSet};

use serde_json::Value;

use crate::ids::{ActorId, EdgeId, NodeId, RefId};
use crate::model::{Comment, Edge, Iota, Node, Op, STATUS_CLOSED, STATUS_OPEN, Stamp};

/// How concurrent / repeated `Set`s of one field combine.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Merge {
    /// Last writer (highest stamp) wins.
    Lww,
    /// Array values are unioned (deduplicated, order by canonical JSON);
    /// non-array values fall back to [`Merge::Lww`].
    Union,
    /// Numeric values keep the maximum; non-numeric values fall back to
    /// [`Merge::Lww`].
    Max,
}

/// Field name -> merge policy, defaulting to [`Merge::Lww`].
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct MergeTable {
    fields: BTreeMap<String, Merge>,
}

impl MergeTable {
    /// Empty table: every field is LWW.
    pub fn new() -> Self {
        Self::default()
    }

    /// Set the policy for `field`.
    pub fn with(mut self, field: impl Into<String>, merge: Merge) -> Self {
        self.fields.insert(field.into(), merge);
        self
    }

    /// Set the policy for `field` in place.
    pub fn set(&mut self, field: impl Into<String>, merge: Merge) {
        self.fields.insert(field.into(), merge);
    }

    /// Policy for `field` (default [`Merge::Lww`]).
    pub fn policy(&self, field: &str) -> Merge {
        self.fields.get(field).copied().unwrap_or(Merge::Lww)
    }
}

/// Something that folds iotas into a materialized view.
pub trait Materializer {
    /// Fold one iota. Folding is total: an iota is never rejected here
    /// (validation happens in [`crate::store::Store::apply`] before the
    /// journal is written).
    fn fold(&mut self, iota: &Iota, policy: &MergeTable);
}

/// Per-node merge bookkeeping: the deterministic reducer's complete hidden
/// state. Not part of the public [`Node`] view, but a storage backend must
/// persist it exactly (and compare it in parity checks): together with the
/// visible [`Node`] it is everything [`reduce`] reads and writes, so a
/// backend that stores [`NodeRecord`]s and applies [`reduce`] converges on
/// the same state as [`Projection`] for the same set of iotas.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct NodeMergeState {
    /// Stamp of the winning create iota, if seen.
    pub created: Option<Stamp>,
    /// Last-writer stamp per property.
    pub field_stamps: BTreeMap<String, Stamp>,
    /// Last-writer stamp for status (close / reopen).
    pub status_stamp: Option<Stamp>,
    /// Per-label last-writer stamp and liveness.
    pub labels: BTreeMap<String, (Stamp, bool)>,
    /// Per-edge last-writer stamp and liveness (tombstoned edges stay here).
    pub edges: BTreeMap<EdgeId, (Stamp, bool)>,
    /// Per-ref last-writer stamp and liveness.
    pub refs: BTreeMap<RefId, (Stamp, bool)>,
    /// Stamps of folded comments (dedup on replay).
    pub comments: BTreeSet<Stamp>,
    /// Folded gate resolutions by stamp.
    pub gates: BTreeMap<Stamp, ActorId>,
}

/// One node's complete reducer state: the visible [`Node`] plus its hidden
/// [`NodeMergeState`]. A record exists as soon as any iota targeting the
/// node has been folded; it is a *skeleton* (not visible through
/// [`Projection::get`] or [`crate::read::GraphRead::node`]) until a create
/// has been folded.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NodeRecord {
    /// Visible node state (for a skeleton: [`Node::skeleton`] plus whatever
    /// non-create iotas have been folded).
    pub node: Node,
    /// Hidden merge state.
    pub state: NodeMergeState,
}

impl NodeRecord {
    /// An empty skeleton record for `id` in `ns`.
    pub fn skeleton(id: NodeId, ns: crate::ids::Namespace) -> Self {
        NodeRecord {
            node: Node::skeleton(id, ns),
            state: NodeMergeState::default(),
        }
    }

    /// True once a create has been folded.
    pub fn is_created(&self) -> bool {
        self.state.created.is_some()
    }

    /// The node, if it is visible (created).
    pub fn visible(&self) -> Option<&Node> {
        self.is_created().then_some(&self.node)
    }
}

/// A change to the derived incoming-edge index produced by [`reduce`]. The
/// index is fully derivable from the live `edges_out` of every record;
/// backends that keep a native adjacency structure apply these deltas.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum AdjacencyChange {
    /// Live edge `from -> to` with id `id` was inserted (or replaced).
    /// When a replacement moves the edge to a new `to`, it is preceded by a
    /// [`AdjacencyChange::Remove`] for the old destination.
    Insert {
        /// Owning (source) node.
        from: NodeId,
        /// Target node.
        to: NodeId,
        /// Edge id.
        id: EdgeId,
    },
    /// Live edge `from -> to` with id `id` was removed.
    Remove {
        /// Owning (source) node.
        from: NodeId,
        /// Target node.
        to: NodeId,
        /// Edge id.
        id: EdgeId,
    },
}

/// What [`reduce`] did.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Reduction {
    /// Adjacency changes to apply to the incoming-edge index, in order.
    /// Empty when the index is unchanged; one change for an insert or a
    /// removal; a `Remove` of the old destination followed by an `Insert`
    /// of the new one when a winning `EdgeAdd` replaces a live edge with a
    /// different `to` (#14).
    pub adjacency: Vec<AdjacencyChange>,
}

/// The deterministic, backend-independent reducer: fold `iota` into the
/// target's `record` (create it with [`NodeRecord::skeleton`] when absent).
///
/// Every decision is keyed on the iota's [`Stamp`], never arrival order, so
/// reducing the same set of iotas in any order converges. Reduction is
/// total: validation happens before an iota is journaled
/// ([`crate::store::admit`]); replayed history is never rejected here.
pub fn reduce(record: &mut NodeRecord, iota: &Iota, policy: &MergeTable) -> Reduction {
    let stamp = iota.stamp();
    let NodeRecord { node, state: meta } = record;
    let mut out = Reduction::default();
    // Last-modified time: a maximum, so it is the same in any fold order.
    node.updated_at = node.updated_at.max(iota.at);
    match &iota.op {
        Op::Create { kind, props } => {
            if !wins(meta.created.as_ref(), &stamp) {
                return out;
            }
            meta.created = Some(stamp.clone());
            node.kind = kind.clone();
            node.created_at = iota.at;
            node.ns = iota.ns.clone();
            for (field, value) in props {
                let cur = meta.field_stamps.get(field);
                if wins(cur, &stamp) {
                    node.props.insert(field.clone(), value.clone());
                    meta.field_stamps.insert(field.clone(), stamp.clone());
                }
            }
        }
        Op::Set { field, value } => {
            let merge = policy.policy(field);
            let cur = meta.field_stamps.get(field);
            match merge {
                Merge::Lww => {
                    if wins(cur, &stamp) {
                        // A null write unsets the prop: the key is removed
                        // and the stamp kept, so the unset wins or loses
                        // like any other write (#65).
                        if value.is_null() {
                            node.props.remove(field);
                        } else {
                            node.props.insert(field.clone(), value.clone());
                        }
                        meta.field_stamps.insert(field.clone(), stamp);
                    }
                }
                Merge::Union | Merge::Max => {
                    // Commutative policies: apply regardless of stamp
                    // order, but keep the field stamp monotonic.
                    let merged = merge_value(merge, node.props.get(field), value.clone());
                    node.props.insert(field.clone(), merged);
                    if wins(cur, &stamp) {
                        meta.field_stamps.insert(field.clone(), stamp);
                    }
                }
            }
        }
        Op::Close { reason } => {
            if wins(meta.status_stamp.as_ref(), &stamp) {
                meta.status_stamp = Some(stamp);
                node.status = STATUS_CLOSED.to_string();
                node.closed_at = Some(iota.at);
                node.close_reason = reason.clone();
            }
        }
        Op::Reopen => {
            if wins(meta.status_stamp.as_ref(), &stamp) {
                meta.status_stamp = Some(stamp);
                node.status = STATUS_OPEN.to_string();
                node.closed_at = None;
                node.close_reason = None;
            }
        }
        Op::Tombstone => {
            node.tombstoned = true;
        }
        Op::EdgeAdd(edge) => {
            let cur = meta.edges.get(&edge.id).map(|(s, _)| s);
            if !wins(cur, &stamp) {
                return out;
            }
            meta.edges.insert(edge.id, (stamp, true));
            match node.edges_out.binary_search_by(|e| e.id.cmp(&edge.id)) {
                Ok(i) => {
                    let old = std::mem::replace(&mut node.edges_out[i], edge.clone());
                    // A replacement that moves the edge leaves no entry
                    // under the old destination (#14).
                    if old.to != edge.to {
                        out.adjacency.push(AdjacencyChange::Remove {
                            from: iota.target,
                            to: old.to,
                            id: edge.id,
                        });
                    }
                }
                Err(i) => node.edges_out.insert(i, edge.clone()),
            }
            out.adjacency.push(AdjacencyChange::Insert {
                from: iota.target,
                to: edge.to,
                id: edge.id,
            });
        }
        Op::EdgeRemove { id } => {
            let cur = meta.edges.get(id).map(|(s, _)| s);
            if !wins(cur, &stamp) {
                return out;
            }
            meta.edges.insert(*id, (stamp, false));
            if let Ok(i) = node.edges_out.binary_search_by(|e| e.id.cmp(id)) {
                let edge = node.edges_out.remove(i);
                out.adjacency.push(AdjacencyChange::Remove {
                    from: iota.target,
                    to: edge.to,
                    id: *id,
                });
            }
        }
        Op::LabelAdd { label } => {
            let cur = meta.labels.get(label).map(|(s, _)| s);
            if wins(cur, &stamp) {
                meta.labels.insert(label.clone(), (stamp, true));
                node.labels.insert(label.clone());
            }
        }
        Op::LabelRemove { label } => {
            let cur = meta.labels.get(label).map(|(s, _)| s);
            if wins(cur, &stamp) {
                meta.labels.insert(label.clone(), (stamp, false));
                node.labels.remove(label);
            }
        }
        Op::RefAdd(r) => {
            let cur = meta.refs.get(&r.id).map(|(s, _)| s);
            if !wins(cur, &stamp) {
                return out;
            }
            meta.refs.insert(r.id, (stamp, true));
            match node.refs.binary_search_by(|x| x.id.cmp(&r.id)) {
                Ok(i) => node.refs[i] = r.clone(),
                Err(i) => node.refs.insert(i, r.clone()),
            }
        }
        Op::RefRemove { id } => {
            let cur = meta.refs.get(id).map(|(s, _)| s);
            if !wins(cur, &stamp) {
                return out;
            }
            meta.refs.insert(*id, (stamp, false));
            if let Ok(i) = node.refs.binary_search_by(|x| x.id.cmp(id)) {
                node.refs.remove(i);
            }
        }
        Op::Comment { body } => {
            if !meta.comments.insert(stamp.clone()) {
                return out;
            }
            let comment = Comment {
                stamp: stamp.clone(),
                at: iota.at,
                by: iota.by.clone(),
                body: body.clone(),
            };
            let i = node
                .comments
                .binary_search_by(|c| c.stamp.cmp(&stamp))
                .unwrap_or_else(|i| i);
            node.comments.insert(i, comment);
        }
        Op::GateResolve { by } => {
            meta.gates.insert(stamp, by.clone());
            node.gate_resolved_by = meta.gates.values().cloned().collect();
        }
    }
    out
}

/// In-memory materialized graph: the reference implementation of the
/// reducer state ([`NodeRecord`]s) plus the derived incoming-edge index.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Projection {
    records: BTreeMap<NodeId, NodeRecord>,
    /// `to` -> set of `(from, edge id)` for live edges.
    edges_in: BTreeMap<NodeId, BTreeSet<(NodeId, EdgeId)>>,
}

impl Projection {
    /// Empty projection.
    pub fn new() -> Self {
        Self::default()
    }

    /// Rebuild a projection from complete reducer records (e.g. loaded from
    /// a storage backend). The incoming-edge index is derived from the live
    /// `edges_out` of every record, so `from_records(p.records())` equals
    /// `p` exactly: the records are the complete state.
    pub fn from_records(records: impl IntoIterator<Item = NodeRecord>) -> Self {
        let mut p = Projection::new();
        for rec in records {
            p.records.insert(rec.node.id, rec);
        }
        let mut edges_in: BTreeMap<NodeId, BTreeSet<(NodeId, EdgeId)>> = BTreeMap::new();
        for rec in p.records.values() {
            for e in &rec.node.edges_out {
                edges_in
                    .entry(e.to)
                    .or_default()
                    .insert((rec.node.id, e.id));
            }
        }
        p.edges_in = edges_in;
        p
    }

    /// Drop everything.
    pub fn clear(&mut self) {
        self.records.clear();
        self.edges_in.clear();
    }

    /// Look up a node. Skeleton nodes (iotas seen but no create yet) are
    /// not returned.
    pub fn get(&self, id: &NodeId) -> Option<&Node> {
        self.records.get(id).and_then(NodeRecord::visible)
    }

    /// The complete reducer record for `id`, including skeletons.
    pub fn record(&self, id: &NodeId) -> Option<&NodeRecord> {
        self.records.get(id)
    }

    /// Every reducer record (skeletons included), in id order.
    pub fn records(&self) -> impl Iterator<Item = &NodeRecord> {
        self.records.values()
    }

    /// The hidden merge state for `id` (skeletons included).
    pub fn merge_state(&self, id: &NodeId) -> Option<&NodeMergeState> {
        self.records.get(id).map(|r| &r.state)
    }

    /// True if a create has been folded for `id`.
    pub fn contains(&self, id: &NodeId) -> bool {
        self.get(id).is_some()
    }

    /// All fully created nodes, in id order.
    pub fn nodes(&self) -> impl Iterator<Item = &Node> {
        self.records.values().filter_map(NodeRecord::visible)
    }

    /// Fully created nodes with id strictly greater than `after` (or from the
    /// start), in id order.
    pub fn nodes_after<'a>(
        &'a self,
        after: Option<&NodeId>,
    ) -> impl Iterator<Item = &'a Node> + 'a {
        use std::ops::Bound;
        let lower = match after {
            Some(id) => Bound::Excluded(*id),
            None => Bound::Unbounded,
        };
        self.records
            .range((lower, Bound::Unbounded))
            .filter_map(|(_, r)| r.visible())
    }

    /// Number of fully created nodes.
    pub fn len(&self) -> usize {
        self.nodes().count()
    }

    /// True if there are no fully created nodes.
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// Live edges whose `to` is `id`.
    pub fn edges_in(&self, id: &NodeId) -> impl Iterator<Item = &Edge> {
        self.edges_in
            .get(id)
            .into_iter()
            .flat_map(|set| set.iter())
            .filter_map(|(from, eid)| self.find_edge(from, eid))
    }

    /// Live outgoing edges of `id`.
    pub fn edges_out(&self, id: &NodeId) -> impl Iterator<Item = &Edge> {
        self.records
            .get(id)
            .into_iter()
            .flat_map(|r| r.node.edges_out.iter())
    }

    /// Find a live edge by owner and id.
    pub fn find_edge(&self, from: &NodeId, id: &EdgeId) -> Option<&Edge> {
        let node = &self.records.get(from)?.node;
        node.edges_out
            .binary_search_by(|e| e.id.cmp(id))
            .ok()
            .map(|i| &node.edges_out[i])
    }

    /// True if `to` can reach `from` following live edges whose type is in
    /// `types` (so adding `from -> to` would close a cycle), or if
    /// `from == to`.
    pub fn would_cycle(&self, from: &NodeId, to: &NodeId, types: &BTreeSet<String>) -> bool {
        if from == to {
            return true;
        }
        let mut seen = BTreeSet::new();
        let mut stack = vec![*to];
        while let Some(cur) = stack.pop() {
            if &cur == from {
                return true;
            }
            if !seen.insert(cur) {
                continue;
            }
            for e in self.edges_out(&cur) {
                if types.contains(&e.ty) && !seen.contains(&e.to) {
                    stack.push(e.to);
                }
            }
        }
        false
    }

    fn apply_adjacency(&mut self, change: AdjacencyChange) {
        match change {
            AdjacencyChange::Insert { from, to, id } => {
                self.edges_in.entry(to).or_default().insert((from, id));
            }
            AdjacencyChange::Remove { from, to, id } => {
                if let Some(set) = self.edges_in.get_mut(&to) {
                    set.remove(&(from, id));
                    if set.is_empty() {
                        self.edges_in.remove(&to);
                    }
                }
            }
        }
    }
}

/// `true` if `incoming` should replace the value stamped `existing`.
fn wins(existing: Option<&Stamp>, incoming: &Stamp) -> bool {
    existing.is_none_or(|e| incoming > e)
}

fn merge_value(policy: Merge, existing: Option<&Value>, incoming: Value) -> Value {
    match (policy, existing) {
        (Merge::Union, Some(Value::Array(old))) => {
            if let Value::Array(new) = incoming {
                let mut items: Vec<Value> = old.clone();
                for v in new {
                    if !items.contains(&v) {
                        items.push(v);
                    }
                }
                items.sort_by_cached_key(|v| {
                    let mut s = String::new();
                    crate::model::canonical_json(v, &mut s);
                    s
                });
                Value::Array(items)
            } else {
                incoming
            }
        }
        (Merge::Max, Some(Value::Number(old))) => {
            if let Value::Number(new) = &incoming {
                let o = old.as_f64().unwrap_or(f64::NEG_INFINITY);
                let n = new.as_f64().unwrap_or(f64::NEG_INFINITY);
                if n >= o {
                    incoming
                } else {
                    Value::Number(old.clone())
                }
            } else {
                incoming
            }
        }
        _ => incoming,
    }
}

impl Materializer for Projection {
    fn fold(&mut self, iota: &Iota, policy: &MergeTable) {
        let record = self
            .records
            .entry(iota.target)
            .or_insert_with(|| NodeRecord::skeleton(iota.target, iota.ns.clone()));
        for change in reduce(record, iota, policy).adjacency {
            self.apply_adjacency(change);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ids::{Namespace, ReplicaId};
    use crate::model::Props;
    use serde_json::json;

    fn iota(lamport: u64, replica: &str, target: NodeId, op: Op) -> Iota {
        Iota {
            lamport,
            replica: ReplicaId::new(replica),
            at: 1000 + lamport as i64,
            ns: Namespace::default(),
            target,
            by: None,
            op,
        }
    }

    fn create(lamport: u64, replica: &str) -> Iota {
        let mut i = iota(
            lamport,
            replica,
            NodeId::ZERO,
            Op::Create {
                kind: "issue".into(),
                props: Props::new(),
            },
        );
        i.target = i.derived_node_id();
        i
    }

    #[test]
    fn merge_table_defaults_to_lww() {
        let t = MergeTable::new().with("tags", Merge::Union);
        assert_eq!(t.policy("tags"), Merge::Union);
        assert_eq!(t.policy("other"), Merge::Lww);
    }

    #[test]
    fn lww_lower_lamport_does_not_overwrite() {
        let policy = MergeTable::new();
        let mut p = Projection::new();
        let c = create(1, "a");
        let id = c.target;
        p.fold(&c, &policy);
        p.fold(
            &iota(
                5,
                "a",
                id,
                Op::Set {
                    field: "title".into(),
                    value: json!("new"),
                },
            ),
            &policy,
        );
        p.fold(
            &iota(
                3,
                "a",
                id,
                Op::Set {
                    field: "title".into(),
                    value: json!("old"),
                },
            ),
            &policy,
        );
        assert_eq!(p.get(&id).unwrap().props["title"], json!("new"));
        // Same lamport: replica id breaks the tie ("b" > "a").
        p.fold(
            &iota(
                5,
                "b",
                id,
                Op::Set {
                    field: "title".into(),
                    value: json!("from-b"),
                },
            ),
            &policy,
        );
        assert_eq!(p.get(&id).unwrap().props["title"], json!("from-b"));
    }

    #[test]
    fn union_and_max_policies() {
        let policy = MergeTable::new()
            .with("tags", Merge::Union)
            .with("score", Merge::Max);
        let mut p = Projection::new();
        let c = create(1, "a");
        let id = c.target;
        p.fold(&c, &policy);
        let set = |l, f: &str, v| {
            iota(
                l,
                "a",
                id,
                Op::Set {
                    field: f.into(),
                    value: v,
                },
            )
        };
        p.fold(&set(3, "tags", json!(["b", "c"])), &policy);
        p.fold(&set(2, "tags", json!(["a", "b"])), &policy);
        assert_eq!(p.get(&id).unwrap().props["tags"], json!(["a", "b", "c"]));
        p.fold(&set(4, "score", json!(10)), &policy);
        p.fold(&set(5, "score", json!(3)), &policy);
        assert_eq!(p.get(&id).unwrap().props["score"], json!(10));
    }

    #[test]
    fn labels_union_and_remove_by_stamp() {
        let policy = MergeTable::new();
        let mut p = Projection::new();
        let c = create(1, "a");
        let id = c.target;
        p.fold(&c, &policy);
        p.fold(
            &iota(2, "a", id, Op::LabelAdd { label: "x".into() }),
            &policy,
        );
        p.fold(
            &iota(2, "b", id, Op::LabelAdd { label: "y".into() }),
            &policy,
        );
        let labels: Vec<_> = p.get(&id).unwrap().labels.iter().cloned().collect();
        assert_eq!(labels, vec!["x", "y"]);
        // A stale remove (lower stamp than the add) is ignored.
        p.fold(
            &iota(1, "z", id, Op::LabelRemove { label: "x".into() }),
            &policy,
        );
        assert!(p.get(&id).unwrap().labels.contains("x"));
        p.fold(
            &iota(3, "a", id, Op::LabelRemove { label: "x".into() }),
            &policy,
        );
        assert!(!p.get(&id).unwrap().labels.contains("x"));
    }

    #[test]
    fn edges_index_and_cycle_check() {
        let policy = MergeTable::new();
        let mut p = Projection::new();
        let a = create(1, "a");
        let b = create(2, "a");
        p.fold(&a, &policy);
        p.fold(&b, &policy);
        let mut add = iota(
            3,
            "a",
            a.target,
            Op::EdgeAdd(Edge {
                id: EdgeId::ZERO,
                from: a.target,
                to: b.target,
                ty: "blocks".into(),
                props: Props::new(),
            }),
        );
        let eid = add.derived_edge_id();
        if let Op::EdgeAdd(e) = &mut add.op {
            e.id = eid;
        }
        p.fold(&add, &policy);
        assert_eq!(p.edges_in(&b.target).count(), 1);
        assert_eq!(p.edges_out(&a.target).count(), 1);
        let blocking: BTreeSet<String> = ["blocks".to_string()].into();
        assert!(p.would_cycle(&b.target, &a.target, &blocking));
        assert!(!p.would_cycle(&a.target, &b.target, &blocking));
        let other: BTreeSet<String> = ["parent".to_string()].into();
        assert!(!p.would_cycle(&b.target, &a.target, &other));
        assert!(p.would_cycle(&a.target, &a.target, &other));

        p.fold(&iota(4, "a", a.target, Op::EdgeRemove { id: eid }), &policy);
        assert_eq!(p.edges_in(&b.target).count(), 0);
        assert_eq!(p.edges_out(&a.target).count(), 0);
        // Replaying the stale add does not resurrect the edge.
        p.fold(&add, &policy);
        assert_eq!(p.edges_out(&a.target).count(), 0);
    }

    /// #14: an `EdgeAdd` iota for edge `id` on `from`, stamped
    /// `(lamport, replica)`, pointing at `to`.
    fn edge_add(lamport: u64, replica: &str, from: NodeId, to: NodeId, id: EdgeId) -> Iota {
        iota(
            lamport,
            replica,
            from,
            Op::EdgeAdd(Edge {
                id,
                from,
                to,
                ty: "blocks".into(),
                props: Props::new(),
            }),
        )
    }

    /// #14: a same-id replacement that moves an edge keeps no entry for it
    /// under the old destination in the private index, in either fold
    /// order, and a later remove leaves no entry under either destination.
    #[test]
    fn edge_replacement_moves_the_incoming_entry() {
        let policy = MergeTable::new();
        let (a, b, c) = (create(1, "a"), create(2, "a"), create(3, "a"));
        let id = EdgeId::from_bytes([7; 32]);
        let old = edge_add(4, "a", a.target, b.target, id);
        let new = edge_add(5, "b", a.target, c.target, id);
        let fold = |order: &[&Iota]| {
            let mut p = Projection::new();
            for i in [&a, &b, &c].into_iter().chain(order.iter().copied()) {
                p.fold(i, &policy);
            }
            p
        };
        let p1 = fold(&[&old, &new]);
        let p2 = fold(&[&new, &old]);
        for p in [&p1, &p2] {
            assert!(!p.edges_in.contains_key(&b.target));
            assert_eq!(
                p.edges_in.get(&c.target),
                Some(&BTreeSet::from([(a.target, id)]))
            );
            assert_eq!(p, &Projection::from_records(p.records().cloned()));
        }
        assert_eq!(p1, p2);

        // The reduction reports the removal, then the insertion.
        let mut rec = NodeRecord::skeleton(a.target, Namespace::default());
        reduce(&mut rec, &a, &policy);
        assert_eq!(
            reduce(&mut rec, &old, &policy).adjacency,
            vec![AdjacencyChange::Insert {
                from: a.target,
                to: b.target,
                id
            }]
        );
        assert_eq!(
            reduce(&mut rec, &new, &policy).adjacency,
            vec![
                AdjacencyChange::Remove {
                    from: a.target,
                    to: b.target,
                    id
                },
                AdjacencyChange::Insert {
                    from: a.target,
                    to: c.target,
                    id
                },
            ]
        );
        // A losing replay changes nothing in the index.
        assert!(reduce(&mut rec, &old, &policy).adjacency.is_empty());

        let mut p = p1;
        p.fold(&iota(6, "a", a.target, Op::EdgeRemove { id }), &policy);
        assert!(!p.edges_in.contains_key(&b.target));
        assert!(!p.edges_in.contains_key(&c.target));
        assert_eq!(p, Projection::from_records(p.records().cloned()));
    }

    #[test]
    fn skeleton_nodes_are_hidden_until_created() {
        let policy = MergeTable::new();
        let mut p = Projection::new();
        let c = create(1, "a");
        p.fold(
            &iota(2, "a", c.target, Op::LabelAdd { label: "x".into() }),
            &policy,
        );
        assert!(p.get(&c.target).is_none());
        assert!(p.is_empty());
        p.fold(&c, &policy);
        let n = p.get(&c.target).unwrap();
        assert_eq!(n.kind, "issue");
        assert!(n.labels.contains("x"));
    }

    /// #65: a null write removes the key and keeps its stamp, so the unset
    /// wins or loses by stamp like any other write, in either fold order.
    #[test]
    fn null_set_unsets_the_prop_by_stamp() {
        let policy = MergeTable::new();
        let c = create(1, "a");
        let id = c.target;
        let set = |l: u64, v: serde_json::Value| {
            iota(
                l,
                "a",
                id,
                Op::Set {
                    field: "assignee".into(),
                    value: v,
                },
            )
        };
        let events = [set(2, json!("alice")), set(3, json!(null))];
        for order in [[0, 1], [1, 0]] {
            let mut p = Projection::new();
            p.fold(&c, &policy);
            for i in order {
                p.fold(&events[i], &policy);
            }
            assert!(!p.get(&id).unwrap().props.contains_key("assignee"));
        }
        // A later write restores it.
        let mut p = Projection::new();
        p.fold(&c, &policy);
        p.fold(&events[1], &policy);
        p.fold(&set(4, json!("bob")), &policy);
        assert_eq!(p.get(&id).unwrap().props["assignee"], json!("bob"));
    }

    /// #63: `updated_at` is the greatest event time folded into the node,
    /// whatever the op and whatever the fold order.
    #[test]
    fn updated_at_is_the_latest_event_time_in_any_order() {
        let policy = MergeTable::new();
        let c = create(1, "a");
        let id = c.target;
        let events = [
            iota(2, "a", id, Op::LabelAdd { label: "x".into() }),
            iota(
                4,
                "a",
                id,
                Op::Comment {
                    body: "note".into(),
                },
            ),
            iota(3, "a", id, Op::Close { reason: None }),
        ];
        let latest = events.iter().map(|e| e.at).max().unwrap();
        for order in [[0, 1, 2], [2, 1, 0], [1, 0, 2]] {
            let mut p = Projection::new();
            p.fold(&c, &policy);
            assert_eq!(p.get(&id).unwrap().updated_at, c.at);
            for i in order {
                p.fold(&events[i], &policy);
            }
            let n = p.get(&id).unwrap();
            assert_eq!(n.updated_at, latest);
            assert!(n.updated_at > n.created_at);
        }
    }

    #[test]
    fn close_reopen_and_comments() {
        let policy = MergeTable::new();
        let mut p = Projection::new();
        let c = create(1, "a");
        let id = c.target;
        p.fold(&c, &policy);
        p.fold(
            &iota(
                3,
                "a",
                id,
                Op::Close {
                    reason: Some("done".into()),
                },
            ),
            &policy,
        );
        p.fold(&iota(2, "a", id, Op::Reopen), &policy);
        let n = p.get(&id).unwrap();
        assert_eq!(n.status, "closed");
        assert_eq!(n.closed_at, Some(1003));
        assert_eq!(n.close_reason.as_deref(), Some("done"));
        p.fold(&iota(4, "a", id, Op::Reopen), &policy);
        let n = p.get(&id).unwrap();
        assert!(n.is_open());
        assert_eq!(n.closed_at, None);

        let cm = iota(6, "a", id, Op::Comment { body: "two".into() });
        p.fold(&cm, &policy);
        p.fold(
            &iota(5, "a", id, Op::Comment { body: "one".into() }),
            &policy,
        );
        p.fold(&cm, &policy);
        let bodies: Vec<_> = p
            .get(&id)
            .unwrap()
            .comments
            .iter()
            .map(|c| c.body.as_str())
            .collect();
        assert_eq!(bodies, vec!["one", "two"]);
    }
}
