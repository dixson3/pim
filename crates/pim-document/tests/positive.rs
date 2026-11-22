//! Positive fixtures F-01..F-04 (ready-P1 rows) and G-08.

mod common;

use common::*;
use pim_core::model::canonical_json;
use pim_core::{NodeId, Op};
use pim_document::lower::StepKind;
use pim_document::{Code, Role, compile_definition, parse, read_envelope};
use serde_json::{Value, json};

fn canon(v: &Value) -> String {
    let mut s = String::new();
    canonical_json(v, &mut s);
    s
}

#[test]
fn f01_resolved_graph_matches_matrix() {
    let c = compile("valid/issue-plan.edn");
    let d = &c.definition;
    assert_eq!(d.namespace, "storage-plan");
    assert_eq!(d.app.name, "issue");
    assert_eq!(d.app.hash, ISSUE_HASH);
    assert!(!d.app.pinned);
    assert_eq!(d.id.as_deref(), Some("example-research-plan"));

    let nodes: Vec<(&str, &str)> = d
        .nodes
        .iter()
        .map(|n| (n.alias.as_str(), n.kind.as_str()))
        .collect();
    assert_eq!(
        nodes,
        [
            ("choose-engine", "epic"),
            ("decide", "task"),
            ("e1", "epic"),
            ("research", "task")
        ]
    );
    let props = |a: &str| Value::Object(d.node(a).unwrap().props.clone().into_iter().collect());
    assert_eq!(
        props("choose-engine"),
        json!({
        "title": "Choose a storage engine",
        "objective": "Pick a storage engine for the event log, with cited evidence.",
        "review_process": "planning-review",
        "criteria": [{"id": "c1", "text": "Decision cites the research report", "verified_by": ["decide"]}]})
    );
    assert_eq!(props("e1"), json!({"title": "Decide"}));
    assert_eq!(
        props("research"),
        json!({
        "title": "Research candidate engines", "status": "open", "process": "research",
        "params": {"question": "Which embedded storage engines suit an append-heavy event log?", "min_sources": 3}})
    );
    assert_eq!(
        props("decide"),
        json!({
        "title": "Write the decision record", "status": "open",
        "description": "Write a decision record grounded in the research report.",
        "executor": {"kind": "agent", "role": "worker"},
        "checks": [{"argv": ["test", "-s", "{artifacts}/decision.md"]}]})
    );
    // min_sources stays an integer and keeps its spelling (C1.7).
    assert!(d.node("research").unwrap().props["params"]["min_sources"].is_i64());

    let edges: Vec<(&str, &str, &str, &str)> = d
        .edges
        .iter()
        .map(|e| {
            (
                e.alias.as_str(),
                e.ty.as_str(),
                e.from.as_str(),
                e.to.as_str(),
            )
        })
        .collect();
    assert_eq!(
        edges,
        [
            ("decision-input", "blocks", "decide", "research"),
            ("membership-decide", "parent-child", "decide", "e1"),
            ("membership-e1", "parent-child", "e1", "choose-engine"),
            ("membership-research", "parent-child", "research", "e1"),
        ]
    );
    assert_eq!(d.edge("decision-input").unwrap().form, "depends-on");
    assert_eq!(d.edge("membership-e1").unwrap().form, "contains");
    assert!(d.refs.is_empty());
}

