//! atomic_store: the original-event journal, the native graph (visible and
//! hidden merge state), namespace clocks, commit records and request
//! receipts commit together in one native transaction — and on rejection,
//! rollback or a genuine native failure none of them become visible.
//!
//! Also: per-session replica context with serialized writers, savepoints,
//! request-id retry/conflict/unknown-outcome semantics, lossless typed
//! values, original-event import without re-stamping (duplicates idempotent,
//! conflicting events refused), incremental == verified clean rebuild ==
//! the Rust reference reducer (hidden state included) over reordered,
//! duplicated, multi-replica history with a merged blocking cycle, fallible
//! reads, consistent export and persistent reopen.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Barrier;

use pim_core::merge::Merge;
use pim_core::model::{Op, Props, RefKind};
use pim_core::{
    GraphRead, Iota, Journal, MemoryJournal, MergeTable, Mutation, Namespace, NodeId, NodeRecord,
    ReplicaId, Store, Transactional,
};
use pim_ladybug::{
    EngineConfig, Error, Fault, LadybugStore, Location, RequestOutcome, RequestStatus,
};
use serde_json::json;

fn cfg() -> EngineConfig {
    EngineConfig::default()
}

fn ns(s: &str) -> Namespace {
    Namespace::new(s)
}

fn props(v: serde_json::Value) -> Props {
    serde_json::from_value(v).unwrap()
}

fn policy() -> MergeTable {
    MergeTable::new()
        .with("tags", Merge::Union)
        .with("score", Merge::Max)
}

/// Fold events with the Rust reference store; return its complete records.
fn reference(events: &[Iota]) -> BTreeMap<NodeId, NodeRecord> {
    let mut j = MemoryJournal::new();
    for iota in events {
        j.append(&iota.ns, std::slice::from_ref(iota)).unwrap();
    }
    let store = Store::open(j, ReplicaId::new("ref"))
        .unwrap()
        .with_policy(policy());
    let mut store = store;
    store.rebuild().unwrap();
    store
        .projection()
        .records()
        .map(|r| (r.node.id, r.clone()))
        .collect()
}

fn journal_events<J: Journal>(j: &J) -> Vec<Iota> {
    let mut out = Vec::new();
    for n in j.namespaces().unwrap() {
        out.extend(j.replay(&n).unwrap());
    }
    out
}

/// Everything observable about committed state.
#[derive(Debug, PartialEq)]
struct Snapshot {
    events: Vec<Iota>,
    records: BTreeMap<NodeId, NodeRecord>,
    clocks: Vec<(Namespace, u64, u64)>,
    lamport: u64,
    commits: usize,
}

fn snapshot(store: &LadybugStore) -> Snapshot {
    Snapshot {
        events: store.export().unwrap().events(),
        records: store.records().unwrap(),
        clocks: store.namespace_clocks().unwrap(),
        lamport: store.committed_lamport().unwrap(),
        commits: store.commits().unwrap().len(),
    }
}

fn persistent() -> (tempfile::TempDir, LadybugStore) {
    let dir = tempfile::tempdir().unwrap();
    let store =
        LadybugStore::create_with_policy(dir.path().join("store"), &cfg(), policy()).unwrap();
    (dir, store)
}

fn memory() -> LadybugStore {
    LadybugStore::memory_with_policy(&cfg(), policy()).unwrap()
}

// ---------------------------------------------------------------------------

