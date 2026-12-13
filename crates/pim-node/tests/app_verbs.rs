//! plan-005 Issue 2.2: app verbs (`run`) and builtins (`builtin`) through
//! the `#[napi] class Pim`, called as plain Rust against `ladybug-memory:`
//! stores owned by the handle (a cargo test binary has no bundled
//! LadybugDB owner — the owner-served path is `tests/ladybug_bindings.rs`).

use pim_core::gate::{self, Condition, GateSpec};
use pim_node::{OpenOptions, Pim};
use serde_json::{Value, json};

fn store_in(_dir: &std::path::Path) -> String {
    "ladybug-memory:".into()
}

fn open(store: &str, ns: &str, create: bool) -> Pim {
    Pim::open(
        store.into(),
        Some(ns.into()),
        Some(OpenOptions {
            actor: Some("agent".into()),
            create: Some(create),
            // `app_verbs_gate_resolve_run_switch` runs a gate command.
            gate_commands: Some(true),
            ..Default::default()
        }),
    )
    .unwrap()
}

fn id_of(v: &Value) -> String {
    v["node"]["id"].as_str().expect("node id").to_owned()
}

fn ready_ids(v: &Value) -> Vec<String> {
    v["ready"]
        .as_array()
        .expect("ready array")
        .iter()
        .map(|n| n["id"].as_str().unwrap().to_owned())
        .collect()
}

/// `init` on an already-open handle, then `run('create')` on the same
/// handle: the bound spec is re-resolved per call (stale-`Resolved`
/// regression).
#[test]
fn app_verbs_init_then_run_on_same_handle() {
    let dir = tempfile::tempdir().unwrap();
    let mut pim = open(&store_in(dir.path()), "work", true);

    // Unbound: no app commands yet.
    let e = pim
        .run("create".into(), Some(json!({"title": "t"})), None)
        .unwrap_err();
    assert!(e.reason.starts_with("[invalid_args] "), "{}", e.reason);

    pim.init(dir.path().display().to_string(), "issue".into(), None)
        .unwrap();
    let v = pim
        .run("create".into(), Some(json!({"title": "first"})), None)
        .unwrap();
    assert_eq!(v["node"]["kind"], "task", "{v}");
    assert_eq!(v["node"]["props"]["title"], "first");
    assert_eq!(
        v["node"]["props"]["app"], "issue",
        "stamped by the bound app"
    );
}

/// `appBind` then `run` on the same handle.
#[test]
fn app_verbs_bind_then_run_on_same_handle() {
    let dir = tempfile::tempdir().unwrap();
    let store = store_in(dir.path());
    // Import `issue` into the store (binds `work`), then switch the same
    // handle to the unbound namespace `other`.
    let mut pim = open(&store, "work", true);
    pim.init(dir.path().display().to_string(), "issue".into(), None)
        .unwrap();
    pim.facade()
        .call(|cx| {
            cx.locator.namespace = Some("other".into());
            Ok(())
        })
        .unwrap();
    let e = pim
        .run("create".into(), Some(json!({"title": "t"})), None)
        .unwrap_err();
    assert!(e.reason.starts_with("[invalid_args] "), "{}", e.reason);

    pim.app_bind(json!({"ns": "other", "app": "issue"}))
        .unwrap();
    let v = pim
        .run("create".into(), Some(json!({"title": "bound"})), None)
        .unwrap();
    assert_eq!(v["node"]["ns"], "other", "{v}");
    assert_eq!(v["node"]["props"]["app"], "issue");
}

