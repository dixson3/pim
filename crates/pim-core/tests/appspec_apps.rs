//! The three shipped memory apps under `apps/` (Issue 3.2): each spec loads,
//! and a table of allowed / forbidden mutations runs against a fresh
//! fixture per case.

use std::collections::{BTreeMap, BTreeSet};

use pim_core::appspec::{
    RULE_EDGE_KIND_NOT_ALLOWED, RULE_EXCLUSIVE_LABEL_SET, RULE_ILLEGAL_TRANSITION,
    RULE_LABEL_SET_NOT_APPLICABLE, RULE_MISSING_EDGE_PROP, RULE_MISSING_REQUIRED_PROP,
    RULE_UNKNOWN_EDGE_TYPE, RULE_UNKNOWN_KIND, RULE_UNKNOWN_LABEL_VALUE, RULE_UNKNOWN_STATUS,
};
use pim_core::{
    AppSpec, MemoryJournal, Mutation, Namespace, NodeId, Op, Props, RefKind, ReplicaId, Store,
};
use serde_json::{Value, json};

// The pre-EDN TOML documents (apps/compat/), kept as compatibility fixtures:
// pim-core cannot compile the authoritative apps/*.app.edn, and pim-document's
// `appdef` tests prove each compiles to the same AppSpec.
const ISSUE: &str = include_str!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../apps/compat/issue.toml"
));
const GUIDANCE: &str = include_str!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../apps/compat/guidance.toml"
));
const PROVENANCE: &str = include_str!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../apps/compat/provenance.toml"
));

type Fx = BTreeMap<&'static str, NodeId>;

