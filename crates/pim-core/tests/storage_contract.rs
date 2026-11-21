//! Storage contract: the observable behaviour every PIM storage backend
//! must match, checked here against the reference implementation
//! (`Store` over a journal + the in-memory `Projection`).
//!
//! Covered: fallible reads (a storage error is never an empty result or
//! `not_found`), rejected batches, clock publication, complete-command
//! (multi-stage, multi-namespace) commit and rollback, savepoints, commit
//! failure, deferred trigger publication, the reducer's complete hidden
//! metadata, and reference semantics (incremental == clean rebuild,
//! order-independent convergence, replay never re-admits history).

use std::collections::{BTreeMap, BTreeSet};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

use pim_core::appspec::readiness::readiness;
use pim_core::read::GraphRead;
use pim_core::{
    ActorId, AppSpec, Edge, EdgeId, Error, Iota, Journal, Materializer, MemoryJournal, Merge,
    MergeTable, Mutation, Namespace, Node, NodeId, NodeRecord, Op, Projection, Props, RefKind,
    ReplicaId, Result, Store, Transactional, admit, reduce,
};
use serde_json::json;

const ISSUE: &str = include_str!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../apps/compat/issue.toml"
));

fn ns() -> Namespace {
    Namespace::new("work")
}

fn cfg() -> Namespace {
    Namespace::new("_config")
}

fn blocks() -> BTreeSet<String> {
    BTreeSet::from(["blocks".to_string()])
}

fn title(t: &str) -> Props {
    Props::from([("title".to_string(), json!(t))])
}

// ---------------------------------------------------------------------------
// Test doubles
// ---------------------------------------------------------------------------

/// Per `append_batch` call: (namespace, iota count) per section.
type BatchLog = Arc<Mutex<Vec<Vec<(Namespace, usize)>>>>;

/// A journal that records each `append_batch` call and can be told to fail
/// the next append (simulating a storage write error at commit).
#[derive(Clone, Default)]
struct ProbeJournal {
    inner: MemoryJournal,
    fail_next: Arc<AtomicBool>,
    batches: BatchLog,
}

impl Journal for ProbeJournal {
    fn append(&mut self, ns: &Namespace, iotas: &[Iota]) -> Result<()> {
        self.append_batch(&[(ns.clone(), iotas.to_vec())])
    }

    fn append_batch(&mut self, sections: &[(Namespace, Vec<Iota>)]) -> Result<()> {
        if self.fail_next.swap(false, Ordering::SeqCst) {
            return Err(Error::DbBusy("injected journal write failure".into()));
        }
        self.batches
            .lock()
            .unwrap()
            .push(sections.iter().map(|(n, v)| (n.clone(), v.len())).collect());
        self.inner.append_batch(sections)
    }

    fn replay(&self, ns: &Namespace) -> Result<Vec<Iota>> {
        self.inner.replay(ns)
    }

    fn namespaces(&self) -> Result<Vec<Namespace>> {
        self.inner.namespaces()
    }
}

/// Which read fails.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Fault {
    Node,
    Scan,
    Outgoing,
    Incoming,
    Edge,
}

/// A `GraphRead` over a projection whose selected operation fails after
/// `after` successful calls (a backend read error mid-query).
struct FaultyRead<'a> {
    inner: &'a Projection,
    fault: Option<Fault>,
    after: usize,
    calls: AtomicUsize,
}

impl<'a> FaultyRead<'a> {
    fn new(inner: &'a Projection, fault: Option<Fault>, after: usize) -> Self {
        FaultyRead {
            inner,
            fault,
            after,
            calls: AtomicUsize::new(0),
        }
    }

    fn check(&self, op: Fault) -> Result<()> {
        if self.fault == Some(op) && self.calls.fetch_add(1, Ordering::SeqCst) >= self.after {
            return Err(Error::Internal(format!("injected {op:?} read failure")));
        }
        Ok(())
    }
}

