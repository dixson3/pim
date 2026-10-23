//! Pour tests: two-pass clone into a `Store`, gate siblings, transactional
//! apply, and `bd mol pour --json` key compatibility.

use std::path::PathBuf;

use pim_core::{Journal, MemoryJournal, Namespace, Node, NodeId, ReplicaId, Store};
use pim_formula::{Error, Formula, PourOptions, pour};

fn store() -> Store<MemoryJournal> {
    Store::new(MemoryJournal::new(), ReplicaId::new("r1"))
}

fn ns() -> Namespace {
    Namespace::default()
}

fn opts(pairs: &[(&str, &str)]) -> PourOptions {
    PourOptions {
        vars: pairs
            .iter()
            .map(|(k, v)| (k.to_string(), v.to_string()))
            .collect(),
        ..PourOptions::default()
    }
}

fn formula(src: &str) -> Formula {
    Formula::parse(src).expect("parse").formula
}

fn fixture(name: &str) -> Formula {
    let p = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures")
        .join(name);
    Formula::load(p).expect("load").formula
}

/// `(type, to)` pairs of a node's outgoing edges.
fn edges(node: &Node) -> Vec<(String, NodeId)> {
    let mut v: Vec<_> = node
        .edges_out
        .iter()
        .map(|e| (e.ty.clone(), e.to))
        .collect();
    v.sort();
    v
}

fn title(node: &Node) -> &str {
    node.props["title"].as_str().unwrap()
}

const DEMO: &str = r#"
formula = "demo"
description = "Demo for {{topic}}"
version = 1

[vars.topic]
required = true

[vars.mode]
enum = ["quick", "deep"]
default = "quick"

[[steps]]
id = "a"
title = "A {{topic}}"
labels = ["phase:{{mode}}"]
priority = 1

[[steps]]
id = "b"
title = "B"
needs = ["a"]
[steps.gate]
type = "human"
approvers = ["operator"]

[[steps]]
id = "epic"
title = "Epic"
type = "epic"
needs = ["b"]

[[steps.children]]
id = "c1"
title = "child one"

[[steps.children]]
id = "c2"
title = "child two"
needs = ["c1"]

[[steps]]
id = "extra"
title = "deep only"
condition = "mode == \"deep\""
"#;

#[test]
fn pour_creates_nodes_and_bd_shaped_id_mapping() {
    let mut s = store();
    let r = pour(&mut s, &ns(), &formula(DEMO), &opts(&[("topic", "x")])).unwrap();
    let keys: Vec<&str> = r.id_mapping.keys().map(String::as_str).collect();
    assert_eq!(
        keys,
        [
            "demo",
            "demo.a",
            "demo.b",
            "demo.c1",
            "demo.c2",
            "demo.epic",
            "demo.gate-b"
        ]
    );
    assert_eq!(r.created, 7);
    assert_eq!(r.id_mapping["demo"], r.new_epic_id);
    assert_eq!(s.nodes(&ns()).count(), 7);
    let root = s.get(&r.new_epic_id).unwrap();
    assert_eq!(root.kind, "epic");
    assert_eq!(title(root), "demo");
    assert_eq!(root.props["description"], "Demo for x");
    for (k, id) in &r.id_mapping {
        assert!(s.get(id).is_some(), "{k} not in store");
    }
}

#[test]
fn pour_substitutes_vars_and_drops_false_conditions() {
    let mut s = store();
    let r = pour(&mut s, &ns(), &formula(DEMO), &opts(&[("topic", "rust")])).unwrap();
    let a = s.get(&r.id_mapping["demo.a"]).unwrap();
    assert_eq!(title(a), "A rust");
    assert!(a.labels.contains("phase:quick"));
    assert_eq!(a.props["priority"], 1);
    assert_eq!(a.props["step_id"], "a");
    assert!(!r.id_mapping.contains_key("demo.extra"));

    let mut s2 = store();
    let r2 = pour(
        &mut s2,
        &ns(),
        &formula(DEMO),
        &opts(&[("topic", "rust"), ("mode", "deep")]),
    )
    .unwrap();
    assert!(r2.id_mapping.contains_key("demo.extra"));
    assert_eq!(r2.created, 8);
}

