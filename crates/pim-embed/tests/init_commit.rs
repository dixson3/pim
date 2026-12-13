//! The known divergence of `init`, pinned on a `ladybug-memory:` store (a
//! journal-authority store): the bindings' behavior
//! (`InitCommit::OneCommand`) commits one command and reports its receipt;
//! the CLI's (`InitCommit::Steps`, `pim init`) runs without a transaction,
//! commits each write as its own command and reports no receipt. The
//! journal's command count is read from `head.sequence` of the receipt of
//! the next command.
//!
//! Copyright (c) 2026 James Dixson (dixson3). MIT License.

// Both tests run on a `ladybug-memory:` store.
#![cfg(feature = "ladybug")]

use std::path::Path;

use pim_embed::args::InitArgs;
use pim_embed::{InitCommit, OpenOpts, Pim};
use serde_json::{Value, json};

/// `init --app issue` with `commit`: (its receipt, commands in the journal
/// after it).
fn init(commit: InitCommit) -> (Option<Value>, u64) {
    let dir = tempfile::tempdir().unwrap();
    let mut p = Pim::open(
        "ladybug-memory:",
        Some("work"),
        OpenOpts {
            cwd: Some(dir.path().to_path_buf()),
            ..Default::default()
        },
    )
    .unwrap();
    let args: InitArgs = pim_app::from_value(json!({})).unwrap();
    let out = p
        .init_with(Path::new("."), Some("issue"), &args, commit)
        .unwrap();
    assert_eq!(out.data["namespace"], "work", "{}", out.data);
    let next = p
        .verb(
            "node_create",
            json!({"kind": "task", "prop-str": ["title=t"]}),
        )
        .unwrap();
    let sequence = next.receipt.expect("the next command has a receipt")["head"]["sequence"]
        .as_u64()
        .unwrap();
    (out.receipt, sequence - 1)
}

#[test]
fn the_bindings_init_is_one_command_with_a_receipt() {
    let (receipt, commands) = init(InitCommit::OneCommand);
    let receipt = receipt.expect("one command reports its receipt");
    assert_eq!(receipt["head"]["sequence"], 1);
    assert_eq!(commands, 1);
}

#[test]
fn the_cli_init_is_several_commands_without_a_receipt() {
    let (receipt, commands) = init(InitCommit::Steps);
    assert_eq!(receipt, None, "pim init reports no receipt");
    eprintln!("pim init committed {commands} commands");
    assert!(commands > 1, "each write is its own command: {commands}");
}
