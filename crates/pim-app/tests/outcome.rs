//! Run outcomes and output contracts (ADR 0017) at the application layer,
//! on a private in-memory store whose journal the test reads directly.
//!
//! Author: James Dixson (`dixson3`). License: MIT.

use std::collections::BTreeMap;
use std::path::PathBuf;

use pim_app::mount::MountArgs;
use pim_app::store::Opened;
use pim_app::{Context, StoreLocator};
use pim_core::{Iota, Journal, MemoryJournal, ReplicaId, Store};
use serde_json::{Value, json};

const EXEC: &str = r#"{:kind :agent :role "worker"}"#;

/// A review with a success end that declares an output contract, an
/// exception end reached by rejection and, with `error_end`, an error end.
fn review(error_end: bool) -> String {
    let failed = if error_end {
        "\n      (end failed {:result :exception})"
    } else {
        ""
    };
    format!(
        r#"(pim {{:format :pim/document :version 1 :role :definition :id "review"}}
  (namespace reviews {{:app process}}
    (process rev {{:title "Review"}}
      (start begin)
      (task draft {{:title "Draft" :executor {EXEC} :rework {{:max_cycles 1}}}})
      (exclusive-gateway decision {{:title "Accept?" :outcomes [:accept :reject] :default :reject}})
      (end done {{:outputs {{:report :string :pages {{:type :integer :required false :from :draft}}}}}})
      (end rejected {{:result :exception}}){failed}
      (sequence-flow f1 begin draft)
      (sequence-flow f2 draft decision)
      (sequence-flow f3 decision done {{:outcome :accept}})
      (sequence-flow f4 decision rejected {{:outcome :reject}}))))
"#
    )
}

struct Fx {
    _dir: tempfile::TempDir,
    root: PathBuf,
    cx: Context,
}

impl Fx {
    fn new(error_end: bool) -> Fx {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().to_path_buf();
        let locator = StoreLocator {
            namespace: Some("reviews".into()),
            actor: Some("worker".into()),
            ..StoreLocator::default()
        };
        let store = Store::new(MemoryJournal::new(), ReplicaId::new("r-outcome"));
        let cx = Context::in_memory(store, &locator, &root).unwrap();
        let mut fx = Fx {
            _dir: dir,
            root,
            cx,
        };
        let p = fx.root.join("review.edn");
        std::fs::write(&p, review(error_end)).unwrap();
        pim_app::mount::run_in(
            &MountArgs {
                file: p,
                name: Some("r1".into()),
                by: None,
            },
            &mut fx.cx,
        )
        .unwrap();
        fx
    }

    fn run(&mut self, args: &[(&str, &str)]) -> pim_core::Result<Value> {
        let args: BTreeMap<String, String> = args
            .iter()
            .map(|(k, v)| (k.to_string(), v.to_string()))
            .collect();
        pim_app::appcmd::run_command(&mut self.cx, "run", &args, None).map(|(v, _)| v)
    }

    fn start(&mut self) -> String {
        let v = self.run(&[("op", "start"), ("target", "r1#rev")]).unwrap();
        v["run"].as_str().unwrap().to_string()
    }

    fn show(&mut self, run: &str) -> Value {
        self.run(&[("op", "show"), ("target", run)]).unwrap()
    }

    fn claim(&mut self, run: &str, el: &str) -> String {
        let v = self
            .run(&[("op", "claim"), ("target", &format!("{run}:r1#rev/{el}"))])
            .unwrap();
        v["attempt"].as_str().unwrap().to_string()
    }

    fn complete(&mut self, run: &str, el: &str, outputs: Option<Value>) -> pim_core::Result<Value> {
        let target = format!("{run}:r1#rev/{el}");
        let o = outputs.map(|o| o.to_string());
        let mut a = vec![("op", "complete"), ("target", target.as_str())];
        if let Some(o) = &o {
            a.push(("outputs", o));
        }
        self.run(&a)
    }

    fn fail(&mut self, run: &str, el: &str) -> Value {
        self.run(&[
            ("op", "fail"),
            ("target", &format!("{run}:r1#rev/{el}")),
            ("reason", "checks failed"),
        ])
        .unwrap()
    }

    /// Draft with `outputs`, then the gateway.
    fn draft_and_decide(&mut self, run: &str, outputs: Value) -> Value {
        self.claim(run, "draft");
        self.complete(run, "draft", Some(outputs)).unwrap();
        self.claim(run, "decision");
        self.complete(run, "decision", None).unwrap()
    }

    /// The run's outcome record says `succeeded`.
    fn succeeded(&mut self, run: &str) -> bool {
        self.show(run)["outcome"]["outcome"] == "succeeded"
    }

    fn iotas(&self) -> Vec<Iota> {
        let Opened::Memory(s) = &self.cx.handle.opened else {
            panic!("memory store")
        };
        let j = s.journal();
        j.namespaces()
            .unwrap()
            .iter()
            .flat_map(|ns| j.replay(ns).unwrap())
            .collect()
    }
}

