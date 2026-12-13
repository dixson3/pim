//! Readiness derived from an AppSpec (Issue 3.3), including parity with
//! `bd ready` on the issue app.

use std::collections::{BTreeMap, BTreeSet};

use pim_core::appspec::ReadinessRole;
use pim_core::appspec::readiness::{readiness, readiness_with};
use pim_core::{
    AppSpec, MemoryJournal, Mutation, Namespace, Node, NodeId, Op, Props, ReplicaId, Store,
};
use serde_json::json;

const ISSUE: &str = include_str!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../apps/compat/issue.toml"
));

fn ns() -> Namespace {
    Namespace::default()
}

/// A store plus a title -> id map, so assertions read like the bd session.
struct World {
    s: Store<MemoryJournal>,
    spec: AppSpec,
    ids: BTreeMap<String, NodeId>,
}

impl World {
    fn new(spec: AppSpec) -> Self {
        let s = Store::new(MemoryJournal::new(), ReplicaId::new("r1")).with_appspec(spec.clone());
        World {
            s,
            spec,
            ids: BTreeMap::new(),
        }
    }

    fn issue() -> Self {
        Self::new(AppSpec::from_toml(ISSUE).unwrap())
    }

    fn id(&self, title: &str) -> NodeId {
        self.ids[title]
    }

    fn create(&mut self, kind: &str, title: &str) -> NodeId {
        let p = Props::from([("title".to_string(), json!(title))]);
        let id = self
            .s
            .apply(&ns(), vec![Mutation::create(kind, p)])
            .unwrap()
            .created[0];
        self.ids.insert(title.to_string(), id);
        id
    }

    fn apply(&mut self, m: Vec<Mutation>) {
        self.s.apply(&ns(), m).unwrap();
    }

    /// `bd dep add <from> <to> -t <ty>`.
    fn dep(&mut self, from: &str, to: &str, ty: &str) {
        let m = Mutation::edge_add(self.id(from), self.id(to), ty, Props::new());
        self.apply(vec![m]);
    }

    fn status(&mut self, title: &str, status: &str) {
        let m = Mutation::on(
            self.id(title),
            Op::Set {
                field: "status".into(),
                value: json!(status),
            },
        );
        self.apply(vec![m]);
    }

    fn close(&mut self, title: &str) {
        self.apply(vec![Mutation::on(
            self.id(title),
            Op::Close { reason: None },
        )]);
    }

    fn titles(&self, ids: &[NodeId]) -> BTreeSet<String> {
        ids.iter()
            .map(|id| {
                self.s.get(id).unwrap().props["title"]
                    .as_str()
                    .unwrap()
                    .to_string()
            })
            .collect()
    }

    fn ready(&self) -> BTreeSet<String> {
        self.titles(
            &readiness(&self.spec, self.s.projection(), &ns())
                .unwrap()
                .ready_ids(),
        )
    }
}

fn set_of(items: &[&str]) -> BTreeSet<String> {
    items.iter().map(|s| s.to_string()).collect()
}

