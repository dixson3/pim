//! plan-005 Issue 2.1: the generic verbs through the `#[napi] class Pim`
//! (called as plain Rust; JS value conversion is only in the N-API glue),
//! over a `ladybug-memory:` store owned by the handle (write, then read
//! back through a fresh session on the same store), plus the
//! `[code] message` error shape and the refusal of the retired `git:`
//! scheme. The owner-served persistent LadybugDB roundtrip (reopen through
//! the bundled owner) is in `tests/ladybug_bindings.rs`.

mod support;

use pim_node::facade::OpenOpts;
use pim_node::{OpenOptions, Pim};
use serde_json::{Value, json};

fn opts(create: bool) -> Option<OpenOptions> {
    Some(OpenOptions {
        actor: Some("tester".into()),
        create: Some(create),
        ..Default::default()
    })
}

fn id_of(v: &Value) -> String {
    v["node"]["id"].as_str().expect("node id").to_owned()
}

/// Every generic verb once, then read back through a fresh session.
fn verbs_roundtrip_on(store: &str) {
    let (mut fresh, a) = {
        let mut pim = Pim::open(store.into(), Some("work".into()), opts(true)).unwrap();
        assert_eq!(pim.store_uri(), store);

        let v = pim
            .node_create(json!({"kind": "issue", "prop-str": ["title=hello"], "label": ["mem"]}))
            .unwrap();
        let a = id_of(&v);
        assert_eq!(v["node"]["props"]["title"], "hello");
        assert_eq!(v["node"]["labels"], json!(["mem"]));
        let b = id_of(
            &pim.node_create(json!({"kind": "issue", "prop": ["n=1"]}))
                .unwrap(),
        );

        // Unique prefix resolves like the CLI.
        let v = pim.node_show(json!({"id": &a[..12]})).unwrap();
        assert_eq!(v["node"]["id"], a);

        let v = pim
            .node_update(json!({"id": a, "set-str": ["title=renamed"], "add-label": ["x"]}))
            .unwrap();
        assert_eq!(v["node"]["props"]["title"], "renamed");

        pim.label_add(json!({"id": a, "label": "y"})).unwrap();
        let v = pim.label_rm(json!({"id": a, "label": "x"})).unwrap();
        assert_eq!(v["node"]["labels"], json!(["mem", "y"]), "{v}");

        let v = pim
            .edge_add(json!({"from": a, "to": b, "type": "blocks"}))
            .unwrap();
        let edge = v["edge"]["id"].as_str().unwrap().to_owned();
        let v = pim.edge_list(json!({"id": a})).unwrap();
        assert_eq!(v["edges"][0]["to"], b, "{v}");
        let v = pim.edge_list(json!({"id": b, "incoming": true})).unwrap();
        assert_eq!(v["direction"], "incoming");
        assert_eq!(v["edges"].as_array().unwrap().len(), 1);
        let v = pim.edge_rm(json!({"from": a, "edge": edge})).unwrap();
        assert_eq!(v["removed"], edge);

        pim.comment(json!({"id": a, "text": "a note", "by": "alice"}))
            .unwrap();
        pim.ref_add(json!({"node": a, "kind": "url", "target": "https://example.org"}))
            .unwrap();
        let v = pim.ref_list(json!({"node": a})).unwrap();
        assert_eq!(v["refs"].as_array().unwrap().len(), 1, "{v}");

        let v = pim.node_close(json!({"id": b, "reason": "done"})).unwrap();
        assert_eq!(v["node"]["status"], "closed");
        let v = pim.node_list(Some(json!({"closed": true}))).unwrap();
        assert_eq!(v["count"], 1);
        pim.node_reopen(json!({"id": b})).unwrap();
        let v = pim.node_list(Some(json!({"open": true}))).unwrap();
        assert_eq!(v["count"], 2);
        pim.node_rm(json!({"id": b, "yes": true})).unwrap();
        let v = pim.node_list(None).unwrap();
        assert_eq!(v["count"], 1);

        let v = pim.namespace_list().unwrap();
        assert!(v["namespaces"].is_array(), "{v}");
        let fresh = pim
            .facade()
            .context()
            .new_session("fresh", Some("tester".into()))
            .unwrap();
        (fresh, a)
    };

    // A fresh session reads committed state only: the node is there.
    let id = pim_core::NodeId::parse(&a).unwrap();
    let node = pim_app::with_store!(&mut fresh.handle.opened, s => {
        pim_core::GraphRead::node(s, &id)
    })
    .unwrap()
    .expect("committed node");
    assert_eq!(node.props["title"], "renamed");
    assert_eq!(node.labels.iter().collect::<Vec<_>>(), ["mem", "y"]);
}

#[test]
fn verbs_refuse_an_unknown_scheme() {
    let dir = tempfile::tempdir().unwrap();
    let db = dir.path().join("pim.db");
    for create in [false, true] {
        let e = match Pim::open(
            format!("unknown:{}", db.display()),
            Some("work".into()),
            opts(create),
        ) {
            Err(e) => e.reason.clone(),
            Ok(_) => panic!("an unknown locator must be refused"),
        };
        assert!(e.starts_with("[invalid_args]"), "{e}");
    }
    assert!(!db.exists(), "nothing created");
}

