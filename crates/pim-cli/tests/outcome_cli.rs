//! Run outcomes, output contracts and `run cancel` (ADR 0017) through the
//! CLI on a persistent, owner-served LadybugDB store.
//!
//! Author: James Dixson (`dixson3`). License: MIT.

mod support;

use std::path::Path;

use serde_json::Value;

const REVIEW: &str = r#"(pim {:format :pim/document :version 1 :role :definition :id "review"}
  (namespace reviews {:app process}
    (process rev {:title "Review"}
      (start begin)
      (task draft {:title "Draft" :executor {:kind :agent :role "w"} :rework {:max_cycles 0}})
      (exclusive-gateway decision {:title "Accept?" :outcomes [:accept :reject] :default :reject})
      (end done {:outputs {:report :string}})
      (end rejected {:result :exception})
      (end failed {:result :exception})
      (sequence-flow f1 begin draft)
      (sequence-flow f2 draft decision)
      (sequence-flow f3 decision done {:outcome :accept})
      (sequence-flow f4 decision rejected {:outcome :reject}))))
"#;

fn call(cwd: &Path, args: &[&str], ok: bool) -> Value {
    let out = support::pim_command()
        .current_dir(cwd)
        .env("PIM_ACTOR", "worker")
        .args(["--json", "--store", "ladybug:store"])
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

fn run(cwd: &Path, args: &[&str], ok: bool) -> Value {
    let v = call(
        cwd,
        &[&["--namespace", "reviews", "run"][..], args].concat(),
        ok,
    );
    if ok {
        v["data"].clone()
    } else {
        v["error"].clone()
    }
}

#[test]
fn outcomes_contracts_exhaustion_and_cancel() {
    let dir = tempfile::tempdir().unwrap();
    let cwd = dir.path();
    std::fs::write(cwd.join("review.edn"), REVIEW).unwrap();
    call(cwd, &["init", "--app", "issue"], true);
    call(
        cwd,
        &["graph", "mount", "file:review.edn", "--as", "r1"],
        true,
    );
    let start = |cwd: &Path| {
        run(cwd, &["start", "r1#rev"], true)["run"]
            .as_str()
            .unwrap()
            .to_string()
    };
    let occ = |r: &str, el: &str| format!("{r}:r1#rev/{el}");

    // Success: the selected success end and its contract.
    let ok = start(cwd);
    assert_eq!(
        run(cwd, &["show", &ok], true)["outcome"]["outcome"],
        "created"
    );
    let attempt = run(cwd, &["claim", &occ(&ok, "draft")], true)["attempt"].clone();
    let e = run(
        cwd,
        &[
            "complete",
            &occ(&ok, "draft"),
            "--outputs",
            r#"{"route":"accept","report":7}"#,
        ],
        false,
    );
    assert_eq!(e["code"], "invalid_args");
    assert!(
        e["message"]
            .as_str()
            .unwrap()
            .contains("output_contract_violation")
    );
    run(
        cwd,
        &[
            "complete",
            &occ(&ok, "draft"),
            "--outputs",
            r#"{"route":"accept","report":"r.md"}"#,
        ],
        true,
    );
    run(cwd, &["claim", &occ(&ok, "decision")], true);
    run(cwd, &["complete", &occ(&ok, "decision")], true);
    let shown = run(cwd, &["show", &ok], true);
    assert_eq!(shown["outcome"]["outcome"], "succeeded");
    assert_eq!(shown["outcome"]["end"], "r1#rev/done");
    assert_eq!(shown["outcome"]["outputs"]["report"]["value"], "r.md");
    assert_eq!(shown["outcome"]["outputs"]["report"]["attempt"], attempt);

    // Exhaustion (max_cycles 0) ends at the declared error end.
    let ex = start(cwd);
    run(cwd, &["claim", &occ(&ex, "draft")], true);
    let f = run(
        cwd,
        &["fail", &occ(&ex, "draft"), "--reason", "broken"],
        true,
    );
    assert_eq!(f["run_status"], "completed");
    assert_eq!(f["outcome"]["outcome"], "exception");
    assert_eq!(f["outcome"]["end"], "r1#rev/failed");
    assert!(f["actionable"].as_array().unwrap().is_empty());

    // Cancel.
    let c = start(cwd);
    let v = run(
        cwd,
        &["cancel", &c, "--reason", "superseded", "--by", "controller"],
        true,
    );
    assert_eq!(v["outcome"]["outcome"], "cancelled");
    assert_eq!(v["outcome"]["cancelled_by"], "controller");
    assert_eq!(run(cwd, &["cancel", &c], false)["code"], "conflict");
    support::stop_owner(&cwd.join("store"));
}