fn command_publishes_everything_together(store: &LadybugStore) {
    let mut writer = store.session(ReplicaId::new("w")).unwrap();
    let observer = store.session(ReplicaId::new("o")).unwrap();
    let empty = snapshot(store);
    assert!(empty.events.is_empty() && empty.records.is_empty());

    writer.begin().unwrap();
    let a = writer
        .apply(
            &ns("local"),
            vec![Mutation::create("issue", props(json!({"title": "A"})))],
        )
        .unwrap()
        .created[0];
    let b = writer
        .apply(&ns("local"), vec![Mutation::create("issue", Props::new())])
        .unwrap()
        .created[0];
    writer
        .apply(
            &ns("local"),
            vec![
                Mutation::edge_add(a, b, "blocks", Props::new()),
                Mutation::on(a, Op::LabelAdd { label: "x".into() }),
            ],
        )
        .unwrap();
    let cfgnode = writer
        .apply(
            &ns("_config"),
            vec![Mutation::create("setting", props(json!({"k": 1})))],
        )
        .unwrap()
        .created[0];
    // The command sees its own writes ...
    assert!(writer.node(&a).unwrap().is_some());
    assert_eq!(writer.incoming(&b).unwrap().len(), 1);
    assert_eq!(writer.pending().len(), 5);
    assert_eq!(writer.clock().unwrap().lamport(), 5);
    assert_eq!(writer.committed_clock().unwrap().lamport(), 0);
    // ... nobody else sees anything before commit.
    assert_eq!(observer.node(&a).unwrap(), None);
    assert_eq!(observer.incoming(&b).unwrap(), vec![]);
    assert_eq!(snapshot(store), empty);

    let report = writer.commit().unwrap();
    assert_eq!(report.iotas, 5);
    assert_eq!(report.namespaces, vec![ns("local"), ns("_config")]);
    assert_eq!(report.lamport, 5);

    let after = snapshot(store);
    assert_eq!(after.events.len(), 5);
    assert!(after.events.iter().all(|i| i.replica.as_str() == "w"));
    assert_eq!(after.lamport, 5);
    assert_eq!(
        after.clocks,
        vec![(ns("_config"), 5, 1), (ns("local"), 4, 4)]
    );
    assert_eq!(after.commits, 1);
    let commit = &store.commits().unwrap()[0];
    assert_eq!((commit.events, commit.lamport), (5, 5));
    // Graph == reference fold of the committed journal, hidden state too.
    assert_eq!(after.records, reference(&after.events));
    assert!(store.verify().unwrap().mismatched.is_empty());
    let seen = observer.node(&a).unwrap().unwrap();
    assert_eq!(seen.labels, BTreeSet::from(["x".to_string()]));
    assert_eq!(observer.incoming(&b).unwrap()[0].from, a);
    assert!(observer.node(&cfgnode).unwrap().is_some());
    assert_eq!(observer.nodes_in(&ns("local")).unwrap().len(), 2);
    assert_eq!(observer.committed_clock().unwrap().lamport(), 5);
}

#[test]
fn memory_command_commits_journal_graph_clocks_together() {
    command_publishes_everything_together(&memory());
}

#[test]
fn persistent_command_commits_journal_graph_clocks_together() {
    let (_d, store) = persistent();
    command_publishes_everything_together(&store);
}

#[test]
fn rejected_batches_and_rollback_publish_nothing() {
    let store = memory();
    let mut s = store.session(ReplicaId::new("r")).unwrap();
    let a = s
        .apply(&ns("local"), vec![Mutation::create("issue", Props::new())])
        .unwrap()
        .created[0];
    let committed = snapshot(&store);

    // Implicit command with a valid create followed by a missing endpoint.
    let missing = NodeId::from_bytes([7; 32]);
    let err = s
        .apply(
            &ns("local"),
            vec![
                Mutation::create("issue", Props::new()),
                Mutation::edge_add(a, missing, "blocks", Props::new()),
            ],
        )
        .unwrap_err();
    assert_eq!(err.code(), "not_found");
    assert_eq!(snapshot(&store), committed);

    // Inside a transaction: a rejected batch leaves earlier work intact.
    s.begin().unwrap();
    s.apply(
        &ns("local"),
        vec![Mutation::on(
            a,
            Op::LabelAdd {
                label: "keep".into(),
            },
        )],
    )
    .unwrap();
    let before = (
        s.pending().len(),
        s.clock().unwrap(),
        s.merge_record(&a).unwrap(),
    );
    let err = s
        .apply(
            &ns("local"),
            vec![
                Mutation::on(
                    a,
                    Op::LabelAdd {
                        label: "drop".into(),
                    },
                ),
                Mutation::on(
                    a,
                    Op::Set {
                        field: String::new(),
                        value: json!(1),
                    },
                ),
            ],
        )
        .unwrap_err();
    assert_eq!(err.code(), "invalid_args");
    assert_eq!(
        (
            s.pending().len(),
            s.clock().unwrap(),
            s.merge_record(&a).unwrap()
        ),
        before
    );
    // Writing through the wrong namespace is refused by admission.
    let err = s
        .apply(&ns("other"), vec![Mutation::on(a, Op::Reopen)])
        .unwrap_err();
    assert_eq!(err.code(), "invalid_args");
    s.rollback().unwrap();
    assert_eq!(snapshot(&store), committed);
    assert!(!s.node(&a).unwrap().unwrap().labels.contains("keep"));

    // A failing command body rolls back all its earlier writes, error kept.
    let err = s
        .transaction(|s| {
            s.apply(
                &ns("local"),
                vec![Mutation::on(a, Op::Close { reason: None })],
            )?;
            Err::<(), _>(pim_core::Error::Conflict("body failed".into()))
        })
        .unwrap_err();
    assert_eq!(err.to_string(), "conflict: body failed");
    assert_eq!(snapshot(&store), committed);
}