impl GraphRead for FaultyRead<'_> {
    fn node(&self, id: &NodeId) -> Result<Option<Node>> {
        self.check(Fault::Node)?;
        self.inner.node(id)
    }
    fn merge_record(&self, id: &NodeId) -> Result<Option<NodeRecord>> {
        self.check(Fault::Node)?;
        self.inner.merge_record(id)
    }
    fn scan_nodes(
        &self,
        ns: Option<&Namespace>,
        after: Option<&NodeId>,
        limit: usize,
    ) -> Result<Vec<Node>> {
        self.check(Fault::Scan)?;
        self.inner.scan_nodes(ns, after, limit)
    }
    fn outgoing(&self, id: &NodeId) -> Result<Vec<Edge>> {
        self.check(Fault::Outgoing)?;
        self.inner.outgoing(id)
    }
    fn incoming(&self, id: &NodeId) -> Result<Vec<Edge>> {
        self.check(Fault::Incoming)?;
        self.inner.incoming(id)
    }
    fn edge(&self, from: &NodeId, id: &EdgeId) -> Result<Option<Edge>> {
        self.check(Fault::Edge)?;
        self.inner.edge(from, id)
    }
    // `closes_cycle` deliberately uses the trait default (walks `outgoing`).
}

/// A minimal "record backend": stores only `NodeRecord`s keyed by id and
/// applies the public reducer, the way a native backend persists state.
#[derive(Default)]
struct RecordBackend {
    records: BTreeMap<NodeId, NodeRecord>,
}

impl RecordBackend {
    fn fold(&mut self, iota: &Iota, policy: &MergeTable) {
        let rec = self
            .records
            .entry(iota.target)
            .or_insert_with(|| NodeRecord::skeleton(iota.target, iota.ns.clone()));
        reduce(rec, iota, policy);
    }
}

fn store() -> Store<ProbeJournal> {
    Store::new(ProbeJournal::default(), ReplicaId::new("r1"))
}

fn create(s: &mut Store<impl Journal>, ns: &Namespace, t: &str) -> NodeId {
    s.apply(ns, vec![Mutation::create("issue", title(t))])
        .unwrap()
        .created[0]
}

fn journal_len(s: &Store<impl Journal>) -> usize {
    s.journal()
        .namespaces()
        .unwrap()
        .iter()
        .map(|n| s.journal().replay(n).unwrap().len())
        .sum()
}

/// Every op kind, including removal / re-add and tombstones, across two
/// replicas and two namespaces. Returns all iotas (merged journal).
fn mixed_history() -> (Vec<Iota>, MergeTable) {
    let policy = MergeTable::new()
        .with("tags", Merge::Union)
        .with("score", Merge::Max);
    let mut a = Store::new(MemoryJournal::new(), ReplicaId::new("ra")).with_policy(policy.clone());
    let n1 = create(&mut a, &ns(), "one");
    let n2 = create(&mut a, &ns(), "two");
    let n3 = create(&mut a, &Namespace::new("other"), "three");
    let set = |id, f: &str, v| {
        Mutation::on(
            id,
            Op::Set {
                field: f.into(),
                value: v,
            },
        )
    };
    a.apply(
        &ns(),
        vec![
            set(n1, "tags", json!(["x"])),
            set(n1, "score", json!(3)),
            set(n1, "title", json!("ONE")),
            Mutation::on(n1, Op::LabelAdd { label: "p1".into() }),
            Mutation::edge_add(n1, n2, "blocks", Props::new()),
            Mutation::edge_add(n1, n2, "related", Props::from([("w".into(), json!(1.5))])),
            Mutation::ref_add(n1, RefKind::Url, "https://example.com", Some("src".into())),
            Mutation::on(n2, Op::Comment { body: "hi".into() }).by("bob"),
            Mutation::on(
                n2,
                Op::Close {
                    reason: Some("done".into()),
                },
            ),
            Mutation::on(
                n2,
                Op::GateResolve {
                    by: ActorId::new("carol"),
                },
            ),
        ],
    )
    .unwrap();
    // Remove and re-add the blocks edge (distinct edge ids), drop a label.
    let blocks_id = a
        .get(&n1)
        .unwrap()
        .edges_out
        .iter()
        .find(|e| e.ty == "blocks")
        .unwrap()
        .id;
    let ref_id = a.get(&n1).unwrap().refs[0].id;
    a.apply(
        &ns(),
        vec![
            Mutation::on(n1, Op::EdgeRemove { id: blocks_id }),
            Mutation::on(n1, Op::RefRemove { id: ref_id }),
            Mutation::on(n1, Op::LabelRemove { label: "p1".into() }),
            Mutation::edge_add(n1, n2, "blocks", Props::new()),
            Mutation::on(n2, Op::Reopen),
        ],
    )
    .unwrap();
    a.apply(
        &Namespace::new("other"),
        vec![Mutation::on(n3, Op::Tombstone)],
    )
    .unwrap();

    // A second replica that saw the first part and wrote concurrently.
    let mut journal_b = MemoryJournal::new();
    for n in a.journal().namespaces().unwrap() {
        let first: Vec<Iota> = a
            .journal()
            .replay(&n)
            .unwrap()
            .into_iter()
            .filter(|i| i.lamport <= 3)
            .collect();
        journal_b.append(&n, &first).unwrap();
    }
    let mut b = Store::open(journal_b, ReplicaId::new("rb"))
        .unwrap()
        .with_policy(policy.clone());
    b.rebuild().unwrap();
    b.apply(
        &ns(),
        vec![
            set(n1, "tags", json!(["y"])),
            set(n1, "score", json!(1)),
            set(n1, "title", json!("from-b")),
            Mutation::on(n1, Op::LabelAdd { label: "p1".into() }),
            Mutation::on(
                n2,
                Op::Comment {
                    body: "concurrent".into(),
                },
            ),
        ],
    )
    .unwrap();

    let mut all = Vec::new();
    for s in [a.journal(), b.journal()] {
        for n in s.namespaces().unwrap() {
            all.extend(s.replay(&n).unwrap());
        }
    }
    all.sort_by_key(Iota::stamp);
    all.dedup_by(|x, y| x.stamp() == y.stamp() && x.ns == y.ns);
    (all, policy)
}

