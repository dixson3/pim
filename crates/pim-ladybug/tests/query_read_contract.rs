//! query_read_contract: read-path contract of the repaired Ladybug store
//! (plan `ladybugdb-query-memory-repair`, node `repair-queries`, design
//! D1/D2/D3/D7).
//!
//! * D2: the exact point-read statements (`repo::point_read_statements`)
//!   use a primary-key scan; a negative control shows the check detects the
//!   old `IN $ids` full node-table scan.
//! * D1: statements are prepared once per session (connection lifetime),
//!   bounded LRU; a point read on a warm session prepares nothing.
//! * D3: the narrow visible read and the full merge record both match the
//!   Rust reference projection (visible values and hidden merge state).
//! * D7: readiness, nodes, adjacency and live ids match the reference; a
//!   readiness pass is one read transaction whose statement count does not
//!   grow with the namespace; it observes one snapshot while other sessions
//!   commit and checkpoint; storage errors are errors (never empty / not
//!   found); a write transaction's own pending writes are visible.

use std::collections::{BTreeMap, BTreeSet};

use pim_core::appspec::readiness::{GateRule, ReadinessQuery, ReadinessView, readiness};
use pim_core::model::{Edge, Node, Op, Props};
use pim_core::{
    ActorId, AppSpec, GraphRead, Iota, Journal, MemoryJournal, Mutation, Namespace, NodeId,
    NodeRecord, Projection, ReplicaId, Store, Transactional,
};
use pim_ladybug::{EngineConfig, Fault, LadybugStore, Session};
use serde_json::json;

const ISSUE: &str = include_str!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../apps/compat/issue.toml"
));

fn spec() -> AppSpec {
    AppSpec::from_toml(ISSUE).unwrap()
}

fn ns(s: &str) -> Namespace {
    Namespace::new(s)
}

fn titled(t: &str) -> Props {
    serde_json::from_value(json!({ "title": t })).unwrap()
}

fn cfg() -> EngineConfig {
    EngineConfig::default()
}

fn create(s: &mut Session<'_>, n: &str, kind: &str, props: Props) -> NodeId {
    s.apply(&ns(n), vec![Mutation::create(kind, props)])
        .unwrap()
        .created[0]
}

fn on(s: &mut Session<'_>, n: &str, id: NodeId, op: Op) {
    s.apply(&ns(n), vec![Mutation::on(id, op)]).unwrap();
}

fn edge(s: &mut Session<'_>, n: &str, from: NodeId, to: NodeId, ty: &str) {
    s.apply(&ns(n), vec![Mutation::edge_add(from, to, ty, Props::new())])
        .unwrap();
}

fn query(display: bool, gate: GateRule, n: &str) -> ReadinessQuery {
    ReadinessQuery {
        spec: spec(),
        ns: ns(n),
        gate,
        display,
        title_props: vec!["title".into(), "text".into()],
    }
}

