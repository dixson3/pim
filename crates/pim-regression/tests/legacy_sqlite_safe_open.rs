//! plan-013 C1–C3 / C5: safe SQLite opening (#17/#18) and the cross-phase
//! unknown-typed-field case shared with #21.
//!
//! Every refusal case snapshots the WHOLE directory (main database plus any
//! `-wal` / `-shm` / `-journal` sidecars) before the open attempt and again
//! after every handle has been dropped, and requires byte-identical contents
//! and identical membership. Error text alone is never accepted as evidence.
//!
//! These tests use only the long-standing public API (`SqliteJournal::open`,
//! `in_memory`, `Store::open`), so on published code they compile and fail
//! for the semantic defect (adoption, stamping, DDL, journal-mode
//! conversion, recovery), not for a missing symbol.
//!
//! All stores are owned temporary directories; no operator data is touched.

//! (Historical: moved from the retired `pim-sqlite` crate; runs against
//! the harness-only `pim_regression::legacy_sqlite` reference journal.)

use pim_regression::legacy_sqlite as pim_sqlite;

#[path = "legacy_sqlite_support/mod.rs"]
mod common;

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use pim_core::ids::Namespace;
use pim_core::{Error, Iota, Journal, NodeId, Op, ReplicaId, Store};
use pim_sqlite::SqliteJournal;
use rusqlite::{Connection, OpenFlags};

// ---------------------------------------------------------------- helpers

/// Full directory snapshot: file name → bytes.
fn snapshot(dir: &Path) -> BTreeMap<String, Vec<u8>> {
    let mut out = BTreeMap::new();
    for e in std::fs::read_dir(dir).unwrap() {
        let e = e.unwrap();
        if e.file_type().unwrap().is_file() {
            out.insert(
                e.file_name().to_string_lossy().into_owned(),
                std::fs::read(e.path()).unwrap(),
            );
        }
    }
    out
}

fn describe(s: &BTreeMap<String, Vec<u8>>) -> Vec<(String, usize)> {
    s.iter().map(|(k, v)| (k.clone(), v.len())).collect()
}

fn sidecars(path: &Path) -> Vec<String> {
    ["-wal", "-shm", "-journal"]
        .iter()
        .filter_map(|s| {
            let p = PathBuf::from(format!("{}{s}", path.display()));
            p.exists().then(|| s.to_string())
        })
        .collect()
}

#[derive(Clone, Copy, Debug)]
enum Mode {
    /// Rollback-journal (DELETE) mode, no sidecars.
    Delete,
    /// WAL header in the main file, cleanly closed, no sidecars.
    WalClosed,
}

/// Raw writable connection that never creates.
fn raw(path: &Path) -> Connection {
    Connection::open_with_flags(
        path,
        OpenFlags::SQLITE_OPEN_READ_WRITE | OpenFlags::SQLITE_OPEN_NO_MUTEX,
    )
    .unwrap()
}

fn set_mode(path: &Path, mode: Mode) {
    let c = raw(path);
    let m = match mode {
        Mode::Delete => "DELETE",
        Mode::WalClosed => "WAL",
    };
    let got: String = c
        .query_row(&format!("PRAGMA journal_mode={m}"), [], |r| r.get(0))
        .unwrap();
    assert_eq!(got.to_ascii_uppercase(), m, "setup: journal_mode");
    drop(c);
    assert!(
        sidecars(path).is_empty(),
        "setup left sidecars: {:?}",
        sidecars(path)
    );
}

/// A valid current store written by the real production writer.
fn valid_store(dir: &Path, mode: Mode) -> PathBuf {
    let path = dir.join("pim.db");
    {
        let mut s = Store::new(SqliteJournal::open(&path).unwrap(), common::replica());
        common::drive(&mut s);
    }
    set_mode(&path, mode);
    path
}

/// Apply raw SQL to a closed store, then restore the requested closed mode.
fn mutate(path: &Path, mode: Mode, sql: &str) {
    set_mode(path, Mode::Delete);
    raw(path).execute_batch(sql).unwrap();
    set_mode(path, mode);
}

/// Open through the production backend AND fold through the production
/// store, so admission and replay/decoding refusal are both observed.
fn production_open(path: &Path) -> Result<(), Error> {
    let j = SqliteJournal::open(path)?;
    let s = Store::open(j, common::replica())?;
    drop(s);
    Ok(())
}

/// Require refusal and byte-identical directory contents after drop.
#[track_caller]
fn assert_refused_preserved(path: &Path, case: &str) -> Error {
    let dir = path.parent().unwrap();
    let before = snapshot(dir);
    let res = production_open(path);
    let after = snapshot(dir);
    let err = match res {
        Err(e) => e,
        Ok(()) => panic!(
            "{case}: existing input was ADMITTED; before={:?} after={:?}",
            describe(&before),
            describe(&after)
        ),
    };
    assert_eq!(
        describe(&before),
        describe(&after),
        "{case}: refused ({err}) but directory membership/sizes changed"
    );
    assert!(
        before == after,
        "{case}: refused ({err}) but protected bytes changed"
    );
    err
}

