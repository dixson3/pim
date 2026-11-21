//! Plan edn-native-pim P4: the additive SQLite APIs. Verbatim restore with
//! the C11.5 destination comparison in one transaction (C9.6, C11.2), and
//! the `BEGIN IMMEDIATE` write transaction (C10.5). Destinations that must
//! be unchanged are compared byte-for-byte after every handle is closed.

//! (Historical: moved from the retired `pim-sqlite` crate; runs against
//! the harness-only `pim_regression::legacy_sqlite` reference journal.)

use pim_regression::legacy_sqlite as pim_sqlite;

use std::path::Path;
use std::sync::{Arc, Barrier};
use std::time::Duration;

use pim_core::ids::{ActorId, Namespace, NodeId, ReplicaId};
use pim_core::{Error, Iota, Journal, Op};
use pim_sqlite::{RestoreOutcome, RestoreSection, SqliteJournal};

fn iota(ns: &str, lamport: u64, replica: &str, body: &str) -> Iota {
    Iota {
        lamport,
        replica: ReplicaId::new(replica),
        at: 1_700_000_000_000 + lamport as i64,
        ns: Namespace::new(ns),
        target: NodeId::ZERO,
        by: Some(ActorId::new("t")),
        op: Op::Comment { body: body.into() },
    }
}

fn section(ns: &str, iotas: Vec<Iota>) -> RestoreSection {
    RestoreSection {
        ns: Namespace::new(ns),
        iotas,
    }
}

/// A two-namespace instance-like set.
fn set() -> Vec<RestoreSection> {
    vec![
        section(
            "_config",
            vec![iota("_config", 1, "r", "a"), iota("_config", 2, "r", "b")],
        ),
        section(
            "plan",
            vec![iota("plan", 3, "r", "c"), iota("plan", 4, "r", "d")],
        ),
    ]
}

fn all(j: &SqliteJournal) -> Vec<Iota> {
    j.namespaces()
        .unwrap()
        .iter()
        .flat_map(|n| j.replay(n).unwrap())
        .collect()
}

/// Main database bytes plus the names of any sidecar files, read with no
/// handle open.
fn snapshot(path: &Path) -> (Vec<u8>, Vec<String>) {
    let dir = path.parent().unwrap();
    let stem = path.file_name().unwrap().to_str().unwrap().to_string();
    let mut side: Vec<String> = std::fs::read_dir(dir)
        .unwrap()
        .filter_map(|e| e.unwrap().file_name().into_string().ok())
        .filter(|n| n.starts_with(&stem) && *n != stem)
        .collect();
    side.sort();
    (std::fs::read(path).unwrap(), side)
}

fn new_store(dir: &Path, name: &str) -> std::path::PathBuf {
    let p = dir.join(name);
    drop(SqliteJournal::create_new(&p).unwrap());
    p
}

#[test]
fn restore_into_empty_store_is_verbatim_and_one_transaction() {
    let dir = tempfile::tempdir().unwrap();
    let p = new_store(dir.path(), "a.db");
    let mut j = SqliteJournal::open_existing(&p).unwrap();
    let out = j.restore(&set()).unwrap();
    assert_eq!(out, RestoreOutcome::Restored { iotas: 4 });
    drop(j);
    let j = SqliteJournal::open_existing(&p).unwrap();
    let want: Vec<Iota> = set().into_iter().flat_map(|s| s.iotas).collect();
    assert_eq!(all(&j), want, "stamps, at, by and op exactly as given");
}

#[test]
fn restore_destination_states() {
    let dir = tempfile::tempdir().unwrap();
    let p = new_store(dir.path(), "a.db");
    SqliteJournal::open_existing(&p)
        .unwrap()
        .restore(&set())
        .unwrap();

    // (c) identical set → already_restored, no write.
    let before = snapshot(&p);
    let out = SqliteJournal::open_existing(&p)
        .unwrap()
        .restore(&set())
        .unwrap();
    assert_eq!(out, RestoreOutcome::AlreadyRestored);
    assert_eq!(snapshot(&p), before);

    // (d) proper subset, superset and disjoint → not empty, no write.
    let mut subset = set();
    subset[1].iotas.pop();
    let mut superset = set();
    superset[1].iotas.push(iota("plan", 5, "r", "e"));
    let disjoint = vec![section("other", vec![iota("other", 1, "z", "x")])];
    for s in [subset, superset, disjoint] {
        let out = SqliteJournal::open_existing(&p)
            .unwrap()
            .restore(&s)
            .unwrap();
        assert_eq!(out, RestoreOutcome::NotEmpty { iotas: 4 });
        assert_eq!(snapshot(&p), before);
    }

    // (b) a shared stamp with different content → conflict, even when the
    // set is also a superset (b takes precedence over d).
    let mut changed = set();
    changed[1].iotas[1].op = Op::Comment {
        body: "tampered".into(),
    };
    changed[1].iotas.push(iota("plan", 5, "r", "e"));
    let out = SqliteJournal::open_existing(&p)
        .unwrap()
        .restore(&changed)
        .unwrap();
    assert_eq!(
        out,
        RestoreOutcome::Conflict {
            ns: Namespace::new("plan"),
            lamport: 4,
            replica: ReplicaId::new("r"),
        }
    );
    assert_eq!(snapshot(&p), before);

    // `at` is content: a changed `at` on a shared stamp is a conflict too.
    let mut at = set();
    at[0].iotas[0].at += 1;
    let out = SqliteJournal::open_existing(&p)
        .unwrap()
        .restore(&at)
        .unwrap();
    assert!(matches!(out, RestoreOutcome::Conflict { lamport: 1, .. }));
    assert_eq!(snapshot(&p), before);
}

