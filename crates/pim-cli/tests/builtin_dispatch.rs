//! plan-004 Issue 2.1: builtins dispatched through an AppSpec's
//! `[[commands]]` — the spec names the verb, the registry fixes its
//! arguments, `defaults` pins flag defaults. The spec under test is the
//! issue app plus a commands section written by the test, so this file does
//! not depend on what Issue 2.3 ships.

use std::path::Path;
use std::process::Command;

use pim_core::gate::{self, Condition, GateSpec};
use pim_core::{Mutation, Namespace, Props, ReplicaId, Store};
use pim_sqlite::SqliteJournal;
use serde_json::{Value, json};

const ISSUE: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../apps/compat/issue.toml");

// Two names for one builtin (`next`, `why`), the second with a pinned
// default.
const COMMANDS: &str = r#"
[[commands]]
name = "next"
description = "what to do next"
builtin = "readiness"

[[commands]]
name = "why"
description = "ready work, with blockers"
builtin = "readiness"
defaults = { explain = true }

[[commands]]
name = "approve"
builtin = "gate.resolve"
defaults = { by = "release-bot" }

[[commands]]
name = "inspect"
description = "show a gate"
builtin = "gate.show"
"#;

fn pim(cwd: &Path, args: &[&str]) -> (i32, String, String) {
    let out = Command::new(env!("CARGO_BIN_EXE_pim"))
        .current_dir(cwd)
        .env("PIM_ACTOR", "alice")
        .args(args)
        .output()
        .unwrap();
    (
        out.status.code().unwrap(),
        String::from_utf8(out.stdout).unwrap(),
        String::from_utf8(out.stderr).unwrap(),
    )
}

fn json(cwd: &Path, args: &[&str]) -> (i32, Value) {
    let mut full = vec!["--json"];
    full.extend_from_slice(args);
    let (code, out, err) = pim(cwd, &full);
    let v = serde_json::from_str(&out).unwrap_or_else(|e| panic!("not JSON ({e}): {out}{err}"));
    (code, v)
}

fn ok(cwd: &Path, args: &[&str]) -> Value {
    let (code, v) = json(cwd, args);
    assert_eq!(code, 0, "pim {args:?}: {v}");
    v["data"].clone()
}

struct Seeded {
    dir: tempfile::TempDir,
    blocker: String,
    blocked: String,
    gate: String,
}

/// Namespace `work` bound to the test app, holding blocker, blocked
/// (blocks blocker) and a gate approvable by `release-bot`.
fn store() -> Seeded {
    let dir = tempfile::tempdir().unwrap();
    let spec = dir.path().join("tasks.toml");
    std::fs::write(&spec, std::fs::read_to_string(ISSUE).unwrap() + COMMANDS).unwrap();
    ok(dir.path(), &["init"]);
    ok(dir.path(), &["app", "import", spec.to_str().unwrap()]);
    ok(dir.path(), &["app", "bind", "work", "issue"]);

    let journal = SqliteJournal::open(dir.path().join(".pim/pim.db")).unwrap();
    let mut s = Store::open(journal, ReplicaId::new("seed")).unwrap();
    let ns = Namespace::new("work");
    let t = |x: &str| Props::from([("title".to_string(), json!(x))]);
    let g = GateSpec::single(Condition::approver("release-bot"));
    let ids = s
        .apply(
            &ns,
            vec![
                Mutation::create("task", t("blocker")),
                Mutation::create("task", t("blocked")),
                gate::create_gate(&g, t("release")).unwrap(),
            ],
        )
        .unwrap()
        .created;
    s.apply(
        &ns,
        vec![Mutation::edge_add(ids[1], ids[0], "blocks", Props::new())],
    )
    .unwrap();
    Seeded {
        dir,
        blocker: ids[0].to_hex(),
        blocked: ids[1].to_hex(),
        gate: ids[2].to_hex(),
    }
}

