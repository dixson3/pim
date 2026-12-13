//! [`Store`]: a journal plus a live [`Projection`] plus a lamport [`Clock`],
//! with transactional [`Store::apply`] and complete-command transactions
//! ([`Transactional`]).

use std::collections::{BTreeMap, BTreeSet};
use std::time::{SystemTime, UNIX_EPOCH};

use crate::appspec::AppSpec;
use crate::authority::ClockState;
use crate::ids::{ActorId, EdgeId, Namespace, NodeId, RefId, ReplicaId};
use crate::journal::Journal;
use crate::merge::{Materializer, MergeTable, NodeRecord, Projection};
use crate::model::{Edge, ExternalRef, Iota, Node, Op, Props, RefKind};
use crate::read::GraphRead;
use crate::record::BaseState;
use crate::txn::{CommitReport, SavepointId, Transactional};
use crate::{Error, Result};

/// Lamport clock bound to one replica: the store-wide high-water mark and,
/// beside it, the high-water mark of each namespace that has been written.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Clock {
    replica: ReplicaId,
    lamport: u64,
    /// Highest lamport of any event in each namespace. Not derivable from
    /// reducer records, which keep only the stamps that won.
    namespaces: BTreeMap<Namespace, u64>,
}

impl Clock {
    /// A clock for `replica` starting at 0.
    pub fn new(replica: ReplicaId) -> Self {
        Clock {
            replica,
            lamport: 0,
            namespaces: BTreeMap::new(),
        }
    }

    /// The replica this clock stamps for.
    pub fn replica(&self) -> &ReplicaId {
        &self.replica
    }

    /// Last issued lamport value.
    pub fn lamport(&self) -> u64 {
        self.lamport
    }

    /// Issue the next lamport value.
    pub fn tick(&mut self) -> u64 {
        self.lamport += 1;
        self.lamport
    }

    /// Advance past an observed lamport value.
    pub fn observe(&mut self, lamport: u64) {
        self.lamport = self.lamport.max(lamport);
    }

    /// Advance past the lamport value of an event in `ns`: the namespace's
    /// high-water mark and the store-wide one.
    pub fn observe_in(&mut self, ns: &Namespace, lamport: u64) {
        self.observe(lamport);
        match self.namespaces.get_mut(ns) {
            Some(cur) => *cur = (*cur).max(lamport),
            None => {
                self.namespaces.insert(ns.clone(), lamport);
            }
        }
    }

    /// High-water mark of `ns`, if any event has been written in it.
    pub fn namespace_lamport(&self, ns: &Namespace) -> Option<u64> {
        self.namespaces.get(ns).copied()
    }

    /// The exportable clock: store-wide and per-namespace high-water marks.
    pub fn state(&self) -> ClockState {
        ClockState {
            lamport: self.lamport,
            namespaces: self.namespaces.clone(),
        }
    }

    /// Advance past every value of an exported clock.
    pub fn observe_state(&mut self, state: &ClockState) {
        self.observe(state.lamport);
        for (ns, lamport) in &state.namespaces {
            self.observe_in(ns, *lamport);
        }
    }
}

/// One requested change: an [`Op`] and the node it applies to. `target` is
/// `None` for `Create` and required for everything else.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Mutation {
    /// Node the op applies to; `None` only for [`Op::Create`].
    pub target: Option<NodeId>,
    /// Actor on whose behalf the change is written.
    pub by: Option<ActorId>,
    /// The op. For `EdgeAdd` / `RefAdd` the embedded id is derived by the
    /// store and the edge's `from` is set to `target`.
    pub op: Op,
}

impl Mutation {
    /// A create mutation.
    pub fn create(kind: impl Into<String>, props: Props) -> Self {
        Mutation {
            target: None,
            by: None,
            op: Op::Create {
                kind: kind.into(),
                props,
            },
        }
    }

    /// Any op on an existing node.
    pub fn on(target: NodeId, op: Op) -> Self {
        Mutation {
            target: Some(target),
            by: None,
            op,
        }
    }

    /// Add an edge `from -> to` of type `ty`.
    pub fn edge_add(from: NodeId, to: NodeId, ty: impl Into<String>, props: Props) -> Self {
        Mutation::on(
            from,
            Op::EdgeAdd(Edge {
                id: EdgeId::ZERO,
                from,
                to,
                ty: ty.into(),
                props,
            }),
        )
    }

    /// Attach an external reference to `target`.
    pub fn ref_add(
        target: NodeId,
        kind: RefKind,
        ref_target: impl Into<String>,
        role: Option<String>,
    ) -> Self {
        Mutation::on(
            target,
            Op::RefAdd(ExternalRef {
                id: RefId::ZERO,
                kind,
                target: ref_target.into(),
                role,
            }),
        )
    }

    /// Set the acting actor.
    pub fn by(mut self, actor: impl Into<ActorId>) -> Self {
        self.by = Some(actor.into());
        self
    }
}

/// What an [`Store::apply`] call did.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ApplyReport {
    /// Ids of nodes created, in mutation order.
    pub created: Vec<NodeId>,
    /// Number of iotas appended to the journal.
    pub iotas: usize,
    /// The commit report of an implicit (outside-a-transaction) command on
    /// a journal-authority store: its durable receipt is never discarded.
    /// `None` inside a transaction (staged, not yet durable) and for the
    /// reference/transport stores.
    pub commit: Option<crate::txn::CommitReport>,
}

