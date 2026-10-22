//! Issue 5.3 evidence: triggers vs git-backend sync.
//!
//! Two clones share a bare tempfile remote and both register the same
//! loop trigger. A close that arrives through `GitJournal::sync` +
//! `Store::rebuild` does not fire the receiving clone's trigger, so a
//! sequential close re-pours exactly once. Two clones closing the same gate
//! *concurrently* (before syncing) each fire locally, and the merged journal
//! holds a duplicate iteration: the hazard ADR 0009 records.

use pim_core::gate::{self, Outcome};
use pim_core::{ActorId, Event, Journal, Mutation, Namespace, NodeId, Props, ReplicaId, Store};
use pim_formula::{Formula, PourOptions, pour};
use pim_git::GitJournal;
use serde_json::json;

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
fn install(s: &mut Store<GitJournal>, f: Formula) {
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

fn sync(s: &mut Store<GitJournal>, remote: &str) {
    let mut handle = GitJournal::open(s.journal().repo().git_dir()).unwrap();
    handle.sync(remote).unwrap();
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

fn resolve(s: &mut Store<GitJournal>, g: NodeId) {
    gate::resolve(s, &ns(), g, None, Outcome::Pass, ActorId::new("op"), None).unwrap();
}

/// Two clones `a`, `b` synced through a bare remote, with iteration 1
/// poured on `a` and visible on both.
fn setup(dir: &std::path::Path) -> (Store<GitJournal>, Store<GitJournal>, String) {
    let remote = dir.join("remote.git");
    GitJournal::init_bare(&remote).unwrap();
    let remote = remote.to_str().unwrap().to_string();
    let f = Formula::parse(BODY).unwrap().formula;
    let mut a = Store::new(
        GitJournal::init_bare(dir.join("a.git")).unwrap(),
        ReplicaId::new("a"),
    );
    let mut b = Store::new(
        GitJournal::init_bare(dir.join("b.git")).unwrap(),
        ReplicaId::new("b"),
    );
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
fn trigger_does_not_fire_on_remote_close_arriving_via_sync() {
    let dir = tempfile::tempdir().unwrap();
    let (mut a, mut b, remote) = setup(dir.path());

    // a resolves iteration 1's gate: a's trigger pours iteration 2.
    let g = open_gate(&a);
    // Closing a gate is one Close and one GateResolved event.
    resolve(&mut a, g);
    assert_eq!(a.triggers_dispatched(), 2);
    sync(&mut a, &remote);

    // b receives the close by sync + rebuild: its trigger does not fire,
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
fn trigger_concurrent_close_on_two_clones_duplicates_iteration() {
    let dir = tempfile::tempdir().unwrap();
    let (mut a, mut b, remote) = setup(dir.path());

    // Both clones resolve the same gate before either syncs.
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