#[test]
fn builtin_dispatch_readiness_under_spec_name() {
    let s = store();
    let d = ok(s.dir.path(), &["--namespace", "work", "next"]);
    assert_eq!(d["app"], "issue");
    assert_eq!(d["ns"], "work");
    assert_eq!(d["ready"][0]["id"], s.blocker.as_str());
    assert_eq!(d["ready"].as_array().unwrap().len(), 1, "{d}");
    assert!(d.get("blocked").is_none(), "no --explain: {d}");
    // The flag is still accepted explicitly.
    let d = ok(s.dir.path(), &["--namespace", "work", "next", "--explain"]);
    assert_eq!(d["blocked"][0]["id"], s.blocked.as_str());
}

#[test]
fn builtin_dispatch_defaults_applied() {
    let s = store();
    // `why` is readiness with `defaults = { explain = true }`.
    let d = ok(s.dir.path(), &["--namespace", "work", "why"]);
    assert_eq!(d["blocked"][0]["id"], s.blocked.as_str(), "{d}");
    assert_eq!(
        d["blocked"][0]["blockers"][0]["node"],
        s.blocker.as_str(),
        "{d}"
    );
    // A pinned value-flag default (`--by`) applies and can be overridden.
    // Overridden: `mallory` is not the approver, so nothing is recorded.
    let d = ok(
        s.dir.path(),
        &["--namespace", "work", "approve", &s.gate, "--by", "mallory"],
    );
    assert_eq!(d["recorded"], json!([]), "{d}");
    assert_eq!(d["closed_now"], false, "{d}");
    let d = ok(s.dir.path(), &["--namespace", "work", "approve", &s.gate]);
    assert_eq!(d["closed_now"], true, "{d}");
    let d = ok(
        s.dir.path(),
        &["--namespace", "work", "inspect", &s.gate[..12]],
    );
    assert_eq!(d["closed"], true);
}

#[test]
fn builtin_dispatch_help_shows_app_description() {
    let s = store();
    let (code, out, err) = pim(s.dir.path(), &["--namespace", "work", "--help"]);
    assert_eq!(code, 0, "{err}");
    assert!(out.contains("[issue] what to do next"), "{out}");
    assert!(out.contains("[issue] ready work, with blockers"), "{out}");
    // No description: the builtin's own help text.
    assert!(out.contains("[issue] resolve (or run) a gate"), "{out}");
    let (code, out, _) = pim(s.dir.path(), &["--namespace", "work", "approve", "--help"]);
    assert_eq!(code, 0);
    assert!(
        out.contains("<GATE>") && out.contains("--run") && out.contains("release-bot"),
        "{out}"
    );
    // Unbound namespace: none of them.
    let (_, out, _) = pim(s.dir.path(), &["--help"]);
    assert!(!out.contains("what to do next"), "{out}");
}

#[test]
fn builtin_dispatch_import_rejects_bad_rows() {
    let dir = tempfile::tempdir().unwrap();
    ok(dir.path(), &["init"]);
    for (body, msg) in [
        (
            "[[commands]]\nname = \"x\"\nbuiltin = \"ghost\"\n",
            "unknown builtin",
        ),
        (
            "[[commands]]\nname = \"x\"\nbuiltin = \"readiness\"\ndefaults = { nope = true }\n",
            "not a flag",
        ),
        (
            "[[commands]]\nname = \"x\"\nbuiltin = \"readiness\"\ndefaults = { explain = \"yes\" }\n",
            "wrong type",
        ),
        (
            "[[commands]]\nname = \"node\"\nbuiltin = \"readiness\"\n",
            "collides with a generic verb",
        ),
    ] {
        let spec = dir.path().join("bad.toml");
        std::fs::write(&spec, std::fs::read_to_string(ISSUE).unwrap() + body).unwrap();
        let (code, v) = json(dir.path(), &["app", "import", spec.to_str().unwrap()]);
        assert_eq!(code, 2, "{body}: {v}");
        assert_eq!(v["error"]["code"], "invalid_args");
        let m = v["error"]["message"].as_str().unwrap();
        assert!(m.contains(msg), "{body}: {m}");
    }
}
