//! plan-013 1.2: the legacy low-level `Facade` and the high-level `Pim`
//! facade refuse unrecognised existing SQLite stores without modifying
//! them, keep creating absent stores, and keep admitting valid ones.
//! Owned temporary stores only.

use std::collections::BTreeMap;
use std::path::Path;

use pim_node::Facade;
use pim_node::facade::{OpenOpts, Pim};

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

fn opts(cwd: &Path, create: bool) -> OpenOpts {
    OpenOpts {
        cwd: Some(cwd.to_path_buf()),
        create,
        ..OpenOpts::default()
    }
}

#[test]
fn legacy_facade_refuses_zero_byte_and_keeps_creating() {
    let d = tempfile::tempdir().unwrap();
    let p = d.path().join("z.db");
    std::fs::write(&p, b"").unwrap();
    let before = snapshot(d.path());
    assert!(
        Facade::open(p.to_str().unwrap(), None, None).is_err(),
        "zero-byte adopted"
    );
    assert!(
        snapshot(d.path()) == before,
        "zero-byte refused but changed"
    );

    let n = d.path().join("new.db");
    drop(Facade::open(n.to_str().unwrap(), None, None).unwrap());
    assert!(n.is_file());
    drop(Facade::open(n.to_str().unwrap(), None, None).unwrap());
    drop(Facade::open(":memory:", None, None).unwrap());
}

#[test]
fn high_level_facade_existing_and_create_modes() {
    let d = tempfile::tempdir().unwrap();
    let absent = d.path().join("absent.db");
    let store = format!("sqlite:{}", absent.display());
    let err = Pim::open(&store, None, opts(d.path(), false))
        .err()
        .expect("absent store");
    assert_eq!(err.code(), "not_found", "{err}");
    assert!(!absent.exists(), "Existing created the store");

    let z = d.path().join("z.db");
    std::fs::write(&z, b"").unwrap();
    let zs = format!("sqlite:{}", z.display());
    for create in [false, true] {
        let before = snapshot(d.path());
        assert!(
            Pim::open(&zs, None, opts(d.path(), create)).is_err(),
            "create={create}"
        );
        assert!(snapshot(d.path()) == before, "create={create}: changed");
    }

    drop(Pim::open(&store, None, opts(d.path(), true)).unwrap());
    assert!(absent.is_file());
    drop(Pim::open(&store, None, opts(d.path(), false)).unwrap());
}
