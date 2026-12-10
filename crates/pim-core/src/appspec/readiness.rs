//! Readiness: which nodes are actionable now, derived from an [`AppSpec`]'s
//! blocking edge types, its `[readiness]` table and gate state. Nothing
//! here names a kind, status or edge type; the spec supplies all of them.
//!
//! # Semantics
//!
//! A node `n` in the namespace (not tombstoned) is **ready** iff
//!
//! 1. its effective status ([`AppSpec::effective_status`]) is in
//!    `readiness.actionable_statuses`;
//! 2. its kind is not in `readiness.exclude_kinds`; and
//! 3. it is not **blocked**.
//!
//! A node `b` is **satisfied** (no longer holds anything back) iff it is
//! tombstoned, its effective status is in `readiness.done_statuses`, or it
//! is a gate (kind in `gate_kinds` or a label in `gate_labels`) whose gate
//! predicate holds. The default predicate is "a `GateResolve` has been
//! folded" ([`Node::gate_resolved_by`] non-empty); callers with richer gate
//! state (timers, commands, n-of-m composition) pass their own predicate to
//! [`readiness_with`]. An edge pointing at a node absent from the
//! projection is unsatisfied (conservative, like beads' unresolved
//! external deps).
//!
//! `n` is **blocked** iff any of the following holds, per blocking edge
//! type and its [`ReadinessRole`] (edge `from -> to`):
//!
//! * `Dependency`: `n` is `from` and `to` is unsatisfied.
//! * `Blocker`: `n` is `to` and `from` is unsatisfied.
//! * `Children`: `n` is `from` and some child of `to` (a node with a
//!   `Parent`-role edge into `to`) is unsatisfied.
//! * `Parent`: `n` is `from` and `to` is itself blocked (transitively).
//!   An unfinished parent does not block its children and unfinished
//!   children do not block their parent.
//!
//! These match `bd ready` (bd 1.3.1) on the issue app; see the
//! `readiness_beads_parity_*` tests.
//!
//! Blocking cycles are rejected at write, but a merge of two replicas can
//! still produce one (ADR 0001: replicas merge by folding journals). Parent propagation is cycle-safe: a node
//! reached again while its own blocked state is being computed contributes
//! nothing, and every node on such a cycle is reported in
//! [`ReadinessReport::cycles`].

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};

use super::{AppSpec, ReadinessRole};
use crate::Result;
use crate::ids::{Namespace, NodeId};
use crate::model::Node;
use crate::read::GraphRead;

/// Why a node is blocked: one unsatisfied node reached through one edge.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct Blocker {
    /// The node holding the work back.
    pub node: NodeId,
    /// Edge type through which it blocks.
    pub edge_type: String,
    /// Role of that edge type.
    pub role: ReadinessRole,
    /// For `Children`: the node whose child `node` is. (For `Parent`,
    /// `node` is the blocked parent itself.)
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub via: Option<NodeId>,
}

/// Readiness of one node.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct NodeReadiness {
    /// Node id.
    pub id: NodeId,
    /// Node kind.
    pub kind: String,
    /// Effective status.
    pub status: String,
    /// True if the node is ready.
    pub ready: bool,
    /// True if the node is blocked (independent of its status).
    pub blocked: bool,
    /// What blocks it, sorted. Empty when not blocked.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub blockers: Vec<Blocker>,
}

/// Readiness of every node in a namespace.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReadinessReport {
    /// Per-node readiness, keyed by id.
    pub nodes: BTreeMap<NodeId, NodeReadiness>,
    /// Nodes found on a blocking `Parent` cycle (only possible after a
    /// merge). Empty in a healthy graph.
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    pub cycles: BTreeSet<NodeId>,
}

impl ReadinessReport {
    /// Ids of ready nodes, in id order.
    pub fn ready_ids(&self) -> Vec<NodeId> {
        self.nodes
            .values()
            .filter(|n| n.ready)
            .map(|n| n.id)
            .collect()
    }

    /// Ids of blocked nodes, in id order.
    pub fn blocked_ids(&self) -> Vec<NodeId> {
        self.nodes
            .values()
            .filter(|n| n.blocked)
            .map(|n| n.id)
            .collect()
    }

    /// True if `id` is ready.
    pub fn is_ready(&self, id: &NodeId) -> bool {
        self.nodes.get(id).is_some_and(|n| n.ready)
    }

    /// True if `id` is blocked.
    pub fn is_blocked(&self, id: &NodeId) -> bool {
        self.nodes.get(id).is_some_and(|n| n.blocked)
    }
}

/// The default gate predicate: a `GateResolve` has been folded.
pub fn gate_resolved(node: &Node) -> bool {
    !node.gate_resolved_by.is_empty()
}

