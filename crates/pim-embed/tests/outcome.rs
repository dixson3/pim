//! Each handle call returns an [`Outcome`]: the `data`, the human rendering
//! and the receipt of the command it committed. `ladybug-memory:` issues
//! receipts and needs no owner; `edn:` issues none.
//!
//! Copyright (c) 2026 James Dixson (dixson3). MIT License.

use pim_embed::{OpenOpts, Outcome, Pim};
use serde_json::{Value, json};

// Used only by the tests that need the Ladybug engine.
#[cfg_attr(not(feature = "ladybug"), allow(dead_code))]
fn memory() -> Pim {
    Pim::open("ladybug-memory:", Some("work"), OpenOpts::default()).unwrap()
}

fn create(p: &mut Pim, title: &str) -> Outcome {
    p.verb(
        "node_create",
        json!({"kind": "task", "prop-str": [format!("title={title}")]}),
    )
    .unwrap()
}

// Used only by the tests that need the Ladybug engine.
#[cfg_attr(not(feature = "ladybug"), allow(dead_code))]
fn sequence(receipt: &Value) -> u64 {
    receipt["head"]["sequence"].as_u64().unwrap()
}

#[cfg(feature = "ladybug")]
#[test]
fn a_committing_call_returns_the_receipt_last_command_reports() {
    let mut p = memory();
    let first = create(&mut p, "one");
    assert_eq!(first.data["node"]["props"]["title"], "one");
    assert!(!first.human.is_empty(), "the human rendering is kept");
    let receipt = first.receipt.as_ref().expect("a committed command");
    assert_eq!(receipt["status"], "committed_applied");
    assert_eq!(first.receipt.as_ref(), p.last_command());

    // The next commit reports its own receipt, not the previous one.
    let second = create(&mut p, "two");
    let next = second.receipt.as_ref().expect("a committed command");
    assert!(sequence(next) > sequence(receipt), "{next} after {receipt}");
    assert_ne!(next["command_id"], receipt["command_id"]);
    assert_eq!(second.receipt.as_ref(), p.last_command());
}

#[cfg(feature = "ladybug")]
#[test]
fn the_receipt_follows_the_handle_to_another_thread() {
    let mut p = memory();
    let before = create(&mut p, "here").receipt.expect("a receipt");
    let (p, out) = std::thread::spawn(move || {
        let out = create(&mut p, "there");
        (p, out)
    })
    .join()
    .unwrap();
    let receipt = out
        .receipt
        .as_ref()
        .expect("a receipt from the other thread");
    assert!(sequence(receipt) > sequence(&before));
    assert_eq!(out.receipt.as_ref(), p.last_command());

    // Back on this thread, a read reports nothing from the other thread.
    let mut p = p;
    let read = p.verb("node_list", json!({})).unwrap();
    assert_eq!(read.data["count"], 2);
    assert_eq!(read.receipt, None);
    assert!(p.last_command().is_none());
}

#[cfg(feature = "ladybug")]
#[test]
fn a_read_returns_no_receipt_after_a_commit() {
    let mut p = memory();
    let made = create(&mut p, "x");
    assert!(made.receipt.is_some());
    let id = made.data["node"]["id"].clone();

    let shown = p.verb("node_show", json!({"id": id})).unwrap();
    assert_eq!(shown.data["node"]["id"], id);
    assert!(!shown.human.is_empty());
    assert_eq!(
        shown.receipt, None,
        "a read does not repeat the commit's receipt"
    );
    assert!(p.last_command().is_none());
}

#[cfg(feature = "ladybug")]
#[test]
fn a_failed_call_returns_no_receipt_after_a_commit() {
    let mut p = memory();
    assert!(create(&mut p, "x").receipt.is_some());
    let missing = "0".repeat(64);
    let e = p.verb("node_close", json!({"id": missing})).unwrap_err();
    assert_ne!(e.code(), "internal_error", "{e}");
    assert!(
        p.last_command().is_none(),
        "a failed call does not keep the previous receipt"
    );
    // An unknown verb fails before running and also clears it.
    assert!(create(&mut p, "y").receipt.is_some());
    p.verb("node_frob", Value::Null).unwrap_err();
    assert!(p.last_command().is_none());
}

#[test]
fn an_edn_store_commits_without_a_receipt() {
    let dir = tempfile::tempdir().unwrap();
    let uri = format!("edn:{}", dir.path().join("s.edn").display());
    let opts = OpenOpts {
        create: true,
        ..Default::default()
    };
    let mut p = Pim::open(&uri, Some("work"), opts).unwrap();
    let made = create(&mut p, "kept");
    assert_eq!(made.data["node"]["props"]["title"], "kept");
    assert_eq!(made.receipt, None);
    assert!(p.last_command().is_none());
    let listed = p.verb("node_list", json!({})).unwrap();
    assert_eq!(listed.data["count"], 1, "the commit landed");
}
