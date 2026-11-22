//! query_write_memory_contract: write-path, memory and recovery contract of
//! the repaired Ladybug store (plan `ladybugdb-query-memory-repair`).
//!
//! This file is created by node `repair-recovery` and holds the recovery
//! cases only; node `repair-writes` adds the command working-set, batching,
//! checkpoint-scheduling and memory cases.
//!
//! Recovery cases (design D9):
//!
//! * post-commit checkpoint failure: a keyed command commits durably and the
//!   owner dies during the following checkpoint (genuine recovery-pending
//!   state, `common/pending.rs`); the reopen recovers it, the receipt
//!   resolves to committed and exact retries from concurrent clients replay
//!   it exactly once (nothing re-executed);
//! * recovery is bounded in space: the staging copy and every recovery
//!   artifact are removed (only envelope + database remain) and the
//!   recovered database is within 10% of a clean import of the same
//!   history (the pending store itself is mostly WAL, so it is not a size
//!   reference: a checkpointed file is legitimately larger);
//! * an unkeyed command whose outcome is unknown is never replayed; the
//!   recovered journal holds exactly one copy.
//!
//! A pool-exhaustion checkpoint failure is NOT reproduced here (the
//! diagnosis write/memory experiment cap is exhausted; x07/x11 capture
//! evidence covers it). Process death is not power loss.

#[path = "common/pending.rs"]
mod pending;

use pim_core::{ReplicaId, Transactional};
use pim_ladybug::{Fault, LadybugStore, RequestOutcome, RequestStatus};

const PENDING_CHILD: &str = "pending_child";

/// Child for the shared recovery-pending fixture (inert in a normal run).
#[test]
fn pending_child() {
    pending::pending_child_entry();
}

fn entries(p: &std::path::Path) -> Vec<String> {
    let mut v: Vec<String> = std::fs::read_dir(p)
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    v.sort();
    v
}

#[test]
fn durable_commit_with_interrupted_checkpoint_resolves_exactly_once() {
    let dir = tempfile::tempdir().unwrap();
    let path = pending::pending_copy(dir.path(), "store", PENDING_CHILD);
    let store = LadybugStore::open_detached(&path, &pending::cfg()).unwrap();
    assert!(pending::recovery_leftovers(&path).is_empty());
    let reference = dir.path().join("reference");
    LadybugStore::create_detached_from_events(
        &reference,
        &pending::cfg(),
        &store.export().unwrap().events(),
        |_| Ok(()),
    )
    .unwrap();
    // Checkpoint the recovered store so its file size is comparable.
    store.checkpoint().unwrap();
    assert_eq!(entries(&path), ["graph.lbug", "pim-store.json"]);
    let got = std::fs::metadata(path.join("graph.lbug")).unwrap().len();
    let want = std::fs::metadata(reference.join("graph.lbug"))
        .unwrap()
        .len();
    eprintln!("recovered db {got} B, clean import {want} B");
    assert!(
        got * 10 <= want * 11,
        "recovered db {got} B exceeds clean import {want} B by more than 10%"
    );
    let s = store.session(ReplicaId::new("check")).unwrap();
    let RequestStatus::Committed(receipt) = s.request_status("victim").unwrap() else {
        panic!("durable victim must resolve to committed")
    };
    drop(s);
    let before = store.export().unwrap().events().len();
    let outcomes: Vec<RequestOutcome> = std::thread::scope(|sc| {
        let hs: Vec<_> = (0..4)
            .map(|i| {
                let store = &store;
                sc.spawn(move || {
                    pending::command(store, &format!("c{i}"), "victim", pending::PER).unwrap()
                })
            })
            .collect();
        hs.into_iter().map(|h| h.join().unwrap()).collect()
    });
    for o in outcomes {
        match o {
            RequestOutcome::Replayed(r) => assert_eq!(r, receipt),
            other => panic!("durable command re-executed: {other:?}"),
        }
    }
    assert_eq!(store.export().unwrap().events().len(), before);
    assert!(store.verify().unwrap().mismatched.is_empty());
}

#[test]
fn unkeyed_unknown_outcome_is_never_replayed_across_recovery() {
    let dir = tempfile::tempdir().unwrap();
    let path = pending::pending_copy(dir.path(), "store", PENDING_CHILD);
    let base = {
        let store = LadybugStore::open_detached(&path, &pending::cfg()).unwrap();
        let base = store.export().unwrap().events().len();
        store.inject_fault(Some(Fault::LostCommitAck));
        let mut s = store.session(ReplicaId::new("u")).unwrap();
        s.begin().unwrap();
        s.apply(
            &pending::ns(),
            vec![pim_core::Mutation::create(
                "task",
                serde_json::from_value(serde_json::json!({"title": "unkeyed"})).unwrap(),
            )],
        )
        .unwrap();
        let e = s.commit_with(None).unwrap_err();
        assert_eq!(e.code(), "commit_unknown");
        assert!(e.reconciliation().unwrap().contains("NOT retried"));
        base
    };
    let store = LadybugStore::open_detached(&path, &pending::cfg()).unwrap();
    let events = store.export().unwrap().events();
    assert_eq!(events.len(), base + 1, "exactly one copy, no replay");
    assert!(store.verify().unwrap().mismatched.is_empty());
}
