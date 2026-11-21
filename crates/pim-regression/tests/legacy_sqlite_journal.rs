//! (Historical: moved from the retired `pim-sqlite` crate; runs against
//! the harness-only `pim_regression::legacy_sqlite` reference journal.)

use pim_regression::legacy_sqlite as pim_sqlite;
#[path = "legacy_sqlite_support/mod.rs"]
mod common;

use pim_core::ids::{Namespace, NodeId, ReplicaId};
use pim_core::{Error, Iota, Journal, MemoryJournal, Op, Store};
use pim_sqlite::SqliteJournal;

fn iota(lamport: u64, replica: &str, ns: &str) -> Iota {
    Iota {
        lamport,
        replica: ReplicaId::new(replica),
        at: 100,
        ns: Namespace::new(ns),
        target: NodeId::ZERO,
        by: None,
        op: Op::Reopen,
    }
}

/// Same mutation stream into a memory-backed and a sqlite-backed store
/// (file DB), then a cold rebuild of the sqlite file in a fresh store.
#[test]
fn rebuild_equivalence_memory_vs_sqlite_file() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("journal.sqlite");

    let mut mem = Store::new(MemoryJournal::new(), common::replica());
    let mut sql = Store::new(SqliteJournal::open(&path).unwrap(), common::replica());

    let created_mem = common::drive(&mut mem);
    let created_sql = common::drive(&mut sql);
    assert_eq!(created_mem, created_sql, "derived ids must match");

    // Projections are equal modulo wall-clock stamps.
    assert_eq!(
        common::normalized_nodes(mem.projection()),
        common::normalized_nodes(sql.projection())
    );
    assert!(!mem.projection().is_empty());
    assert_eq!(mem.clock().lamport(), sql.clock().lamport());

    // Journals carry the same iotas modulo `at`.
    let ns = common::ns();
    let mem_iotas: Vec<Iota> = mem
        .journal()
        .replay(&ns)
        .unwrap()
        .into_iter()
        .map(common::normalize_iota)
        .collect();
    let sql_iotas: Vec<Iota> = sql
        .journal()
        .replay(&ns)
        .unwrap()
        .into_iter()
        .map(common::normalize_iota)
        .collect();
    assert_eq!(mem_iotas, sql_iotas);

    // Cold rebuild from disk: exact equality with the live sqlite store.
    let live = sql.projection().clone();
    let live_lamport = sql.clock().lamport();
    drop(sql);
    let cold = Store::open(SqliteJournal::open(&path).unwrap(), common::replica()).unwrap();
    assert_eq!(cold.projection(), &live);
    assert_eq!(cold.clock().lamport(), live_lamport);
    assert_eq!(
        common::normalized_nodes(cold.projection()),
        common::normalized_nodes(mem.projection())
    );

    // A node closed in the stream is closed after the cold rebuild, and the
    // blocking edge survived.
    let a = cold.get(&created_sql.issue_a).unwrap();
    assert!(!a.is_open());
    assert!(
        a.edges_out
            .iter()
            .any(|e| e.ty == "blocks" && e.to == created_sql.issue_b)
    );
}

/// Exact (not normalized) equivalence: the memory journal's iotas are copied
/// byte-for-byte into sqlite, so the two projections must be identical, and
/// so must the projection rebuilt from the sqlite file by a fresh process.
#[test]
fn rebuild_equivalence_exact_from_copied_iotas() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("journal.sqlite");
    let ns = common::ns();

    let mut mem = Store::new(MemoryJournal::new(), common::replica());
    common::drive(&mut mem);
    let iotas = mem.journal().replay(&ns).unwrap();

    {
        let mut j = SqliteJournal::open(&path).unwrap();
        j.append(&ns, &iotas).unwrap();
        assert_eq!(j.replay(&ns).unwrap(), iotas);
    }

    let sql = Store::open(SqliteJournal::open(&path).unwrap(), common::replica()).unwrap();
    assert_eq!(sql.projection(), mem.projection());
    assert_eq!(sql.clock().lamport(), mem.clock().lamport());

    let mut rebuilt = sql;
    rebuilt.rebuild().unwrap();
    assert_eq!(rebuilt.projection(), mem.projection());
}