/// Require Unsupported (not corruption) refusal plus preservation.
#[track_caller]
fn assert_unsupported_preserved(path: &Path, case: &str) {
    let err = assert_refused_preserved(path, case);
    assert!(
        matches!(err, Error::Unsupported(_)),
        "{case}: sidecar state must be reported unsupported, got {err:?}"
    );
}

fn nodes_of(path: &Path) -> Vec<pim_core::Node> {
    let s = Store::open(SqliteJournal::open(path).unwrap(), common::replica()).unwrap();
    common::normalized_nodes(s.projection())
}

/// Reference projection computed from a pristine copy of the same fixture.
fn reference_nodes() -> Vec<pim_core::Node> {
    let d = tempfile::tempdir().unwrap();
    let mut s = Store::new(
        SqliteJournal::open(d.path().join("ref.db")).unwrap(),
        common::replica(),
    );
    common::drive(&mut s);
    common::normalized_nodes(s.projection())
}

// ------------------------------------------------- supported (must stay)

#[test]
fn absent_path_is_created_and_reopens() {
    let d = tempfile::tempdir().unwrap();
    let p = d.path().join("new.db");
    {
        let j = SqliteJournal::open(&p).unwrap();
        assert_eq!(j.schema_version().unwrap(), pim_sqlite::SCHEMA_VERSION);
    }
    assert!(p.exists());
    let j = SqliteJournal::open(&p).unwrap();
    assert!(j.is_empty().unwrap());
}

#[test]
fn absent_parent_is_not_created_by_open() {
    let d = tempfile::tempdir().unwrap();
    let p = d.path().join("missing-dir").join("x.db");
    assert!(SqliteJournal::open(&p).is_err());
    assert!(!d.path().join("missing-dir").exists());
}

#[test]
fn memory_is_supported() {
    let mut j = SqliteJournal::in_memory().unwrap();
    let mut s = Store::new(SqliteJournal::in_memory().unwrap(), common::replica());
    common::drive(&mut s);
    assert!(j.is_empty().unwrap());
    j.append(&Namespace::new("x"), &[]).unwrap();
}

#[test]
fn clean_valid_wal_store_reopens_without_authoritative_change() {
    let d = tempfile::tempdir().unwrap();
    let p = valid_store(d.path(), Mode::WalClosed);
    let main_before = std::fs::read(&p).unwrap();
    assert_eq!(nodes_of(&p), reference_nodes());
    assert_eq!(
        std::fs::read(&p).unwrap(),
        main_before,
        "main DB changed by a read-only use"
    );
    assert!(
        sidecars(&p).is_empty(),
        "clean reopen left sidecars {:?}",
        sidecars(&p)
    );
    // Still writable after admission.
    let mut s = Store::open(SqliteJournal::open(&p).unwrap(), common::replica()).unwrap();
    s.apply(
        &common::ns(),
        vec![pim_core::Mutation::create("issue", Default::default())],
    )
    .unwrap();
}

#[test]
fn clean_valid_delete_store_is_admitted_with_data_intact() {
    let d = tempfile::tempdir().unwrap();
    let p = valid_store(d.path(), Mode::Delete);
    assert_eq!(nodes_of(&p), reference_nodes());
    assert_eq!(nodes_of(&p), reference_nodes(), "second reopen");
}

#[test]
fn valid_multi_namespace_store_reopens() {
    let d = tempfile::tempdir().unwrap();
    let p = d.path().join("multi.db");
    let mk = |ns: &str, l: u64| Iota {
        lamport: l,
        replica: ReplicaId::new("r"),
        at: 1,
        ns: Namespace::new(ns),
        target: NodeId::ZERO,
        by: None,
        op: Op::Comment {
            body: format!("{ns}-{l}"),
        },
    };
    {
        let mut j = SqliteJournal::open(&p).unwrap();
        j.append(&Namespace::new("a"), &[mk("a", 1), mk("a", 2)])
            .unwrap();
        j.append(&Namespace::new("b"), &[mk("b", 1)]).unwrap();
    }
    for mode in [Mode::Delete, Mode::WalClosed] {
        set_mode(&p, mode);
        let j = SqliteJournal::open(&p).unwrap();
        assert_eq!(
            j.replay(&Namespace::new("a")).unwrap(),
            vec![mk("a", 1), mk("a", 2)]
        );
        assert_eq!(j.replay(&Namespace::new("b")).unwrap(), vec![mk("b", 1)]);
    }
}