/// Gate predicate of a [`ReadinessQuery`], in a form that can cross a
/// process boundary (a closure cannot).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "rule", rename_all = "snake_case")]
pub enum GateRule {
    /// [`gate_resolved`]: a `GateResolve` has been folded.
    Resolved,
    /// [`gate_resolved`] or [`crate::gate::gate_satisfied`] at `now_ms`
    /// (what the app `readiness` verb uses).
    ResolvedOrSatisfiedAt {
        /// Evaluation time, milliseconds since the epoch.
        now_ms: i64,
    },
}

impl GateRule {
    /// Evaluate the rule for a gate node.
    pub fn holds(&self, node: &Node) -> bool {
        match self {
            GateRule::Resolved => gate_resolved(node),
            GateRule::ResolvedOrSatisfiedAt { now_ms } => {
                gate_resolved(node) || crate::gate::gate_satisfied(node, *now_ms)
            }
        }
    }
}

/// A coarse readiness request: everything needed to evaluate readiness and
/// the data its renderers need, in one snapshot and (remotely) one round trip.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ReadinessQuery {
    /// The bound app spec.
    pub spec: AppSpec,
    /// Namespace to evaluate.
    pub ns: Namespace,
    /// Gate predicate.
    pub gate: GateRule,
    /// Also return titles and live ids for display.
    #[serde(default)]
    pub display: bool,
    /// Title properties, first present wins (only with `display`).
    #[serde(default)]
    pub title_props: Vec<String>,
}

/// Result of a [`ReadinessQuery`], all read from one snapshot.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReadinessView {
    /// The readiness report.
    pub report: ReadinessReport,
    /// Title of every ready or blocked node (`display` only): the first
    /// present `title_props` value if it is a string, else `""`.
    #[serde(default)]
    pub titles: BTreeMap<NodeId, String>,
    /// Live node ids per namespace (`display` only) for the evaluated
    /// namespace and every namespace holding a blocker, in id order; enough
    /// to compute shortest unique prefixes of every displayed id.
    #[serde(default)]
    pub live_ids: BTreeMap<Namespace, Vec<NodeId>>,
}

/// Readiness of every node in `ns` using the default gate predicate
/// ([`gate_resolved`]). Every graph read is fallible: a storage error is
/// returned, never treated as an absent (unsatisfied) node or an empty
/// adjacency list. Served by [`GraphRead::readiness_view`], so a remote
/// backend answers it in one round trip and a native one in one snapshot.
pub fn readiness<R: GraphRead + ?Sized>(
    spec: &AppSpec,
    read: &R,
    ns: &Namespace,
) -> Result<ReadinessReport> {
    let q = ReadinessQuery {
        spec: spec.clone(),
        ns: ns.clone(),
        gate: GateRule::Resolved,
        display: false,
        title_props: Vec::new(),
    };
    Ok(read.readiness_view(&q)?.report)
}

/// [`readiness`] with gates judged as the `readiness` builtin judges them
/// (a folded `GateResolve`, or the gate's conditions satisfied now), so a
/// command check agrees with what `ready --explain` reports.
pub fn readiness_view_of<R: GraphRead + ?Sized>(
    spec: &AppSpec,
    read: &R,
    ns: &Namespace,
) -> Result<ReadinessReport> {
    let q = ReadinessQuery {
        spec: spec.clone(),
        ns: ns.clone(),
        gate: GateRule::ResolvedOrSatisfiedAt {
            now_ms: crate::gate::now_ms(),
        },
        display: false,
        title_props: Vec::new(),
    };
    Ok(read.readiness_view(&q)?.report)
}

/// Readiness of every node in `ns`; `gate_satisfied` decides whether a
/// gate node (per the spec's `gate_kinds` / `gate_labels`) that is not yet
/// done has been satisfied. Runs inside [`GraphRead::read_snapshot`]. An
/// arbitrary closure cannot be sent to a remote owner, so over a remote
/// backend without a snapshot this makes point reads; prefer
/// [`GraphRead::readiness_view`] with a [`GateRule`].
pub fn readiness_with<R: GraphRead + ?Sized>(
    spec: &AppSpec,
    read: &R,
    ns: &Namespace,
    gate_satisfied: &dyn Fn(&Node) -> bool,
) -> Result<ReadinessReport> {
    let mut out = None;
    read.read_snapshot(&mut || {
        out = Some(evaluate(spec, read, ns, gate_satisfied)?.0);
        Ok(())
    })?;
    out.ok_or_else(|| crate::Error::Internal("read snapshot did not run".into()))
}