/// Mirrors a `bd` 1.3.1 session run against a scratch beads repo while
/// building this test (`bd create` / `bd dep add` / `bd update --status` /
/// `bd close`, then `bd ready --json`). The expected sets below are the
/// titles `bd ready` returned at each step.
#[test]
fn readiness_beads_parity_issue_app() {
    let mut w = World::issue();
    w.create("task", "A blocker");
    w.create("task", "B blocked by A");
    w.create("epic", "Epic");
    w.create("task", "child of epic");
    w.dep("child of epic", "Epic", "parent-child");
    w.create("epic", "P blocked parent");
    w.create("task", "child of blocked parent");
    w.dep(
        "child of blocked parent",
        "P blocked parent",
        "parent-child",
    );
    w.dep("P blocked parent", "A blocker", "blocks");
    w.dep("B blocked by A", "A blocker", "blocks");
    w.create("gate", "gate");
    w.create("task", "S waits gate");
    w.dep("S waits gate", "gate", "blocks");
    w.create("task", "in progress");
    w.status("in progress", "in_progress");
    w.create("task", "status blocked");
    w.status("status blocked", "blocked");
    w.create("task", "deferred");
    w.status("deferred", "deferred");
    w.create("task", "closed blocker");
    w.create("task", "Y blocked by closed");
    w.dep("Y blocked by closed", "closed blocker", "blocks");
    w.close("closed blocker");
    w.create("task", "related only");
    w.dep("related only", "A blocker", "related");
    w.create("task", "discovered");
    w.dep("discovered", "A blocker", "discovered-from");

    // bd ready, snapshot 1.
    let base = [
        "A blocker",
        "Epic",
        "Y blocked by closed",
        "child of epic",
        "discovered",
        "related only",
    ];
    assert_eq!(w.ready(), set_of(&base));

    // waits-for (all-children) on a spawner with two children.
    w.create("task", "spawner");
    w.create("task", "k1");
    w.create("task", "k2");
    w.dep("k1", "spawner", "parent-child");
    w.dep("k2", "spawner", "parent-child");
    w.create("task", "waiter all");
    w.dep("waiter all", "spawner", "waits-for");
    w.create("task", "waiter any");
    let mut snap2 = set_of(&base);
    snap2.extend(set_of(&["k1", "k2", "spawner", "waiter any"]));
    assert_eq!(w.ready(), snap2);

    w.close("k1");
    snap2.remove("k1");
    assert_eq!(w.ready(), snap2, "after k1");

    w.close("k2");
    snap2.remove("k2");
    snap2.insert("waiter all".into());
    assert_eq!(w.ready(), snap2, "after k2");

    w.close("gate");
    snap2.insert("S waits gate".into());
    assert_eq!(w.ready(), snap2, "after gate close");

    // Closing A unblocks B, P, and P's child (beads: blocked-parent
    // propagation lifts with the block).
    w.close("A blocker");
    snap2.remove("A blocker");
    snap2.extend(set_of(&[
        "B blocked by A",
        "P blocked parent",
        "child of blocked parent",
    ]));
    assert_eq!(w.ready(), snap2, "after A close");
}

#[test]
fn readiness_gate_resolve_unblocks_without_close() {
    let mut w = World::issue();
    let g = w.create("gate", "gate");
    w.create("task", "step");
    w.dep("step", "gate", "blocks");
    assert!(!w.ready().contains("step"));
    assert!(!w.ready().contains("gate"), "gates are never listed");
    w.apply(vec![Mutation::on(
        g,
        Op::GateResolve { by: "alice".into() },
    )]);
    assert!(w.ready().contains("step"));
    assert!(!w.ready().contains("gate"));
}

#[test]
fn readiness_custom_gate_predicate() {
    let mut w = World::issue();
    let g = w.create("gate", "gate");
    w.create("task", "step");
    w.dep("step", "gate", "blocks");
    // A richer gate state (e.g. pim_core::gate::gate_satisfied with a
    // clock) plugs in as a predicate: here, a prop flips it.
    let pred = |n: &Node| n.props.get("approved") == Some(&json!(true));
    let r = readiness_with(&w.spec, w.s.projection(), &ns(), &pred).unwrap();
    assert!(!r.is_ready(&w.id("step")));
    w.apply(vec![Mutation::on(
        g,
        Op::Set {
            field: "approved".into(),
            value: json!(true),
        },
    )]);
    let r = readiness_with(&w.spec, w.s.projection(), &ns(), &pred).unwrap();
    assert!(r.is_ready(&w.id("step")));
    // The custom predicate replaces the default: a GateResolve alone no
    // longer counts.
    let never = |_: &Node| false;
    w.apply(vec![Mutation::on(g, Op::GateResolve { by: "bob".into() })]);
    let r = readiness_with(&w.spec, w.s.projection(), &ns(), &never).unwrap();
    assert!(!r.is_ready(&w.id("step")));
}

