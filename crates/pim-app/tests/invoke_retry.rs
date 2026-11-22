//! One invocation per logical hook (ADR 0016, 0019): a guarded owner's plan
//! is pinned by its seal, a failed hook is retried as the next invocation
//! attempt of the same key, and only the latest attempt decides the guard.
//!
//! Author: James Dixson (`dixson3`). License: MIT.

use std::collections::BTreeMap;
use std::path::PathBuf;

use pim_app::closeguard::{GuardCommand, GuardShowArgs, GuardTarget, SealArgs};
use pim_app::mount::MountArgs;
use pim_app::store::Opened;
use pim_app::{Context, StoreLocator};
use pim_core::{Iota, Journal, MemoryJournal, ReplicaId, Store};
use serde_json::{Value, json};

const ROUNDS: &str = include_str!("../../../docs/tutorial/review-rounds.edn");

struct Fx {
    _dir: tempfile::TempDir,
    cx: Context,
}

impl Fx {
    fn new() -> Fx {
        let dir = tempfile::tempdir().unwrap();
        let root: PathBuf = dir.path().to_path_buf();
        let locator = StoreLocator {
            namespace: Some("work".into()),
            actor: Some("lead".into()),
            ..StoreLocator::default()
        };
        let store = Store::new(MemoryJournal::new(), ReplicaId::new("r-retry"));
        let mut cx = Context::in_memory(store, &locator, &root).unwrap();
        pim_app::init::run_in(&mut cx, &root, Some("issue"), &Default::default()).unwrap();
        let p = root.join("rounds.edn");
        std::fs::write(&p, ROUNDS).unwrap();
        pim_app::mount::run_in(
            &MountArgs {
                file: p,
                name: Some("rv".into()),
                by: None,
            },
            &mut cx,
        )
        .unwrap();
        Fx { _dir: dir, cx }
    }

    fn cmd(&mut self, name: &str, args: &[(&str, &str)]) -> pim_core::Result<Value> {
        let args: BTreeMap<String, String> = args
            .iter()
            .map(|(k, v)| (k.to_string(), v.to_string()))
            .collect();
        pim_app::appcmd::run_command(&mut self.cx, name, &args, None).map(|(v, _)| v)
    }

    fn run(&mut self, args: &[(&str, &str)]) -> pim_core::Result<Value> {
        let saved = self.cx.locator.namespace.replace("reviews".into());
        let out = self.cmd("run", args);
        self.cx.locator.namespace = saved;
        out
    }

    fn guarded_epic(&mut self, plan: Option<&str>) -> String {
        let id = self
            .cmd("create", &[("title", "Epic"), ("kind", "epic")])
            .unwrap()["node"]["id"]
            .as_str()
            .unwrap()
            .to_string();
        self.guard(GuardCommand::Enable(GuardTarget {
            id: id.clone(),
            by: None,
        }))
        .unwrap();
        if let Some(p) = plan {
            self.seal(&id, p).unwrap();
        }
        id
    }

    fn guard(&mut self, c: GuardCommand) -> pim_core::Result<Value> {
        pim_app::closeguard::run_in(&c, &mut self.cx).map(|(v, _)| v)
    }

    fn seal(&mut self, id: &str, plan: &str) -> pim_core::Result<Value> {
        self.guard(GuardCommand::Seal(SealArgs {
            id: id.into(),
            hooks: vec!["review".into()],
            none: false,
            plan: Some(plan.into()),
            by: None,
        }))
    }

    fn status(&mut self, id: &str) -> String {
        let v = self
            .guard(GuardCommand::Show(GuardShowArgs { id: id.into() }))
            .unwrap();
        v["hooks"][0]["status"].as_str().unwrap().to_string()
    }

    fn invoke(&mut self, owner: &str, extra: &[(&str, &str)]) -> pim_core::Result<Value> {
        let mut a = vec![
            ("op", "invoke"),
            ("target", "rv#round"),
            ("owner", owner),
            ("owner-namespace", "work"),
            ("hook", "review"),
        ];
        a.extend_from_slice(extra);
        self.run(&a)
    }