/// The default [`GraphRead::readiness_view`]: evaluate `q` inside one
/// [`GraphRead::read_snapshot`].
pub fn readiness_view<R: GraphRead + ?Sized>(
    read: &R,
    q: &ReadinessQuery,
) -> Result<ReadinessView> {
    let mut out = None;
    read.read_snapshot(&mut || {
        out = Some(view_in(read, q)?);
        Ok(())
    })?;
    out.ok_or_else(|| crate::Error::Internal("read snapshot did not run".into()))
}

fn view_in<R: GraphRead + ?Sized>(read: &R, q: &ReadinessQuery) -> Result<ReadinessView> {
    let gate = |n: &Node| q.gate.holds(n);
    let (report, nodes, mut eval_nodes) = evaluate(&q.spec, read, &q.ns, &gate)?;
    let mut view = ReadinessView {
        report,
        ..ReadinessView::default()
    };
    if !q.display {
        return Ok(view);
    }
    let shown = view.report.nodes.values().filter(|n| n.ready || n.blocked);
    for n in shown {
        let title = nodes
            .get(&n.id)
            .and_then(|node| q.title_props.iter().find_map(|p| node.props.get(p)))
            .and_then(serde_json::Value::as_str)
            .unwrap_or("")
            .to_string();
        view.titles.insert(n.id, title);
    }
    view.live_ids.insert(
        q.ns.clone(),
        nodes
            .values()
            .filter(|n| !n.tombstoned)
            .map(|n| n.id)
            .collect(),
    );
    // Namespaces of blockers outside `ns` (their nodes were already read
    // while evaluating; absent/skeleton blockers display in full).
    let mut other: BTreeSet<Namespace> = BTreeSet::new();
    for b in view.report.nodes.values().flat_map(|n| &n.blockers) {
        if nodes.contains_key(&b.node) {
            continue;
        }
        let node = match eval_nodes.remove(&b.node) {
            Some(n) => n,
            None => read.node(&b.node)?,
        };
        if let Some(node) = node
            && node.ns != q.ns
        {
            other.insert(node.ns);
        }
    }
    for ns in other {
        let ids = read.live_node_ids(&ns)?;
        view.live_ids.insert(ns, ids);
    }
    Ok(view)
}

type Evaluated = (
    ReadinessReport,
    BTreeMap<NodeId, Node>,
    BTreeMap<NodeId, Option<Node>>,
);

/// Evaluate readiness of `ns`. Returns the report, the namespace's visible
/// nodes and the out-of-namespace nodes read along the way.
fn evaluate<R: GraphRead + ?Sized>(
    spec: &AppSpec,
    read: &R,
    ns: &Namespace,
    gate_satisfied: &dyn Fn(&Node) -> bool,
) -> Result<Evaluated> {
    let nodes: BTreeMap<NodeId, Node> = read.nodes_in(ns)?.into_iter().map(|n| (n.id, n)).collect();
    let adjacency = read.namespace_adjacency(ns)?;
    let mut eval = Eval {
        spec,
        read,
        gate_satisfied,
        roles: spec
            .edge_types
            .iter()
            .filter_map(|e| e.readiness_role().map(|r| (e.name.clone(), r)))
            .collect(),
        nodes: &nodes,
        adjacency,
        outside: BTreeMap::new(),
        satisfied: BTreeMap::new(),
        memo: BTreeMap::new(),
        visiting: BTreeSet::new(),
        cycles: BTreeSet::new(),
    };
    let mut report = ReadinessReport::default();
    for node in nodes.values().filter(|n| !n.tombstoned) {
        let blockers = eval.blockers(&node.id)?;
        let status = AppSpec::effective_status(node).to_string();
        let blocked = !blockers.is_empty();
        let ready = !blocked
            && spec.readiness.actionable_statuses.contains(&status)
            && !spec.readiness.exclude_kinds.contains(&node.kind);
        report.nodes.insert(
            node.id,
            NodeReadiness {
                id: node.id,
                kind: node.kind.clone(),
                status,
                ready,
                blocked,
                blockers,
            },
        );
    }
    report.cycles = std::mem::take(&mut eval.cycles);
    let outside = std::mem::take(&mut eval.outside);
    Ok((report, nodes, outside))
}

struct Eval<'a, R: ?Sized> {
    spec: &'a AppSpec,
    read: &'a R,
    gate_satisfied: &'a dyn Fn(&Node) -> bool,
    roles: BTreeMap<String, ReadinessRole>,
    /// Visible nodes of the evaluated namespace (read once).
    nodes: &'a BTreeMap<NodeId, Node>,
    /// Bulk adjacency of the namespace, when the backend provides it.
    adjacency: Option<crate::read::NamespaceAdjacency>,
    /// Nodes outside the namespace read during this pass (None = absent).
    outside: BTreeMap<NodeId, Option<Node>>,
    /// Memoised `satisfied` results.
    satisfied: BTreeMap<NodeId, bool>,
    memo: BTreeMap<NodeId, Vec<Blocker>>,
    visiting: BTreeSet<NodeId>,
    cycles: BTreeSet<NodeId>,
}

