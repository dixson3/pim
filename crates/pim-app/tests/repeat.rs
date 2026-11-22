//! Bounded review rounds (ADR 0018) at the application layer, on a private
//! in-memory store. A "restart" rebuilds the store from its journal alone.
//!
//! Author: James Dixson (`dixson3`). License: MIT.

use std::collections::BTreeMap;
use std::path::PathBuf;

use pim_app::mount::MountArgs;
use pim_app::store::Opened;
use pim_app::{Context, StoreLocator};
use pim_core::{Iota, Journal, MemoryJournal, ReplicaId, Store};
use serde_json::{Value, json};

const ROUNDS: &str = include_str!("../../../docs/tutorial/review-rounds.edn");

struct Fx {
    _dir: tempfile::TempDir,
    root: PathBuf,
    cx: Context,
    restarts: u32,
}

fn locator(ns: &str) -> StoreLocator {
    StoreLocator {
        namespace: Some(ns.into()),
        actor: Some("editor".into()),
        ..StoreLocator::default()
    }
}

impl Fx {
    fn new() -> Fx {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().to_path_buf();
        let store = Store::new(MemoryJournal::new(), ReplicaId::new("r-0"));
        let cx = Context::in_memory(store, &locator("reviews"), &root).unwrap();
        let mut fx = Fx {
            _dir: dir,
            root,
            cx,
            restarts: 0,
        };
        let p = fx.root.join("rounds.edn");
        std::fs::write(&p, ROUNDS).unwrap();
        pim_app::mount::run_in(
            &MountArgs {
                file: p,
                name: Some("rv".into()),
                by: None,
            },
            &mut fx.cx,
        )
        .unwrap();
        fx
    }

    /// Drop the store and open a new one from the journal alone (another
    /// writer replica, nothing carried over in memory).
    fn restart(&mut self) {
        self.restarts += 1;
        let Opened::Memory(s) = &self.cx.handle.opened else {
            panic!("memory store")
        };
        let journal = s.journal().clone();
        let store = Store::open(journal, ReplicaId::new(format!("r-{}", self.restarts))).unwrap();
        self.cx = Context::in_memory(store, &locator("reviews"), &self.root).unwrap();
    }

    fn run(&mut self, args: &[(&str, &str)], by: &str) -> pim_core::Result<Value> {
        let args: BTreeMap<String, String> = args
            .iter()
            .map(|(k, v)| (k.to_string(), v.to_string()))
            .collect();
        let read = matches!(args["op"].as_str(), "show" | "rounds");
        let by = (!read).then_some(by);
        pim_app::appcmd::run_command(&mut self.cx, "run", &args, by).map(|(v, _)| v)
    }

    /// Start an article and claim its review loop; returns (run, owner).
    fn article(&mut self) -> (String, String) {
        let v = self
            .run(&[("op", "start"), ("target", "rv#article")], "editor")
            .unwrap();
        let run = v["run"].as_str().unwrap().to_string();
        let owner = format!("{run}:rv#article/review-loop");
        self.run(&[("op", "claim"), ("target", &owner)], "editor")
            .unwrap();
        (run, owner)
    }

    fn repeat(&mut self, owner: &str, subject: &str) -> pim_core::Result<Value> {
        self.run(
            &[
                ("op", "repeat"),
                ("target", "rv#round"),
                ("owner", owner),
                ("hook", "review"),
                ("subject", subject),
            ],
            "editor",
        )
    }

    fn current(v: &Value) -> String {
        v["current"].as_str().unwrap().to_string()
    }

    fn claim_review(&mut self, round: &str, by: &str) -> pim_core::Result<Value> {
        self.run(
            &[
                ("op", "claim"),
                ("target", &format!("{round}:rv#round/review")),
            ],
            by,
        )
    }

    fn verdict(&mut self, round: &str, by: &str, verdict: &str) -> pim_core::Result<Value> {
        let outputs = json!({ "verdict": verdict }).to_string();
        self.run(
            &[
                ("op", "complete"),
                ("target", &format!("{round}:rv#round/review")),
                ("outputs", &outputs),
            ],
            by,
        )
    }

    fn review(&mut self, round: &str, by: &str, verdict: &str) {
        self.claim_review(round, by).unwrap();
        self.verdict(round, by, verdict).unwrap();
    }

