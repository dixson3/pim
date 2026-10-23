//! Apply-time enforcement of an [`AppSpec`] by [`Store::apply`].

use std::collections::BTreeSet;

use pim_core::appspec::{
    RULE_EDGE_KIND_NOT_ALLOWED, RULE_EXCLUSIVE_LABEL_SET, RULE_IDS, RULE_ILLEGAL_TRANSITION,
    RULE_LABEL_SET_NOT_APPLICABLE, RULE_MISSING_EDGE_PROP, RULE_MISSING_REQUIRED_PROP,
    RULE_UNKNOWN_EDGE_TYPE, RULE_UNKNOWN_KIND, RULE_UNKNOWN_LABEL_VALUE, RULE_UNKNOWN_STATUS,
};
use pim_core::{AppSpec, MemoryJournal, Mutation, Namespace, NodeId, Op, Props, ReplicaId, Store};
use serde_json::{Value, json};

const SPEC: &str = r#"
[app]
name = "issue"
version = 1

[[kinds]]
name = "task"
required_props = ["title"]
statuses = ["open", "in_progress", "blocked", "closed"]
initial_status = "open"

[[kinds]]
name = "epic"

[[kinds]]
name = "gate"
statuses = ["pending", "resolved"]

[[label_sets]]
name = "priority"
values = ["p0", "p1", "p2", "p3"]
exclusive = true
applies_to = ["task", "epic"]

[[label_sets]]
name = "area"
values = ["ui", "api"]

[[edge_types]]
name = "blocks"
blocking = true
from = ["task", "gate"]
to = ["task", "epic"]
required_props = ["confidence"]

[[edge_types]]
name = "parent"

[[transitions]]
kind = "task"
from = "open"
to = ["in_progress", "blocked", "closed"]

[[transitions]]
kind = "task"
from = "in_progress"
to = ["blocked", "closed", "open"]

[[transitions]]
kind = "task"
from = "blocked"
to = ["open"]

[[transitions]]
kind = "task"
from = "closed"
to = ["open"]
"#;

fn spec() -> AppSpec {
    AppSpec::from_toml(SPEC).unwrap()
}

fn ns() -> Namespace {
    Namespace::default()
}

fn spec_store() -> Store<MemoryJournal> {
    Store::new(MemoryJournal::new(), ReplicaId::new("r1")).with_appspec(spec())
}

fn plain_store() -> Store<MemoryJournal> {
    Store::new(MemoryJournal::new(), ReplicaId::new("r1"))
}

fn props(pairs: &[(&str, Value)]) -> Props {
    pairs
        .iter()
        .map(|(k, v)| (k.to_string(), v.clone()))
        .collect()
}

fn create(s: &mut Store<MemoryJournal>, kind: &str, p: Props) -> NodeId {
    s.apply(&ns(), vec![Mutation::create(kind, p)])
        .unwrap()
        .created[0]
}

fn set(target: NodeId, field: &str, value: Value) -> Mutation {
    Mutation::on(
        target,
        Op::Set {
            field: field.into(),
            value,
        },
    )
}

fn label(target: NodeId, l: &str) -> Mutation {
    Mutation::on(target, Op::LabelAdd { label: l.into() })
}

fn close(target: NodeId) -> Mutation {
    Mutation::on(target, Op::Close { reason: None })
}

/// Fixture graph: a task (open, title set), an epic, a gate, and a second
/// task already in `in_progress` with `priority:p1`.
struct Fixture {
    task: NodeId,
    epic: NodeId,
    gate: NodeId,
    busy: NodeId,
}

fn fixture(s: &mut Store<MemoryJournal>) -> Fixture {
    let task = create(s, "task", props(&[("title", json!("t"))]));
    let epic = create(s, "epic", Props::new());
    let gate = create(s, "gate", Props::new());
    let busy = create(s, "task", props(&[("title", json!("b"))]));
    s.apply(
        &ns(),
        vec![
            set(busy, "status", json!("in_progress")),
            label(busy, "priority:p1"),
        ],
    )
    .unwrap();
    Fixture {
        task,
        epic,
        gate,
        busy,
    }
}

