//! [`GraphRead`]: the fallible, owned graph-read boundary.
//!
//! Every read a validator, query or application command makes goes through
//! this trait rather than borrowing a complete in-memory [`Projection`].
//! Results are owned values (a backend may build them from a database
//! row) and every method is fallible: **a storage error is an error**, never
//! an empty result or `None`/`not_found`. `Ok(None)` / `Ok(vec![])` mean the
//! state genuinely has no such node/edge.
//!
//! The trait supports the three access shapes a non-memory backend must
//! serve without materializing the whole graph: point lookups
//! ([`GraphRead::node`], [`GraphRead::merge_record`], [`GraphRead::edge`]),
//! adjacency ([`GraphRead::outgoing`], [`GraphRead::incoming`]) and bounded
//! scans in id order ([`GraphRead::scan_nodes`]). Convenience whole-set reads
//! ([`GraphRead::nodes_in`], [`GraphRead::all_nodes`]) page through
//! `scan_nodes`; cycle checks walk `outgoing`.
//!
//! [`Projection`] is the reference implementation (it never fails);
//! [`crate::Store`] implements it over its transaction-owned working view.
//!
//! # Whole logical reads
//!
//! A logical read made of many primitives (readiness is the main one) runs
//! inside [`GraphRead::read_snapshot`], so a backend that has a native
//! snapshot serves every primitive from one consistent state even while
//! other clients commit. A backend may also serve whole-namespace reads in
//! bulk ([`GraphRead::nodes_in`], [`GraphRead::namespace_adjacency`],
//! [`GraphRead::live_node_ids`]) and a remote backend may answer a coarse
//! [`GraphRead::readiness_view`] in one round trip. The defaults fall back
//! to the point primitives, so results are identical either way.

use std::collections::{BTreeMap, BTreeSet};

use crate::Result;
use crate::appspec::readiness::{ReadinessQuery, ReadinessView};
use crate::ids::{EdgeId, Namespace, NodeId};
use crate::merge::{NodeRecord, Projection};
use crate::model::{Edge, Node};

/// Page size used by the default whole-set reads.
pub const SCAN_PAGE: usize = 512;

/// Live adjacency of one namespace, loaded in one bulk read.
///
/// Exact for every node whose namespace is `ns`: `outgoing[id]` equals
/// [`GraphRead::outgoing`]`(id)` and `incoming[id]` holds the same edges as
/// [`GraphRead::incoming`]`(id)` (a missing key means no live edges). It
/// says nothing about nodes of other namespaces; callers fall back to the
/// point primitives for those.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct NamespaceAdjacency {
    /// Live outgoing edges keyed by owner, each list sorted by edge id.
    pub outgoing: BTreeMap<NodeId, Vec<Edge>>,
    /// Live edges keyed by target, each list ordered by `(from, edge id)`.
    pub incoming: BTreeMap<NodeId, Vec<Edge>>,
}

/// Fallible, owned reads of materialized graph state.
pub trait GraphRead {
    /// A visible (created) node, tombstoned or not. Skeletons are `None`.
    fn node(&self, id: &NodeId) -> Result<Option<Node>>;

    /// The complete reducer record (visible node plus hidden merge state)
    /// for `id`, including skeletons (iotas folded before their create).
    fn merge_record(&self, id: &NodeId) -> Result<Option<NodeRecord>>;

    /// Up to `limit` visible nodes with id strictly greater than `after`
    /// (from the start when `None`), in id order, optionally restricted to
    /// namespace `ns`. A short page (fewer than `limit`) ends the scan.
    fn scan_nodes(
        &self,
        ns: Option<&Namespace>,
        after: Option<&NodeId>,
        limit: usize,
    ) -> Result<Vec<Node>>;

    /// Live outgoing edges of `id` (sorted by edge id). Like the reference
    /// projection this includes edges folded onto a skeleton.
    fn outgoing(&self, id: &NodeId) -> Result<Vec<Edge>>;

    /// Live edges whose `to` is `id`, ordered by `(from, edge id)`.
    fn incoming(&self, id: &NodeId) -> Result<Vec<Edge>>;

    /// A live edge by owner and id.
    fn edge(&self, from: &NodeId, id: &EdgeId) -> Result<Option<Edge>> {
        Ok(self.outgoing(from)?.into_iter().find(|e| &e.id == id))
    }