#[test]
fn pour_rewires_needs_and_parents_through_id_mapping() {
    let mut s = store();
    let r = pour(&mut s, &ns(), &formula(DEMO), &opts(&[("topic", "x")])).unwrap();
    let m = &r.id_mapping;
    let root = m["demo"];
    // a: top-level, no needs.
    assert_eq!(
        edges(s.get(&m["demo.a"]).unwrap()),
        [("parent-child".into(), root)]
    );
    // epic needs b; children hang off the epic; c2 needs c1.
    assert_eq!(edges(s.get(&m["demo.epic"]).unwrap()), {
        let mut v = vec![
            ("blocks".to_string(), m["demo.b"]),
            ("parent-child".into(), root),
        ];
        v.sort();
        v
    });
    assert_eq!(
        edges(s.get(&m["demo.c1"]).unwrap()),
        [("parent-child".into(), m["demo.epic"])]
    );
    let mut want = vec![
        ("blocks".to_string(), m["demo.c1"]),
        ("parent-child".into(), m["demo.epic"]),
    ];
    want.sort();
    assert_eq!(edges(s.get(&m["demo.c2"]).unwrap()), want);
    assert!(s.get(&root).unwrap().edges_out.is_empty());
}

#[test]
fn pour_gate_step_emits_sibling_gate_and_blocks_edge() {
    let mut s = store();
    let r = pour(&mut s, &ns(), &formula(DEMO), &opts(&[("topic", "x")])).unwrap();
    let m = &r.id_mapping;
    let gate = s.get(&m["demo.gate-b"]).unwrap();
    assert_eq!(gate.kind, "gate");
    assert_eq!(title(gate), "Gate: human");
    assert_eq!(gate.props["await_type"], "human");
    assert_eq!(gate.props["approvers"], serde_json::json!(["operator"]));
    assert_eq!(gate.props["description"], "Async gate for step b");
    // Sibling: same parent as the step.
    assert_eq!(edges(gate), [("parent-child".into(), m["demo"])]);
    // b is blocked by a and by its gate (beads: step -blocks-> gate).
    let mut want = vec![
        ("blocks".to_string(), m["demo.a"]),
        ("blocks".to_string(), m["demo.gate-b"]),
        ("parent-child".to_string(), m["demo"]),
    ];
    want.sort();
    assert_eq!(edges(s.get(&m["demo.b"]).unwrap()), want);
}

#[test]
fn pour_is_one_transaction_and_rolls_back_on_error() {
    let mut s = store();
    let missing = NodeId::from_bytes([7; 32]);
    let o = PourOptions {
        attach_to: Some(missing),
        ..opts(&[("topic", "x")])
    };
    let err = pour(&mut s, &ns(), &formula(DEMO), &o).unwrap_err();
    assert!(matches!(err, Error::Store(pim_core::Error::NotFound(_))));
    assert_eq!(s.nodes(&ns()).count(), 0);
    assert_eq!(s.journal().replay(&ns()).unwrap().len(), 0);
    assert_eq!(s.clock().lamport(), 0);

    // Hydration errors also write nothing.
    let err = pour(&mut s, &ns(), &formula(DEMO), &opts(&[])).unwrap_err();
    assert!(matches!(err, Error::MissingVar(v) if v == "topic"));
    assert_eq!(s.nodes(&ns()).count(), 0);
}

#[test]
fn pour_single_apply_batch_rebuilds_identically() {
    let mut s = store();
    let r = pour(&mut s, &ns(), &formula(DEMO), &opts(&[("topic", "x")])).unwrap();
    let before: Vec<Node> = s.nodes(&ns()).cloned().collect();
    s.rebuild().unwrap();
    let after: Vec<Node> = s.nodes(&ns()).cloned().collect();
    assert_eq!(before, after);
    assert_eq!(after.len(), r.created);
}

#[test]
fn pour_json_keys_compatible_with_bd_mol_pour() {
    let mut s = store();
    let r = pour(&mut s, &ns(), &formula(DEMO), &opts(&[("topic", "x")])).unwrap();
    let v = serde_json::to_value(&r).unwrap();
    let obj = v.as_object().unwrap();
    // bd mol pour --json (bd 1.1.0): attached, created, id_mapping,
    // new_epic_id, phase (+ schema_version, which pim's envelope carries).
    let keys: Vec<&str> = obj.keys().map(String::as_str).collect();
    assert_eq!(
        keys,
        ["attached", "created", "id_mapping", "new_epic_id", "phase"]
    );
    assert!(obj["new_epic_id"].is_string());
    assert!(obj["created"].is_u64());
    assert_eq!(obj["created"], 7);
    assert_eq!(obj["attached"], 0);
    assert_eq!(obj["phase"], "liquid");
    let map = obj["id_mapping"].as_object().unwrap();
    assert!(map.values().all(|x| x.is_string()));
    assert_eq!(map["demo"], obj["new_epic_id"]);
    // ids round-trip as NodeId hex.
    for x in map.values() {
        NodeId::parse(x.as_str().unwrap()).unwrap();
    }
}