fn shuffled(n: usize, seed: u64) -> Vec<usize> {
    let mut idx: Vec<usize> = (0..n).collect();
    let mut s = seed;
    for i in (1..n).rev() {
        s = s
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        idx.swap(i, (s >> 33) as usize % (i + 1));
    }
    idx
}

// ---------------------------------------------------------------------------
// Fallible reads
// ---------------------------------------------------------------------------

#[test]
fn read_errors_propagate_through_admission_never_not_found() {
    let mut s = store();
    let a = create(&mut s, &ns(), "a");
    let b = create(&mut s, &ns(), "b");
    let c = create(&mut s, &ns(), "c");
    s.apply(
        &ns(),
        vec![
            Mutation::edge_add(a, b, "blocks", Props::new()),
            Mutation::edge_add(b, c, "blocks", Props::new()),
        ],
    )
    .unwrap();
    let eid = s.get(&a).unwrap().edges_out[0].id;
    let proj = s.projection().clone();

    let iota = |target: NodeId, op: Op| Iota {
        lamport: 99,
        replica: ReplicaId::new("r1"),
        at: 0,
        ns: ns(),
        target,
        by: None,
        op,
    };
    let edge = |from, to| {
        Op::EdgeAdd(Edge {
            id: EdgeId::from_bytes([7; 32]),
            from,
            to,
            ty: "blocks".into(),
            props: Props::new(),
        })
    };

    // Positive control: with no fault the same admissions behave normally.
    let ok = FaultyRead::new(&proj, None, 0);
    admit(&ok, &blocks(), None, &ns(), &iota(b, Op::Reopen)).unwrap();
    let cyc = admit(&ok, &blocks(), None, &ns(), &iota(b, edge(b, a))).unwrap_err();
    assert_eq!(cyc.code(), "conflict");
    let cyc = admit(&ok, &blocks(), None, &ns(), &iota(c, edge(c, a))).unwrap_err();
    assert_eq!(cyc.code(), "conflict");
    let missing = admit(
        &ok,
        &blocks(),
        None,
        &ns(),
        &iota(
            a,
            Op::EdgeRemove {
                id: EdgeId::from_bytes([1; 32]),
            },
        ),
    )
    .unwrap_err();
    assert_eq!(missing.code(), "not_found");
    admit(
        &ok,
        &blocks(),
        None,
        &ns(),
        &iota(a, Op::EdgeRemove { id: eid }),
    )
    .unwrap();

    // Each injected read failure surfaces as the storage error itself.
    let cases: Vec<(Fault, usize, Iota)> = vec![
        (Fault::Node, 0, iota(b, Op::Reopen)),
        (Fault::Node, 1, iota(a, edge(a, b))), // `to` lookup fails
        (Fault::Outgoing, 0, iota(b, edge(b, a))), // cycle walk fails
        (Fault::Outgoing, 1, iota(c, edge(c, a))), // fails mid-walk (a -> b -> c)
        (Fault::Edge, 0, iota(a, Op::EdgeRemove { id: eid })),
    ];
    for (fault, after, it) in cases {
        let r = FaultyRead::new(&proj, Some(fault), after);
        let err = admit(&r, &blocks(), None, &ns(), &it).unwrap_err();
        assert_eq!(err.code(), "internal_error", "{fault:?}/{after}: {err}");
        assert!(err.to_string().contains("injected"), "{err}");
    }

    // Create admission must not mistake a read failure for "absent".
    let create_iota = iota(
        NodeId::from_bytes([3; 32]),
        Op::Create {
            kind: "issue".into(),
            props: Props::new(),
        },
    );
    let r = FaultyRead::new(&proj, Some(Fault::Node), 0);
    assert_eq!(
        admit(&r, &blocks(), None, &ns(), &create_iota)
            .unwrap_err()
            .code(),
        "internal_error"
    );
}

