//! Completion guards (ADR 0019) through separate `pim` processes on
//! persistent LadybugDB stores: concurrent closes, a close racing the
//! hook's completion, graph export/import, and an existing-format store.
//!
//! Author: James Dixson (`dixson3`). License: MIT.

mod support;

use std::path::{Path, PathBuf};
use std::process::{Child, Stdio};

use pim_core::Op;
use serde_json::Value;

const ROUNDS: &str = include_str!("../../../docs/tutorial/review-rounds.edn");

fn cmd(cwd: &Path, store: &str, args: &[&str]) -> std::process::Command {
    let mut c = support::pim_command();
    c.current_dir(cwd)
        .env("PIM_ACTOR", "lead")
        .args(["--json", "--store", store])
        .args(args);
    c
}

fn call(cwd: &Path, store: &str, args: &[&str], ok: bool) -> Value {
    let out = cmd(cwd, store, args).output().unwrap();
    let v: Value = serde_json::from_slice(&out.stdout).unwrap_or_else(|e| {
        panic!(
            "{args:?}: {e}: {} {}",
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        )
    });
    assert_eq!(v["ok"], ok, "{args:?}: {v}");
    if ok {
        v["data"].clone()
    } else {
        v["error"].clone()
    }
}

fn spawn(cwd: &Path, store: &str, args: &[&str]) -> Child {
    cmd(cwd, store, args)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap()
}

fn finish(c: Child) -> Value {
    let out = c.wait_with_output().unwrap();
    serde_json::from_slice(&out.stdout).unwrap()
}

struct Plan {
    dir: tempfile::TempDir,
    store: String,
}

impl Plan {
    fn new() -> Plan {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("rounds.edn"), ROUNDS).unwrap();
        let p = Plan {
            dir,
            store: "ladybug:store".into(),
        };
        p.ok(&["init", "--app", "issue"]);
        p.ok(&["graph", "mount", "file:rounds.edn", "--as", "rv"]);
        p
    }
    fn cwd(&self) -> &Path {
        self.dir.path()
    }
    fn path(&self) -> PathBuf {
        self.cwd().join("store")
    }
    fn ok(&self, args: &[&str]) -> Value {
        call(self.cwd(), &self.store, args, true)
    }
    fn run(&self, args: &[&str]) -> Value {
        self.ok(&[&["--namespace", "reviews", "run"][..], args].concat())
    }
    /// A guarded epic sealed with hook `review` and a pending review run;
    /// returns (epic, run).
    fn guarded(&self, title: &str) -> (String, String) {
        let e = self.ok(&["create", title, "--kind", "epic"])["node"]["id"]
            .as_str()
            .unwrap()
            .to_string();
        self.ok(&["node", "guard", "enable", &e]);
        self.ok(&[
            "node", "guard", "seal", &e, "--hook", "review", "--plan", "p",
        ]);
        let r = self.run(&[
            "invoke",
            "rv#round",
            "--owner",
            &e,
            "--owner-namespace",
            "local",
            "--hook",
            "review",
            "--plan",
            "p",
        ])["run"]
            .as_str()
            .unwrap()
            .to_string();
        (e, r)
    }
}

impl Drop for Plan {
    fn drop(&mut self) {
        support::stop_owner(&self.path());
    }
}

#[test]
fn concurrent_closes_and_a_close_racing_the_hook_never_pass_a_pending_hook() {
    let p = Plan::new();
    // Four concurrent closes while the hook is pending: all refused.
    let (e, run) = p.guarded("Pending");
    let before = support::events(&p.path()).len();
    let kids: Vec<Child> = (0..4)
        .map(|_| spawn(p.cwd(), &p.store, &["close", &e]))
        .collect();
    for v in kids.into_iter().map(finish) {
        assert_eq!(v["ok"], false, "{v}");
        assert!(
            v["error"]["message"]
                .as_str()
                .unwrap()
                .contains("close_guarded")
        );
    }
    assert_eq!(support::events(&p.path()).len(), before, "nothing written");

    // A close racing the hook's completion passes only after it.
    let occ = format!("{run}:rv#round/review");
    p.run(&["claim", &occ]);
    let complete = spawn(
        p.cwd(),
        &p.store,
        &[
            "--namespace",
            "reviews",
            "run",
            "complete",
            &occ,
            "--outputs",
            r#"{"verdict":"accept"}"#,
        ],
    );
    let close = spawn(p.cwd(), &p.store, &["close", &e]);
    assert_eq!(finish(complete)["ok"], true);
    let closed = finish(close)["ok"] == true;
    // Commit order: the authority's command chain (genesis first), not the
    // per-namespace event export.
    support::stop_owner(&p.path());
    let chain = pim_ladybug::LadybugStore::backup_authority_at(p.path()).unwrap();
    let events: Vec<pim_core::Iota> = chain
        .commands
        .iter()
        .flat_map(|c| c.envelope.events.iter().map(|e| e.iota.clone()))
        .collect();
    let pos = |f: &dyn Fn(&pim_core::Iota) -> bool| events.iter().position(f);
    let outcome = pos(&|i| {
        i.target.to_hex() == run
            && matches!(&i.op, Op::Set { field, value } if field == "outcome" && value == "succeeded")
    })
    .expect("the hook run succeeded");
    match pos(&|i| i.target.to_hex() == e && matches!(i.op, Op::Close { .. })) {
        Some(c) => {
            assert!(closed);
            assert!(
                c > outcome,
                "the close was committed after the hook succeeded"
            );
        }
        None => {
            assert!(!closed);
            // Serialized before the hook: it passes now.
            p.ok(&["close", &e]);
        }
    }
}

