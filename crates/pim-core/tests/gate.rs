//! Gate semantics: each `GateKind`, each `Composition`, and the rule that a
//! failing gate never auto-closes. Every test name contains `gate` (SC6b).

use std::cell::RefCell;
use std::collections::BTreeMap;

use pim_core::gate::{
    self, CommandOutcome, CommandRunner, Composition, Condition, GateKind, GateResult, GateSpec,
    Outcome, ShellRunner, gate_satisfied, gate_state, is_gate,
};
use pim_core::{
    ActorId, AppSpec, Error, MemoryJournal, Mutation, Namespace, NodeId, Props, ReplicaId, Store,
};
use serde_json::json;

fn ns() -> Namespace {
    Namespace::default()
}

fn store() -> Store<MemoryJournal> {
    Store::new(MemoryJournal::new(), ReplicaId::new("r1"))
}

fn actor(s: &str) -> ActorId {
    ActorId::new(s)
}

fn make_gate(s: &mut Store<MemoryJournal>, spec: GateSpec) -> NodeId {
    let m = gate::create_gate(&spec, Props::new()).unwrap();
    s.apply(&ns(), vec![m]).unwrap().created[0]
}

fn closed(s: &Store<MemoryJournal>, id: &NodeId) -> bool {
    !s.get(id).unwrap().is_open()
}

/// Runner returning a scripted exit code per command and counting runs.
#[derive(Default)]
struct FakeRunner {
    codes: RefCell<BTreeMap<String, Option<i32>>>,
    runs: RefCell<Vec<String>>,
}

impl FakeRunner {
    fn with(pairs: &[(&str, Option<i32>)]) -> Self {
        let r = FakeRunner::default();
        for (c, code) in pairs {
            r.codes.borrow_mut().insert((*c).to_string(), *code);
        }
        r
    }

    fn set(&self, cmd: &str, code: Option<i32>) {
        self.codes.borrow_mut().insert(cmd.to_string(), code);
    }
}

impl CommandRunner for FakeRunner {
    fn run(&self, command: &str) -> CommandOutcome {
        self.runs.borrow_mut().push(command.to_string());
        let code = self.codes.borrow().get(command).copied().flatten();
        CommandOutcome {
            exit_code: code,
            stdout: String::new(),
            stderr: if code == Some(0) {
                String::new()
            } else {
                format!("{command} failed")
            },
        }
    }
}

// ---- human ---------------------------------------------------------------

#[test]
fn gate_human_pass_closes_and_records_resolver() {
    let mut s = store();
    let g = make_gate(&mut s, GateSpec::single(Condition::human("ok")));
    assert!(is_gate(s.get(&g).unwrap()));
    assert!(!gate_satisfied(s.get(&g).unwrap(), gate::now_ms()));

    let rep = gate::resolve(&mut s, &ns(), g, None, Outcome::Pass, actor("alice"), None).unwrap();
    assert!(rep.closed_now);
    assert!(rep.state.satisfied);
    assert!(closed(&s, &g));
    let node = s.get(&g).unwrap();
    assert_eq!(node.gate_resolved_by, vec![actor("alice")]);
    assert!(gate_satisfied(node, gate::now_ms()));
    let r = GateResult::from_node(node, "ok").unwrap();
    assert_eq!(r.outcome, Outcome::Pass);
    assert_eq!(r.by, Some(actor("alice")));
}

#[test]
fn gate_human_rejection_stays_open() {
    let mut s = store();
    let g = make_gate(&mut s, GateSpec::single(Condition::human("ok")));
    let rep = gate::resolve(
        &mut s,
        &ns(),
        g,
        Some("ok"),
        Outcome::Fail,
        actor("bob"),
        Some("not yet".into()),
    )
    .unwrap();
    assert!(!rep.closed_now);
    assert!(!rep.state.satisfied);
    assert!(!closed(&s, &g));
    let r = GateResult::from_node(s.get(&g).unwrap(), "ok").unwrap();
    assert_eq!(r.outcome, Outcome::Fail);
    assert_eq!(r.detail.as_deref(), Some("not yet"));
    // A later approval still resolves it.
    let rep = gate::resolve(&mut s, &ns(), g, None, Outcome::Pass, actor("bob"), None).unwrap();
    assert!(rep.closed_now);
}

