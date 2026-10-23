//! Issue 5.2: bounded loops as a formula partial re-poured by a store
//! trigger, and poured gates that carry their `pim_core::gate` definition.
//!
//! The loop counter lives in the data, not in the trigger: each iteration
//! root records `formula_vars.iteration`, and the loop node records
//! `count`. A trigger reads both, so it is stateless and any replica folding
//! the same journal computes the same decision.

use pim_core::gate::{self, GateKind, GateSpec, Outcome};
use pim_core::{
    ActorId, Event, Journal, MemoryJournal, Mutation, Namespace, Node, NodeId, Op, Props,
    ReplicaId, Store, TriggerLimits,
};
use pim_formula::{Error, Formula, PourOptions, pour};
use serde_json::json;

const COUNT: u64 = 3;

/// The loop body: one unit of work and a human-gated review.
const BODY: &str = r#"
formula = "loop-body"

[vars.iteration]
required = true

[[steps]]
id = "work"
title = "Work, iteration {{iteration}}"

[[steps]]
id = "review"
title = "Review iteration {{iteration}}"
needs = ["work"]
[steps.gate]
type = "human"
approvers = ["operator"]
"#;

fn store() -> Store<MemoryJournal> {
    Store::new(MemoryJournal::new(), ReplicaId::new("r1"))
}

fn ns() -> Namespace {
    Namespace::default()
}

fn body() -> Formula {
    Formula::parse(BODY).expect("parse").formula
}

fn parent_of(store: &Store<MemoryJournal>, node: &NodeId) -> Option<NodeId> {
    store
        .get(node)?
        .edges_out
        .iter()
        .find(|e| e.ty == "parent-child")
        .map(|e| e.to)
}

fn iteration_of(node: &Node) -> Option<u64> {
    node.props
        .get("formula_vars")?
        .get("iteration")?
        .as_str()?
        .parse()
        .ok()
}

/// Create the loop node and pour iteration 1 under it.
fn start_loop(s: &mut Store<MemoryJournal>, f: &Formula) -> NodeId {
    let props = Props::from([
        ("title".into(), json!("bounded loop")),
        ("count".into(), json!(COUNT)),
    ]);
    let lp = s
        .apply(&ns(), vec![Mutation::create("epic", props)])
        .unwrap();
    let lp = lp.created[0];
    pour(s, &ns(), f, &iteration_opts(1, lp)).unwrap();
    lp
}

fn iteration_opts(i: u64, loop_node: NodeId) -> PourOptions {
    PourOptions {
        vars: [("iteration".to_string(), i.to_string())].into(),
        attach_to: Some(loop_node),
        by: Some(ActorId::new("loop-trigger")),
        ..PourOptions::default()
    }
}

/// If `root` is a loop-body iteration under a loop node whose `count` has
/// not been reached, pour the next iteration. Returns the new root.
fn maybe_repour(
    s: &mut Store<MemoryJournal>,
    f: &Formula,
    root: NodeId,
) -> pim_core::Result<Option<NodeId>> {
    let Some(r) = s.get(&root) else {
        return Ok(None);
    };
    if r.props.get("formula") != Some(&json!("loop-body")) {
        return Ok(None);
    }
    let Some(i) = iteration_of(r) else {
        return Ok(None);
    };
    let Some(lp) = parent_of(s, &root) else {
        return Ok(None);
    };
    let count = s
        .get(&lp)
        .and_then(|n| n.props.get("count"))
        .and_then(|v| v.as_u64())
        .unwrap_or(0);
    if i >= count {
        return Ok(None);
    }
    let poured = pour(s, &root_ns(s, &root), f, &iteration_opts(i + 1, lp))?;
    Ok(Some(poured.new_epic_id))
}

fn root_ns(s: &Store<MemoryJournal>, n: &NodeId) -> Namespace {
    s.get(n).map(|n| n.ns.clone()).unwrap_or_default()
}

fn iteration_roots(s: &Store<MemoryJournal>) -> Vec<(u64, NodeId)> {
    let mut v: Vec<_> = s
        .nodes(&ns())
        .filter(|n| n.kind == "epic" && n.props.get("formula") == Some(&json!("loop-body")))
        .map(|n| (iteration_of(n).unwrap(), n.id))
        .collect();
    v.sort();
    v
}

fn open_gates(s: &Store<MemoryJournal>) -> Vec<NodeId> {
    s.nodes(&ns())
        .filter(|n| gate::is_gate(n) && n.is_open())
        .map(|n| n.id)
        .collect()
}

