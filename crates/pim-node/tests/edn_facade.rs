//! An `edn:PATH` store through the shared facade (ADR 0021, plan
//! `edn-file-journal`, task `contract`): opened in create mode, written,
//! dropped and reopened. The locator needs no owner and no binding API.
//!
//! Author: James Dixson (`dixson3`). License: MIT.

use pim_node::facade::{OpenOpts, Pim};
use serde_json::json;

#[test]
fn an_edn_store_is_created_written_dropped_and_reopened() {
    let d = tempfile::tempdir().unwrap();
    let open = |create| {
        Pim::open(
            "edn:notes.edn",
            Some("work"),
            OpenOpts {
                actor: Some("agent".into()),
                cwd: Some(d.path().to_path_buf()),
                create,
                ..Default::default()
            },
        )
    };
    let file = d.path().join("notes.edn");

    // Existing mode never creates the store.
    assert_eq!(open(false).err().unwrap().code(), "not_found");
    assert!(!file.exists());

    let mut pim = open(true).unwrap();
    assert!(pim.store_uri().starts_with("edn:"), "{}", pim.store_uri());
    let made = pim
        .verb(
            "node_create",
            json!({"kind": "task", "prop": ["title=kept"]}),
        )
        .unwrap();
    let id = made["node"]["id"].as_str().unwrap().to_string();
    // This backend returns no command receipt (capabilities: receipts false).
    assert!(pim.last_command().is_none());
    drop(pim);

    let written = std::fs::read_to_string(&file).unwrap().lines().count();

    // The handle held the lock; after the drop the store opens again and
    // shows what was written.
    let mut pim = open(false).unwrap();
    let listed = pim.verb("node_list", json!({})).unwrap();
    assert_eq!(listed["count"], 1);
    assert_eq!(listed["nodes"][0]["id"], json!(id));
    assert_eq!(listed["nodes"][0]["props"]["title"], "kept");
    pim.verb("node_close", json!({"id": id})).unwrap();
    drop(pim);

    let text = std::fs::read_to_string(&file).unwrap();
    assert!(text.starts_with("(pim {:format :pim/store"), "{text}");
    assert_eq!(
        text.lines().count(),
        written + 1,
        "the close appended one command form"
    );
}
