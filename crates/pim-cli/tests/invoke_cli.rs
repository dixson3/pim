//! `pim run invoke | invocations | caller` (ADR 0016) on a persistent,
//! owner-served LadybugDB store.
//!
//! Author: James Dixson (`dixson3`). License: MIT.
//!
//! Concurrent ensures of one key from separate `pim` processes create one
//! run; a retry writes nothing (byte-identical graph export); bindings
//! survive graph export → import into a fresh store.

mod support;

use std::path::Path;
use std::process::Stdio;

use serde_json::Value;

const PUBLICATION: &str = include_str!("../../../docs/tutorial/publication.edn");
const PLAN: &str = r#"(pim {:format :pim/document :version 1 :role :definition :id "plan"}
  (namespace work {:app issue}
    (epic e1 {:title "First epic"})
    (epic e2 {:title "Second epic"})))
"#;

fn call(cwd: &Path, args: &[&str], ok: bool) -> Value {
    let out = support::pim_command()
        .current_dir(cwd)
        .env("PIM_ACTOR", "controller")
        .arg("--json")
        .args(args)
        .output()
        .unwrap();
    let v: Value = serde_json::from_slice(&out.stdout).unwrap_or_else(|e| {
        panic!(
            "{args:?}: {e}: {} {}",
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        )
    });
    assert_eq!(v["ok"], ok, "{args:?}: {v}");
    v
}

fn invoke_args<'a>(store: &'a str, owner: &'a str) -> Vec<&'a str> {
    vec![
        "--store",
        store,
        "--namespace",
        "reviews",
        "run",
        "invoke",
        "pub#publish",
        "--owner",
        owner,
        "--owner-namespace",
        "work",
        "--hook",
        "review",
        "--params",
        r#"{"draft":"a.md"}"#,
    ]
}

#[test]
fn concurrent_ensure_retry_and_round_trip() {
    let dir = tempfile::tempdir().unwrap();
    let cwd = dir.path();
    let src = "ladybug:source";
    let dst = "ladybug:destination";
    std::fs::write(cwd.join("plan.edn"), PLAN).unwrap();
    std::fs::write(cwd.join("a.edn"), PUBLICATION).unwrap();
    call(cwd, &["--store", src, "init", "--app", "issue"], true);
    call(
        cwd,
        &[
            "--store",
            src,
            "graph",
            "mount",
            "file:plan.edn",
            "--as",
            "plan1",
        ],
        true,
    );
    call(
        cwd,
        &[
            "--store",
            src,
            "graph",
            "mount",
            "file:a.edn",
            "--as",
            "pub",
        ],
        true,
    );

    // Two processes ensure the same key at once: one run.
    let children: Vec<_> = (0..2)
        .map(|_| {
            support::pim_command()
                .current_dir(cwd)
                .env("PIM_ACTOR", "controller")
                .arg("--json")
                .args(invoke_args(src, "plan1#e1"))
                .stdout(Stdio::piped())
                .stderr(Stdio::piped())
                .spawn()
                .unwrap()
        })
        .collect();
    let mut seen: Vec<(String, String)> = children
        .into_iter()
        .map(|c| {
            let out = c.wait_with_output().unwrap();
            let v: Value = serde_json::from_slice(&out.stdout).unwrap();
            assert_eq!(v["ok"], true, "{v}");
            (
                v["data"]["status"].as_str().unwrap().to_string(),
                v["data"]["run"].as_str().unwrap().to_string(),
            )
        })
        .collect();
    seen.sort();
    assert_eq!(seen[0].0, "created");
    assert_eq!(seen[1].0, "existing");
    assert_eq!(seen[0].1, seen[1].1);
    let run = seen[0].1.clone();

    let e2 = call(cwd, &invoke_args(src, "plan1#e2"), true)["data"].clone();
    assert_eq!(e2["status"], "created");
    assert_ne!(e2["run"], run.as_str());

    // A retry after a lost acknowledgement writes nothing.
    call(
        cwd,
        &["--store", src, "graph", "export", "file:before.edn"],
        true,
    );
    let again = call(cwd, &invoke_args(src, "plan1#e1"), true)["data"].clone();
    assert_eq!(again["status"], "existing");
    assert_eq!(again["run"], run.as_str());
    let mut drift = invoke_args(src, "plan1#e1");
    let last = drift.len() - 1;
    drift[last] = r#"{"draft":"b.md"}"#;
    let e = call(cwd, &drift, false);
    assert_eq!(e["error"]["code"], "conflict");
    assert!(
        e["error"]["message"]
            .as_str()
            .unwrap()
            .contains("invocation_drift")
    );
    call(
        cwd,
        &["--store", src, "graph", "export", "file:after.edn"],
        true,
    );
    assert_eq!(
        std::fs::read(cwd.join("before.edn")).unwrap(),
        std::fs::read(cwd.join("after.edn")).unwrap()
    );

    let lookup = |store: &str| {
        let list = call(
            cwd,
            &[
                "--store",
                store,
                "--namespace",
                "reviews",
                "run",
                "invocations",
                "plan1#e1",
                "--owner-namespace",
                "work",
            ],
            true,
        )["data"]
            .clone();
        let caller = call(
            cwd,
            &[
                "--store",
                store,
                "--namespace",
                "reviews",
                "run",
                "caller",
                &run,
            ],
            true,
        )["data"]
            .clone();
        (list, caller)
    };
    let (list, caller) = lookup(src);
    assert_eq!(list["invocations"].as_array().unwrap().len(), 1);
    assert_eq!(list["invocations"][0]["run"], run.as_str());
    assert_eq!(caller["binding"]["hook"], "review");
    assert_eq!(caller["binding"]["params"]["draft"], "a.md");

    // Round trip into a fresh store.
    call(
        cwd,
        &["--store", dst, "graph", "import", "file:after.edn"],
        true,
    );
    support::stop_owner(&cwd.join("source"));
    std::fs::remove_dir_all(cwd.join("source")).unwrap();
    call(
        cwd,
        &["owner", "reconcile", "--store-dir", "destination"],
        true,
    );
    assert_eq!(lookup(dst), (list, caller));
    let restored = call(cwd, &invoke_args(dst, "plan1#e1"), true)["data"].clone();
    assert_eq!(restored["status"], "existing");
    assert_eq!(restored["run"], run.as_str());
    support::stop_owner(&cwd.join("destination"));
}