/// Journal + projection + clock, with complete-command transactions.
///
/// The projection held here is the in-memory **reference** implementation
/// of the reducer state. Reads go through [`GraphRead`] (fallible, owned);
/// inside a transaction they see the transaction-owned working state.
/// [`Store::projection`] / [`Store::get`] / [`Store::nodes`] borrow the
/// reference projection directly and exist for the reference oracle and
/// tests; application code uses [`GraphRead`].
pub struct Store<J: Journal> {
    journal: J,
    projection: Projection,
    clock: Clock,
    policy: MergeTable,
    appspec: Option<AppSpec>,
    /// Edge types for which a cycle is rejected at write time.
    /// Default: `{"blocks"}`.
    pub blocking_edge_types: BTreeSet<String>,
    /// Registered triggers and dispatch state (see [`crate::trigger`]).
    pub(crate) triggers: crate::trigger::Triggers<J>,
    /// The active transaction, if any.
    txn: Option<TxnState>,
    /// Recorded state the store was opened from, if any (see
    /// [`Store::open_with_base`]). The journal holds only later events.
    base: Option<Base>,
}

/// The state a store was opened from: what [`Store::rebuild`] starts from
/// instead of nothing.
struct Base {
    projection: Projection,
    clock: ClockState,
    namespaces: BTreeSet<Namespace>,
}

/// Snapshot of the working state at `begin` or a savepoint.
struct Mark {
    projection: Projection,
    clock: Clock,
    pending: usize,
    events: usize,
}

/// An active transaction: the committed state to restore on rollback, the
/// iotas and trigger events not yet published, and nested savepoints.
struct TxnState {
    base: Mark,
    pending: Vec<Iota>,
    events: Vec<crate::trigger::Event>,
    savepoints: Vec<Mark>,
}

/// One validated batch, not yet published anywhere.
struct Staged {
    projection: Projection,
    clock: Clock,
    iotas: Vec<Iota>,
    events: Vec<crate::trigger::Event>,
    report: ApplyReport,
}

fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| i64::try_from(d.as_millis()).unwrap_or(i64::MAX))
        .unwrap_or(0)
}

/// Group iotas into per-namespace sections in first-write order, each
/// section keeping issue order.
fn sections(iotas: &[Iota]) -> Vec<(Namespace, Vec<Iota>)> {
    let mut out: Vec<(Namespace, Vec<Iota>)> = Vec::new();
    for iota in iotas {
        match out.iter_mut().find(|(ns, _)| ns == &iota.ns) {
            Some((_, v)) => v.push(iota.clone()),
            None => out.push((iota.ns.clone(), vec![iota.clone()])),
        }
    }
    out
}

impl<J: Journal> Store<J> {
    /// Open a store over `journal` for `replica` with the default merge
    /// table. The projection starts empty; call [`Store::rebuild`] to fold
    /// an existing journal.
    pub fn new(journal: J, replica: ReplicaId) -> Self {
        Store {
            journal,
            projection: Projection::new(),
            clock: Clock::new(replica),
            policy: MergeTable::new(),
            appspec: None,
            blocking_edge_types: BTreeSet::from(["blocks".to_string()]),
            triggers: crate::trigger::Triggers::default(),
            txn: None,
            base: None,
        }
    }

    /// Open and immediately rebuild from the journal.
    pub fn open(journal: J, replica: ReplicaId) -> Result<Self> {
        let mut store = Self::new(journal, replica);
        store.rebuild()?;
        Ok(store)
    }

    /// Open a store from recorded state and then replay `journal` on top
    /// of it (ADR 0021). `base` stands for the history that produced it:
    /// `journal` holds only the events written after it.
    ///
    /// The store keeps the base. [`Store::rebuild`] starts from the base
    /// records and clock instead of nothing, and
    /// [`CommandStore::journal_namespaces`](crate::CommandStore::journal_namespaces)
    /// reports the base's namespaces along with the journal's. With the
    /// same `replica`, such a store issues the same stamps and identifiers
    /// as the store the base was exported from.
    ///
    /// `invalid_args` if `base` fails [`BaseState::check`].
    pub fn open_with_base(journal: J, replica: ReplicaId, base: BaseState) -> Result<Self> {
        let mut store = Self::new(journal, replica).with_base(base)?;
        store.rebuild()?;
        Ok(store)
    }

    /// Install recorded state as this store's base without reading the
    /// journal: the working state becomes exactly `base`. Call
    /// [`Store::rebuild`] to fold the journal on top (as
    /// [`Store::open_with_base`] does). Only for a store that has not been
    /// written or rebuilt.
    pub fn with_base(mut self, base: BaseState) -> Result<Self> {
        base.check()?;
        if self.txn.is_some() || self.base.is_some() || self.projection.records().next().is_some() {
            return Err(Error::Conflict(
                "a base can only be installed on a store with no state".into(),
            ));
        }
        let namespaces = base.namespaces();
        let BaseState { records, clock } = base;
        let projection = Projection::from_records(records);
        self.projection = projection.clone();
        self.clock.observe_state(&clock);
        self.base = Some(Base {
            projection,
            clock,
            namespaces,
        });
        Ok(self)
    }

    /// Every reducer record and the clock of the committed state: what
    /// [`Store::open_with_base`] takes. Records are in node id order and
    /// include tombstoned nodes and records that have no create yet.
    /// Writes of an active transaction are not included.
    pub fn base_state(&self) -> BaseState {
        let (projection, clock) = match &self.txn {
            Some(t) => (&t.base.projection, &t.base.clock),
            None => (&self.projection, &self.clock),
        };
        BaseState {
            records: projection.records().cloned().collect(),
            clock: clock.state(),
        }
    }

    /// Namespaces that hold state: those of the journal and, for a store
    /// opened from recorded state, those of its base. Sorted.
    pub fn namespaces(&self) -> Result<Vec<Namespace>> {
        let mut all: BTreeSet<Namespace> = self.journal.namespaces()?.into_iter().collect();
        if let Some(base) = &self.base {
            all.extend(base.namespaces.iter().cloned());
        }
        Ok(all.into_iter().collect())
    }

    /// Replace the merge table (takes effect for future folds / rebuilds).
    pub fn with_policy(mut self, policy: MergeTable) -> Self {
        self.policy = policy;
        self
    }

    /// Replace the blocking edge type set.
    pub fn with_blocking_edge_types(mut self, types: BTreeSet<String>) -> Self {
        self.blocking_edge_types = types;
        self
    }