#[test]
fn appspec_with_appspec_replaces_blocking_edge_types() {
    let s = spec_store();
    assert_eq!(
        s.blocking_edge_types,
        BTreeSet::from(["blocks".to_string()])
    );
    assert_eq!(s.appspec().unwrap().app.name, "issue");
    assert!(plain_store().appspec().is_none());
}

#[test]
fn appspec_create_injects_initial_status() {
    let mut s = spec_store();
    let f = fixture(&mut s);
    assert_eq!(s.get(&f.task).unwrap().props["status"], json!("open"));
    assert_eq!(s.get(&f.gate).unwrap().props["status"], json!("pending"));
    assert_eq!(
        AppSpec::effective_status(s.get(&f.busy).unwrap()),
        "in_progress"
    );
    // A caller-supplied status is kept when declared.
    let t = create(
        &mut s,
        "task",
        props(&[("title", json!("x")), ("status", json!("blocked"))]),
    );
    assert_eq!(s.get(&t).unwrap().props["status"], json!("blocked"));
    // Without a spec nothing is injected.
    let mut p = plain_store();
    let t = create(&mut p, "task", Props::new());
    assert!(!p.get(&t).unwrap().props.contains_key("status"));
}

/// Table-driven allowed / forbidden mutations. Each case runs against a
/// fresh fixture; `Err(rule)` must fail with that rule id, `Ok` must apply.
#[test]
fn appspec_mutation_rules_table() {
    type Case = (
        &'static str,
        fn(&Fixture) -> Mutation,
        Result<(), &'static str>,
    );
    let cases: Vec<Case> = vec![
        // Create
        (
            "create declared kind with required props",
            |_| Mutation::create("task", props(&[("title", json!("ok"))])),
            Ok(()),
        ),
        (
            "create undeclared kind",
            |_| Mutation::create("widget", Props::new()),
            Err(RULE_UNKNOWN_KIND),
        ),
        (
            "create missing required prop",
            |_| Mutation::create("task", Props::new()),
            Err(RULE_MISSING_REQUIRED_PROP),
        ),
        (
            "create required prop null",
            |_| Mutation::create("task", props(&[("title", Value::Null)])),
            Err(RULE_MISSING_REQUIRED_PROP),
        ),
        (
            "create with undeclared status",
            |_| {
                Mutation::create(
                    "task",
                    props(&[("title", json!("x")), ("status", json!("weird"))]),
                )
            },
            Err(RULE_UNKNOWN_STATUS),
        ),
        // Set
        (
            "set free prop",
            |f| set(f.task, "notes", json!("n")),
            Ok(()),
        ),
        (
            "set required prop to null",
            |f| set(f.task, "title", Value::Null),
            Err(RULE_MISSING_REQUIRED_PROP),
        ),
        (
            "set required prop to a value",
            |f| set(f.task, "title", json!("new")),
            Ok(()),
        ),
        (
            "set status allowed transition",
            |f| set(f.task, "status", json!("in_progress")),
            Ok(()),
        ),
        (
            "set status same status",
            |f| set(f.task, "status", json!("open")),
            Ok(()),
        ),
        (
            "set status undeclared variant",
            |f| set(f.busy, "status", json!("in_progress_x")),
            Err(RULE_UNKNOWN_STATUS),
        ),
        (
            "set status in_progress -> blocked",
            |f| set(f.busy, "status", json!("blocked")),
            Ok(()),
        ),
        (
            "set status unknown",
            |f| set(f.task, "status", json!("nope")),
            Err(RULE_UNKNOWN_STATUS),
        ),
        (
            "set status non-string",
            |f| set(f.task, "status", json!(1)),
            Err(RULE_UNKNOWN_STATUS),
        ),
        (
            "set status on kind without transition rows",
            |f| set(f.epic, "status", json!("closed")),
            Ok(()),
        ),
        // Close / Reopen
        ("close task from open", |f| close(f.task), Ok(())),
        (
            "close gate: no closed status",
            |f| close(f.gate),
            Err(RULE_UNKNOWN_STATUS),
        ),
        (
            "reopen open task is a no-op transition",
            |f| Mutation::on(f.task, Op::Reopen),
            Ok(()),
        ),
        // Labels
        (
            "label in set, applicable kind",
            |f| label(f.task, "priority:p2"),
            Ok(()),
        ),
        (
            "label unknown value",
            |f| label(f.task, "priority:p9"),
            Err(RULE_UNKNOWN_LABEL_VALUE),
        ),
        (
            "label set not applicable to kind",
            |f| label(f.gate, "priority:p1"),
            Err(RULE_LABEL_SET_NOT_APPLICABLE),
        ),
        (
            "exclusive set second value",
            |f| label(f.busy, "priority:p0"),
            Err(RULE_EXCLUSIVE_LABEL_SET),
        ),
        (
            "exclusive set same value again",
            |f| label(f.busy, "priority:p1"),
            Ok(()),
        ),
        (
            "non-exclusive set second value",
            |f| label(f.task, "area:ui"),
            Ok(()),
        ),
        (
            "free-form label not governed",
            |f| label(f.gate, "p1"),
            Ok(()),
        ),
        (
            "prefix that is not a set",
            |f| label(f.gate, "team:core"),
            Ok(()),
        ),
        // Edges
        (
            "edge declared, kinds allowed, props present",
            |f| {
                Mutation::edge_add(
                    f.task,
                    f.epic,
                    "blocks",
                    props(&[("confidence", json!(0.9))]),
                )
            },
            Ok(()),
        ),
        (
            "edge from gate allowed",
            |f| Mutation::edge_add(f.gate, f.task, "blocks", props(&[("confidence", json!(1))])),
            Ok(()),
        ),
        (
            "edge undeclared type",
            |f| Mutation::edge_add(f.task, f.epic, "relates", Props::new()),
            Err(RULE_UNKNOWN_EDGE_TYPE),
        ),
        (
            "edge from kind not allowed",
            |f| Mutation::edge_add(f.epic, f.task, "blocks", props(&[("confidence", json!(1))])),
            Err(RULE_EDGE_KIND_NOT_ALLOWED),
        ),
        (
            "edge to kind not allowed",
            |f| Mutation::edge_add(f.task, f.gate, "blocks", props(&[("confidence", json!(1))])),
            Err(RULE_EDGE_KIND_NOT_ALLOWED),
        ),
        (
            "edge missing required prop",
            |f| Mutation::edge_add(f.task, f.epic, "blocks", Props::new()),
            Err(RULE_MISSING_EDGE_PROP),
        ),
        (
            "edge type with no restrictions",
            |f| Mutation::edge_add(f.gate, f.epic, "parent", Props::new()),
            Ok(()),
        ),
    ];

    let mut covered = BTreeSet::new();
    for (name, build, expected) in cases {
        let mut s = spec_store();
        let f = fixture(&mut s);
        let before = s.journal().len();
        let res = s.apply(&ns(), vec![build(&f)]);
        match expected {
            Ok(()) => {
                assert!(res.is_ok(), "{name}: expected ok, got {:?}", res.err());
                assert_eq!(s.journal().len(), before + 1, "{name}");
            }
            Err(rule) => {
                let err = res.expect_err(name);
                assert_eq!(err.code(), "appspec_violation", "{name}: {err}");
                assert_eq!(err.exit_code(), 2, "{name}");
                assert_eq!(err.appspec_rule(), Some(rule), "{name}: {err}");
                assert_eq!(s.journal().len(), before, "{name}: journal untouched");
                covered.insert(rule);
            }
        }
    }
    // Every documented rule id was exercised by at least one forbidden case
    // (illegal_transition is covered separately below).
    covered.insert(RULE_ILLEGAL_TRANSITION);
    let all: BTreeSet<&str> = RULE_IDS.iter().copied().collect();
    assert_eq!(covered, all);
}

