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
//! * `Parent`: `n` is `from`, `to` is unsatisfied and `to` is itself
//!   blocked. An unfinished parent does not block its children,
//!   unfinished children do not block their parent, and a satisfied
//!   parent passes nothing down.
//!
//! These match `bd ready` (bd 1.3.1) on the issue app; see the
//! `readiness_beads_parity_*` tests.
//!
//! The `Parent` rule refers to itself, so blocked state is defined as its
//! **least fixed point**: the directly blocked nodes (the first three
//! roles) are blocked, and a node is blocked through a `Parent` edge only
//! when the parent is unsatisfied and blocked in that fixed point. Each
//! `Parent` blocker entry names the node's own parent. On an acyclic graph
//! this is the transitive rule above. On a `Parent` cycle whose members
//! are all unsatisfied every member has the same blocked state, and a
//! descendant reached through unsatisfied parents is blocked whenever the
//! members are (it can also be blocked on its own account). The result
//! depends on the graph alone, not on node ids or evaluation order.
//!
//! # Cycles
//!
//! [`ReadinessReport::cycles`] lists every node on a directed cycle, in
//! stored direction (`from` to `to`), of live edges whose type has a
//! readiness role in the bound app. All four roles are followed, a cycle
//! may mix edge types, and a self-edge is a cycle. A role is allowed only
//! on an edge type flagged `blocking`, so such a cycle is a structural
//! defect that admission refuses at write ([`crate::Projection::would_cycle`])
//! when the writing store's blocking set holds the app's blocking types.
//! Two replicas can still produce one by merging (ADR 0001: replicas merge
//! by folding journals), and so can ordinary writes made under different
//! blocking sets: a store opened without an app spec uses `{"blocks"}`,
//! admission checks the source node's namespace only, and an edge type
//! can become blocking after its edges were written.
//!
//! A listed cycle is not a deadlock. With mixed `Dependency` and `Blocker`
//! roles a stored-direction cycle need not block every member, and two
//! nodes that wait on each other through edges pointing the same way are
//! both blocked without being a cycle. Membership is structural: a closed
//! node on a cycle is listed. A node whose record the evaluation has read
//! as tombstoned or absent is dropped before detection, with its edges,
//! and a removed edge is never read, so a cycle that exists only through
//! one of them is not listed. Both backends can return the edges of a
//! tombstoned node, so the filter is on node state. `would_cycle` does
//! traverse tombstoned nodes, so the listed cycles are a subset of what
//! admission refuses.
//!
//! Detection adds no store reads. Its edge set is the edges the
//! evaluation already reads, from three sources: the outgoing and incoming
//! edges of every live node of the evaluated namespace; the outgoing and
//! incoming edges of every out-of-namespace parent reached through a
//! `Parent` edge while that parent is unsatisfied; and the incoming edges
//! of the target of every `Children` edge read, wherever that target
//! lives. The bulk namespace adjacency is consulted only for those ids,
//! never iterated. An endpoint outside the evaluated namespace whose
//! record the evaluation has not read is treated as live. `cycles` lists
//! every node, in the evaluated namespace or not, on a cycle all of whose
//! edges are in that set, and no other node. A cycle through an edge
//! outside the set is not listed; because an out-of-namespace parent's
//! edges are read only while it is unsatisfied, closing that parent can
//! remove such a cycle from the report.
//!
//! # Algorithms
//!
//! Evaluation runs in three iterative passes and terminates on any merged
//! graph; no pass recurses, so a long chain of edges cannot exhaust the
//! stack. With `V` the nodes visited and `E` the edges read:
//!
//! 1. A worklist visits every live node of the namespace and every
//!    unsatisfied parent reached through a `Parent` edge, once each,
//!    recording its direct blockers, its `Parent` edges into unsatisfied
//!    parents and every role-bearing edge returned by a read. This is the
//!    read cost evaluation had before cycle reporting.
//! 2. The least fixed point of the `Parent` rule: a breadth-first pass
//!    from the directly blocked nodes down the recorded `Parent` edges,
//!    adding one entry per edge and enqueuing each node once; `O(V + E)`.
//! 3. Cycle detection: Tarjan's strongly connected components, with an
//!    explicit stack, over the recorded edges whose endpoints were not
//!    dropped; a node is on a cycle when its component has more than one
//!    node or it has a self-edge. `O(V + E)`, the only cost cycle
//!    reporting adds.

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};