    /// Attach an [`AppSpec`]: every future [`Store::apply`] enforces it, and
    /// `blocking_edge_types` is replaced by the spec's blocking edge types.
    pub fn with_appspec(mut self, spec: AppSpec) -> Self {
        self.blocking_edge_types = spec.blocking_edge_types();
        self.appspec = Some(spec);
        self
    }

    /// Attach, replace or (with `None`) detach the [`AppSpec`] in place.
    /// Detaching restores the default blocking edge types (`{"blocks"}`),
    /// so a long-lived handle can move between specs. The spec is
    /// per-request validation context, not transactional state.
    pub fn set_appspec(&mut self, spec: Option<AppSpec>) {
        match spec {
            Some(spec) => {
                self.blocking_edge_types = spec.blocking_edge_types();
                self.appspec = Some(spec);
            }
            None => {
                self.blocking_edge_types = BTreeSet::from(["blocks".to_string()]);
                self.appspec = None;
            }
        }
    }

    /// The attached app spec, if any.
    pub fn appspec(&self) -> Option<&AppSpec> {
        self.appspec.as_ref()
    }

    /// The merge table in use.
    pub fn policy(&self) -> &MergeTable {
        &self.policy
    }

    /// The clock: inside a transaction, the transaction's working clock;
    /// otherwise the published (committed) clock.
    pub fn clock(&self) -> &Clock {
        &self.clock
    }

    /// The published (committed) clock, even inside a transaction.
    pub fn committed_clock(&self) -> &Clock {
        match &self.txn {
            Some(t) => &t.base.clock,
            None => &self.clock,
        }
    }

    /// The underlying journal. It holds committed iotas only; a
    /// transaction's writes reach it at [`Transactional::commit`].
    pub fn journal(&self) -> &J {
        &self.journal
    }

    /// Iotas written by the active transaction and not yet committed (empty
    /// outside a transaction), in issue order.
    pub fn pending(&self) -> &[Iota] {
        self.txn.as_ref().map_or(&[], |t| &t.pending)
    }

    /// The reference projection (transaction-owned working state inside a
    /// transaction). Reference-oracle access; prefer [`GraphRead`].
    pub fn projection(&self) -> &Projection {
        &self.projection
    }

    /// Look up a node in the reference projection. Reference-oracle access;
    /// prefer [`GraphRead::node`].
    pub fn get(&self, id: &NodeId) -> Option<&Node> {
        self.projection.get(id)
    }

    /// Nodes in `ns` of the reference projection, in id order.
    /// Reference-oracle access; prefer [`GraphRead::nodes_in`].
    pub fn nodes<'a>(&'a self, ns: &'a Namespace) -> impl Iterator<Item = &'a Node> + 'a {
        self.projection.nodes().filter(move |n| &n.ns == ns)
    }

    /// Clear the projection and re-fold every namespace from the journal.
    /// The clock is advanced past every replayed lamport, store-wide and
    /// in the event's namespace.
    ///
    /// A store opened from recorded state ([`Store::open_with_base`])
    /// starts from its base records and clock instead of nothing, so a
    /// rebuild never loses them.
    ///
    /// Inside a transaction this is a catch-up of the committed journal and
    /// is only allowed before the transaction has written anything (it
    /// becomes the transaction's new base); otherwise it is a `conflict`.
    pub fn rebuild(&mut self) -> Result<()> {
        if let Some(t) = &self.txn
            && (!t.pending.is_empty() || !t.savepoints.is_empty())
        {
            return Err(Error::Conflict(
                "cannot rebuild inside a transaction that has pending writes".into(),
            ));
        }
        let mut clock = self.clock.clone();
        let mut fresh = match &self.base {
            Some(base) => {
                clock.observe_state(&base.clock);
                base.projection.clone()
            }
            None => Projection::new(),
        };
        for ns in self.journal.namespaces()? {
            for iota in self.journal.replay(&ns)? {
                clock.observe_in(&iota.ns, iota.lamport);
                fresh.fold(&iota, &self.policy);
            }
        }
        self.projection = fresh;
        self.clock = clock;
        if let Some(t) = &mut self.txn {
            t.base.projection = self.projection.clone();
            t.base.clock = self.clock.clone();
        }
        Ok(())
    }

    /// Apply `muts` atomically in `ns`.
    ///
    /// Every mutation is turned into an iota, admitted ([`admit`]) against a
    /// scratch copy of the working state (which already includes earlier
    /// iotas of the same batch); only when all pass is the batch accepted.
    /// A rejected batch changes nothing (working state, clock, pending
    /// iotas).
    ///
    /// Outside a transaction an accepted batch is journaled and published
    /// immediately (an implicit single-batch transaction). Inside a
    /// transaction it joins the transaction's pending writes and is
    /// journaled and published at [`Transactional::commit`].
    ///
    /// With an [`AppSpec`] attached ([`Store::with_appspec`]) each mutation
    /// is additionally checked against the spec; violations are
    /// [`Error::AppSpecViolation`].
    pub fn apply(&mut self, ns: &Namespace, muts: Vec<Mutation>) -> Result<ApplyReport> {
        let staged = self.stage(ns, muts)?;
        let Staged {
            projection,
            clock,
            iotas,
            events,
            report,
        } = staged;
        match &mut self.txn {
            Some(t) => {
                self.projection = projection;
                self.clock = clock;
                t.pending.extend(iotas);
                t.events.extend(events);
            }
            None => {
                self.journal.append_batch(&sections(&iotas))?;
                self.projection = projection;
                self.clock = clock;
                if self.has_triggers() {
                    // Synchronous; writes made by triggers are queued, not
                    // recursed.
                    self.dispatch_events(events);
                }
            }
        }
        Ok(report)
    }

    /// Build and admit one batch against a scratch copy of the working
    /// state. Pure with respect to `self`.
    fn stage(&self, ns: &Namespace, muts: Vec<Mutation>) -> Result<Staged> {
        let mut scratch = self.projection.clone();
        let mut clock = self.clock.clone();
        let mut iotas = Vec::with_capacity(muts.len());
        let mut report = ApplyReport::default();
        let watch = self.has_triggers();
        let depth = self.trigger_event_depth();
        let mut events = Vec::new();

        for mut m in muts {
            if let Some(spec) = &self.appspec {
                spec.prepare_op(&mut m.op);
            }
            let iota = self.build_iota(ns, &mut clock, m)?;
            clock.observe_in(ns, iota.lamport);
            admit(
                &scratch,
                &self.blocking_edge_types,
                self.appspec.as_ref(),
                ns,
                &iota,
            )?;
            if iota.op.is_create() {
                report.created.push(iota.target);
            }
            let before = if watch {
                scratch.get(&iota.target).cloned()
            } else {
                None
            };
            scratch.fold(&iota, &self.policy);
            if watch {
                crate::trigger::derive_events(
                    &iota,
                    before.as_ref(),
                    scratch.get(&iota.target),
                    depth,
                    &mut events,
                );
            }
            iotas.push(iota);
        }
        report.iotas = iotas.len();
        Ok(Staged {
            projection: scratch,
            clock,
            iotas,
            events,
            report,
        })
    }

    /// Predict the ids [`Store::apply`] would assign to the creates in
    /// `muts` (in order), without validating or writing anything.
    ///
    /// Node ids are content hashes of the create iota (`at` excluded), and
    /// the lamport values are issued from the current (working) clock, so
    /// the prediction is exact provided `apply(ns, muts)` is the next write
    /// to this store. This lets a caller build one transactional batch whose
    /// later mutations (edges, labels) reference nodes created earlier in
    /// the same batch.
    pub fn predict_create_ids(&self, ns: &Namespace, muts: &[Mutation]) -> Result<Vec<NodeId>> {
        let mut clock = self.clock.clone();
        let mut ids = Vec::new();
        for m in muts {
            let mut m = m.clone();
            if let Some(spec) = &self.appspec {
                spec.prepare_op(&mut m.op);
            }
            let iota = self.build_iota(ns, &mut clock, m)?;
            if iota.op.is_create() {
                ids.push(iota.target);
            }
        }
        Ok(ids)
    }

    fn build_iota(&self, ns: &Namespace, clock: &mut Clock, m: Mutation) -> Result<Iota> {
        build_iota(ns, clock, m, now_ms())
    }

    fn mark(&self) -> Mark {
        let t = self.txn.as_ref();
        Mark {
            projection: self.projection.clone(),
            clock: self.clock.clone(),
            pending: t.map_or(0, |t| t.pending.len()),
            events: t.map_or(0, |t| t.events.len()),
        }
    }

    fn no_txn() -> Error {
        Error::Internal("no transaction is active".into())
    }
}

