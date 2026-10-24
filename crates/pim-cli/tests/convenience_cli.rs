//! plan-002 Issue 3.3: every command shipped in `apps/*.toml` run through
//! the `[[commands]]` runner on a namespace bound by `pim init`.

use std::path::Path;
use std::process::Command;

use serde_json::Value;

fn json(cwd: &Path, actor: &str, args: &[&str]) -> (i32, Value) {
    let out = Command::new(env!("CARGO_BIN_EXE_pim"))
        .current_dir(cwd)
        .env("PIM_ACTOR", actor)
        .arg("--json")
        .args(args)
        .output()
        .unwrap();
    let v = serde_json::from_slice(&out.stdout).unwrap_or_else(|e| {
        panic!(
            "not JSON ({e}): {}{}",
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        )
    });
    (out.status.code().unwrap(), v)
}

fn ok(cwd: &Path, args: &[&str]) -> Value {
    let (code, v) = json(cwd, "alice", args);
    assert_eq!(code, 0, "pim {args:?}: {v}");
    v["data"].clone()
}

fn init(app: &str) -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    ok(dir.path(), &["init", "--app", app]);
    dir
}

fn id(d: &Value) -> String {
    d["node"]["id"].as_str().unwrap().to_string()
}

#[test]
fn convenience_issue_create_claim_close_reopen() {
    let dir = init("issue");
    let p = dir.path();
    let epic = id(&ok(p, &["create", "Ship v1", "--kind", "epic"]));
    let blocker = id(&ok(
        p,
        &["create", "Design", "--priority", "p1", "--parent", &epic],
    ));
    let t = ok(
        p,
        &[
            "create",
            "Build",
            "--parent",
            &epic,
            "--needs",
            &blocker[..10],
        ],
    );
    assert_eq!(t["node"]["kind"], "task");
    let types: Vec<&str> = t["node"]["edges_out"]
        .as_array()
        .unwrap()
        .iter()
        .map(|e| e["type"].as_str().unwrap())
        .collect();
    assert_eq!(types, ["parent-child", "blocks"]);
    let task = id(&t);

    // `ready` sees the blocker only (Build waits on Design).
    let ready = ok(p, &["ready"]);
    let ids: Vec<&str> = ready["ready"]
        .as_array()
        .unwrap()
        .iter()
        .map(|n| n["id"].as_str().unwrap())
        .collect();
    assert!(
        ids.contains(&blocker.as_str()) && !ids.contains(&task.as_str()),
        "{ready}"
    );

    let c = ok(p, &["claim", &blocker[..10]]);
    assert_eq!(c["node"]["props"]["status"], "in_progress");
    assert_eq!(c["node"]["props"]["assignee"], "alice");
    let (code, v) = json(p, "bob", &["claim", &blocker[..10]]);
    assert_eq!(code, 4, "{v}");
    let d = ok(p, &["close", &blocker[..10], "--reason", "designed"]);
    assert_eq!(d["node"]["status"], "closed");
    assert_eq!(d["node"]["close_reason"], "designed");
    let r = ok(p, &["reopen", &blocker[..10]]);
    assert_eq!(r["node"]["status"], "open");
    assert_eq!(r["node"]["props"]["status"], "open");
}

#[test]
fn convenience_guidance_remember_recall_retire_with_supersession() {
    let dir = init("guidance");
    let p = dir.path();
    let old = ok(
        p,
        &[
            "remember",
            "Use tabs",
            "--scope",
            "repo",
            "--strength",
            "should",
        ],
    );
    assert_eq!(old["node"]["kind"], "rule");
    assert_eq!(old["node"]["props"]["status"], "active");
    let old = id(&old);
    let g = id(&ok(
        p,
        &[
            "remember",
            "Prefer small PRs",
            "--scope",
            "global",
            "--kind",
            "guidance",
        ],
    ));

    // Supersession: new -> old `supersedes`, old moves to superseded.
    let new = ok(
        p,
        &[
            "remember",
            "Use spaces",
            "--scope",
            "repo",
            "--supersedes",
            &old[..10],
        ],
    );
    assert_eq!(new["node"]["edges_out"][0]["type"], "supersedes");
    let shown = ok(p, &["node", "show", &old[..10]]);
    assert_eq!(shown["node"]["props"]["status"], "superseded");

    // same_kind (guidance G3): a guidance node may not supersede a rule.
    let (code, v) = json(
        p,
        "alice",
        &[
            "remember",
            "x",
            "--scope",
            "repo",
            "--kind",
            "guidance",
            "--supersedes",
            &id(&new)[..10],
        ],
    );
    assert_eq!(code, 2, "{v}");
    assert_eq!(v["error"]["code"], "appspec_violation");
    assert!(
        v["error"]["message"]
            .as_str()
            .unwrap()
            .contains("same_kind"),
        "{v}"
    );

    let active = ok(p, &["recall"]);
    assert_eq!(active["count"], 2, "superseded rule is not recalled");
    let repo = ok(p, &["recall", "--scope", "repo"]);
    assert_eq!(repo["count"], 1);
    assert_eq!(repo["nodes"][0]["props"]["text"], "Use spaces");
    assert_eq!(ok(p, &["recall", "--kind", "guidance"])["count"], 1);

    let r = ok(p, &["retire", &g[..10], "--reason", "obsolete"]);
    assert_eq!(r["node"]["props"]["status"], "retired");
    assert_eq!(r["node"]["comments"][0]["body"], "obsolete");
    assert_eq!(ok(p, &["recall"])["count"], 1);
}

#[test]
fn convenience_provenance_claim_cite_support_refute() {
    let dir = init("provenance");
    let p = dir.path();
    let src = ok(
        p,
        &[
            "node",
            "create",
            "--kind",
            "source",
            "--prop",
            "title=Paper",
            "--label",
            "source:paper",
        ],
    );
    let src = id(&src);
    let claim = ok(
        p,
        &["claim-fact", "Water boils at 100C", "--source", &src[..10]],
    );
    assert_eq!(claim["node"]["props"]["status"], "proposed");
    assert_eq!(claim["node"]["edges_out"][0]["type"], "cites");
    let claim = id(&claim);
    let other = id(&ok(p, &["claim-fact", "At sea level"]));
    let c = ok(p, &["cite", &other[..10], &src[..10]]);
    assert_eq!(c["node"]["edges_out"][0]["type"], "cites");

    let s = ok(
        p,
        &[
            "support",
            &claim[..10],
            "measured it",
            "--evidence",
            "measurement",
        ],
    );
    assert_eq!(s["node"]["kind"], "evidence");
    assert_eq!(s["node"]["labels"][0], "evidence:measurement");
    let e = &s["node"]["edges_out"][0];
    assert_eq!(e["type"], "supports");
    assert_eq!(e["props"]["confidence"], "0.8", "default arg value");
    let r = ok(
        p,
        &[
            "refute",
            &claim[..10],
            "at altitude it differs",
            "--confidence",
            "0.6",
        ],
    );
    assert_eq!(r["node"]["edges_out"][0]["type"], "refutes");
    assert_eq!(r["node"]["edges_out"][0]["props"]["confidence"], "0.6");
    let inc = ok(p, &["edge", "list", &claim[..10], "--incoming"]);
    assert_eq!(inc["edges"].as_array().unwrap().len(), 2);
}
