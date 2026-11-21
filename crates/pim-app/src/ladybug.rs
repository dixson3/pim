//! LadybugDB backends for [`crate::store::Opened`] (plan
//! `ladybugdb-option-b`, step `app-documents`).
//!
//! * [`LocalLadybug`]: a session on a store owned by **this process** — a
//!   memory-only store (`ladybug-memory:`), or a persistent store opened
//!   under the owner protocol's exclusive lifetime lock (frozen-document
//!   operations, [`crate::document::frozen`]). Several sessions may share
//!   one store object ([`LocalLadybug::new_session`]); each has its own
//!   writer replica and app context.
//! * [`OwnerSession`]: a session served by the store's private owner
//!   process (`ladybug:PATH`). Every read and write — including the reads
//!   a command's state-dependent checks make — goes through the owner
//!   inside the command's owner transaction, so no check runs on a stale
//!   client copy.
//!
//! Both implement [`CommandStore`]: the generic verbs, app commands,
//! builtins and formula pours run on them unchanged, one complete command
//! per owner/native transaction ([`crate::Context::transact`]).

use std::mem::ManuallyDrop;
use std::sync::Arc;

use pim_core::appspec::readiness::{ReadinessQuery, ReadinessView};
use pim_core::{
    AppSpec, ApplyReport, CommandStore, CommitReport, Edge, EdgeId, GraphRead, Mutation, Namespace,
    Node, NodeId, NodeRecord, ReplicaId, Result, SavepointId, Transactional,
};
use pim_ladybug::{LadybugStore, Session};
use pim_owner::RemoteSession;

/// A session on an in-process [`LadybugStore`] (see module docs).
pub struct LadybugLocal {
    // SAFETY: `session` borrows the store inside `store`'s heap allocation
    // (an `Arc`, so its address is stable and it outlives every session
    // created from it while this value holds a strong reference). The
    // session is dropped first (see `Drop`), and no reference with the
    // `'static` lifetime ever escapes this type: callers only reach the
    // session through `&self` / `&mut self` borrows.
    session: ManuallyDrop<Session<'static>>,
    store: ManuallyDrop<Arc<LadybugStore>>,
}

/// Name used in docs and backends.
pub type LocalLadybug = LadybugLocal;

impl LadybugLocal {
    /// A session with writer replica `replica` on `store`.
    pub fn new(store: Arc<LadybugStore>, replica: ReplicaId) -> Result<Self> {
        let session: Session<'_> = store.session(replica)?;
        // SAFETY: see the field comment; the borrowed store lives in the
        // `Arc` allocation kept alive by `self.store` for the session's
        // whole life.
        let session: Session<'static> = unsafe { std::mem::transmute(session) };
        Ok(LadybugLocal {
            session: ManuallyDrop::new(session),
            store: ManuallyDrop::new(store),
        })
    }

    /// A new process-local in-memory store and one session on it: the
    /// volatile equivalent of the default format (an in-memory command
    /// journal and an in-memory graph, with the same outcomes and freshness
    /// rules but no durable-disk promise).
    pub fn memory(replica: ReplicaId) -> Result<Self> {
        let store = LadybugStore::memory_journal(&pim_ladybug::EngineConfig::default())?;
        Self::new(Arc::new(store), replica)
    }

    /// Another session (own connection, replica and app context) on the
    /// same store object.
    pub fn new_session(&self, replica: ReplicaId) -> Result<Self> {
        Self::new(Arc::clone(&self.store), replica)
    }

    /// The store.
    pub fn store(&self) -> &LadybugStore {
        &self.store
    }

    /// The shared store handle.
    pub fn shared(&self) -> Arc<LadybugStore> {
        Arc::clone(&self.store)
    }

    fn s(&self) -> &Session<'static> {
        &self.session
    }

    fn m(&mut self) -> &mut Session<'static> {
        &mut self.session
    }
}