impl<J: Journal> Transactional for Store<J> {
    fn begin(&mut self) -> Result<()> {
        if self.txn.is_some() {
            return Err(Error::Internal(
                "a transaction is already active (use a savepoint to nest)".into(),
            ));
        }
        self.txn = Some(TxnState {
            base: self.mark(),
            pending: Vec::new(),
            events: Vec::new(),
            savepoints: Vec::new(),
        });
        Ok(())
    }

    fn commit(&mut self) -> Result<CommitReport> {
        let t = self.txn.take().ok_or_else(Self::no_txn)?;
        let sections = sections(&t.pending);
        if let Err(e) = self.journal.append_batch(&sections) {
            // Nothing is published: restore the committed state and return
            // the original error.
            self.projection = t.base.projection;
            self.clock = t.base.clock;
            return Err(e);
        }
        let report = CommitReport {
            iotas: t.pending.len(),
            namespaces: sections.into_iter().map(|(ns, _)| ns).collect(),
            lamport: self.clock.lamport(),
            receipt: None,
        };
        if self.has_triggers() {
            self.dispatch_events(t.events);
        }
        Ok(report)
    }

    fn rollback(&mut self) -> Result<()> {
        let t = self.txn.take().ok_or_else(Self::no_txn)?;
        self.projection = t.base.projection;
        self.clock = t.base.clock;
        Ok(())
    }

    fn in_transaction(&self) -> bool {
        self.txn.is_some()
    }

    fn savepoint(&mut self) -> Result<SavepointId> {
        let mark = self.mark();
        let t = self.txn.as_mut().ok_or_else(Self::no_txn)?;
        t.savepoints.push(mark);
        Ok(SavepointId(t.savepoints.len() - 1))
    }

    fn rollback_to(&mut self, sp: SavepointId) -> Result<()> {
        let t = self.txn.as_mut().ok_or_else(Self::no_txn)?;
        if sp.0 >= t.savepoints.len() {
            return Err(Error::Internal(format!("unknown savepoint {}", sp.0)));
        }
        let mark = t.savepoints.drain(sp.0..).next().expect("checked above");
        t.pending.truncate(mark.pending);
        t.events.truncate(mark.events);
        self.projection = mark.projection;
        self.clock = mark.clock;
        Ok(())
    }

    fn release(&mut self, sp: SavepointId) -> Result<()> {
        let t = self.txn.as_mut().ok_or_else(Self::no_txn)?;
        if sp.0 >= t.savepoints.len() {
            return Err(Error::Internal(format!("unknown savepoint {}", sp.0)));
        }
        t.savepoints.truncate(sp.0);
        Ok(())
    }
}

impl<J: Journal> GraphRead for Store<J> {
    fn node(&self, id: &NodeId) -> Result<Option<Node>> {
        self.projection.node(id)
    }

    fn merge_record(&self, id: &NodeId) -> Result<Option<NodeRecord>> {
        self.projection.merge_record(id)
    }