/// Expected outcome of one case.
#[derive(Clone, Copy, Debug)]
enum Expect {
    Ok,
    /// `appspec_violation` with this rule id.
    Rule(&'static str),
    /// Some other error code (e.g. a core `conflict`).
    Code(&'static str),
}

type Case = (&'static str, fn(&Fx) -> Vec<Mutation>, Expect);

fn ns() -> Namespace {
    Namespace::default()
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

fn edge(from: NodeId, to: NodeId, ty: &str, p: Props) -> Mutation {
    Mutation::edge_add(from, to, ty, p)
}

fn conf(c: Value) -> Props {
    props(&[("confidence", c)])
}

/// Run every case against a fresh store + fixture; returns the rule ids
/// exercised by forbidden cases.
fn run_table(
    spec_text: &str,
    fixture: fn(&mut Store<MemoryJournal>) -> Fx,
    cases: Vec<Case>,
) -> BTreeSet<&'static str> {
    let spec = AppSpec::from_toml(spec_text).expect("spec loads");
    let mut covered = BTreeSet::new();
    for (name, build, expected) in cases {
        let mut s =
            Store::new(MemoryJournal::new(), ReplicaId::new("r1")).with_appspec(spec.clone());
        let f = fixture(&mut s);
        let before = s.journal().len();
        let snapshot = s.projection().clone();
        let muts = build(&f);
        let n = muts.len();
        let res = s.apply(&ns(), muts);
        match expected {
            Expect::Ok => {
                assert!(res.is_ok(), "{name}: expected ok, got {:?}", res.err());
                assert_eq!(s.journal().len(), before + n, "{name}");
            }
            Expect::Rule(rule) => {
                let err = res.expect_err(name);
                assert_eq!(err.code(), "appspec_violation", "{name}: {err}");
                assert_eq!(err.appspec_rule(), Some(rule), "{name}: {err}");
                assert_eq!(s.journal().len(), before, "{name}: journal untouched");
                assert_eq!(s.projection(), &snapshot, "{name}: projection untouched");
                covered.insert(rule);
            }
            Expect::Code(code) => {
                let err = res.expect_err(name);
                assert_eq!(err.code(), code, "{name}: {err}");
                assert_eq!(s.journal().len(), before, "{name}: journal untouched");
            }
        }
    }
    covered
}

// ---------------------------------------------------------------- issue --

fn issue_fixture(s: &mut Store<MemoryJournal>) -> Fx {
    let t = |x: &str| props(&[("title", json!(x))]);
    let task = create(s, "task", t("task"));
    let other = create(s, "task", t("other"));
    let epic = create(s, "epic", t("epic"));
    let gate = create(s, "gate", t("gate"));
    let busy = create(s, "task", t("busy"));
    let shut = create(s, "task", t("shut"));
    s.apply(
        &ns(),
        vec![
            set(busy, "status", json!("in_progress")),
            label(busy, "priority:p1"),
            close(shut),
            edge(task, other, "blocks", Props::new()),
        ],
    )
    .unwrap();
    BTreeMap::from([
        ("task", task),
        ("other", other),
        ("epic", epic),
        ("gate", gate),
        ("busy", busy),
        ("shut", shut),
    ])
}

#[test]
fn appspec_issue_app_loads() {
    let spec = AppSpec::from_toml(ISSUE).unwrap();
    assert_eq!(spec.app.name, "issue");
    let kinds: BTreeSet<_> = spec.kinds.iter().map(|k| k.name.as_str()).collect();
    assert_eq!(kinds, BTreeSet::from(["task", "epic", "gate"]));
    assert_eq!(
        spec.blocking_edge_types(),
        BTreeSet::from(["blocks", "parent-child", "waits-for"].map(String::from))
    );
    for soft in ["discovered-from", "related"] {
        assert!(!spec.edge_type(soft).unwrap().blocking, "{soft}");
    }
    assert_eq!(
        spec.kind("task").unwrap().statuses,
        ["open", "in_progress", "blocked", "deferred", "closed"]
    );
}

#[test]
fn appspec_issue_app_mutation_table() {
    let cases: Vec<Case> = vec![
        // kinds / required props
        (
            "create task with title",
            |_| vec![Mutation::create("task", props(&[("title", json!("x"))]))],
            Expect::Ok,
        ),
        (
            "create bug: not an issue-app kind",
            |_| vec![Mutation::create("bug", props(&[("title", json!("x"))]))],
            Expect::Rule(RULE_UNKNOWN_KIND),
        ),
        (
            "create epic without title",
            |_| vec![Mutation::create("epic", Props::new())],
            Expect::Rule(RULE_MISSING_REQUIRED_PROP),
        ),
        (
            "create gate without title",
            |_| vec![Mutation::create("gate", Props::new())],
            Expect::Rule(RULE_MISSING_REQUIRED_PROP),
        ),
        (
            "unset task title",
            |f| vec![set(f["task"], "title", Value::Null)],
            Expect::Rule(RULE_MISSING_REQUIRED_PROP),
        ),
        // beads status machine
        (
            "open -> in_progress",
            |f| vec![set(f["task"], "status", json!("in_progress"))],
            Expect::Ok,
        ),
        (
            "open -> deferred",
            |f| vec![set(f["task"], "status", json!("deferred"))],
            Expect::Ok,
        ),
        (
            "in_progress -> blocked -> in_progress -> closed",
            |f| {
                vec![
                    set(f["busy"], "status", json!("blocked")),
                    set(f["busy"], "status", json!("in_progress")),
                    close(f["busy"]),
                ]
            },
            Expect::Ok,
        ),
        (
            "deferred -> in_progress is illegal",
            |f| {
                vec![
                    set(f["task"], "status", json!("deferred")),
                    set(f["task"], "status", json!("in_progress")),
                ]
            },
            Expect::Rule(RULE_ILLEGAL_TRANSITION),
        ),
        (
            "closed -> in_progress is illegal",
            |f| vec![set(f["shut"], "status", json!("in_progress"))],
            Expect::Rule(RULE_ILLEGAL_TRANSITION),
        ),
        (
            "closed -> open via reopen",
            |f| vec![Mutation::on(f["shut"], Op::Reopen)],
            Expect::Ok,
        ),
        (
            "status hooked is not a declared status",
            |f| vec![set(f["task"], "status", json!("hooked"))],
            Expect::Rule(RULE_UNKNOWN_STATUS),
        ),
        (
            "gate cannot be in_progress",
            |f| vec![set(f["gate"], "status", json!("in_progress"))],
            Expect::Rule(RULE_UNKNOWN_STATUS),
        ),
        (
            "gate resolve + close",
            |f| {
                vec![
                    Mutation::on(f["gate"], Op::GateResolve { by: "alice".into() }),
                    close(f["gate"]),
                ]
            },
            Expect::Ok,
        ),
        // labels
        (
            "priority p4",
            |f| vec![label(f["task"], "priority:p4")],
            Expect::Ok,
        ),
        (
            "priority p5 is not declared",
            |f| vec![label(f["task"], "priority:p5")],
            Expect::Rule(RULE_UNKNOWN_LABEL_VALUE),
        ),
        (
            "second priority on one node",
            |f| vec![label(f["busy"], "priority:p0")],
            Expect::Rule(RULE_EXCLUSIVE_LABEL_SET),
        ),
        (
            "await label on a gate",
            |f| vec![label(f["gate"], "await:timer")],
            Expect::Ok,
        ),
        (
            "await label on a task",
            |f| vec![label(f["task"], "await:timer")],
            Expect::Rule(RULE_LABEL_SET_NOT_APPLICABLE),
        ),
        (
            "free-form label",
            |f| vec![label(f["task"], "needs-review")],
            Expect::Ok,
        ),
        // edges
        (
            "task blocks on gate (beads gate wiring)",
            |f| vec![edge(f["task"], f["gate"], "blocks", Props::new())],
            Expect::Ok,
        ),
        (
            "task child of epic",
            |f| vec![edge(f["task"], f["epic"], "parent-child", Props::new())],
            Expect::Ok,
        ),
        (
            "parent-child into a gate is not allowed",
            |f| vec![edge(f["task"], f["gate"], "parent-child", Props::new())],
            Expect::Rule(RULE_EDGE_KIND_NOT_ALLOWED),
        ),
        (
            "waits-for epic",
            |f| vec![edge(f["busy"], f["epic"], "waits-for", Props::new())],
            Expect::Ok,
        ),
        (
            "discovered-from may close a loop (soft edge)",
            |f| vec![edge(f["other"], f["task"], "discovered-from", Props::new())],
            Expect::Ok,
        ),
        (
            "blocks cycle rejected by core",
            |f| vec![edge(f["other"], f["task"], "blocks", Props::new())],
            Expect::Code("conflict"),
        ),
        (
            "parent-child + blocks mixed cycle rejected",
            |f| vec![edge(f["other"], f["task"], "parent-child", Props::new())],
            Expect::Code("conflict"),
        ),
        (
            "duplicates is not an issue-app edge type",
            |f| vec![edge(f["task"], f["other"], "duplicates", Props::new())],
            Expect::Rule(RULE_UNKNOWN_EDGE_TYPE),
        ),
    ];
    let covered = run_table(ISSUE, issue_fixture, cases);
    assert_eq!(covered.len(), 9, "{covered:?}");
}

// ------------------------------------------------------------- guidance --

fn guidance_fixture(s: &mut Store<MemoryJournal>) -> Fx {
    let text = |x: &str| props(&[("text", json!(x))]);
    let old = create(s, "rule", text("use tabs"));
    let new = create(s, "rule", text("use spaces"));
    let tip = create(s, "guidance", text("4 spaces in Rust"));
    s.apply(
        &ns(),
        vec![
            label(old, "scope:repo"),
            label(old, "strength:must"),
            label(new, "scope:repo"),
        ],
    )
    .unwrap();
    BTreeMap::from([("old", old), ("new", new), ("tip", tip)])
}

#[test]
fn appspec_guidance_app_loads() {
    let spec = AppSpec::from_toml(GUIDANCE).unwrap();
    assert_eq!(spec.app.name, "guidance");
    assert!(spec.blocking_edge_types().is_empty());
    assert_eq!(spec.kind("rule").unwrap().initial_status(), "active");
    assert!(spec.label_set("scope").unwrap().exclusive);
}

#[test]
fn appspec_guidance_app_mutation_table() {
    let cases: Vec<Case> = vec![
        (
            "create rule with text",
            |_| vec![Mutation::create("rule", props(&[("text", json!("x"))]))],
            Expect::Ok,
        ),
        (
            "create rule without text",
            |_| vec![Mutation::create("rule", Props::new())],
            Expect::Rule(RULE_MISSING_REQUIRED_PROP),
        ),
        (
            "create task: not a guidance kind",
            |_| vec![Mutation::create("task", props(&[("text", json!("x"))]))],
            Expect::Rule(RULE_UNKNOWN_KIND),
        ),
        (
            "supersede: edge new -> old and mark old superseded",
            |f| {
                vec![
                    edge(f["new"], f["old"], "supersedes", Props::new()),
                    set(f["old"], "status", json!("superseded")),
                ]
            },
            Expect::Ok,
        ),
        (
            "supersede may form a cycle (soft edge)",
            |f| {
                vec![
                    edge(f["new"], f["old"], "supersedes", Props::new()),
                    edge(f["old"], f["new"], "supersedes", Props::new()),
                ]
            },
            Expect::Ok,
        ),
        (
            "retire then reactivate",
            |f| {
                vec![
                    set(f["old"], "status", json!("retired")),
                    set(f["old"], "status", json!("active")),
                ]
            },
            Expect::Ok,
        ),
        (
            "retired -> superseded is illegal",
            |f| {
                vec![
                    set(f["old"], "status", json!("retired")),
                    set(f["old"], "status", json!("superseded")),
                ]
            },
            Expect::Rule(RULE_ILLEGAL_TRANSITION),
        ),
        (
            "rules are retired, not closed",
            |f| vec![close(f["old"])],
            Expect::Rule(RULE_UNKNOWN_STATUS),
        ),
        (
            "second scope",
            |f| vec![label(f["old"], "scope:global")],
            Expect::Rule(RULE_EXCLUSIVE_LABEL_SET),
        ),
        (
            "unknown scope value",
            |f| vec![label(f["tip"], "scope:planet")],
            Expect::Rule(RULE_UNKNOWN_LABEL_VALUE),
        ),
        (
            "strength on guidance is not applicable",
            |f| vec![label(f["tip"], "strength:should")],
            Expect::Rule(RULE_LABEL_SET_NOT_APPLICABLE),
        ),
        (
            "topics are non-exclusive",
            |f| {
                vec![
                    label(f["tip"], "topic:style"),
                    label(f["tip"], "topic:tooling"),
                ]
            },
            Expect::Ok,
        ),
        (
            "guidance elaborates rule",
            |f| vec![edge(f["tip"], f["new"], "elaborates", Props::new())],
            Expect::Ok,
        ),
        (
            "rule cannot elaborate",
            |f| vec![edge(f["new"], f["tip"], "elaborates", Props::new())],
            Expect::Rule(RULE_EDGE_KIND_NOT_ALLOWED),
        ),
        (
            "blocks is not a guidance edge type",
            |f| vec![edge(f["new"], f["old"], "blocks", Props::new())],
            Expect::Rule(RULE_UNKNOWN_EDGE_TYPE),
        ),
    ];
    let covered = run_table(GUIDANCE, guidance_fixture, cases);
    assert_eq!(covered.len(), 9, "{covered:?}");
}

/// Known R4 gap, pinned so ADR 0007 stays honest: the TOML validator does
/// not require a scope label, nor that a superseded node's status follows.
#[test]
fn appspec_guidance_app_inexpressible_rules_are_accepted() {
    let spec = AppSpec::from_toml(GUIDANCE).unwrap();
    let mut s = Store::new(MemoryJournal::new(), ReplicaId::new("r1")).with_appspec(spec);
    let f = guidance_fixture(&mut s);
    // Unscoped rule.
    create(&mut s, "rule", props(&[("text", json!("no scope"))]));
    // Superseded target left `active`; supersedes across kinds.
    s.apply(
        &ns(),
        vec![
            edge(f["new"], f["old"], "supersedes", Props::new()),
            edge(f["tip"], f["old"], "supersedes", Props::new()),
        ],
    )
    .unwrap();
    assert_eq!(
        AppSpec::effective_status(s.get(&f["old"]).unwrap()),
        "active"
    );
}

// ----------------------------------------------------------- provenance --

fn provenance_fixture(s: &mut Store<MemoryJournal>) -> Fx {
    let claim = create(
        s,
        "claim",
        props(&[("statement", json!("grite uses BLAKE2b event ids"))]),
    );
    let other = create(s, "claim", props(&[("statement", json!("ids are sha256"))]));
    let src = create(s, "source", props(&[("title", json!("grite docs"))]));
    let ev = create(s, "evidence", props(&[("summary", json!("read hash.rs"))]));
    s.apply(
        &ns(),
        vec![
            Mutation::ref_add(
                src,
                RefKind::Url,
                "https://example.com/grite",
                Some("cites".into()),
            ),
            label(ev, "evidence:observation"),
            edge(other, claim, "derived-from", Props::new()),
        ],
    )
    .unwrap();
    BTreeMap::from([("claim", claim), ("other", other), ("src", src), ("ev", ev)])
}

#[test]
fn appspec_provenance_app_loads() {
    let spec = AppSpec::from_toml(PROVENANCE).unwrap();
    assert_eq!(spec.app.name, "provenance");
    for e in ["supports", "refutes"] {
        assert_eq!(spec.edge_type(e).unwrap().required_props, ["confidence"]);
    }
    assert_eq!(spec.edge_type("cites").unwrap().to, ["source"]);
    assert_eq!(spec.kind("claim").unwrap().initial_status(), "proposed");
}

#[test]
fn appspec_provenance_app_mutation_table() {
    let cases: Vec<Case> = vec![
        (
            "create claim with statement",
            |_| {
                vec![Mutation::create(
                    "claim",
                    props(&[("statement", json!("x"))]),
                )]
            },
            Expect::Ok,
        ),
        (
            "create claim without statement",
            |_| vec![Mutation::create("claim", Props::new())],
            Expect::Rule(RULE_MISSING_REQUIRED_PROP),
        ),
        (
            "create fact: not a provenance kind",
            |_| vec![Mutation::create("fact", Props::new())],
            Expect::Rule(RULE_UNKNOWN_KIND),
        ),
        (
            "evidence supports claim with confidence",
            |f| vec![edge(f["ev"], f["claim"], "supports", conf(json!(0.8)))],
            Expect::Ok,
        ),
        (
            "evidence refutes claim with confidence",
            |f| vec![edge(f["ev"], f["other"], "refutes", conf(json!(0.4)))],
            Expect::Ok,
        ),
        (
            "supports without confidence",
            |f| vec![edge(f["ev"], f["claim"], "supports", Props::new())],
            Expect::Rule(RULE_MISSING_EDGE_PROP),
        ),
        (
            "refutes with null confidence",
            |f| vec![edge(f["ev"], f["claim"], "refutes", conf(Value::Null))],
            Expect::Rule(RULE_MISSING_EDGE_PROP),
        ),
        (
            "supports pointing at evidence",
            |f| vec![edge(f["claim"], f["ev"], "supports", conf(json!(0.5)))],
            Expect::Rule(RULE_EDGE_KIND_NOT_ALLOWED),
        ),
        (
            "source cannot support",
            |f| vec![edge(f["src"], f["claim"], "supports", conf(json!(0.5)))],
            Expect::Rule(RULE_EDGE_KIND_NOT_ALLOWED),
        ),
        (
            "claim cites source",
            |f| vec![edge(f["claim"], f["src"], "cites", Props::new())],
            Expect::Ok,
        ),
        (
            "cites must point at a source",
            |f| vec![edge(f["claim"], f["ev"], "cites", Props::new())],
            Expect::Rule(RULE_EDGE_KIND_NOT_ALLOWED),
        ),
        (
            "source gains a second ExternalRef",
            |f| {
                vec![Mutation::ref_add(
                    f["src"],
                    RefKind::Commit,
                    "abc123",
                    Some("cites".into()),
                )]
            },
            Expect::Ok,
        ),
        (
            "derived-from cycle rejected (blocking)",
            |f| vec![edge(f["claim"], f["other"], "derived-from", Props::new())],
            Expect::Code("conflict"),
        ),
        (
            "unknown relation qualifies",
            |f| vec![edge(f["ev"], f["claim"], "qualifies", conf(json!(0.5)))],
            Expect::Rule(RULE_UNKNOWN_EDGE_TYPE),
        ),
        (
            "claim proposed -> accepted",
            |f| vec![set(f["claim"], "status", json!("accepted"))],
            Expect::Ok,
        ),
        (
            "claim retracted -> accepted is illegal",
            |f| {
                vec![
                    set(f["claim"], "status", json!("retracted")),
                    set(f["claim"], "status", json!("accepted")),
                ]
            },
            Expect::Rule(RULE_ILLEGAL_TRANSITION),
        ),
        (
            "claims are retracted, not closed",
            |f| vec![close(f["claim"])],
            Expect::Rule(RULE_UNKNOWN_STATUS),
        ),
        (
            "second evidence type",
            |f| vec![label(f["ev"], "evidence:experiment")],
            Expect::Rule(RULE_EXCLUSIVE_LABEL_SET),
        ),
        (
            "evidence label on a claim",
            |f| vec![label(f["claim"], "evidence:observation")],
            Expect::Rule(RULE_LABEL_SET_NOT_APPLICABLE),
        ),
        (
            "unknown source type",
            |f| vec![label(f["src"], "source:rumour")],
            Expect::Rule(RULE_UNKNOWN_LABEL_VALUE),
        ),
    ];
    let covered = run_table(PROVENANCE, provenance_fixture, cases);
    assert_eq!(covered.len(), 10, "{covered:?}");
}

/// Known R4 gaps for provenance, pinned (ADR 0007 lists them and
/// `crates/pim-rules-probe` re-expresses them): the TOML validator accepts a
/// non-numeric or out-of-range confidence, a cites edge to a source with no
/// ExternalRef, one evidence both supporting and refuting one claim, and
/// accepting a claim that has no support.
#[test]
fn appspec_provenance_app_inexpressible_rules_are_accepted() {
    let spec = AppSpec::from_toml(PROVENANCE).unwrap();
    let mut s = Store::new(MemoryJournal::new(), ReplicaId::new("r1")).with_appspec(spec);
    let f = provenance_fixture(&mut s);
    let bare = create(&mut s, "source", props(&[("title", json!("no ref"))]));
    s.apply(
        &ns(),
        vec![
            edge(f["ev"], f["claim"], "supports", conf(json!("high"))),
            edge(f["ev"], f["other"], "supports", conf(json!(1.7))),
            edge(f["ev"], f["other"], "refutes", conf(json!(0.9))),
            edge(f["claim"], bare, "cites", Props::new()),
            set(f["other"], "status", json!("accepted")),
        ],
    )
    .unwrap();
}
