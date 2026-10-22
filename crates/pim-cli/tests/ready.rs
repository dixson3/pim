//! `pim ready` end to end: build a journal with pim-core, pipe it as JSONL.

use std::io::Write;
use std::process::{Command, Stdio};

use pim_core::{AppSpec, Journal, MemoryJournal, Mutation, Namespace, Op, Props, ReplicaId, Store};
use serde_json::{Value, json};

const APP: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../apps/issue.toml");

fn journal_jsonl() -> (String, [String; 3]) {
    let spec = AppSpec::load(APP).unwrap();
    let mut s = Store::new(MemoryJournal::new(), ReplicaId::new("r1")).with_appspec(spec);
    let ns = Namespace::default();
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
    let text: String = s
        .journal()
        .replay(&ns)
        .unwrap()
        .iter()
        .map(|i| serde_json::to_string(i).unwrap() + "\n")
        .collect();
    (text, [0, 1, 2].map(|i| ids[i].to_hex()))
}

fn pim_ready(args: &[&str], stdin: &str) -> (Option<i32>, String) {
    let mut child = Command::new(env!("CARGO_BIN_EXE_pim"))
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(stdin.as_bytes())
        .unwrap();
    let out = child.wait_with_output().unwrap();
    (out.status.code(), String::from_utf8(out.stdout).unwrap())
}

#[test]
fn readiness_cli_json_lists_ready_and_blocked() {
    let (jsonl, [blocker, blocked, _gate]) = journal_jsonl();
    let (code, out) = pim_ready(
        &["--json", "ready", "--app", APP, "--iotas", "-", "--explain"],
        &jsonl,
    );
    assert_eq!(code, Some(0), "{out}");
    let v: Value = serde_json::from_str(&out).unwrap();
    assert_eq!(v["ok"], true);
    assert_eq!(v["data"]["app"], "issue");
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
    let (jsonl, _) = journal_jsonl();
    let (code, out) = pim_ready(&["ready", "--app", APP, "--iotas", "-"], &jsonl);
    assert_eq!(code, Some(0));
    assert!(out.starts_with("1 ready (issue):"), "{out}");
    assert!(out.contains("[task] blocker"), "{out}");

    let (code, out) = pim_ready(
        &["--json", "ready", "--app", APP, "--iotas", "-"],
        "not json\n",
    );
    assert_eq!(code, Some(2));
    let v: Value = serde_json::from_str(&out).unwrap();
    assert_eq!(v["error"]["code"], "invalid_args");

    let (code, _) = pim_ready(
        &[
            "--json",
            "ready",
            "--app",
            "/nonexistent/app.toml",
            "--iotas",
            "-",
        ],
        "",
    );
    assert_ne!(code, Some(0));
}