#[test]
fn read_errors_propagate_through_readiness_never_empty() {
    let spec = AppSpec::from_toml(ISSUE).unwrap();
    let mut s = Store::new(MemoryJournal::new(), ReplicaId::new("r1")).with_appspec(spec.clone());
    let n = Namespace::default();
    let a = s
        .apply(&n, vec![Mutation::create("task", title("a"))])
        .unwrap()
        .created[0];
    let b = s
        .apply(&n, vec![Mutation::create("task", title("b"))])
        .unwrap()
        .created[0];
    s.apply(&n, vec![Mutation::edge_add(a, b, "blocks", Props::new())])
        .unwrap();
    let proj = s.projection().clone();

    let expected = readiness(&spec, &proj, &n).unwrap();
    assert_eq!(expected.ready_ids(), vec![b]);
    assert!(expected.is_blocked(&a));
    // Store and projection agree (Store reads through GraphRead).
    assert_eq!(readiness(&spec, &s, &n).unwrap(), expected);
    let ok = FaultyRead::new(&proj, None, 0);
    assert_eq!(readiness(&spec, &ok, &n).unwrap(), expected);

    for (fault, after) in [
        (Fault::Scan, 0),
        (Fault::Outgoing, 0),
        (Fault::Outgoing, 1),
        (Fault::Incoming, 0),
    ] {
        let r = FaultyRead::new(&proj, Some(fault), after);
        let err = readiness(&spec, &r, &n).unwrap_err();
        assert_eq!(err.code(), "internal_error", "{fault:?}/{after}");
    }

    // `node()` failures. Since plan ladybugdb-query-memory-repair design D7
    // readiness reads the namespace's nodes once (`nodes_in`) and looks up
    // only nodes outside it with `node()`, so the fixture needs a blocker
    // in another namespace for `node()` to be reached at all.
    let other = Namespace::new("other");
    let x = s
        .apply(&other, vec![Mutation::create("task", title("x"))])
        .unwrap()
        .created[0];
    s.apply(&n, vec![Mutation::edge_add(b, x, "blocks", Props::new())])
        .unwrap();
    let proj = s.projection().clone();
    let ok = FaultyRead::new(&proj, None, 0);
    assert!(readiness(&spec, &ok, &n).unwrap().is_blocked(&b));
    let r = FaultyRead::new(&proj, Some(Fault::Node), 0);
    let err = readiness(&spec, &r, &n).unwrap_err();
    assert_eq!(err.code(), "internal_error", "Node/0: {err}");
    assert!(err.to_string().contains("injected"), "{err}");
}

#[test]
fn bounded_scans_point_lookups_and_adjacency() {
    let mut s = store();
    let mut ids = Vec::new();
    for i in 0..1100 {
        ids.push(create(&mut s, &ns(), &format!("n{i}")));
    }
    let other = create(&mut s, &Namespace::new("other"), "x");
    s.apply(
        &ns(),
        vec![Mutation::edge_add(ids[0], ids[1], "related", Props::new())],
    )
    .unwrap();
    ids.sort();

    let page = s.scan_nodes(Some(&ns()), None, 10).unwrap();
    assert_eq!(page.len(), 10);
    assert_eq!(page.iter().map(|n| n.id).collect::<Vec<_>>(), ids[..10]);
    let next = s.scan_nodes(Some(&ns()), Some(&ids[9]), 10).unwrap();
    assert_eq!(next[0].id, ids[10]);
    // Whole-set reads page through scans and see every node exactly once.
    assert_eq!(s.nodes_in(&ns()).unwrap().len(), 1100);
    assert_eq!(s.all_nodes().unwrap().len(), 1101);
    assert!(s.nodes_in(&ns()).unwrap().iter().all(|n| n.ns == ns()));
    assert_eq!(s.node(&other).unwrap().unwrap().ns, Namespace::new("other"));
    assert_eq!(s.node(&NodeId::from_bytes([0xee; 32])).unwrap(), None);
    let e = s.outgoing(&s.all_nodes().unwrap()[0].id).unwrap();
    let _ = e; // adjacency of an arbitrary node may be empty
    let unsorted_first = s
        .all_nodes()
        .unwrap()
        .into_iter()
        .find(|n| !n.edges_out.is_empty())
        .unwrap();
    let out = s.outgoing(&unsorted_first.id).unwrap();
    assert_eq!(out.len(), 1);
    assert_eq!(s.incoming(&out[0].to).unwrap(), out);
    assert_eq!(
        s.edge(&unsorted_first.id, &out[0].id).unwrap(),
        Some(out[0].clone())
    );
}

