//! Bounded review rounds (ADR 0018) through separate `pim` processes on a
//! persistent LadybugDB store whose owner is stopped between every step,
//! so each step reopens the store from disk.
//!
//! Author: James Dixson (`dixson3`). License: MIT.

mod support;

use std::path::Path;

use serde_json::Value;

const ROUNDS: &str = include_str!("../../../docs/tutorial/review-rounds.edn");

fn call(cwd: &Path, by: &str, args: &[&str], ok: bool) -> Value {
    let out = support::pim_command()
        .current_dir(cwd)
        .env("PIM_ACTOR", by)
        .args(["--json", "--store", "ladybug:store"])
        .args(args)
        .output()
        .unwrap();
    // Close the store: the next step reopens it with a new owner.
    support::stop_owner(&cwd.join("store"));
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

fn run(cwd: &Path, by: &str, args: &[&str], ok: bool) -> Value {
    call(
        cwd,
        by,
        &[&["--namespace", "reviews", "run"][..], args].concat(),
        ok,
    )
}

#[test]
fn always_revise_exhausts_at_the_bound_across_processes_and_restarts() {
    let dir = tempfile::tempdir().unwrap();
    let cwd = dir.path();
    std::fs::write(cwd.join("rounds.edn"), ROUNDS).unwrap();
    call(cwd, "editor", &["init", "--app", "issue"], true);
    call(
        cwd,
        "editor",
        &["graph", "mount", "file:rounds.edn", "--as", "rv"],
        true,
    );
    let article = run(cwd, "editor", &["start", "rv#article"], true)["run"]
        .as_str()
        .unwrap()
        .to_string();
    let owner = format!("{article}:rv#article/review-loop");
    run(cwd, "editor", &["claim", &owner], true);
    let repeat = |cwd: &Path, subject: &str, ok: bool| {
        run(
            cwd,
            "editor",
            &[
                "repeat",
                "rv#round",
                "--owner",
                &owner,
                "--hook",
                "review",
                "--subject",
                subject,
            ],
            ok,
        )
    };
    for k in 1..=3 {
        let s = repeat(cwd, &format!("rev-{k}"), true);
        assert_eq!(s["rounds"].as_array().unwrap().len(), k);
        let round = s["current"].as_str().unwrap().to_string();
        let review = format!("{round}:rv#round/review");
        if k == 1 {
            // The reviser cannot review their own revision.
            let e = run(cwd, "editor", &["claim", &review], false);
            assert!(
                e["message"]
                    .as_str()
                    .unwrap()
                    .contains("reviewer_not_independent")
            );
        }
        let reviewer = format!("reviewer-{k}");
        run(cwd, &reviewer, &["claim", &review], true);
        run(
            cwd,
            &reviewer,
            &["complete", &review, "--outputs", r#"{"verdict":"revise"}"#],
            true,
        );
    }
    let s = repeat(cwd, "rev-4", true);
    assert_eq!(s["status"], "exhausted");
    assert_eq!(s["rounds"].as_array().unwrap().len(), 3);
    let reviewers: Vec<&Value> = s["rounds"]
        .as_array()
        .unwrap()
        .iter()
        .map(|r| &r["reviewers"][0])
        .collect();
    assert_eq!(reviewers, ["reviewer-1", "reviewer-2", "reviewer-3"]);
    let a = run(cwd, "editor", &["show", &article], true);
    assert_eq!(a["outcome"]["outcome"], "exception");
    assert_eq!(a["outcome"]["end"], "rv#article/failed");
    let listed = run(cwd, "editor", &["rounds", &owner, "--hook", "review"], true);
    assert_eq!(listed["status"], "exhausted");
    assert_eq!(repeat(cwd, "rev-5", true)["action"], "decided");
}
