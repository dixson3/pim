use std::collections::BTreeMap;
use std::path::PathBuf;

use pim_formula::{Error, Formula, Parsed};

fn fixture(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures")
        .join(name)
}

fn vars(pairs: &[(&str, &str)]) -> BTreeMap<String, String> {
    pairs
        .iter()
        .map(|(k, v)| (k.to_string(), v.to_string()))
        .collect()
}

fn parse_ok(src: &str) -> Parsed {
    Formula::parse(src).expect("parse")
}

const MINIMAL: &str = r#"
formula = "mini"
description = "Minimal {{topic}} formula"
version = 1
type = "workflow"

[vars]
mode = "standard"

[vars.topic]
description = "Topic"
required = true

[vars.depth]
enum = ["shallow", "deep"]
default = "shallow"

[[steps]]
id = "gate"
title = "Begin: {{topic}}"
type = "gate"
[steps.gate]
type = "human"
approvers = ["operator"]

[[steps]]
id = "epic"
title = "Epic {{topic}}"
type = "epic"
needs = ["gate"]
labels = ["topic:{{topic}}", "mode:{{mode}}"]
[steps.metadata]
topic = "{{topic}}"
nested = { depth = "{{depth}}" }

[[steps.children]]
id = "iter"
title = "Iteration {{loop.index}} ({{i}}) of {{topic}}"
[steps.children.loop]
count = 3
var = "i"

[[steps.children]]
id = "deep-only"
title = "Deep pass"
condition = "depth == \"deep\""
needs = ["iter"]

[[steps]]
id = "wrap"
title = "Wrap up"
depends_on = ["epic"]
"#;

// --- fixtures -------------------------------------------------------------

