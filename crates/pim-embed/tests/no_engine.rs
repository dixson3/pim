//! pim-embed without the `ladybug` feature (`cargo test -p pim-embed
//! --no-default-features`): the README quick start on an `edn:` store, an
//! EDN read session, the manifest without the Ladybug backends, and the
//! `unsupported` refusal of Ladybug stores through the handle, the CLI's
//! open and the low-level store. That `pim_embed::owner` is absent is a
//! `compile_fail` doc test in the crate documentation (src/lib.rs).
//!
//! Copyright (c) 2026 James Dixson (dixson3). MIT License.

#![cfg(not(feature = "ladybug"))]

use pim_embed::front::GlobalArgs;
use pim_embed::{Facade, OpenOpts, Pim, coerce_args};
use serde_json::{Value, json};

const NO_ENGINE: &str = "this build of pim has no Ladybug engine";

fn edn_handle(dir: &std::path::Path) -> Pim {
    let store = format!("edn:{}", dir.join("store.edn").display());
    Pim::open(
        &store,
        Some("work"),
        OpenOpts {
            actor: Some("ann".into()),
            cwd: Some(dir.to_path_buf()),
            create: true,
            ..OpenOpts::default()
        },
    )
    .unwrap()
}

fn assert_no_engine(e: &pim_core::Error, store: &str) {
    assert_eq!(e.code(), "unsupported", "{e}");
    let m = e.to_string();
    assert!(m.contains(NO_ENGINE), "{m}");
    assert!(m.contains(&format!("opening the store {store}")), "{m}");
}

#[test]
fn the_quick_start_runs_on_an_edn_store() {
    let dir = tempfile::tempdir().unwrap();
    let mut pim = edn_handle(dir.path());
    pim.init(dir.path().to_str().unwrap(), "issue", json!({}))
        .unwrap();
    let args = |v: Value| coerce_args(v).unwrap();
    let created = pim
        .run("create", &args(json!({"title": "Write the guide"})), None)
        .unwrap();
    let id = created.data["node"]["id"].as_str().unwrap().to_string();
    let ready = pim.run("ready", &args(json!({})), None).unwrap();
    assert_eq!(ready.data["ready"][0]["id"], id);
    let claimed = pim.run("claim", &args(json!({"id": id})), None).unwrap();
    assert_eq!(claimed.data["node"]["props"]["status"], "in_progress");
    assert_eq!(claimed.data["node"]["props"]["assignee"], "ann");
    let closed = pim
        .run("close", &args(json!({"id": id, "reason": "done"})), None)
        .unwrap();
    assert_eq!(closed.data["node"]["status"], "closed");
    assert_eq!(closed.receipt, None, "edn: issues no receipt");
}

#[test]
fn an_edn_read_session_keeps_its_capture() {
    let dir = tempfile::tempdir().unwrap();
    let mut pim = edn_handle(dir.path());
    pim.verb("node_create", json!({"kind": "task"})).unwrap();
    let session = pim.read_session().unwrap();
    pim.verb("node_create", json!({"kind": "task"})).unwrap();
    assert_eq!(session.execute("node_list", json!({})).unwrap()["count"], 1);
    assert_eq!(pim.verb("node_list", json!({})).unwrap().data["count"], 2);
    assert_eq!(session.cursor()["seq"], 1);
}

#[test]
fn capabilities_omit_the_ladybug_backends() {
    let m = pim_embed::capabilities(Value::Null).unwrap();
    assert_eq!(m["build"]["features"], json!({"ladybug": false}));
    assert!(m["build"]["native"].is_null());
    let backends = m["backends"].as_object().unwrap();
    assert!(!backends.contains_key("ladybug"), "{backends:?}");
    assert!(!backends.contains_key("ladybug-memory"), "{backends:?}");
    assert!(backends.contains_key("edn") && backends.contains_key("offline"));
    // `result_digest` needs no store.
    let d = pim_embed::result_digest("fail", Value::Null, Value::Null, Some("x"));
    assert_eq!(d.len(), 64);
}

#[test]
fn opening_ladybug_stores_is_unsupported() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("store");
    let persistent = format!("ladybug:{}", path.display());
    for store in ["ladybug-memory:", persistent.as_str()] {
        for create in [false, true] {
            let opts = OpenOpts {
                create,
                cwd: Some(dir.path().to_path_buf()),
                ..OpenOpts::default()
            };
            let e = Pim::open(store, Some("work"), opts).err().unwrap();
            assert_no_engine(&e, store);
        }
        // The CLI's open defers to the first call, which is refused.
        let global = GlobalArgs {
            store: Some(store.to_string()),
            namespace: Some("work".into()),
            ..GlobalArgs::default()
        };
        let mut pim = Pim::open_global(global, dir.path(), true).unwrap();
        let e = pim.verb("node_list", json!({})).unwrap_err();
        assert_no_engine(&e, store);
    }
    assert!(!path.exists(), "nothing is created");
}

#[test]
fn the_low_level_store_opens_only_edn_and_offline() {
    let dir = tempfile::tempdir().unwrap();
    let plain = dir.path().join("store");
    let plain = plain.to_str().unwrap();
    for (path, store) in [
        (":memory:", "ladybug-memory:".to_string()),
        ("", "ladybug-memory:".to_string()),
        (plain, format!("ladybug:{plain}")),
    ] {
        let e = Facade::open(path, None, None).err().unwrap();
        assert_no_engine(&e, &store);
    }
    assert!(!dir.path().join("store").exists());
    let edn = format!("edn:{}", dir.path().join("low.edn").display());
    let f = Facade::open(&edn, None, Some("work")).unwrap();
    assert_eq!(f.backend(), "edn");
}
