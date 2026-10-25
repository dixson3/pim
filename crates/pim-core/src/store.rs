//! [`Store`]: a journal plus a live [`Projection`] plus a lamport [`Clock`],
//! with transactional [`Store::apply`].

use std::collections::BTreeSet;
use std::time::{SystemTime, UNIX_EPOCH};

use crate::appspec::AppSpec;
use crate::ids::{ActorId, EdgeId, Namespace, NodeId, RefId, ReplicaId};
use crate::journal::Journal;
use crate::merge::{Materializer, MergeTable, Projection};
use crate::model::{Edge, ExternalRef, Iota, Node, Op, Props, RefKind};
use crate::{Error, Result};

/// Lamport clock bound to one replica.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Clock {
    replica: ReplicaId,
    lamport: u64,
}

impl Clock {
    /// A clock for `replica` starting at 0.
    pub fn new(replica: ReplicaId) -> Self {
        Clock {
            replica,
            lamport: 0,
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
}

/// Journal + projection + clock.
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
}

fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| i64::try_from(d.as_millis()).unwrap_or(i64::MAX))
        .unwrap_or(0)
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
        }
    }

    /// Open and immediately rebuild from the journal.
    pub fn open(journal: J, replica: ReplicaId) -> Result<Self> {
        let mut store = Self::new(journal, replica);
        store.rebuild()?;
        Ok(store)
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
    /// so a long-lived handle can move between specs.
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

    /// The clock.
    pub fn clock(&self) -> &Clock {
        &self.clock
    }

    /// The underlying journal.
    pub fn journal(&self) -> &J {
        &self.journal
    }

    /// The live projection.
    pub fn projection(&self) -> &Projection {
        &self.projection
    }

    /// Look up a node.
    pub fn get(&self, id: &NodeId) -> Option<&Node> {
        self.projection.get(id)
    }

    /// Nodes in `ns`, in id order.
    pub fn nodes<'a>(&'a self, ns: &'a Namespace) -> impl Iterator<Item = &'a Node> + 'a {
        self.projection.nodes().filter(move |n| &n.ns == ns)
    }

    /// Clear the projection and re-fold every namespace from the journal.
    /// The clock is advanced past every replayed lamport.
    pub fn rebuild(&mut self) -> Result<()> {
        let mut fresh = Projection::new();
        let mut max_lamport = 0;
        for ns in self.journal.namespaces()? {
            for iota in self.journal.replay(&ns)? {
                max_lamport = max_lamport.max(iota.lamport);
                fresh.fold(&iota, &self.policy);
            }
        }
        self.projection = fresh;
        self.clock.observe(max_lamport);
        Ok(())
    }

    /// Apply `muts` atomically in `ns`.
    ///
    /// Every mutation is turned into an iota, validated against a scratch
    /// copy of the projection (which already includes earlier iotas of the
    /// same batch), and only when all pass are the iotas appended to the
    /// journal and folded into the live projection. On error nothing is
    /// written and the live projection and clock are untouched.
    ///
    /// With an [`AppSpec`] attached ([`Store::with_appspec`]) each mutation
    /// is additionally checked against the spec; violations are
    /// [`Error::AppSpecViolation`].
    pub fn apply(&mut self, ns: &Namespace, muts: Vec<Mutation>) -> Result<ApplyReport> {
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
            Self::validate(&scratch, &self.blocking_edge_types, ns, &iota)?;
            if let Some(spec) = &self.appspec {
                Self::validate_appspec(spec, &scratch, &iota)?;
            }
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

        self.journal.append(ns, &iotas)?;
        for iota in &iotas {
            self.projection.fold(iota, &self.policy);
        }
        self.clock = clock;
        report.iotas = iotas.len();
        if watch {
            // Synchronous; writes made by triggers are queued, not recursed.
            self.dispatch_events(events);
        }
        Ok(report)
    }

    /// Predict the ids [`Store::apply`] would assign to the creates in
    /// `muts` (in order), without validating or writing anything.
    ///
    /// Node ids are content hashes of the create iota (`at` excluded), and
    /// the lamport values are issued from the current clock, so the
    /// prediction is exact provided `apply(ns, muts)` is the next write to
    /// this store. This lets a caller build one transactional batch whose
    /// later mutations (edges, labels) reference nodes created earlier in
    /// the same batch (used by formula pour).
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
        let mut iota = Iota {
            lamport: clock.tick(),
            replica: clock.replica().clone(),
            at: now_ms(),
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

    /// App-spec checks. Runs after [`Store::validate`], so the target node
    /// (and an edge's `to` node) are known to exist in `scratch`.
    fn validate_appspec(spec: &AppSpec, scratch: &Projection, iota: &Iota) -> Result<()> {
        match &iota.op {
            Op::Create { kind, props } => spec.check_create(kind, props),
            op => {
                let node = scratch
                    .get(&iota.target)
                    .ok_or_else(|| Error::NotFound(format!("node {}", iota.target.short())))?;
                let edge_to = match op {
                    Op::EdgeAdd(edge) => scratch.get(&edge.to),
                    _ => None,
                };
                spec.check_op(node, op, edge_to)
            }
        }
    }

    fn validate(
        scratch: &Projection,
        blocking: &BTreeSet<String>,
        ns: &Namespace,
        iota: &Iota,
    ) -> Result<()> {
        if let Op::Create { kind, .. } = &iota.op {
            if kind.is_empty() {
                return Err(Error::InvalidArgs("create requires a kind".into()));
            }
            if scratch.contains(&iota.target) {
                return Err(Error::Conflict(format!(
                    "node {} already exists",
                    iota.target.short()
                )));
            }
            return Ok(());
        }

        let node = scratch
            .get(&iota.target)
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
                let to = scratch
                    .get(&edge.to)
                    .ok_or_else(|| Error::NotFound(format!("node {}", edge.to.short())))?;
                if to.tombstoned {
                    return Err(Error::Conflict(format!(
                        "node {} is tombstoned",
                        edge.to.short()
                    )));
                }
                if blocking.contains(&edge.ty)
                    && scratch.would_cycle(&edge.from, &edge.to, blocking)
                {
                    return Err(Error::Conflict(format!(
                        "edge {} -> {} ({}) would create a cycle",
                        edge.from.short(),
                        edge.to.short(),
                        edge.ty
                    )));
                }
                Ok(())
            }
            Op::EdgeRemove { id } => scratch
                .find_edge(&iota.target, id)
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
        let (s, _) = mixed_stream();
        let policy = s.policy().clone();
        let expected = s.projection().clone();
        let iotas = s.journal().replay(&ns()).unwrap();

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
