//! Existing and create modes must preserve files that aren't LadybugDB stores.

mod support;

use pim_node::Facade;
use pim_node::facade::{OpenOpts, Pim};

#[test]
fn low_level_handles_refuse_files_and_create_directories() {
    let d = support::tmpdir();
    let file = d.path().join("empty.db");
    std::fs::write(&file, b"").unwrap();
    let open = |p: &std::path::Path| {
        Facade::open_with(p.to_str().unwrap(), None, None, Some(support::bundle()))
    };
    assert_eq!(open(&file).err().unwrap().code(), "unsupported");
    assert!(std::fs::read(&file).unwrap().is_empty());
    let store = d.path().join("new.store");
    drop(open(&store).unwrap());
    assert!(store.is_dir());
    drop(open(&store).unwrap());
    assert!(support::stop_owner(&store));
}

#[test]
fn high_level_existing_and_create_modes() {
    let d = support::tmpdir();
    let open = |name: &str, create| {
        Pim::open(
            &format!("ladybug:{name}"),
            None,
            OpenOpts {
                cwd: Some(d.path().to_path_buf()),
                owner_dir: Some(support::bundle().to_owned()),
                create,
                ..Default::default()
            },
        )
    };
    let file = d.path().join("foreign.db");
    std::fs::write(&file, b"foreign").unwrap();
    for create in [false, true] {
        assert!(open("foreign.db", create).is_err());
        assert_eq!(std::fs::read(&file).unwrap(), b"foreign");
    }
    let store = d.path().join("new.store");
    assert_eq!(open("new.store", false).err().unwrap().code(), "not_found");
    assert!(!store.exists());
    drop(open("new.store", true).unwrap());
    drop(open("new.store", false).unwrap());
    assert!(support::stop_owner(&store));
}