#[test]
fn pour_twice_creates_fresh_disjoint_subgraphs() {
    let mut s = store();
    let f = formula(DEMO);
    let r1 = pour(&mut s, &ns(), &f, &opts(&[("topic", "x")])).unwrap();
    let r2 = pour(&mut s, &ns(), &f, &opts(&[("topic", "x")])).unwrap();
    assert_eq!(
        r1.id_mapping.keys().collect::<Vec<_>>(),
        r2.id_mapping.keys().collect::<Vec<_>>()
    );
    for (k, id) in &r1.id_mapping {
        assert_ne!(*id, r2.id_mapping[k], "{k} reused");
    }
    assert_eq!(s.nodes(&ns()).count(), 14);
}

#[test]
fn pour_attach_to_hangs_root_under_existing_node() {
    // The shape a trigger uses to re-pour a partial under a parent.
    let mut s = store();
    let host = pour(&mut s, &ns(), &formula(DEMO), &opts(&[("topic", "x")])).unwrap();
    let partial = formula(
        r#"
formula = "iter"
[vars.n]
default = "1"
[[steps]]
id = "work"
title = "iteration {{n}}"
"#,
    );
    let o = PourOptions {
        attach_to: Some(host.new_epic_id),
        ..opts(&[("n", "2")])
    };
    let r = pour(&mut s, &ns(), &partial, &o).unwrap();
    assert_eq!(r.created, 2);
    let root = s.get(&r.new_epic_id).unwrap();
    assert_eq!(edges(root), [("parent-child".into(), host.new_epic_id)]);
    assert_eq!(
        title(s.get(&r.id_mapping["iter.work"]).unwrap()),
        "iteration 2"
    );
    assert_eq!(root.props["formula_vars"], serde_json::json!({"n": "2"}));
}

#[test]
fn pour_dry_run_plan_writes_nothing_and_predicts_ids() {
    let mut s = store();
    let f = formula(DEMO);
    let o = opts(&[("topic", "x")]);
    let plan = f.plan_pour(&s, &ns(), &o).unwrap();
    assert_eq!(s.nodes(&ns()).count(), 0);
    let r = pour(&mut s, &ns(), &f, &o).unwrap();
    assert_eq!(plan.id_mapping, r.id_mapping);
    assert_eq!(plan.new_epic_id, r.new_epic_id);
}

#[test]
fn pour_expands_loops() {
    let mut s = store();
    let f = formula(
        r#"
formula = "loopy"
[[steps]]
id = "start"
title = "start"
[[steps]]
id = "iter"
title = "round {{loop.index}}"
needs = ["start"]
[steps.loop]
count = 3
[[steps]]
id = "done"
title = "done"
needs = ["iter"]
"#,
    );
    let r = pour(&mut s, &ns(), &f, &PourOptions::default()).unwrap();
    assert_eq!(r.created, 6);
    let m = &r.id_mapping;
    assert_eq!(title(s.get(&m["loopy.iter-3"]).unwrap()), "round 3");
    let done = s.get(&m["loopy.done"]).unwrap();
    assert!(edges(done).contains(&("blocks".into(), m["loopy.iter-3"])));
    let i2 = s.get(&m["loopy.iter-2"]).unwrap();
    assert!(edges(i2).contains(&("blocks".into(), m["loopy.iter-1"])));
}

#[test]
fn pour_records_actor_on_every_iota() {
    let mut s = store();
    let o = PourOptions {
        by: Some(pim_core::ActorId::new("agent")),
        ..opts(&[("topic", "x")])
    };
    pour(&mut s, &ns(), &formula(DEMO), &o).unwrap();
    let iotas = s.journal().replay(&ns()).unwrap();
    assert!(!iotas.is_empty());
    assert!(
        iotas
            .iter()
            .all(|i| i.by.as_ref().map(|a| a.as_str()) == Some("agent"))
    );
}

#[test]
fn pour_real_world_fixtures() {
    for (file, vars, gates) in [
        (
            "plan-execute.formula.toml",
            vec![("objective", "ship"), ("plan_dir", "docs/plans/p")],
            1usize,
        ),
        (
            "yf-research.formula.toml",
            vec![("topic", "t"), ("research_dir", "docs/research/001")],
            1,
        ),
    ] {
        let f = fixture(file);
        let mut s = store();
        let r = pour(&mut s, &ns(), &f, &opts(&vars)).unwrap();
        let gate_keys = r.id_mapping.keys().filter(|k| k.contains(".gate-")).count();
        assert!(gate_keys >= gates, "{file}: {gate_keys} gates");
        assert_eq!(s.nodes(&ns()).count(), r.created, "{file}");
    }
}
