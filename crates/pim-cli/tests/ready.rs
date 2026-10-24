//! `pim ready` end to end: `pim init --app issue` a tempfile store, seed it
//! with pim-core, and read readiness from the store (no `--iotas`).

use std::path::Path;
use std::process::Command;

use pim_core::{AppSpec, Mutation, Namespace, Op, Props, ReplicaId, Store};
use pim_sqlite::SqliteJournal;
use serde_json::{Value, json};

const APP: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../apps/issue.toml");

fn pim(cwd: &Path, args: &[&str]) -> (Option<i32>, String) {
    let out = Command::new(env!("CARGO_BIN_EXE_pim"))
        .current_dir(cwd)
        .args(args)
        .output()
        .unwrap();
    (out.status.code(), String::from_utf8(out.stdout).unwrap())
}

/// `pim init --app issue` in `dir`, then seed: blocker, blocked (blocks
/// blocker) and an `await:human` gate. Returns the three ids.
fn seeded(dir: &Path) -> [String; 3] {
    let (code, out) = pim(dir, &["--json", "init", "--app", "issue"]);
    assert_eq!(code, Some(0), "{out}");
    let spec = AppSpec::load(APP).unwrap();
    let journal = SqliteJournal::open(dir.join(".pim/pim.db")).unwrap();
    let mut s = Store::open(journal, ReplicaId::new("seed"))
        .unwrap()
        .with_appspec(spec);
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

    // A namespace bound to a different app than --app asks for.
    let (code, out) = pim(dir.path(), &["--json", "ready", "--app", "guidance"]);
    assert_eq!(code, Some(4), "{out}");
    let v: Value = serde_json::from_str(&out).unwrap();
    assert_eq!(v["error"]["code"], "conflict");

    // No store at all.
    let empty = tempfile::tempdir().unwrap();
    let (code, _) = pim(empty.path(), &["--json", "ready", "--namespace", "x"]);
    assert_eq!(code, Some(3));
}

#[test]
fn readiness_cli_unbound_namespace_uses_generic_spec() {
    let dir = tempfile::tempdir().unwrap();
    seeded(dir.path());
    let (code, out) = pim(dir.path(), &["--json", "ready", "--namespace", "empty"]);
    assert_eq!(code, Some(0), "{out}");
    let v: Value = serde_json::from_str(&out).unwrap();
    assert_eq!(v["data"]["app"], "generic");
    assert_eq!(v["data"]["ready"], json!([]));
}
