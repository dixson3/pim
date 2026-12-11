//! The Node binding returns the same capability manifest as the CLI and
//! Python (ADR 0020): all three call `pim_app::capabilities`.
//!
//! Author: James Dixson (`dixson3`). License: MIT.

use serde_json::{Value, json};

#[test]
fn node_capabilities_equal_the_shared_manifest() {
    let node = pim_node::capabilities(None).unwrap();
    assert_eq!(node, pim_app::capabilities::manifest());
    assert_eq!(
        node["contract"],
        json!({"name": "pim-plan-contract", "version": 3, "compatible": [3]})
    );
    for refused in [1, 2, 4] {
        let e = pim_node::capabilities(Some(json!({"require-contract": refused}))).unwrap_err();
        assert!(e.to_string().contains("contract_unsupported"), "{e}");
    }
    let ok: Value = pim_node::capabilities(Some(
        json!({"require-contract": 3, "require": ["guarded_close", "attempt_identity@1"]}),
    ))
    .unwrap();
    assert_eq!(ok["sha256"], node["sha256"]);
}