#[test]
fn f01_plan_is_the_13_step_canonical_order() {
    let c = compile("valid/issue-plan.edn");
    let plan = c.plan("planner");
    assert_eq!(plan.len(), 13);
    let steps: Vec<String> = plan
        .steps()
        .iter()
        .map(|s| {
            let k = match s.kind {
                StepKind::Create => "create",
                StepKind::LabelAdd => "label_add",
                StepKind::EdgeAdd => "edge_add",
                StepKind::RefAdd => "ref_add",
            };
            format!("{k} {} {}", s.detail, s.alias)
        })
        .collect();
    assert_eq!(
        steps,
        [
            "create epic choose-engine",
            "create task decide",
            "create epic e1",
            "create task research",
            "label_add pim-alias:choose-engine choose-engine",
            "label_add pim-alias:decide decide",
            "label_add priority:p1 decide",
            "label_add pim-alias:e1 e1",
            "label_add pim-alias:research research",
            "edge_add blocks decision-input",
            "edge_add parent-child membership-decide",
            "edge_add parent-child membership-e1",
            "edge_add parent-child membership-research",
        ]
    );
    // Stamps and actor.
    let creates = plan.create_mutations();
    for m in &creates {
        assert_eq!(m.by.as_ref().map(|a| a.as_str()), Some("planner"));
        let Op::Create { props, .. } = &m.op else {
            panic!()
        };
        assert_eq!(props["app"], json!("issue"));
        assert_eq!(props["app_hash"], json!(ISSUE_HASH));
    }
    // Symbolic endpoints: substitute fake ids (P2 uses predict_create_ids).
    let ids: Vec<NodeId> = (0..4u8).map(|i| NodeId::from_bytes([i + 1; 32])).collect();
    let muts = plan.mutations(&ids).unwrap();
    assert_eq!(muts.len(), 13);
    assert!(plan.mutations(&ids[..3]).is_err());
    let idx = |a: &str| plan.alias_index[a];
    assert_eq!(muts[6].target, Some(ids[idx("decide")]));
    assert_eq!(
        muts[6].op,
        Op::LabelAdd {
            label: "priority:p1".into()
        }
    );
    let Op::EdgeAdd(e) = &muts[9].op else {
        panic!()
    };
    assert_eq!(
        (e.from, e.to, e.ty.as_str()),
        (ids[idx("decide")], ids[idx("research")], "blocks")
    );
    assert_eq!(
        serde_json::to_value(&e.props).unwrap(),
        json!({"pim-alias": "decision-input", "reason": "Decision must cite the research"})
    );
    assert_eq!(muts[9].target, Some(ids[idx("decide")]));
    let Op::EdgeAdd(e) = &muts[12].op else {
        panic!()
    };
    assert_eq!((e.from, e.to), (ids[idx("research")], ids[idx("e1")]));
    assert_eq!(
        serde_json::to_value(&e.props).unwrap(),
        json!({"pim-alias": "membership-research"})
    );
    for m in &muts {
        assert_eq!(m.by.as_ref().map(|a| a.as_str()), Some("planner"));
    }
    // Spans point at the declaring form's opening paren.
    let s = plan.steps();
    assert_eq!(s[9].span.line_col(), (43, 5));
    assert_eq!(s[6].span.line_col(), (35, 5));
}

#[test]
fn f01_f02_f03_semantic_equal_source_different() {
    let a = compile("valid/issue-plan.edn");
    let b = compile("valid/issue-plan.generic.edn");
    let c = compile("valid/issue-plan.reformatted.edn");
    assert_eq!(a.semantic_hash, b.semantic_hash);
    assert_eq!(a.semantic_hash, c.semantic_hash);
    assert_eq!(canon(&a.semantic), canon(&b.semantic));
    assert_ne!(a.source_hash, b.source_hash);
    assert_ne!(a.source_hash, c.source_hash);
    assert_ne!(b.source_hash, c.source_hash);
    assert_eq!(a.semantic_hash.len(), 64);
    // Identical plans too (F-02/F-03 lowering identical to F-01).
    assert_eq!(
        a.plan("planner").create_mutations(),
        b.plan("planner").create_mutations()
    );
    let ids: Vec<NodeId> = (0..4u8).map(|i| NodeId::from_bytes([i; 32])).collect();
    assert_eq!(
        a.plan("planner").mutations(&ids).unwrap(),
        c.plan("planner").mutations(&ids).unwrap()
    );
    // Semantic form shape (ADR 0015).
    let s = &a.semantic;
    assert_eq!(s["format"], "pim/document");
    assert_eq!(s["app"], json!({"name": "issue"}));
    assert_eq!(s["nodes"][1]["labels"], json!(["priority:p1"]));
    assert_eq!(s["edges"][1]["props"], json!({}));
    assert!(s["nodes"][0]["props"].get("app").is_none());
}

#[test]
fn f03_discard_declares_nothing() {
    let c = compile("valid/issue-plan.reformatted.edn");
    assert!(c.definition.node("scratch").is_none());
    assert_eq!(c.definition.nodes.len(), 4);
}

#[test]
fn g08_noop_print_is_byte_identical() {
    for f in [
        "valid/issue-plan.edn",
        "valid/issue-plan.generic.edn",
        "valid/issue-plan.reformatted.edn",
        "valid/research-process.edn",
        "sketch/app-definition-issue.sketch.edn",
        "sketch/instance-issue-plan.sketch.edn",
    ] {
        let bytes = fixture(f);
        let cst = parse(&bytes).unwrap_or_else(|d| panic!("{f}: {d}"));
        assert_eq!(cst.print().as_bytes(), &bytes[..], "{f}");
    }
}