/// A history covering labels (add/remove), props (`title` and `text`),
/// comments, gates (resolved and not), close, tombstone, edge removal,
/// dependency / parent / children roles, a cross-namespace blocker and a
/// skeleton (an iota folded without its create) that owns an edge and
/// blocks a visible node.
fn build(store: &LadybugStore) {
    let mut w = store.session(ReplicaId::new("w")).unwrap();
    let t1 = create(&mut w, "work", "task", titled("T1"));
    let t2 = create(&mut w, "work", "task", titled("T2"));
    let t3 = create(&mut w, "work", "task", titled("T3 done"));
    let g1 = create(&mut w, "work", "gate", titled("G open"));
    let g2 = create(&mut w, "work", "gate", titled("G resolved"));
    let t4 = create(&mut w, "work", "task", titled("T4"));
    let t5 = create(&mut w, "work", "task", titled("T5"));
    let t6 = create(&mut w, "work", "task", titled("T6 gone"));
    let t7 = create(&mut w, "work", "task", titled("T7"));
    let t8 = create(
        &mut w,
        "work",
        "task",
        serde_json::from_value(json!({"text": "T8 text"})).unwrap(),
    );
    let ep = create(&mut w, "work", "epic", titled("Epic"));
    let ch = create(&mut w, "work", "task", titled("Child"));
    let wt = create(&mut w, "work", "task", titled("Waiter"));
    let o1 = create(&mut w, "other", "task", titled("Other open"));
    let _o2 = create(&mut w, "other", "task", titled("Other 2"));
    edge(&mut w, "work", t1, o1, "blocks");
    edge(&mut w, "work", t2, t3, "blocks");
    on(&mut w, "work", t3, Op::Close { reason: None });
    edge(&mut w, "work", t4, g1, "blocks");
    edge(&mut w, "work", t5, g2, "blocks");
    on(
        &mut w,
        "work",
        g2,
        Op::GateResolve {
            by: ActorId::new("op"),
        },
    );
    edge(&mut w, "work", t7, t6, "blocks");
    on(&mut w, "work", t6, Op::Tombstone);
    edge(&mut w, "work", ch, ep, "parent-child");
    edge(&mut w, "work", wt, ep, "waits-for");
    on(&mut w, "work", t1, Op::LabelAdd { label: "x".into() });
    on(&mut w, "work", t1, Op::LabelAdd { label: "y".into() });
    on(&mut w, "work", t1, Op::LabelRemove { label: "y".into() });
    on(
        &mut w,
        "work",
        t1,
        Op::Comment {
            body: "hello".into(),
        },
    );
    on(
        &mut w,
        "work",
        t2,
        Op::Set {
            field: "score".into(),
            value: json!(3),
        },
    );
    edge(&mut w, "work", t8, t2, "blocks");
    let removed = w.outgoing(&t8).unwrap()[0].id;
    on(&mut w, "work", t8, Op::EdgeRemove { id: removed });
    edge(&mut w, "work", t8, t1, "related");

    // Skeleton: a scratch store makes S (with a label and an edge S -> U)
    // and U (blocked by S); importing everything but S's create leaves S a
    // skeleton in `store`.
    let scratch = LadybugStore::memory(&cfg()).unwrap();
    let mut x = scratch.session(ReplicaId::new("x")).unwrap();
    let s = create(&mut x, "work", "task", titled("Skeleton"));
    let u = create(&mut x, "work", "task", titled("U"));
    on(&mut x, "work", s, Op::LabelAdd { label: "z".into() });
    edge(&mut x, "work", s, u, "related");
    edge(&mut x, "work", u, s, "blocks");
    let events: Vec<Iota> = scratch
        .export()
        .unwrap()
        .events()
        .into_iter()
        .filter(|i| !(i.target == s && i.op.is_create()))
        .collect();
    store.import_events(&events).unwrap();
}

/// The Rust reference projection of the store's committed journal.
fn reference(store: &LadybugStore) -> Store<MemoryJournal> {
    let mut j = MemoryJournal::new();
    for iota in store.export().unwrap().events() {
        j.append(&iota.ns, std::slice::from_ref(&iota)).unwrap();
    }
    let mut r = Store::open(j, ReplicaId::new("ref")).unwrap();
    r.rebuild().unwrap();
    r
}

fn all_ids(p: &Projection) -> Vec<NodeId> {
    p.records().map(|r| r.node.id).collect()
}

/// Every read the contract covers, native vs reference.
fn assert_parity(s: &Session<'_>, p: &Projection) {
    let ids = all_ids(p);
    assert!(
        p.records().any(|r| r.visible().is_none()),
        "fixture must contain a skeleton"
    );
    for id in &ids {
        assert_eq!(s.node(id).unwrap(), p.node(id).unwrap(), "node {id}");
        let a: Option<NodeRecord> = s.merge_record(id).unwrap();
        assert_eq!(a, p.merge_record(id).unwrap(), "merge_record {id}");
        assert_eq!(s.outgoing(id).unwrap(), p.outgoing(id).unwrap(), "out {id}");
        assert_eq!(s.incoming(id).unwrap(), p.incoming(id).unwrap(), "in {id}");
    }
    assert_eq!(s.all_nodes().unwrap(), p.all_nodes().unwrap());
    for n in ["work", "other", "absent"] {
        let n = ns(n);
        assert_eq!(s.nodes_in(&n).unwrap(), p.nodes_in(&n).unwrap());
        assert_eq!(s.live_node_ids(&n).unwrap(), p.live_node_ids(&n).unwrap());
        // Paged scans with every cursor.
        let mut after: Option<NodeId> = None;
        loop {
            let a = s.scan_nodes(Some(&n), after.as_ref(), 3).unwrap();
            assert_eq!(a, p.scan_nodes(Some(&n), after.as_ref(), 3).unwrap());
            if a.len() < 3 {
                break;
            }
            after = a.last().map(|x| x.id);
        }
        // Bulk adjacency is exact for every visible node of the namespace.
        let adj = s.namespace_adjacency(&n).unwrap().expect("plain session");
        for node in p.nodes_in(&n).unwrap() {
            let out: Vec<Edge> = adj.outgoing.get(&node.id).cloned().unwrap_or_default();
            let inc: Vec<Edge> = adj.incoming.get(&node.id).cloned().unwrap_or_default();
            assert_eq!(out, p.outgoing(&node.id).unwrap(), "bulk out {}", node.id);
            assert_eq!(inc, p.incoming(&node.id).unwrap(), "bulk in {}", node.id);
        }
        for gate in [
            GateRule::Resolved,
            GateRule::ResolvedOrSatisfiedAt { now_ms: 1 },
        ] {
            for display in [false, true] {
                let q = ReadinessQuery {
                    ns: n.clone(),
                    ..query(display, gate.clone(), "work")
                };
                assert_eq!(
                    s.readiness_view(&q).unwrap(),
                    p.readiness_view(&q).unwrap(),
                    "readiness_view {n} {display}"
                );
            }
        }
        assert_eq!(
            readiness(&spec(), s, &n).unwrap(),
            readiness(&spec(), p, &n).unwrap()
        );
    }
}

