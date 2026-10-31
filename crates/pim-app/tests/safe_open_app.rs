//! plan-013 1.2: application open modes over the SQLite admission split.
//! Existing never creates (not even a parent directory); Create never adopts
//! an existing ambiguous file; refused input is byte-identical afterwards.
//! Owned temporary stores only.

use std::collections::BTreeMap;
use std::path::Path;

use pim_app::store::{OpenMode, StoreUri, open_uri};
use pim_core::{Mutation, Props, ReplicaId, Store};
use pim_sqlite::SqliteJournal;

fn snapshot(dir: &Path) -> BTreeMap<String, Vec<u8>> {
    std::fs::read_dir(dir)
        .unwrap()
        .map(|e| e.unwrap())
        .filter(|e| e.file_type().unwrap().is_file())
        .map(|e| {
            (
                e.file_name().to_string_lossy().into_owned(),
                std::fs::read(e.path()).unwrap(),
            )
        })
        .collect()
}

fn uri(p: &Path) -> StoreUri {
    StoreUri::Sqlite(p.to_path_buf())
}

/// Valid current store with two namespaces, closed, in `mode`.
fn valid(dir: &Path, journal_mode: &str) -> std::path::PathBuf {
    let p = dir.join("pim.db");
    {
        let mut s = Store::new(SqliteJournal::open(&p).unwrap(), ReplicaId::new("w"));
        for ns in ["work", "other"] {
            s.apply(
                &pim_core::Namespace::new(ns),
                vec![Mutation::create(
                    "issue",
                    Props::from([("title".into(), serde_json::json!(ns))]),
                )],
            )
            .unwrap();
        }
    }
    raw(&p, &format!("PRAGMA journal_mode={journal_mode};"));
    p
}

/// Raw SQL through an admitted production handle (the store is valid when
/// this runs); the handle is closed cleanly afterwards, leaving no sidecars.
fn raw(p: &Path, sql: &str) {
    let j = SqliteJournal::open(p).unwrap();
    j.connection().execute_batch(sql).unwrap();
    drop(j);
    for s in ["-wal", "-shm", "-journal"] {
        assert!(
            !Path::new(&format!("{}{s}", p.display())).exists(),
            "setup left {s}"
        );
    }
}

#[track_caller]
fn refused_unchanged(p: &Path, mode: OpenMode, case: &str) {
    let dir = p.parent().unwrap();
    let before = snapshot(dir);
    let r = open_uri(&uri(p), "r", mode);
    assert!(r.is_err(), "{case}: admitted");
    drop(r);
    assert!(
        snapshot(dir) == before,
        "{case}: refused but changed the directory"
    );
}

#[test]
fn existing_never_creates_store_or_parent() {
    let d = tempfile::tempdir().unwrap();
    let p = d.path().join("nested").join("pim.db");
    let err = open_uri(&uri(&p), "r", OpenMode::Existing)
        .err()
        .expect("absent store");
    assert_eq!(err.code(), "not_found", "{err}");
    assert!(
        !d.path().join("nested").exists(),
        "parent directory created"
    );
    let p = d.path().join("pim.db");
    assert!(open_uri(&uri(&p), "r", OpenMode::Existing).is_err());
    assert!(!p.exists(), "store created by Existing");
}

#[test]
fn create_makes_new_store_and_existing_reopens_it() {
    let d = tempfile::tempdir().unwrap();
    let p = d.path().join("sub").join("pim.db");
    drop(open_uri(&uri(&p), "r", OpenMode::Create).unwrap());
    assert!(p.is_file());
    drop(open_uri(&uri(&p), "r", OpenMode::Existing).unwrap());
}

#[test]
fn zero_byte_store_is_refused_by_both_modes() {
    for mode in [OpenMode::Existing, OpenMode::Create] {
        let d = tempfile::tempdir().unwrap();
        let p = d.path().join("pim.db");
        std::fs::write(&p, b"").unwrap();
        refused_unchanged(&p, mode, &format!("zero-byte {mode:?}"));
    }
}

#[test]
fn unsupported_or_missing_version_is_refused_by_both_modes() {
    for (case, sql) in [
        (
            "future version",
            "UPDATE meta SET value = '999' WHERE key = 'schema_version'",
        ),
        (
            "missing version",
            "DELETE FROM meta WHERE key = 'schema_version'",
        ),
    ] {
        for mode in [OpenMode::Existing, OpenMode::Create] {
            let d = tempfile::tempdir().unwrap();
            let p = valid(d.path(), "DELETE");
            raw(&p, &format!("PRAGMA journal_mode=DELETE; {sql};"));
            refused_unchanged(&p, mode, &format!("{case} {mode:?}"));
        }
    }
}

#[test]
fn valid_current_unknown_typed_op_is_refused_in_both_journal_modes() {
    for jm in ["DELETE", "WAL"] {
        let d = tempfile::tempdir().unwrap();
        let p = valid(d.path(), "DELETE");
        raw(
            &p,
            &format!(
                "PRAGMA journal_mode={jm}; \
                 UPDATE iota SET op = json_set(op, '$.x_future', 1) WHERE ns = 'other';"
            ),
        );
        refused_unchanged(&p, OpenMode::Existing, &format!("unknown field {jm}"));
    }
}

#[test]
fn valid_multi_namespace_store_is_admitted_with_data() {
    for jm in ["DELETE", "WAL"] {
        let d = tempfile::tempdir().unwrap();
        let p = valid(d.path(), jm);
        let opened = open_uri(&uri(&p), "r", OpenMode::Existing).unwrap();
        match opened {
            pim_app::store::Opened::Sqlite(s) => assert_eq!(s.projection().len(), 2, "{jm}"),
            _ => panic!("sqlite expected"),
        }
    }
}