#[test]
fn harmless_extra_table_and_column_are_admitted() {
    let d = tempfile::tempdir().unwrap();
    let p = valid_store(d.path(), Mode::WalClosed);
    mutate(
        &p,
        Mode::WalClosed,
        "CREATE TABLE app_extra (x TEXT); INSERT INTO app_extra VALUES ('keep');
         ALTER TABLE iota ADD COLUMN extra TEXT;",
    );
    assert_eq!(nodes_of(&p), reference_nodes());
    let mut j = SqliteJournal::open(&p).unwrap();
    j.append(
        &Namespace::new("z"),
        &[Iota {
            lamport: 1,
            replica: ReplicaId::new("r"),
            at: 1,
            ns: Namespace::new("z"),
            target: NodeId::ZERO,
            by: None,
            op: Op::Reopen,
        }],
    )
    .unwrap();
    let kept: String = j
        .connection()
        .query_row("SELECT x FROM app_extra", [], |r| r.get(0))
        .unwrap();
    assert_eq!(kept, "keep");
}

#[test]
fn missing_performance_index_is_admitted_and_not_recreated() {
    let d = tempfile::tempdir().unwrap();
    let p = valid_store(d.path(), Mode::Delete);
    mutate(&p, Mode::Delete, "DROP INDEX iota_ns_target;");
    assert_eq!(nodes_of(&p), reference_nodes());
    let c = Connection::open_with_flags(&p, OpenFlags::SQLITE_OPEN_READ_ONLY).unwrap();
    let n: i64 = c
        .query_row(
            "SELECT COUNT(*) FROM sqlite_master WHERE type='index' AND name='iota_ns_target'",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(n, 0, "existing admission must not create the index");
}

// ------------------------------- C1: ambiguous / foreign existing input

#[test]
fn zero_byte_existing_file_is_refused_not_adopted() {
    // Also the deterministic "competing creation lost" schedule: a winner
    // has created the path but not yet initialised it.
    let d = tempfile::tempdir().unwrap();
    let p = d.path().join("pim.db");
    std::fs::write(&p, b"").unwrap();
    assert_refused_preserved(&p, "zero-byte");
    assert_eq!(std::fs::metadata(&p).unwrap().len(), 0);
}

#[test]
fn schema_empty_sqlite_file_is_refused() {
    let d = tempfile::tempdir().unwrap();
    let p = d.path().join("pim.db");
    {
        let c = Connection::open(&p).unwrap();
        c.execute_batch("CREATE TABLE t(a); DROP TABLE t;").unwrap();
    }
    assert!(std::fs::metadata(&p).unwrap().len() > 0, "setup");
    assert_refused_preserved(&p, "schema-empty sqlite");
}

#[test]
fn foreign_populated_database_is_refused() {
    let d = tempfile::tempdir().unwrap();
    let p = d.path().join("pim.db");
    {
        let c = Connection::open(&p).unwrap();
        c.execute_batch("CREATE TABLE notes(x TEXT); INSERT INTO notes VALUES ('mine');")
            .unwrap();
    }
    assert_refused_preserved(&p, "foreign");
}

#[test]
fn non_sqlite_bytes_are_refused() {
    let d = tempfile::tempdir().unwrap();
    let p = d.path().join("pim.db");
    std::fs::write(&p, b"definitely not sqlite, just text").unwrap();
    assert_refused_preserved(&p, "non-sqlite");
}

// --------------------------------------------- C2: version recognition

#[test]
fn d18_valid_writer_then_metadata_removal_is_refused_without_restamp() {
    for mode in [Mode::Delete, Mode::WalClosed] {
        let d = tempfile::tempdir().unwrap();
        let p = valid_store(d.path(), mode);
        mutate(&p, mode, "DELETE FROM meta WHERE key = 'schema_version';");
        assert_refused_preserved(&p, &format!("D18 missing version row {mode:?}"));
    }
}

#[test]
fn missing_meta_table_is_refused() {
    for mode in [Mode::Delete, Mode::WalClosed] {
        let d = tempfile::tempdir().unwrap();
        let p = valid_store(d.path(), mode);
        mutate(&p, mode, "DROP TABLE meta;");
        assert_refused_preserved(&p, &format!("missing meta {mode:?}"));
    }
}

#[test]
fn metadata_only_store_without_journal_is_refused() {
    let d = tempfile::tempdir().unwrap();
    let p = d.path().join("pim.db");
    {
        let c = Connection::open(&p).unwrap();
        c.execute_batch(
            "CREATE TABLE meta (key TEXT PRIMARY KEY, value TEXT);
             INSERT INTO meta VALUES ('schema_version', '1');",
        )
        .unwrap();
    }
    assert_refused_preserved(&p, "meta-only");
}

/// Replace `meta` by a table without a key constraint holding `rows`.
fn loose_meta(rows: &str) -> String {
    format!(
        "DROP TABLE meta; CREATE TABLE meta (key TEXT, value TEXT);
         INSERT INTO meta (key, value) VALUES {rows};"
    )
}

#[test]
fn duplicate_version_rows_are_refused() {
    for (case, rows) in [
        (
            "equal duplicates",
            "('schema_version','1'),('schema_version','1')",
        ),
        (
            "conflicting 1 then 999",
            "('schema_version','1'),('schema_version','999')",
        ),
    ] {
        let d = tempfile::tempdir().unwrap();
        let p = valid_store(d.path(), Mode::Delete);
        mutate(&p, Mode::Delete, &loose_meta(rows));
        assert_refused_preserved(&p, case);
    }
}

#[test]
fn malformed_and_unsupported_version_values_are_refused_unchanged() {
    let values: &[(&str, &str)] = &[
        ("NULL", "NULL"),
        ("BLOB '1'", "X'31'"),
        ("empty", "''"),
        ("whitespace", "' 1'"),
        ("trailing space", "'1 '"),
        ("leading zero", "'01'"),
        ("signed", "'+1'"),
        ("decimal", "'1.0'"),
        ("negative", "'-1'"),
        ("nonnumeric", "'one'"),
        ("huge", "'99999999999999999999999'"),
        ("old 0", "'0'"),
        ("future 2", "'2'"),
        ("future 999", "'999'"),
    ];
    for mode in [Mode::Delete, Mode::WalClosed] {
        for (case, v) in values {
            let d = tempfile::tempdir().unwrap();
            let p = valid_store(d.path(), mode);
            mutate(
                &p,
                mode,
                &format!("UPDATE meta SET value = {v} WHERE key = 'schema_version';"),
            );
            assert_refused_preserved(&p, &format!("version {case} {mode:?}"));
        }
    }
}

// --------------------------------- C2: minimum required journal structure

const IOTA_COPY: &str =
    "INSERT INTO iota_new SELECT ns, lamport, replica, at, target, by, op FROM iota;
     DROP TABLE iota; ALTER TABLE iota_new RENAME TO iota;";

#[test]
fn malformed_required_structures_are_refused_unchanged() {
    let cases: Vec<(&str, String)> = vec![
        (
            "renamed journal",
            "ALTER TABLE iota RENAME TO iota_old;".into(),
        ),
        (
            "missing by column",
            "CREATE TABLE iota_new (ns TEXT NOT NULL, lamport INTEGER NOT NULL,
               replica TEXT NOT NULL, at INTEGER NOT NULL, target TEXT NOT NULL,
               op TEXT NOT NULL, PRIMARY KEY (ns, lamport, replica));
             INSERT INTO iota_new SELECT ns, lamport, replica, at, target, op FROM iota;
             DROP TABLE iota; ALTER TABLE iota_new RENAME TO iota;"
                .into(),
        ),
        (
            "primary key order",
            format!(
                "CREATE TABLE iota_new (ns TEXT NOT NULL, lamport INTEGER NOT NULL,
                   replica TEXT NOT NULL, at INTEGER NOT NULL, target TEXT NOT NULL,
                   by TEXT, op TEXT NOT NULL, PRIMARY KEY (lamport, ns, replica)); {IOTA_COPY}"
            ),
        ),
        (
            "no primary key",
            format!(
                "CREATE TABLE iota_new (ns TEXT NOT NULL, lamport INTEGER NOT NULL,
                   replica TEXT NOT NULL, at INTEGER NOT NULL, target TEXT NOT NULL,
                   by TEXT, op TEXT NOT NULL); {IOTA_COPY}"
            ),
        ),
        (
            "nullable op",
            format!(
                "CREATE TABLE iota_new (ns TEXT NOT NULL, lamport INTEGER NOT NULL,
                   replica TEXT NOT NULL, at INTEGER NOT NULL, target TEXT NOT NULL,
                   by TEXT, op TEXT, PRIMARY KEY (ns, lamport, replica)); {IOTA_COPY}"
            ),
        ),
        (
            "lamport text affinity",
            format!(
                "CREATE TABLE iota_new (ns TEXT NOT NULL, lamport TEXT NOT NULL,
                   replica TEXT NOT NULL, at INTEGER NOT NULL, target TEXT NOT NULL,
                   by TEXT, op TEXT NOT NULL, PRIMARY KEY (ns, lamport, replica)); {IOTA_COPY}"
            ),
        ),
        (
            "journal is a view",
            "ALTER TABLE iota RENAME TO iota_data;
             CREATE VIEW iota AS SELECT * FROM iota_data;"
                .into(),
        ),
        (
            "meta key not primary key",
            loose_meta("('schema_version','1')"),
        ),
    ];
    for mode in [Mode::Delete, Mode::WalClosed] {
        for (case, sql) in &cases {
            let d = tempfile::tempdir().unwrap();
            let p = valid_store(d.path(), mode);
            mutate(&p, mode, sql);
            assert_refused_preserved(&p, &format!("{case} {mode:?}"));
        }
    }
}