    /// Every visible node in `ns`, in id order (paged through
    /// [`GraphRead::scan_nodes`]).
    fn nodes_in(&self, ns: &Namespace) -> Result<Vec<Node>> {
        scan_all(self, Some(ns))
    }

    /// Every visible node in every namespace, in id order.
    fn all_nodes(&self) -> Result<Vec<Node>> {
        scan_all(self, None)
    }

    /// Ids of the live (visible, not tombstoned) nodes of `ns`, in id order.
    fn live_node_ids(&self, ns: &Namespace) -> Result<Vec<NodeId>> {
        Ok(self
            .nodes_in(ns)?
            .into_iter()
            .filter(|n| !n.tombstoned)
            .map(|n| n.id)
            .collect())
    }

    /// The live adjacency of `ns` in one bulk read, or `None` when this
    /// backend has no cheaper form than the point primitives (the default).
    fn namespace_adjacency(&self, _ns: &Namespace) -> Result<Option<NamespaceAdjacency>> {
        Ok(None)
    }

    /// Run `f` so that every read it makes through `self` observes one
    /// consistent state. The default runs `f` directly (correct for
    /// backends without concurrent writers, such as a [`Projection`]); a
    /// native backend opens one read-only snapshot around it. Errors from
    /// `f` or from opening/closing the snapshot are returned.
    fn read_snapshot(&self, f: &mut dyn FnMut() -> Result<()>) -> Result<()> {
        f()
    }

    /// Readiness of a namespace plus the display data its callers render
    /// (titles, live ids for prefixes), computed in one snapshot. A remote
    /// backend answers it in one round trip.
    fn readiness_view(&self, q: &ReadinessQuery) -> Result<ReadinessView> {
        crate::appspec::readiness::readiness_view(self, q)
    }

    /// True if `to` can reach `from` following live edges whose type is in
    /// `types` (so adding `from -> to` would close a cycle), or if
    /// `from == to`. Same semantics as [`Projection::would_cycle`].
    fn closes_cycle(&self, from: &NodeId, to: &NodeId, types: &BTreeSet<String>) -> Result<bool> {
        if from == to {
            return Ok(true);
        }
        let mut seen = BTreeSet::new();
        let mut stack = vec![*to];
        while let Some(cur) = stack.pop() {
            if &cur == from {
                return Ok(true);
            }
            if !seen.insert(cur) {
                continue;
            }
            for e in self.outgoing(&cur)? {
                if types.contains(&e.ty) && !seen.contains(&e.to) {
                    stack.push(e.to);
                }
            }
        }
        Ok(false)
    }
}

/// Page through [`GraphRead::scan_nodes`] (the default whole-set read; a
/// backend overriding [`GraphRead::nodes_in`] can still use it as its
/// fallback).
pub fn scan_all<R: GraphRead + ?Sized>(r: &R, ns: Option<&Namespace>) -> Result<Vec<Node>> {
    let mut out: Vec<Node> = Vec::new();
    loop {
        let page = r.scan_nodes(ns, out.last().map(|n| &n.id), SCAN_PAGE)?;
        let done = page.len() < SCAN_PAGE;
        out.extend(page);
        if done {
            return Ok(out);
        }
    }
}

impl GraphRead for Projection {
    fn node(&self, id: &NodeId) -> Result<Option<Node>> {
        Ok(self.get(id).cloned())
    }

    fn merge_record(&self, id: &NodeId) -> Result<Option<NodeRecord>> {
        Ok(self.record(id).cloned())
    }

    fn scan_nodes(
        &self,
        ns: Option<&Namespace>,
        after: Option<&NodeId>,
        limit: usize,
    ) -> Result<Vec<Node>> {
        Ok(self
            .nodes_after(after)
            .filter(|n| ns.is_none_or(|ns| &n.ns == ns))
            .take(limit)
            .cloned()
            .collect())
    }

    fn outgoing(&self, id: &NodeId) -> Result<Vec<Edge>> {
        Ok(self.edges_out(id).cloned().collect())
    }

    fn incoming(&self, id: &NodeId) -> Result<Vec<Edge>> {
        Ok(self.edges_in(id).cloned().collect())
    }

