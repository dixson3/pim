//! pim-embed without the `ladybug` feature (`cargo test -p pim-embed
//! --no-default-features`): the README quick start on an `edn:` store, an
//! EDN read session, the manifest without the Ladybug backends, and the
//! `unsupported` refusal of Ladybug stores through the handle, the CLI's
//! open and the low-level store. That `pim_embed::owner` is absent is a
//! `compile_fail` doc test in the crate documentation (src/lib.rs). Also:
//! the gate-command refusal on an `edn:` store, `store_identity` on `edn:`
//! and its `unsupported` refusal of Ladybug sources, and `prime` and `graph
//! export` on a `ladybug:` store refused by pim-app's open.
//!
//! Copyright (c) 2026 James Dixson (dixson3). MIT License.

#![cfg(not(feature = "ladybug"))]

use pim_embed::front::GlobalArgs;
use pim_embed::{Facade, OpenOpts, Pim, coerce_args};
use serde_json::{Value, json};

const NO_ENGINE: &str = "this build of pim has no Ladybug engine";

fn edn_handle(dir: &std::path::Path) -> Pim {
    let store = format!("edn:{}", dir.join("store.edn").display());
    Pim::open(
        &store,
        Some("work"),
        OpenOpts {
            actor: Some("ann".into()),
            cwd: Some(dir.to_path_buf()),
            create: true,
            ..OpenOpts::default()
        },
    )
    .unwrap()
}

fn assert_no_engine(e: &pim_core::Error, store: &str) {
    assert_eq!(e.code(), "unsupported", "{e}");
    let m = e.to_string();
    assert!(m.contains(NO_ENGINE), "{m}");
    assert!(m.contains(&format!("opening the store {store}")), "{m}");
}

#[test]
fn the_quick_start_runs_on_an_edn_store() {
    let dir = tempfile::tempdir().unwrap();
    let mut pim = edn_handle(dir.path());
    pim.init(dir.path().to_str().unwrap(), "issue", json!({}))
        .unwrap();
    let args = |v: Value| coerce_args(v).unwrap();
    let created = pim
        .run("create", &args(json!({"title": "Write the guide"})), None)
        .unwrap();
    let id = created.data["node"]["id"].as_str().unwrap().to_string();
    let ready = pim.run("ready", &args(json!({})), None).unwrap();
    assert_eq!(ready.data["ready"][0]["id"], id);
    let claimed = pim.run("claim", &args(json!({"id": id})), None).unwrap();
    assert_eq!(claimed.data["node"]["props"]["status"], "in_progress");
    assert_eq!(claimed.data["node"]["props"]["assignee"], "ann");
    let closed = pim
        .run("close", &args(json!({"id": id, "reason": "done"})), None)
        .unwrap();
    assert_eq!(closed.data["node"]["status"], "closed");
    assert_eq!(closed.receipt, None, "edn: issues no receipt");
}

#[test]
fn an_edn_read_session_keeps_its_capture() {
    let dir = tempfile::tempdir().unwrap();
    let mut pim = edn_handle(dir.path());
    pim.verb("node_create", json!({"kind": "task"})).unwrap();
    let session = pim.read_session().unwrap();
    pim.verb("node_create", json!({"kind": "task"})).unwrap();
    assert_eq!(session.execute("node_list", json!({})).unwrap()["count"], 1);
    assert_eq!(pim.verb("node_list", json!({})).unwrap().data["count"], 2);
    assert_eq!(session.cursor()["seq"], 1);
}

#[test]
fn capabilities_omit_the_ladybug_backends() {
    let m = pim_embed::capabilities(Value::Null).unwrap();
    assert_eq!(m["build"]["features"], json!({"ladybug": false}));
    assert!(m["build"]["native"].is_null());
    let backends = m["backends"].as_object().unwrap();
    assert!(!backends.contains_key("ladybug"), "{backends:?}");
    assert!(!backends.contains_key("ladybug-memory"), "{backends:?}");
    assert!(backends.contains_key("edn") && backends.contains_key("offline"));
    // `result_digest` needs no store.
    let d = pim_embed::result_digest("fail", Value::Null, Value::Null, Some("x"));
    assert_eq!(d.len(), 64);
}