/// The gate module's composition (here a timer) is the gate state readiness
/// consumes, evaluated at a caller-supplied time.
#[test]
fn readiness_uses_gate_module_state() {
    use pim_core::gate::{Condition, GateSpec, create_gate, gate_satisfied};
    let mut w = World::issue();
    let p = Props::from([("title".to_string(), json!("soak"))]);
    let m = create_gate(&GateSpec::single(Condition::timer_until("t", 1_000)), p).unwrap();
    let g = w.s.apply(&ns(), vec![m]).unwrap().created[0];
    w.ids.insert("soak".into(), g);
    w.create("task", "deploy");
    w.dep("deploy", "soak", "blocks");
    let at = |now: i64| {
        let pred = move |n: &Node| gate_satisfied(n, now);
        readiness_with(&w.spec, w.s.projection(), &ns(), &pred)
            .unwrap()
            .is_ready(&w.id("deploy"))
    };
    assert!(!at(999));
    assert!(at(1_000));
}

#[test]
fn readiness_parent_propagation_is_transitive_and_explained() {
    let mut w = World::issue();
    w.create("task", "blocker");
    w.create("epic", "root");
    w.create("epic", "mid");
    w.create("task", "leaf");
    w.dep("mid", "root", "parent-child");
    w.dep("leaf", "mid", "parent-child");
    assert_eq!(w.ready(), set_of(&["blocker", "root", "mid", "leaf"]));
    w.dep("root", "blocker", "blocks");
    assert_eq!(w.ready(), set_of(&["blocker"]));

    let r = readiness(&w.spec, w.s.projection(), &ns()).unwrap();
    let leaf = &r.nodes[&w.id("leaf")];
    assert!(leaf.blocked && !leaf.ready);
    assert_eq!(leaf.blockers.len(), 1);
    assert_eq!(leaf.blockers[0].node, w.id("mid"));
    assert_eq!(leaf.blockers[0].role, ReadinessRole::Parent);
    assert_eq!(leaf.blockers[0].edge_type, "parent-child");
    let root = &r.nodes[&w.id("root")];
    assert_eq!(root.blockers[0].node, w.id("blocker"));
    assert_eq!(root.blockers[0].role, ReadinessRole::Dependency);
    assert!(r.cycles.is_empty());
    // Closed children never block their open parent; open children never
    // block it either.
    w.close("leaf");
    assert!(!w.ready().contains("mid"));
}

#[test]
fn readiness_status_gating_is_separate_from_blocking() {
    let mut w = World::issue();
    w.create("task", "busy");
    w.status("busy", "in_progress");
    let r = readiness(&w.spec, w.s.projection(), &ns()).unwrap();
    let n = &r.nodes[&w.id("busy")];
    assert!(!n.ready && !n.blocked);
    assert_eq!(n.status, "in_progress");
}

