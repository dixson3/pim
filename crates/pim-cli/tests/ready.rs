//! `pim ready` end to end: `pim init --app issue` a tempfile store, seed it
//! with pim-core, and read readiness from the store. Since plan-004 `ready`
//! is the issue app's name for the `readiness` builtin, not a generic verb.

mod support;

use std::path::Path;

use pim_core::{AppSpec, Mutation, Namespace, Op, Props};
use serde_json::{Value, json};

const APP: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../apps/compat/issue.toml");

fn pim(cwd: &Path, args: &[&str]) -> (Option<i32>, String) {
    let out = support::pim_command()
        .current_dir(cwd)
        .args(args)
        .output()
        .unwrap();
    (out.status.code(), String::from_utf8(out.stdout).unwrap())
}

/// `pim init --app issue` in `dir`, then seed: blocker, blocked (blocks
/// blocker) and an `await:human` gate. Returns the three ids.
fn seeded(dir: &Path) -> [String; 3] {
    let (code, out) = pim(
        dir,
        &[
            "--json",
            "init",
            "--app",
            "issue",
            "--store",
            "ladybug:store",
        ],
    );
    assert_eq!(code, Some(0), "{out}");
    let spec = AppSpec::load(APP).unwrap();
    support::with_session(&dir.join("store"), "seed", |s| {
        s.set_appspec(Some(spec));
        let ns = Namespace::new("local");
        let t = |x: &str| Props::from([("title".to_string(), json!(x))]);
        let ids = s
            .apply(
                &ns,
                vec![
                    Mutation::create("task", t("blocker")),
                    Mutation::create("task", t("blocked")),
                    Mutation::create("gate", t("gate")),
                ],
            )
            .unwrap()
            .created;
        s.apply(
            &ns,
            vec![
                Mutation::edge_add(ids[1], ids[0], "blocks", Props::new()),
                Mutation::on(
                    ids[2],
                    Op::LabelAdd {
                        label: "await:human".into(),
                    },
                ),
            ],
        )
        .unwrap();
        [0, 1, 2].map(|i| ids[i].to_hex())
    })
}

#[test]
fn readiness_cli_json_lists_ready_and_blocked() {
    let dir = tempfile::tempdir().unwrap();
    let [blocker, blocked, _gate] = seeded(dir.path());
    let (code, out) = pim(dir.path(), &["--json", "ready", "--explain"]);
    assert_eq!(code, Some(0), "{out}");
    let v: Value = serde_json::from_str(&out).unwrap();
    assert_eq!(v["ok"], true);
    assert_eq!(v["data"]["app"], "issue");
    assert_eq!(v["data"]["ns"], "local");
    let ready: Vec<&str> = v["data"]["ready"]
        .as_array()
        .unwrap()
        .iter()
        .map(|n| n["id"].as_str().unwrap())
        .collect();
    assert_eq!(ready, [blocker.as_str()], "gate excluded, blocked excluded");
    let b = &v["data"]["blocked"][0];
    assert_eq!(b["id"], blocked.as_str());
    assert_eq!(b["blockers"][0]["node"], blocker.as_str());
    assert_eq!(b["blockers"][0]["edge_type"], "blocks");
    assert_eq!(b["blockers"][0]["role"], "dependency");
}

#[test]
fn readiness_cli_human_and_errors() {
    let dir = tempfile::tempdir().unwrap();
    seeded(dir.path());
    let (code, out) = pim(dir.path(), &["ready"]);
    assert_eq!(code, Some(0));
    assert!(out.starts_with("1 ready (issue):"), "{out}");
    assert!(out.contains("[task] blocker"), "{out}");

    // A namespace bound to a different app than --app asks for: the bound
    // verbs cannot be resolved, so there is no `ready`, and the error says
    // why.
    let (code, out) = pim(dir.path(), &["--json", "ready", "--app", "guidance"]);
    assert_eq!(code, Some(2), "{out}");
    let v: Value = serde_json::from_str(&out).unwrap();
    let msg = v["error"]["message"].as_str().unwrap();
    assert!(msg.contains("bound to app issue"), "{msg}");
}

fn error_message(out: &str) -> String {
    let v: Value = serde_json::from_str(out).unwrap();
    assert_eq!(v["ok"], false, "{out}");
    assert_eq!(v["error"]["code"], "invalid_args", "{out}");
    v["error"]["message"].as_str().unwrap().to_string()
}

/// plan-004 2.2: no generic `ready`; an unbound namespace has no such verb.
#[test]
fn generic_ready_removed_unbound_namespace() {
    let dir = tempfile::tempdir().unwrap();
    seeded(dir.path());
    let (code, out) = pim(dir.path(), &["--json", "ready", "--namespace", "empty"]);
    assert_eq!(code, Some(2), "{out}");
    let msg = error_message(&out);
    assert!(
        msg.contains("no such verb \"ready\"") && msg.contains("exposes `readiness`"),
        "{msg}"
    );
    // Nor outside any store.
    let empty = tempfile::tempdir().unwrap();
    let (code, out) = pim(empty.path(), &["--json", "gate", "show", "abc"]);
    assert_eq!(code, Some(2), "{out}");
    assert!(error_message(&out).contains("no such verb \"gate\""));
}

/// A bound app that does not enable the builtin has no such verb either.
#[test]
fn generic_ready_removed_app_without_builtin() {
    let dir = tempfile::tempdir().unwrap();
    let (code, out) = pim(dir.path(), &["--json", "init", "--app", "guidance"]);
    assert_eq!(code, Some(0), "{out}");
    let (code, out) = pim(dir.path(), &["--json", "ready"]);
    assert_eq!(code, Some(2), "{out}");
    let msg = error_message(&out);
    assert!(
        msg.contains("in the bound app") && msg.contains("`readiness`"),
        "{msg}"
    );
}

/// The static help lists neither verb.
#[test]
fn generic_ready_removed_from_help() {
    let empty = tempfile::tempdir().unwrap();
    let out = support::pim_command()
        .current_dir(empty.path())
        .arg("--help")
        .output()
        .unwrap();
    let help = String::from_utf8(out.stdout).unwrap();
    assert!(help.contains("  node "), "{help}");
    assert!(
        !help.contains("  ready ") && !help.contains("  gate "),
        "{help}"
    );
}