fn outcome(v: &Value) -> &str {
    v["outcome"]["outcome"].as_str().unwrap()
}

#[test]
fn success_needs_the_success_end_and_the_contract_and_records_references() {
    let mut f = Fx::new(true);
    let run = f.start();
    assert_eq!(outcome(&f.show(&run)), "created");
    let attempt = f.claim(&run, "draft");
    assert_eq!(outcome(&f.show(&run)), "running");
    f.complete(
        &run,
        "draft",
        Some(json!({"route": "accept", "report": "r.md", "pages": 3})),
    )
    .unwrap();
    f.claim(&run, "decision");
    let done = f.complete(&run, "decision", None).unwrap();
    assert_eq!(done["run_status"], "completed");
    let o = &done["outcome"];
    assert_eq!(o["outcome"], "succeeded");
    assert_eq!(
        (o["terminal"].as_bool(), o["success"].as_bool()),
        (Some(true), Some(true))
    );
    assert_eq!(o["recorded"], true);
    assert_eq!(o["end"], "r1#rev/done");
    let report = &o["outputs"]["report"];
    assert_eq!(report["value"], "r.md");
    assert_eq!(report["element"], "r1#rev/draft");
    assert_eq!(report["attempt"], attempt.as_str(), "the producing attempt");
    assert_eq!(report["n"], 1);
    assert_eq!(o["outputs"]["pages"]["value"], 3);
    let shown = f.show(&run);
    assert_eq!(shown["outcome"], *o, "persisted on the run");
    assert!(f.succeeded(&run));
    let rejected_end = shown["occurrences"]
        .as_array()
        .unwrap()
        .iter()
        .find(|x| x["element"] == "r1#rev/failed")
        .unwrap();
    assert_eq!(
        rejected_end["status"], "skipped",
        "the error end was not reached"
    );
}

#[test]
fn a_success_end_without_its_contract_is_an_exception() {
    let mut f = Fx::new(true);
    let run = f.start();
    let v = f.draft_and_decide(&run, json!({"route": "accept"}));
    assert_eq!(v["run_status"], "completed");
    assert_eq!(outcome(&v), "exception");
    assert_eq!(v["outcome"]["end"], "r1#rev/done");
    let reason = v["outcome"]["reason"].as_str().unwrap();
    assert!(
        reason.contains("output_contract_violation") && reason.contains("report"),
        "{reason}"
    );
    assert!(v["outcome"].get("outputs").is_none());
    assert!(!f.succeeded(&run));
}

#[test]
fn completion_type_checks_declared_outputs_without_writing() {
    let mut f = Fx::new(true);
    let run = f.start();
    f.claim(&run, "draft");
    let before = f.iotas();
    for bad in [
        json!({"route": "accept", "report": 5}),
        json!({"route": "accept", "report": "r.md", "pages": "three"}),
    ] {
        let e = f.complete(&run, "draft", Some(bad)).unwrap_err();
        assert_eq!(e.code(), "invalid_args", "{e}");
        assert!(e.to_string().contains("output_contract_violation"), "{e}");
        assert_eq!(e.contract_code(), Some("output_contract_violation"));
        assert_eq!(
            serde_json::to_value(pim_app::envelope::Envelope::from_error(&e)).unwrap()["error"]["details"],
            json!({"contract_code": "output_contract_violation"})
        );
    }
    assert_eq!(f.iotas(), before);
    // The attempt is still open: report correct outputs.
    f.complete(
        &run,
        "draft",
        Some(json!({"route": "accept", "report": "r.md"})),
    )
    .unwrap();
    f.claim(&run, "decision");
    let v = f.complete(&run, "decision", None).unwrap();
    assert_eq!(outcome(&v), "succeeded");
    assert!(
        v["outcome"]["outputs"].get("pages").is_none(),
        "optional output"
    );
}

#[test]
fn an_exception_end_is_not_success() {
    let mut f = Fx::new(true);
    let run = f.start();
    let v = f.draft_and_decide(&run, json!({"route": "reject", "report": "r.md"}));
    assert_eq!(outcome(&v), "exception");
    assert_eq!(v["outcome"]["end"], "r1#rev/rejected");
    assert!(!f.succeeded(&run));
}

#[test]
fn exhaustion_ends_the_run_at_the_error_end_or_as_exhausted() {
    for (error_end, want, end) in [
        (true, "exception", json!("r1#rev/failed")),
        (false, "exhausted", Value::Null),
    ] {
        let mut f = Fx::new(error_end);
        let run = f.start();
        f.claim(&run, "draft");
        let v = f.fail(&run, "draft");
        assert_eq!(v["status"], "pending");
        assert_eq!(outcome(&v), "retrying");
        assert_eq!(outcome(&f.show(&run)), "retrying");
        f.claim(&run, "draft");
        let v = f.fail(&run, "draft");
        assert_eq!(v["status"], "blocked");
        // Never a running process with no actionable work.
        assert_eq!(v["run_status"], "completed");
        assert!(v["actionable"].as_array().unwrap().is_empty());
        assert_eq!(outcome(&v), want, "error end {error_end}");
        assert_eq!(v["outcome"]["end"], end);
        assert!(
            v["outcome"]["reason"]
                .as_str()
                .unwrap()
                .contains("rework budget exhausted at `r1#rev/draft`")
        );
        let shown = f.show(&run);
        assert!(
            shown["occurrences"]
                .as_array()
                .unwrap()
                .iter()
                .all(|o| o["status"] != "pending"),
            "{shown}"
        );
        assert!(!f.succeeded(&run));
        let e = f
            .run(&[("op", "claim"), ("target", &format!("{run}:r1#rev/draft"))])
            .unwrap_err();
        assert_eq!(e.code(), "conflict");
    }
}

