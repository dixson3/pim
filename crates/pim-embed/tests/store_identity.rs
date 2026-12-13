//! `Pim::store_identity` on `edn:`, `offline:` and `ladybug-memory:` stores.
//! The `ladybug:` case needs an owner binary and lives in
//! `crates/pim-node/tests/ladybug_bindings.rs`. The Ladybug cases compile
//! only with the `ladybug` feature; `tests/no_engine.rs` covers a build
//! without it.
//!
//! Author: James Dixson (`dixson3`). License: MIT.

use std::path::Path;

use pim_embed::{OpenOpts, Pim};
use serde_json::{Value, json};

fn open(store: &str, dir: &Path, create: bool) -> Pim {
    Pim::open(
        store,
        Some("work"),
        OpenOpts {
            cwd: Some(dir.to_path_buf()),
            create,
            actor: Some("tester".into()),
            ..Default::default()
        },
    )
    .unwrap()
}

fn task(pim: &mut Pim, title: &str) {
    pim.verb(
        "node_create",
        json!({"kind": "task", "prop-str": [format!("title={title}")]}),
    )
    .unwrap();
}

/// The `:id` of the store file's header line.
fn header_id(file: &Path) -> String {
    let text = std::fs::read_to_string(file).unwrap();
    let first = text.lines().next().unwrap();
    let rest = first.split_once(":id \"").unwrap().1;
    rest.split_once('"').unwrap().0.to_owned()
}

#[test]
fn edn_identity_matches_the_cursor_header_and_export() {
    let dir = tempfile::tempdir().unwrap();
    let mut pim = open("edn:work.edn", dir.path(), true);
    pim.init(dir.path().to_str().unwrap(), "issue", Value::Null)
        .unwrap();
    task(&mut pim, "one");

    let id = pim.store_identity().unwrap();
    let cursor = pim.read_session().unwrap().cursor();
    assert_eq!(id["backend"], "edn");
    for key in ["store_id", "head", "seq"] {
        assert_eq!(id[key], cursor[key], "{key}");
    }
    assert!(id["head"].is_string() && id["seq"].is_u64());
    assert_eq!(id["store_id"], header_id(&dir.path().join("work.edn")));
    let journal = id["journal_id"].as_str().unwrap();
    assert_ne!(journal, id["store_id"].as_str().unwrap());
    assert!(pim.last_command().is_none(), "a read issues no receipt");

    task(&mut pim, "two");
    let after = pim.store_identity().unwrap();
    assert_eq!(after["store_id"], id["store_id"]);
    assert_eq!(after["journal_id"], id["journal_id"]);
    assert_ne!(after["head"], id["head"]);
    assert_eq!(after["seq"], id["seq"].as_u64().unwrap() + 1);

    let opts = json!({"store": "edn:work.edn", "cwd": dir.path()});
    let exported = pim_embed::graph_export_value("file:out.edn", opts.clone()).unwrap();
    assert_eq!(exported.data["head"], after["head"]);
    assert_eq!(exported.data["journal_id"], after["journal_id"]);
    assert_eq!(
        pim.store_identity().unwrap(),
        after,
        "an export writes nothing"
    );

    let mut fork_opts = opts;
    fork_opts["store"] = json!("edn:forked.edn");
    pim_embed::graph_fork_value("file:out.edn", fork_opts).unwrap();
    let forked = open("edn:forked.edn", dir.path(), false)
        .store_identity()
        .unwrap();
    assert_ne!(forked["store_id"], after["store_id"]);
}

#[test]
fn offline_identity_over_an_edn_file_reports_the_file() {
    let dir = tempfile::tempdir().unwrap();
    let mut pim = open("edn:work.edn", dir.path(), true);
    pim.init(dir.path().to_str().unwrap(), "issue", Value::Null)
        .unwrap();
    task(&mut pim, "one");
    let live = pim.store_identity().unwrap();
    let offline = open("offline:work.edn", dir.path(), false)
        .store_identity()
        .unwrap();
    assert_eq!(offline["backend"], "offline");
    for key in ["store_id", "journal_id", "head", "seq"] {
        assert!(!offline[key].is_null(), "{key}");
        assert_eq!(offline[key], live[key], "{key}");
    }
}