    fn scan_nodes(
        &self,
        ns: Option<&Namespace>,
        after: Option<&NodeId>,
        limit: usize,
    ) -> Result<Vec<Node>> {
        self.projection.scan_nodes(ns, after, limit)
    }

    fn outgoing(&self, id: &NodeId) -> Result<Vec<Edge>> {
        self.projection.outgoing(id)
    }

    fn incoming(&self, id: &NodeId) -> Result<Vec<Edge>> {
        self.projection.incoming(id)
    }

    fn edge(&self, from: &NodeId, id: &EdgeId) -> Result<Option<Edge>> {
        self.projection.edge(from, id)
    }

    fn closes_cycle(&self, from: &NodeId, to: &NodeId, types: &BTreeSet<String>) -> Result<bool> {
        self.projection.closes_cycle(from, to, types)
    }
}

/// Turn one [`Mutation`] into a stamped iota in `ns`: tick `clock`, set
/// `at`, resolve the target and derive the content id of a create / edge /
/// ref (see [`Iota`]). This is the single event-construction rule shared
/// by every backend (the reference [`Store`] and native stores); it does
/// not validate (see [`admit`]).
pub fn build_iota(ns: &Namespace, clock: &mut Clock, m: Mutation, at: i64) -> Result<Iota> {
    let mut iota = Iota {
        lamport: clock.tick(),
        replica: clock.replica().clone(),
        at,
        ns: ns.clone(),
        target: NodeId::ZERO,
        by: m.by,
        op: m.op,
    };
    match (&m.target, &iota.op) {
        (Some(_), Op::Create { .. }) => {
            return Err(Error::InvalidArgs(
                "create must not specify a target".into(),
            ));
        }
        (None, Op::Create { .. }) => {}
        (None, _) => {
            return Err(Error::InvalidArgs("mutation requires a target".into()));
        }
        (Some(t), _) => iota.target = *t,
    }
    let target = iota.target;
    match &mut iota.op {
        Op::EdgeAdd(edge) => {
            edge.from = target;
            edge.id = EdgeId::ZERO;
        }
        Op::RefAdd(r) => r.id = RefId::ZERO,
        _ => {}
    }
    let digest = iota.content_id();
    match &mut iota.op {
        Op::Create { .. } => iota.target = NodeId::from_bytes(digest),
        Op::EdgeAdd(edge) => edge.id = EdgeId::from_bytes(digest),
        Op::RefAdd(r) => r.id = RefId::from_bytes(digest),
        _ => {}
    }
    Ok(iota)
}

/// New-mutation admission: validate one freshly built `iota` in `ns`
/// against the working state `read` (which must already include earlier
/// iotas of the same batch), the blocking edge types and, if given, the
/// app spec.
///
/// This is the write-time check only. Replay / original-event import never
/// calls it: valid merged history may contain states (such as a blocking
/// cycle) that a local write would be refused. Every read is fallible and a
/// read error is returned as-is — a storage failure never turns into
/// `not_found` or into a passing check.
pub fn admit<R: GraphRead + ?Sized>(
    read: &R,
    blocking: &BTreeSet<String>,
    spec: Option<&AppSpec>,
    ns: &Namespace,
    iota: &Iota,
) -> Result<()> {
    validate(read, blocking, ns, iota)?;
    if let Some(spec) = spec {
        validate_appspec(spec, read, iota)?;
    }
    Ok(())
}

/// App-spec checks. Runs after [`validate`], so the target node (and an
/// edge's `to` node) are known to exist.
fn validate_appspec<R: GraphRead + ?Sized>(spec: &AppSpec, read: &R, iota: &Iota) -> Result<()> {
    match &iota.op {
        Op::Create { kind, props } => spec.check_create(kind, props),
        op => {
            let node = read
                .node(&iota.target)?
                .ok_or_else(|| Error::NotFound(format!("node {}", iota.target.short())))?;
            let edge_to = match op {
                Op::EdgeAdd(edge) => read.node(&edge.to)?,
                _ => None,
            };
            spec.check_op(&node, op, edge_to.as_ref())
        }
    }
}