#[test]
fn native_reads_match_the_reference_projection_including_hidden_state() {
    for store in [
        LadybugStore::memory(&cfg()).unwrap(),
        LadybugStore::create_detached(tempfile::tempdir().unwrap().keep().join("s"), &cfg())
            .unwrap(),
    ] {
        build(&store);
        let r = reference(&store);
        let s = store.session(ReplicaId::new("r")).unwrap();
        assert_parity(&s, r.projection());

        // The fixture exercises what it claims.
        let v = s
            .readiness_view(&query(true, GateRule::Resolved, "work"))
            .unwrap();
        let blocked: BTreeSet<String> = v
            .report
            .nodes
            .values()
            .filter(|n| n.blocked)
            .map(|n| v.titles[&n.id].clone())
            .collect();
        assert_eq!(
            blocked,
            BTreeSet::from(["T1".to_string(), "T4".into(), "U".into(), "Waiter".into()])
        );
        // Cross-namespace blocker: its namespace's live ids are included.
        assert!(v.live_ids.contains_key(&ns("other")), "{:?}", v.live_ids);
        assert_eq!(v.live_ids[&ns("other")].len(), 2);
        assert!(v.titles.values().any(|t| t == "T8 text"));
        // A default-sized cache stays within its bound.
        assert!(s.op_counts().cached_statements <= 64);
    }
}

// ---------------------------------------------------------------------------
// D2: primary-key plans for the exact statements that run.

/// Largest `NumOutputTuples` of any operator in a PROFILE result, and
/// whether it uses a primary-key scan/lookup.
fn profile(conn: &lbug::Connection<'_>, q: &str, id: &str) -> (u64, bool) {
    let mut st = conn.prepare(&format!("PROFILE {q}")).unwrap();
    let text: String = conn
        .execute(&mut st, vec![("id", lbug::Value::String(id.into()))])
        .unwrap()
        .map(|r| format!("{r:?}"))
        .collect();
    let max = text
        .split("NumOutputTuples: ")
        .skip(1)
        .filter_map(|p| {
            p.chars()
                .take_while(char::is_ascii_digit)
                .collect::<String>()
                .parse::<u64>()
                .ok()
        })
        .max()
        .unwrap_or(0);
    (max, text.contains("PRIMARY_KEY"))
}

#[test]
fn point_reads_use_primary_key_scans_not_node_table_scans() {
    const N: usize = 2000;
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("store");
    let ids = {
        let store = LadybugStore::create_detached(&path, &cfg()).unwrap();
        let mut s = store.session(ReplicaId::new("w")).unwrap();
        s.begin().unwrap();
        let muts = (0..N)
            .map(|i| Mutation::create("task", titled(&format!("t{i}"))))
            .collect();
        let ids = s.apply(&ns("work"), muts).unwrap().created;
        let edges = (1..N)
            .map(|i| Mutation::edge_add(ids[i], ids[i - 1], "blocks", Props::new()))
            .collect();
        s.apply(&ns("work"), edges).unwrap();
        s.commit().unwrap();
        store.checkpoint().unwrap();
        ids
    };
    let db = lbug::Database::new(
        path.join(pim_ladybug::envelope::DATABASE_FILE),
        lbug::SystemConfig::default(),
    )
    .unwrap();
    let conn = lbug::Connection::new(&db).unwrap();
    let probe = ids[N / 2].to_hex();
    for visible in [false, true] {
        for q in pim_ladybug::repo::point_read_statements(visible) {
            let (max, pk) = profile(&conn, &q, &probe);
            assert!(pk, "no primary-key scan: {q}");
            assert!(max <= 10, "{max} tuples (table has {N} nodes): {q}");
        }
    }
    // Negative control: the pre-repair singleton `IN` form scans the table.
    let (max, _) = profile(
        &conn,
        "MATCH (n:PimNode) WHERE n.id IN [$id] AND n.has_record RETURN n.id",
        &probe,
    );
    assert!(max >= N as u64, "control should scan {N} nodes, saw {max}");
}

