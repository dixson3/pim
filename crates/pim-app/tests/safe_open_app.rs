//! plan-013 1.2, as amended by plan `ladybugdb-option-b` (SQLite retired):
//! application open modes over a SQLite locator. Neither `Existing` nor
//! `Create` opens, creates (not even a parent directory), adopts or changes
//! anything at a SQLite path: every SQLite locator is refused `unsupported`
//! with guidance and the bytes are identical afterwards. The historical
//! SQLite admission split itself is retained as evidence in the
//! regression harness (`pim-regression` `legacy_sqlite_safe_open`).
//! Owned temporary stores only.

use std::collections::BTreeMap;
use std::path::Path;

use pim_app::store::{OpenMode, StoreUri, open_uri};

fn snapshot(dir: &Path) -> BTreeMap<String, Vec<u8>> {
    let mut out = BTreeMap::new();
    let mut stack = vec![dir.to_path_buf()];
    while let Some(d) = stack.pop() {
        for e in std::fs::read_dir(&d).unwrap() {
            let e = e.unwrap();
            let rel = e.path().strip_prefix(dir).unwrap().display().to_string();
            if e.file_type().unwrap().is_dir() {
                out.insert(format!("{rel}/"), Vec::new());
                stack.push(e.path());
            } else {
                out.insert(rel, std::fs::read(e.path()).unwrap());
            }
        }
    }
    out
}

fn uri(p: &Path) -> StoreUri {
    StoreUri::Sqlite(p.to_path_buf())
}

/// Bytes shaped like a pre-retirement SQLite journal.
fn legacy_bytes() -> Vec<u8> {
    let mut b = b"SQLite format 3\0".to_vec();
    b.extend(std::iter::repeat_n(0x5a, 4080));
    b
}

#[track_caller]
fn refused_unchanged(dir: &Path, p: &Path, mode: OpenMode, case: &str) {
    let before = snapshot(dir);
    let err = open_uri(&uri(p), "r", mode).err().expect(case);
    assert_eq!(err.code(), "unsupported", "{case}: {err}");
    let msg = err.to_string();
    assert!(
        msg.contains("SQLite") && msg.contains("unchanged") && msg.contains("ladybug:"),
        "{case}: actionable guidance: {msg}"
    );
    assert_eq!(snapshot(dir), before, "{case}: bytes changed");
}

#[test]
fn absent_sqlite_store_is_refused_and_nothing_created() {
    for mode in [OpenMode::Existing, OpenMode::Create] {
        let d = tempfile::tempdir().unwrap();
        let p = d.path().join("nested").join("pim.db");
        refused_unchanged(d.path(), &p, mode, &format!("absent {mode:?}"));
        assert!(!d.path().join("nested").exists(), "parent created");
    }
}

#[test]
fn zero_byte_and_legacy_sqlite_stores_are_refused_by_both_modes() {
    for (case, bytes) in [("zero-byte", Vec::new()), ("legacy", legacy_bytes())] {
        for mode in [OpenMode::Existing, OpenMode::Create] {
            let d = tempfile::tempdir().unwrap();
            let p = d.path().join("pim.db");
            std::fs::write(&p, &bytes).unwrap();
            refused_unchanged(d.path(), &p, mode, &format!("{case} {mode:?}"));
        }
    }
}

#[test]
fn ladybug_memory_and_git_locators_still_open() {
    let d = tempfile::tempdir().unwrap();
    let m = open_uri(&StoreUri::LadybugMemory, "r", OpenMode::Create).unwrap();
    assert_eq!(m.backend(), "ladybug");
    let g = d.path().join("central.git");
    assert!(open_uri(&StoreUri::Git(g.clone()), "r", OpenMode::Existing).is_err());
    assert!(!g.exists(), "Existing never creates");
    let opened = open_uri(&StoreUri::Git(g.clone()), "r", OpenMode::Create).unwrap();
    assert_eq!(opened.backend(), "git");
}