#[test]
fn appspec_illegal_transition_via_set_and_close() {
    let mut s = spec_store();
    let f = fixture(&mut s);
    // blocked -> closed is not allowed for task.
    s.apply(&ns(), vec![set(f.task, "status", json!("blocked"))])
        .unwrap();
    let err = s.apply(&ns(), vec![close(f.task)]).unwrap_err();
    assert_eq!(err.appspec_rule(), Some(RULE_ILLEGAL_TRANSITION));
    let err = s
        .apply(&ns(), vec![set(f.task, "status", json!("closed"))])
        .unwrap_err();
    assert_eq!(err.appspec_rule(), Some(RULE_ILLEGAL_TRANSITION));
    // blocked -> open -> closed is.
    s.apply(
        &ns(),
        vec![set(f.task, "status", json!("open")), close(f.task)],
    )
    .unwrap();
    let node = s.get(&f.task).unwrap();
    assert_eq!(node.status, "closed");
    assert_eq!(AppSpec::effective_status(node), "closed");
    // closed -> in_progress is not allowed; closed -> open (Reopen) is.
    let err = s
        .apply(&ns(), vec![set(f.task, "status", json!("in_progress"))])
        .unwrap_err();
    assert_eq!(err.appspec_rule(), Some(RULE_ILLEGAL_TRANSITION));
    s.apply(&ns(), vec![Mutation::on(f.task, Op::Reopen)])
        .unwrap();
    assert_eq!(s.get(&f.task).unwrap().status, "open");
}