impl<R: GraphRead + ?Sized> Eval<'_, R> {
    fn role(&self, ty: &str) -> Option<ReadinessRole> {
        self.roles.get(ty).copied()
    }

    fn is_gate(&self, node: &Node) -> bool {
        let r = &self.spec.readiness;
        r.gate_kinds.contains(&node.kind) || node.labels.iter().any(|l| r.gate_labels.contains(l))
    }

    /// Live outgoing edges of `id`: from the bulk adjacency for a node of
    /// the namespace, else a point read.
    fn outgoing(&self, id: &NodeId) -> Result<Vec<crate::model::Edge>> {
        match &self.adjacency {
            Some(a) if self.nodes.contains_key(id) => {
                Ok(a.outgoing.get(id).cloned().unwrap_or_default())
            }
            _ => self.read.outgoing(id),
        }
    }

    /// Live incoming edges of `id` (bulk for a node of the namespace).
    fn incoming(&self, id: &NodeId) -> Result<Vec<crate::model::Edge>> {
        match &self.adjacency {
            Some(a) if self.nodes.contains_key(id) => {
                Ok(a.incoming.get(id).cloned().unwrap_or_default())
            }
            _ => self.read.incoming(id),
        }
    }

    /// `Ok(false)` for a genuinely absent node (conservative); a read
    /// error propagates. Memoised per pass.
    fn satisfied(&mut self, id: &NodeId) -> Result<bool> {
        if let Some(s) = self.satisfied.get(id) {
            return Ok(*s);
        }
        let node = match self.nodes.get(id) {
            Some(n) => Some(n.clone()),
            None => match self.outside.get(id) {
                Some(n) => n.clone(),
                None => {
                    let n = self.read.node(id)?;
                    self.outside.insert(*id, n.clone());
                    n
                }
            },
        };
        let s = match node {
            None => false,
            Some(node) => {
                node.tombstoned
                    || self
                        .spec
                        .readiness
                        .done_statuses
                        .iter()
                        .any(|s| s == AppSpec::effective_status(&node))
                    || (self.is_gate(&node) && (self.gate_satisfied)(&node))
            }
        };
        self.satisfied.insert(*id, s);
        Ok(s)
    }

    fn blockers(&mut self, id: &NodeId) -> Result<Vec<Blocker>> {
        if let Some(b) = self.memo.get(id) {
            return Ok(b.clone());
        }
        if !self.visiting.insert(*id) {
            // Parent cycle: record it, contribute nothing.
            self.cycles.insert(*id);
            return Ok(Vec::new());
        }
        let mut out = BTreeSet::new();
        let mut parents = Vec::new();
        for e in self.outgoing(id)? {
            match self.role(&e.ty) {
                Some(ReadinessRole::Dependency) => {
                    if !self.satisfied(&e.to)? {
                        out.insert(Blocker {
                            node: e.to,
                            edge_type: e.ty.clone(),
                            role: ReadinessRole::Dependency,
                            via: None,
                        });
                    }
                }
                Some(ReadinessRole::Children) => {
                    for c in self.incoming(&e.to)? {
                        if self.role(&c.ty) == Some(ReadinessRole::Parent)
                            && !self.satisfied(&c.from)?
                        {
                            out.insert(Blocker {
                                node: c.from,
                                edge_type: e.ty.clone(),
                                role: ReadinessRole::Children,
                                via: Some(e.to),
                            });
                        }
                    }
                }
                Some(ReadinessRole::Parent) => parents.push((e.to, e.ty.clone())),
                _ => {}
            }
        }
        for e in self.incoming(id)? {
            if self.role(&e.ty) == Some(ReadinessRole::Blocker) && !self.satisfied(&e.from)? {
                out.insert(Blocker {
                    node: e.from,
                    edge_type: e.ty.clone(),
                    role: ReadinessRole::Blocker,
                    via: None,
                });
            }
        }
        for (parent, ty) in parents {
            // A done parent passes nothing down.
            if self.satisfied(&parent)? {
                continue;
            }
            if !self.blockers(&parent)?.is_empty() {
                out.insert(Blocker {
                    node: parent,
                    edge_type: ty,
                    role: ReadinessRole::Parent,
                    via: None,
                });
            }
        }
        self.visiting.remove(id);
        let out: Vec<Blocker> = out.into_iter().collect();
        self.memo.insert(*id, out.clone());
        Ok(out)
    }
}
