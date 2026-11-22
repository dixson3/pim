//! Bounded loops driven by store triggers, built from plain nodes and
//! edges (ported from the retired formula crate's `trigger_loop` tests).
//!
//! Author: James Dixson (`dixson3`). License: MIT.
//!
//! The loop counter lives in the data, not in the trigger: each iteration
//! root records `iteration`, and the loop node records `count`. A trigger
//! reads both, so it is stateless and any replica folding the same journal
//! computes the same decision.

use pim_core::gate::{self, Condition, GateSpec, Outcome};
use pim_core::{
    ActorId, Event, Journal, MemoryJournal, Mutation, Namespace, Node, NodeId, Op, Props,
    ReplicaId, Store, TriggerLimits,
};
use serde_json::json;

const COUNT: u64 = 3;
const LOOP_BODY: &str = "loop-body";
const PARENT_CHILD: &str = "parent-child";

fn store() -> Store<MemoryJournal> {
    Store::new(MemoryJournal::new(), ReplicaId::new("r1"))
}

fn ns() -> Namespace {
    Namespace::default()
}

/// One iteration's subgraph: the work step a trigger may close.
struct Iteration {
    work: NodeId,
}

/// Create iteration `i` under loop node `lp`: a root epic (`loop`,
/// `iteration`), a `work` task and a human-gated `review` (approver
/// `operator`), both children of the root.
fn spawn_iteration(
    s: &mut Store<MemoryJournal>,
    ns: &Namespace,
    i: u64,
    lp: NodeId,
) -> pim_core::Result<Iteration> {
    let by = "loop-trigger";
    let root = s
        .apply(
            ns,
            vec![
                Mutation::create(
                    "epic",
                    Props::from([
                        ("title".into(), json!(format!("Iteration {i}"))),
                        ("loop".into(), json!(LOOP_BODY)),
                        ("iteration".into(), json!(i)),
                    ]),
                )
                .by(by),
            ],
        )?
        .created[0];
    let review = gate::create_gate(
        &GateSpec::single(Condition::approver("operator")),
        Props::from([
            ("title".into(), json!(format!("Review iteration {i}"))),
            ("step_id".into(), json!("review")),
        ]),
    )?
    .by(by);
    let created = s
        .apply(
            ns,
            vec![
                Mutation::create(
                    "task",
                    Props::from([
                        ("title".into(), json!(format!("Work, iteration {i}"))),
                        ("step_id".into(), json!("work")),
                    ]),
                )
                .by(by),
                review,
            ],
        )?
        .created;
    let (work, review) = (created[0], created[1]);
    s.apply(
        ns,
        vec![
            Mutation::edge_add(root, lp, PARENT_CHILD, Props::new()).by(by),
            Mutation::edge_add(work, root, PARENT_CHILD, Props::new()).by(by),
            Mutation::edge_add(review, root, PARENT_CHILD, Props::new()).by(by),
            Mutation::edge_add(work, review, "blocks", Props::new()).by(by),
        ],
    )?;
    Ok(Iteration { work })
}

fn parent_of(store: &Store<MemoryJournal>, node: &NodeId) -> Option<NodeId> {
    store
        .get(node)?
        .edges_out
        .iter()
        .find(|e| e.ty == PARENT_CHILD)
        .map(|e| e.to)
}

fn is_root(n: &Node) -> bool {
    n.kind == "epic" && n.props.get("loop") == Some(&json!(LOOP_BODY))
}

fn iteration_of(node: &Node) -> Option<u64> {
    node.props.get("iteration")?.as_u64()
}

/// Create the loop node and iteration 1 under it.
fn start_loop(s: &mut Store<MemoryJournal>) -> NodeId {
    let props = Props::from([
        ("title".into(), json!("bounded loop")),
        ("count".into(), json!(COUNT)),
    ]);
    let lp = s
        .apply(&ns(), vec![Mutation::create("epic", props)])
        .unwrap()
        .created[0];
    spawn_iteration(s, &ns(), 1, lp).unwrap();
    lp
}

/// If `root` is an iteration under a loop node whose `count` has not been
/// reached, create the next iteration. Returns it.
fn maybe_next(s: &mut Store<MemoryJournal>, root: NodeId) -> pim_core::Result<Option<Iteration>> {
    let Some(r) = s.get(&root).filter(|r| is_root(r)) else {
        return Ok(None);
    };
    let Some(i) = iteration_of(r) else {
        return Ok(None);
    };
    let ns = r.ns.clone();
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
    spawn_iteration(s, &ns, i + 1, lp).map(Some)
}

fn iteration_roots(s: &Store<MemoryJournal>) -> Vec<(u64, NodeId)> {
    let mut v: Vec<_> = s
        .nodes(&ns())
        .filter(|n| is_root(n))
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

fn work_of(s: &Store<MemoryJournal>) -> Vec<Node> {
    let ns = ns();
    s.nodes(&ns)
        .filter(|n| n.props.get("step_id") == Some(&json!("work")))
        .cloned()
        .collect()
}

/// Gate-driven loop: resolving an iteration's review gate fires
/// `on_gate_resolved`, which closes that iteration and creates the next
/// one until `count` is reached.
#[test]
fn loop_terminates_after_count_iterations_via_gate_trigger() {
    let mut s = store();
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
        maybe_next(s, root)?;
        Ok(())
    });
    let lp = start_loop(&mut s);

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
                if kind == "epic" && props.get("loop") == Some(&json!(LOOP_BODY)))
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
/// creates and closes the next iteration's work step itself (a nested
/// write). Dispatch is queued, not recursive, and the loop stops at `count`.
#[test]
fn loop_terminates_when_trigger_drives_every_iteration() {
    let mut s = store();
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
        if let Some(next) = maybe_next(s, root)? {
            s.apply(
                &e.ns,
                vec![Mutation::on(next.work, Op::Close { reason: None })],
            )?;
        }
        Ok(())
    });
    start_loop(&mut s);
    let first_work = work_of(&s)[0].id;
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
    assert_eq!(work_of(&s).iter().filter(|n| n.is_open()).count(), 0);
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
        let next = spawn_iteration(s, &e.ns, 99, lp)?;
        s.apply(
            &e.ns,
            vec![Mutation::on(next.work, Op::Close { reason: None })],
        )?;
        Ok(())
    });
    start_loop(&mut s);
    let first = work_of(&s)[0].id;
    s.apply(&ns(), vec![Mutation::on(first, Op::Close { reason: None })])
        .unwrap();
    // Depths 0..=7 handled (8 new iterations), the depth-8 event dropped.
    assert_eq!(s.triggers_dispatched(), 8);
    assert_eq!(iteration_roots(&s).len(), 1 + 8);
    let failures = s.take_trigger_failures();
    assert_eq!(failures.len(), 1);
    assert_eq!(failures[0].event.depth, 8);
}