fn validate<R: GraphRead + ?Sized>(
    read: &R,
    blocking: &BTreeSet<String>,
    ns: &Namespace,
    iota: &Iota,
) -> Result<()> {
    if let Op::Create { kind, .. } = &iota.op {
        if kind.is_empty() {
            return Err(Error::InvalidArgs("create requires a kind".into()));
        }
        if read.node(&iota.target)?.is_some() {
            return Err(Error::Conflict(format!(
                "node {} already exists",
                iota.target.short()
            )));
        }
        return Ok(());
    }

    let node = read
        .node(&iota.target)?
        .ok_or_else(|| Error::NotFound(format!("node {}", iota.target.short())))?;
    if &node.ns != ns {
        return Err(Error::InvalidArgs(format!(
            "node {} belongs to namespace {}, not {ns}",
            iota.target.short(),
            node.ns
        )));
    }
    if node.tombstoned {
        return Err(Error::Conflict(format!(
            "node {} is tombstoned",
            iota.target.short()
        )));
    }

    match &iota.op {
        Op::Set { field, .. } if field.is_empty() => {
            Err(Error::InvalidArgs("set requires a field name".into()))
        }
        Op::LabelAdd { label } | Op::LabelRemove { label } if label.is_empty() => {
            Err(Error::InvalidArgs("label must not be empty".into()))
        }
        Op::EdgeAdd(edge) => {
            if edge.ty.is_empty() {
                return Err(Error::InvalidArgs("edge requires a type".into()));
            }
            let to = read
                .node(&edge.to)?
                .ok_or_else(|| Error::NotFound(format!("node {}", edge.to.short())))?;
            if to.tombstoned {
                return Err(Error::Conflict(format!(
                    "node {} is tombstoned",
                    edge.to.short()
                )));
            }
            if blocking.contains(&edge.ty) && read.closes_cycle(&edge.from, &edge.to, blocking)? {
                return Err(Error::Conflict(format!(
                    "edge {} -> {} ({}) would create a cycle",
                    edge.from.short(),
                    edge.to.short(),
                    edge.ty
                )));
            }
            Ok(())
        }
        Op::EdgeRemove { id } => read
            .edge(&iota.target, id)?
            .map(|_| ())
            .ok_or_else(|| Error::NotFound(format!("edge {}", id.short()))),
        Op::RefRemove { id } => node
            .refs
            .iter()
            .any(|r| &r.id == id)
            .then_some(())
            .ok_or_else(|| Error::NotFound(format!("ref {}", id.short()))),
        _ => Ok(()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::journal::MemoryJournal;
    use crate::merge::Merge;
    use serde_json::json;

    fn store() -> Store<MemoryJournal> {
        Store::new(MemoryJournal::new(), ReplicaId::new("r1"))
    }

    fn ns() -> Namespace {
        Namespace::default()
    }

    fn create(s: &mut Store<MemoryJournal>, kind: &str) -> NodeId {
        s.apply(&ns(), vec![Mutation::create(kind, Props::new())])
            .unwrap()
            .created[0]
    }

    /// Build a store with a mixed stream of every op kind.
    fn mixed_stream() -> (Store<MemoryJournal>, Vec<NodeId>) {
        let mut s = store().with_policy(MergeTable::new().with("tags", Merge::Union));
        let r = s
            .apply(
                &ns(),
                vec![
                    Mutation::create("issue", Props::from([("title".into(), json!("a"))]))
                        .by("alice"),
                    Mutation::create("issue", Props::new()),
                    Mutation::create("rule", Props::new()),
                ],
            )
            .unwrap();
        let [a, b, c] = r.created[..] else {
            panic!("expected three creates");
        };
        s.apply(
            &ns(),
            vec![
                Mutation::on(
                    a,
                    Op::Set {
                        field: "title".into(),
                        value: json!("A"),
                    },
                ),
                Mutation::on(
                    a,
                    Op::Set {
                        field: "tags".into(),
                        value: json!(["x"]),
                    },
                ),
                Mutation::on(
                    a,
                    Op::Set {
                        field: "tags".into(),
                        value: json!(["y"]),
                    },
                ),
                Mutation::on(a, Op::LabelAdd { label: "p1".into() }),
                Mutation::on(
                    a,
                    Op::LabelAdd {
                        label: "tmp".into(),
                    },
                ),
                Mutation::on(
                    a,
                    Op::LabelRemove {
                        label: "tmp".into(),
                    },
                ),
                Mutation::edge_add(a, b, "blocks", Props::new()),
                Mutation::edge_add(b, c, "blocks", Props::new()),
                Mutation::edge_add(c, a, "parent", Props::from([("w".into(), json!(1))])),
                Mutation::ref_add(
                    a,
                    RefKind::Url,
                    "https://example.com",
                    Some("source".into()),
                ),
                Mutation::ref_add(b, RefKind::Commit, "deadbeef", None),
                Mutation::on(
                    b,
                    Op::Comment {
                        body: "hello".into(),
                    },
                )
                .by("bob"),
                Mutation::on(
                    b,
                    Op::Close {
                        reason: Some("done".into()),
                    },
                ),
                Mutation::on(
                    c,
                    Op::GateResolve {
                        by: ActorId::new("carol"),
                    },
                ),
                Mutation::on(c, Op::Tombstone),
            ],
        )
        .unwrap();
        (s, vec![a, b, c])
    }

    #[test]
    fn apply_creates_and_reports() {
        let mut s = store();
        let r = s
            .apply(
                &ns(),
                vec![
                    Mutation::create("issue", Props::new()),
                    Mutation::create("issue", Props::new()),
                ],
            )
            .unwrap();
        assert_eq!(r.created.len(), 2);
        assert_eq!(r.iotas, 2);
        assert_ne!(r.created[0], r.created[1]);
        assert_eq!(s.nodes(&ns()).count(), 2);
        assert_eq!(s.journal().len(), 2);
        assert_eq!(s.clock().lamport(), 2);
        let n = s.get(&r.created[0]).unwrap();
        assert_eq!(n.kind, "issue");
        assert_eq!(n.status, "open");
        assert!(n.created_at > 0);
    }

    #[test]
    fn mixed_stream_projection_is_correct() {
        let (s, ids) = mixed_stream();
        let a = s.get(&ids[0]).unwrap();
        assert_eq!(a.props["title"], json!("A"));
        assert_eq!(a.props["tags"], json!(["x", "y"]));
        assert_eq!(a.labels.iter().cloned().collect::<Vec<_>>(), vec!["p1"]);
        assert_eq!(a.edges_out.len(), 1);
        assert_eq!(a.edges_out[0].to, ids[1]);
        assert_eq!(a.refs.len(), 1);
        assert_eq!(a.refs[0].role.as_deref(), Some("source"));
        assert_eq!(s.projection().edges_in(&ids[0]).count(), 1);
        let b = s.get(&ids[1]).unwrap();
        assert_eq!(b.status, "closed");
        assert_eq!(b.close_reason.as_deref(), Some("done"));
        assert_eq!(b.comments.len(), 1);
        assert_eq!(b.comments[0].by, Some(ActorId::new("bob")));
        let c = s.get(&ids[2]).unwrap();
        assert!(c.tombstoned);
        assert_eq!(c.gate_resolved_by, vec![ActorId::new("carol")]);
    }

    #[test]
    fn cold_rebuild_matches_live_projection() {
        let (mut s, _) = mixed_stream();
        let snapshot = s.projection().clone();
        assert!(!snapshot.is_empty());
        s.rebuild().unwrap();
        assert_eq!(s.projection(), &snapshot);

        // A fresh store over the same journal also matches.
        let journal = s.journal().clone();
        let fresh = Store::open(journal, ReplicaId::new("r2"))
            .unwrap()
            .with_policy(MergeTable::new().with("tags", Merge::Union));
        let mut fresh = fresh;
        fresh.rebuild().unwrap();
        assert_eq!(fresh.projection(), &snapshot);
        assert_eq!(fresh.clock().lamport(), s.clock().lamport());
    }

    #[test]
    fn shuffled_fold_order_converges() {
        let (s, ids) = mixed_stream();
        let policy = s.policy().clone();
        let mut iotas = s.journal().replay(&ns()).unwrap();
        // #14: a same-id replacement that moves an edge from b to c. Apply
        // derives fresh edge ids, so the two iotas are crafted; the loser
        // goes first so the replayed order is the one that left a stale
        // incoming entry before the fix.
        let (a, b, c) = (ids[0], ids[1], ids[2]);
        let l = s.clock().lamport();
        let add = |lamport: u64, replica: &str, to: NodeId, id: EdgeId| Iota {
            lamport,
            replica: ReplicaId::new(replica),
            at: 5_000 + lamport as i64,
            ns: ns(),
            target: a,
            by: None,
            op: Op::EdgeAdd(Edge {
                id,
                from: a,
                to,
                ty: "related".into(),
                props: Props::new(),
            }),
        };
        let mut loser = add(l + 1, "r1", b, EdgeId::ZERO);
        let id = loser.derived_edge_id();
        if let Op::EdgeAdd(e) = &mut loser.op {
            e.id = id;
        }
        iotas.push(loser);
        iotas.push(add(l + 2, "r9", c, id));
        let mut expected = Projection::new();
        for i in &iotas {
            expected.fold(i, &policy);
        }
        assert_eq!(
            expected,
            Projection::from_records(expected.records().cloned())
        );
        assert!(expected.edges_in(&c).any(|e| e.id == id));
        assert!(!expected.edges_in(&b).any(|e| e.id == id));
        // `(i * 7 + 3) % n` below is a permutation only when 7 does not
        // divide n.
        assert_ne!(iotas.len() % 7, 0, "adjust the stream length");

        let orders: Vec<Vec<usize>> = {
            let n = iotas.len();
            let mut v = Vec::new();
            v.push((0..n).rev().collect());
            v.push((0..n).map(|i| (i * 7 + 3) % n).collect());
            // Deterministic LCG shuffles.
            let mut seed: u64 = 0x9E37_79B9_7F4A_7C15;
            for _ in 0..5 {
                let mut idx: Vec<usize> = (0..n).collect();
                for i in (1..n).rev() {
                    seed = seed
                        .wrapping_mul(6364136223846793005)
                        .wrapping_add(1442695040888963407);
                    let j = (seed >> 33) as usize % (i + 1);
                    idx.swap(i, j);
                }
                v.push(idx);
            }
            v
        };
        for order in orders {
            let mut p = Projection::new();
            for i in order {
                p.fold(&iotas[i], &policy);
            }
            assert_eq!(p, expected);
        }
    }

    #[test]
    fn blocking_cycle_rejected_transactionally() {
        let mut s = store();
        let a = create(&mut s, "issue");
        let b = create(&mut s, "issue");
        let journal_len = s.journal().len();
        let lamport = s.clock().lamport();
        let err = s
            .apply(
                &ns(),
                vec![
                    Mutation::edge_add(a, b, "blocks", Props::new()),
                    Mutation::edge_add(b, a, "blocks", Props::new()),
                ],
            )
            .unwrap_err();
        assert_eq!(err.code(), "conflict");
        assert_eq!(err.exit_code(), 4);
        // Nothing from the batch leaked.
        assert_eq!(s.get(&a).unwrap().edges_out.len(), 0);
        assert_eq!(s.get(&b).unwrap().edges_out.len(), 0);
        assert_eq!(s.journal().len(), journal_len);
        assert_eq!(s.clock().lamport(), lamport);

        // Across separate applies the second edge is still rejected.
        s.apply(
            &ns(),
            vec![Mutation::edge_add(a, b, "blocks", Props::new())],
        )
        .unwrap();
        let err = s
            .apply(
                &ns(),
                vec![Mutation::edge_add(b, a, "blocks", Props::new())],
            )
            .unwrap_err();
        assert_eq!(err.code(), "conflict");
        // Self-loops are cycles too.
        let err = s
            .apply(
                &ns(),
                vec![Mutation::edge_add(a, a, "blocks", Props::new())],
            )
            .unwrap_err();
        assert_eq!(err.code(), "conflict");
    }

    #[test]
    fn longer_blocking_cycle_rejected() {
        let mut s = store();
        let a = create(&mut s, "issue");
        let b = create(&mut s, "issue");
        let c = create(&mut s, "issue");
        s.apply(
            &ns(),
            vec![
                Mutation::edge_add(a, b, "blocks", Props::new()),
                Mutation::edge_add(b, c, "blocks", Props::new()),
            ],
        )
        .unwrap();
        let err = s
            .apply(
                &ns(),
                vec![Mutation::edge_add(c, a, "blocks", Props::new())],
            )
            .unwrap_err();
        assert_eq!(err.code(), "conflict");
        // Removing the a->b edge breaks the chain and the add succeeds.
        let eid = s.get(&a).unwrap().edges_out[0].id;
        s.apply(&ns(), vec![Mutation::on(a, Op::EdgeRemove { id: eid })])
            .unwrap();
        s.apply(
            &ns(),
            vec![Mutation::edge_add(c, a, "blocks", Props::new())],
        )
        .unwrap();
    }

    #[test]
    fn non_blocking_edge_types_allow_cycles() {
        let mut s = store();
        let a = create(&mut s, "issue");
        let b = create(&mut s, "issue");
        s.apply(
            &ns(),
            vec![
                Mutation::edge_add(a, b, "related", Props::new()),
                Mutation::edge_add(b, a, "related", Props::new()),
            ],
        )
        .unwrap();
        assert_eq!(s.get(&a).unwrap().edges_out.len(), 1);
        assert_eq!(s.get(&b).unwrap().edges_out.len(), 1);

        // The blocking set is configurable.
        let mut s2 = store().with_blocking_edge_types(BTreeSet::from(["related".to_string()]));
        let a = create(&mut s2, "issue");
        let b = create(&mut s2, "issue");
        let err = s2
            .apply(
                &ns(),
                vec![
                    Mutation::edge_add(a, b, "related", Props::new()),
                    Mutation::edge_add(b, a, "related", Props::new()),
                ],
            )
            .unwrap_err();
        assert_eq!(err.code(), "conflict");
        s2.apply(
            &ns(),
            vec![
                Mutation::edge_add(a, b, "blocks", Props::new()),
                Mutation::edge_add(b, a, "blocks", Props::new()),
            ],
        )
        .unwrap();
    }

    #[test]
    fn tombstone_rejects_further_ops() {
        let mut s = store();
        let a = create(&mut s, "issue");
        let b = create(&mut s, "issue");
        s.apply(&ns(), vec![Mutation::on(a, Op::Tombstone)])
            .unwrap();
        for op in [
            Op::Set {
                field: "x".into(),
                value: json!(1),
            },
            Op::LabelAdd { label: "l".into() },
            Op::Reopen,
            Op::Tombstone,
            Op::Comment { body: "c".into() },
        ] {
            let err = s.apply(&ns(), vec![Mutation::on(a, op)]).unwrap_err();
            assert_eq!(err.code(), "conflict");
        }
        // Edges into a tombstoned node are rejected too.
        let err = s
            .apply(
                &ns(),
                vec![Mutation::edge_add(b, a, "blocks", Props::new())],
            )
            .unwrap_err();
        assert_eq!(err.code(), "conflict");
        // Same batch: tombstone then op is rejected as a whole.
        let before = s.journal().len();
        let err = s
            .apply(
                &ns(),
                vec![
                    Mutation::on(b, Op::Tombstone),
                    Mutation::on(b, Op::LabelAdd { label: "l".into() }),
                ],
            )
            .unwrap_err();
        assert_eq!(err.code(), "conflict");
        assert!(!s.get(&b).unwrap().tombstoned);
        assert_eq!(s.journal().len(), before);
    }

    #[test]
    fn validation_errors() {
        let mut s = store();
        let a = create(&mut s, "issue");
        let missing = NodeId::from_bytes([9; 32]);

        let err = s
            .apply(&ns(), vec![Mutation::on(missing, Op::Reopen)])
            .unwrap_err();
        assert_eq!(err.code(), "not_found");

        let err = s
            .apply(
                &ns(),
                vec![Mutation {
                    target: Some(a),
                    by: None,
                    op: Op::Create {
                        kind: "x".into(),
                        props: Props::new(),
                    },
                }],
            )
            .unwrap_err();
        assert_eq!(err.code(), "invalid_args");

        let err = s
            .apply(
                &ns(),
                vec![Mutation {
                    target: None,
                    by: None,
                    op: Op::Reopen,
                }],
            )
            .unwrap_err();
        assert_eq!(err.code(), "invalid_args");

        let err = s
            .apply(&ns(), vec![Mutation::create("", Props::new())])
            .unwrap_err();
        assert_eq!(err.code(), "invalid_args");

        let err = s
            .apply(
                &ns(),
                vec![Mutation::edge_add(a, missing, "blocks", Props::new())],
            )
            .unwrap_err();
        assert_eq!(err.code(), "not_found");

        let err = s
            .apply(
                &ns(),
                vec![Mutation::on(a, Op::EdgeRemove { id: EdgeId::ZERO })],
            )
            .unwrap_err();
        assert_eq!(err.code(), "not_found");

        let err = s
            .apply(
                &ns(),
                vec![Mutation::on(a, Op::RefRemove { id: RefId::ZERO })],
            )
            .unwrap_err();
        assert_eq!(err.code(), "not_found");

        let err = s
            .apply(&Namespace::new("other"), vec![Mutation::on(a, Op::Reopen)])
            .unwrap_err();
        assert_eq!(err.code(), "invalid_args");

        // Nothing leaked into the journal from any failed apply.
        assert_eq!(s.journal().len(), 1);
    }

    #[test]
    fn namespaces_partition_nodes() {
        let mut s = store();
        let a = create(&mut s, "issue");
        let b = s
            .apply(
                &Namespace::new("work"),
                vec![Mutation::create("issue", Props::new())],
            )
            .unwrap()
            .created[0];
        assert_eq!(s.nodes(&ns()).map(|n| n.id).collect::<Vec<_>>(), vec![a]);
        assert_eq!(
            s.nodes(&Namespace::new("work"))
                .map(|n| n.id)
                .collect::<Vec<_>>(),
            vec![b]
        );
        let mut names = s.journal().namespaces().unwrap();
        names.sort();
        assert_eq!(names, vec![Namespace::default(), Namespace::new("work")]);
        s.rebuild().unwrap();
        assert_eq!(s.projection().len(), 2);
    }

    #[test]
    fn ref_remove_and_edge_ids_are_derived() {
        let mut s = store();
        let a = create(&mut s, "issue");
        s.apply(
            &ns(),
            vec![Mutation::ref_add(a, RefKind::Path, "/tmp/x", None)],
        )
        .unwrap();
        let rid = s.get(&a).unwrap().refs[0].id;
        assert!(!rid.is_zero());
        s.apply(&ns(), vec![Mutation::on(a, Op::RefRemove { id: rid })])
            .unwrap();
        assert!(s.get(&a).unwrap().refs.is_empty());
        // The journal's EdgeAdd/RefAdd iotas carry their derived ids.
        for iota in s.journal().replay(&ns()).unwrap() {
            if let Op::RefAdd(r) = &iota.op {
                assert_eq!(r.id, iota.derived_ref_id());
            }
        }
    }
}