use super::{AppSpec, ReadinessRole};
use crate::Result;
use crate::ids::{EdgeId, Namespace, NodeId};
use crate::model::{Edge, Node};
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
    /// Every node on a directed cycle, in stored direction, of live edges
    /// whose type has a readiness role, in the evaluated namespace or not.
    /// A structural defect that admission refuses at write when the
    /// writer's blocking set holds the app's blocking types; it arises from
    /// a merge or from writes made under a different blocking set. Not a
    /// deadlock: a member need not be blocked, and a closed member is
    /// listed. Nodes read as tombstoned or absent are dropped first, and
    /// only edges the evaluation reads are considered (see the module
    /// documentation). Empty in a healthy graph.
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
        direct: BTreeMap::new(),
        children: BTreeMap::new(),
        edges: BTreeMap::new(),
    };
    eval.visit_all()?;
    let mut blockers = eval.fixed_point();
    let mut report = ReadinessReport {
        cycles: eval.cycles(),
        ..ReadinessReport::default()
    };
    for node in nodes.values().filter(|n| !n.tombstoned) {
        let blockers: Vec<Blocker> = blockers
            .remove(&node.id)
            .unwrap_or_default()
            .into_iter()
            .collect();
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
    /// Direct (non-`Parent`) blockers of every visited node.
    direct: BTreeMap<NodeId, BTreeSet<Blocker>>,
    /// Unsatisfied parent -> (child, edge type) for every `Parent` edge
    /// read from a visited child.
    children: BTreeMap<NodeId, Vec<(NodeId, String)>>,
    /// Every role-bearing live edge a read returned: `(from, id) -> to`.
    edges: BTreeMap<(NodeId, EdgeId), NodeId>,
}

impl<R: GraphRead + ?Sized> Eval<'_, R> {
    fn role(&self, ty: &str) -> Option<ReadinessRole> {
        self.roles.get(ty).copied()
    }

    fn is_gate(&self, node: &Node) -> bool {
        let r = &self.spec.readiness;
        r.gate_kinds.contains(&node.kind) || node.labels.iter().any(|l| r.gate_labels.contains(l))
    }

    /// Record the role-bearing edges of a read for cycle detection.
    fn note(&mut self, edges: &[Edge]) {
        for e in edges {
            if self.roles.contains_key(&e.ty) {
                self.edges.insert((e.from, e.id), e.to);
            }
        }
    }

    /// Live outgoing edges of `id`: from the bulk adjacency for a node of
    /// the namespace, else a point read.
    fn outgoing(&mut self, id: &NodeId) -> Result<Vec<Edge>> {
        let out = match &self.adjacency {
            Some(a) if self.nodes.contains_key(id) => {
                a.outgoing.get(id).cloned().unwrap_or_default()
            }
            _ => self.read.outgoing(id)?,
        };
        self.note(&out);
        Ok(out)
    }

    /// Live incoming edges of `id` (bulk for a node of the namespace).
    fn incoming(&mut self, id: &NodeId) -> Result<Vec<Edge>> {
        let out = match &self.adjacency {
            Some(a) if self.nodes.contains_key(id) => {
                a.incoming.get(id).cloned().unwrap_or_default()
            }
            _ => self.read.incoming(id)?,
        };
        self.note(&out);
        Ok(out)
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

    /// Pass 1: visit every live node of the namespace and every unsatisfied
    /// parent reached through a `Parent` edge, once each, with a worklist.
    fn visit_all(&mut self) -> Result<()> {
        let mut work: Vec<NodeId> = self
            .nodes
            .values()
            .rev()
            .filter(|n| !n.tombstoned)
            .map(|n| n.id)
            .collect();
        while let Some(id) = work.pop() {
            if !self.direct.contains_key(&id) {
                self.visit(&id, &mut work)?;
            }
        }
        Ok(())
    }

    /// Direct blockers of `id`, and its `Parent` edges into unsatisfied
    /// parents (queued on `work`).
    fn visit(&mut self, id: &NodeId, work: &mut Vec<NodeId>) -> Result<()> {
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
            // A done parent passes nothing down and is not visited.
            if self.satisfied(&parent)? {
                continue;
            }
            self.children.entry(parent).or_default().push((*id, ty));
            work.push(parent);
        }
        self.direct.insert(*id, out);
        Ok(())
    }

    /// Pass 2: the least fixed point of the `Parent` rule. Breadth-first
    /// from the directly blocked nodes down the recorded `Parent` edges.
    fn fixed_point(&self) -> BTreeMap<NodeId, BTreeSet<Blocker>> {
        let mut out = self.direct.clone();
        let mut blocked: BTreeSet<NodeId> = out
            .iter()
            .filter(|(_, b)| !b.is_empty())
            .map(|(id, _)| *id)
            .collect();
        let mut queue: std::collections::VecDeque<NodeId> = blocked.iter().copied().collect();
        while let Some(parent) = queue.pop_front() {
            for (child, ty) in self.children.get(&parent).into_iter().flatten() {
                out.entry(*child).or_default().insert(Blocker {
                    node: parent,
                    edge_type: ty.clone(),
                    role: ReadinessRole::Parent,
                    via: None,
                });
                if blocked.insert(*child) {
                    queue.push_back(*child);
                }
            }
        }
        out
    }

    /// True if the evaluation read `id` as tombstoned or absent.
    fn dropped(&self, id: &NodeId) -> bool {
        match self.nodes.get(id) {
            Some(n) => n.tombstoned,
            None => match self.outside.get(id) {
                Some(Some(n)) => n.tombstoned,
                Some(None) => true,
                // Outside the namespace and never read: treated as live.
                None => false,
            },
        }
    }

    /// Pass 3: every node on a cycle of the recorded edges between nodes
    /// that were not dropped.
    fn cycles(&self) -> BTreeSet<NodeId> {
        let mut index: BTreeMap<NodeId, usize> = BTreeMap::new();
        let mut ids: Vec<NodeId> = Vec::new();
        let mut adj: Vec<Vec<usize>> = Vec::new();
        let mut slot = |id: NodeId, ids: &mut Vec<NodeId>, adj: &mut Vec<Vec<usize>>| {
            *index.entry(id).or_insert_with(|| {
                ids.push(id);
                adj.push(Vec::new());
                ids.len() - 1
            })
        };
        for (&(from, _), &to) in &self.edges {
            if self.dropped(&from) || self.dropped(&to) {
                continue;
            }
            let f = slot(from, &mut ids, &mut adj);
            let t = slot(to, &mut ids, &mut adj);
            adj[f].push(t);
        }
        on_cycle(&adj)
            .into_iter()
            .zip(ids)
            .filter_map(|(on, id)| on.then_some(id))
            .collect()
    }
}