/// Readiness is computed from the spec, not hard-coded: the same graph
/// under a spec where `blocks` is soft has no blocked nodes, a renamed
/// blocking edge blocks, and the `blocker` role reverses direction.
#[test]
fn readiness_is_derived_from_the_appspec() {
    let soft = r#"
[app]
name = "soft"
[[kinds]]
name = "task"
[[edge_types]]
name = "blocks"
[[edge_types]]
name = "needs"
blocking = true
[[edge_types]]
name = "holds"
blocking = true
readiness = "blocker"
"#;
    let mut w = World::new(AppSpec::from_toml(soft).unwrap());
    w.create("task", "a");
    w.create("task", "b");
    w.create("task", "c");
    w.create("task", "d");
    w.dep("b", "a", "blocks");
    assert_eq!(w.ready(), set_of(&["a", "b", "c", "d"]));
    w.dep("c", "a", "needs");
    assert_eq!(w.ready(), set_of(&["a", "b", "d"]));
    // `holds`: from holds back to.
    w.dep("a", "d", "holds");
    assert_eq!(w.ready(), set_of(&["a", "b"]));
    let r = readiness(&w.spec, w.s.projection(), &ns()).unwrap();
    assert_eq!(r.nodes[&w.id("d")].blockers[0].role, ReadinessRole::Blocker);
    w.close("a");
    assert_eq!(w.ready(), set_of(&["b", "c", "d"]));

    // Custom actionable / done statuses and gate labels.
    let custom = r#"
[app]
name = "custom"
[[kinds]]
name = "job"
statuses = ["todo", "doing", "done"]
[[edge_types]]
name = "after"
blocking = true
[readiness]
actionable_statuses = ["todo", "doing"]
done_statuses = ["done"]
gate_labels = ["facet:gate"]
"#;
    let mut w = World::new(AppSpec::from_toml(custom).unwrap());
    w.create("job", "first");
    w.create("job", "second");
    w.create("job", "approval");
    w.dep("second", "first", "after");
    w.dep("first", "approval", "after");
    assert_eq!(w.ready(), set_of(&["approval"]));
    w.status("approval", "doing");
    assert_eq!(w.ready(), set_of(&["approval"]), "doing is actionable");
    let approval = w.id("approval");
    w.apply(vec![
        Mutation::on(
            approval,
            Op::LabelAdd {
                label: "facet:gate".into(),
            },
        ),
        Mutation::on(approval, Op::GateResolve { by: "ops".into() }),
    ]);
    assert_eq!(w.ready(), set_of(&["approval", "first"]));
    w.status("first", "done");
    assert_eq!(w.ready(), set_of(&["approval", "second"]));
}

/// A blocking parent cycle can only arise from a merge; readiness must
/// terminate and report it.
#[test]
fn readiness_survives_post_merge_parent_cycle() {
    let spec = AppSpec::from_toml(ISSUE).unwrap();
    // No cycle check: simulate the merged projection.
    let mut s = Store::new(MemoryJournal::new(), ReplicaId::new("r1"))
        .with_blocking_edge_types(BTreeSet::new());
    let p = |t: &str| Props::from([("title".to_string(), json!(t))]);
    let r = s
        .apply(
            &ns(),
            vec![
                Mutation::create("epic", p("x")),
                Mutation::create("epic", p("y")),
            ],
        )
        .unwrap();
    let (x, y) = (r.created[0], r.created[1]);
    s.apply(
        &ns(),
        vec![
            Mutation::edge_add(x, y, "parent-child", Props::new()),
            Mutation::edge_add(y, x, "parent-child", Props::new()),
        ],
    )
    .unwrap();
    let rep = readiness(&spec, s.projection(), &ns()).unwrap();
    assert_eq!(rep.cycles, BTreeSet::from([x, y]));
    assert_eq!(rep.ready_ids().len(), 2, "nothing actually blocks");
}

#[test]
fn readiness_spec_self_check() {
    let bad = [
        (
            "readiness on a soft edge",
            "[app]\nname='a'\n[[edge_types]]\nname='e'\nreadiness='dependency'\n",
        ),
        (
            "children without a parent role",
            "[app]\nname='a'\n[[edge_types]]\nname='w'\nblocking=true\nreadiness='children'\n",
        ),
        (
            "unknown role",
            "[app]\nname='a'\n[[edge_types]]\nname='w'\nblocking=true\nreadiness='sideways'\n",
        ),
        (
            "gate kind not declared",
            "[app]\nname='a'\n[readiness]\ngate_kinds=['gate']\n",
        ),
        (
            "exclude kind not declared",
            "[app]\nname='a'\n[readiness]\nexclude_kinds=['gate']\n",
        ),
        (
            "unknown readiness key",
            "[app]\nname='a'\n[readiness]\nbogus=1\n",
        ),
    ];
    for (what, text) in bad {
        let err = AppSpec::from_toml(text).expect_err(what);
        assert_eq!(err.code(), "invalid_args", "{what}: {err}");
    }
    let spec = AppSpec::from_toml(ISSUE).unwrap();
    let roles: BTreeMap<_, _> = spec
        .edge_types
        .iter()
        .map(|e| (e.name.as_str(), e.readiness_role()))
        .collect();
    assert_eq!(roles["blocks"], Some(ReadinessRole::Dependency));
    assert_eq!(roles["parent-child"], Some(ReadinessRole::Parent));
    assert_eq!(roles["waits-for"], Some(ReadinessRole::Children));
    assert_eq!(roles["related"], None);
    // Default readiness for a spec without the table.
    let plain = AppSpec::from_toml("[app]\nname='a'\n").unwrap();
    assert_eq!(plain.readiness.actionable_statuses, ["open"]);
    assert_eq!(plain.readiness.done_statuses, ["closed"]);
}