#[test]
fn opening_ladybug_stores_is_unsupported() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("store");
    let persistent = format!("ladybug:{}", path.display());
    for store in ["ladybug-memory:", persistent.as_str()] {
        for create in [false, true] {
            let opts = OpenOpts {
                create,
                cwd: Some(dir.path().to_path_buf()),
                ..OpenOpts::default()
            };
            let e = Pim::open(store, Some("work"), opts).err().unwrap();
            assert_no_engine(&e, store);
        }
        // The CLI's open defers to the first call, which is refused.
        let global = GlobalArgs {
            store: Some(store.to_string()),
            namespace: Some("work".into()),
            ..GlobalArgs::default()
        };
        let mut pim = Pim::open_global(global, dir.path(), true).unwrap();
        let e = pim.verb("node_list", json!({})).unwrap_err();
        assert_no_engine(&e, store);
    }
    assert!(!path.exists(), "nothing is created");
}

#[test]
fn the_low_level_store_opens_only_edn_and_offline() {
    let dir = tempfile::tempdir().unwrap();
    let plain = dir.path().join("store");
    let plain = plain.to_str().unwrap();
    for (path, store) in [
        (":memory:", "ladybug-memory:".to_string()),
        ("", "ladybug-memory:".to_string()),
        (plain, format!("ladybug:{plain}")),
    ] {
        let e = Facade::open(path, None, None).err().unwrap();
        assert_no_engine(&e, &store);
    }
    assert!(!dir.path().join("store").exists());
    let edn = format!("edn:{}", dir.path().join("low.edn").display());
    let f = Facade::open(&edn, None, Some("work")).unwrap();
    assert_eq!(f.backend(), "edn");
}

/// The gate-command policy needs no engine: a handle that sets no policy
/// refuses an explicit `run` on an `edn:` store, records nothing and
/// spawns nothing.
#[test]
fn an_edn_handle_refuses_gate_commands_by_default() {
    use pim_core::gate::{self, Composition, Condition, GateSpec};
    let dir = tempfile::tempdir().unwrap();
    let mut pim = edn_handle(dir.path());
    pim.init(dir.path().to_str().unwrap(), "issue", Value::Null)
        .unwrap();
    let marker = dir.path().join("ran");
    let command = format!("touch '{}'", marker.display());
    let spec = GateSpec::new(Composition::All, vec![Condition::command("c", &command)]);
    let m = gate::create_gate(&spec, Default::default()).unwrap();
    let props = serde_json::to_value(&m.op).unwrap()["props"].clone();
    let prop: Vec<String> = props
        .as_object()
        .unwrap()
        .iter()
        .map(|(k, v)| format!("{k}={v}"))
        .collect();
    let g = pim
        .verb(
            "node_create",
            json!({"kind": "gate", "prop": prop, "prop-str": ["title=g"]}),
        )
        .unwrap()
        .data["node"]["id"]
        .as_str()
        .unwrap()
        .to_string();
    let before = std::fs::read(dir.path().join("store.edn")).unwrap();
    let e = pim
        .builtin(
            "gate.resolve",
            &coerce_args(json!({"gate": g, "run": true})).unwrap(),
        )
        .unwrap_err();
    assert_eq!(e.code(), "unsupported", "{e}");
    let d = pim_app::envelope::error_details(&e);
    assert_eq!(d["reason"], "gate_command_refused", "{d:?}");
    assert_eq!(d["gate"], g, "{d:?}");
    assert_eq!(d["commands"][0]["command"], command, "{d:?}");
    assert!(!marker.exists(), "no command ran");
    assert_eq!(std::fs::read(dir.path().join("store.edn")).unwrap(), before);
}

