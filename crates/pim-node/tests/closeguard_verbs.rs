//! Completion guards (ADR 0019) through the Node binding's verbs (called
//! as plain Rust; JS conversion is only in the N-API glue).
//!
//! Author: James Dixson (`dixson3`). License: MIT.

use pim_node::{OpenOptions, Pim};
use serde_json::json;

#[test]
fn node_verbs_cannot_close_an_unsealed_guarded_issue() {
    let dir = tempfile::tempdir().unwrap();
    let store = format!("git:{}", dir.path().join("pim.git").display());
    let mut pim = Pim::open(
        store,
        Some("work".into()),
        Some(OpenOptions {
            actor: Some("tester".into()),
            create: Some(true),
            cwd: Some(dir.path().display().to_string()),
            ..Default::default()
        }),
    )
    .unwrap();
    pim.init(dir.path().display().to_string(), "issue".into(), None)
        .unwrap();
    let v = pim
        .node_create(json!({"kind": "epic", "prop-str": ["title=Epic"]}))
        .unwrap();
    let id = v["node"]["id"].as_str().unwrap().to_string();
    let g = pim.guard_enable(json!({"id": id})).unwrap();
    assert_eq!(g["guarded"], true);
    for e in [
        pim.node_close(json!({"id": id})).unwrap_err(),
        pim.node_update(json!({"id": id, "status": "closed"}))
            .unwrap_err(),
    ] {
        assert!(e.to_string().contains("close_guarded"), "{e}");
    }
    pim.guard_seal(json!({"id": id, "none": true, "plan": "p"}))
        .unwrap();
    let v = pim.node_close(json!({"id": id})).unwrap();
    assert_eq!(v["node"]["status"], "closed");
}
