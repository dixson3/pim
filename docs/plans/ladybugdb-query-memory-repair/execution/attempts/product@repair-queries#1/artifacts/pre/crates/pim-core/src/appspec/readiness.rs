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
//! still produce one (ADR 0004). Parent propagation is cycle-safe: a node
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

/// Readiness of every node in `ns` using the default gate predicate
/// ([`gate_resolved`]). Every graph read is fallible: a storage error is
/// returned, never treated as an absent (unsatisfied) node or an empty
/// adjacency list.
pub fn readiness<R: GraphRead + ?Sized>(
    spec: &AppSpec,
    read: &R,
    ns: &Namespace,
) -> Result<ReadinessReport> {
    readiness_with(spec, read, ns, &gate_resolved)
}

/// Readiness of every node in `ns`; `gate_satisfied` decides whether a
/// gate node (per the spec's `gate_kinds` / `gate_labels`) that is not yet
/// done has been satisfied.
pub fn readiness_with<R: GraphRead + ?Sized>(
    spec: &AppSpec,
    read: &R,
    ns: &Namespace,
    gate_satisfied: &dyn Fn(&Node) -> bool,
) -> Result<ReadinessReport> {
    let mut eval = Eval {
        spec,
        read,
        gate_satisfied,
        roles: spec
            .edge_types
            .iter()
            .filter_map(|e| e.readiness_role().map(|r| (e.name.clone(), r)))
            .collect(),
        memo: BTreeMap::new(),
        visiting: BTreeSet::new(),
        cycles: BTreeSet::new(),
    };
    let mut report = ReadinessReport::default();
    for node in read.nodes_in(ns)?.into_iter().filter(|n| !n.tombstoned) {
        let blockers = eval.blockers(&node.id)?;
        let status = AppSpec::effective_status(&node).to_string();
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
    report.cycles = eval.cycles;
    Ok(report)
}

struct Eval<'a, R: ?Sized> {
    spec: &'a AppSpec,
    read: &'a R,
    gate_satisfied: &'a dyn Fn(&Node) -> bool,
    roles: BTreeMap<String, ReadinessRole>,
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

    /// `Ok(false)` for a genuinely absent node (conservative); a read
    /// error propagates.
    fn satisfied(&self, id: &NodeId) -> Result<bool> {
        let Some(node) = self.read.node(id)? else {
            return Ok(false);
        };
        Ok(node.tombstoned
            || self
                .spec
                .readiness
                .done_statuses
                .iter()
                .any(|s| s == AppSpec::effective_status(&node))
            || (self.is_gate(&node) && (self.gate_satisfied)(&node)))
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
        for e in self.read.outgoing(id)? {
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
                    for c in self.read.incoming(&e.to)? {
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
        for e in self.read.incoming(id)? {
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