    fn review(&mut self, run: &str, outputs: Value) {
        let occ = format!("{run}:rv#round/review");
        self.run(&[("op", "claim"), ("target", &occ)]).unwrap();
        let o = outputs.to_string();
        self.run(&[("op", "complete"), ("target", &occ), ("outputs", &o)])
            .unwrap();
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

fn run_of(v: &Value) -> String {
    v["run"].as_str().unwrap().to_string()
}

fn code(e: pim_core::Error, prefix: &str) {
    assert_eq!(e.code(), "conflict", "{e}");
    assert!(e.to_string().contains(prefix), "{e}");
}

#[test]
fn a_guarded_owner_only_takes_its_sealed_plan() {
    let mut f = Fx::new();
    let e = f.guarded_epic(Some("p1"));
    let before = f.iotas();
    code(
        f.invoke(&e, &[("plan", "p2")]).unwrap_err(),
        "plan_mismatch",
    );
    assert_eq!(f.iotas(), before, "nothing written");
    // The plan defaults to the sealed one.
    let v = f.invoke(&e, &[]).unwrap();
    assert_eq!(v["binding"]["plan"], "p1");
    assert_eq!(v["binding"]["attempt"], 1);
    // Repeat series are pinned the same way.
    let e = f
        .run(&[
            ("op", "repeat"),
            ("target", "rv#round"),
            ("owner", &e),
            ("owner-namespace", "work"),
            ("hook", "review"),
            ("plan", "p2"),
            ("subject", "s1"),
            ("max-rounds", "2"),
        ])
        .unwrap_err();
    code(e, "plan_mismatch");
}

#[test]
fn an_invocation_before_the_seal_under_another_plan_does_not_count() {
    let mut f = Fx::new();
    let e = f.guarded_epic(None);
    let other = run_of(&f.invoke(&e, &[("plan", "elsewhere")]).unwrap());
    f.review(&other, json!({"verdict": "accept"}));
    f.seal(&e, "p1").unwrap();
    assert_eq!(f.status(&e), "missing");
}

#[test]
fn retry_is_allowed_only_after_an_attempt_ended_without_success() {
    let mut f = Fx::new();
    let e = f.guarded_epic(Some("p1"));
    code(
        f.invoke(&e, &[("retry", "true")]).unwrap_err(),
        "retry_not_allowed",
    );
    let r1 = run_of(&f.invoke(&e, &[]).unwrap());
    // While running.
    let before = f.iotas();
    code(
        f.invoke(&e, &[("retry", "true")]).unwrap_err(),
        "retry_not_allowed",
    );
    assert_eq!(f.iotas(), before);
    // After an exception: attempt 2, and without --retry the latest returns.
    f.review(&r1, json!({"note": "no verdict"}));
    assert_eq!(f.status(&e), "failed");
    let v2 = f.invoke(&e, &[("retry", "true")]).unwrap();
    assert_eq!(
        (v2["status"].clone(), v2["binding"]["attempt"].clone()),
        (json!("created"), json!(2))
    );
    let r2 = run_of(&v2);
    assert_ne!(r1, r2);
    assert_eq!(
        run_of(&f.invoke(&e, &[]).unwrap()),
        r2,
        "ensure returns the latest"
    );
    assert_eq!(
        f.status(&e),
        "pending",
        "the latest attempt decides, not the failed one"
    );
    // After success.
    f.review(&r2, json!({"verdict": "accept"}));
    assert_eq!(f.status(&e), "satisfied");
    code(
        f.invoke(&e, &[("retry", "true")]).unwrap_err(),
        "retry_not_allowed",
    );
    // Both attempts stay readable.
    let list = f
        .run(&[
            ("op", "invocations"),
            ("target", &e),
            ("owner-namespace", "work"),
        ])
        .unwrap();
    let got: Vec<(Value, Value)> = list["invocations"]
        .as_array()
        .unwrap()
        .iter()
        .map(|i| {
            (
                i["binding"]["attempt"].clone(),
                i["run_state"]["outcome"].clone(),
            )
        })
        .collect();
    assert_eq!(
        got,
        [
            (json!(1), json!("exception")),
            (json!(2), json!("succeeded"))
        ]
    );
}

#[test]
fn a_failed_latest_attempt_fails_the_hook_even_after_an_earlier_failure() {
    let mut f = Fx::new();
    let e = f.guarded_epic(Some("p1"));
    let r1 = run_of(&f.invoke(&e, &[]).unwrap());
    f.review(&r1, json!({}));
    let r2 = run_of(&f.invoke(&e, &[("retry", "true")]).unwrap());
    assert_eq!(f.status(&e), "pending");
    f.run(&[("op", "cancel"), ("target", &r2)]).unwrap();
    assert_eq!(f.status(&e), "failed");
    let show = f
        .guard(GuardCommand::Show(GuardShowArgs { id: e.clone() }))
        .unwrap();
    let deciding: Vec<(Value, Value)> = show["hooks"][0]["runs"]
        .as_array()
        .unwrap()
        .iter()
        .map(|r| (r["attempt"].clone(), r["deciding"].clone()))
        .collect();
    assert!(deciding.contains(&(json!(2), json!(true))), "{deciding:?}");
    assert!(deciding.contains(&(json!(1), json!(false))), "{deciding:?}");
}

#[test]
fn a_retry_replayed_after_a_lost_acknowledgement_returns_the_same_run() {
    let mut f = Fx::new();
    let e = f.guarded_epic(Some("p1"));
    let r1 = run_of(&f.invoke(&e, &[]).unwrap());
    f.review(&r1, json!({}));
    let first = f
        .invoke(&e, &[("retry", "true"), ("expect-attempt", "2")])
        .unwrap();
    assert_eq!(first["status"], "created");
    let before = f.iotas();
    let again = f
        .invoke(&e, &[("retry", "true"), ("expect-attempt", "2")])
        .unwrap();
    assert_eq!(
        (again["status"].clone(), run_of(&again)),
        (json!("existing"), run_of(&first))
    );
    assert_eq!(f.iotas(), before, "no third attempt");
    // Without --expect-attempt the replay is refused instead (the latest
    // attempt is running), still without a third attempt.
    code(
        f.invoke(&e, &[("retry", "true")]).unwrap_err(),
        "retry_not_allowed",
    );
    code(
        f.invoke(&e, &[("retry", "true"), ("expect-attempt", "5")])
            .unwrap_err(),
        "retry_not_allowed",
    );
    assert_eq!(f.iotas(), before);
    let e2 = f.invoke(&e, &[("expect-attempt", "2")]).unwrap_err();
    assert_eq!(e2.code(), "invalid_args");
}

#[test]
fn unguarded_owners_keep_plan_freedom() {
    let mut f = Fx::new();
    let id = f
        .cmd("create", &[("title", "Free"), ("kind", "epic")])
        .unwrap()["node"]["id"]
        .as_str()
        .unwrap()
        .to_string();
    let a = f.invoke(&id, &[("plan", "a")]).unwrap();
    let b = f.invoke(&id, &[("plan", "b")]).unwrap();
    assert_ne!(run_of(&a), run_of(&b));
}