// ------------------- C3 / ESC-004: WAL/SHM subcase and hot rollback journal
//
// Operator decision ESC-004 ("Admit tested WAL subcase"): with `-wal` /
// `-shm` and NO `-journal`, admission validates through an ordinary
// READ_ONLY non-creating connection. Authoritative bytes — the main DB and
// any existing WAL — must be byte-identical after a refusal (taken after
// every handle is dropped). Derived coordination state is NOT hidden: the
// `-shm` change and any newly created empty `-wal` are classified, asserted
// against the expected set and printed (run with --nocapture to record).
// A rollback `-journal` stays refused Unsupported with the whole directory
// unchanged.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Aux {
    Absent,
    Unchanged,
    Created,
    Modified,
    Removed,
}

fn classify(before: Option<&Vec<u8>>, after: Option<&Vec<u8>>) -> Aux {
    match (before, after) {
        (None, None) => Aux::Absent,
        (None, Some(_)) => Aux::Created,
        (Some(_), None) => Aux::Removed,
        (Some(x), Some(y)) if x == y => Aux::Unchanged,
        _ => Aux::Modified,
    }
}

/// Recorded derived deltas of one WAL-subcase observation.
#[derive(Debug)]
struct Derived {
    shm: Aux,
    /// WAL classification; only `Unchanged` (existing WAL) or `Absent` /
    /// `Created` with zero bytes (no WAL before) are acceptable.
    wal: Aux,
}