/// Gate-driven loop: resolving an iteration's review gate fires
/// `on_gate_resolved`, which closes that iteration and re-pours the partial
/// until `count` is reached.
#[test]
fn loop_terminates_after_count_iterations_via_gate_trigger() {
    let mut s = store();
    let f = body();
    let tf = f.clone();
    s.on_gate_resolved(move |s, e: &Event| {
        let Some(root) = parent_of(s, &e.node) else {
            return Ok(());
        };
        if s.get(&root).is_some_and(|r| r.is_open()) {
            s.apply(
                &e.ns,
                vec![
                    Mutation::on(
                        root,
                        Op::Close {
                            reason: Some("iteration reviewed".into()),
                        },
                    )
                    .by("loop-trigger"),
                ],
            )?;
        }
        maybe_repour(s, &tf, root)?;
        Ok(())
    });
    let lp = start_loop(&mut s, &f);

    // Drive: an operator resolves whatever gate is open. The loop must stop
    // on its own; the bound here only guards the test against a regression.
    let mut resolutions = 0;
    for _ in 0..10 {
        let gates = open_gates(&s);
        let Some(&g) = gates.first() else { break };
        assert_eq!(gates.len(), 1, "exactly one iteration is live at a time");
        let r = gate::resolve(
            &mut s,
            &ns(),
            g,
            None,
            Outcome::Pass,
            ActorId::new("operator"),
            None,
        )
        .unwrap();
        assert!(r.closed_now);
        resolutions += 1;
    }

    // Terminated: exactly COUNT iterations, all closed, nothing pending.
    assert_eq!(resolutions, COUNT);
    assert!(open_gates(&s).is_empty());
    let roots = iteration_roots(&s);
    assert_eq!(
        roots.iter().map(|(i, _)| *i).collect::<Vec<_>>(),
        vec![1, 2, 3]
    );
    for (_, r) in &roots {
        assert!(!s.get(r).unwrap().is_open());
        assert_eq!(parent_of(&s, r), Some(lp));
    }
    assert!(s.trigger_failures().is_empty());

    // The journal records every iteration: one root create, one gate close
    // and one root close per iteration, and replaying it rebuilds the same
    // projection.
    let iotas = s.journal().replay(&ns()).unwrap();
    let creates_of_root = iotas
        .iter()
        .filter(|i| {
            matches!(&i.op, Op::Create { kind, props }
                if kind == "epic" && props.get("formula") == Some(&json!("loop-body")))
        })
        .count();
    assert_eq!(creates_of_root, COUNT as usize);
    let gate_closes = iotas
        .iter()
        .filter(|i| matches!(i.op, Op::Close { .. }))
        .filter(|i| s.get(&i.target).is_some_and(gate::is_gate))
        .count();
    assert_eq!(gate_closes, COUNT as usize);
    let root_closes = iotas
        .iter()
        .filter(|i| matches!(i.op, Op::Close { .. }))
        .filter(|i| roots.iter().any(|(_, r)| *r == i.target))
        .count();
    assert_eq!(root_closes, COUNT as usize);
    let live = s.projection().clone();
    s.rebuild().unwrap();
    assert_eq!(s.projection(), &live);
}

/// Fully trigger-driven loop: one external close starts it; the trigger
/// re-pours and closes the next iteration's work step itself (a nested
/// write). Dispatch is queued, not recursive, and the loop stops at `count`.
#[test]
fn loop_terminates_when_trigger_drives_every_iteration() {
    let mut s = store();
    let f = body();
    let tf = f.clone();
    s.on_close(move |s, e: &Event| {
        let is_work = s
            .get(&e.node)
            .is_some_and(|n| n.props.get("step_id") == Some(&json!("work")));
        if !is_work {
            return Ok(());
        }
        let Some(root) = parent_of(s, &e.node) else {
            return Ok(());
        };
        if let Some(next) = maybe_repour(s, &tf, root)? {
            let work = s
                .nodes(&e.ns)
                .find(|n| {
                    n.props.get("step_id") == Some(&json!("work"))
                        && parent_of(s, &n.id) == Some(next)
                })
                .map(|n| n.id)
                .expect("poured work step");
            s.apply(&e.ns, vec![Mutation::on(work, Op::Close { reason: None })])?;
        }
        Ok(())
    });
    start_loop(&mut s, &f);
    let first_work = s
        .nodes(&ns())
        .find(|n| n.props.get("step_id") == Some(&json!("work")))
        .unwrap()
        .id;
    s.apply(
        &ns(),
        vec![Mutation::on(first_work, Op::Close { reason: None })],
    )
    .unwrap();

    let roots = iteration_roots(&s);
    assert_eq!(
        roots.iter().map(|(i, _)| *i).collect::<Vec<_>>(),
        vec![1, 2, 3]
    );
    // Iteration 1's work closed by the caller (depth 0), 2 and 3 by the
    // trigger (depths 1, 2); the fourth close event is not produced.
    assert_eq!(s.triggers_dispatched(), 3);
    assert!(s.trigger_failures().is_empty());
    let open_work = s
        .nodes(&ns())
        .filter(|n| n.props.get("step_id") == Some(&json!("work")) && n.is_open())
        .count();
    assert_eq!(open_work, 0);
}