// ---------------------------------------------------------------------------
// Rejected batches and clock publication
// ---------------------------------------------------------------------------

#[test]
fn rejected_batch_changes_nothing_inside_or_outside_a_transaction() {
    let mut s = store();
    let a = create(&mut s, &ns(), "a");
    let b = create(&mut s, &ns(), "b");
    let before_proj = s.projection().clone();
    let before_clock = s.clock().clone();
    let before_len = journal_len(&s);

    // Outside a transaction.
    let bad = vec![
        Mutation::edge_add(a, b, "blocks", Props::new()),
        Mutation::edge_add(b, a, "blocks", Props::new()),
    ];
    assert_eq!(s.apply(&ns(), bad.clone()).unwrap_err().code(), "conflict");
    assert_eq!(s.projection(), &before_proj);
    assert_eq!(s.clock(), &before_clock);
    assert_eq!(journal_len(&s), before_len);

    // Inside a transaction: an earlier accepted batch survives a later
    // rejected one, and the rejected batch leaves no pending iota.
    s.begin().unwrap();
    s.apply(
        &ns(),
        vec![Mutation::on(a, Op::LabelAdd { label: "l".into() })],
    )
    .unwrap();
    let mid_proj = s.projection().clone();
    let mid_clock = s.clock().clone();
    assert_eq!(s.pending().len(), 1);
    assert_eq!(s.apply(&ns(), bad).unwrap_err().code(), "conflict");
    assert_eq!(s.projection(), &mid_proj);
    assert_eq!(s.clock(), &mid_clock);
    assert_eq!(s.pending().len(), 1);
    let report = s.commit().unwrap();
    assert_eq!(report.iotas, 1);
    assert_eq!(journal_len(&s), before_len + 1);
    assert!(s.get(&a).unwrap().labels.contains("l"));
}

#[test]
fn clock_and_state_are_published_only_after_commit() {
    let mut s = store();
    create(&mut s, &ns(), "seed");
    let committed = s.clock().lamport();

    s.begin().unwrap();
    let id = create(&mut s, &ns(), "in-txn");
    // Working state sees its own writes; nothing is journaled or published.
    assert!(s.node(&id).unwrap().is_some());
    assert_eq!(s.clock().lamport(), committed + 1);
    assert_eq!(s.committed_clock().lamport(), committed);
    assert_eq!(journal_len(&s), 1);
    s.rollback().unwrap();
    assert_eq!(s.clock().lamport(), committed);
    assert_eq!(s.node(&id).unwrap(), None);
    assert_eq!(journal_len(&s), 1);

    s.begin().unwrap();
    let id = create(&mut s, &ns(), "in-txn");
    let report = s.commit().unwrap();
    assert_eq!(report.lamport, committed + 1);
    assert_eq!(s.committed_clock().lamport(), committed + 1);
    assert_eq!(journal_len(&s), 2);
    assert!(s.node(&id).unwrap().is_some());
}