#[test]
fn appspec_batch_is_transactional() {
    let mut s = spec_store();
    let f = fixture(&mut s);
    let before_journal = s.journal().len();
    let before_lamport = s.clock().lamport();
    let snapshot = s.projection().clone();
    let err = s
        .apply(
            &ns(),
            vec![
                Mutation::create("task", props(&[("title", json!("new"))])),
                label(f.task, "priority:p3"),
                set(f.task, "status", json!("in_progress")),
                // Violation: epic may not be a blocks source.
                Mutation::edge_add(f.epic, f.task, "blocks", props(&[("confidence", json!(1))])),
            ],
        )
        .unwrap_err();
    assert_eq!(err.appspec_rule(), Some(RULE_EDGE_KIND_NOT_ALLOWED));
    assert_eq!(s.journal().len(), before_journal);
    assert_eq!(s.clock().lamport(), before_lamport);
    assert_eq!(s.projection(), &snapshot);
    assert!(s.get(&f.task).unwrap().labels.is_empty());
    // Intra-batch state is visible to later checks in the same batch.
    let err = s
        .apply(
            &ns(),
            vec![label(f.task, "priority:p0"), label(f.task, "priority:p1")],
        )
        .unwrap_err();
    assert_eq!(err.appspec_rule(), Some(RULE_EXCLUSIVE_LABEL_SET));
    assert!(s.get(&f.task).unwrap().labels.is_empty());
}

#[test]
fn appspec_absent_store_accepts_everything() {
    let mut s = plain_store();
    let widget = create(&mut s, "widget", Props::new());
    let task = create(&mut s, "task", Props::new());
    s.apply(
        &ns(),
        vec![
            set(task, "title", Value::Null),
            set(task, "status", json!("whatever")),
            label(task, "priority:p9"),
            label(task, "priority:p0"),
            label(task, "priority:p1"),
            Mutation::edge_add(widget, task, "relates", Props::new()),
            Mutation::edge_add(task, widget, "blocks", Props::new()),
            close(widget),
        ],
    )
    .unwrap();
    assert_eq!(s.get(&task).unwrap().labels.len(), 3);
    assert_eq!(s.journal().len(), 10);
}

#[test]
fn appspec_rebuild_preserves_injected_status() {
    let mut s = spec_store();
    let f = fixture(&mut s);
    let snapshot = s.projection().clone();
    s.rebuild().unwrap();
    assert_eq!(s.projection(), &snapshot);
    assert_eq!(s.get(&f.gate).unwrap().props["status"], json!("pending"));
}