#[test]
fn readiness_ignores_other_namespaces_and_tombstones() {
    let mut w = World::issue();
    let t = w.create("task", "gone");
    w.create("task", "here");
    w.dep("here", "gone", "blocks");
    assert_eq!(w.ready(), set_of(&["gone"]));
    w.apply(vec![Mutation::on(t, Op::Tombstone)]);
    assert_eq!(
        w.ready(),
        set_of(&["here"]),
        "tombstoned blocker no longer blocks"
    );
    let other = Namespace::new("other");
    let r = readiness(&w.spec, w.s.projection(), &other).unwrap();
    assert!(r.nodes.is_empty());
}

// ------------------------------------------------- merged cycles (#15, #16) --
//
// `Store::apply` refuses a cycle among its blocking edge types, so these
// stores have an empty blocking set and no app spec, which reproduces the
// projection a merge (or a write under another blocking set) leaves.

const PROVENANCE: &str = include_str!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../apps/compat/provenance.toml"
));

fn merged() -> Store<MemoryJournal> {
    Store::new(MemoryJournal::new(), ReplicaId::new("r1")).with_blocking_edge_types(BTreeSet::new())
}

fn mk(s: &mut Store<MemoryJournal>, n: &Namespace, kind: &str) -> NodeId {
    let p = Props::from([("title".to_string(), json!(kind))]);
    s.apply(n, vec![Mutation::create(kind, p)]).unwrap().created[0]
}

/// Edge written in `n`, the namespace of `from` (admission checks it).
fn link(s: &mut Store<MemoryJournal>, n: &Namespace, from: NodeId, to: NodeId, ty: &str) {
    s.apply(n, vec![Mutation::edge_add(from, to, ty, Props::new())])
        .unwrap();
}

fn op(s: &mut Store<MemoryJournal>, n: &Namespace, id: NodeId, op: Op) {
    s.apply(n, vec![Mutation::on(id, op)]).unwrap();
}

fn issue_report(
    s: &Store<MemoryJournal>,
    n: &Namespace,
) -> pim_core::appspec::readiness::ReadinessReport {
    readiness(&AppSpec::from_toml(ISSUE).unwrap(), s.projection(), n).unwrap()
}

fn set(ids: &[NodeId]) -> BTreeSet<NodeId> {
    ids.iter().copied().collect()
}

/// `(blocker node, role)` of every blocker entry of `id`.
fn blockers_of(
    r: &pim_core::appspec::readiness::ReadinessReport,
    id: &NodeId,
) -> BTreeSet<(NodeId, ReadinessRole)> {
    r.nodes[id]
        .blockers
        .iter()
        .map(|b| (b.node, b.role))
        .collect()
}