/// A loop whose trigger forgot its bound still terminates: the store's
/// depth guard drops the runaway event and records a failure.
#[test]
fn loop_terminates_even_without_a_count_via_depth_guard() {
    let mut s = store();
    s.set_trigger_limits(TriggerLimits {
        max_depth: 7,
        max_events: 1024,
    });
    let f = body();
    let tf = f.clone();
    s.on_close(move |s, e: &Event| {
        let Some(n) = s.get(&e.node) else {
            return Ok(());
        };
        if n.props.get("step_id") != Some(&json!("work")) {
            return Ok(());
        }
        let lp = parent_of(s, &e.node)
            .and_then(|r| parent_of(s, &r))
            .unwrap();
        // BUG on purpose: no count check.
        let next = pour(s, &e.ns, &tf, &iteration_opts(99, lp))?;
        let work = next.id_mapping["loop-body.work"];
        s.apply(&e.ns, vec![Mutation::on(work, Op::Close { reason: None })])?;
        Ok(())
    });
    start_loop(&mut s, &f);
    let first = s
        .nodes(&ns())
        .find(|n| n.props.get("step_id") == Some(&json!("work")))
        .unwrap()
        .id;
    s.apply(&ns(), vec![Mutation::on(first, Op::Close { reason: None })])
        .unwrap();
    // Depths 0..=7 handled (8 re-pours), the depth-8 event dropped.
    assert_eq!(s.triggers_dispatched(), 8);
    assert_eq!(iteration_roots(&s).len(), 1 + 8);
    let failures = s.take_trigger_failures();
    assert_eq!(failures.len(), 1);
    assert_eq!(failures[0].event.depth, 8);
}

/// Gates created by `pour` carry their definition, so the gate module (and
/// `pim gate resolve`) can resolve them.
#[test]
fn pour_gate_nodes_carry_gate_definition() {
    let mut s = store();
    let parent = start_dummy(&mut s);
    let r = pour(&mut s, &ns(), &body(), &iteration_opts(1, parent)).unwrap();
    let g = r.id_mapping["loop-body.gate-review"];
    let node = s.get(&g).unwrap();
    assert!(gate::is_gate(node));
    let spec = GateSpec::from_node(node).unwrap().unwrap();
    assert_eq!(spec.conditions.len(), 1);
    assert_eq!(spec.conditions[0].kind, GateKind::Human);
    assert_eq!(spec.conditions[0].approver.as_deref(), Some("operator"));
    assert!(!gate::gate_satisfied(node, gate::now_ms()));

    // Only the approver may resolve; that closes the gate.
    let err = gate::resolve(
        &mut s,
        &ns(),
        g,
        None,
        Outcome::Pass,
        ActorId::new("mallory"),
        None,
    );
    assert!(err.is_err());
    let rep = gate::resolve(
        &mut s,
        &ns(),
        g,
        None,
        Outcome::Pass,
        ActorId::new("operator"),
        None,
    )
    .unwrap();
    assert!(rep.closed_now);
    assert!(!s.get(&g).unwrap().is_open());
}

fn start_dummy(s: &mut Store<MemoryJournal>) -> NodeId {
    s.apply(&ns(), vec![Mutation::create("epic", Props::new())])
        .unwrap()
        .created[0]
}

#[test]
fn pour_gate_definition_for_each_kind() {
    let src = r#"
formula = "kinds"
[vars.cmd]
default = "true"
[[steps]]
id = "c"
title = "c"
[steps.gate]
type = "command"
await_id = "{{cmd}}"
[[steps]]
id = "t"
title = "t"
[steps.gate]
type = "timer"
timeout = "2h"
[[steps]]
id = "x"
title = "x"
[steps.gate]
type = "external"
await_id = "gh-run-1"
[[steps]]
id = "h"
title = "h"
[steps.gate]
type = "human"
[[steps]]
id = "a"
title = "a"
[steps.gate]
type = "auto"
"#;
    let f = Formula::parse(src).unwrap().formula;
    let mut s = store();
    let r = pour(&mut s, &ns(), &f, &PourOptions::default()).unwrap();
    let spec = |k: &str| GateSpec::from_node(s.get(&r.id_mapping[k]).unwrap()).unwrap();
    let c = spec("kinds.gate-c").unwrap();
    assert_eq!(c.conditions[0].kind, GateKind::Command);
    assert_eq!(c.conditions[0].command.as_deref(), Some("true"));
    let t = spec("kinds.gate-t").unwrap();
    assert_eq!(t.conditions[0].after_ms, Some(7_200_000));
    let x = spec("kinds.gate-x").unwrap();
    assert_eq!(x.conditions[0].await_id.as_deref(), Some("gh-run-1"));
    let h = spec("kinds.gate-h").unwrap();
    assert_eq!(h.conditions[0].kind, GateKind::Human);
    assert!(h.conditions[0].approver.is_none());
    // `auto` has no condition to record.
    assert!(spec("kinds.gate-a").is_none());

    // An unbuildable definition fails the whole pour (nothing written).
    let bad = Formula::parse(
        "formula = \"bad\"\n[[steps]]\nid = \"c\"\ntitle = \"c\"\n[steps.gate]\ntype = \"command\"\n",
    )
    .unwrap()
    .formula;
    let before = s.journal().replay(&ns()).unwrap().len();
    assert!(matches!(
        pour(&mut s, &ns(), &bad, &PourOptions::default()),
        Err(Error::Pour(_))
    ));
    assert_eq!(s.journal().replay(&ns()).unwrap().len(), before);
}
