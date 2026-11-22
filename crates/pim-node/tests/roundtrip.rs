//! SC9: create a node through the binding API and read it back.
//!
//! Drives the `#[napi]` class methods directly (they are plain Rust methods;
//! JS value conversion happens only in the generated N-API glue), against a
//! `":memory:"` LadybugDB store owned by the handle. A persistent store is
//! reached through the package's bundled owner, which a cargo test binary
//! does not have; the LadybugDB persistent roundtrip (owner restart +
//! reopen) is `tests/ladybug_bindings.rs`.

use pim_node::PimStore;
use serde_json::json;

#[test]
fn roundtrip() {
    let mut store = PimStore::open(":memory:".into(), None, None).unwrap();
    assert_eq!(store.backend(), "ladybug");
    let id = {
        let id = store
            .create("issue".into(), Some(json!({"title": "hello"})), None)
            .unwrap();
        let report = store
            .apply(
                json!([{ "target": id, "by": "alice", "op": {"op": "label_add", "label": "mem"} }]),
                None,
            )
            .unwrap();
        assert_eq!(report["iotas"], 1);

        let node = store.get(id.clone()).unwrap().expect("node exists");
        assert_eq!(node["kind"], "issue");
        assert_eq!(node["props"]["title"], "hello");
        id
    };

    let node = store.get(id.clone()).unwrap().expect("node is committed");
    assert_eq!(node["id"], id);
    assert_eq!(node["status"], "open");
    assert_eq!(node["labels"], json!(["mem"]));

    let hits = store
        .query(Some(json!({"kind": "issue", "label": "mem"})), None)
        .unwrap();
    assert_eq!(hits.as_array().unwrap().len(), 1);
    let none = store.query(Some(json!({"kind": "rule"})), None).unwrap();
    assert!(none.as_array().unwrap().is_empty());
}

#[test]
fn roundtrip_edge_and_bad_input() {
    let mut store = PimStore::open(":memory:".into(), None, None).unwrap();
    let a = store.create("issue".into(), None, None).unwrap();
    let b = store.create("issue".into(), None, None).unwrap();
    store
        .apply(
            json!([{ "target": a, "op": {"op": "edge_add", "to": b, "type": "blocks"} }]),
            None,
        )
        .unwrap();
    let node = store.get(a.clone()).unwrap().unwrap();
    assert_eq!(node["edges_out"][0]["to"], b);

    // Atomicity: a bad batch writes nothing.
    let before = store.query(None, None).unwrap().as_array().unwrap().len();
    let err = store
        .apply(
            json!([{ "op": {"op": "create", "kind": "issue"} }, { "op": {"op": "close"} }]),
            None,
        )
        .unwrap_err();
    assert!(err.reason.contains("invalid_args"), "{}", err.reason);
    let after = store.query(None, None).unwrap().as_array().unwrap().len();
    assert_eq!(before, after);
}
