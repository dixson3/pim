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

/// #47: the mutation envelope accepts exactly `op`, `target` and `by`.
#[test]
fn envelope_refuses_unknown_keys_and_wrong_types() {
    let mut store = PimStore::open(":memory:".into(), None, None).unwrap();
    let id = store.create("issue".into(), None, None).unwrap();
    let label = json!({"op": "label_add", "label": "x"});
    let cases = [
        (json!({"op": label, "extra": 1}), "unknown key \"extra\""),
        (json!({"by": 42, "op": label}), "\"by\""),
        (json!({"target": 42, "op": label}), "\"target\""),
        (json!({"target": "zz", "op": label}), "\"target\""),
        (json!({"target": id, "by": ["a"], "op": label}), "\"by\""),
    ];
    for (bad, key) in cases {
        let before = store.query(None, None).unwrap();
        // The malformed mutation sits at index 1, after a valid one.
        let err = store
            .apply(json!([{ "target": id, "op": label }, bad]), None)
            .unwrap_err();
        assert!(err.reason.contains("invalid_args"), "{}", err.reason);
        assert!(err.reason.contains("mutation 1"), "{}", err.reason);
        assert!(err.reason.contains(key), "{key}: {}", err.reason);
        assert_eq!(store.query(None, None).unwrap(), before);
    }
}

#[test]
fn envelope_valid_forms_still_apply() {
    let mut store = PimStore::open(":memory:".into(), None, None).unwrap();
    // op only, and Facade::create.
    let r = store
        .apply(json!([{ "op": {"op": "create", "kind": "issue"} }]), None)
        .unwrap();
    let a = r["created"][0].as_str().unwrap().to_owned();
    let b = store.create("issue".into(), None, None).unwrap();
    // op with target; op with by; null target and by mean absent.
    store
        .apply(
            json!([
                { "target": a, "op": {"op": "label_add", "label": "t"} },
                { "target": a, "by": "alice", "op": {"op": "label_add", "label": "b"} },
                { "target": null, "by": null, "op": {"op": "create", "kind": "rule"} },
                // edge_add and ref_add with omitted derived ids.
                { "target": a, "op": {"op": "edge_add", "to": b, "type": "blocks"} },
                { "target": a, "op": {"op": "ref_add", "kind": "url", "target": "https://example.com"} },
            ]),
            None,
        )
        .unwrap();
    let node = store.get(a.clone()).unwrap().unwrap();
    assert_eq!(node["labels"], json!(["b", "t"]));
    assert_eq!(node["edges_out"][0]["to"], b);
    assert_eq!(node["refs"][0]["target"], "https://example.com");
    let rules = store.query(Some(json!({"kind": "rule"})), None).unwrap();
    assert_eq!(rules.as_array().unwrap().len(), 1);
}

#[test]
fn malformed_last_mutation_writes_nothing() {
    // `:memory:`: the full query result is unchanged.
    let mut store = PimStore::open(":memory:".into(), None, None).unwrap();
    let a = store.create("issue".into(), None, None).unwrap();
    let before = store.query(None, None).unwrap();
    let err = store
        .apply(
            json!([
                { "op": {"op": "create", "kind": "issue"} },
                { "target": a, "op": {"op": "label_add", "label": "x"} },
                { "target": a, "op": {"op": "label_add", "label": "y"}, "extra": true },
            ]),
            None,
        )
        .unwrap_err();
    assert!(err.reason.contains("mutation 2"), "{}", err.reason);
    assert_eq!(store.query(None, None).unwrap(), before);

    // `edn:`: the store file's bytes are unchanged after close().
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("s.edn");
    let mut store = PimStore::open(format!("edn:{}", file.display()), None, None).unwrap();
    let a = store.create("issue".into(), None, None).unwrap();
    let bytes = std::fs::read(&file).unwrap();
    let err = store
        .apply(
            json!([
                { "op": {"op": "create", "kind": "issue"} },
                { "target": a, "by": 7, "op": {"op": "label_add", "label": "y"} },
            ]),
            None,
        )
        .unwrap_err();
    assert!(err.reason.contains("mutation 1"), "{}", err.reason);
    store.close();
    assert_eq!(std::fs::read(&file).unwrap(), bytes);
}