#[test]
fn gate_human_approver_is_enforced() {
    let mut s = store();
    let g = make_gate(&mut s, GateSpec::single(Condition::approver("alice")));
    let err = gate::resolve(
        &mut s,
        &ns(),
        g,
        Some("alice"),
        Outcome::Pass,
        actor("mallory"),
        None,
    )
    .unwrap_err();
    assert_eq!(err.code(), "invalid_args");
    let err = gate::resolve(
        &mut s,
        &ns(),
        g,
        None,
        Outcome::Pass,
        actor("mallory"),
        None,
    )
    .unwrap_err();
    assert_eq!(err.code(), "invalid_args");
    assert!(!closed(&s, &g));
    gate::resolve(&mut s, &ns(), g, None, Outcome::Pass, actor("alice"), None).unwrap();
    assert!(closed(&s, &g));
}

// ---- command -------------------------------------------------------------

#[test]
fn gate_command_exit_zero_closes() {
    let mut s = store();
    let g = make_gate(
        &mut s,
        GateSpec::single(Condition::command("build", "make")),
    );
    let runner = FakeRunner::with(&[("make", Some(0))]);
    let rep = gate::run_commands(&mut s, &ns(), g, None, &runner, actor("ci")).unwrap();
    assert!(rep.closed_now);
    assert_eq!(rep.recorded.len(), 1);
    assert_eq!(rep.recorded[0].1.exit_code, Some(0));
    assert!(closed(&s, &g));
}

#[test]
fn gate_failing_command_never_auto_closes() {
    let mut s = store();
    let g = make_gate(
        &mut s,
        GateSpec::single(Condition::command("build", "make")),
    );
    let runner = FakeRunner::with(&[("make", Some(2))]);
    for _ in 0..3 {
        let rep = gate::run_commands(&mut s, &ns(), g, None, &runner, actor("ci")).unwrap();
        assert!(!rep.closed_now);
        assert!(!rep.state.satisfied);
        assert_eq!(rep.recorded[0].1.outcome, Outcome::Fail);
        assert_eq!(rep.recorded[0].1.exit_code, Some(2));
        assert!(!closed(&s, &g), "a failing command gate must stay open");
    }
    // Killed / unspawnable (no exit code) is also a failure.
    runner.set("make", None);
    let rep = gate::run_commands(&mut s, &ns(), g, None, &runner, actor("ci")).unwrap();
    assert!(!rep.closed_now);
    assert!(!closed(&s, &g));
    // The failure survives a cold rebuild and the gate is still unsatisfied.
    s.rebuild().unwrap();
    assert!(!gate_satisfied(s.get(&g).unwrap(), gate::now_ms()));
    // Once the command passes, the gate closes.
    runner.set("make", Some(0));
    let rep = gate::run_commands(&mut s, &ns(), g, None, &runner, actor("ci")).unwrap();
    assert!(rep.closed_now);
    assert_eq!(runner.runs.borrow().len(), 5);
}

#[test]
fn gate_command_cannot_be_resolved_by_hand() {
    let mut s = store();
    let g = make_gate(
        &mut s,
        GateSpec::single(Condition::command("build", "make")),
    );
    let err = gate::resolve(
        &mut s,
        &ns(),
        g,
        Some("build"),
        Outcome::Pass,
        actor("me"),
        None,
    )
    .unwrap_err();
    assert_eq!(err.code(), "invalid_args");
    assert!(!closed(&s, &g));
}

#[cfg(unix)]
#[test]
fn gate_shell_runner_judges_by_exit_code() {
    let runner = ShellRunner {
        cwd: Some(std::env::temp_dir()),
    };
    assert!(runner.run("exit 0").passed());
    let out = runner.run("echo boom >&2; exit 3");
    assert!(!out.passed());
    assert_eq!(out.exit_code, Some(3));
    assert!(out.stderr.contains("boom"));

    let mut s = store();
    let g = make_gate(
        &mut s,
        GateSpec::single(Condition::command("fail", "echo nope >&2; exit 1")),
    );
    let rep = gate::run_commands(&mut s, &ns(), g, None, &runner, actor("ci")).unwrap();
    assert!(!rep.closed_now);
    assert_eq!(rep.recorded[0].1.detail.as_deref(), Some("nope"));
    assert!(!closed(&s, &g));

    let g = make_gate(&mut s, GateSpec::single(Condition::command("ok", "true")));
    let rep = gate::run_commands(&mut s, &ns(), g, None, &runner, actor("ci")).unwrap();
    assert!(rep.closed_now);
}