#[test]
fn f04_envelope_accepted_then_app_unresolved() {
    let bytes = fixture("valid/research-process.edn");
    let cst = parse(&bytes).unwrap();
    let env = read_envelope(&cst).unwrap();
    assert_eq!(env.role, Role::Definition);
    assert_eq!(env.body.len(), 1);
    assert_eq!(cst.head_symbol(env.body[0]), Some("namespace"));
    assert_eq!(
        cst.symbol(cst.children(env.body[0])[1]),
        Some("research-process")
    );
    let d = one_error("valid/research-process.edn");
    assert_eq!(d.code, Code::AppUnresolved);
    assert_eq!(d.line_col(), Some((8, 37)));
    assert_eq!(d.message, "app `process` is not in the catalog");
    // P6 (B-6 accepted): the embedded catalog now ships `process`, so F-04
    // resolves there (tests/process.rs pins the full row); the issue-only
    // catalog row above is unchanged.
    let c = compile_definition(&bytes, &pim_document::AppCatalog::embedded())
        .unwrap_or_else(|d| panic!("{d:#?}"));
    assert_eq!(c.definition.app.name, "process");
}

/// F-04 against the S-03 sketch (the P0 oracle's catalog): the measured
/// 38-step order and the sketch hash. The shipped-catalog row is in
/// tests/process.rs.
#[test]
fn f04_with_proposed_process_sketch_lowers_to_38_steps() {
    let cat = issue_catalog()
        .with(PROCESS_SKETCH_TOML.as_bytes())
        .unwrap();
    let c = compile_definition(&fixture("valid/research-process.edn"), &cat)
        .unwrap_or_else(|d| panic!("{d:#?}"));
    assert_eq!(
        c.definition.app.hash,
        "5d7efede743c92a5ff5bf12b70f62c23675df0190b3e059bf8a25024105203a7"
    );
    let plan = c.plan("planner");
    assert_eq!(
        (plan.creates.len(), plan.labels.len(), plan.edges.len()),
        (10, 10, 18)
    );
    let creates: Vec<&str> = plan.creates.iter().map(|c| c.alias.as_str()).collect();
    assert_eq!(
        creates,
        [
            "research",
            "research/assess",
            "research/critique",
            "research/end",
            "research/package",
            "research/refine",
            "research/retrieve",
            "research/start",
            "research/sufficient",
            "research/synthesize"
        ]
    );
    let edges: Vec<&str> = plan.edges.iter().map(|e| e.alias.as_str()).collect();
    let mut expect = vec![
        "research/assess#element-of",
        "research/critique#element-of",
        "research/end#element-of",
    ];
    let flows: Vec<String> = (1..=9).map(|i| format!("research/f{i}")).collect();
    expect.extend(flows.iter().map(String::as_str));
    expect.extend([
        "research/package#element-of",
        "research/refine#element-of",
        "research/retrieve#element-of",
        "research/start#element-of",
        "research/sufficient#element-of",
        "research/synthesize#element-of",
    ]);
    assert_eq!(edges, expect);
    let d = &c.definition;
    let f6 = d.edge("research/f6").unwrap();
    assert_eq!(
        (f6.from.as_str(), f6.to.as_str()),
        ("research/sufficient", "research/package")
    );
    assert_eq!(
        serde_json::to_value(&f6.props).unwrap(),
        json!({"outcome": "accept"})
    );
    let m = d.edge("research/start#element-of").unwrap();
    assert_eq!(
        (m.ty.as_str(), m.from.as_str(), m.to.as_str()),
        ("element-of", "research/start", "research")
    );
    assert_eq!(d.node("research/start").unwrap().kind, "start-event");
    assert_eq!(d.node("research").unwrap().kind, "process");
    assert_eq!(
        d.node("research/sufficient").unwrap().props["outcomes"],
        json!(["accept", "refine"])
    );
}

/// N-37 with the S-03 sketch: the vocabulary gives the exact
/// `unsupported_bpmn_construct` anchor (shipped-catalog row: tests/process.rs).
#[test]
fn n37_with_proposed_process_sketch() {
    let cat = issue_catalog()
        .with(PROCESS_SKETCH_TOML.as_bytes())
        .unwrap();
    let d = compile_definition(&fixture("invalid/process-parallel.edn"), &cat).unwrap_err();
    assert_eq!(d.len(), 1, "{d:#?}");
    assert_eq!(d[0].code, Code::UnsupportedBpmnConstruct);
    assert_eq!(d[0].line_col(), Some((7, 8)));
    assert_eq!(d[0].form.as_deref(), Some("parallel-gateway"));
}