// ---------------------------------------------------------------------------
// D1: session-lifetime prepared statements, bounded.

#[test]
fn statements_are_prepared_once_per_session_and_the_cache_is_bounded() {
    let store = LadybugStore::memory(&cfg()).unwrap();
    build(&store);
    let r = reference(&store);
    let p = r.projection();
    let id = p.nodes_in(&ns("work")).unwrap()[0].id;

    let s = store.session(ReplicaId::new("r")).unwrap();
    let c0 = s.op_counts();
    s.node(&id).unwrap();
    let c1 = s.op_counts();
    assert_eq!(c1.prepares - c0.prepares, 7, "cold visible read");
    for _ in 0..5 {
        assert_eq!(s.node(&id).unwrap(), p.node(&id).unwrap());
    }
    let c2 = s.op_counts();
    assert_eq!(c2.prepares, c1.prepares, "warm reads prepare nothing");
    assert_eq!(c2.executions - c1.executions, 5 * 7);
    assert_eq!(c2.read_transactions - c1.read_transactions, 5);
    s.merge_record(&id).unwrap();
    let c3 = s.op_counts();
    s.merge_record(&id).unwrap();
    let c4 = s.op_counts();
    assert_eq!(c4.prepares, c3.prepares);
    assert_eq!(c4.executions - c3.executions, 7);

    // A tiny bound evicts (LRU) and still returns correct results.
    let t = store.session(ReplicaId::new("t")).unwrap();
    t.set_statement_cache_entries(3);
    assert_parity(&t, p);
    assert!(t.op_counts().cached_statements <= 3);

    // Statement reuse never serves stale data: a warm session sees a
    // later commit from another session (cache invalidation is by
    // snapshot, not by statement).
    let mut w = store.session(ReplicaId::new("w2")).unwrap();
    on(
        &mut w,
        "work",
        id,
        Op::Set {
            field: "title".into(),
            value: json!("changed"),
        },
    );
    assert_eq!(
        s.node(&id).unwrap().unwrap().props["title"],
        json!("changed")
    );
}

// ---------------------------------------------------------------------------
// D7: one snapshot, bounded statements.

fn chain(store: &LadybugStore, n: &str, len: usize) {
    let mut w = store.session(ReplicaId::new("c")).unwrap();
    w.begin().unwrap();
    let muts = (0..len)
        .map(|i| Mutation::create("task", titled(&format!("{n}{i}"))))
        .collect();
    let ids = w.apply(&ns(n), muts).unwrap().created;
    let edges = (1..len)
        .map(|i| Mutation::edge_add(ids[i], ids[i - 1], "blocks", Props::new()))
        .collect();
    w.apply(&ns(n), edges).unwrap();
    w.commit().unwrap();
}

/// Only the point primitives (the pre-repair access shape), for counting.
struct PointsOnly<'a, 's>(&'a Session<'s>);

impl GraphRead for PointsOnly<'_, '_> {
    fn node(&self, id: &NodeId) -> pim_core::Result<Option<Node>> {
        self.0.node(id)
    }
    fn merge_record(&self, id: &NodeId) -> pim_core::Result<Option<NodeRecord>> {
        self.0.merge_record(id)
    }
    fn scan_nodes(
        &self,
        ns: Option<&Namespace>,
        after: Option<&NodeId>,
        limit: usize,
    ) -> pim_core::Result<Vec<Node>> {
        self.0.scan_nodes(ns, after, limit)
    }
    fn outgoing(&self, id: &NodeId) -> pim_core::Result<Vec<Edge>> {
        self.0.outgoing(id)
    }
    fn incoming(&self, id: &NodeId) -> pim_core::Result<Vec<Edge>> {
        self.0.incoming(id)
    }
}

