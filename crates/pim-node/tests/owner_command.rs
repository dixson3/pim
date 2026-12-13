//! A caller-supplied owner command (`OpenOpts::owner`, `GlobalArgs::owner`)
//! opens a temporary `ladybug:` store without a bundled owner, as the CLI
//! does with its own executable; with nothing supplied, the handle keeps
//! the bundled-owner requirement and its error. The test owner binary of
//! this package (`pim-node-test-owner`, the same `pim_owner::cli` entry
//! as `pim-owner`) is the owner.
//!
//! Copyright (c) 2026 James Dixson (dixson3). MIT License.

mod support;

use std::path::Path;

use pim_app::node::NodeCommand;
use pim_app::store::GlobalArgs;
use pim_embed::front::OwnerCommand;
use pim_embed::{OpenOpts, Pim};
use serde_json::json;
use support::*;

fn lb(store: &Path) -> String {
    format!("ladybug:{}", store.display())
}

fn owner() -> OwnerCommand {
    OwnerCommand::new(env!("CARGO_BIN_EXE_pim-node-test-owner"), &["serve"]).unwrap()
}

#[test]
fn a_caller_supplied_owner_opens_a_ladybug_store() {
    let dir = tmpdir();
    let store = dir.path().join("store");
    let cwd = dir.path();
    let mut p = Pim::open(
        &lb(&store),
        Some("work"),
        OpenOpts {
            actor: Some("embedder".into()),
            replica: Some("rep-e".into()),
            cwd: Some(cwd.to_path_buf()),
            create: true,
            owner: Some(owner()),
            ..OpenOpts::default()
        },
    )
    .unwrap();
    let made = p
        .verb(
            "node_create",
            json!({"kind": "task", "prop-str": ["title=e"]}),
        )
        .unwrap();
    assert!(
        made.receipt.is_some(),
        "an owner-served commit has a receipt"
    );

    // What the CLI does with the same owner command: `node::run` opens the
    // store in `Existing` mode with `global.owner` set.
    let global = GlobalArgs {
        store: Some(lb(&store)),
        namespace: Some("work".into()),
        replica: Some("rep-c".into()),
        actor: Some("cli".into()),
        owner: Some(owner()),
        ..Default::default()
    };
    let create = NodeCommand::Create(
        pim_app::from_value(json!({"kind": "task", "prop-str": ["title=c"]})).unwrap(),
    );
    let mut cx = pim_app::open(&global, cwd, pim_app::OpenMode::Existing).unwrap();
    pim_app::clear_last_receipt();
    let (cli, _) = pim_app::node::run_in(&create, &mut cx).unwrap();
    assert!(pim_app::take_last_receipt().is_some());
    drop(cx);

    // A handle opened from the same global options sees both writes.
    let mut q = Pim::open_global(global, cwd, false).unwrap();
    let listed = q.verb("node_list", json!({})).unwrap().data;
    assert_eq!(listed["count"], 2, "{listed}");
    let ids: Vec<_> = listed["nodes"]
        .as_array()
        .unwrap()
        .iter()
        .map(|n| n["id"].clone())
        .collect();
    assert!(ids.contains(&made.data["node"]["id"]) && ids.contains(&cli["node"]["id"]));
    drop((p, q));
    assert!(stop_owner(&store));
}

#[test]
fn without_an_owner_the_bundled_owner_is_still_required() {
    let dir = tmpdir();
    let store = dir.path().join("store");
    let e = match Pim::open(
        &lb(&store),
        Some("work"),
        OpenOpts {
            cwd: Some(dir.path().to_path_buf()),
            create: true,
            ..OpenOpts::default()
        },
    ) {
        Ok(_) => panic!("no owner and no bundle: the open must fail"),
        Err(e) => e,
    };
    let text = format!("[{}] {e}", e.code());
    assert!(text.contains("owner_unavailable"), "{text}");
    assert!(
        !store.exists(),
        "nothing is created before the owner is found"
    );
}