// ---- timer ---------------------------------------------------------------

#[test]
fn gate_timer_until_and_after() {
    let mut s = store();
    let past = make_gate(&mut s, GateSpec::single(Condition::timer_until("t", 1)));
    let future = make_gate(
        &mut s,
        GateSpec::single(Condition::timer_until("t", i64::MAX)),
    );
    let rel = make_gate(
        &mut s,
        GateSpec::single(Condition::timer_after("t", 60_000)),
    );
    let now = gate::now_ms();
    assert!(gate_satisfied(s.get(&past).unwrap(), now));
    assert!(!gate_satisfied(s.get(&future).unwrap(), now));
    let created = s.get(&rel).unwrap().created_at;
    assert!(!gate_satisfied(s.get(&rel).unwrap(), created + 59_999));
    assert!(gate_satisfied(s.get(&rel).unwrap(), created + 60_000));
    let st = gate_state(s.get(&rel).unwrap(), now).unwrap();
    assert_eq!(st.conditions[0].deadline_ms, Some(created + 60_000));

    // Timers cannot be resolved by hand; `check` closes once elapsed.
    let err = gate::resolve(
        &mut s,
        &ns(),
        future,
        Some("t"),
        Outcome::Pass,
        actor("me"),
        None,
    )
    .unwrap_err();
    assert_eq!(err.code(), "invalid_args");
    let rep = gate::check(&mut s, &ns(), future, actor("me"), now).unwrap();
    assert!(!rep.closed_now);
    let rep = gate::check(&mut s, &ns(), rel, actor("me"), created + 60_000).unwrap();
    assert!(rep.closed_now);
    assert!(closed(&s, &rel));
}

// ---- external ------------------------------------------------------------

#[test]
fn gate_external_reports_pass_and_fail() {
    let mut s = store();
    let g = make_gate(
        &mut s,
        GateSpec::single(Condition::external("ci", "gh-run-42")),
    );
    let rep = gate::resolve(
        &mut s,
        &ns(),
        g,
        None,
        Outcome::Fail,
        actor("github"),
        Some("run failed".into()),
    )
    .unwrap();
    assert!(!rep.closed_now);
    assert!(!closed(&s, &g));
    // External passes don't add GateResolve (that is for human approvals).
    let rep = gate::resolve(&mut s, &ns(), g, None, Outcome::Pass, actor("github"), None).unwrap();
    assert!(rep.closed_now);
    assert!(s.get(&g).unwrap().gate_resolved_by.is_empty());
}

// ---- composition ---------------------------------------------------------

fn three_humans(comp: Composition) -> GateSpec {
    GateSpec::new(
        comp,
        vec![
            Condition::approver("a"),
            Condition::approver("b"),
            Condition::approver("c"),
        ],
    )
}

fn approve(s: &mut Store<MemoryJournal>, g: NodeId, who: &str) -> bool {
    gate::resolve(s, &ns(), g, None, Outcome::Pass, actor(who), None)
        .unwrap()
        .closed_now
}

#[test]
fn gate_composition_all() {
    let mut s = store();
    let g = make_gate(&mut s, three_humans(Composition::All));
    assert!(!approve(&mut s, g, "a"));
    assert!(!approve(&mut s, g, "b"));
    assert!(!closed(&s, &g));
    assert!(approve(&mut s, g, "c"));
    let st = gate_state(s.get(&g).unwrap(), gate::now_ms()).unwrap();
    assert_eq!((st.passed, st.required), (3, 3));
}