/// S-LC-045: two merged parent-child cycles whose parent is blocked by an
/// open task Z; in pair A the blocked parent has the lower id, in pair B
/// the higher. Every member is listed and both children are blocked
/// through their parent, whatever the id order.
#[test]
fn readiness_lc045_parent_cycle_is_independent_of_id_order() {
    let mut s = merged();
    let n = ns();
    let z = mk(&mut s, &n, "task");
    let mut pairs = Vec::new();
    for lower_is_parent in [true, false] {
        let u = mk(&mut s, &n, "epic");
        let v = mk(&mut s, &n, "epic");
        let (lo, hi) = if u < v { (u, v) } else { (v, u) };
        pairs.push(if lower_is_parent { (lo, hi) } else { (hi, lo) });
    }
    for &(parent, child) in &pairs {
        link(&mut s, &n, parent, z, "blocks");
        link(&mut s, &n, child, parent, "parent-child");
        link(&mut s, &n, parent, child, "parent-child");
    }
    let r = issue_report(&s, &n);
    let [(pa, ca), (pb, cb)] = pairs[..] else {
        panic!("two pairs");
    };
    assert!(pa < ca && pb > cb);
    assert_eq!(r.cycles, set(&[pa, ca, pb, cb]));
    for (parent, child) in [(pa, ca), (pb, cb)] {
        assert_eq!(
            blockers_of(&r, &parent),
            BTreeSet::from([
                (z, ReadinessRole::Dependency),
                (child, ReadinessRole::Parent)
            ])
        );
        assert_eq!(
            blockers_of(&r, &child),
            BTreeSet::from([(parent, ReadinessRole::Parent)])
        );
        assert!(r.is_blocked(&child) && !r.is_ready(&child));
    }
    // Same readiness up to the relabelling pa <-> pb, ca <-> cb.
    let relabel = |id: NodeId| match id {
        x if x == pa => pb,
        x if x == ca => cb,
        x => x,
    };
    for (a, b) in [(pa, pb), (ca, cb)] {
        let mut ra = r.nodes[&a].clone();
        ra.id = relabel(ra.id);
        for bl in &mut ra.blockers {
            bl.node = relabel(bl.node);
        }
        ra.blockers.sort();
        assert_eq!(ra, r.nodes[&b]);
    }
}

/// S-EI-017: a merged `blocks` cycle: both nodes listed and blocked by
/// each other.
#[test]
fn readiness_ei017_blocks_cycle_is_listed() {
    let mut s = merged();
    let n = ns();
    let a = mk(&mut s, &n, "task");
    let b = mk(&mut s, &n, "task");
    link(&mut s, &n, a, b, "blocks");
    link(&mut s, &n, b, a, "blocks");
    let r = issue_report(&s, &n);
    assert_eq!(r.cycles, set(&[a, b]));
    assert_eq!(
        blockers_of(&r, &a),
        BTreeSet::from([(b, ReadinessRole::Dependency)])
    );
    assert_eq!(
        blockers_of(&r, &b),
        BTreeSet::from([(a, ReadinessRole::Dependency)])
    );
}

/// A closed member of a parent cycle is listed and passes nothing down.
#[test]
fn readiness_parent_cycle_with_a_closed_member() {
    let mut s = merged();
    let n = ns();
    let (x, y, z, c) = (
        mk(&mut s, &n, "epic"),
        mk(&mut s, &n, "epic"),
        mk(&mut s, &n, "task"),
        mk(&mut s, &n, "task"),
    );
    link(&mut s, &n, x, y, "parent-child");
    link(&mut s, &n, y, x, "parent-child");
    link(&mut s, &n, y, z, "blocks");
    link(&mut s, &n, c, x, "parent-child");
    op(&mut s, &n, x, Op::Close { reason: None });
    let r = issue_report(&s, &n);
    assert_eq!(r.cycles, set(&[x, y]));
    // Y's parent X is closed: Y is held by Z alone.
    assert_eq!(
        blockers_of(&r, &y),
        BTreeSet::from([(z, ReadinessRole::Dependency)])
    );
    // X's parent Y is open and blocked.
    assert_eq!(
        blockers_of(&r, &x),
        BTreeSet::from([(y, ReadinessRole::Parent)])
    );
    // C's parent X is closed, so it passes nothing down.
    assert!(!r.is_blocked(&c) && r.is_ready(&c));
}

