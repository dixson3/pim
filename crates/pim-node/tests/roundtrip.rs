//! SC9: create a node through the binding API and read it back.
//!
//! Drives the `#[napi]` class methods directly (they are plain Rust methods;
//! JS value conversion happens only in the generated N-API glue), against a
//! file-backed store in a tempdir, and reopens the store to prove the node
//! came from the journal, not just the live projection.
//!
//! Since plan `ladybugdb-option-b` a bare path names a persistent LadybugDB
//! store reached through the package's bundled owner, which a cargo test
//! binary does not have; this napi-class roundtrip therefore names the
//! durable Git reference backend explicitly (`git:PATH`; SQLite is retired).
//! The LadybugDB persistent roundtrip (owner restart + reopen) is
//! `tests/ladybug_bindings.rs`.

use pim_node::PimStore;
use serde_json::json;

#[test]
fn roundtrip() {
    let dir = tempfile::tempdir().unwrap();
    let path = format!("git:{}", dir.path().join("pim.git").display());

    let id = {
        let mut store = PimStore::open(path.clone(), None, None).unwrap();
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

    let store = PimStore::open(path, None, None).unwrap();
    let node = store
        .get(id.clone())
        .unwrap()
        .expect("node survives reopen");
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