#[test]
fn genuine_native_failure_mid_commit_rolls_back_journal_and_graph() {
    let (_d, store) = persistent();
    let mut s = store.session(ReplicaId::new("r")).unwrap();
    let a = s
        .apply(&ns("local"), vec![Mutation::create("issue", Props::new())])
        .unwrap()
        .created[0];
    let committed = snapshot(&store);

    store.inject_fault(Some(Fault::NativeStatementAfterWrites));
    s.begin().unwrap();
    s.apply(
        &ns("local"),
        vec![
            Mutation::create("issue", props(json!({"t": 2}))),
            Mutation::on(a, Op::LabelAdd { label: "l".into() }),
        ],
    )
    .unwrap();
    let err = s.commit().unwrap_err();
    // The original native error (duplicate primary key) is preserved.
    assert_eq!(err.code(), "internal_error");
    assert!(err.to_string().contains("primary key"), "{err}");
    assert!(!s.in_transaction());
    assert_eq!(snapshot(&store), committed);
    assert!(store.verify().unwrap().mismatched.is_empty());

    // The store and session stay usable, and nothing leaked into the next
    // commit.
    store.inject_fault(None);
    let r = s
        .apply(
            &ns("local"),
            vec![Mutation::on(a, Op::LabelAdd { label: "l".into() })],
        )
        .unwrap();
    assert_eq!(r.iotas, 1);
    let after = snapshot(&store);
    assert_eq!(after.events.len(), committed.events.len() + 1);
    assert_eq!(after.commits, committed.commits + 1);
    assert_eq!(after.records, reference(&after.events));

    // The same holds across reopen: nothing from the failed commit is on
    // disk.
    let path = match store.location() {
        Location::Persistent(p) => p.clone(),
        Location::Memory => unreachable!(),
    };
    drop(s);
    drop(store);
    let store = LadybugStore::open_with_policy(&path, &cfg(), policy()).unwrap();
    assert_eq!(snapshot(&store), after);
}

#[test]
fn request_ids_retry_conflict_and_unknown_outcome() {
    let store = memory();
    let mut s = store.session(ReplicaId::new("c1")).unwrap();
    let create = |s: &mut pim_ladybug::Session<'_>| {
        let id = s
            .apply(&ns("local"), vec![Mutation::create("issue", Props::new())])?
            .created[0];
        Ok(json!({"created": id.to_hex()}))
    };

    let first = s.run_request("req-1", "digest-a", create).unwrap();
    let RequestOutcome::Committed { outcome, report } = first else {
        panic!("first run commits")
    };
    assert_eq!(report.iotas, 1);
    let snap = snapshot(&store);

    // Exact retry: the committed outcome, nothing executed or written.
    match s
        .run_request("req-1", "digest-a", |_| panic!("must not run"))
        .unwrap()
    {
        RequestOutcome::Replayed(r) => assert_eq!(r.outcome, outcome),
        other => panic!("{other:?}"),
    }
    assert_eq!(snapshot(&store), snap);
    // Another client retrying the same request sees the same outcome.
    let mut other = store.session(ReplicaId::new("c2")).unwrap();
    assert!(matches!(
        other.run_request("req-1", "digest-a", create).unwrap(),
        RequestOutcome::Replayed(_)
    ));
    // Reusing the id with different content conflicts.
    let err = s.run_request("req-1", "digest-b", create).unwrap_err();
    assert_eq!(err.code(), "conflict");
    assert_eq!(snapshot(&store), snap);

    // A rejected request records nothing; its id stays unknown.
    let err = s
        .run_request("req-2", "d", |s| {
            s.apply(&ns("local"), vec![Mutation::create("", Props::new())])?;
            Ok(json!(null))
        })
        .unwrap_err();
    assert_eq!(err.code(), "invalid_args");
    assert_eq!(s.request_status("req-2").unwrap(), RequestStatus::Unknown);
    assert_eq!(snapshot(&store), snap);

    // Lost acknowledgement: the outcome is unknown (not "rejected"); status
    // shows it committed and a retry returns the committed outcome.
    store.inject_fault(Some(Fault::LostCommitAck));
    let err = s.run_request("req-3", "d3", create).unwrap_err();
    assert!(
        matches!(&err, Error::CommitOutcomeUnknown { request_id: Some(id), .. } if id == "req-3"),
        "{err}"
    );
    assert_eq!(err.code(), "commit_unknown");
    store.inject_fault(None);
    let RequestStatus::Committed(receipt) = s.request_status("req-3").unwrap() else {
        panic!("req-3 committed despite the lost ack")
    };
    let events_after = snapshot(&store).events.len();
    match s.run_request("req-3", "d3", create).unwrap() {
        RequestOutcome::Replayed(r) => assert_eq!(r, receipt),
        other => panic!("{other:?}"),
    }
    assert_eq!(snapshot(&store).events.len(), events_after);
    let commits = store.commits().unwrap();
    assert_eq!(
        commits
            .iter()
            .filter_map(|c| c.request_id.clone())
            .collect::<Vec<_>>(),
        vec!["req-1".to_string(), "req-3".to_string()]
    );
}