#[test]
fn readiness_is_one_read_transaction_with_statements_independent_of_size() {
    let store = LadybugStore::memory(&cfg()).unwrap();
    chain(&store, "small", 20);
    chain(&store, "large", 200);
    let s = store.session(ReplicaId::new("r")).unwrap();
    let mut per_ns = BTreeMap::new();
    for n in ["small", "large"] {
        for display in [false, true] {
            // Warm the statement cache, then count.
            s.readiness_view(&query(display, GateRule::Resolved, n))
                .unwrap();
            let a = s.op_counts();
            let v = s
                .readiness_view(&query(display, GateRule::Resolved, n))
                .unwrap();
            let b = s.op_counts();
            assert_eq!(b.read_transactions - a.read_transactions, 1, "{n}");
            assert_eq!(b.prepares, a.prepares, "{n}: warm pass prepared");
            per_ns.insert((n, display), b.executions - a.executions);
            assert_eq!(v.report.ready_ids().len(), 1, "{n}: chain head");
        }
    }
    // nodes_in (7 bulk statements) + adjacency (2): nothing per node.
    for (k, v) in &per_ns {
        assert_eq!(*v, 9, "{k:?}");
    }
    // The point-primitive shape it replaces grows with the namespace
    // (outgoing + incoming per node, plus paged scans).
    let p = PointsOnly(&s);
    let a = s.op_counts();
    p.readiness_view(&query(false, GateRule::Resolved, "large"))
        .unwrap();
    let b = s.op_counts();
    assert!(
        b.executions - a.executions > 2 * 200,
        "point shape executed {}",
        b.executions - a.executions
    );
    // Same answer either way.
    assert_eq!(
        p.readiness_view(&query(true, GateRule::Resolved, "large"))
            .unwrap(),
        s.readiness_view(&query(true, GateRule::Resolved, "large"))
            .unwrap()
    );
}

#[test]
fn a_snapshot_is_stable_across_concurrent_commits_and_checkpoints() {
    let dir = tempfile::tempdir().unwrap();
    let store = LadybugStore::create_detached(dir.path().join("s"), &cfg()).unwrap();
    build(&store);
    let r = store.session(ReplicaId::new("r")).unwrap();
    let mut w = store.session(ReplicaId::new("w")).unwrap();
    let before = r
        .readiness_view(&query(true, GateRule::Resolved, "work"))
        .unwrap();
    let mut added = None;
    r.read_snapshot(&mut || {
        let a = r.nodes_in(&ns("work"))?;
        let id = create(&mut w, "work", "task", titled("late"));
        store.checkpoint().unwrap();
        added = Some(id);
        assert_eq!(r.nodes_in(&ns("work"))?, a, "snapshot moved");
        assert_eq!(r.node(&id)?, None, "uncommitted-for-snapshot node seen");
        let v = r.readiness_view(&query(true, GateRule::Resolved, "work"))?;
        assert_eq!(v, before);
        Ok(())
    })
    .unwrap();
    let added = added.unwrap();
    assert!(r.node(&added).unwrap().is_some(), "after the snapshot");
    let after = r
        .readiness_view(&query(true, GateRule::Resolved, "work"))
        .unwrap();
    assert!(after.report.is_ready(&added));
}

#[test]
fn readiness_never_observes_half_of_a_concurrent_command() {
    const PAIRS: usize = 25;
    let dir = tempfile::tempdir().unwrap();
    let store = LadybugStore::create_detached(dir.path().join("s"), &cfg()).unwrap();
    let check = |v: &ReadinessView| {
        let role = |t: &str| v.titles.values().filter(|x| x.starts_with(t)).count();
        let (ts, ds) = (role("t"), role("d"));
        // Every pair is all-or-nothing: each t is blocked by its d.
        let blocked = v.report.nodes.values().filter(|n| n.blocked).count();
        assert_eq!(v.report.nodes.len(), 2 * blocked, "{v:?}");
        assert_eq!(v.live_ids[&ns("pairs")].len(), v.report.nodes.len());
        let _ = (ts, ds);
    };
    std::thread::scope(|sc| {
        let st = &store;
        let writer = sc.spawn(move || {
            let mut w = st.session(ReplicaId::new("w")).unwrap();
            for i in 0..PAIRS {
                w.begin().unwrap();
                let ids = w
                    .apply(
                        &ns("pairs"),
                        vec![
                            Mutation::create("task", titled(&format!("t{i}"))),
                            Mutation::create("task", titled(&format!("d{i}"))),
                        ],
                    )
                    .unwrap()
                    .created;
                w.apply(
                    &ns("pairs"),
                    vec![Mutation::edge_add(ids[0], ids[1], "blocks", Props::new())],
                )
                .unwrap();
                w.commit().unwrap();
                if i % 5 == 4 {
                    st.checkpoint().unwrap();
                }
            }
        });
        let reader = sc.spawn(move || {
            let r = st.session(ReplicaId::new("r")).unwrap();
            let mut seen = BTreeSet::new();
            loop {
                let done = writer.is_finished();
                let v = r
                    .readiness_view(&query(true, GateRule::Resolved, "pairs"))
                    .unwrap();
                // `display` lists blocked and ready nodes only; d nodes are
                // ready, t nodes blocked: count from the report.
                assert_eq!(
                    v.report.nodes.values().filter(|n| n.ready).count(),
                    v.report.nodes.values().filter(|n| n.blocked).count()
                );
                check(&v);
                seen.insert(v.report.nodes.len());
                if done {
                    assert_eq!(v.report.nodes.len(), 2 * PAIRS);
                    return seen;
                }
            }
        });
        let seen = reader.join().unwrap();
        assert!(seen.len() >= 2, "reader overlapped the writer: {seen:?}");
    });
}