impl Drop for LadybugLocal {
    fn drop(&mut self) {
        // SAFETY: dropped exactly once, session before the store it
        // borrows.
        unsafe {
            ManuallyDrop::drop(&mut self.session);
            ManuallyDrop::drop(&mut self.store);
        }
    }
}

impl std::fmt::Debug for LadybugLocal {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("LadybugLocal")
            .field("store", &*self.store)
            .field("replica", self.session.replica())
            .finish_non_exhaustive()
    }
}

impl GraphRead for LadybugLocal {
    fn node(&self, id: &NodeId) -> Result<Option<Node>> {
        self.s().node(id)
    }
    fn merge_record(&self, id: &NodeId) -> Result<Option<NodeRecord>> {
        self.s().merge_record(id)
    }
    fn scan_nodes(
        &self,
        ns: Option<&Namespace>,
        after: Option<&NodeId>,
        limit: usize,
    ) -> Result<Vec<Node>> {
        self.s().scan_nodes(ns, after, limit)
    }
    fn outgoing(&self, id: &NodeId) -> Result<Vec<Edge>> {
        self.s().outgoing(id)
    }
    fn incoming(&self, id: &NodeId) -> Result<Vec<Edge>> {
        self.s().incoming(id)
    }
    fn edge(&self, from: &NodeId, id: &EdgeId) -> Result<Option<Edge>> {
        self.s().edge(from, id)
    }
    fn nodes_in(&self, ns: &Namespace) -> Result<Vec<Node>> {
        self.s().nodes_in(ns)
    }
    fn all_nodes(&self) -> Result<Vec<Node>> {
        self.s().all_nodes()
    }
    fn live_node_ids(&self, ns: &Namespace) -> Result<Vec<NodeId>> {
        self.s().live_node_ids(ns)
    }
    fn namespace_adjacency(
        &self,
        ns: &Namespace,
    ) -> Result<Option<pim_core::read::NamespaceAdjacency>> {
        self.s().namespace_adjacency(ns)
    }
    fn read_snapshot(&self, f: &mut dyn FnMut() -> Result<()>) -> Result<()> {
        self.s().read_snapshot(f)
    }
    fn readiness_view(&self, q: &ReadinessQuery) -> Result<ReadinessView> {
        self.s().readiness_view(q)
    }
}

impl Transactional for LadybugLocal {
    fn begin(&mut self) -> Result<()> {
        self.m().begin()
    }
    fn commit(&mut self) -> Result<CommitReport> {
        self.m().commit()
    }
    fn rollback(&mut self) -> Result<()> {
        self.m().rollback()
    }
    fn in_transaction(&self) -> bool {
        self.s().in_transaction()
    }
    fn savepoint(&mut self) -> Result<SavepointId> {
        self.m().savepoint()
    }
    fn rollback_to(&mut self, sp: SavepointId) -> Result<()> {
        self.m().rollback_to(sp)
    }
    fn release(&mut self, sp: SavepointId) -> Result<()> {
        self.m().release(sp)
    }
}

impl CommandStore for LadybugLocal {
    fn apply(&mut self, ns: &Namespace, muts: Vec<Mutation>) -> Result<ApplyReport> {
        CommandStore::apply(self.m(), ns, muts)
    }
    fn predict_create_ids(&self, ns: &Namespace, muts: &[Mutation]) -> Result<Vec<NodeId>> {
        CommandStore::predict_create_ids(self.s(), ns, muts)
    }
    fn set_appspec(&mut self, spec: Option<AppSpec>) {
        CommandStore::set_appspec(self.m(), spec)
    }
    fn appspec(&self) -> Option<&AppSpec> {
        CommandStore::appspec(self.s())
    }
    fn writer_replica(&self) -> ReplicaId {
        CommandStore::writer_replica(self.s())
    }
    fn journal_namespaces(&self) -> Result<Vec<Namespace>> {
        CommandStore::journal_namespaces(self.s())
    }
}