    fn edge(&self, from: &NodeId, id: &EdgeId) -> Result<Option<Edge>> {
        Ok(self.find_edge(from, id).cloned())
    }

    fn closes_cycle(&self, from: &NodeId, to: &NodeId, types: &BTreeSet<String>) -> Result<bool> {
        Ok(self.would_cycle(from, to, types))
    }
}

impl<R: GraphRead + ?Sized> GraphRead for &mut R {
    fn node(&self, id: &NodeId) -> Result<Option<Node>> {
        (**self).node(id)
    }
    fn merge_record(&self, id: &NodeId) -> Result<Option<NodeRecord>> {
        (**self).merge_record(id)
    }
    fn scan_nodes(
        &self,
        ns: Option<&Namespace>,
        after: Option<&NodeId>,
        limit: usize,
    ) -> Result<Vec<Node>> {
        (**self).scan_nodes(ns, after, limit)
    }
    fn outgoing(&self, id: &NodeId) -> Result<Vec<Edge>> {
        (**self).outgoing(id)
    }
    fn incoming(&self, id: &NodeId) -> Result<Vec<Edge>> {
        (**self).incoming(id)
    }
    fn edge(&self, from: &NodeId, id: &EdgeId) -> Result<Option<Edge>> {
        (**self).edge(from, id)
    }
    fn closes_cycle(&self, from: &NodeId, to: &NodeId, types: &BTreeSet<String>) -> Result<bool> {
        (**self).closes_cycle(from, to, types)
    }
    fn nodes_in(&self, ns: &Namespace) -> Result<Vec<Node>> {
        (**self).nodes_in(ns)
    }
    fn all_nodes(&self) -> Result<Vec<Node>> {
        (**self).all_nodes()
    }
    fn live_node_ids(&self, ns: &Namespace) -> Result<Vec<NodeId>> {
        (**self).live_node_ids(ns)
    }
    fn namespace_adjacency(&self, ns: &Namespace) -> Result<Option<NamespaceAdjacency>> {
        (**self).namespace_adjacency(ns)
    }
    fn read_snapshot(&self, f: &mut dyn FnMut() -> Result<()>) -> Result<()> {
        (**self).read_snapshot(f)
    }
    fn readiness_view(&self, q: &ReadinessQuery) -> Result<ReadinessView> {
        (**self).readiness_view(q)
    }
}

impl<R: GraphRead + ?Sized> GraphRead for &R {
    fn node(&self, id: &NodeId) -> Result<Option<Node>> {
        (**self).node(id)
    }
    fn merge_record(&self, id: &NodeId) -> Result<Option<NodeRecord>> {
        (**self).merge_record(id)
    }
    fn scan_nodes(
        &self,
        ns: Option<&Namespace>,
        after: Option<&NodeId>,
        limit: usize,
    ) -> Result<Vec<Node>> {
        (**self).scan_nodes(ns, after, limit)
    }
    fn outgoing(&self, id: &NodeId) -> Result<Vec<Edge>> {
        (**self).outgoing(id)
    }
    fn incoming(&self, id: &NodeId) -> Result<Vec<Edge>> {
        (**self).incoming(id)
    }
    fn edge(&self, from: &NodeId, id: &EdgeId) -> Result<Option<Edge>> {
        (**self).edge(from, id)
    }
    fn closes_cycle(&self, from: &NodeId, to: &NodeId, types: &BTreeSet<String>) -> Result<bool> {
        (**self).closes_cycle(from, to, types)
    }
    fn nodes_in(&self, ns: &Namespace) -> Result<Vec<Node>> {
        (**self).nodes_in(ns)
    }
    fn all_nodes(&self) -> Result<Vec<Node>> {
        (**self).all_nodes()
    }
    fn live_node_ids(&self, ns: &Namespace) -> Result<Vec<NodeId>> {
        (**self).live_node_ids(ns)
    }
    fn namespace_adjacency(&self, ns: &Namespace) -> Result<Option<NamespaceAdjacency>> {
        (**self).namespace_adjacency(ns)
    }
    fn read_snapshot(&self, f: &mut dyn FnMut() -> Result<()>) -> Result<()> {
        (**self).read_snapshot(f)
    }
    fn readiness_view(&self, q: &ReadinessQuery) -> Result<ReadinessView> {
        (**self).readiness_view(q)
    }
}