#[test]
fn savepoints_nest_and_restore_working_state() {
    let store = memory();
    let mut s = store.session(ReplicaId::new("r")).unwrap();
    s.begin().unwrap();
    let a = s
        .apply(&ns("local"), vec![Mutation::create("issue", Props::new())])
        .unwrap()
        .created[0];
    let outer = s.savepoint().unwrap();
    s.apply(
        &ns("local"),
        vec![Mutation::on(
            a,
            Op::LabelAdd {
                label: "one".into(),
            },
        )],
    )
    .unwrap();
    let inner = s.savepoint().unwrap();
    s.apply(
        &ns("local"),
        vec![Mutation::on(
            a,
            Op::LabelAdd {
                label: "two".into(),
            },
        )],
    )
    .unwrap();
    s.rollback_to(inner).unwrap();
    assert_eq!(s.node(&a).unwrap().unwrap().labels.len(), 1);
    s.rollback_to(outer).unwrap();
    assert!(s.node(&a).unwrap().unwrap().labels.is_empty());
    assert_eq!(s.pending().len(), 1);
    assert_eq!(s.clock().unwrap().lamport(), 1);
    assert!(
        s.rollback_to(inner).is_err(),
        "later savepoints are discarded"
    );
    // Nested complete command failing keeps the outer writes.
    let _ = s.transaction(|s| {
        s.apply(
            &ns("local"),
            vec![Mutation::on(a, Op::LabelAdd { label: "n".into() })],
        )?;
        Err::<(), _>(pim_core::Error::Conflict("inner".into()))
    });
    s.commit().unwrap();
    let snap = snapshot(&store);
    assert_eq!(snap.events.len(), 1);
    assert_eq!(snap.records, reference(&snap.events));
}

#[test]
fn sessions_keep_their_replica_and_writers_serialize_per_store() {
    let store = memory();
    let other_store = memory();
    let barrier = Barrier::new(3);
    std::thread::scope(|scope| {
        for name in ["alice", "bob"] {
            let store = &store;
            let barrier = &barrier;
            scope.spawn(move || {
                let mut s = store.session(ReplicaId::new(name)).unwrap();
                barrier.wait();
                for i in 0..10 {
                    s.transaction(|s| {
                        s.apply(
                            &ns("local"),
                            vec![Mutation::create(
                                "issue",
                                props(json!({"i": i, "who": name})),
                            )],
                        )?;
                        s.apply(
                            &ns("_config"),
                            vec![Mutation::create("audit", Props::new())],
                        )
                    })
                    .unwrap();
                }
            });
        }
        // An independent store commits concurrently without contention.
        let other = &other_store;
        let barrier = &barrier;
        scope.spawn(move || {
            let mut s = other.session(ReplicaId::new("carol")).unwrap();
            barrier.wait();
            for _ in 0..10 {
                s.apply(&ns("local"), vec![Mutation::create("issue", Props::new())])
                    .unwrap();
            }
        });
    });
    let snap = snapshot(&store);
    assert_eq!(snap.events.len(), 40);
    assert_eq!(snap.commits, 20);
    // Every commit caught up before allocating stamps: lamports are unique
    // across replicas and each commit's events are contiguous.
    let lamports: BTreeSet<u64> = snap.events.iter().map(|i| i.lamport).collect();
    assert_eq!(lamports.len(), 40);
    assert_eq!(snap.lamport, 40);
    for i in &snap.events {
        let who = match &i.op {
            Op::Create { props, .. } => props.get("who").and_then(|v| v.as_str()),
            _ => None,
        };
        if let Some(who) = who {
            assert_eq!(
                i.replica.as_str(),
                who,
                "event written under its session's replica"
            );
        }
    }
    assert_eq!(snap.records, reference(&snap.events));
    assert_eq!(snapshot(&other_store).events.len(), 10);
}