/// A parent cycle with no direct blocker blocks nobody; a child of it is
/// blocked only on its own account.
#[test]
fn readiness_pure_parent_cycle_and_a_child_with_its_own_dependency() {
    let mut s = merged();
    let n = ns();
    let (x, y, c, d) = (
        mk(&mut s, &n, "epic"),
        mk(&mut s, &n, "epic"),
        mk(&mut s, &n, "task"),
        mk(&mut s, &n, "task"),
    );
    link(&mut s, &n, x, y, "parent-child");
    link(&mut s, &n, y, x, "parent-child");
    link(&mut s, &n, c, x, "parent-child");
    link(&mut s, &n, c, d, "blocks");
    let r = issue_report(&s, &n);
    assert_eq!(r.cycles, set(&[x, y]));
    assert!(r.is_ready(&x) && r.is_ready(&y));
    assert_eq!(
        blockers_of(&r, &c),
        BTreeSet::from([(d, ReadinessRole::Dependency)])
    );
}

/// A cycle that exists only through a tombstoned node of the namespace is
/// not listed, although the projection still returns that node's edges.
#[test]
fn readiness_cycle_through_a_tombstoned_node_is_not_listed() {
    let mut s = merged();
    let n = ns();
    let a = mk(&mut s, &n, "task");
    let t = mk(&mut s, &n, "task");
    link(&mut s, &n, a, t, "blocks");
    link(&mut s, &n, t, a, "blocks");
    op(&mut s, &n, t, Op::Tombstone);
    // The edge filter is on node state: the read still returns T -> A.
    assert!(s.projection().edges_in(&a).any(|e| e.from == t));
    let r = issue_report(&s, &n);
    assert!(r.cycles.is_empty(), "{:?}", r.cycles);
    assert!(r.is_ready(&a));
}

/// A cycle that leaves the namespace through edges the evaluation reads,
/// with the outside node read and live: both nodes are listed.
#[test]
fn readiness_cycle_through_a_live_outside_node() {
    let mut s = merged();
    let (work, other) = (Namespace::new("work"), Namespace::new("other"));
    let a = mk(&mut s, &work, "task");
    let x = mk(&mut s, &other, "task");
    link(&mut s, &work, a, x, "blocks");
    link(&mut s, &other, x, a, "blocks");
    let r = issue_report(&s, &work);
    assert_eq!(r.cycles, set(&[a, x]));
    assert_eq!(
        blockers_of(&r, &a),
        BTreeSet::from([(x, ReadinessRole::Dependency)])
    );
}

/// The documented limit: an outside node the evaluation never reads is
/// treated as live, so a cycle through it is listed even when it is
/// tombstoned. A -waits-for-> X reads only X's incoming edges, and
/// X -blocks-> A is read as an incoming edge of A; neither reads X.
#[test]
fn readiness_cycle_through_an_unread_outside_node_is_listed() {
    for tombstoned in [false, true] {
        let mut s = merged();
        let (work, other) = (Namespace::new("work"), Namespace::new("other"));
        let a = mk(&mut s, &work, "task");
        let x = mk(&mut s, &other, "epic");
        link(&mut s, &work, a, x, "waits-for");
        link(&mut s, &other, x, a, "blocks");
        if tombstoned {
            op(&mut s, &other, x, Op::Tombstone);
        }
        let r = issue_report(&s, &work);
        assert_eq!(r.cycles, set(&[a, x]), "tombstoned: {tombstoned}");
        assert!(r.is_ready(&a));
    }
}

/// An outside node read as tombstoned (through a Dependency edge) is
/// dropped before detection, which runs after the blocker pass.
#[test]
fn readiness_cycle_through_a_read_tombstoned_outside_node_is_not_listed() {
    let mut s = merged();
    let (work, other) = (Namespace::new("work"), Namespace::new("other"));
    let a = mk(&mut s, &work, "task");
    let x = mk(&mut s, &other, "task");
    link(&mut s, &work, a, x, "blocks");
    link(&mut s, &other, x, a, "blocks");
    op(&mut s, &other, x, Op::Tombstone);
    let r = issue_report(&s, &work);
    assert!(r.cycles.is_empty(), "{:?}", r.cycles);
    assert!(r.is_ready(&a));
}