/// A session served by a persistent store's owner (see module docs).
///
/// The app context is per session: [`CommandStore::set_appspec`] records
/// the spec locally and sends it to the owner before the next write or
/// id prediction (the only operations that consult it), so a verb entry
/// that re-attaches the same spec costs no round trip.
#[derive(Debug)]
pub struct OwnerSession {
    session: RemoteSession,
    spec: Option<AppSpec>,
    /// The spec the owner session currently holds.
    sent: std::cell::RefCell<Option<AppSpec>>,
}

impl OwnerSession {
    /// Wrap a connected remote session (no spec attached on either side).
    pub fn new(session: RemoteSession) -> Self {
        OwnerSession {
            session,
            spec: None,
            sent: std::cell::RefCell::new(None),
        }
    }

    /// The remote session (owner-level operations: request ids/status).
    pub fn remote(&self) -> &RemoteSession {
        &self.session
    }

    /// Mutable remote session.
    pub fn remote_mut(&mut self) -> &mut RemoteSession {
        &mut self.session
    }

    fn sync_spec(&self) -> Result<()> {
        if *self.sent.borrow() == self.spec {
            return Ok(());
        }
        self.session
            .set_context(self.spec.clone(), None)
            .map_err(pim_core::Error::from)?;
        *self.sent.borrow_mut() = self.spec.clone();
        Ok(())
    }
}

impl GraphRead for OwnerSession {
    fn node(&self, id: &NodeId) -> Result<Option<Node>> {
        self.session.node(id)
    }
    fn merge_record(&self, id: &NodeId) -> Result<Option<NodeRecord>> {
        self.session.merge_record(id)
    }
    fn scan_nodes(
        &self,
        ns: Option<&Namespace>,
        after: Option<&NodeId>,
        limit: usize,
    ) -> Result<Vec<Node>> {
        self.session.scan_nodes(ns, after, limit)
    }
    fn outgoing(&self, id: &NodeId) -> Result<Vec<Edge>> {
        self.session.outgoing(id)
    }
    fn incoming(&self, id: &NodeId) -> Result<Vec<Edge>> {
        self.session.incoming(id)
    }
    fn edge(&self, from: &NodeId, id: &EdgeId) -> Result<Option<Edge>> {
        self.session.edge(from, id)
    }
    /// One owner round trip, evaluated owner-side in one snapshot (D7).
    fn readiness_view(&self, q: &ReadinessQuery) -> Result<ReadinessView> {
        self.session.readiness_view(q)
    }
}

impl Transactional for OwnerSession {
    fn begin(&mut self) -> Result<()> {
        self.session.begin()
    }
    fn commit(&mut self) -> Result<CommitReport> {
        self.session.commit()
    }
    fn rollback(&mut self) -> Result<()> {
        self.session.rollback()
    }
    fn in_transaction(&self) -> bool {
        self.session.in_transaction()
    }
    fn savepoint(&mut self) -> Result<SavepointId> {
        self.session.savepoint()
    }
    fn rollback_to(&mut self, sp: SavepointId) -> Result<()> {
        self.session.rollback_to(sp)
    }
    fn release(&mut self, sp: SavepointId) -> Result<()> {
        self.session.release(sp)
    }
}

impl CommandStore for OwnerSession {
    fn apply(&mut self, ns: &Namespace, muts: Vec<Mutation>) -> Result<ApplyReport> {
        self.sync_spec()?;
        self.session.apply(ns, muts)
    }
    fn predict_create_ids(&self, ns: &Namespace, muts: &[Mutation]) -> Result<Vec<NodeId>> {
        self.sync_spec()?;
        self.session.predict_create_ids(ns, muts)
    }
    fn set_appspec(&mut self, spec: Option<AppSpec>) {
        self.spec = spec;
    }
    fn appspec(&self) -> Option<&AppSpec> {
        self.spec.as_ref()
    }
    fn writer_replica(&self) -> ReplicaId {
        self.session.replica().clone()
    }
    fn journal_namespaces(&self) -> Result<Vec<Namespace>> {
        self.session.namespaces()
    }
}
