//! Application open modes must preserve existing foreign files.

// Every test here opens a `ladybug:` or `ladybug-memory:` store.
#![cfg(feature = "ladybug")]

use pim_app::store::{OpenMode, StoreUri, open_uri};

#[test]
fn existing_open_leaves_missing_store_and_parent_absent() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("nested/store");
    let err = open_uri(&StoreUri::Ladybug(path), "r", OpenMode::Existing)
        .err()
        .expect("missing store");
    assert_eq!(err.code(), "not_found");
    assert!(!dir.path().join("nested").exists());
}

#[test]
fn foreign_files_are_refused_unchanged_by_both_modes() {
    for bytes in [b"".as_slice(), b"user-owned data"] {
        for mode in [OpenMode::Existing, OpenMode::Create] {
            let dir = tempfile::tempdir().unwrap();
            let path = dir.path().join("store");
            std::fs::write(&path, bytes).unwrap();
            assert!(open_uri(&StoreUri::Ladybug(path.clone()), "r", mode).is_err());
            assert_eq!(std::fs::read(path).unwrap(), bytes);
            assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 1);
        }
    }
}

#[test]
fn ladybug_memory_opens_and_retired_git_is_refused() {
    let d = tempfile::tempdir().unwrap();
    let m = open_uri(&StoreUri::LadybugMemory, "r", OpenMode::Create).unwrap();
    assert_eq!(m.backend(), "ladybug");
    // The retired `git:` scheme no longer parses into a store location:
    // refused before any filesystem access, nothing created.
    let g = d.path().join("central.git");
    let raw = format!("git:{}", g.display());
    let e = StoreUri::parse(&raw, d.path()).unwrap_err();
    assert_eq!(e.code(), "unsupported");
    assert!(!g.exists(), "nothing created");
    assert_eq!(std::fs::read_dir(d.path()).unwrap().count(), 0);
}