/// Snapshot `dir`, run `f`, then require byte-identical main DB, identical
/// existing WAL, no journal/other-file change; classify SHM / new WAL.
#[track_caller]
fn authoritative_preserved<T>(path: &Path, case: &str, f: impl FnOnce() -> T) -> (T, Derived) {
    let dir = path.parent().unwrap();
    let name = path.file_name().unwrap().to_string_lossy().into_owned();
    let (wal, shm) = (format!("{name}-wal"), format!("{name}-shm"));
    let before = snapshot(dir);
    let out = f();
    let after = snapshot(dir);
    assert!(
        before.get(&name) == after.get(&name),
        "{case}: main DB bytes changed"
    );
    let wal_class = classify(before.get(&wal), after.get(&wal));
    match wal_class {
        Aux::Unchanged | Aux::Absent => {}
        Aux::Created => assert!(after[&wal].is_empty(), "{case}: non-empty WAL created"),
        other => panic!("{case}: existing WAL {other:?} (authoritative bytes changed)"),
    }
    let others = |m: &BTreeMap<String, Vec<u8>>| {
        m.iter()
            .filter(|(k, _)| **k != name && **k != wal && **k != shm)
            .map(|(k, v)| (k.clone(), v.clone()))
            .collect::<BTreeMap<_, _>>()
    };
    assert!(
        others(&before) == others(&after),
        "{case}: other files (journal?) changed"
    );
    let derived = Derived {
        shm: classify(before.get(&shm), after.get(&shm)),
        wal: wal_class,
    };
    eprintln!("ESC-004 derived-state record :: {case} :: {derived:?}");
    (out, derived)
}

#[track_caller]
fn assert_wal_refused(path: &Path, case: &str, expect_shm: &[Aux], expect_wal: Aux) -> Error {
    let (res, derived) = authoritative_preserved(path, case, || production_open(path));
    let err = res.expect_err(&format!("{case}: admitted"));
    assert!(
        expect_shm.contains(&derived.shm),
        "{case}: SHM {:?} not in expected {expect_shm:?}",
        derived.shm
    );
    assert_eq!(derived.wal, expect_wal, "{case}: WAL classification");
    err
}

fn mk(ns: &Namespace, l: u64, op: Op) -> Iota {
    Iota {
        lamport: l,
        replica: ReplicaId::new("w"),
        at: 1,
        ns: ns.clone(),
        target: NodeId::ZERO,
        by: None,
        op,
    }
}

/// A live writer holding committed, unbackfilled WAL content.
fn live_writer(dir: &Path) -> (PathBuf, SqliteJournal) {
    let p = valid_store(dir, Mode::WalClosed);
    let live = SqliteJournal::open(&p).unwrap();
    live.connection()
        .pragma_update(None, "wal_autocheckpoint", 0)
        .unwrap();
    (p, live)
}

#[test]
fn live_writer_second_handle_is_admitted_and_sees_committed_wal() {
    let d = tempfile::tempdir().unwrap();
    let (p, mut live) = live_writer(d.path());
    let ns = Namespace::new("live");
    live.append(&ns, &[mk(&ns, 1, Op::Reopen)]).unwrap();
    assert!(
        sidecars(&p).contains(&"-wal".to_string()),
        "setup: live WAL"
    );
    // Admitted through read-only validation; the WAL-only row is visible.
    let second = SqliteJournal::open(&p).expect("second handle on live WAL state");
    assert_eq!(second.replay(&ns).unwrap(), vec![mk(&ns, 1, Op::Reopen)]);
    // Both handles keep working and see each other's commits.
    live.append(&ns, &[mk(&ns, 2, Op::Reopen)]).unwrap();
    assert_eq!(second.replay(&ns).unwrap().len(), 2);
    drop(second);
    live.append(&ns, &[mk(&ns, 3, Op::Reopen)]).unwrap();
    drop(live);
    assert_eq!(nodes_of(&p), reference_nodes(), "original data intact");
    assert_eq!(
        SqliteJournal::open(&p).unwrap().replay(&ns).unwrap().len(),
        3
    );
}

