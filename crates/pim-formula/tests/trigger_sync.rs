//! Issue 5.3 evidence: triggers vs replica exchange.
//!
//! Two replicas exchange original iotas through a shared remote log and
//! both register the same loop trigger. A close that arrives by exchange +
//! `Store::rebuild` does not fire the receiving replica's trigger, so a
//! sequential close re-pours exactly once. Two replicas closing the same
//! gate *concurrently* (before exchanging) each fire locally, and the
//! merged journal holds a duplicate iteration: the hazard ADR 0009 records.
//!
//! The exchange is backend-independent: each replica's journal is an
//! in-memory journal whose log the test can extend with the other
//! replica's iotas (union, no duplicates), standing in for any transport.

use std::sync::{Arc, Mutex};

use pim_core::gate::{self, Outcome};
use pim_core::{
    ActorId, Event, Iota, Journal, MemoryJournal, Mutation, Namespace, NodeId, Props, ReplicaId,
    Result, Store,
};
use pim_formula::{Formula, PourOptions, pour};
use serde_json::json;

/// A replica journal whose log is shared with the test's exchange.
#[derive(Clone, Default)]
struct Replica(Arc<Mutex<MemoryJournal>>);

impl Journal for Replica {
    fn append(&mut self, ns: &Namespace, iotas: &[Iota]) -> Result<()> {
        self.0.lock().unwrap().append(ns, iotas)
    }

    fn replay(&self, ns: &Namespace) -> Result<Vec<Iota>> {
        self.0.lock().unwrap().replay(ns)
    }

    fn namespaces(&self) -> Result<Vec<Namespace>> {
        self.0.lock().unwrap().namespaces()
    }
}

/// The shared remote: the union of every iota pushed to it.
type Remote = Replica;

const BODY: &str = r#"
formula = "loop-body"
[vars.iteration]
required = true
[[steps]]
id = "review"
title = "Review iteration {{iteration}}"
[steps.gate]
type = "human"
"#;

const COUNT: u64 = 3;

fn ns() -> Namespace {
    Namespace::new("loops")
}

fn parent_of<J: Journal>(s: &Store<J>, n: &NodeId) -> Option<NodeId> {
    s.get(n)?
        .edges_out
        .iter()
        .find(|e| e.ty == "parent-child")
        .map(|e| e.to)
}

fn opts(i: u64, lp: NodeId) -> PourOptions {
    PourOptions {
        vars: [("iteration".to_string(), i.to_string())].into(),
        attach_to: Some(lp),
        ..PourOptions::default()
    }
}

/// The loop trigger: on a gate resolution, pour the next iteration under
/// the loop node until `count`.
fn install(s: &mut Store<Replica>, f: Formula) {
    s.on_gate_resolved(move |s, e: &Event| {
        let Some(root) = parent_of(s, &e.node) else {
            return Ok(());
        };
        let Some(lp) = parent_of(s, &root) else {
            return Ok(());
        };
        let i: u64 = s.get(&root).unwrap().props["formula_vars"]["iteration"]
            .as_str()
            .unwrap()
            .parse()
            .unwrap();
        let count = s.get(&lp).unwrap().props["count"].as_u64().unwrap();
        if i < count {
            pour(s, &e.ns, &f, &opts(i + 1, lp))?;
        }
        Ok(())
    });
}

/// Append to `to` every iota of `from` it does not hold yet.
fn copy_missing(from: &Replica, to: &mut Replica) {
    for ns in from.namespaces().unwrap() {
        let have = to.replay(&ns).unwrap();
        let missing: Vec<Iota> = from
            .replay(&ns)
            .unwrap()
            .into_iter()
            .filter(|i| !have.contains(i))
            .collect();
        to.append(&ns, &missing).unwrap();
    }
}

/// Push local iotas to the remote, pull the remote's into the local log,
/// then rebuild the projection (no trigger dispatch on replay).
fn sync(s: &mut Store<Replica>, remote: &Remote) {
    let mut local = s.journal().clone();
    copy_missing(&local, &mut remote.clone());
    copy_missing(remote, &mut local);
    s.rebuild().unwrap();
}

