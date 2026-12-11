//! plan-002 Issue 3.2: the `[[commands]]` runner and dynamic help. The spec
//! under test is the issue app plus a commands section written by the test,
//! so this file does not depend on what Issue 3.3 ships.

mod support;

use std::path::Path;

use serde_json::Value;

const ISSUE: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../apps/compat/issue.toml");

const COMMANDS: &str = r#"
[[commands]]
name = "add"
description = "add a task"
args = [
  { name = "title", positional = true, required = true },
  { name = "priority", flag = true, enum = ["p0", "p1", "p2"] },
  { name = "needs", flag = true, node = true },
]
[commands.create]
kind = "task"
props = { title = "{title}", created_by = "{actor}" }
labels = ["priority:{priority}"]
edges = [{ when = "needs", to = "{needs}", type = "blocks" }]

[[commands]]
name = "take"
description = "take a task"
args = [{ name = "id", positional = true, required = true, node = true }]
[commands.update]
target = "{id}"
set = { status = "in_progress", assignee = "{actor}" }
refuse_if = { assignee_set_to_other = true }

[[commands]]
name = "doing"
description = "tasks in progress"
args = [{ name = "priority", flag = true }]
[commands.list]
filter = { status = "in_progress", labels = ["priority:{priority}"] }
show = ["assignee"]
"#;

fn pim_env(cwd: &Path, actor: &str, args: &[&str]) -> (i32, String, String) {
    let out = support::pim_command()
        .current_dir(cwd)
        .env("PIM_ACTOR", actor)
        .args(args)
        .output()
        .unwrap();
    (
        out.status.code().unwrap(),
        String::from_utf8(out.stdout).unwrap(),
        String::from_utf8(out.stderr).unwrap(),
    )
}

fn json(cwd: &Path, actor: &str, args: &[&str]) -> (i32, Value) {
    let mut full = vec!["--json"];
    full.extend_from_slice(args);
    let (code, out, err) = pim_env(cwd, actor, &full);
    let v = serde_json::from_str(&out).unwrap_or_else(|e| panic!("not JSON ({e}): {out}{err}"));
    (code, v)
}

fn ok(cwd: &Path, args: &[&str]) -> Value {
    let (code, v) = json(cwd, "alice", args);
    assert_eq!(code, 0, "pim {args:?}: {v}");
    v["data"].clone()
}

/// Default namespace `local` unbound; namespace `work` bound to the test app.
fn store() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    let spec = dir.path().join("tasks.toml");
    let text = std::fs::read_to_string(ISSUE).unwrap() + COMMANDS;
    std::fs::write(&spec, text).unwrap();
    ok(dir.path(), &["init"]);
    ok(dir.path(), &["app", "import", spec.to_str().unwrap()]);
    ok(dir.path(), &["app", "bind", "work", "issue"]);
    dir
}

fn help(cwd: &Path, args: &[&str]) -> String {
    let (code, out, err) = pim_env(cwd, "alice", args);
    assert_eq!(code, 0, "{out}{err}");
    out
}

#[test]
fn dynamic_help_lists_app_commands_only_when_bound() {
    let dir = store();
    let bound = help(dir.path(), &["--namespace", "work", "--help"]);
    let has_take_command = |help: &str| {
        help.lines()
            .any(|line| line.split_whitespace().next() == Some("take"))
    };
    assert!(
        has_take_command(&bound) && bound.contains("[issue] add a task"),
        "{bound}"
    );
    let unbound = help(dir.path(), &["--help"]);
    assert!(!has_take_command(&unbound), "{unbound}");
    assert!(unbound.contains("node"));
    // Per-command help is generated from the declared args.
    let take = help(dir.path(), &["--namespace=work", "add", "--help"]);
    assert!(
        take.contains("--priority") && take.contains("--needs") && take.contains("<TITLE>"),
        "{take}"
    );
}

#[test]
fn dynamic_help_outside_any_store_falls_back_to_static_tree() {
    let dir = tempfile::tempdir().unwrap();
    let out = help(dir.path(), &["--help"]);
    assert!(out.contains("node") && out.contains("init"), "{out}");
    // An unknown verb there explains why no app commands exist.
    let (code, v) = json(dir.path(), "alice", &["take", "abc"]);
    assert_eq!(code, 2, "{v}");
    let msg = v["error"]["message"].as_str().unwrap();
    assert!(msg.contains("no app commands available"), "{msg}");
}

#[test]
fn dynamic_help_global_flag_after_the_verb() {
    let dir = store();
    // `--namespace` after the verb (both spellings) still selects the app.
    let a = ok(
        dir.path(),
        &["add", "first", "--namespace", "work", "--priority", "p1"],
    );
    assert_eq!(a["command"], "add");
    assert_eq!(a["ns"], "work");
    let id = a["node"]["id"].as_str().unwrap().to_string();
    let t = ok(dir.path(), &["take", &id[..12], "--namespace=work"]);
    assert_eq!(t["node"]["props"]["assignee"], "alice");
    // Without it the default namespace is unbound: no such verb.
    let (code, v) = json(dir.path(), "alice", &["take", &id[..12]]);
    assert_eq!(code, 2, "{v}");
}

#[test]
fn appcmd_create_update_list_expand_templates() {
    let dir = store();
    let w = |args: &[&str]| {
        let mut full = vec!["--namespace", "work"];
        full.extend_from_slice(args);
        ok(dir.path(), &full)
    };
    let a = w(&["add", "base"]);
    let base = a["node"]["id"].as_str().unwrap().to_string();
    // Optional --priority absent: the label template is omitted.
    assert!(a["node"].get("labels").is_none(), "{a}");
    assert_eq!(
        a["node"]["props"]["created_by"], "alice",
        "{{actor}} substituted"
    );
    assert_eq!(
        a["node"]["props"]["app"], "issue",
        "stamped like node create"
    );

    let b = w(&[
        "add",
        "dependent",
        "--priority",
        "p2",
        "--needs",
        &base[..12],
    ]);
    assert_eq!(b["node"]["labels"][0], "priority:p2");
    assert_eq!(b["node"]["edges_out"][0]["type"], "blocks");
    assert_eq!(b["node"]["edges_out"][0]["to"], base.as_str());

    // An invalid enum value is rejected by clap (invalid_args).
    let (code, _) = json(
        dir.path(),
        "alice",
        &["--namespace", "work", "add", "x", "--priority", "p9"],
    );
    assert_eq!(code, 2);

    w(&["take", &base[..12]]);
    let bid = b["node"]["id"].as_str().unwrap().to_string();
    // assignee_set_to_other: bob cannot take alice's task (conflict, 4).
    let (code, v) = json(
        dir.path(),
        "bob",
        &["--namespace", "work", "take", &base[..12]],
    );
    assert_eq!(code, 4, "{v}");
    assert_eq!(v["error"]["code"], "conflict");
    let (code, _) = json(
        dir.path(),
        "bob",
        &["--namespace", "work", "take", &bid[..12]],
    );
    assert_eq!(code, 0);

    let all = w(&["doing"]);
    assert_eq!(all["count"], 2);
    assert_eq!(all["command"], "doing");
    let p2 = w(&["doing", "--priority", "p2"]);
    assert_eq!(p2["count"], 1);
    assert_eq!(p2["nodes"][0]["id"], bid.as_str());

    // --raw does not apply to app commands.
    let (code, _) = json(
        dir.path(),
        "alice",
        &["--namespace", "work", "--raw", "add", "x"],
    );
    assert_eq!(code, 2);
}