#[test]
fn live_writer_unknown_field_in_wal_any_namespace_is_refused_preserving_main_and_wal() {
    for ns in ["local", "zz-other"] {
        let d = tempfile::tempdir().unwrap();
        let (p, mut live) = live_writer(d.path());
        let n = Namespace::new(ns);
        live.append(&n, &[mk(&n, 900, Op::Comment { body: "b".into() })])
            .unwrap();
        live.connection()
            .execute(
                "UPDATE iota SET op = json_set(op, '$.x_future', 1) WHERE lamport = 900",
                [],
            )
            .unwrap();
        // Writer idle while the second handle is attempted.
        let err = assert_wal_refused(
            &p,
            &format!("live WAL unknown field in {ns}"),
            &[Aux::Unchanged, Aux::Modified],
            Aux::Unchanged,
        );
        assert!(matches!(err, Error::Internal(_)), "{err:?}");
        drop(live);
    }
}

/// Copy a live store's files (db + chosen sidecars) into a fresh directory
/// while the writer is still open, freezing a committed-but-unbackfilled
/// WAL state. `sql` runs on the writer before the copy.
fn frozen_wal_copy(sql: &str, with_shm: bool, backfill: bool) -> (tempfile::TempDir, PathBuf) {
    let src = tempfile::tempdir().unwrap();
    let (p, live) = live_writer(src.path());
    live.connection().execute_batch(sql).unwrap();
    if backfill {
        live.connection()
            .query_row("PRAGMA wal_checkpoint(PASSIVE)", [], |_| Ok(()))
            .unwrap();
    }
    let dst = tempfile::tempdir().unwrap();
    let q = dst.path().join("pim.db");
    std::fs::copy(&p, &q).unwrap();
    std::fs::copy(
        format!("{}-wal", p.display()),
        format!("{}-wal", q.display()),
    )
    .unwrap();
    if with_shm {
        std::fs::copy(
            format!("{}-shm", p.display()),
            format!("{}-shm", q.display()),
        )
        .unwrap();
    }
    drop(live);
    assert!(
        std::fs::metadata(format!("{}-wal", q.display()))
            .unwrap()
            .len()
            > 0,
        "setup"
    );
    (dst, q)
}

const FUTURE_IN_WAL: &str = "UPDATE meta SET value = '999' WHERE key = 'schema_version';";

#[test]
fn committed_wal_only_future_version_without_shm_is_refused_preserved() {
    let (_d, p) = frozen_wal_copy(FUTURE_IN_WAL, false, false);
    let err = assert_wal_refused(
        &p,
        "committed WAL v999, no SHM",
        &[Aux::Created],
        Aux::Unchanged,
    );
    // The WAL was read: the base file alone still says version 1.
    assert!(
        err.to_string().contains("999"),
        "WAL content not seen: {err}"
    );
}

#[test]
fn committed_wal_only_future_version_with_shm_is_refused_preserved() {
    let (_d, p) = frozen_wal_copy(FUTURE_IN_WAL, true, false);
    let err = assert_wal_refused(
        &p,
        "committed WAL v999 + SHM",
        &[Aux::Unchanged, Aux::Modified],
        Aux::Unchanged,
    );
    assert!(
        err.to_string().contains("999"),
        "WAL content not seen: {err}"
    );
}

#[test]
fn backfilled_wal_future_version_is_refused_preserved() {
    let (_d, p) = frozen_wal_copy(FUTURE_IN_WAL, true, true);
    assert_wal_refused(
        &p,
        "backfilled WAL v999",
        &[Aux::Unchanged, Aux::Modified],
        Aux::Unchanged,
    );
}

#[test]
fn committed_wal_only_metadata_removal_is_refused_not_restamped() {
    let (_d, p) = frozen_wal_copy(
        "DELETE FROM meta WHERE key = 'schema_version';",
        false,
        false,
    );
    assert_wal_refused(
        &p,
        "committed WAL drops version",
        &[Aux::Created],
        Aux::Unchanged,
    );
}

#[test]
fn committed_valid_wal_only_rows_are_admitted_and_visible() {
    // Not a base-file-only shortcut: rows that exist only in the WAL must be
    // read during admission and present afterwards.
    let (_d, p) = frozen_wal_copy(
        "INSERT INTO iota (ns, lamport, replica, at, target, by, op) VALUES
           ('walonly', 1, 'w', 1, '0000000000000000000000000000000000000000000000000000000000000000',
            NULL, '{\"op\":\"reopen\"}');",
        false,
        false,
    );
    let j = SqliteJournal::open(&p).unwrap();
    assert_eq!(j.replay(&Namespace::new("walonly")).unwrap().len(), 1);
    drop(j);
    assert_eq!(nodes_of(&p), reference_nodes());
}