fn iterations<J: Journal>(s: &Store<J>) -> Vec<String> {
    let mut v: Vec<String> = s
        .nodes(&ns())
        .filter(|n| n.props.get("formula") == Some(&json!("loop-body")) && n.kind == "epic")
        .map(|n| {
            n.props["formula_vars"]["iteration"]
                .as_str()
                .unwrap()
                .to_string()
        })
        .collect();
    v.sort();
    v
}

fn open_gate<J: Journal>(s: &Store<J>) -> NodeId {
    s.nodes(&ns())
        .find(|n| gate::is_gate(n) && n.is_open())
        .expect("an open gate")
        .id
}

fn resolve(s: &mut Store<Replica>, g: NodeId) {
    gate::resolve(s, &ns(), g, None, Outcome::Pass, ActorId::new("op"), None).unwrap();
}

/// Two replicas `a`, `b` synced through a shared remote, with iteration 1
/// poured on `a` and visible on both.
fn setup() -> (Store<Replica>, Store<Replica>, Remote) {
    let remote = Remote::default();
    let f = Formula::parse(BODY).unwrap().formula;
    let mut a = Store::new(Replica::default(), ReplicaId::new("a"));
    let mut b = Store::new(Replica::default(), ReplicaId::new("b"));
    install(&mut a, f.clone());
    install(&mut b, f.clone());
    let lp = a
        .apply(
            &ns(),
            vec![Mutation::create(
                "epic",
                Props::from([("count".into(), json!(COUNT))]),
            )],
        )
        .unwrap()
        .created[0];
    pour(&mut a, &ns(), &f, &opts(1, lp)).unwrap();
    sync(&mut a, &remote);
    sync(&mut b, &remote);
    assert_eq!(iterations(&b), ["1"]);
    (a, b, remote)
}

#[test]
fn trigger_does_not_fire_on_remote_close_arriving_via_exchange() {
    let (mut a, mut b, remote) = setup();

    // a resolves iteration 1's gate: a's trigger pours iteration 2.
    let g = open_gate(&a);
    // Closing a gate is one Close and one GateResolved event.
    resolve(&mut a, g);
    assert_eq!(a.triggers_dispatched(), 2);
    sync(&mut a, &remote);

    // b receives the close by exchange + rebuild: its trigger does not fire,
    // so iteration 2 exists exactly once.
    sync(&mut b, &remote);
    assert_eq!(b.triggers_dispatched(), 0);
    assert!(!b.get(&g).unwrap().is_open());
    assert_eq!(iterations(&b), ["1", "2"]);

    // b continues the loop locally; a sees it without firing.
    let g2 = open_gate(&b);
    resolve(&mut b, g2);
    sync(&mut b, &remote);
    sync(&mut a, &remote);
    assert_eq!(a.triggers_dispatched(), 2);
    assert_eq!(b.triggers_dispatched(), 2);
    assert_eq!(iterations(&a), ["1", "2", "3"]);
    assert_eq!(a.projection(), b.projection());
}

#[test]
fn trigger_concurrent_close_on_two_replicas_duplicates_iteration() {
    let (mut a, mut b, remote) = setup();

    // Both replicas resolve the same gate before either syncs.
    let g = open_gate(&a);
    assert_eq!(open_gate(&b), g);
    resolve(&mut a, g);
    resolve(&mut b, g);
    sync(&mut a, &remote);
    sync(&mut b, &remote);
    sync(&mut a, &remote);

    // Each trigger fired once, locally; the merged journal has two
    // iteration-2 subgraphs (node ids include replica + lamport).
    assert_eq!(a.triggers_dispatched(), 2);
    assert_eq!(b.triggers_dispatched(), 2);
    assert_eq!(iterations(&a), ["1", "2", "2"]);
    assert_eq!(a.projection(), b.projection());
}
