//! Application open modes must preserve existing foreign files.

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