#[test]
fn verbs_roundtrip_ladybug_memory() {
    verbs_roundtrip_on("ladybug-memory:");
}

/// The retired `git:` scheme is refused by every open path (napi class,
/// low-level store, facade with a bundled owner), with or without
/// `create`, before anything is created and with no fallback store.
#[test]
fn verbs_refuse_the_retired_git_scheme() {
    let dir = support::tmpdir();
    let repo = dir.path().join("pim.git");
    let uri = format!("git:{}", repo.display());
    for create in [false, true] {
        let e = match Pim::open(uri.clone(), Some("work".into()), opts(create)) {
            Err(e) => e.reason.clone(),
            Ok(_) => panic!("git: must be refused"),
        };
        assert!(e.starts_with("[unsupported] "), "{e}");
        assert!(e.contains("retired"), "{e}");
        let e = match pim_node::facade::Pim::open(
            &uri,
            Some("work"),
            OpenOpts {
                create,
                owner_dir: Some(support::bundle().to_path_buf()),
                ..OpenOpts::default()
            },
        ) {
            Err(e) => e,
            Ok(_) => panic!("git: must be refused"),
        };
        assert_eq!(e.code(), "unsupported");
    }
    let e = match pim_node::PimStore::open(uri.clone(), None, None) {
        Err(e) => e.reason.clone(),
        Ok(_) => panic!("git: must be refused"),
    };
    assert!(e.starts_with("[unsupported] "), "{e}");
    assert!(!repo.exists(), "nothing created");
    assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 0);
}

/// `init` then the app verbs over the bound namespace: `app_show`,
/// `app_bind` of a second namespace, `namespace_list`.
#[test]
fn verbs_roundtrip_init_and_app() {
    let dir = tempfile::tempdir().unwrap();
    let store = "ladybug-memory:".to_string();
    let mut pim = Pim::open(store, Some("work".into()), opts(true)).unwrap();
    std::fs::write(
        dir.path().join("my issue.edn"),
        include_bytes!("../../../apps/issue.app.edn"),
    )
    .unwrap();
    let v = pim
        .init(
            dir.path().display().to_string(),
            "file:my%20issue.edn".into(),
            None,
        )
        .unwrap();
    assert_eq!(v["app"], "issue", "{v}");
    assert!(
        !dir.path().join(".pim/pim.json").exists(),
        "a process-local store has nothing durable to record"
    );

    let v = pim.app_show(json!({"app": "issue"})).unwrap();
    assert_eq!(v["app"]["name"], "issue", "{v}");
    let v = pim
        .app_bind(json!({"ns": "other", "app": "issue"}))
        .unwrap();
    assert_eq!(v["namespace"], "other");
    let v = pim.namespace_list().unwrap();
    let names: Vec<&str> = v["namespaces"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|n| n["namespace"].as_str())
        .collect();
    assert!(names.contains(&"work") && names.contains(&"other"), "{v}");

    // Bound now: the spec validates generic writes.
    let e = pim.node_create(json!({"kind": "nope"})).unwrap_err();
    assert!(e.reason.starts_with("[appspec_violation] "), "{}", e.reason);
}

/// Errors are thrown as `[code] message`.
#[test]
fn verbs_roundtrip_error_codes() {
    let dir = support::tmpdir();

    // Missing persistent store without `create` (through the bundled
    // owner): not_found, nothing created.
    let missing = dir.path().join("missing");
    let e = match pim_node::facade::Pim::open(
        &format!("ladybug:{}", missing.display()),
        None,
        OpenOpts {
            owner_dir: Some(support::bundle().to_path_buf()),
            ..OpenOpts::default()
        },
    ) {
        Err(e) => e,
        Ok(_) => panic!("a missing store must be not_found"),
    };
    assert_eq!(e.code(), "not_found", "{e}");
    assert!(!missing.exists());

    let mut pim = Pim::open("ladybug-memory:".into(), Some("work".into()), opts(true)).unwrap();
    let e = pim.node_show(json!({"id": "ffffffff"})).unwrap_err();
    assert!(e.reason.starts_with("[invalid_args] "), "{}", e.reason);
    let e = pim.node_show(json!({"id": "ffffffffffff"})).unwrap_err();
    assert!(e.reason.starts_with("[not_found] "), "{}", e.reason);

    // Unknown key / missing field / bad conflict: invalid_args.
    let e = pim
        .node_create(json!({"kind": "issue", "bogus": 1}))
        .unwrap_err();
    assert!(e.reason.starts_with("[invalid_args] "), "{}", e.reason);
    let e = pim.node_show(json!({})).unwrap_err();
    assert!(e.reason.starts_with("[invalid_args] "), "{}", e.reason);
    let e = pim
        .node_list(Some(json!({"open": true, "closed": true})))
        .unwrap_err();
    assert!(e.reason.starts_with("[invalid_args] "), "{}", e.reason);

    // The facade rejects unknown verbs with the same code.
    let e = pim.facade().verb("node_frob", Value::Null).unwrap_err();
    assert_eq!(e.code(), "invalid_args");
}
