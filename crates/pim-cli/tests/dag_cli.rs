//! plan-002 Issues 2.4–2.5: edge, label and comment verbs. Every invocation
//! is a cold rebuild of the projection from the journal, so state read back
//! by a later command has survived a rebuild.

use std::path::Path;
use std::process::Command;

use serde_json::Value;

const PROVENANCE: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../apps/compat/provenance.toml"
);

fn pim(cwd: &Path, args: &[&str]) -> (i32, Value) {
    let out = Command::new(env!("CARGO_BIN_EXE_pim"))
        .current_dir(cwd)
        .env("PIM_ACTOR", "tester")
        .arg("--json")
        .args(args)
        .output()
        .unwrap();
    let v: Value = serde_json::from_slice(&out.stdout).unwrap_or_else(|e| {
        panic!(
            "stdout is not JSON ({e}): {}",
            String::from_utf8_lossy(&out.stdout)
        )
    });
    (out.status.code().unwrap(), v)
}

fn ok(cwd: &Path, args: &[&str]) -> Value {
    let (code, v) = pim(cwd, args);
    assert_eq!(code, 0, "pim {args:?}: {v}");
    v["data"].clone()
}

fn fail(cwd: &Path, args: &[&str]) -> (i32, String, String) {
    let (code, v) = pim(cwd, args);
    assert_ne!(code, 0, "pim {args:?} should fail: {v}");
    (
        code,
        v["error"]["code"].as_str().unwrap().to_string(),
        v["error"]["message"].as_str().unwrap().to_string(),
    )
}

fn issue_store() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    ok(dir.path(), &["init", "--app", "issue"]);
    dir
}

fn task(dir: &Path, title: &str) -> String {
    let d = ok(
        dir,
        &[
            "node",
            "create",
            "--kind",
            "task",
            "--prop",
            &format!("title={title}"),
        ],
    );
    d["node"]["id"].as_str().unwrap().to_string()
}

#[test]
fn edge_add_list_rm_and_cycle_rejected() {
    let dir = issue_store();
    let (a, b, c) = (
        task(dir.path(), "a"),
        task(dir.path(), "b"),
        task(dir.path(), "c"),
    );
    let e1 = ok(dir.path(), &["edge", "add", &a, &b, "--type", "blocks"]);
    assert_eq!(e1["edge"]["type"], "blocks");
    assert_eq!(e1["edge"]["to_node"]["title"], "b");
    ok(dir.path(), &["edge", "add", &b, &c, "--type", "blocks"]);
    // c -> a closes a blocking cycle: conflict, exit 4.
    let (code, err, msg) = fail(dir.path(), &["edge", "add", &c, &a, "--type", "blocks"]);
    assert_eq!((code, err.as_str()), (4, "conflict"));
    assert!(msg.contains("cycle"), "{msg}");
    // A non-blocking edge may point back.
    ok(dir.path(), &["edge", "add", &c, &a, "--type", "related"]);

    let out = ok(dir.path(), &["edge", "list", &a]);
    assert_eq!(out["edges"].as_array().unwrap().len(), 1);
    let inc = ok(dir.path(), &["edge", "list", &a, "--incoming"]);
    assert_eq!(inc["edges"][0]["type"], "related");

    let eid = e1["edge"]["id"].as_str().unwrap();
    ok(dir.path(), &["edge", "rm", &a, &eid[..10]]);
    assert_eq!(
        ok(dir.path(), &["edge", "list", &a])["edges"],
        serde_json::json!([])
    );
    assert_eq!(
        fail(dir.path(), &["edge", "rm", &a, &eid[..10]]).1,
        "not_found"
    );
}

#[test]
fn edge_type_and_kinds_checked_against_bound_spec() {
    let dir = issue_store();
    let (a, b) = (task(dir.path(), "a"), task(dir.path(), "b"));
    let (code, err, msg) = fail(dir.path(), &["edge", "add", &a, &b, "--type", "nope"]);
    assert_eq!((code, err.as_str()), (2, "appspec_violation"));
    assert!(msg.contains("unknown_edge_type"), "{msg}");
    // --raw bypasses the spec.
    ok(
        dir.path(),
        &["edge", "add", &a, &b, "--type", "nope", "--raw"],
    );
}

#[test]
fn edge_help_prints_direction_rule() {
    let out = Command::new(env!("CARGO_BIN_EXE_pim"))
        .args(["edge", "add", "--help"])
        .output()
        .unwrap();
    let text = String::from_utf8(out.stdout).unwrap();
    assert!(text.contains("bd dep add"), "{text}");
}

/// The core permits an edge whose `to` lives in another namespace (an issue
/// citing a provenance claim). It is validated only against the source
/// namespace's spec; ADR 0012 records this as allowed-but-unvalidated.
#[test]
fn edge_cross_namespace_is_permitted() {
    let dir = issue_store();
    ok(dir.path(), &["app", "import", PROVENANCE]);
    ok(dir.path(), &["app", "bind", "facts", "provenance"]);
    let claim = ok(
        dir.path(),
        &[
            "--namespace",
            "facts",
            "node",
            "create",
            "--kind",
            "claim",
            "--prop",
            "statement=sky is blue",
        ],
    );
    assert_eq!(claim["app"], "provenance");
    let claim = claim["node"]["id"].as_str().unwrap().to_string();
    let t = task(dir.path(), "check the sky");

    // Without --to-namespace the claim is not in `local`.
    assert_eq!(
        fail(
            dir.path(),
            &["edge", "add", &t, &claim, "--type", "related"]
        )
        .1,
        "not_found"
    );
    let e = ok(
        dir.path(),
        &[
            "edge",
            "add",
            &t,
            &claim,
            "--type",
            "related",
            "--to-namespace",
            "facts",
        ],
    );
    assert_eq!(e["edge"]["to_node"]["ns"], "facts");
    assert_eq!(e["edge"]["to_node"]["kind"], "claim");
    let inc = ok(
        dir.path(),
        &["--namespace", "facts", "edge", "list", &claim, "--incoming"],
    );
    assert_eq!(inc["edges"][0]["from_node"]["ns"], "local");
}

#[test]
fn label_comment_round_trip_through_rebuild() {
    let dir = issue_store();
    let t = task(dir.path(), "t");
    ok(dir.path(), &["label", "add", &t, "priority:p1"]);
    ok(dir.path(), &["label", "add", &t, "free-form"]);
    // priority is an exclusive set in the issue app.
    let (code, err, msg) = fail(dir.path(), &["label", "add", &t, "priority:p2"]);
    assert_eq!((code, err.as_str()), (2, "appspec_violation"));
    assert!(msg.contains("exclusive_label_set"), "{msg}");
    ok(dir.path(), &["label", "rm", &t, "free-form"]);
    ok(dir.path(), &["comment", &t, "first note", "--by", "alice"]);
    ok(dir.path(), &["comment", &t, "second note"]);
    assert_eq!(fail(dir.path(), &["comment", &t, "  "]).1, "invalid_args");

    // A fresh process folds the journal from scratch.
    let n = &ok(dir.path(), &["node", "show", &t])["node"];
    assert_eq!(n["labels"], serde_json::json!(["priority:p1"]));
    let comments = n["comments"].as_array().unwrap();
    assert_eq!(comments.len(), 2);
    assert_eq!(comments[0]["body"], "first note");
    assert_eq!(comments[0]["by"], "alice");
    assert_eq!(comments[1]["by"], "tester");
}
