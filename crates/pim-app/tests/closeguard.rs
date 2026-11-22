//! Completion guards (ADR 0019) at the application layer, on a private
//! in-memory store whose journal the test reads directly.
//!
//! Author: James Dixson (`dixson3`). License: MIT.

use std::collections::BTreeMap;

use pim_app::closeguard::GuardCommand;
use pim_app::mount::MountArgs;
use pim_app::node::{CloseArgs, NodeCommand, ReopenArgs, UpdateArgs};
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
    /// `work` bound to the issue app; `rv` mounted in `reviews`.
    fn new() -> Fx {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().to_path_buf();
        let locator = StoreLocator {
            namespace: Some("work".into()),
            actor: Some("lead".into()),
            ..StoreLocator::default()
        };
        let store = Store::new(MemoryJournal::new(), ReplicaId::new("r-guard"));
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

    fn create(&mut self, title: &str, kind: &str, parent: Option<&str>) -> String {
        let mut a = vec![("title", title), ("kind", kind)];
        if let Some(p) = parent {
            a.push(("parent", p));
        }
        let v = self.cmd("create", &a).unwrap();
        v["node"]["id"].as_str().unwrap().to_string()
    }

    fn node(&mut self, c: NodeCommand) -> pim_core::Result<Value> {
        pim_app::node::run_in(&c, &mut self.cx).map(|(v, _)| v)
    }

    fn guard(&mut self, c: GuardCommand) -> pim_core::Result<Value> {
        pim_app::closeguard::run_in(&c, &mut self.cx).map(|(v, _)| v)
    }

    fn enable(&mut self, id: &str) {
        self.guard(GuardCommand::Enable(pim_app::closeguard::GuardTarget {
            id: id.into(),
            by: None,
        }))
        .unwrap();
    }

    fn seal(&mut self, id: &str, hooks: &[&str]) -> pim_core::Result<Value> {
        self.guard(GuardCommand::Seal(pim_app::closeguard::SealArgs {
            id: id.into(),
            hooks: hooks.iter().map(|h| h.to_string()).collect(),
            none: hooks.is_empty(),
            plan: Some("p".into()),
            by: None,
        }))
    }

    fn show(&mut self, id: &str) -> Value {
        self.guard(GuardCommand::Show(pim_app::closeguard::GuardShowArgs {
            id: id.into(),
        }))
        .unwrap()
    }

    fn update(&mut self, id: &str, sets: &[&str], status: Option<&str>) -> pim_core::Result<Value> {
        self.node(NodeCommand::Update(UpdateArgs {
            id: id.into(),
            sets: sets.iter().map(|s| s.to_string()).collect(),
            set_strs: vec![],
            status: status.map(str::to_string),
            add_labels: vec![],
            rm_labels: vec![],
            by: None,
        }))
    }

    /// Every close route of the validated path.
    fn close_routes(&mut self, id: &str) -> Vec<pim_core::Result<Value>> {
        vec![
            self.cmd("close", &[("id", id)]),
            self.node(NodeCommand::Close(CloseArgs {
                id: id.into(),
                reason: None,
                by: None,
            })),
            self.update(id, &[], Some("closed")),
        ]
    }

    fn run(&mut self, args: &[(&str, &str)]) -> pim_core::Result<Value> {
        let saved = self.cx.locator.namespace.replace("reviews".into());
        let out = self.cmd("run", args);
        self.cx.locator.namespace = saved;
        out
    }

    /// Invoke the round process as `hook` of `owner` (plan `plan`).
    fn invoke(&mut self, owner: &str, hook: &str, plan: &str) -> String {
        let v = self
            .run(&[
                ("op", "invoke"),
                ("target", "rv#round"),
                ("owner", owner),
                ("owner-namespace", "work"),
                ("hook", hook),
                ("plan", plan),
            ])
            .unwrap();
        v["run"].as_str().unwrap().to_string()
    }

    fn review(&mut self, run: &str, verdict: &str) {
        let occ = format!("{run}:rv#round/review");
        self.run(&[("op", "claim"), ("target", &occ)]).unwrap();
        let outputs = json!({ "verdict": verdict }).to_string();
        self.run(&[("op", "complete"), ("target", &occ), ("outputs", &outputs)])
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

    /// Every close route is refused with `close_guarded` mentioning
    /// `needle`, and nothing is written.
    fn refused(&mut self, id: &str, needle: &str) {
        let before = self.iotas();
        for r in self.close_routes(id) {
            let e = r.unwrap_err();
            assert_eq!(e.code(), "conflict", "{e}");
            let m = e.to_string();
            assert!(m.contains("close_guarded") && m.contains(needle), "{m}");
        }
        assert_eq!(self.iotas(), before, "a refused close writes nothing");
    }
}

fn hook_status(show: &Value, hook: &str) -> String {
    show["hooks"]
        .as_array()
        .unwrap()
        .iter()
        .find(|h| h["hook"] == hook)
        .unwrap()["status"]
        .as_str()
        .unwrap()
        .to_string()
}

#[test]
fn a_guarded_issue_can_start_work() {
    let mut f = Fx::new();
    let e = f.create("Epic", "epic", None);
    f.enable(&e);
    let ready = f.cmd("ready", &[]).unwrap();
    assert!(
        ready["ready"]
            .as_array()
            .unwrap()
            .iter()
            .any(|n| n["id"] == e.as_str())
    );
    let v = f.cmd("claim", &[("id", &e)]).unwrap();
    assert_eq!(v["node"]["effective_status"], "in_progress");
    f.update(&e, &[], Some("blocked")).unwrap();
    f.update(&e, &[], Some("in_progress")).unwrap();
    f.refused(&e, "no sealed hook set");
}

#[test]
fn pending_failed_and_satisfied_hooks_across_every_close_route() {
    let mut f = Fx::new();
    let e = f.create("Epic", "epic", None);
    f.enable(&e);
    f.seal(&e, &["review"]).unwrap();
    assert_eq!(hook_status(&f.show(&e), "review"), "missing");
    f.refused(&e, "hook `review` is missing");

    let r1 = f.invoke(&e, "review", "p");
    assert_eq!(hook_status(&f.show(&e), "review"), "pending");
    f.refused(&e, "hook `review` is pending");

    f.run(&[("op", "cancel"), ("target", &r1)]).unwrap();
    assert_eq!(hook_status(&f.show(&e), "review"), "failed");
    f.refused(&e, "hook `review` is failed");

    // A failed hook is retried within its plan (ADR 0016), never by
    // minting another plan.
    let e2 = f
        .run(&[
            ("op", "invoke"),
            ("target", "rv#round"),
            ("owner", &e),
            ("owner-namespace", "work"),
            ("hook", "review"),
            ("plan", "p2"),
        ])
        .unwrap_err();
    assert!(e2.to_string().contains("plan_mismatch"), "{e2}");
    let v = f
        .run(&[
            ("op", "invoke"),
            ("target", "rv#round"),
            ("owner", &e),
            ("owner-namespace", "work"),
            ("hook", "review"),
            ("retry", "true"),
        ])
        .unwrap();
    assert_eq!(v["binding"]["attempt"], 2);
    let r2 = v["run"].as_str().unwrap().to_string();
    assert_eq!(
        hook_status(&f.show(&e), "review"),
        "pending",
        "the latest attempt decides"
    );
    f.review(&r2, "accept");
    let s = f.show(&e);
    assert_eq!(hook_status(&s, "review"), "satisfied");
    assert_eq!(s["closable"], true);
    let v = f.cmd("close", &[("id", &e)]).unwrap();
    assert_eq!(v["node"]["status"], "closed");
}

#[test]
fn required_children_must_be_closed() {
    let mut f = Fx::new();
    let e = f.create("Epic", "epic", None);
    let c = f.create("Child", "task", Some(&e));
    f.enable(&e);
    f.seal(&e, &[]).unwrap();
    f.refused(&e, &format!("child {c} is open"));
    f.cmd("close", &[("id", &c)]).unwrap();
    f.cmd("close", &[("id", &e)]).unwrap();
}

#[test]
fn an_authorized_reopen_invalidates_obsolete_success() {
    let mut f = Fx::new();
    let e = f.create("Epic", "epic", None);
    f.enable(&e);
    f.seal(&e, &["review"]).unwrap();
    let r1 = f.invoke(&e, "review", "p");
    f.review(&r1, "accept");
    f.cmd("close", &[("id", &e)]).unwrap();

    let v = f
        .node(NodeCommand::Reopen(ReopenArgs {
            id: e.clone(),
            by: None,
        }))
        .unwrap();
    assert_eq!(v["node"]["props"]["hook_generation"], 2);
    let s = f.show(&e);
    assert_eq!(s["generation"], 2);
    assert_eq!(s["sealed"], false, "a new generation needs a new seal");
    f.refused(&e, "no sealed hook set for generation 2");
    f.seal(&e, &["review"]).unwrap();
    let s = f.show(&e);
    assert_eq!(hook_status(&s, "review"), "stale");
    // The earlier success stays readable as history.
    let runs = s["hooks"][0]["runs"].as_array().unwrap();
    assert_eq!(runs[0]["run"], r1.as_str());
    assert_eq!(runs[0]["outcome"], "succeeded");
    assert_eq!(runs[0]["satisfies"], false);
    f.refused(&e, "hook `review` is stale");

    let r2 = f.invoke(&e, "review", "p");
    assert_ne!(r1, r2, "generation 2 is a new invocation key");
    f.review(&r2, "accept");
    f.cmd("close", &[("id", &e)]).unwrap();
}

#[test]
fn a_legacy_success_without_a_recorded_outcome_does_not_satisfy() {
    let mut f = Fx::new();
    let e = f.create("Epic", "epic", None);
    f.enable(&e);
    f.seal(&e, &["review"]).unwrap();
    let r = f.invoke(&e, "review", "p");
    f.review(&r, "accept");
    // Strip the outcome record as a run written before ADR 0017 would be.
    f.cx.raw = true;
    f.cx.locator.namespace = Some("reviews".into());
    for k in ["outcome", "outcome_reason", "end", "outputs"] {
        f.update(&r, &[&format!("{k}=null")], None).unwrap();
    }
    f.cx.raw = false;
    f.cx.locator.namespace = Some("work".into());
    let s = f.show(&e);
    assert_eq!(s["hooks"][0]["runs"][0]["recorded"], false);
    assert_eq!(s["hooks"][0]["runs"][0]["outcome"], "succeeded");
    assert_ne!(hook_status(&s, "review"), "satisfied");
    f.refused(&e, "hook `review`");
}

#[test]
fn a_repeat_hook_needs_an_accepted_round() {
    let mut f = Fx::new();
    let e = f.create("Epic", "epic", None);
    f.enable(&e);
    f.seal(&e, &["review"]).unwrap();
    let rep = |f: &mut Fx, subject: &str| {
        f.run(&[
            ("op", "repeat"),
            ("target", "rv#round"),
            ("owner", &e),
            ("owner-namespace", "work"),
            ("hook", "review"),
            ("plan", "p"),
            ("subject", subject),
            ("max-rounds", "2"),
        ])
        .unwrap()
    };
    let r1 = rep(&mut f, "v1")["current"].as_str().unwrap().to_string();
    // A revise round succeeded as a run, but it does not satisfy the hook.
    f.review(&r1, "revise");
    f.refused(&e, "hook `review`");
    let r2 = rep(&mut f, "v2")["current"].as_str().unwrap().to_string();
    f.review(&r2, "accept");
    f.refused(&e, "hook `review`");
    assert_eq!(rep(&mut f, "v2")["status"], "accepted");
    f.cmd("close", &[("id", &e)]).unwrap();
}

#[test]
fn guard_state_is_protected_and_seals_are_immutable() {
    let mut f = Fx::new();
    let e = f.create("Epic", "epic", None);
    f.enable(&e);
    let before = f.iotas();
    for set in [
        "completion_guard=false",
        "hook_generation=0",
        "hook_seals=[]",
    ] {
        let err = f.update(&e, &[set], None).unwrap_err();
        assert_eq!(err.code(), "appspec_violation", "{set}: {err}");
        assert!(err.to_string().contains("guard_state_protected"), "{err}");
    }
    assert_eq!(f.iotas(), before);
    let e2 = f
        .guard(GuardCommand::Seal(pim_app::closeguard::SealArgs {
            id: e.clone(),
            hooks: vec![],
            none: false,
            plan: Some("p".into()),
            by: None,
        }))
        .unwrap_err();
    assert_eq!(e2.code(), "invalid_args", "--none is explicit");
    f.seal(&e, &["review", "lint"]).unwrap();
    let again = f.seal(&e, &["lint", "review"]).unwrap();
    assert_eq!(
        again["hooks_sealed"],
        json!(["lint", "review"]),
        "idempotent"
    );
    let err = f.seal(&e, &["review"]).unwrap_err();
    assert_eq!(err.code(), "conflict");
    assert!(err.to_string().contains("already_sealed"));
    // Raw writes are outside the validated guarantees.
    f.cx.raw = true;
    f.node(NodeCommand::Close(CloseArgs {
        id: e.clone(),
        reason: None,
        by: None,
    }))
    .unwrap();
}

#[test]
fn unguarded_issues_close_as_before() {
    let mut f = Fx::new();
    let e = f.create("Epic", "epic", None);
    let c = f.create("Child", "task", Some(&e));
    f.cmd("close", &[("id", &e)]).unwrap();
    f.update(&c, &[], Some("closed")).unwrap();
}

/// The hook generation keys invocations (ADR 0016), so validated writes
/// refuse `hook_generation` and `hook_seals` on every issue-app task and
/// epic, guarded or not; raw writes stay outside the guarantee.
#[test]
fn hook_generation_is_protected_on_unguarded_issues() {
    let mut f = Fx::new();
    let t = f.create("Task", "task", None);
    let before = f.iotas();
    for set in ["hook_generation=5", "hook_seals=[]"] {
        let err = f.update(&t, &[set], None).unwrap_err();
        assert_eq!(err.code(), "appspec_violation", "{set}: {err}");
        assert!(err.to_string().contains("guard_state_protected"), "{err}");
    }
    assert_eq!(f.iotas(), before);
    let err = f
        .run(&[
            ("op", "invoke"),
            ("target", "rv#round"),
            ("owner", &t),
            ("owner-namespace", "work"),
            ("hook", "review"),
            ("plan", "p"),
            ("generation", "5"),
        ])
        .unwrap_err();
    assert!(err.to_string().contains("stale_generation"), "{err}");
    f.cx.raw = true;
    f.update(&t, &["hook_generation=5"], None).unwrap();
}

/// Every validated reopen route bumps the generation, including the prop
/// route `node update --set status=open` after `--set status=closed`.
#[test]
fn every_reopen_route_bumps_the_generation() {
    let mut f = Fx::new();
    type Route = fn(&mut Fx, &str) -> pim_core::Result<Value>;
    let routes: [(Route, Route); 4] = [
        (
            |f, id| f.cmd("close", &[("id", id)]),
            |f, id| f.cmd("reopen", &[("id", id)]),
        ),
        (
            |f, id| {
                f.node(NodeCommand::Close(CloseArgs {
                    id: id.into(),
                    reason: None,
                    by: None,
                }))
            },
            |f, id| {
                f.node(NodeCommand::Reopen(ReopenArgs {
                    id: id.into(),
                    by: None,
                }))
            },
        ),
        (
            |f, id| f.update(id, &[], Some("closed")),
            |f, id| f.update(id, &[], Some("open")),
        ),
        (
            |f, id| f.update(id, &["status=\"closed\""], None),
            |f, id| f.update(id, &["status=\"open\""], None),
        ),
    ];
    for (i, (close, reopen)) in routes.into_iter().enumerate() {
        let e = f.create("Epic", "epic", None);
        f.enable(&e);
        f.seal(&e, &[]).unwrap();
        close(&mut f, &e).unwrap();
        assert_eq!(f.show(&e)["generation"], 1, "route {i}");
        reopen(&mut f, &e).unwrap();
        let s = f.show(&e);
        assert_eq!(s["generation"], 2, "route {i}: {s}");
        assert_eq!(s["status"], "open", "route {i}");
        assert_eq!(s["sealed"], false, "route {i}");
        f.refused(&e, "no sealed hook set for generation 2");
    }
}

/// `completion_guard` is refused by validated writes on anything but an
/// issue-app task or epic, and ignored there by the close check.
#[test]
fn the_guard_prop_only_applies_to_tasks_and_epics() {
    let mut f = Fx::new();
    let g = f
        .node(NodeCommand::Create(pim_app::node::CreateArgs {
            kind: "gate".into(),
            props: vec![],
            prop_strs: vec!["title=Gate".into()],
            labels: vec![],
            by: None,
        }))
        .unwrap()["node"]["id"]
        .as_str()
        .unwrap()
        .to_string();
    let err = f.update(&g, &["completion_guard=true"], None).unwrap_err();
    assert!(err.to_string().contains("guard_state_protected"), "{err}");
    f.cx.raw = true;
    f.update(&g, &["completion_guard=true"], None).unwrap();
    f.cx.raw = false;
    assert_eq!(f.show(&g)["guarded"], false);
    f.node(NodeCommand::Close(CloseArgs {
        id: g,
        reason: None,
        by: None,
    }))
    .unwrap();
}

#[test]
fn doc_close_and_doc_set_are_guarded_on_instances() {
    use pim_app::document::{AppCatalog, InstantiateOptions, SetRequest, instantiate};
    let src = std::fs::read(
        std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../pim-document/tests/fixtures/valid/issue-plan.edn"),
    )
    .unwrap();
    let mut i = instantiate(
        &src[..],
        &AppCatalog::embedded(),
        &InstantiateOptions::new("lead").with_replica("r-doc"),
    )
    .unwrap();
    let alias = i
        .ready_aliases()
        .unwrap()
        .into_iter()
        .next()
        .expect("a ready node");
    i.set(
        &alias,
        &SetRequest {
            sets: vec![("completion_guard".into(), json!(true))],
            ..Default::default()
        },
        None,
    )
    .unwrap();
    let e = i.close(&alias, None, None).unwrap_err();
    assert_eq!(e.code(), "conflict", "{e}");
    assert!(e.to_string().contains("close_guarded"), "{e}");
    let e = i
        .set(
            &alias,
            &SetRequest {
                sets: vec![("status".into(), json!("closed"))],
                ..Default::default()
            },
            None,
        )
        .unwrap_err();
    assert!(e.to_string().contains("close_guarded"), "{e}");
    let e = i
        .set(
            &alias,
            &SetRequest {
                sets: vec![("completion_guard".into(), json!(false))],
                ..Default::default()
            },
            None,
        )
        .unwrap_err();
    assert!(e.to_string().contains("guard_state_protected"), "{e}");
    // An unguarded node of the same instance closes as before.
    let other = i
        .ready_aliases()
        .unwrap()
        .into_iter()
        .find(|a| *a != alias)
        .expect("another ready node");
    i.close(&other, None, None).unwrap();
}
