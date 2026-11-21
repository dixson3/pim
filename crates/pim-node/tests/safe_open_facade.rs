//! plan-013 1.2: the legacy low-level `Facade` and the high-level `Pim`
//! facade refuse unrecognised existing SQLite stores without modifying
//! them, keep creating absent stores, and keep admitting valid ones.
//! Owned temporary stores only.
//!
//! Plan `ladybugdb-option-b`: the low-level facade's bare path now names a
//! persistent LadybugDB store (through the verified bundled owner). SQLite
//! is retired: every `sqlite:` locator (absent, zero-byte or legacy) is
//! refused unchanged by both facades and nothing is created.

mod support;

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
    let d = support::tmpdir();
    let p = d.path().join("z.db");
    std::fs::write(&p, b"").unwrap();
    let before = snapshot(d.path());
    // LadybugDB (bare path, verified bundled owner) and the retired SQLite
    // locator both refuse a zero-byte file without changing it.
    let e = Facade::open_with(p.to_str().unwrap(), None, None, Some(support::bundle()))
        .err()
        .expect("zero-byte adopted (ladybug)");
    assert_eq!(e.code(), "unsupported", "{e}");
    assert!(
        Facade::open(&format!("sqlite:{}", p.display()), None, None).is_err(),
        "zero-byte adopted (sqlite)"
    );
    assert!(
        snapshot(d.path()) == before,
        "zero-byte refused but changed"
    );

    let n = d.path().join("new.store");
    let open = || Facade::open_with(n.to_str().unwrap(), None, None, Some(support::bundle()));
    drop(open().unwrap());
    assert!(n.is_dir(), "a new LadybugDB store directory");
    drop(open().unwrap());
    assert!(support::stop_owner(&n));
    let s = d.path().join("new.db");
    let e = Facade::open(&format!("sqlite:{}", s.display()), None, None)
        .err()
        .expect("a retired sqlite: locator");
    assert_eq!(e.code(), "unsupported", "{e}");
    assert!(!s.exists(), "nothing created at a sqlite: path");
    drop(Facade::open(":memory:", None, None).unwrap());
}

#[test]
fn high_level_facade_existing_and_create_modes() {
    let d = tempfile::tempdir().unwrap();
    let absent = d.path().join("absent.db");
    let store = format!("sqlite:{}", absent.display());
    for create in [false, true] {
        let err = Pim::open(&store, None, opts(d.path(), create))
            .err()
            .expect("retired sqlite: locator");
        assert_eq!(err.code(), "unsupported", "{err}");
        assert!(!absent.exists(), "create={create}: a store was created");
    }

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

    // Explicit Git keeps both modes: Existing never creates, Create does.
    let g = format!("git:{}", d.path().join("g.git").display());
    assert_eq!(
        Pim::open(&g, None, opts(d.path(), false))
            .err()
            .unwrap()
            .code(),
        "not_found"
    );
    drop(Pim::open(&g, None, opts(d.path(), true)).unwrap());
    drop(Pim::open(&g, None, opts(d.path(), false)).unwrap());
}
