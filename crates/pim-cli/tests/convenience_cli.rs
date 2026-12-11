//! plan-002 Issue 3.3: every command shipped in `apps/*.toml` run through
//! the `[[commands]]` runner on a namespace bound by `pim init`.

mod support;

use std::path::Path;

use serde_json::Value;

fn json(cwd: &Path, actor: &str, args: &[&str]) -> (i32, Value) {
    let out = support::pim_command()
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
            &blocker[..12],
        ],
    );
    assert_eq!(t["node"]["kind"], "task");
    let types: Vec<&str> = t["node"]["edges_out"]
        .as_array()
        .unwrap()
        .iter()
        .map(|e| e["type"].as_str().unwrap())
        .collect();
    // `edges_out` is ordered by edge id, which derives from the node ids
    // (and so from the bound spec hash); compare as a set.
    let mut types = types;
    types.sort_unstable();
    assert_eq!(types, ["blocks", "parent-child"]);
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

    let c = ok(p, &["claim", &blocker[..12]]);
    assert_eq!(c["node"]["props"]["status"], "in_progress");
    assert_eq!(c["node"]["props"]["assignee"], "alice");
    // pim-iua: app-verb envelopes carry `effective_status` like the generic verbs do, so a
    // reader is not left with only the lifecycle `status` ("open") after a successful claim.
    assert_eq!(c["node"]["effective_status"], "in_progress");
    assert_eq!(t["node"]["effective_status"], "open");
    let (code, v) = json(p, "bob", &["claim", &blocker[..12]]);
    assert_eq!(code, 4, "{v}");
    let d = ok(p, &["close", &blocker[..12], "--reason", "designed"]);
    assert_eq!(d["node"]["status"], "closed");
    assert_eq!(d["node"]["close_reason"], "designed");
    let r = ok(p, &["reopen", &blocker[..12]]);
    assert_eq!(r["node"]["status"], "open");
    assert_eq!(r["node"]["props"]["status"], "open");
    assert_eq!(d["node"]["effective_status"], "closed");
    assert_eq!(r["node"]["effective_status"], "open");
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
            &old[..12],
        ],
    );
    assert_eq!(new["node"]["edges_out"][0]["type"], "supersedes");
    let shown = ok(p, &["node", "show", &old[..12]]);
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
            &id(&new)[..12],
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

    let r = ok(p, &["retire", &g[..12], "--reason", "obsolete"]);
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
        &["claim-fact", "Water boils at 100C", "--source", &src[..12]],
    );
    assert_eq!(claim["node"]["props"]["status"], "proposed");
    assert_eq!(claim["node"]["edges_out"][0]["type"], "cites");
    let claim = id(&claim);
    let other = id(&ok(p, &["claim-fact", "At sea level"]));
    let c = ok(p, &["cite", &other[..12], &src[..12]]);
    assert_eq!(c["node"]["edges_out"][0]["type"], "cites");

    let s = ok(
        p,
        &[
            "support",
            &claim[..12],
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
            &claim[..12],
            "at altitude it differs",
            "--confidence",
            "0.6",
        ],
    );
    assert_eq!(r["node"]["edges_out"][0]["type"], "refutes");
    assert_eq!(r["node"]["edges_out"][0]["props"]["confidence"], "0.6");
    let inc = ok(p, &["edge", "list", &claim[..12], "--incoming"]);
    assert_eq!(inc["edges"].as_array().unwrap().len(), 2);
}

// ---- plan-004 2.3: builtins the shipped specs enable ----

fn ids_of(list: &Value) -> Vec<String> {
    list.as_array()
        .unwrap()
        .iter()
        .map(|n| n["id"].as_str().unwrap().to_string())
        .collect()
}