#[test]
fn typed_values_roundtrip_losslessly_through_persistent_storage() {
    let (dir, store) = persistent();
    let values = json!({
        "f_tenth": 0.1,
        "f_tiny": 5e-324,
        "f_max": 1.7976931348623157e308,
        "f_neg": -2.5e-10,
        "u_max": u64::MAX,
        "i_min": i64::MIN,
        "zero": 0,
        "t": true,
        "nil": null,
        "s": "naïve ☃ \"quoted\" \\ \u{0}",
        "arr": [1, "two", 3.25, [null, {"k": "v"}]],
        "obj": {"z": 1, "a": {"nested": [0.30000000000000004]}},
    });
    let mut s = store.session(ReplicaId::new("r")).unwrap();
    let a = s
        .apply(
            &ns("local"),
            vec![Mutation::create("blob", props(values.clone()))],
        )
        .unwrap()
        .created[0];
    let b = s
        .apply(&ns("local"), vec![Mutation::create("blob", Props::new())])
        .unwrap()
        .created[0];
    s.apply(
        &ns("local"),
        vec![
            Mutation::edge_add(a, b, "rel", props(json!({"w": 0.1, "big": u64::MAX}))),
            Mutation::on(
                a,
                Op::Set {
                    field: "later".into(),
                    value: json!(-0.0),
                },
            ),
            Mutation::ref_add(
                a,
                RefKind::Custom("x-kind".into()),
                "urn:☃",
                Some("src".into()),
            ),
        ],
    )
    .unwrap();
    drop(s);
    let path = dir.path().join("store");
    drop(store);
    let store = LadybugStore::open_with_policy(&path, &cfg(), policy()).unwrap();
    let s = store.session(ReplicaId::new("r")).unwrap();
    let node = s.node(&a).unwrap().unwrap();
    let want: Props = props(values);
    for (k, v) in &want {
        assert_eq!(node.props.get(k), Some(v), "{k}");
        // Same JSON text, i.e. same number representation (no f64/i64 drift).
        assert_eq!(
            serde_json::to_string(node.props.get(k).unwrap()).unwrap(),
            serde_json::to_string(v).unwrap(),
            "{k}"
        );
    }
    assert_eq!(node.props.get("u_max").unwrap().as_u64(), Some(u64::MAX));
    assert_eq!(node.props.get("i_min").unwrap().as_i64(), Some(i64::MIN));
    let later = node.props.get("later").unwrap().as_f64().unwrap();
    assert!(later == 0.0 && later.is_sign_negative());
    let edge = &node.edges_out[0];
    assert_eq!(edge.props.get("w"), Some(&json!(0.1)));
    assert_eq!(edge.props.get("big").unwrap().as_u64(), Some(u64::MAX));
    assert_eq!(node.refs[0].kind, RefKind::Custom("x-kind".into()));
    assert_eq!(node.refs[0].target, "urn:☃");
    // Original events decode to exactly the written iotas.
    let snap = snapshot(&store);
    assert_eq!(snap.records, reference(&snap.events));
}

// ---- multi-replica history ----------------------------------------------------

/// A merged two-replica history with concurrent edits, removal/re-add of
/// labels/edges/refs, comments, gates, status flips, tombstone, union/max
/// policies, and a blocking cycle that only exists in the merge.
fn merged_history() -> (Vec<Iota>, NodeId, NodeId) {
    let mut a = Store::new(MemoryJournal::new(), ReplicaId::new("alpha")).with_policy(policy());
    let l = ns("local");
    let x = a
        .apply(
            &l,
            vec![Mutation::create(
                "issue",
                props(json!({"title": "x", "tags": ["a"]})),
            )],
        )
        .unwrap()
        .created[0];
    let y = a
        .apply(
            &l,
            vec![Mutation::create("issue", props(json!({"score": 3})))],
        )
        .unwrap()
        .created[0];
    let z = a
        .apply(&ns("other"), vec![Mutation::create("note", Props::new())])
        .unwrap()
        .created[0];
    let shared = journal_events(a.journal());

    let mut bj = MemoryJournal::new();
    for i in &shared {
        bj.append(&i.ns, std::slice::from_ref(i)).unwrap();
    }
    let mut b = Store::open(bj, ReplicaId::new("beta"))
        .unwrap()
        .with_policy(policy());
    b.rebuild().unwrap();

    // Concurrent edits on alpha ...
    a.apply(
        &l,
        vec![
            Mutation::on(
                x,
                Op::Set {
                    field: "title".into(),
                    value: json!("from alpha"),
                },
            ),
            Mutation::on(
                x,
                Op::Set {
                    field: "tags".into(),
                    value: json!(["b"]),
                },
            ),
            Mutation::on(
                y,
                Op::Set {
                    field: "score".into(),
                    value: json!(9),
                },
            ),
            Mutation::edge_add(x, y, "blocks", Props::new()),
            Mutation::edge_add(x, z, "relates", props(json!({"w": 1.5}))),
            Mutation::edge_add(x, z, "relates", props(json!({"w": 1.5}))),
            Mutation::on(
                x,
                Op::LabelAdd {
                    label: "hot".into(),
                },
            ),
            Mutation::on(
                x,
                Op::LabelRemove {
                    label: "hot".into(),
                },
            ),
            Mutation::on(
                x,
                Op::LabelAdd {
                    label: "hot".into(),
                },
            ),
            Mutation::ref_add(x, RefKind::Url, "https://example.invalid/x", None),
            Mutation::on(
                x,
                Op::Comment {
                    body: "alpha says".into(),
                },
            ),
            Mutation::on(
                y,
                Op::Close {
                    reason: Some("done".into()),
                },
            ),
            Mutation::on(y, Op::GateResolve { by: "alice".into() }),
        ],
    )
    .unwrap();
    let rel_edges: Vec<_> = a.get(&x).unwrap().edges_out.iter().map(|e| e.id).collect();
    a.apply(
        &l,
        vec![Mutation::on(x, Op::EdgeRemove { id: rel_edges[0] })],
    )
    .unwrap();
    let r = a.get(&x).unwrap().refs[0].id;
    a.apply(&l, vec![Mutation::on(x, Op::RefRemove { id: r })])
        .unwrap();

    // ... and on beta (the reverse blocking edge closes a cycle only in
    // the merge; beta's local admission saw no cycle).
    b.apply(
        &l,
        vec![
            Mutation::on(
                x,
                Op::Set {
                    field: "title".into(),
                    value: json!("from beta"),
                },
            ),
            Mutation::on(
                x,
                Op::Set {
                    field: "tags".into(),
                    value: json!(["c", "a"]),
                },
            ),
            Mutation::on(
                y,
                Op::Set {
                    field: "score".into(),
                    value: json!(5),
                },
            ),
            Mutation::edge_add(y, x, "blocks", Props::new()),
            Mutation::on(
                x,
                Op::LabelRemove {
                    label: "hot".into(),
                },
            ),
            Mutation::on(
                x,
                Op::Comment {
                    body: "beta says".into(),
                },
            ),
            Mutation::on(y, Op::Reopen),
            Mutation::on(y, Op::GateResolve { by: "bob".into() }),
        ],
    )
    .unwrap();
    b.apply(&ns("other"), vec![Mutation::on(z, Op::Tombstone)])
        .unwrap();

    let mut all = journal_events(a.journal());
    for i in journal_events(b.journal()) {
        if !all.contains(&i) {
            all.push(i);
        }
    }
    (all, x, y)
}