// ---------------------------------------------------------------------------
// Errors are errors; write transactions see their own writes.

#[test]
fn storage_errors_propagate_and_the_session_stays_usable() {
    let store = LadybugStore::memory(&cfg()).unwrap();
    build(&store);
    let s = store.session(ReplicaId::new("r")).unwrap();
    let q = query(true, GateRule::Resolved, "work");
    let baseline = s.readiness_view(&q).unwrap();
    let id = *baseline.report.nodes.keys().next().unwrap();

    store.inject_fault(Some(Fault::ReadFailure));
    assert!(s.node(&id).is_err());
    assert!(s.merge_record(&id).is_err());
    assert!(s.nodes_in(&ns("work")).is_err());
    assert!(s.all_nodes().is_err());
    assert!(s.live_node_ids(&ns("work")).is_err());
    assert!(s.namespace_adjacency(&ns("work")).is_err());
    assert!(s.readiness_view(&q).is_err());
    assert!(readiness(&spec(), &s, &ns("work")).is_err());
    assert!(s.read_snapshot(&mut || Ok(())).is_err());

    // Failure part-way through one snapshot (after 1..6 native reads).
    for n in 1..6 {
        store.inject_fault(Some(Fault::ReadFailureAfter(n)));
        assert!(s.readiness_view(&q).is_err(), "after {n}");
        store.inject_fault(None);
        assert_eq!(s.readiness_view(&q).unwrap(), baseline, "after {n}");
    }

    // An error from the body is returned unchanged; the snapshot ends.
    let e = s
        .read_snapshot(&mut || Err(pim_core::Error::NotFound("body".into())))
        .unwrap_err();
    assert!(matches!(e, pim_core::Error::NotFound(ref m) if m == "body"));
    assert_eq!(s.readiness_view(&q).unwrap(), baseline);
}

#[test]
fn a_write_transaction_reads_its_own_pending_state() {
    let store = LadybugStore::memory(&cfg()).unwrap();
    build(&store);
    let mut w = store.session(ReplicaId::new("w")).unwrap();
    let other = store.session(ReplicaId::new("o")).unwrap();
    let q = query(true, GateRule::Resolved, "work");
    let committed = other.readiness_view(&q).unwrap();
    let head = committed.report.ready_ids()[0];

    w.begin().unwrap();
    let n = create(&mut w, "work", "task", titled("pending"));
    edge(&mut w, "work", head, n, "blocks");
    assert!(w.namespace_adjacency(&ns("work")).unwrap().is_none());
    assert!(w.nodes_in(&ns("work")).unwrap().iter().any(|x| x.id == n));
    assert!(w.live_node_ids(&ns("work")).unwrap().contains(&n));
    let inside = w.readiness_view(&q).unwrap();
    assert!(inside.report.is_blocked(&head));
    assert!(inside.report.is_ready(&n));
    assert_eq!(other.readiness_view(&q).unwrap(), committed, "isolation");
    w.commit().unwrap();
    assert_eq!(w.readiness_view(&q).unwrap(), inside);
    assert_eq!(other.readiness_view(&q).unwrap(), inside);

    // Per-pass memo is not reused across passes: closing the blocker
    // unblocks the head on the next pass.
    on(&mut w, "work", n, Op::Close { reason: None });
    assert!(!other.readiness_view(&q).unwrap().report.is_blocked(&head));
}