/// `create -> claim -> ready -> close`, with `ready --explain` passed as a
/// JSON boolean and as the string form.
#[test]
fn app_verbs_create_claim_ready_close() {
    let dir = tempfile::tempdir().unwrap();
    let mut pim = open(&store_in(dir.path()), "work", true);
    pim.init(dir.path().display().to_string(), "issue".into(), None)
        .unwrap();

    let a = id_of(
        &pim.run(
            "create".into(),
            Some(json!({"title": "a", "priority": "p1"})),
            None,
        )
        .unwrap(),
    );
    let b = id_of(
        &pim.run(
            "create".into(),
            Some(json!({"title": "b", "needs": a})),
            None,
        )
        .unwrap(),
    );

    let v = pim
        .run("claim".into(), Some(json!({"id": a})), Some("alice".into()))
        .unwrap();
    assert_eq!(v["node"]["effective_status"], "in_progress", "{v}");
    assert_eq!(v["node"]["props"]["assignee"], "alice");

    // Without `explain`: no `blocked` key; b waits on a.
    let v = pim.run("ready".into(), None, None).unwrap();
    assert!(v.get("blocked").is_none(), "{v}");
    assert!(!ready_ids(&v).contains(&b));
    // Switch as a JSON boolean, then as the string form.
    for explain in [json!(true), json!("true")] {
        let v = pim
            .run("ready".into(), Some(json!({"explain": explain})), None)
            .unwrap();
        let blocked = v["blocked"].as_array().expect("blocked with explain");
        assert_eq!(blocked[0]["id"], b, "{v}");
    }
    let v = pim
        .run("ready".into(), Some(json!({"explain": false})), None)
        .unwrap();
    assert!(v.get("blocked").is_none(), "{v}");
    // Same builtin through `builtin()`.
    let v = pim
        .builtin("readiness".into(), Some(json!({"explain": true})))
        .unwrap();
    assert!(v["blocked"].is_array(), "{v}");

    let v = pim
        .run(
            "close".into(),
            Some(json!({"id": a, "reason": "done"})),
            None,
        )
        .unwrap();
    assert_eq!(v["node"]["effective_status"], "closed", "{v}");
    let v = pim.run("ready".into(), None, None).unwrap();
    assert!(ready_ids(&v).contains(&b), "{v}");

    // Bad switch value / unknown key / non-string value: invalid_args.
    for args in [
        json!({"explain": "maybe"}),
        json!({"bogus": "x"}),
        json!({"explain": 1}),
    ] {
        let e = pim.run("ready".into(), Some(args), None).unwrap_err();
        assert!(e.reason.starts_with("[invalid_args] "), "{}", e.reason);
    }
}

/// `builtin('gate.resolve', {run: true})` runs the gate's command
/// conditions; `{run, reject}` conflict; `gate.show` reads it back.
#[test]
fn app_verbs_gate_resolve_run_switch() {
    let dir = tempfile::tempdir().unwrap();
    let mut pim = open(&store_in(dir.path()), "work", true);
    pim.init(dir.path().display().to_string(), "issue".into(), None)
        .unwrap();

    // Seed a command gate through the generic verb (gate spec as a JSON prop).
    let m = gate::create_gate(
        &GateSpec::single(Condition::command("ok", "exit 0")),
        Default::default(),
    )
    .unwrap();
    let props = serde_json::to_value(&m.op).unwrap()["props"].clone();
    let prop: Vec<String> = props
        .as_object()
        .unwrap()
        .iter()
        .map(|(k, v)| format!("{k}={v}"))
        .collect();
    let g = id_of(
        &pim.node_create(json!({"kind": "gate", "prop": prop, "prop-str": ["title=g"]}))
            .unwrap(),
    );

    let e = pim
        .builtin(
            "gate.resolve".into(),
            Some(json!({"gate": g, "run": true, "reject": true})),
        )
        .unwrap_err();
    assert!(e.reason.starts_with("[invalid_args] "), "{}", e.reason);

    let v = pim
        .builtin(
            "gate.resolve".into(),
            Some(json!({"gate": g, "run": true, "by": "ci"})),
        )
        .unwrap();
    assert_eq!(v["closed_now"], true, "{v}");
    assert_eq!(v["recorded"][0]["exit_code"], 0, "{v}");

    let v = pim
        .builtin("gate.show".into(), Some(json!({"gate": g})))
        .unwrap();
    assert_eq!(v["closed"], true, "{v}");
}

/// Builtins honour enablement: an unbound namespace, a namespace whose app
/// does not enable the builtin, and an unknown id are all `invalid_args`.
#[test]
fn app_verbs_builtin_enablement() {
    let dir = tempfile::tempdir().unwrap();
    let store = store_in(dir.path());
    let mut pim = open(&store, "work", true);
    let e = pim.builtin("readiness".into(), None).unwrap_err();
    assert!(e.reason.starts_with("[invalid_args] "), "{}", e.reason);

    let e = pim.builtin("frobnicate".into(), None).unwrap_err();
    assert!(e.reason.starts_with("[invalid_args] "), "{}", e.reason);

    // `guidance` does not enable `gate.show`.
    pim.init(dir.path().display().to_string(), "guidance".into(), None)
        .unwrap();
    let e = pim
        .builtin("gate.show".into(), Some(json!({"gate": "abc"})))
        .unwrap_err();
    assert!(e.reason.starts_with("[invalid_args] "), "{}", e.reason);
    // The facade gives the same code.
    let e = pim
        .facade()
        .builtin("gate.show", &Default::default())
        .unwrap_err();
    assert_eq!(e.code(), "invalid_args");
}