#[test]
fn gate_composition_any() {
    let mut s = store();
    let g = make_gate(&mut s, three_humans(Composition::Any));
    assert!(approve(&mut s, g, "b"));
    // Resolving a closed gate is a conflict.
    let err = gate::resolve(&mut s, &ns(), g, None, Outcome::Pass, actor("a"), None).unwrap_err();
    assert!(matches!(err, Error::Conflict(_)));
}

#[test]
fn gate_composition_n_of_m() {
    let mut s = store();
    let g = make_gate(&mut s, three_humans(Composition::NOfM { n: 2 }));
    assert!(!approve(&mut s, g, "a"));
    // A rejection from one approver doesn't close it, nor count.
    let rep = gate::resolve(&mut s, &ns(), g, None, Outcome::Fail, actor("b"), None).unwrap();
    assert!(!rep.closed_now);
    assert_eq!(rep.state.passed, 1);
    assert!(approve(&mut s, g, "c"));
    let st = gate_state(s.get(&g).unwrap(), gate::now_ms()).unwrap();
    assert_eq!((st.passed, st.required), (2, 2));
}

#[test]
fn gate_mixed_kinds_any_with_failing_command() {
    let mut s = store();
    let g = make_gate(
        &mut s,
        GateSpec::new(
            Composition::Any,
            vec![
                Condition::command("build", "make"),
                Condition::human("override"),
            ],
        ),
    );
    let runner = FakeRunner::with(&[("make", Some(1))]);
    let rep = gate::run_commands(&mut s, &ns(), g, None, &runner, actor("ci")).unwrap();
    assert!(!rep.closed_now);
    assert!(!closed(&s, &g));
    // Ambiguity resolution: only the human condition is reportable.
    assert!(approve(&mut s, g, "lead"));
}

#[test]
fn gate_mixed_kinds_all_requires_every_kind() {
    let mut s = store();
    let g = make_gate(
        &mut s,
        GateSpec::new(
            Composition::All,
            vec![
                Condition::command("build", "make"),
                Condition::external("ci", "run-1"),
                Condition::timer_until("t", 1),
                Condition::human("qa"),
            ],
        ),
    );
    let runner = FakeRunner::with(&[("make", Some(0))]);
    assert!(
        !gate::run_commands(&mut s, &ns(), g, None, &runner, actor("ci"))
            .unwrap()
            .closed_now
    );
    // Two reportable conditions open: must name one.
    let err = gate::resolve(&mut s, &ns(), g, None, Outcome::Pass, actor("x"), None).unwrap_err();
    assert_eq!(err.code(), "invalid_args");
    assert!(
        !gate::resolve(
            &mut s,
            &ns(),
            g,
            Some("ci"),
            Outcome::Pass,
            actor("x"),
            None
        )
        .unwrap()
        .closed_now
    );
    assert!(approve(&mut s, g, "qa-person"));
    // Already-passing commands are not re-run.
    assert_eq!(runner.runs.borrow().len(), 1);
}

// ---- spec validation, readiness contract, app specs -----------------------

#[test]
fn gate_spec_validation() {
    let bad = [
        GateSpec::new(Composition::All, vec![]),
        GateSpec::single(Condition {
            command: None,
            ..Condition::command("c", "x")
        }),
        GateSpec::single(Condition {
            until_ms: None,
            ..Condition::timer_until("t", 1)
        }),
        GateSpec::new(
            Composition::All,
            vec![Condition::human("x"), Condition::human("x")],
        ),
        GateSpec::new(Composition::NOfM { n: 0 }, vec![Condition::human("x")]),
        GateSpec::new(Composition::NOfM { n: 2 }, vec![Condition::human("x")]),
    ];
    for spec in bad {
        let err = gate::create_gate(&spec, Props::new()).unwrap_err();
        assert_eq!(err.code(), "invalid_args", "{spec:?}");
    }
    assert_eq!(GateKind::Human.to_string(), "human");
}