/// Deterministic shuffle (xorshift) so the test is reproducible.
fn shuffled(events: &[Iota], seed: u64) -> Vec<Iota> {
    let mut v = events.to_vec();
    let mut st = seed;
    for i in (1..v.len()).rev() {
        st ^= st << 13;
        st ^= st >> 7;
        st ^= st << 17;
        v.swap(i, (st % (i as u64 + 1)) as usize);
    }
    v
}

#[test]
fn incremental_import_rebuild_and_reference_agree_on_hidden_state() {
    let (history, x, y) = merged_history();
    let truth = reference(&history);
    assert!(
        truth
            .values()
            .any(|r| r.state.edges.values().any(|(_, live)| !live))
    );

    for seed in [1u64, 7, 4242] {
        let (_d, store) = persistent();
        let order = shuffled(&history, seed);
        // Incremental: several imports, with duplicates, in shuffled order;
        // skeletons appear when an op arrives before its create.
        let mut imported = Vec::new();
        for chunk in order.chunks(5) {
            let mut batch = chunk.to_vec();
            batch.extend(imported.iter().take(2).cloned()); // duplicates
            store.import_events(&batch).unwrap();
            imported.extend(chunk.iter().cloned());
            // After every step the native graph equals the reference fold of
            // what has been imported so far (skeletons and hidden state).
            assert_eq!(
                store.records().unwrap(),
                reference(&imported),
                "seed {seed}"
            );
        }
        assert_eq!(store.records().unwrap(), truth);
        assert!(store.verify().unwrap().mismatched.is_empty());

        // Original events are preserved byte-for-byte: no re-stamping.
        let mut exported = store.export().unwrap().events();
        let mut want = history.clone();
        pim_core::journal::sort_iotas(&mut exported);
        pim_core::journal::sort_iotas(&mut want);
        assert_eq!(exported, want);

        // Clean verified rebuild reproduces the incremental state.
        let report = store.rebuild().unwrap();
        assert!(report.previous_matched);
        assert_eq!(report.events, history.len());
        assert_eq!(store.records().unwrap(), truth);

        // The merged history holds a blocking cycle x<->y; replay recorded
        // it, but a new local write closing another cycle is refused.
        let mut s = store.session(ReplicaId::new("gamma")).unwrap();
        let out = s.outgoing(&y).unwrap();
        assert!(out.iter().any(|e| e.to == x && e.ty == "blocks"));
        assert!(
            s.closes_cycle(&x, &y, &BTreeSet::from(["blocks".into()]))
                .unwrap()
        );
        let err = s
            .apply(
                &ns("local"),
                vec![Mutation::edge_add(x, y, "blocks", Props::new())],
            )
            .unwrap_err();
        assert_eq!(err.code(), "conflict");
        // Local writes on top of imported history keep parity.
        s.apply(
            &ns("local"),
            vec![Mutation::on(
                x,
                Op::LabelAdd {
                    label: "hot".into(),
                },
            )],
        )
        .unwrap();
        let snap = snapshot(&store);
        assert_eq!(snap.records, reference(&snap.events));
    }
}