#[test]
fn append_is_transactional_on_duplicate_key() {
    let mut j = SqliteJournal::in_memory().unwrap();
    let ns = Namespace::new("local");
    j.append(&ns, &[iota(1, "a", "local"), iota(2, "a", "local")])
        .unwrap();
    let before = j.replay(&ns).unwrap();

    // Batch: two fresh keys around a duplicate of (1, "a").
    let err = j
        .append(
            &ns,
            &[
                iota(3, "a", "local"),
                iota(1, "a", "local"),
                iota(4, "a", "local"),
            ],
        )
        .unwrap_err();
    assert!(matches!(err, Error::Conflict(_)), "{err:?}");
    assert_eq!(j.replay(&ns).unwrap(), before);
    assert_eq!(j.len().unwrap(), 2);

    // A batch that duplicates itself is also rejected wholesale.
    let err = j
        .append(&ns, &[iota(9, "a", "local"), iota(9, "a", "local")])
        .unwrap_err();
    assert!(matches!(err, Error::Conflict(_)), "{err:?}");
    assert_eq!(j.replay(&ns).unwrap(), before);

    // The journal remains usable after a rolled-back batch.
    j.append(&ns, &[iota(3, "a", "local")]).unwrap();
    assert_eq!(j.len().unwrap(), 3);
}

#[test]
fn namespaces_are_separated() {
    let mut j = SqliteJournal::in_memory().unwrap();
    let a = Namespace::new("a");
    let b = Namespace::new("b");
    j.append(&a, &[iota(1, "r", "a"), iota(2, "r", "a")])
        .unwrap();
    j.append(&b, &[iota(1, "r", "b")]).unwrap();

    let from_a = j.replay(&a).unwrap();
    let from_b = j.replay(&b).unwrap();
    assert_eq!(from_a.len(), 2);
    assert_eq!(from_b.len(), 1);
    assert!(from_a.iter().all(|i| i.ns == a));
    assert!(from_b.iter().all(|i| i.ns == b));
    assert!(j.replay(&Namespace::new("nope")).unwrap().is_empty());

    // Same (lamport, replica) in different namespaces is not a conflict.
    j.append(&b, &[iota(2, "r", "b")]).unwrap();

    let names: Vec<String> = j
        .namespaces()
        .unwrap()
        .iter()
        .map(ToString::to_string)
        .collect();
    assert_eq!(names, vec!["a", "b"]);
}

#[test]
fn replay_orders_by_lamport_then_replica() {
    let mut j = SqliteJournal::in_memory().unwrap();
    let ns = Namespace::new("local");
    j.append(&ns, &[iota(3, "a", "local"), iota(1, "b", "local")])
        .unwrap();
    j.append(&ns, &[iota(2, "z", "local")]).unwrap();
    j.append(&ns, &[iota(1, "a", "local"), iota(2, "B", "local")])
        .unwrap();

    let got: Vec<(u64, String)> = j
        .replay(&ns)
        .unwrap()
        .iter()
        .map(|i| (i.lamport, i.replica.to_string()))
        .collect();
    assert_eq!(
        got,
        vec![
            (1, "a".into()),
            (1, "b".into()),
            (2, "B".into()),
            (2, "z".into()),
            (3, "a".into()),
        ]
    );

    // Same order the reference MemoryJournal produces.
    let mut m = MemoryJournal::new();
    m.append(&ns, &j.replay(&ns).unwrap()).unwrap();
    assert_eq!(m.replay(&ns).unwrap(), j.replay(&ns).unwrap());
}

#[test]
fn file_db_uses_wal_and_persists_schema_version() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("j.sqlite");
    let j = SqliteJournal::open(&path).unwrap();
    let mode: String = j
        .connection()
        .query_row("PRAGMA journal_mode", [], |r| r.get(0))
        .unwrap();
    assert_eq!(mode.to_lowercase(), "wal");
    let fk: i64 = j
        .connection()
        .query_row("PRAGMA foreign_keys", [], |r| r.get(0))
        .unwrap();
    assert_eq!(fk, 1);
    assert_eq!(j.schema_version().unwrap(), pim_sqlite::SCHEMA_VERSION);
    drop(j);
    let again = SqliteJournal::open(&path).unwrap();
    assert_eq!(again.schema_version().unwrap(), pim_sqlite::SCHEMA_VERSION);
}