/// `store_identity` reports an `edn:` store, an `offline:` EDN store file
/// and an `offline:` EDN archive (`graph export` of the store) without the
/// engine.
#[test]
fn store_identity_reports_an_edn_store() {
    let dir = tempfile::tempdir().unwrap();
    let mut pim = edn_handle(dir.path());
    pim.verb("node_create", json!({"kind": "task"})).unwrap();
    let id = pim.store_identity().unwrap();
    assert_eq!(id["backend"], "edn");
    assert!(id["store_id"].is_string() && id["head"].is_string(), "{id}");
    assert_eq!(id["seq"], 1);
    assert_ne!(id["store_id"], id["journal_id"]);
    let offline = Pim::open(
        "offline:store.edn",
        Some("work"),
        OpenOpts {
            cwd: Some(dir.path().to_path_buf()),
            ..OpenOpts::default()
        },
    )
    .unwrap()
    .store_identity()
    .unwrap();
    assert_eq!(offline["backend"], "offline");
    for key in ["store_id", "journal_id", "head", "seq"] {
        assert_eq!(offline[key], id[key], "{key}");
    }
    let opts = json!({"store": "edn:store.edn", "cwd": dir.path()});
    pim_embed::graph_export_value("file:archive.edn", opts).unwrap();
    let archive = pim_app::graph::store_identity(
        &pim_app::store::StoreUri::Offline(dir.path().join("archive.edn")),
        None,
    )
    .unwrap();
    for key in ["store_id", "journal_id", "head", "seq"] {
        assert_eq!(archive[key], id[key], "{key}");
    }
}

/// `store_identity` of a `ladybug:` store, an `offline:` directory (a
/// Ladybug store's journal) and an `offline:` file that is neither an EDN
/// archive nor an EDN store file (which only the engine could recognise
/// as a Ladybug authority backup) is `unsupported`.
#[test]
fn store_identity_of_a_ladybug_source_is_unsupported() {
    use pim_app::store::StoreUri;
    let dir = tempfile::tempdir().unwrap();
    let lb = dir.path().join("lb");
    let e = pim_app::graph::store_identity(&StoreUri::Ladybug(lb.clone()), None).unwrap_err();
    assert_eq!(e.code(), "unsupported", "{e}");
    let m = e.to_string();
    assert!(m.contains(NO_ENGINE), "{m}");
    assert!(
        m.contains(&format!("store identity of ladybug:{}", lb.display())),
        "{m}"
    );
    assert!(!lb.exists(), "nothing is created");

    std::fs::create_dir(&lb).unwrap();
    let e = pim_app::graph::store_identity(&StoreUri::Offline(lb.clone()), None).unwrap_err();
    assert_eq!(e.code(), "unsupported", "{e}");
    let m = e.to_string();
    assert!(m.contains(NO_ENGINE), "{m}");
    assert!(m.contains("store identity of the store directory"), "{m}");

    let backup = dir.path().join("backup.edn");
    std::fs::write(&backup, "{:store-id \"x\"}\n").unwrap();
    let e = pim_app::graph::store_identity(&StoreUri::Offline(backup), None).unwrap_err();
    assert_eq!(e.code(), "unsupported", "{e}");
    let m = e.to_string();
    assert!(m.contains(NO_ENGINE), "{m}");
    assert!(m.contains("store identity of"), "{m}");
    assert!(m.contains("Ladybug authority backup"), "{m}");
}

/// The JSON entries for `prime` and `graph export` on a `ladybug:` store
/// attach no owner; pim-app's open refuses the store with `unsupported`.
#[test]
fn prime_and_graph_export_on_a_ladybug_store_are_unsupported() {
    let dir = tempfile::tempdir().unwrap();
    let lb = dir.path().join("lb");
    let store = format!("ladybug:{}", lb.display());
    let opts = json!({"store": store, "cwd": dir.path()});
    let e = pim_embed::prime_value(json!({}), opts.clone(), "test").unwrap_err();
    assert_eq!(e.code(), "unsupported", "{e}");
    assert!(e.to_string().contains(NO_ENGINE), "{e}");
    let e = pim_embed::graph_export_value("file:out.edn", opts).unwrap_err();
    assert_eq!(e.code(), "unsupported", "{e}");
    assert!(e.to_string().contains(NO_ENGINE), "{e}");
    assert!(!lb.exists(), "nothing is created");
    assert!(!dir.path().join("out.edn").exists());
}
