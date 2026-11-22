//! P6 (B-6 accepted): the shipped `process` app in the embedded catalog,
//! F-04 / N-36..N-38 under it, and C12 profile validation (one negative
//! case per rule, plus the unsupported register).

mod common;

use common::*;
use pim_document::{AppCatalog, Code, Diagnostic, app_hash, compile_definition, validate};
use serde_json::json;

const PROCESS_TOML: &str = include_str!("../../../apps/compat/process.toml");

fn shipped() -> AppCatalog {
    AppCatalog::embedded()
}

/// The shipped `process` hash: blake2b-256 of the TOML compiled from the
/// bundled `apps/process.app.edn`.
fn process_hash() -> String {
    let c = pim_document::compile_app_definition(
        pim_document::shipped_app("process").unwrap().edn.as_bytes(),
    )
    .unwrap();
    app_hash(c.toml.as_bytes())
}

fn errs(bytes: &[u8]) -> Vec<Diagnostic> {
    compile_definition(bytes, &shipped())
        .err()
        .unwrap_or_else(|| panic!("expected diagnostics"))
}

/// The source text a diagnostic is anchored on, from its start.
fn anchored<'a>(src: &'a str, d: &Diagnostic) -> &'a str {
    &src[d.span.expect("anchored").byte_start..]
}

#[test]
fn shipped_process_app_is_compiled_from_bundled_edn() {
    let c = shipped();
    let e = c
        .entries()
        .iter()
        .find(|e| e.name == "process" && !e.pinned_only)
        .expect("process shipped");
    // The entry is the canonical TOML compiled from apps/process.app.edn.
    // Revision 2 (ADR 0020) equals the pre-EDN TOML's AppSpec
    // (apps/compat/process.toml) except its version and `run` help.
    let mut old = pim_core::AppSpec::from_toml(PROCESS_TOML).unwrap();
    old.app.version = 2;
    old.commands[0].description = e.spec.commands[0].description.clone();
    assert_eq!(e.spec, old);
    assert_eq!(e.hash, process_hash());
    assert_ne!(e.hash, app_hash(PROCESS_TOML.as_bytes()));
    // Every element kind and run kind, and no readiness / no `ready` verb.
    for k in [
        "process",
        "start-event",
        "end-event",
        "task",
        "exclusive-gateway",
        "process-run",
        "occurrence",
        "attempt",
    ] {
        assert!(e.spec.kind(k).is_some(), "{k}");
    }
    assert!(
        e.spec.edge_types.iter().all(|t| !t.blocking),
        "non-blocking"
    );
    assert!(e.spec.commands.iter().all(|c| c.name != "ready"));
    let run = e.spec.commands.iter().find(|c| c.name == "run").unwrap();
    assert_eq!(run.builtin.as_deref(), Some("process"));
}

/// F-04 with the shipped catalog (ready-P6): 10 nodes, 18 edges, 10 alias
/// labels, the measured 38-step order, and C12 validation passes.
#[test]
fn f04_lowers_to_38_steps_under_the_shipped_catalog() {
    let bytes = fixture("valid/research-process.edn");
    assert!(validate(&bytes, &shipped()).is_empty());
    let c = compile_definition(&bytes, &shipped()).unwrap_or_else(|d| panic!("{d:#?}"));
    assert_eq!(c.definition.app.name, "process");
    assert_eq!(c.definition.app.hash, process_hash());
    let plan = c.plan("planner");
    assert_eq!(
        (plan.creates.len(), plan.labels.len(), plan.edges.len()),
        (10, 10, 18)
    );
    let mut order: Vec<String> = plan.creates.iter().map(|c| c.alias.clone()).collect();
    order.extend(plan.labels.iter().map(|l| l.label.clone()));
    order.extend(plan.edges.iter().map(|e| e.alias.clone()));
    let creates = [
        "research",
        "research/assess",
        "research/critique",
        "research/end",
        "research/package",
        "research/refine",
        "research/retrieve",
        "research/start",
        "research/sufficient",
        "research/synthesize",
    ];
    let mut expect: Vec<String> = creates.iter().map(|s| s.to_string()).collect();
    expect.extend(creates.iter().map(|a| format!("pim-alias:{a}")));
    expect.extend(
        [
            "research/assess#element-of",
            "research/critique#element-of",
            "research/end#element-of",
        ]
        .map(String::from),
    );
    expect.extend((1..=9).map(|i| format!("research/f{i}")));
    expect.extend(
        [
            "research/package#element-of",
            "research/refine#element-of",
            "research/retrieve#element-of",
            "research/start#element-of",
            "research/sufficient#element-of",
            "research/synthesize#element-of",
        ]
        .map(String::from),
    );
    assert_eq!(order, expect);
    assert_eq!(plan.steps().len(), 38);
    let flows = c
        .definition
        .edges
        .iter()
        .filter(|e| e.ty == "sequence-flow")
        .count();
    assert_eq!(flows, 9);
    assert_eq!(
        serde_json::to_value(&c.definition.edge("research/f7").unwrap().props).unwrap(),
        json!({"outcome": "refine"})
    );
}