#[test]
fn commit_failure_publishes_nothing_and_preserves_the_error() {
    let mut s = store();
    let a = create(&mut s, &ns(), "a");
    let snapshot = s.projection().clone();
    let clock = s.clock().clone();

    s.begin().unwrap();
    s.apply(&cfg(), vec![Mutation::create("setting", title("x"))])
        .unwrap();
    s.apply(&ns(), vec![Mutation::on(a, Op::Close { reason: None })])
        .unwrap();
    s.journal().fail_next.store(true, Ordering::SeqCst);
    let err = s.commit().unwrap_err();
    assert_eq!(err.code(), "db_busy", "original error preserved: {err}");
    assert!(!s.in_transaction());
    assert_eq!(s.projection(), &snapshot);
    assert_eq!(s.clock(), &clock);
    assert_eq!(journal_len(&s), 1);
    assert!(s.get(&a).unwrap().is_open());

    // Implicit (single-batch) transaction: same guarantee.
    s.journal().fail_next.store(true, Ordering::SeqCst);
    let err = s
        .apply(&ns(), vec![Mutation::on(a, Op::Close { reason: None })])
        .unwrap_err();
    assert_eq!(err.code(), "db_busy");
    assert_eq!(s.projection(), &snapshot);
    assert_eq!(s.clock(), &clock);

    // The store remains usable and the clock reissues the same lamport.
    s.apply(&ns(), vec![Mutation::on(a, Op::Close { reason: None })])
        .unwrap();
    assert_eq!(s.clock().lamport(), clock.lamport() + 1);
}

// ---------------------------------------------------------------------------
// Complete-command transactions
// ---------------------------------------------------------------------------

#[test]
fn multi_stage_command_commits_once_across_namespaces() {
    let mut s = store();
    let batches_before = s.journal().batches.lock().unwrap().len();
    let ids = s
        .transaction(|s| {
            let c = create(s, &cfg(), "binding");
            let u = create(s, &ns(), "work");
            s.apply(
                &cfg(),
                vec![Mutation::on(
                    c,
                    Op::LabelAdd {
                        label: "pin".into(),
                    },
                )],
            )?;
            s.apply(
                &ns(),
                vec![Mutation::edge_add(u, u, "related", Props::new())],
            )?;
            Ok((c, u))
        })
        .unwrap();
    let batches = s.journal().batches.lock().unwrap().clone();
    assert_eq!(
        batches.len(),
        batches_before + 1,
        "one journal append per command"
    );
    assert_eq!(
        batches.last().unwrap(),
        &vec![(cfg(), 2), (ns(), 2)],
        "sections in first-write order"
    );
    assert!(s.get(&ids.0).unwrap().labels.contains("pin"));
    assert_eq!(s.get(&ids.1).unwrap().edges_out.len(), 1);
}

#[test]
fn multi_stage_command_failure_rolls_back_every_stage() {
    let mut s = store();
    let a = create(&mut s, &ns(), "a");
    let snapshot = s.projection().clone();
    let clock = s.clock().clone();
    let len = journal_len(&s);

    let err = s
        .transaction(|s| {
            create(s, &cfg(), "binding"); // stage 1: _config write
            s.apply(&ns(), vec![Mutation::on(a, Op::Close { reason: None })])?; // stage 2
            // stage 3: a refusal discovered after earlier stages succeeded
            s.apply(
                &ns(),
                vec![Mutation::on(NodeId::from_bytes([5; 32]), Op::Reopen)],
            )?;
            Ok(())
        })
        .unwrap_err();
    assert_eq!(err.code(), "not_found");
    assert!(!s.in_transaction());
    assert_eq!(s.projection(), &snapshot);
    assert_eq!(s.clock(), &clock);
    assert_eq!(journal_len(&s), len);
    assert!(s.journal().namespaces().unwrap() == vec![ns()]);

    // A command-level error that is not a store error rolls back too.
    let err = s
        .transaction(|s| {
            create(s, &ns(), "b");
            Err::<(), _>(Error::InvalidArgs("app-level refusal".into()))
        })
        .unwrap_err();
    assert_eq!(err.code(), "invalid_args");
    assert_eq!(s.projection(), &snapshot);
    assert_eq!(journal_len(&s), len);
}

#[test]
fn nested_command_failure_restores_its_savepoint_only() {
    let mut s = store();
    s.transaction(|s| {
        let outer = create(s, &ns(), "outer");
        let inner = s.transaction(|s| {
            create(s, &ns(), "inner");
            Err::<(), _>(Error::Conflict("inner refused".into()))
        });
        assert_eq!(inner.unwrap_err().code(), "conflict");
        // The outer command's earlier write survives; the inner one does not.
        assert!(s.node(&outer)?.is_some());
        assert_eq!(s.pending().len(), 1);
        let kept = s.transaction(|s| Ok(create(s, &ns(), "kept")))?;
        assert!(s.node(&kept)?.is_some());
        Ok(())
    })
    .unwrap();
    let titles: BTreeSet<String> = s
        .nodes_in(&ns())
        .unwrap()
        .iter()
        .map(|n| n.props["title"].as_str().unwrap().to_string())
        .collect();
    assert_eq!(titles, BTreeSet::from(["outer".into(), "kept".into()]));
    assert_eq!(journal_len(&s), 2);
}

