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
    assert!(!rep.cycles.is_empty());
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