#[test]
fn n36_cycle_is_process_cycle_unsupported_before_apply() {
    let src = fixture_str("invalid/process-cycle.edn");
    let d = errs(src.as_bytes());
    assert_eq!(d.len(), 1, "{d:#?}");
    assert_eq!(d[0].code, Code::InvalidProcess);
    assert_eq!(d[0].rule.as_deref(), Some("process_cycle_unsupported"));
    assert_eq!(d[0].line_col(), Some((12, 7)));
    assert_eq!(d[0].alias.as_deref(), Some("loop-demo/f3"));
    assert!(anchored(&src, &d[0]).starts_with("(sequence-flow f3"));
    // validate() reports the same.
    assert_eq!(validate(src.as_bytes(), &shipped()), d);
}

#[test]
fn n37_parallel_gateway_is_unsupported_bpmn_construct() {
    let d = errs(&fixture("invalid/process-parallel.edn"));
    assert_eq!(d.len(), 1, "{d:#?}");
    assert_eq!(d[0].code, Code::UnsupportedBpmnConstruct);
    assert_eq!(d[0].line_col(), Some((7, 8)));
    assert_eq!(d[0].form.as_deref(), Some("parallel-gateway"));
}

#[test]
fn n38_undeclared_outcome_at_the_outcome_value() {
    let src = fixture_str("invalid/process-undeclared-outcome.edn");
    let d = errs(src.as_bytes());
    assert_eq!(d.len(), 1, "{d:#?}");
    assert_eq!(d[0].code, Code::InvalidProcess);
    assert_eq!(d[0].rule.as_deref(), Some("undeclared_outcome"));
    assert_eq!(d[0].line_col(), Some((9, 45)));
    assert!(anchored(&src, &d[0]).starts_with(":middle"));
    assert_eq!(d[0].alias.as_deref(), Some("route/f2"));
}

const EXEC: &str = "{:kind :agent :role \"w\"}";

/// A one-process definition with `body` inside `(process p ...)`.
fn process_doc(body: &str) -> String {
    format!(
        "(pim {{:format :pim/document :version 1 :role :definition}}\n  (namespace pp {{:app process}}\n    (process p {{:title \"P\"}}\n{body})))\n"
    )
}