#[test]
fn convenience_builtin_issue_ready_resolve_gate() {
    use pim_core::gate::{Condition, GateSpec, create_gate};
    use pim_core::{Mutation, Namespace, Props};

    let dir = tempfile::tempdir().unwrap();
    let p = dir.path();
    ok(p, &["init", "--app", "issue", "--store", "ladybug:store"]);
    let task = id(&ok(p, &["create", "Release"]));
    // A human gate the task waits on (seeded: the app has no gate template).
    let gate = {
        support::with_session(&p.join("store"), "seed", |s| {
            let props = Props::from([("title".to_string(), serde_json::json!("sign-off"))]);
            let g = create_gate(&GateSpec::single(Condition::approver("alice")), props).unwrap();
            let ns = Namespace::new("local");
            let gid = s.apply(&ns, vec![g]).unwrap().created[0];
            let t = pim_core::NodeId::parse(&task).unwrap();
            s.apply(
                &ns,
                vec![Mutation::edge_add(t, gid, "blocks", Props::new())],
            )
            .unwrap();
            gid.to_hex()
        })
    };
    let r = ok(p, &["ready", "--explain"]);
    assert_eq!(ids_of(&r["ready"]), Vec::<String>::new(), "{r}");
    assert_eq!(ids_of(&r["blocked"]), std::slice::from_ref(&task));

    let g = ok(p, &["gate", &gate[..12]]);
    assert_eq!(g["closed"], false);
    assert_eq!(g["conditions"][0]["kind"], "human");

    let res = ok(p, &["resolve", &gate, "--reason", "looks good"]);
    assert_eq!(res["closed_now"], true, "{res}");
    assert_eq!(ok(p, &["gate", &gate])["closed"], true);
    assert_eq!(ids_of(&ok(p, &["ready"])["ready"]), [task]);
}

#[test]
fn convenience_builtin_provenance_pending() {
    let dir = init("provenance");
    let p = dir.path();
    let a = id(&ok(p, &["claim-fact", "water boils at 100C"]));
    let b = id(&ok(p, &["claim-fact", "ice floats"]));
    let ev = id(&ok(p, &["support", &a, "measured at sea level"]));

    // `pending` is readiness with `defaults = { explain = true }`: A is held
    // by its open evidence, B has nothing bearing on it.
    let d = ok(p, &["pending"]);
    assert_eq!(d["app"], "provenance");
    assert_eq!(ids_of(&d["ready"]), std::slice::from_ref(&b), "{d}");
    assert_eq!(ids_of(&d["blocked"]), std::slice::from_ref(&a), "{d}");
    assert_eq!(d["blocked"][0]["blockers"][0]["node"], ev.as_str());
    assert_eq!(d["blocked"][0]["blockers"][0]["edge_type"], "supports");
    assert_eq!(d["blocked"][0]["blockers"][0]["role"], "blocker");

    // Evidence done: A is pending review too; evidence is never listed.
    ok(p, &["node", "close", &ev]);
    let d = ok(p, &["pending"]);
    let mut want = vec![a, b];
    want.sort();
    let mut got = ids_of(&d["ready"]);
    got.sort();
    assert_eq!(got, want, "{d}");
    assert_eq!(ids_of(&d["blocked"]), Vec::<String>::new());
}

#[test]
fn convenience_builtin_guidance_exposes_none() {
    let dir = init("guidance");
    for verb in ["ready", "pending", "gate", "resolve"] {
        let (code, v) = json(dir.path(), "alice", &[verb]);
        assert_eq!(code, 2, "{verb}: {v}");
        assert_eq!(v["error"]["code"], "invalid_args", "{verb}: {v}");
    }
}

fn err(cwd: &Path, actor: &str, args: &[&str]) -> (String, String) {
    let (code, v) = json(cwd, actor, args);
    assert_ne!(code, 0, "pim {args:?} should fail: {v}");
    (
        v["error"]["code"].as_str().unwrap().to_string(),
        v["error"]["message"].as_str().unwrap().to_string(),
    )
}