#[test]
fn transaction_control_errors_and_rebuild_guard() {
    let mut s = store();
    assert_eq!(s.commit().unwrap_err().code(), "internal_error");
    assert_eq!(s.rollback().unwrap_err().code(), "internal_error");
    assert!(s.savepoint().is_err());
    s.begin().unwrap();
    assert_eq!(s.begin().unwrap_err().code(), "internal_error");
    // Catch-up rebuild is allowed before the transaction writes ...
    s.rebuild().unwrap();
    create(&mut s, &ns(), "a");
    // ... and refused afterwards rather than silently dropping writes.
    assert_eq!(s.rebuild().unwrap_err().code(), "conflict");
    assert_eq!(s.pending().len(), 1);
    s.rollback().unwrap();
    assert!(s.nodes_in(&ns()).unwrap().is_empty());
}

#[test]
fn trigger_events_publish_after_commit_and_vanish_on_rollback() {
    let mut s = store();
    let a = create(&mut s, &ns(), "a");
    let b = create(&mut s, &ns(), "b");
    let fired = Arc::new(Mutex::new(Vec::new()));
    let f = fired.clone();
    s.on_close(move |_, e| {
        f.lock().unwrap().push(e.node);
        Ok(())
    });

    s.begin().unwrap();
    s.apply(&ns(), vec![Mutation::on(a, Op::Close { reason: None })])
        .unwrap();
    assert!(fired.lock().unwrap().is_empty(), "not before commit");
    s.rollback().unwrap();
    assert!(
        fired.lock().unwrap().is_empty(),
        "never for rolled-back writes"
    );

    s.transaction(|s| {
        s.apply(&ns(), vec![Mutation::on(b, Op::Close { reason: None })])?;
        assert!(fired.lock().unwrap().is_empty());
        Ok(())
    })
    .unwrap();
    assert_eq!(*fired.lock().unwrap(), vec![b]);
}

// ---------------------------------------------------------------------------
// Reducer metadata and reference semantics
// ---------------------------------------------------------------------------

#[test]
fn reducer_records_carry_complete_hidden_metadata() {
    let (iotas, policy) = mixed_history();
    let mut reference = Projection::new();
    for i in &iotas {
        reference.fold(i, &policy);
    }

    // A backend storing only records + the public reducer converges on the
    // same visible AND hidden state, in any order and with duplicates.
    for seed in [1u64, 7, 42, 0xdead_beef] {
        let mut backend = RecordBackend::default();
        let order = shuffled(iotas.len(), seed);
        for &i in &order {
            backend.fold(&iotas[i], &policy);
        }
        for &i in order.iter().take(5) {
            backend.fold(&iotas[i], &policy); // duplicate delivery
        }
        let expected: BTreeMap<NodeId, NodeRecord> = reference
            .records()
            .map(|r| (r.node.id, r.clone()))
            .collect();
        assert_eq!(backend.records, expected, "seed {seed}");
        // Records are the complete state: the derived incoming index (and so
        // the whole projection) is reconstructible from them alone.
        let rebuilt = Projection::from_records(backend.records.into_values());
        assert_eq!(rebuilt, reference, "seed {seed}");
    }

    // The hidden state actually records what the visible view hides.
    let n1 = iotas
        .iter()
        .find(|i| i.op.is_create())
        .map(|i| i.target)
        .unwrap();
    let st = reference.merge_state(&n1).unwrap();
    assert!(st.created.is_some());
    assert_eq!(
        st.edges.values().filter(|(_, live)| !live).count(),
        1,
        "removed edge tombstone"
    );
    assert_eq!(st.edges.values().filter(|(_, live)| *live).count(), 2);
    assert_eq!(st.refs.values().filter(|(_, live)| !live).count(), 1);
    assert!(st.field_stamps.contains_key("title"));
    let node = reference.get(&n1).unwrap();
    assert_eq!(node.props["tags"], json!(["x", "y"]));
    assert_eq!(node.props["score"], json!(3));
    assert_eq!(node.props["title"], json!("from-b"));
    assert!(
        !node.labels.contains("p1"),
        "later remove beats concurrent lower-stamp add"
    );
    assert!(!st.labels["p1"].1, "label liveness kept in hidden state");
}