/// Tarjan's strongly connected components with an explicit call stack:
/// `out[v]` is true when `v`'s component has more than one node or `v` has
/// a self-edge. `O(V + E)`.
fn on_cycle(adj: &[Vec<usize>]) -> Vec<bool> {
    const UNSEEN: usize = usize::MAX;
    let n = adj.len();
    let mut index = vec![UNSEEN; n];
    let mut low = vec![0; n];
    let mut on_stack = vec![false; n];
    let mut stack: Vec<usize> = Vec::new();
    let mut out = vec![false; n];
    let mut next = 0;
    for root in 0..n {
        if index[root] != UNSEEN {
            continue;
        }
        index[root] = next;
        low[root] = next;
        next += 1;
        stack.push(root);
        on_stack[root] = true;
        // (node, position of the next edge to follow)
        let mut call: Vec<(usize, usize)> = vec![(root, 0)];
        while let Some(&(v, i)) = call.last() {
            if let Some(&w) = adj[v].get(i) {
                if let Some(top) = call.last_mut() {
                    top.1 += 1;
                }
                if w == v {
                    out[v] = true;
                } else if index[w] == UNSEEN {
                    index[w] = next;
                    low[w] = next;
                    next += 1;
                    stack.push(w);
                    on_stack[w] = true;
                    call.push((w, 0));
                } else if on_stack[w] {
                    low[v] = low[v].min(index[w]);
                }
                continue;
            }
            call.pop();
            if let Some(&(u, _)) = call.last() {
                low[u] = low[u].min(low[v]);
            }
            if low[v] == index[v] {
                let mut component = Vec::new();
                while let Some(w) = stack.pop() {
                    on_stack[w] = false;
                    component.push(w);
                    if w == v {
                        break;
                    }
                }
                if component.len() > 1 {
                    for w in component {
                        out[w] = true;
                    }
                }
            }
        }
    }
    out
}