#[test]
fn conflicting_event_at_an_occupied_stamp_is_refused_unchanged() {
    let (history, _, _) = merged_history();
    let store = memory();
    let report = store.import_events(&history).unwrap();
    assert_eq!(report.imported, history.len());
    let snap = snapshot(&store);

    // Exact re-import is idempotent.
    let again = store.import_events(&history).unwrap();
    assert_eq!((again.imported, again.duplicates), (0, history.len()));
    assert_eq!(snapshot(&store), snap);

    // A different event at an occupied (ns, lamport, replica) is refused,
    // together with the rest of its batch.
    let mut forged = history[3].clone();
    forged.at += 1;
    let fresh = Iota {
        lamport: 999,
        ..history[0].clone()
    };
    let err = store.import_events(&[fresh.clone(), forged]).unwrap_err();
    assert_eq!(err.code(), "conflict", "{err}");
    assert_eq!(snapshot(&store), snap);
    // Conflicts inside one batch are refused too.
    let mut twin = fresh.clone();
    twin.at += 5;
    assert_eq!(
        store.import_events(&[fresh, twin]).unwrap_err().code(),
        "conflict"
    );
    assert_eq!(snapshot(&store), snap);
}

#[test]
fn export_is_consistent_and_reimports_into_a_fresh_identity() {
    let (history, _, _) = merged_history();
    let (_d, store) = persistent();
    store.import_events(&history).unwrap();

    // An open (uncommitted) command is not part of an export.
    let mut s = store.session(ReplicaId::new("w")).unwrap();
    s.begin().unwrap();
    s.apply(&ns("local"), vec![Mutation::create("issue", Props::new())])
        .unwrap();
    let export = store.export().unwrap();
    assert_eq!(export.events().len(), history.len());
    assert_eq!(export.store_uuid, store.store_uuid());
    s.rollback().unwrap();

    let journal = export.to_memory_journal().unwrap();
    assert_eq!(journal.len(), history.len());
    let (_d2, copy) = persistent();
    assert_ne!(copy.store_uuid(), store.store_uuid());
    copy.import_events(&export.events()).unwrap();
    assert_eq!(copy.records().unwrap(), store.records().unwrap());
    assert_eq!(
        copy.export().unwrap().namespaces,
        store.export().unwrap().namespaces
    );
}

#[test]
fn read_failures_are_errors_not_empty_results() {
    let store = memory();
    let mut s = store.session(ReplicaId::new("r")).unwrap();
    let a = s
        .apply(&ns("local"), vec![Mutation::create("issue", Props::new())])
        .unwrap()
        .created[0];
    let snap = snapshot(&store);
    store.inject_fault(Some(Fault::ReadFailure));
    for r in [
        s.node(&a).map(|_| ()),
        s.merge_record(&a).map(|_| ()),
        s.outgoing(&a).map(|_| ()),
        s.incoming(&a).map(|_| ()),
        s.scan_nodes(None, None, 10).map(|_| ()),
        s.request_status("x").map(|_| ()).map_err(Into::into),
    ] {
        let err = r.unwrap_err();
        assert_eq!(err.code(), "internal_error", "{err}");
    }
    // Admission reads fail closed: the write is refused, never "not found".
    let err = s
        .apply(&ns("local"), vec![Mutation::on(a, Op::Reopen)])
        .unwrap_err();
    assert_eq!(err.code(), "internal_error");
    store.inject_fault(None);
    assert_eq!(snapshot(&store), snap);
    assert!(s.node(&a).unwrap().is_some());
}

#[test]
fn verified_rebuild_repairs_a_damaged_graph_from_the_journal_only() {
    let (history, _, _) = merged_history();
    let (dir, store) = persistent();
    store.import_events(&history).unwrap();
    let events_before = store.export().unwrap();
    let truth = reference(&history);
    assert_eq!(store.records().unwrap(), truth);
    drop(store);

    // Damage the disposable graph directly in the database file (a value
    // and a label tombstone), leaving the journal untouched.
    let db_path = dir
        .path()
        .join("store")
        .join(pim_ladybug::envelope::DATABASE_FILE);
    {
        let db = lbug::Database::new(&db_path, lbug::SystemConfig::default()).unwrap();
        let c = lbug::Connection::new(&db).unwrap();
        c.query("MATCH (p:PimProp) WHERE p.field = 'title' SET p.value = '\"tampered\"'")
            .unwrap();
        c.query("MATCH (l:PimLabel) SET l.live = NOT l.live")
            .unwrap();
    }

    let store = LadybugStore::open_with_policy(dir.path().join("store"), &cfg(), policy()).unwrap();
    let damaged = store.verify().unwrap();
    assert!(!damaged.mismatched.is_empty(), "verify detects graph drift");
    assert_ne!(store.records().unwrap(), truth);

    let report = store.rebuild().unwrap();
    assert!(!report.previous_matched);
    assert_eq!(report.events, history.len());
    assert_eq!(store.records().unwrap(), truth);
    assert!(store.verify().unwrap().mismatched.is_empty());
    // The journal (authority) is unchanged by the rebuild.
    assert_eq!(store.export().unwrap(), events_before);
    // Incoming adjacency was rebuilt too.
    let s = store.session(ReplicaId::new("r")).unwrap();
    for rec in truth.values() {
        for e in &rec.node.edges_out {
            assert!(s.incoming(&e.to).unwrap().iter().any(|x| x.id == e.id));
        }
    }
}