#[test]
fn guard_state_and_satisfaction_survive_export_and_import() {
    let p = Plan::new();
    let (done, run) = p.guarded("Done");
    let occ = format!("{run}:rv#round/review");
    p.run(&["claim", &occ]);
    p.run(&["complete", &occ, "--outputs", r#"{"verdict":"accept"}"#]);
    let (pending, _) = p.guarded("Pending");
    let show_done = p.ok(&["node", "guard", "show", &done]);
    let show_pending = p.ok(&["node", "guard", "show", &pending]);
    assert_eq!(show_done["closable"], true);
    assert_eq!(show_pending["closable"], false);
    p.ok(&["graph", "export", "file:plan.graph.edn"]);

    let dst = "ladybug:restored";
    call(
        p.cwd(),
        dst,
        &["graph", "import", "file:plan.graph.edn"],
        true,
    );
    support::stop_owner(&p.path());
    std::fs::remove_dir_all(p.path()).unwrap();
    call(
        p.cwd(),
        dst,
        &["owner", "reconcile", "--store-dir", "restored"],
        true,
    );
    let d = |args: &[&str], ok: bool| call(p.cwd(), dst, args, ok);
    assert_eq!(d(&["node", "guard", "show", &done], true), show_done);
    assert_eq!(d(&["node", "guard", "show", &pending], true), show_pending);
    let e = d(&["close", &pending], false);
    assert!(e["message"].as_str().unwrap().contains("close_guarded"));
    d(&["close", &done], true);
    let reopened = d(&["reopen", &done], true);
    assert_eq!(reopened["node"]["props"]["hook_generation"], 2);
    let e = d(&["close", &done], false);
    assert!(e["message"].as_str().unwrap().contains("generation 2"));
    support::stop_owner(&p.cwd().join("restored"));
}

/// Every validated route from effective-closed back to open starts a new
/// generation in the same command, including a plain `status` prop write
/// (`node update --set status=open`), so an old seal never satisfies a
/// reopened issue.
#[test]
fn every_validated_reopen_route_starts_a_new_generation() {
    let p = Plan::new();
    let routes: [(&[&str], &[&str]); 4] = [
        (&["close"], &["reopen"]),
        (&["node", "close"], &["node", "reopen"]),
        (
            &["node", "update", "--status", "closed"],
            &["node", "update", "--status", "open"],
        ),
        (
            &["node", "update", "--set", "status=closed"],
            &["node", "update", "--set", "status=open"],
        ),
    ];
    for (close, reopen) in routes {
        let e = p.ok(&["create", "Epic", "--kind", "epic"])["node"]["id"]
            .as_str()
            .unwrap()
            .to_string();
        p.ok(&["node", "guard", "enable", &e]);
        p.ok(&["node", "guard", "seal", &e, "--none", "--plan", "p"]);
        // Positional id: app commands take it after the verb, generic
        // `node` verbs after the subcommand; both accept trailing flags.
        let with_id = |v: &[&str]| -> Vec<String> {
            let split = if v[0] == "node" { 2 } else { 1 };
            let mut a: Vec<String> = v[..split].iter().map(|s| s.to_string()).collect();
            a.push(e.clone());
            a.extend(v[split..].iter().map(|s| s.to_string()));
            a
        };
        let c = with_id(close);
        p.ok(&c.iter().map(String::as_str).collect::<Vec<_>>());
        let shown = p.ok(&["node", "guard", "show", &e]);
        assert_eq!(shown["status"], "closed", "{close:?}");
        assert_eq!(shown["generation"], 1, "{close:?}");
        let r = with_id(reopen);
        p.ok(&r.iter().map(String::as_str).collect::<Vec<_>>());
        let shown = p.ok(&["node", "guard", "show", &e]);
        assert_eq!(shown["generation"], 2, "{reopen:?}: {shown}");
        assert_eq!(shown["sealed"], false, "{reopen:?}");
        assert_eq!(shown["closable"], false, "{reopen:?}");
        let err = call(
            p.cwd(),
            &p.store,
            &c.iter().map(String::as_str).collect::<Vec<_>>(),
            false,
        );
        let m = err["message"].as_str().unwrap();
        assert!(
            m.contains("close_guarded") && m.contains("generation 2"),
            "{close:?}: {m}"
        );
    }
}

/// `completion_guard` applies only to issue-app tasks and epics:
/// validated writes refuse it on any other node, and the close check
/// ignores it there (a raw write can still put it on a gate).
#[test]
fn the_guard_prop_is_refused_and_ignored_outside_tasks_and_epics() {
    let p = Plan::new();
    let g = p.ok(&[
        "node",
        "create",
        "--kind",
        "gate",
        "--prop-str",
        "title=Gate",
    ])["node"]["id"]
        .as_str()
        .unwrap()
        .to_string();
    let err = call(
        p.cwd(),
        &p.store,
        &["node", "update", &g, "--set", "completion_guard=true"],
        false,
    );
    assert_eq!(err["code"], "appspec_violation", "{err}");
    assert!(
        err["message"]
            .as_str()
            .unwrap()
            .contains("guard_state_protected"),
        "{err}"
    );
    let err = call(
        p.cwd(),
        &p.store,
        &[
            "node",
            "create",
            "--kind",
            "gate",
            "--prop-str",
            "title=G2",
            "--prop",
            "completion_guard=true",
        ],
        false,
    );
    assert!(
        err["message"]
            .as_str()
            .unwrap()
            .contains("guard_state_protected"),
        "{err}"
    );
    let err = call(p.cwd(), &p.store, &["node", "guard", "enable", &g], false);
    assert_eq!(err["code"], "invalid_args", "{err}");
    // Put there by a raw write, the prop does not guard the gate.
    p.ok(&[
        "--raw",
        "node",
        "update",
        &g,
        "--set",
        "completion_guard=true",
    ]);
    let shown = p.ok(&["node", "guard", "show", &g]);
    assert_eq!(shown["guarded"], false, "{shown}");
    let err = call(
        p.cwd(),
        &p.store,
        &["node", "guard", "seal", &g, "--none", "--plan", "p"],
        false,
    );
    assert_eq!(err["code"], "invalid_args", "{err}");
    let v = p.ok(&["node", "close", &g]);
    assert_eq!(v["node"]["status"], "closed");
}

/// A store written from an existing instance (no guard props anywhere)
/// opens and closes its issues exactly as before.
#[test]
fn an_existing_format_store_closes_unguarded_issues_as_before() {
    let dir = tempfile::tempdir().unwrap();
    let cwd = dir.path();
    let fixture = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../pim-document/tests/fixtures/valid/issue-plan.edn");
    let inst = cwd.join("plan.edn");
    let out = support::pim_command()
        .current_dir(cwd)
        .args(["--json", "doc", "instantiate"])
        .arg(&fixture)
        .arg(&inst)
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stdout)
    );
    let out = support::pim_command()
        .current_dir(cwd)
        .args(["--json", "doc", "freeze"])
        .arg(&inst)
        .arg(cwd.join("store"))
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stdout)
    );
    let store = "ladybug:store";
    let listed = call(
        cwd,
        store,
        &["--namespace", "storage-plan", "node", "list"],
        true,
    );
    let open: Vec<String> = listed["nodes"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|n| n["status"] == "open")
        .map(|n| n["id"].as_str().unwrap().to_string())
        .collect();
    assert!(!open.is_empty());
    let v = call(
        cwd,
        store,
        &["--namespace", "storage-plan", "node", "close", &open[0]],
        true,
    );
    assert_eq!(v["node"]["status"], "closed");
    let shown = call(
        cwd,
        store,
        &[
            "--namespace",
            "storage-plan",
            "node",
            "guard",
            "show",
            &open[0],
        ],
        true,
    );
    assert_eq!(shown["guarded"], false);
    support::stop_owner(&cwd.join("store"));
}