/// A Ladybug store directory with the events of an `edn:` store of two
/// tasks, built without an owner, in `dir/lb`.
#[cfg(feature = "ladybug")]
fn ladybug_journal(dir: &Path) -> std::path::PathBuf {
    let mut pim = open("edn:work.edn", dir, true);
    pim.init(dir.to_str().unwrap(), "issue", Value::Null)
        .unwrap();
    task(&mut pim, "one");
    task(&mut pim, "two");
    let events = pim_app::graph::offline_events(&dir.join("work.edn")).unwrap();
    let lb = dir.join("lb");
    pim_ladybug::LadybugStore::create_journal_from_events(
        &lb,
        &pim_ladybug::EngineConfig::default(),
        &events,
        |_| Ok(()),
    )
    .unwrap();
    lb
}

#[cfg(feature = "ladybug")]
#[test]
fn offline_identity_over_a_ladybug_journal_directory_is_null() {
    let dir = tempfile::tempdir().unwrap();
    ladybug_journal(dir.path());
    let id = open("offline:lb", dir.path(), false)
        .store_identity()
        .unwrap();
    assert_eq!(
        id,
        json!({"backend": "offline", "store_id": null, "journal_id": null,
               "head": null, "seq": null})
    );
}

#[cfg(feature = "ladybug")]
#[test]
fn offline_identity_refuses_a_directory_that_is_not_a_ladybug_store() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir(dir.path().join("empty")).unwrap();
    let uri = pim_app::store::StoreUri::Offline(dir.path().join("empty"));
    let err = pim_app::graph::store_identity(&uri, None).unwrap_err();
    assert_eq!(err.code(), "unsupported", "{err}");
    assert!(err.to_string().contains("not a pim-ladybug store"), "{err}");
}

#[cfg(feature = "ladybug")]
#[test]
fn offline_identity_over_a_ladybug_authority_backup_reports_the_backup() {
    let dir = tempfile::tempdir().unwrap();
    let lb = ladybug_journal(dir.path());
    let global = pim_app::store::GlobalArgs {
        store: Some(format!("ladybug:{}", lb.display())),
        ..Default::default()
    };
    pim_app::graph::export(&global, dir.path(), Path::new("backup.edn")).unwrap();
    let backup = pim_ladybug::LadybugStore::backup_authority_at(&lb).unwrap();
    let id = open("offline:backup.edn", dir.path(), false)
        .store_identity()
        .unwrap();
    assert_eq!(
        id,
        json!({"backend": "offline", "store_id": backup.store_id,
               "journal_id": backup.journal_id,
               "head": {"sequence": backup.head.sequence, "id": backup.head.id},
               "seq": backup.head.sequence})
    );
}

#[cfg(feature = "ladybug")]
#[test]
fn ladybug_memory_identity_matches_the_last_receipt() {
    let dir = tempfile::tempdir().unwrap();
    let mut pim = open("ladybug-memory:", dir.path(), true);
    pim.init(dir.path().to_str().unwrap(), "issue", Value::Null)
        .unwrap();
    task(&mut pim, "one");
    let receipt = pim.last_command().cloned().expect("a committing call");
    let id = pim.store_identity().unwrap();
    assert!(pim.last_command().is_none(), "a read clears the receipt");
    assert_eq!(id["backend"], "ladybug-memory");
    assert_eq!(id["journal_id"], receipt["journal_id"]);
    assert_eq!(id["head"], receipt["head"]);
    assert_eq!(id["seq"], id["head"]["sequence"]);
    assert!(id["store_id"].is_string());
    assert_ne!(id["store_id"], id["journal_id"]);

    task(&mut pim, "two");
    let receipt = pim.last_command().cloned().unwrap();
    let after = pim.store_identity().unwrap();
    assert_eq!(after["head"], receipt["head"]);
    assert_eq!(after["store_id"], id["store_id"]);
    assert_eq!(after["seq"], id["seq"].as_u64().unwrap() + 1);
}