#[test]
fn installed_plan_execute_formula_parses_and_validates() {
    let p = Formula::load(fixture("plan-execute.formula.toml")).unwrap();
    assert_eq!(p.formula.formula, "plan-execute");
    assert_eq!(p.formula.version, Some(1));
    assert_eq!(p.formula.r#type.as_deref(), Some("workflow"));
    assert!(p.formula.vars["objective"].required);
    assert_eq!(p.formula.steps.len(), 1);
    assert_eq!(p.formula.steps[0].gate.as_ref().unwrap().r#type, "human");
    // `phase` is a beads key outside the v1 subset: warned, not fatal.
    assert_eq!(p.warnings, vec!["unsupported key `phase` ignored"]);
    p.formula.validate().unwrap();
}

#[test]
fn installed_plan_investigate_formula_parses_and_validates() {
    let p = Formula::load(fixture("plan-investigate.formula.toml")).unwrap();
    assert_eq!(p.formula.formula, "plan-investigate");
    assert!(p.formula.steps.is_empty());
    assert_eq!(p.warnings.len(), 1);
    p.formula.validate().unwrap();
}

#[test]
fn yf_research_formula_parses_validates_and_hydrates() {
    let p = Formula::load(fixture("yf-research.formula.toml")).unwrap();
    p.formula.validate().unwrap();
    assert_eq!(
        p.formula.vars["mode"].r#enum.as_deref(),
        Some(&["quick", "standard", "deep", "ultradeep"].map(String::from)[..])
    );
    let h = p
        .formula
        .hydrate(&vars(&[
            ("topic", "cats"),
            ("research_dir", "docs/research/001"),
        ]))
        .unwrap();
    assert_eq!(h.steps[1].title, "Build tooling: cats");
    assert_eq!(h.flatten().len(), 7);
}

// --- model round trip -----------------------------------------------------

#[test]
fn minimal_formula_round_trips_through_toml() {
    let p = parse_ok(MINIMAL);
    assert!(p.warnings.is_empty(), "{:?}", p.warnings);
    let f = &p.formula;
    assert_eq!(f.vars["mode"].default.as_deref(), Some("standard"));
    assert!(f.vars["topic"].required);
    assert_eq!(f.steps[1].needs, vec!["gate"]);
    assert_eq!(
        f.steps[2].needs,
        vec!["epic"],
        "depends_on merged into needs"
    );
    assert!(f.steps[2].depends_on.is_empty());
    let l = f.steps[1].children[0].r#loop.as_ref().unwrap();
    assert_eq!(l.count, Some(3));
    assert_eq!(l.var.as_deref(), Some("i"));
    f.validate().unwrap();

    let text = f.to_toml().unwrap();
    let again = Formula::parse(&text).unwrap();
    assert_eq!(again.formula, *f);
    assert!(again.warnings.is_empty());
}

#[test]
fn loop_range_accepts_pair_and_dotted_string() {
    let a = parse_ok(
        "formula = \"a\"\n[[steps]]\nid = \"s\"\ntitle = \"t\"\n[steps.loop]\nrange = [2, 4]\n",
    );
    let b = parse_ok(
        "formula = \"a\"\n[[steps]]\nid = \"s\"\ntitle = \"t\"\n[steps.loop]\nrange = \"2..4\"\n",
    );
    assert_eq!(
        a.formula.steps[0].r#loop.as_ref().unwrap().range,
        Some((2, 4))
    );
    assert_eq!(a.formula.steps[0].r#loop, b.formula.steps[0].r#loop);
}

// --- warnings -------------------------------------------------------------

#[test]
fn unknown_keys_warn_but_do_not_fail() {
    let src = r#"
formula = "w"
extends = ["base"]
phase = "vapor"
[compose]
bond_points = []
[[advice]]
after = "x"
[vars.v]
pattern = "^a"
[[steps]]
id = "s"
title = "t"
notes = "n"
waits_for = "all-children"
expand = "exp-thing"
[steps.on_complete]
for_each = "output.items"
[steps.loop]
count = 1
until = "done"
max = 5
[steps.gate]
type = "human"
repo = "o/r"
[[steps.children]]
id = "c"
title = "c"
assignee = "me"
"#;
    let p = parse_ok(src);
    let w = p.warnings.join("\n");
    for key in [
        "`extends`",
        "`phase`",
        "`compose`",
        "`advice`",
        "`vars.v.pattern`",
        "`steps[0].notes`",
        "`steps[0].waits_for`",
        "`steps[0].expand`",
        "`steps[0].on_complete`",
        "`steps[0].loop.until`",
        "`steps[0].loop.max`",
        "`steps[0].gate.repo`",
        "`steps[0].children[0].assignee`",
    ] {
        assert!(w.contains(key), "missing warning for {key}: {w}");
    }
    assert_eq!(p.warnings.len(), 13);
}

#[test]
fn malformed_toml_is_a_parse_error() {
    assert!(matches!(Formula::parse("formula = "), Err(Error::Parse(_))));
    assert!(matches!(
        Formula::parse("description = \"no name\""),
        Err(Error::Parse(_))
    ));
}

// --- validation -----------------------------------------------------------

fn steps(body: &str) -> Formula {
    parse_ok(&format!("formula = \"v\"\n[vars]\nok = \"1\"\n{body}")).formula
}

#[test]
fn validate_duplicate_step_id_including_nested() {
    let f = steps(
        "[[steps]]\nid = \"a\"\ntitle = \"a\"\n[[steps.children]]\nid = \"a\"\ntitle = \"c\"\n",
    );
    assert!(matches!(f.validate(), Err(Error::DuplicateStepId(id)) if id == "a"));
}

#[test]
fn validate_unknown_need() {
    let f = steps("[[steps]]\nid = \"a\"\ntitle = \"a\"\nneeds = [\"nope\"]\n");
    assert!(matches!(
        f.validate(),
        Err(Error::UnknownNeed { step, needs }) if step == "a" && needs == "nope"
    ));
}

#[test]
fn validate_cycle() {
    let f = steps(
        "[[steps]]\nid = \"a\"\ntitle = \"a\"\nneeds = [\"b\"]\n\
         [[steps]]\nid = \"b\"\ntitle = \"b\"\nneeds = [\"c\"]\n\
         [[steps]]\nid = \"c\"\ntitle = \"c\"\nneeds = [\"a\"]\n",
    );
    assert!(matches!(f.validate(), Err(Error::Cycle(_))));
}

#[test]
fn validate_loop_count_and_range_both_set() {
    let f =
        steps("[[steps]]\nid = \"a\"\ntitle = \"a\"\n[steps.loop]\ncount = 2\nrange = [1, 2]\n");
    assert!(matches!(f.validate(), Err(Error::InvalidLoop { step, .. }) if step == "a"));
    let f = steps("[[steps]]\nid = \"a\"\ntitle = \"a\"\n[steps.loop]\nvar = \"i\"\n");
    assert!(matches!(f.validate(), Err(Error::InvalidLoop { .. })));
}

#[test]
fn validate_gate_type() {
    let f = steps("[[steps]]\nid = \"a\"\ntitle = \"a\"\n[steps.gate]\ntype = \"gh:run\"\n");
    assert!(matches!(
        f.validate(),
        Err(Error::InvalidGateType { gate_type, .. }) if gate_type == "gh:run"
    ));
    for t in ["human", "auto", "command", "timer", "external"] {
        steps(&format!(
            "[[steps]]\nid = \"a\"\ntitle = \"a\"\n[steps.gate]\ntype = \"{t}\"\n"
        ))
        .validate()
        .unwrap();
    }
}

#[test]
fn validate_undeclared_var_in_title_labels_metadata_description() {
    for field in [
        "title = \"{{missing}}\"",
        "title = \"t\"\ndescription = \"{{missing}}\"",
        "title = \"t\"\nlabels = [\"x:{{missing}}\"]",
        "title = \"t\"\n[steps.metadata]\nk = { deep = [\"{{missing}}\"] }",
        "title = \"t\"\ncondition = \"missing\"",
    ] {
        let f = steps(&format!("[[steps]]\nid = \"a\"\n{field}\n"));
        assert!(
            matches!(f.validate(), Err(Error::UndeclaredVar { name, .. }) if name == "missing"),
            "{field}"
        );
    }
    // loop.index and the loop var are implicitly declared inside the loop.
    steps("[[steps]]\nid = \"a\"\ntitle = \"{{loop.index}} {{i}} {{ok}}\"\n[steps.loop]\ncount = 2\nvar = \"i\"\n")
        .validate()
        .unwrap();
}

// --- hydrate --------------------------------------------------------------

#[test]
fn hydrate_substitutes_and_applies_defaults() {
    let f = parse_ok(MINIMAL).formula;
    let h = f.hydrate(&vars(&[("topic", "cats")])).unwrap();
    assert_eq!(h.steps[0].title, "Begin: cats");
    assert_eq!(h.steps[1].labels, vec!["topic:cats", "mode:standard"]);
    assert_eq!(
        h.steps[1].metadata["topic"],
        toml::Value::String("cats".into())
    );
    assert_eq!(
        h.steps[1].metadata["nested"]["depth"],
        toml::Value::String("shallow".into())
    );
}

#[test]
fn hydrate_errors_on_missing_required_enum_violation_and_unexpected() {
    let f = parse_ok(MINIMAL).formula;
    assert!(matches!(f.hydrate(&vars(&[])), Err(Error::MissingVar(v)) if v == "topic"));
    assert!(matches!(
        f.hydrate(&vars(&[("topic", "t"), ("depth", "bottomless")])),
        Err(Error::EnumViolation { name, .. }) if name == "depth"
    ));
    assert!(matches!(
        f.hydrate(&vars(&[("topic", "t"), ("typo", "x")])),
        Err(Error::UnexpectedVar(v)) if v == "typo"
    ));
}

#[test]
fn hydrate_loop_count_three_yields_chained_steps() {
    let f = parse_ok(MINIMAL).formula;
    let h = f.hydrate(&vars(&[("topic", "cats")])).unwrap();
    let kids = &h.steps[1].children;
    // condition false → "deep-only" dropped; 3 loop iterations remain.
    assert_eq!(kids.len(), 3);
    assert_eq!(kids[0].id, "iter-1");
    assert_eq!(kids[0].title, "Iteration 1 (1) of cats");
    assert!(kids[0].needs.is_empty());
    assert_eq!(kids[1].needs, vec!["iter-1"]);
    assert_eq!(kids[2].id, "iter-3");
    assert_eq!(kids[2].needs, vec!["iter-2"]);
    assert_eq!(kids[2].title, "Iteration 3 (3) of cats");
    assert!(kids.iter().all(|k| k.r#loop.is_none()));
}

#[test]
fn hydrate_loop_range_binds_var_and_rewires_external_needs() {
    let f = steps(
        "[[steps]]\nid = \"a\"\ntitle = \"n={{n}}\"\n[steps.loop]\nrange = [5, 7]\nvar = \"n\"\n\
         [[steps]]\nid = \"b\"\ntitle = \"after\"\nneeds = [\"a\"]\n",
    );
    let h = f.hydrate(&vars(&[])).unwrap();
    let titles: Vec<_> = h.steps.iter().map(|s| s.title.as_str()).collect();
    assert_eq!(titles, vec!["n=5", "n=6", "n=7", "after"]);
    assert_eq!(h.steps[3].needs, vec!["a-3"]);
}

#[test]
fn hydrate_condition_true_keeps_step_and_dropped_needs_are_removed() {
    let f = parse_ok(MINIMAL).formula;
    let h = f
        .hydrate(&vars(&[("topic", "cats"), ("depth", "deep")]))
        .unwrap();
    let kids = &h.steps[1].children;
    assert_eq!(kids.len(), 4);
    assert_eq!(kids[3].id, "deep-only");
    assert_eq!(
        kids[3].needs,
        vec!["iter-3"],
        "need on loop id → last iteration"
    );

    let f = steps(
        "[[steps]]\nid = \"a\"\ntitle = \"a\"\ncondition = \"!ok\"\n\
         [[steps]]\nid = \"b\"\ntitle = \"b\"\nneeds = [\"a\"]\n",
    );
    let h = f.hydrate(&vars(&[])).unwrap();
    assert_eq!(h.steps.len(), 1);
    assert_eq!(h.steps[0].id, "b");
    assert!(h.steps[0].needs.is_empty());
}

#[test]
fn condition_forms() {
    use pim_formula::eval_condition;
    let v = vars(&[("m", "deep"), ("f", "false"), ("z", "0")]);
    assert_eq!(eval_condition("m == \"deep\"", &v), Some(true));
    assert_eq!(eval_condition("{{m}} == 'deep'", &v), Some(true));
    assert_eq!(eval_condition("m != deep", &v), Some(false));
    assert_eq!(eval_condition("m", &v), Some(true));
    assert_eq!(eval_condition("f", &v), Some(false));
    assert_eq!(eval_condition("!z", &v), Some(true));
    assert_eq!(eval_condition("absent", &v), Some(false));
    assert_eq!(eval_condition("a b c", &v), None);
}

// --- flatten / find -------------------------------------------------------

#[test]
fn flatten_is_pour_ready() {
    let f = parse_ok(MINIMAL).formula;
    let h = f.hydrate(&vars(&[("topic", "cats")])).unwrap();
    let flat = h.flatten();
    let ids: Vec<_> = flat.iter().map(|s| s.id.as_str()).collect();
    assert_eq!(
        ids,
        vec!["gate", "epic", "iter-1", "iter-2", "iter-3", "wrap"]
    );
    assert_eq!(flat[0].parent, None);
    assert_eq!(flat[2].parent.as_deref(), Some("epic"));
    assert!(flat.iter().all(|s| s.step.children.is_empty()));
    assert_eq!(flat[1].step.effective_type(), "epic");
    assert_eq!(flat[2].step.effective_type(), "task");
}

#[test]
fn find_searches_paths_in_order() {
    let dir = tempfile::tempdir().unwrap();
    let a = dir.path().join("a");
    let b = dir.path().join("b");
    std::fs::create_dir_all(&a).unwrap();
    std::fs::create_dir_all(&b).unwrap();
    std::fs::write(b.join("x.toml"), "formula = \"x\"\n").unwrap();
    std::fs::write(b.join("x.formula.toml"), "formula = \"x\"\n").unwrap();
    let paths = vec![a.clone(), b.clone()];
    assert_eq!(
        Formula::find("x", &paths).unwrap(),
        b.join("x.formula.toml")
    );
    std::fs::write(a.join("x.toml"), "formula = \"x\"\n").unwrap();
    assert_eq!(Formula::find("x", &paths).unwrap(), a.join("x.toml"));
    let err = Formula::find("y", &paths).unwrap_err();
    assert!(
        matches!(&err, Error::NotFound { name, searched } if name == "y" && searched.len() == 4)
    );
    let core: pim_core::Error = err.into();
    assert!(matches!(core, pim_core::Error::NotFound(_)));
    assert_eq!(
        Formula::default_search_paths()[0],
        PathBuf::from(".pim/formulas")
    );
}