#[test]
fn restore_refuses_malformed_sets_before_any_write() {
    let dir = tempfile::tempdir().unwrap();
    let p = new_store(dir.path(), "a.db");
    let before = snapshot(&p);
    let mut unordered = set();
    unordered[1].iotas.swap(0, 1);
    let mut wrong_ns = set();
    wrong_ns[1].iotas[0].ns = Namespace::new("_config");
    let mut twice = set();
    twice.push(section("plan", vec![iota("plan", 9, "r", "z")]));
    let mut dup_stamp = set();
    dup_stamp[1].iotas[1].lamport = 3;
    for s in [unordered, wrong_ns, twice, dup_stamp] {
        let e = SqliteJournal::open_existing(&p)
            .unwrap()
            .restore(&s)
            .unwrap_err();
        assert!(matches!(e, Error::InvalidArgs(_)), "{e:?}");
        assert_eq!(snapshot(&p), before);
    }
}

#[test]
fn interrupted_restore_rolls_back() {
    let dir = tempfile::tempdir().unwrap();
    let p = new_store(dir.path(), "a.db");
    let before = snapshot(&p);
    let e = SqliteJournal::open_existing(&p)
        .unwrap()
        .restore_with(&set(), || Err(Error::Internal("injected".into())))
        .unwrap_err();
    assert!(matches!(e, Error::Internal(m) if m == "injected"));
    assert_eq!(snapshot(&p), before, "destination unchanged");
    assert!(
        SqliteJournal::open_existing(&p)
            .unwrap()
            .is_empty()
            .unwrap()
    );
}

#[test]
fn write_transaction_commits_only_on_ok() {
    let dir = tempfile::tempdir().unwrap();
    let p = new_store(dir.path(), "a.db");
    let ns = Namespace::new("plan");
    let mut j = SqliteJournal::open_existing(&p).unwrap();
    let e = j
        .write_transaction(|tx| {
            tx.append(&ns, &[iota("plan", 1, "r", "a")])?;
            assert_eq!(tx.replay(&ns)?.len(), 1, "own appends are visible");
            Err::<(), _>(Error::Conflict("no".into()))
        })
        .unwrap_err();
    assert!(matches!(e, Error::Conflict(_)));
    assert!(j.is_empty().unwrap());
    // A failed append inside the transaction is undone alone (savepoint).
    let n = j
        .write_transaction(|tx| {
            tx.append(&ns, &[iota("plan", 1, "r", "a")])?;
            let dup = tx.append(&ns, &[iota("plan", 2, "r", "b"), iota("plan", 1, "r", "a")]);
            assert!(matches!(dup, Err(Error::Conflict(_))));
            assert_eq!(tx.appended(), 1);
            tx.len()
        })
        .unwrap();
    assert_eq!(n, 1);
    assert_eq!(j.replay(&ns).unwrap(), vec![iota("plan", 1, "r", "a")]);
}

/// C10.5: while one handle holds a write transaction, another handle on
/// the same file cannot start one (it waits, then `db_busy`); after commit
/// it sees the first handle's append in its catch-up replay.
#[test]
fn write_transactions_on_separate_handles_serialize() {
    let dir = tempfile::tempdir().unwrap();
    let p = new_store(dir.path(), "a.db");
    let ns = Namespace::new("plan");
    let held = Arc::new(Barrier::new(2));
    let release = Arc::new(Barrier::new(2));
    let (p2, h2, r2) = (p.clone(), held.clone(), release.clone());
    let holder = std::thread::spawn(move || {
        let mut j = SqliteJournal::open_existing(&p2).unwrap();
        j.write_transaction(|tx| {
            tx.append(&Namespace::new("plan"), &[iota("plan", 1, "a", "first")])?;
            h2.wait();
            r2.wait();
            Ok(())
        })
        .unwrap();
    });
    held.wait();
    let mut other = SqliteJournal::open_existing(&p).unwrap();
    other.set_busy_timeout(Duration::from_millis(50)).unwrap();
    let e = other.write_transaction(|_| Ok(())).unwrap_err();
    assert!(matches!(e, Error::DbBusy(_)), "{e:?}");
    release.wait();
    holder.join().unwrap();
    other.set_busy_timeout(Duration::from_secs(5)).unwrap();
    let seen = other
        .write_transaction(|tx| Ok(tx.replay(&ns)?.len()))
        .unwrap();
    assert_eq!(seen, 1);
}

