//! Triggers versus replica exchange, built from plain nodes and edges
//! (ported from the retired formula crate's `trigger_sync` tests).
//!
//! Author: James Dixson (`dixson3`). License: MIT.
//!
//! Two replicas exchange original iotas through a shared remote log and
//! both register the same loop trigger. A close that arrives by exchange +
//! `Store::rebuild` does not fire the receiving replica's trigger, so a
//! sequential close starts the next iteration exactly once.
//!
//! **Hazard: duplicate iterations under concurrent closes.** Triggers fire
//! only on the replica that applied the event, never on replay. Two replicas
//! closing the same gate *concurrently* (before exchanging) therefore each
//! fire locally, and the merged journal holds two iteration-2 subgraphs with
//! distinct node ids. The second test pins that current behaviour; a trigger
//! that must run once per event needs coordination outside the journal.
//!
//! The exchange is backend-independent: each replica's journal is an
//! in-memory journal whose log the test can extend with the other
//! replica's iotas (union, no duplicates), standing in for any transport.

use std::sync::{Arc, Mutex};

use pim_core::gate::{self, Condition, GateSpec, Outcome};
use pim_core::{
    ActorId, Event, Iota, Journal, MemoryJournal, Mutation, Namespace, NodeId, Props, ReplicaId,
    Result, Store,
};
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

const COUNT: u64 = 3;
const PARENT_CHILD: &str = "parent-child";

fn ns() -> Namespace {
    Namespace::new("loops")
}

fn parent_of<J: Journal>(s: &Store<J>, n: &NodeId) -> Option<NodeId> {
    s.get(n)?
        .edges_out
        .iter()
        .find(|e| e.ty == PARENT_CHILD)
        .map(|e| e.to)
}

/// Create iteration `i` under loop node `lp`: a root epic recording
/// `iteration` and a human review gate under it.
fn spawn_iteration<J: Journal>(s: &mut Store<J>, ns: &Namespace, i: u64, lp: NodeId) -> Result<()> {
    let root = s
        .apply(
            ns,
            vec![Mutation::create(
                "epic",
                Props::from([
                    ("loop".into(), json!("loop-body")),
                    ("iteration".into(), json!(i)),
                ]),
            )],
        )?
        .created[0];
    let g = s
        .apply(
            ns,
            vec![gate::create_gate(
                &GateSpec::single(Condition::human("review")),
                Props::from([("title".into(), json!(format!("Review iteration {i}")))]),
            )?],
        )?
        .created[0];
    s.apply(
        ns,
        vec![
            Mutation::edge_add(root, lp, PARENT_CHILD, Props::new()),
            Mutation::edge_add(g, root, PARENT_CHILD, Props::new()),
        ],
    )?;
    Ok(())
}

/// The loop trigger: on a gate resolution, create the next iteration under
/// the loop node until `count`.
fn install(s: &mut Store<Replica>) {
    s.on_gate_resolved(move |s, e: &Event| {
        let Some(root) = parent_of(s, &e.node) else {
            return Ok(());
        };
        let Some(lp) = parent_of(s, &root) else {
            return Ok(());
        };
        let i = s.get(&root).unwrap().props["iteration"].as_u64().unwrap();
        let count = s.get(&lp).unwrap().props["count"].as_u64().unwrap();
        if i < count {
            spawn_iteration(s, &e.ns, i + 1, lp)?;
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

fn iterations<J: Journal>(s: &Store<J>) -> Vec<u64> {
    let mut v: Vec<u64> = s
        .nodes(&ns())
        .filter(|n| n.kind == "epic" && n.props.get("loop") == Some(&json!("loop-body")))
        .map(|n| n.props["iteration"].as_u64().unwrap())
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
/// created on `a` and visible on both.
fn setup() -> (Store<Replica>, Store<Replica>, Remote) {
    let remote = Remote::default();
    let mut a = Store::new(Replica::default(), ReplicaId::new("a"));
    let mut b = Store::new(Replica::default(), ReplicaId::new("b"));
    install(&mut a);
    install(&mut b);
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
    spawn_iteration(&mut a, &ns(), 1, lp).unwrap();
    sync(&mut a, &remote);
    sync(&mut b, &remote);
    assert_eq!(iterations(&b), [1]);
    (a, b, remote)
}

#[test]
fn trigger_does_not_fire_on_remote_close_arriving_via_exchange() {
    let (mut a, mut b, remote) = setup();

    // a resolves iteration 1's gate: a's trigger creates iteration 2.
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
    assert_eq!(iterations(&b), [1, 2]);

    // b continues the loop locally; a sees it without firing.
    let g2 = open_gate(&b);
    resolve(&mut b, g2);
    sync(&mut b, &remote);
    sync(&mut a, &remote);
    assert_eq!(a.triggers_dispatched(), 2);
    assert_eq!(b.triggers_dispatched(), 2);
    assert_eq!(iterations(&a), [1, 2, 3]);
    assert_eq!(a.projection(), b.projection());
}

/// The duplicate-iteration hazard (module docs): this asserts the current
/// behaviour, not a desired one.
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
    assert_eq!(iterations(&a), [1, 2, 2]);
    assert_eq!(a.projection(), b.projection());
}