#[test]
fn cancel_records_reason_and_actor_and_is_final() {
    let mut f = Fx::new(true);
    let run = f.start();
    let attempt = f.claim(&run, "draft");
    let v = f
        .run(&[
            ("op", "cancel"),
            ("target", &run),
            ("reason", "superseded"),
            ("by", "controller"),
        ])
        .unwrap();
    assert_eq!(v["status"], "completed");
    assert_eq!(outcome(&v), "cancelled");
    assert_eq!(v["outcome"]["reason"], "superseded");
    assert_eq!(v["outcome"]["cancelled_by"], "controller");
    let draft = v["occurrences"]
        .as_array()
        .unwrap()
        .iter()
        .find(|o| o["element"] == "r1#rev/draft")
        .unwrap();
    assert_eq!(draft["status"], "failed");
    assert_eq!(draft["attempts"][0]["attempt"], attempt.as_str());
    assert_eq!(draft["attempts"][0]["reason"], "cancelled: superseded");
    assert!(!f.succeeded(&run));
    let before = f.iotas();
    let e = f.run(&[("op", "cancel"), ("target", &run)]).unwrap_err();
    assert_eq!(e.code(), "conflict");
    let e = f
        .complete(&run, "draft", Some(json!({"route": "accept"})))
        .unwrap_err();
    assert_eq!(e.code(), "conflict");
    assert_eq!(f.iotas(), before);
}

/// A completed run written before outcomes were recorded (no `outcome`
/// prop) still loads; it reached the single end, so it reads as
/// `succeeded` with `recorded: false`.
#[test]
fn a_completed_run_without_a_recorded_outcome_still_loads() {
    let mut f = Fx::new(true);
    let run = f.start();
    f.draft_and_decide(&run, json!({"route": "accept", "report": "r.md"}));
    // Strip the record as an older pim would have left it.
    f.cx.raw = true;
    for k in ["outcome", "outcome_reason", "end", "outputs"] {
        pim_app::node::run_in(
            &pim_app::node::NodeCommand::Update(pim_app::node::UpdateArgs {
                id: run.clone(),
                sets: vec![format!("{k}=null")],
                set_strs: vec![],
                status: None,
                add_labels: vec![],
                rm_labels: vec![],
                by: None,
            }),
            &mut f.cx,
        )
        .unwrap();
    }
    f.cx.raw = false;
    let v = f.show(&run);
    assert_eq!(v["status"], "completed");
    assert_eq!(outcome(&v), "succeeded");
    assert_eq!(v["outcome"]["recorded"], false);
}

#[test]
fn invocation_views_report_the_outcome() {
    let mut f = Fx::new(true);
    let root = f.root.clone();
    f.cx.locator.namespace = Some("work".into());
    pim_app::init::run_in(&mut f.cx, &root, Some("issue"), &Default::default()).unwrap();
    let (v, _) = pim_app::node::run_in(
        &pim_app::node::NodeCommand::Create(pim_app::node::CreateArgs {
            kind: "epic".into(),
            props: vec![],
            prop_strs: vec!["title=Epic".into()],
            labels: vec![],
            by: None,
        }),
        &mut f.cx,
    )
    .unwrap();
    f.cx.locator.namespace = Some("reviews".into());
    let epic = v["node"]["id"].as_str().unwrap().to_string();
    let inv = f
        .run(&[
            ("op", "invoke"),
            ("target", "r1#rev"),
            ("owner", &epic),
            ("owner-namespace", "work"),
            ("hook", "review"),
            ("plan", "p"),
        ])
        .unwrap();
    assert_eq!(inv["run_state"]["outcome"], "created");
    let run = inv["run"].as_str().unwrap().to_string();
    f.draft_and_decide(&run, json!({"route": "accept", "report": "r.md"}));
    let list = f
        .run(&[
            ("op", "invocations"),
            ("target", &epic),
            ("owner-namespace", "work"),
        ])
        .unwrap();
    let state = &list["invocations"][0]["run_state"];
    assert_eq!(state["status"], "completed");
    assert_eq!(state["outcome"], "succeeded");
    assert_eq!(state["success"], true);
    assert_eq!(state["outputs"]["report"]["value"], "r.md");
    assert!(f.succeeded(&run));
}