    fn show(&mut self, run: &str) -> Value {
        self.run(&[("op", "show"), ("target", run)], "editor")
            .unwrap()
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

    /// The run's outcome record says `succeeded`.
    fn succeeded(&mut self, run: &str) -> bool {
        self.show(run)["outcome"]["outcome"] == "succeeded"
    }
}

fn decisions(series: &Value) -> Vec<(u64, String, Option<String>)> {
    series["rounds"]
        .as_array()
        .unwrap()
        .iter()
        .map(|r| {
            (
                r["iteration"].as_u64().unwrap(),
                r["subject"].as_str().unwrap().to_string(),
                r["decision"]["decision"].as_str().map(str::to_string),
            )
        })
        .collect()
}

fn code(e: pim_core::Error, envelope: &str, prefix: &str) {
    assert_eq!(e.code(), envelope, "{e}");
    assert!(e.to_string().contains(prefix), "{e}");
}

#[test]
fn review_revise_and_independent_second_review_accepts_the_latest_subject() {
    let mut f = Fx::new();
    let (article, owner) = f.article();
    let s = f.repeat(&owner, "rev-1").unwrap();
    assert_eq!(
        (s["action"].as_str(), s["status"].as_str()),
        (Some("started"), Some("open"))
    );
    assert_eq!(
        s["max_rounds"], 3,
        "declared by the owner task, pinned by round 1"
    );
    assert_eq!(s["independent"], true);
    let r1 = Fx::current(&s);

    // The reviser may not review their own revision.
    let e = f.claim_review(&r1, "editor").unwrap_err();
    code(e, "conflict", "reviewer_not_independent");
    f.review(&r1, "alice", "revise");

    // A revise verdict needs a new revision before the next round.
    let before = f.iotas();
    code(
        f.repeat(&owner, "rev-1").unwrap_err(),
        "conflict",
        "revision_required",
    );
    assert_eq!(f.iotas(), before);

    let s = f.repeat(&owner, "rev-2").unwrap();
    assert_eq!(s["action"], "continue");
    let r2 = Fx::current(&s);
    assert_ne!(r1, r2, "each round is its own run");
    f.review(&r2, "bob", "accept");
    let s = f.repeat(&owner, "rev-2").unwrap();
    assert_eq!(
        (s["action"].as_str(), s["status"].as_str()),
        (Some("accept"), Some("accepted"))
    );
    assert_eq!(
        decisions(&s),
        [
            (1, "rev-1".into(), Some("continue".into())),
            (2, "rev-2".into(), Some("accept".into()))
        ]
    );
    let rounds = s["rounds"].as_array().unwrap();
    assert_eq!(rounds[0]["reviewers"], json!(["alice"]));
    assert_eq!(rounds[1]["reviewers"], json!(["bob"]));
    assert_eq!(rounds[0]["revised_by"], "editor");
    assert_eq!(rounds[0]["verdict"], "revise");
    assert_eq!(rounds[1]["verdict"], "accept");

    // The owner completed; the article reached its success end with the
    // accepted subject.
    let a = f.show(&article);
    assert_eq!(a["outcome"]["outcome"], "succeeded");
    assert_eq!(a["outcome"]["outputs"]["subject"]["value"], "rev-2");
    assert!(f.succeeded(&article));

    // Final: a repeat returns the series and writes nothing.
    let before = f.iotas();
    let again = f.repeat(&owner, "rev-3").unwrap();
    assert_eq!(again["action"], "decided");
    assert_eq!(f.iotas(), before);
    let listed = f
        .run(
            &[("op", "rounds"), ("target", &owner), ("hook", "review")],
            "editor",
        )
        .unwrap();
    assert_eq!(decisions(&listed), decisions(&s));
}

#[test]
fn only_the_latest_subject_revision_can_pass() {
    let mut f = Fx::new();
    let (article, owner) = f.article();
    let r1 = Fx::current(&f.repeat(&owner, "rev-1").unwrap());
    // The same subject resumes the running round.
    let resumed = f.repeat(&owner, "rev-1").unwrap();
    assert_eq!(
        (resumed["action"].as_str(), Fx::current(&resumed)),
        (Some("resumed"), r1.clone())
    );

    // Revised while the review is in progress: the stale review is
    // cancelled and can no longer accept.
    f.claim_review(&r1, "alice").unwrap();
    let s = f.repeat(&owner, "rev-2").unwrap();
    let r2 = Fx::current(&s);
    assert_eq!(s["rounds"][0]["decision"]["decision"], "continue");
    assert!(
        s["rounds"][0]["decision"]["reason"]
            .as_str()
            .unwrap()
            .starts_with("stale")
    );
    assert_eq!(s["rounds"][0]["outcome"], "cancelled");
    code(
        f.verdict(&r1, "alice", "accept").unwrap_err(),
        "conflict",
        "",
    );

    // Accepted, but revised again before the decision: still stale.
    f.review(&r2, "bob", "accept");
    let s = f.repeat(&owner, "rev-3").unwrap();
    assert_eq!(s["rounds"][1]["decision"]["decision"], "continue");
    assert_eq!(s["status"], "open");
    let r3 = Fx::current(&s);
    f.review(&r3, "carol", "accept");
    let s = f.repeat(&owner, "rev-3").unwrap();
    assert_eq!(s["status"], "accepted");
    assert_eq!(
        decisions(&s),
        [
            (1, "rev-1".into(), Some("continue".into())),
            (2, "rev-2".into(), Some("continue".into())),
            (3, "rev-3".into(), Some("accept".into()))
        ]
    );
    assert_eq!(
        f.show(&article)["outcome"]["outputs"]["subject"]["value"],
        "rev-3"
    );
}

/// Always-revise: the series exhausts exactly at the bound and the article
/// reaches its error end. The outcome is `exception` (not `exhausted`)
/// because the article declares an error end (ADR 0017). The store is
/// rebuilt from its journal before every step.
#[test]
fn always_revise_reaches_the_exception_end_at_the_bound_across_restarts() {
    let mut f = Fx::new();
    let (article, owner) = f.article();
    for k in 1..=3 {
        f.restart();
        let s = f.repeat(&owner, &format!("rev-{k}")).unwrap();
        assert_eq!(s["rounds"].as_array().unwrap().len(), k);
        let round = Fx::current(&s);
        f.restart();
        f.review(&round, &format!("reviewer-{k}"), "revise");
        f.restart();
        assert_eq!(f.show(&article)["outcome"]["outcome"], "running");
    }
    let s = f.repeat(&owner, "rev-4").unwrap();
    assert_eq!(
        (s["action"].as_str(), s["status"].as_str()),
        (Some("exhaust"), Some("exhausted"))
    );
    assert_eq!(
        s["rounds"].as_array().unwrap().len(),
        3,
        "no round past the bound"
    );
    assert_eq!(s["rounds"][2]["decision"]["decision"], "exhaust");
    f.restart();
    let a = f.show(&article);
    assert_eq!(a["status"], "completed");
    assert_eq!(a["outcome"]["outcome"], "exception");
    assert_eq!(a["outcome"]["end"], "rv#article/failed");
    assert!(!f.succeeded(&article));
    let before = f.iotas();
    assert_eq!(f.repeat(&owner, "rev-5").unwrap()["action"], "decided");
    assert_eq!(f.iotas(), before);
}

#[test]
fn an_issue_owner_pins_its_bound() {
    let mut f = Fx::new();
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
    let req = |subject: &str, max: Option<&str>| {
        let mut a = vec![
            ("op", "repeat".to_string()),
            ("target", "rv#round".into()),
            ("owner", epic.clone()),
            ("owner-namespace", "work".into()),
            ("hook", "spec-review".into()),
            ("plan", "p".into()),
            ("subject", subject.into()),
        ];
        if let Some(m) = max {
            a.push(("max-rounds", m.into()));
        }
        a
    };
    let call = |f: &mut Fx, a: Vec<(&str, String)>| {
        let a: Vec<(&str, &str)> = a.iter().map(|(k, v)| (*k, v.as_str())).collect();
        f.run(&a, "editor")
    };
    code(
        call(&mut f, req("s1", None)).unwrap_err(),
        "invalid_args",
        "needs a bound",
    );
    let s = call(&mut f, req("s1", Some("2"))).unwrap();
    assert_eq!(s["max_rounds"], 2);
    let r1 = Fx::current(&s);
    code(
        call(&mut f, req("s1", Some("3"))).unwrap_err(),
        "conflict",
        "invocation_drift",
    );
    // Without independence, the reviser may review.
    f.review(&r1, "editor", "revise");
    let s = call(&mut f, req("s2", None)).unwrap();
    let r2 = Fx::current(&s);
    f.review(&r2, "editor", "revise");
    let s = call(&mut f, req("s3", None)).unwrap();
    assert_eq!(s["status"], "exhausted");
    assert_eq!(s["rounds"].as_array().unwrap().len(), 2);
}

/// A series belongs to one plan: two plans on one owner and hook are two
/// series, `run rounds` reports one plan at a time, and with no plan to
/// default to (an unmounted, unguarded issue owner) it asks for `--plan`.
#[test]
fn two_plans_on_one_owner_and_hook_are_separate_series() {
    let mut f = Fx::new();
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
    for (plan, max) in [("a", "2"), ("b", "5")] {
        let s = f
            .run(
                &[
                    ("op", "repeat"),
                    ("target", "rv#round"),
                    ("owner", &epic),
                    ("owner-namespace", "work"),
                    ("hook", "review"),
                    ("plan", plan),
                    ("subject", "s1"),
                    ("max-rounds", max),
                ],
                "editor",
            )
            .unwrap();
        assert_eq!(s["action"], "started", "plan {plan}: {s}");
        assert_eq!(s["plan"], plan);
        assert_eq!(s["rounds"].as_array().unwrap().len(), 1, "plan {plan}");
    }
    for (plan, max) in [("a", 2), ("b", 5)] {
        let s = f
            .run(
                &[
                    ("op", "rounds"),
                    ("target", &epic),
                    ("owner-namespace", "work"),
                    ("hook", "review"),
                    ("plan", plan),
                ],
                "editor",
            )
            .unwrap();
        assert_eq!(s["plan"], plan);
        assert_eq!(s["max_rounds"], max, "plan {plan}: {s}");
        assert_eq!(s["rounds"].as_array().unwrap().len(), 1, "plan {plan}");
    }
    let e = f
        .run(
            &[
                ("op", "rounds"),
                ("target", &epic),
                ("owner-namespace", "work"),
                ("hook", "review"),
            ],
            "editor",
        )
        .unwrap_err();
    code(e, "invalid_args", "--plan");
    // An occurrence owner defaults to its run's process mount name.
    let (_, owner) = f.article();
    let s = f.repeat(&owner, "v1").unwrap();
    assert_eq!(s["plan"], "rv");
    let s = f
        .run(
            &[("op", "rounds"), ("target", &owner), ("hook", "review")],
            "editor",
        )
        .unwrap();
    assert_eq!(s["plan"], "rv");
    assert_eq!(s["rounds"].as_array().unwrap().len(), 1);
}

/// An invalid `:repeat` declaration is refused when the definition is
/// mounted (`invalid_repeat`), and nothing is written.
#[test]
fn an_invalid_repeat_declaration_is_refused_at_mount() {
    let mut f = Fx::new();
    let before = f.iotas();
    let bad = ROUNDS.replace(
        ":repeat {:max_rounds 3 :independent true}",
        ":repeat {:max_rounds \"many\" :independent \"yes\" :bogus 1}",
    );
    assert_ne!(bad, ROUNDS);
    let p = f.root.join("bad.edn");
    std::fs::write(&p, bad).unwrap();
    let e = pim_app::mount::run_in(
        &MountArgs {
            file: p,
            name: Some("bad".into()),
            by: None,
        },
        &mut f.cx,
    )
    .unwrap_err();
    // The mount error carries the document code and the rule's message.
    let m = e.to_string();
    assert_eq!(e.code(), "invalid_args", "{m}");
    assert!(
        m.contains("invalid_process") && m.contains("`:repeat` must be a map"),
        "{m}"
    );
    assert_eq!(f.iotas(), before);
}

#[test]
fn a_cyclic_review_loop_is_still_refused() {
    let cyclic = ROUNDS.replace(
        "(sequence-flow f2 review done))))",
        "(exclusive-gateway again {:title \"Again?\" :outcomes [:yes :no] :default :no})\n      (sequence-flow f2 review again)\n      (sequence-flow f3 again review {:outcome :yes})\n      (sequence-flow f4 again done {:outcome :no}))))",
    );
    let e =
        pim_document::compile_definition(cyclic.as_bytes(), &pim_document::AppCatalog::embedded())
            .unwrap_err();
    assert!(
        e.iter()
            .any(|d| d.rule.as_deref() == Some("process_cycle_unsupported")),
        "{e:#?}"
    );
}