/// C10.5: N handles each run "catch-up replay → refuse if already claimed
/// → append the claim" concurrently. Exactly one claim is ever written.
#[test]
fn concurrent_check_then_append_has_exactly_one_winner() {
    for round in 0..5 {
        let dir = tempfile::tempdir().unwrap();
        let p = new_store(dir.path(), "a.db");
        let n = 6;
        let go = Arc::new(Barrier::new(n));
        // Handles are admitted one at a time (concurrent admission of one
        // file is not what this test is about), then contend for writes.
        let journals: Vec<SqliteJournal> = (0..n)
            .map(|_| {
                let j = SqliteJournal::open_existing(&p).unwrap();
                j.set_busy_timeout(Duration::from_secs(10)).unwrap();
                j
            })
            .collect();
        let handles: Vec<_> = journals
            .into_iter()
            .enumerate()
            .map(|(k, mut j)| {
                let go = go.clone();
                std::thread::spawn(move || {
                    go.wait();
                    j.write_transaction(|tx| {
                        let ns = Namespace::new("plan");
                        if !tx.replay(&ns)?.is_empty() {
                            return Err(Error::Conflict("already claimed".into()));
                        }
                        std::thread::sleep(Duration::from_millis(5));
                        tx.append(&ns, &[iota("plan", 1, &format!("w{k}"), "claim")])
                    })
                })
            })
            .collect();
        let results: Vec<_> = handles.into_iter().map(|h| h.join().unwrap()).collect();
        let wins = results.iter().filter(|r| r.is_ok()).count();
        assert_eq!(wins, 1, "round {round}: {results:?}");
        assert!(
            results
                .iter()
                .filter_map(|r| r.as_ref().err())
                .all(|e| matches!(e, Error::Conflict(_))),
            "{results:?}"
        );
        let j = SqliteJournal::open_existing(&p).unwrap();
        assert_eq!(j.len().unwrap(), 1);
    }
}

/// Concurrent admission of one file: plain `open_existing` may refuse with
/// the transient "changed during admission" (nothing modified);
/// `open_existing_waiting` retries only that refusal, so every concurrent
/// writer is admitted.
#[test]
fn open_existing_waiting_admits_concurrent_openers() {
    for round in 0..5 {
        let dir = tempfile::tempdir().unwrap();
        let p = new_store(dir.path(), "a.db");
        let n = 8;
        let go = Arc::new(Barrier::new(n));
        let handles: Vec<_> = (0..n)
            .map(|_| {
                let (p, go) = (p.clone(), go.clone());
                std::thread::spawn(move || {
                    go.wait();
                    SqliteJournal::open_existing_waiting(&p, Duration::from_secs(10))
                        .map(|j| j.len().unwrap())
                })
            })
            .collect();
        for h in handles {
            assert_eq!(h.join().unwrap().unwrap(), 0, "round {round}");
        }
    }
    // Other refusals are immediate, not retried.
    let dir = tempfile::tempdir().unwrap();
    let junk = dir.path().join("junk.db");
    std::fs::write(&junk, b"not sqlite").unwrap();
    let t = std::time::Instant::now();
    let e = SqliteJournal::open_existing_waiting(&junk, Duration::from_secs(5)).unwrap_err();
    assert!(t.elapsed() < Duration::from_secs(2), "{e:?}");
    assert_eq!(std::fs::read(&junk).unwrap(), b"not sqlite");
    let e =
        SqliteJournal::open_existing_waiting(dir.path().join("absent.db"), Duration::from_secs(5))
            .unwrap_err();
    assert!(matches!(e, Error::NotFound(_)));
}

/// The retry predicate matches the exact admission-race refusal for this
/// store, never a substring of the path: a refusal (an empty file is
/// `Unsupported`) for a path whose directory name contains the phrase is
/// returned at once, not retried until the deadline.
#[test]
fn open_existing_waiting_does_not_match_the_phrase_in_a_path() {
    let dir = tempfile::tempdir().unwrap();
    let sub = dir
        .path()
        .join("x changed during admission; refused without modification");
    std::fs::create_dir(&sub).unwrap();
    let empty = sub.join("store.db");
    std::fs::write(&empty, b"").unwrap();
    let t = std::time::Instant::now();
    let e = SqliteJournal::open_existing_waiting(&empty, Duration::from_secs(5)).unwrap_err();
    assert!(
        matches!(&e, Error::Unsupported(m) if m.contains("changed during admission")),
        "{e:?}"
    );
    assert!(
        t.elapsed() < Duration::from_secs(1),
        "not retried: {:?}",
        t.elapsed()
    );
    assert_eq!(std::fs::read(&empty).unwrap(), b"");
    // A real store in that directory still opens.
    let p = new_store(&sub, "real.db");
    SqliteJournal::open_existing_waiting(&p, Duration::from_secs(5)).unwrap();
}