#[test]
fn leftover_shm_only_valid_store_is_admitted() {
    let d = tempfile::tempdir().unwrap();
    let p = valid_store(d.path(), Mode::WalClosed);
    std::fs::write(format!("{}-shm", p.display()), vec![0u8; 32768]).unwrap();
    assert_eq!(nodes_of(&p), reference_nodes());
}

#[test]
fn leftover_shm_only_invalid_store_is_refused_preserving_main() {
    let d = tempfile::tempdir().unwrap();
    let p = valid_store(d.path(), Mode::WalClosed);
    mutate(&p, Mode::WalClosed, FUTURE_IN_WAL);
    std::fs::write(format!("{}-shm", p.display()), vec![0u8; 32768]).unwrap();
    // No WAL existed: the read-only connection may create an EMPTY one
    // (derived; recorded). Main bytes are asserted unchanged.
    assert_wal_refused(
        &p,
        "SHM only, v999",
        &[Aux::Unchanged, Aux::Modified],
        Aux::Created,
    );
}

#[test]
fn hot_rollback_journal_is_unsupported_and_preserved() {
    let src = tempfile::tempdir().unwrap();
    let p = valid_store(src.path(), Mode::Delete);
    let c = raw(&p);
    c.execute_batch("PRAGMA cache_size = 1; BEGIN; CREATE TABLE ballast(b BLOB);")
        .unwrap();
    for _ in 0..64 {
        c.execute("INSERT INTO ballast VALUES (zeroblob(4096))", [])
            .unwrap();
    }
    c.execute(
        "UPDATE meta SET value = '999' WHERE key = 'schema_version'",
        [],
    )
    .unwrap();
    let dst = tempfile::tempdir().unwrap();
    let q = dst.path().join("pim.db");
    std::fs::copy(&p, &q).unwrap();
    std::fs::copy(
        format!("{}-journal", p.display()),
        format!("{}-journal", q.display()),
    )
    .expect("setup: hot journal must exist while the transaction is open");
    c.execute_batch("ROLLBACK").unwrap();
    drop(c);
    assert_unsupported_preserved(&q, "hot rollback journal");
}

// ------------------- C5 cross-phase: valid schema, malformed journal rows

/// Inject `sql` against the first `create` iota's op text.
fn inject_op(path: &Path, mode: Mode, expr: &str) {
    mutate(
        path,
        mode,
        &format!(
            "UPDATE iota SET op = {expr} WHERE rowid = (SELECT MIN(rowid) FROM iota
               WHERE json_extract(op, '$.op') = 'create');"
        ),
    );
}

#[test]
fn unknown_op_variant_is_refused_before_any_mutation() {
    for mode in [Mode::Delete, Mode::WalClosed] {
        let d = tempfile::tempdir().unwrap();
        let p = valid_store(d.path(), mode);
        inject_op(&p, mode, "'{\"op\":\"teleport\",\"to\":\"mars\"}'");
        assert_refused_preserved(&p, &format!("unknown op variant {mode:?}"));
    }
}

#[test]
fn unknown_typed_op_field_is_refused_through_real_open_without_mutation() {
    // Requires BOTH the admission split (1.2) and strict shared decoding
    // (2.1): metadata/schema recognition alone must not authorize journal
    // conversion before the shared decoder has validated every namespace.
    for mode in [Mode::Delete, Mode::WalClosed] {
        let d = tempfile::tempdir().unwrap();
        let p = valid_store(d.path(), mode);
        inject_op(&p, mode, "json_set(op, '$.x_future', 'kept?')");
        assert_refused_preserved(&p, &format!("unknown typed field {mode:?}"));
    }
}

#[test]
fn unknown_field_in_second_namespace_is_refused() {
    let d = tempfile::tempdir().unwrap();
    let p = valid_store(d.path(), Mode::Delete);
    {
        set_mode(&p, Mode::WalClosed);
        let mut j = SqliteJournal::open(&p).unwrap();
        let ns = Namespace::new("zz-other");
        j.append(
            &ns,
            &[Iota {
                lamport: 1,
                replica: ReplicaId::new("r"),
                at: 1,
                ns: ns.clone(),
                target: NodeId::ZERO,
                by: None,
                op: Op::Comment { body: "b".into() },
            }],
        )
        .unwrap();
    }
    mutate(
        &p,
        Mode::Delete,
        "UPDATE iota SET op = json_set(op, '$.x_future', 1) WHERE ns = 'zz-other';",
    );
    assert_refused_preserved(&p, "unknown field in non-default namespace");
}

// ---------------- review fix: symlinked paths and orphan sidecars (C1/C3)
//
// SQLite keeps sidecars next to the symlink TARGET. Admission must look
// there too: a symlinked path must never take the immutable (WAL-ignoring)
// path, never let a refusal checkpoint/delete the target's WAL, and never
// recover a hot journal.