/// A cycle mixing two roles (provenance: `derived-from` Dependency and
/// `supports` Blocker) is listed whole, but blocks only one member.
#[test]
fn readiness_cycle_mixing_roles_lists_both_and_blocks_one() {
    let spec = AppSpec::from_toml(PROVENANCE).unwrap();
    let mut s = merged();
    let n = ns();
    let c1 = mk(&mut s, &n, "claim");
    let c2 = mk(&mut s, &n, "claim");
    link(&mut s, &n, c1, c2, "derived-from");
    link(&mut s, &n, c2, c1, "supports");
    let r = readiness(&spec, s.projection(), &n).unwrap();
    assert_eq!(r.cycles, set(&[c1, c2]));
    assert_eq!(
        blockers_of(&r, &c1),
        BTreeSet::from([
            (c2, ReadinessRole::Dependency),
            (c2, ReadinessRole::Blocker)
        ])
    );
    // `supports` holds its target, not its source: C2 has no blocker.
    assert!(!r.is_blocked(&c2));
    assert!(r.nodes[&c2].blockers.is_empty());
}

/// A self-edge is a cycle of one node.
#[test]
fn readiness_self_edge_is_a_cycle() {
    let mut s = merged();
    let n = ns();
    let a = mk(&mut s, &n, "task");
    link(&mut s, &n, a, a, "blocks");
    let r = issue_report(&s, &n);
    assert_eq!(r.cycles, set(&[a]));
    assert_eq!(
        blockers_of(&r, &a),
        BTreeSet::from([(a, ReadinessRole::Dependency)])
    );
}

/// Two disjoint cycles are both listed; a node that depends on a member
/// is blocked but not listed.
#[test]
fn readiness_disjoint_cycles_and_a_dependent_outside_them() {
    let mut s = merged();
    let n = ns();
    let [a, b, c, d, e] = [0; 5].map(|_| mk(&mut s, &n, "task"));
    for (f, t) in [(a, b), (b, a), (c, d), (d, c), (e, a)] {
        link(&mut s, &n, f, t, "blocks");
    }
    let r = issue_report(&s, &n);
    assert_eq!(r.cycles, set(&[a, b, c, d]));
    assert_eq!(
        blockers_of(&r, &e),
        BTreeSet::from([(a, ReadinessRole::Dependency)])
    );
}

/// A long parent chain is evaluated without recursion: every link is
/// blocked through its parent by the blocker at the top.
#[test]
fn readiness_long_parent_chain_does_not_recurse() {
    const LEN: usize = 20_000;
    let mut s = merged();
    let n = ns();
    let p = |i: usize| Props::from([("title".to_string(), json!(format!("n{i}")))]);
    let chain = s
        .apply(
            &n,
            (0..LEN).map(|i| Mutation::create("task", p(i))).collect(),
        )
        .unwrap()
        .created;
    let z = mk(&mut s, &n, "task");
    let mut edges: Vec<Mutation> = chain
        .windows(2)
        .map(|w| Mutation::edge_add(w[0], w[1], "parent-child", Props::new()))
        .collect();
    edges.push(Mutation::edge_add(
        chain[LEN - 1],
        z,
        "blocks",
        Props::new(),
    ));
    s.apply(&n, edges).unwrap();
    let r = issue_report(&s, &n);
    assert!(r.cycles.is_empty());
    assert!(chain.iter().all(|id| r.is_blocked(id)));
    assert_eq!(
        blockers_of(&r, &chain[0]),
        BTreeSet::from([(chain[1], ReadinessRole::Parent)])
    );
}