/// Issue revision 2 (#65, #66, #67): `claim` refuses a blocked task and
/// names the blocker; `unclaim` releases a claim (assignee only, only from
/// `in_progress`); `close` writes `props.status`; `reopen` clears the
/// assignee; `--set KEY=null` removes the prop.
#[test]
fn convenience_issue_claim_unclaim_close_semantics() {
    let dir = init("issue");
    let p = dir.path();
    let a = id(&ok(p, &["create", "prereq"]));
    let b = id(&ok(p, &["create", "dependent", "--needs", &a]));

    // #66: blocked work cannot be claimed; the generic verb still can.
    let (code, msg) = err(p, "alice", &["claim", &b]);
    assert_eq!(code, "conflict");
    assert!(msg.contains("not_ready") && msg.contains(&a[..12]), "{msg}");
    let n = &ok(p, &["node", "show", &b])["node"];
    assert_eq!(n["effective_status"], "open");
    assert!(n["props"].get("assignee").is_none(), "{n}");

    // #65: claim, then release. Only the assignee may unclaim.
    let (_, v) = json(p, "alice", &["claim", &a]);
    assert_eq!(v["data"]["node"]["props"]["assignee"], "alice", "{v}");
    let (code, _) = err(p, "bob", &["unclaim", &a]);
    assert_eq!(code, "conflict");
    let (_, v) = json(p, "alice", &["unclaim", &a]);
    let n = &v["data"]["node"];
    assert_eq!(n["effective_status"], "open", "{v}");
    assert!(n["props"].get("assignee").is_none(), "{n}");
    // Not in_progress any more: a second unclaim is refused.
    let (code, _) = err(p, "alice", &["unclaim", &a]);
    assert_eq!(code, "conflict");
    // Released work is claimable by someone else.
    let (c, v) = json(p, "bob", &["claim", &a]);
    assert_eq!(c, 0, "{v}");
    // A sweeper releases another actor's claim with the generic verb.
    let n = ok(
        p,
        &[
            "node",
            "update",
            &a,
            "--status",
            "open",
            "--set",
            "assignee=null",
        ],
    );
    assert!(n["node"]["props"].get("assignee").is_none(), "{n}");
    let (c, v) = json(p, "carol", &["claim", &a]);
    assert_eq!(c, 0, "{v}");

    // #63: every write moves `updated_at`; reads do not.
    let before = ok(p, &["node", "show", &a])["node"].clone();
    assert!(before["updated_at"].as_i64().unwrap() >= before["created_at"].as_i64().unwrap());
    std::thread::sleep(std::time::Duration::from_millis(5));
    let after = ok(p, &["label", "add", &a, "touched"])["node"].clone();
    assert!(after["updated_at"].as_i64().unwrap() > before["updated_at"].as_i64().unwrap());
    assert_eq!(after["created_at"], before["created_at"]);
    assert_eq!(
        ok(p, &["node", "show", &a])["node"]["updated_at"],
        after["updated_at"]
    );

    // #67: close keeps props.status in step with the effective status.
    let (_, v) = json(p, "carol", &["close", &a, "--reason", "done"]);
    let n = &v["data"]["node"];
    assert_eq!(n["status"], "closed");
    assert_eq!(n["effective_status"], "closed");
    assert_eq!(n["props"]["status"], "closed", "{n}");
    assert_eq!(n["close_reason"], "done");
    // The generic close does the same.
    let n = ok(p, &["node", "close", &b]);
    assert_eq!(n["node"]["props"]["status"], "closed", "{n}");

    // reopen: open again, assignee cleared, claimable by anyone.
    let n = ok(p, &["reopen", &a]);
    assert_eq!(n["node"]["effective_status"], "open");
    assert_eq!(n["node"]["props"]["status"], "open");
    assert!(n["node"]["props"].get("assignee").is_none(), "{n}");
    let (c, v) = json(p, "dave", &["claim", &a]);
    assert_eq!(c, 0, "{v}");
}