#[cfg(unix)]
fn symlinked(target: &Path) -> PathBuf {
    let link = target.parent().unwrap().join("link.db");
    std::os::unix::fs::symlink(target, &link).unwrap();
    link
}

#[cfg(unix)]
#[test]
fn symlinked_path_with_unknown_field_in_committed_wal_is_refused_preserving_target() {
    let (d, p) = frozen_wal_copy(
        "UPDATE iota SET op = json_set(op, '$.x_future', 1) WHERE rowid = (SELECT MIN(rowid) FROM iota);",
        false,
        false,
    );
    let link = symlinked(&p);
    let (res, derived) =
        authoritative_preserved(&p, "symlink + WAL unknown field", || production_open(&link));
    assert!(res.is_err(), "admitted through a symlink");
    assert_eq!(derived.wal, Aux::Unchanged, "target WAL must be preserved");
    drop(d);
}

#[cfg(unix)]
#[test]
fn symlinked_path_with_future_version_only_in_wal_is_refused_preserving_target() {
    let (d, p) = frozen_wal_copy(FUTURE_IN_WAL, false, false);
    let link = symlinked(&p);
    let (res, derived) =
        authoritative_preserved(&p, "symlink + WAL v999", || production_open(&link));
    let err = res.expect_err("admitted through a symlink");
    assert!(
        err.to_string().contains("999"),
        "WAL content not seen through the symlink: {err}"
    );
    assert_eq!(derived.wal, Aux::Unchanged);
    drop(d);
}

#[cfg(unix)]
#[test]
fn symlinked_path_with_hot_rollback_journal_is_unsupported_and_preserved() {
    let src = tempfile::tempdir().unwrap();
    let p = valid_store(src.path(), Mode::Delete);
    let c = raw(&p);
    c.execute_batch("PRAGMA cache_size = 1; BEGIN; CREATE TABLE ballast(b BLOB);")
        .unwrap();
    for _ in 0..64 {
        c.execute("INSERT INTO ballast VALUES (zeroblob(4096))", [])
            .unwrap();
    }
    let dst = tempfile::tempdir().unwrap();
    let q = dst.path().join("pim.db");
    std::fs::copy(&p, &q).unwrap();
    std::fs::copy(
        format!("{}-journal", p.display()),
        format!("{}-journal", q.display()),
    )
    .expect("setup: hot journal");
    c.execute_batch("ROLLBACK").unwrap();
    drop(c);
    let link = symlinked(&q);
    let before = snapshot(dst.path());
    let err = production_open(&link).expect_err("hot journal admitted through a symlink");
    assert!(matches!(err, Error::Unsupported(_)), "{err:?}");
    assert!(
        snapshot(dst.path()) == before,
        "symlink + hot journal: directory changed"
    );
}

#[cfg(unix)]
#[test]
fn symlinked_valid_store_is_admitted_and_writes_reach_the_target() {
    let d = tempfile::tempdir().unwrap();
    let p = valid_store(d.path(), Mode::WalClosed);
    let link = symlinked(&p);
    assert_eq!(nodes_of(&link), reference_nodes());
    let ns = Namespace::new("via-link");
    {
        let mut j = SqliteJournal::open(&link).unwrap();
        j.append(&ns, &[mk(&ns, 1, Op::Reopen)]).unwrap();
    }
    assert!(
        std::fs::symlink_metadata(&link)
            .unwrap()
            .file_type()
            .is_symlink(),
        "link kept"
    );
    assert_eq!(
        SqliteJournal::open(&p).unwrap().replay(&ns).unwrap().len(),
        1
    );
}

#[test]
fn absent_main_with_orphan_sidecars_is_not_created_and_sidecars_are_kept() {
    for suffix in ["-wal", "-journal", "-shm"] {
        let d = tempfile::tempdir().unwrap();
        let p = d.path().join("x.db");
        std::fs::write(format!("{}{suffix}", p.display()), vec![7u8; 4096]).unwrap();
        let before = snapshot(d.path());
        let err = SqliteJournal::open(&p).expect_err("created over an orphan sidecar");
        assert!(matches!(err, Error::Unsupported(_)), "{suffix}: {err:?}");
        assert!(
            snapshot(d.path()) == before,
            "{suffix}: sidecar removed or main created"
        );
        assert!(
            SqliteJournal::create_new(&p).is_err(),
            "{suffix}: create_new"
        );
        assert!(snapshot(d.path()) == before);
    }
}

#[test]
fn virtual_table_named_iota_is_refused() {
    let d = tempfile::tempdir().unwrap();
    let p = valid_store(d.path(), Mode::Delete);
    // An rtree virtual table cannot impersonate the journal.
    mutate(
        &p,
        Mode::Delete,
        "ALTER TABLE iota RENAME TO iota_old; CREATE VIRTUAL TABLE iota USING rtree(id, a, b);",
    );
    assert_refused_preserved(&p, "virtual iota");
}