/// The valid base: start -> a -> g; g -x-> b -> end; g -y-> end.
fn base_body() -> String {
    format!(
        "      (start s)
      (task a {{:title \"A\" :executor {EXEC}}})
      (exclusive-gateway g {{:title \"G\" :outcomes [:x :y] :default :x}})
      (task b {{:title \"B\" :executor {EXEC}}})
      (end e)
      (sequence-flow f1 s a)
      (sequence-flow f2 a g)
      (sequence-flow f3 g b {{:outcome :x}})
      (sequence-flow f4 g e {{:outcome :y}})
      (sequence-flow f5 b e)"
    )
}

#[test]
fn base_process_is_valid() {
    let doc = process_doc(&base_body());
    compile_definition(doc.as_bytes(), &shipped()).unwrap_or_else(|d| panic!("{d:#?}"));
}

/// (rule, code, edit of the base body, expected anchor prefix).
fn rule_cases() -> Vec<(&'static str, Code, String, &'static str)> {
    let base = base_body();
    let ip = Code::InvalidProcess;
    vec![
        (
            "missing_executor",
            ip,
            base.replace(
                &format!("(task b {{:title \"B\" :executor {EXEC}}})"),
                "(task b {:title \"B\"})",
            ),
            "(task b",
        ),
        (
            "invalid_outcomes",
            ip,
            base.replace(":outcomes [:x :y] :default :x", ":outcomes [:x :y :x]"),
            "[:x :y :x]",
        ),
        (
            "undeclared_default",
            ip,
            base.replace(":default :x", ":default :z"),
            ":z",
        ),
        (
            "start_event_count",
            ip,
            base.replace("(start s)", "(start s)\n      (start s2)")
                + "\n      (sequence-flow f6 s2 e)",
            "(start s2",
        ),
        (
            "success_end_count",
            ip,
            base.replace("(end e)", "(end e {:result :exception})"),
            "(end e",
        ),
        (
            "invalid_end_result",
            ip,
            base.replace("(end e)", "(end e {:result :maybe})"),
            ":maybe",
        ),
        (
            "invalid_outputs",
            ip,
            base.replace("(end e)", "(end e {:outputs {:report :text}})"),
            "{:report",
        ),
        (
            "unknown_output_source",
            ip,
            base.replace("(end e)", "(end e {:outputs {:report {:type :string :from :zz}}})"),
            "{:report",
        ),
        (
            "error_end_count",
            ip,
            base.replace(
                "(end e)",
                "(end e)\n      (end x1 {:result :exception})\n      (end x2 {:result :exception})",
            ),
            "(end x2",
        ),
        (
            "missing_outcome",
            ip,
            base.replace("(sequence-flow f3 g b {:outcome :x})", "(sequence-flow f3 g b)"),
            "(sequence-flow f3",
        ),
        (
            "undeclared_outcome",
            ip,
            base.replace("{:outcome :y}", "{:outcome :w}"),
            ":w",
        ),
        (
            "duplicate_outcome",
            ip,
            base.replace("{:outcome :y}", "{:outcome :x}"),
            ":x}",
        ),
        (
            "unexpected_outcome",
            ip,
            base.replace("(sequence-flow f5 b e)", "(sequence-flow f5 b e {:outcome :x})"),
            ":x}",
        ),
        (
            "implicit_parallel_split",
            Code::UnsupportedBpmnConstruct,
            base.replace("(sequence-flow f2 a g)", "(sequence-flow f2 a g)\n      (sequence-flow f2b a e)"),
            "(sequence-flow f2b",
        ),
        (
            "unreachable_element",
            ip,
            base.clone()
                + &format!("\n      (task c {{:title \"C\" :executor {EXEC}}})\n      (sequence-flow f6 c e)"),
            "(task c",
        ),
        (
            "cannot_reach_end",
            ip,
            base.replace(":outcomes [:x :y]", ":outcomes [:x :y :z]")
                + &format!(
                    "\n      (task c {{:title \"C\" :executor {EXEC}}})\n      (sequence-flow f6 g c {{:outcome :z}})"
                ),
            "(task c",
        ),
        (
            "process_cycle_unsupported",
            ip,
            base.replace("(sequence-flow f5 b e)", "(sequence-flow f5 b e)\n      (sequence-flow f6 b a)")
                // b now has two outflows; keep the split out of the picture.
                .replace("(sequence-flow f5 b e)", "(sequence-flow f5 b g2)")
                .replace("(end e)", "(end e)\n      (exclusive-gateway g2 {:title \"G2\" :outcomes [:done]})\n      (sequence-flow f7 g2 e {:outcome :done})")
                .replace("(sequence-flow f6 b a)", "(sequence-flow f6 g2 a {:outcome :again})")
                .replace(":outcomes [:done]", ":outcomes [:done :again]"),
            "(sequence-flow f6",
        ),
    ]
}

#[test]
fn one_negative_case_per_c12_rule() {
    for (rule, code, body, anchor) in rule_cases() {
        let src = process_doc(&body);
        let d = errs(src.as_bytes());
        let hit: Vec<&Diagnostic> = d
            .iter()
            .filter(|x| x.rule.as_deref() == Some(rule))
            .collect();
        assert_eq!(hit.len(), 1, "{rule}: {d:#?}");
        assert_eq!(hit[0].code, code, "{rule}");
        assert!(
            anchored(&src, hit[0]).starts_with(anchor),
            "{rule}: anchored at {:?}",
            &anchored(&src, hit[0])[..20.min(anchored(&src, hit[0]).len())]
        );
        assert_eq!(d.len(), 1, "{rule}: only this rule fires: {d:#?}");
    }
}

#[test]
fn start_count_zero_and_flows_into_start_or_out_of_end() {
    // No start at all: anchored at the process form.
    let body = base_body()
        .replace("      (start s)\n", "")
        .replace("      (sequence-flow f1 s a)\n", "");
    let src = process_doc(&body);
    let d = errs(src.as_bytes());
    let r: Vec<_> = d.iter().map(|x| x.rule.as_deref().unwrap()).collect();
    assert_eq!(r, ["start_event_count"], "{d:#?}");
    assert!(anchored(&src, &d[0]).starts_with("(process p"));

    // A flow into the start (also closes a cycle; both are reported on
    // that flow).
    let src = process_doc(&base_body().replace(
        "(sequence-flow f5 b e)",
        "(sequence-flow f5 b e)\n      (sequence-flow f0 g s {:outcome :y})",
    ));
    let d = errs(src.as_bytes());
    let rules: std::collections::BTreeSet<_> = d.iter().map(|x| x.rule.clone().unwrap()).collect();
    assert!(rules.contains("flow_into_start"), "{d:#?}");
    let into = d
        .iter()
        .find(|x| x.rule.as_deref() == Some("flow_into_start"))
        .unwrap();
    assert!(anchored(&src, into).starts_with("(sequence-flow f0"));

    // A flow out of the end.
    let src = process_doc(&base_body().replace(
        "(sequence-flow f5 b e)",
        "(sequence-flow f5 b e)\n      (sequence-flow f9 e b)",
    ));
    let d = errs(src.as_bytes());
    let out = d
        .iter()
        .find(|x| x.rule.as_deref() == Some("flow_out_of_end"))
        .unwrap_or_else(|| panic!("{d:#?}"));
    assert_eq!(out.code, Code::InvalidProcess);
    assert!(anchored(&src, out).starts_with("(sequence-flow f9"));
}

#[test]
fn ambiguous_join_mirrors_momotron() {
    // g1 -p-> a -> g2 -x-> c; g2 -y-> d; g1 -q-> b -> c: `c` is conditional
    // on g2 but is also joined from `b`, outside g2's branches.
    let body = format!(
        "      (start s)
      (exclusive-gateway g1 {{:title \"G1\" :outcomes [:p :q]}})
      (task a {{:title \"A\" :executor {EXEC}}})
      (task b {{:title \"B\" :executor {EXEC}}})
      (exclusive-gateway g2 {{:title \"G2\" :outcomes [:x :y]}})
      (task c {{:title \"C\" :executor {EXEC}}})
      (task d {{:title \"D\" :executor {EXEC}}})
      (end e)
      (sequence-flow f1 s g1)
      (sequence-flow f2 g1 a {{:outcome :p}})
      (sequence-flow f3 g1 b {{:outcome :q}})
      (sequence-flow f4 a g2)
      (sequence-flow f5 g2 c {{:outcome :x}})
      (sequence-flow f6 g2 d {{:outcome :y}})
      (sequence-flow f7 b c)
      (sequence-flow f8 c e)
      (sequence-flow f9 d e)"
    );
    let src = process_doc(&body);
    let d = errs(src.as_bytes());
    assert_eq!(d.len(), 1, "{d:#?}");
    assert_eq!(d[0].rule.as_deref(), Some("ambiguous_join"));
    assert!(anchored(&src, &d[0]).starts_with("(sequence-flow f7"));
}

#[test]
fn definition_level_rules() {
    // An element outside any process scope.
    let src = format!(
        "(pim {{:format :pim/document :version 1 :role :definition}}\n  (namespace pp {{:app process}}\n    (task loose {{:title \"L\" :executor {EXEC}}})\n    (process p {{:title \"P\"}}\n{})))\n",
        base_body()
    );
    let d = errs(src.as_bytes());
    assert_eq!(d.len(), 1, "{d:#?}");
    assert_eq!(d[0].rule.as_deref(), Some("element_outside_process"));
    assert!(anchored(&src, &d[0]).starts_with("(task loose"));

    // A flow between two processes.
    let src = format!(
        "(pim {{:format :pim/document :version 1 :role :definition}}\n  (namespace pp {{:app process}}\n    (process p {{:title \"P\"}}\n{})\n    (process q {{:title \"Q\"}}\n{})\n    (sequence-flow x p/a q/b)))\n",
        base_body(),
        base_body()
    );
    let d = errs(src.as_bytes());
    assert!(
        d.iter()
            .any(|x| x.rule.as_deref() == Some("cross_process_flow")
                && anchored(&src, x).starts_with("(sequence-flow x")),
        "{d:#?}"
    );

    // Run state in a definition.
    let src = process_doc(&(base_body() + "\n      (occurrence o {:element \"s\"})"));
    let d = errs(src.as_bytes());
    assert_eq!(d.len(), 1, "{d:#?}");
    assert_eq!(d[0].rule.as_deref(), Some("run_state_in_definition"));
    assert!(anchored(&src, &d[0]).starts_with("(occurrence o"));
}

/// Every name in the C12 unsupported register that has a form gets
/// `unsupported_bpmn_construct` naming it, never `unknown_form`.
#[test]
fn unsupported_register_sample() {
    for name in [
        "parallel-gateway",
        "inclusive-gateway",
        "event-based-gateway",
        "sub-process",
        "subprocess",
        "call-activity",
        "gate",
        "multi-instance",
        "loop",
        "timer-event",
        "message-event",
        "boundary-event",
        "data-object",
        "message-flow",
        "lane",
        "pool",
    ] {
        let src = process_doc(&(base_body() + &format!("\n      ({name} z)")));
        let d = errs(src.as_bytes());
        assert_eq!(d.len(), 1, "{name}: {d:#?}");
        assert_eq!(d[0].code, Code::UnsupportedBpmnConstruct, "{name}");
        assert_eq!(d[0].form.as_deref(), Some(name));
        assert!(anchored(&src, &d[0]).starts_with(name), "{name}");
    }
}

/// The issue app is unaffected: no process validation on its definitions.
#[test]
fn issue_definitions_are_not_process_validated() {
    compile_definition(&fixture("valid/issue-plan.edn"), &shipped()).unwrap();
    compile_definition(&fixture("valid/issue-plan.edn"), &issue_catalog()).unwrap();
}

#[test]
fn process_graph_check_is_span_free() {
    use pim_document::process::{Element, ElementKind, Flow, ProcessGraph, check};
    let el = |key: &str, kind| Element {
        key: key.into(),
        kind,
        props: [("executor".to_string(), json!({"kind": "agent"}))].into(),
    };
    let g = ProcessGraph {
        process: "p".into(),
        elements: vec![
            el("s", ElementKind::Start),
            el("a", ElementKind::Task),
            el("e", ElementKind::End),
        ],
        flows: vec![
            Flow {
                key: "f1".into(),
                from: 0,
                to: 1,
                outcome: None,
            },
            Flow {
                key: "f2".into(),
                from: 1,
                to: 2,
                outcome: None,
            },
        ],
    };
    assert!(check(&g).is_empty());
    assert_eq!(g.topo(), Some(vec![0, 1, 2]));
}

/// Correction 1: `rework.max_cycles` must be a non-negative integer (the
/// reviewer's probe: `-1`, and `"two"`).
#[test]
fn invalid_rework_budget() {
    let f04 = fixture_str("valid/research-process.edn");
    for bad in ["-1", "\"two\"", "1.5"] {
        let src = f04.replacen(
            ":rework {:max_cycles 2}",
            &format!(":rework {{:max_cycles {bad}}}"),
            1,
        );
        let d = errs(src.as_bytes());
        assert_eq!(d.len(), 1, "{bad}: {d:#?}");
        assert_eq!(d[0].code, Code::InvalidProcess);
        assert_eq!(d[0].rule.as_deref(), Some("invalid_rework"), "{bad}");
        assert_eq!(d[0].alias.as_deref(), Some("research/retrieve"));
        assert!(anchored(&src, &d[0]).starts_with("{:max_cycles"), "{bad}");
    }
    // A rework that is not a map.
    let src = f04.replacen(":rework {:max_cycles 2}", ":rework 2", 1);
    let d = errs(src.as_bytes());
    assert_eq!(d[0].rule.as_deref(), Some("invalid_rework"));
    // Zero is a valid budget (no retry).
    let src = f04.replacen(":rework {:max_cycles 2}", ":rework {:max_cycles 0}", 1);
    compile_definition(src.as_bytes(), &shipped()).unwrap();
}

/// `:repeat` (ADR 0018) is checked at compile time: a map with only
/// `:max_rounds` (a positive integer) and `:independent` (a boolean).
#[test]
fn invalid_repeat_declaration() {
    let f04 = fixture_str("valid/research-process.edn");
    let with = |r: &str| {
        f04.replacen(
            ":rework {:max_cycles 2}",
            &format!(":rework {{:max_cycles 2}} :repeat {r}"),
            1,
        )
    };
    for bad in [
        "{:max_rounds 0}",
        "{:max_rounds -1}",
        "{:max_rounds \"many\"}",
        "{:independent \"yes\"}",
        "{:max_rounds 2 :bogus 1}",
        "3",
    ] {
        let src = with(bad);
        let d = errs(src.as_bytes());
        assert_eq!(d.len(), 1, "{bad}: {d:#?}");
        assert_eq!(d[0].code, Code::InvalidProcess);
        assert_eq!(d[0].rule.as_deref(), Some("invalid_repeat"), "{bad}");
        assert_eq!(d[0].alias.as_deref(), Some("research/retrieve"));
    }
    for good in [
        "{:max_rounds 3 :independent true}",
        "{:independent false}",
        "{}",
    ] {
        compile_definition(with(good).as_bytes(), &shipped()).unwrap();
    }
}

/// Correction 1: an implicit split is anchored on the outflow declared
/// later in the source, with the other as `related`, whatever the alias
/// order.
#[test]
fn implicit_split_anchors_on_the_later_declaration() {
    // `zz` is declared first but sorts after `f2`.
    let body = base_body().replace(
        "(sequence-flow f2 a g)",
        "(sequence-flow zz a e)\n      (sequence-flow f2 a g)",
    );
    let src = process_doc(&body);
    let d = errs(src.as_bytes());
    assert_eq!(d.len(), 1, "{d:#?}");
    assert_eq!(d[0].rule.as_deref(), Some("implicit_parallel_split"));
    assert!(
        anchored(&src, &d[0]).starts_with("(sequence-flow f2 "),
        "{d:#?}"
    );
    assert_eq!(d[0].related.len(), 1);
    let r = d[0].related[0].span.byte_start;
    assert!(src[r..].starts_with("(sequence-flow zz"));
}

/// ADR 0017: several ends, each `:success` (default) or `:exception`; an
/// exception end without inflows is the error end and is exempt from
/// reachability; success ends may declare an output contract.
#[test]
fn end_results_error_end_and_output_contracts() {
    let body = base_body()
        .replace(
            "(end e)",
            "(end e {:outputs {:report :string :pages {:type :integer :required false :from :b}}})\n      (end rejected {:result :exception})\n      (end failed {:result :exception})",
        )
        .replace("(sequence-flow f4 g e {:outcome :y})", "(sequence-flow f4 g rejected {:outcome :y})");
    let doc = process_doc(&body);
    let c = compile_definition(doc.as_bytes(), &shipped()).unwrap_or_else(|d| panic!("{d:#?}"));
    assert!(!c.definition.nodes.is_empty());
    // Two exception ends without inflows: only one error end is allowed.
    let doc = process_doc(&base_body().replace(
        "(end e)",
        "(end e)\n      (end x1 {:result :exception})\n      (end x2 {:result :exception})",
    ));
    let r: Vec<_> = errs(doc.as_bytes())
        .iter()
        .map(|d| d.rule.clone().unwrap())
        .collect();
    assert_eq!(r, ["error_end_count"]);
    // Outputs on an exception end are refused.
    let doc = process_doc(&base_body().replace(
        "(end e)",
        "(end e)\n      (end x1 {:result :exception :outputs {:r :string}})",
    ));
    let r: Vec<_> = errs(doc.as_bytes())
        .iter()
        .map(|d| d.rule.clone().unwrap())
        .collect();
    assert_eq!(r, ["invalid_outputs"]);
}