#[test]
fn gate_satisfied_readiness_contract() {
    let mut s = store();
    let task = s
        .apply(
            &ns(),
            vec![Mutation::create(
                "task",
                Props::from([("title".into(), json!("t"))]),
            )],
        )
        .unwrap()
        .created[0];
    let n = s.get(&task).unwrap();
    assert!(!is_gate(n));
    assert!(!gate_satisfied(n, gate::now_ms()));
    assert!(gate_state(n, 0).is_err());

    // Malformed spec: not satisfied, never panics.
    let bogus = s
        .apply(
            &ns(),
            vec![Mutation::create(
                "gate",
                Props::from([(gate::GATE_PROP.into(), json!({"nope": 1}))]),
            )],
        )
        .unwrap()
        .created[0];
    assert!(!gate_satisfied(s.get(&bogus).unwrap(), gate::now_ms()));

    // Gate blocking a task: unsatisfied until resolved.
    let g = make_gate(&mut s, GateSpec::single(Condition::human("ok")));
    s.apply(
        &ns(),
        vec![Mutation::edge_add(g, task, "blocks", Props::new())],
    )
    .unwrap();
    assert!(!gate_satisfied(s.get(&g).unwrap(), gate::now_ms()));
    gate::resolve(&mut s, &ns(), g, None, Outcome::Pass, actor("a"), None).unwrap();
    assert!(gate_satisfied(s.get(&g).unwrap(), gate::now_ms()));
}

#[test]
fn gate_under_appspec_without_closed_status_marks_resolved() {
    let spec = AppSpec::from_toml(
        r#"
[app]
name = "issue"
version = 1

[[kinds]]
name = "gate"
statuses = ["pending", "resolved"]
"#,
    )
    .unwrap();
    let mut s = store().with_appspec(spec);
    let g = make_gate(&mut s, GateSpec::single(Condition::human("ok")));
    assert_eq!(s.get(&g).unwrap().props["status"], json!("pending"));
    let rep = gate::resolve(&mut s, &ns(), g, None, Outcome::Fail, actor("a"), None).unwrap();
    assert!(!rep.closed_now);
    assert_eq!(s.get(&g).unwrap().props["status"], json!("pending"));
    let rep = gate::resolve(&mut s, &ns(), g, None, Outcome::Pass, actor("a"), None).unwrap();
    assert!(rep.closed_now);
    let n = s.get(&g).unwrap();
    assert!(n.is_open());
    assert_eq!(n.props["status"], json!("resolved"));
    assert!(rep.state.closed);
    assert!(gate_satisfied(n, gate::now_ms()));
}

#[test]
fn gate_spec_from_formula_parts() {
    let h = GateSpec::from_formula_parts("human", None, None, &["a".into(), "b".into()]).unwrap();
    assert_eq!(h.composition, Composition::Any);
    assert_eq!(h.conditions.len(), 2);
    let c = GateSpec::from_formula_parts("command", Some("make"), None, &[]).unwrap();
    assert_eq!(c.conditions[0].command.as_deref(), Some("make"));
    let t = GateSpec::from_formula_parts("timer", None, Some("2h"), &[]).unwrap();
    assert_eq!(t.conditions[0].after_ms, Some(7_200_000));
    let e = GateSpec::from_formula_parts("external", Some("run-1"), None, &[]).unwrap();
    assert_eq!(e.conditions[0].kind, GateKind::External);
    assert!(GateSpec::from_formula_parts("auto", None, None, &[]).is_err());
    assert!(GateSpec::from_formula_parts("command", None, None, &[]).is_err());
    assert_eq!(gate::parse_duration_ms("500ms").unwrap(), 500);
    assert_eq!(gate::parse_duration_ms("30").unwrap(), 30_000);
    assert!(gate::parse_duration_ms("3w").is_err());
}

#[test]
fn gate_unknown_node_and_condition() {
    let mut s = store();
    let err = gate::resolve(
        &mut s,
        &ns(),
        NodeId::from_bytes([9; 32]),
        None,
        Outcome::Pass,
        actor("a"),
        None,
    )
    .unwrap_err();
    assert_eq!(err.code(), "not_found");
    let g = make_gate(&mut s, GateSpec::single(Condition::human("ok")));
    let err = gate::resolve(
        &mut s,
        &ns(),
        g,
        Some("nope"),
        Outcome::Pass,
        actor("a"),
        None,
    )
    .unwrap_err();
    assert_eq!(err.code(), "not_found");
}