#[test]
fn writer_admission_is_bounded_never_a_deadlock() {
    let store = memory();
    store.set_writer_timeout(std::time::Duration::from_millis(50));
    let mut a = store.session(ReplicaId::new("a")).unwrap();
    let mut b = store.session(ReplicaId::new("b")).unwrap();
    a.begin().unwrap();
    a.apply(&ns("local"), vec![Mutation::create("issue", Props::new())])
        .unwrap();
    // Same thread, second writer: bounded wait, then db_busy (not a hang).
    let err = b.begin().unwrap_err();
    assert_eq!(err.code(), "db_busy", "{err}");
    assert_eq!(store.import_events(&[]).unwrap_err().code(), "db_busy");
    assert_eq!(store.rebuild().unwrap_err().code(), "db_busy");
    // Readers are never blocked by the writer.
    assert_eq!(b.all_nodes().unwrap().len(), 0);
    a.commit().unwrap();
    b.begin().unwrap();
    assert_eq!(
        b.clock().unwrap().lamport(),
        1,
        "caught up after a's commit"
    );
    b.rollback().unwrap();
}

// ---- journal-authority stores (contract C2 replacement) -------------------

/// Native state of a journal-authority store, including the applied-head
/// receipt and the request index.
fn journal_native(store: &LadybugStore) -> (Snapshot, pim_core::authority::HeadId, usize) {
    (
        Snapshot {
            events: store.native_events().unwrap(),
            records: store.records().unwrap(),
            clocks: store.namespace_clocks().unwrap(),
            lamport: store.committed_lamport().unwrap(),
            commits: store.commits().unwrap().len(),
        },
        store.applied_head().unwrap(),
        store.applied_commands().unwrap().len(),
    )
}

#[test]
fn journal_materialization_is_one_native_transaction() {
    for persistent in [false, true] {
        let dir = tempfile::tempdir().unwrap();
        let store = if persistent {
            LadybugStore::create_journal_with_policy(dir.path().join("s"), &cfg(), policy())
                .unwrap()
        } else {
            LadybugStore::memory_journal_with_policy(&cfg(), policy()).unwrap()
        };
        let mut s = store.session(ReplicaId::new("r")).unwrap();
        let a = s
            .apply(
                &ns("local"),
                vec![Mutation::create("issue", props(json!({"tags": ["x"]})))],
            )
            .unwrap()
            .created[0];
        let committed = journal_native(&store);
        assert_eq!(committed.1, store.journal_head().unwrap());

        // A genuine native failure after every row of the command was
        // written: the authority keeps the command (committed, pending) and
        // NONE of its native rows — events, graph, clocks, commit row,
        // request index, applied receipt — become visible.
        store.inject_fault(Some(Fault::NativeStatementAfterWrites));
        s.begin().unwrap();
        s.apply(
            &ns("local"),
            vec![Mutation::on(a, Op::LabelAdd { label: "l".into() })],
        )
        .unwrap();
        s.apply(&ns("other"), vec![Mutation::create("issue", Props::new())])
            .unwrap();
        let outcome = s
            .commit_command(Some(("req", "d", &json!({"ok": true}))))
            .unwrap();
        store.inject_fault(None);
        let Some(pim_core::authority::CommandOutcome::CommittedPending { receipt, .. }) = outcome
        else {
            panic!("expected committed-pending, got {outcome:?}");
        };
        assert_eq!(store.journal_head().unwrap(), receipt.head);
        assert_eq!(journal_native(&store), committed, "partial native commit");

        // Catch-up applies the whole command at once, exactly once.
        store
            .try_catch_up(std::time::Duration::from_secs(5))
            .unwrap();
        let (snap, applied, rows) = journal_native(&store);
        assert_eq!(applied, receipt.head);
        assert_eq!(rows, committed.2 + 1);
        assert_eq!(snap.events.len(), committed.0.events.len() + 2);
        assert_eq!(snap.commits, committed.0.commits + 1);
        assert!(s.node(&a).unwrap().unwrap().labels.contains("l"));
        assert!(matches!(
            s.request_status("req").unwrap(),
            RequestStatus::Committed(_)
        ));
        let events = store.export().unwrap().events();
        assert_eq!(snap.events.len(), events.len());
        assert_eq!(store.records().unwrap(), reference(&events));
        store
            .try_catch_up(std::time::Duration::from_secs(5))
            .unwrap();
        assert_eq!(journal_native(&store).2, rows, "catch-up is idempotent");
    }
}