#[test]
fn incremental_transactions_equal_clean_rebuild_including_hidden_state() {
    let policy = MergeTable::new().with("tags", Merge::Union);
    let mut s =
        Store::new(ProbeJournal::default(), ReplicaId::new("r1")).with_policy(policy.clone());
    s.transaction(|s| {
        let a = create(s, &ns(), "a");
        let b = create(s, &cfg(), "c");
        s.apply(
            &ns(),
            vec![
                Mutation::on(
                    a,
                    Op::Set {
                        field: "tags".into(),
                        value: json!(["p"]),
                    },
                ),
                Mutation::on(a, Op::LabelAdd { label: "x".into() }),
            ],
        )?;
        s.apply(&cfg(), vec![Mutation::on(b, Op::Tombstone)])?;
        Ok(())
    })
    .unwrap();
    let a = s.nodes_in(&ns()).unwrap()[0].id;
    s.transaction(|s| {
        s.apply(
            &ns(),
            vec![Mutation::on(
                a,
                Op::Set {
                    field: "tags".into(),
                    value: json!(["q"]),
                },
            )],
        )?;
        s.apply(
            &ns(),
            vec![Mutation::on(a, Op::LabelRemove { label: "x".into() })],
        )?;
        Ok(())
    })
    .unwrap();

    let incremental = s.projection().clone();
    let clock = s.clock().clone();
    let mut fresh = Store::new(s.journal().clone(), ReplicaId::new("r1")).with_policy(policy);
    fresh.rebuild().unwrap();
    assert_eq!(fresh.projection(), &incremental);
    for r in incremental.records() {
        assert_eq!(fresh.merge_record(&r.node.id).unwrap().as_ref(), Some(r));
    }
    assert_eq!(fresh.clock().lamport(), clock.lamport());
    assert_eq!(s.get(&a).unwrap().props["tags"], json!(["p", "q"]));
}

#[test]
fn replay_folds_merged_history_that_admission_would_refuse() {
    // Two replicas each add one direction of a blocking pair: each write is
    // admissible locally, the merged history contains a blocking cycle.
    let mut a = Store::new(MemoryJournal::new(), ReplicaId::new("ra"));
    let x = create(&mut a, &ns(), "x");
    let y = create(&mut a, &ns(), "y");
    let mut b = Store::open(a.journal().clone(), ReplicaId::new("rb")).unwrap();
    a.apply(
        &ns(),
        vec![Mutation::edge_add(x, y, "blocks", Props::new())],
    )
    .unwrap();
    b.apply(
        &ns(),
        vec![Mutation::edge_add(y, x, "blocks", Props::new())],
    )
    .unwrap();

    let mut merged = MemoryJournal::new();
    let mut all = a.journal().replay(&ns()).unwrap();
    all.extend(b.journal().replay(&ns()).unwrap().into_iter().skip(2));
    merged.append(&ns(), &all).unwrap();
    // Original-event replay is not admission: it folds the cycle unchanged.
    let mut m = Store::open(merged, ReplicaId::new("rm")).unwrap();
    assert_eq!(m.get(&x).unwrap().edges_out.len(), 1);
    assert_eq!(m.get(&y).unwrap().edges_out.len(), 1);
    assert!(m.closes_cycle(&x, &y, &blocks()).unwrap());
    // A new local write closing another cycle is still refused.
    let z = create(&mut m, &ns(), "z");
    m.apply(
        &ns(),
        vec![Mutation::edge_add(z, x, "blocks", Props::new())],
    )
    .unwrap();
    let err = m
        .apply(
            &ns(),
            vec![Mutation::edge_add(y, z, "blocks", Props::new())],
        )
        .unwrap_err();
    assert_eq!(err.code(), "conflict");
}

#[test]
fn journal_holds_original_events_for_transport() {
    let mut s = store();
    s.transaction(|s| {
        create(s, &ns(), "a");
        create(s, &cfg(), "b");
        Ok(())
    })
    .unwrap();
    // The journal (Git/export transport) carries the exact events folded,
    // and a reopen from it reproduces the committed state.
    let mut events = Vec::new();
    for n in s.journal().namespaces().unwrap() {
        events.extend(s.journal().replay(&n).unwrap());
    }
    assert_eq!(events.len(), 2);
    let mut p = Projection::new();
    for e in &events {
        p.fold(e, s.policy());
    }
    assert_eq!(&p, s.projection());
    let reopened = Store::open(s.journal().clone(), ReplicaId::new("r1")).unwrap();
    assert_eq!(reopened.projection(), s.projection());
}
