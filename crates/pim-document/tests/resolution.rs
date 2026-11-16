//! Resolution diagnostics: completeness (§D), placeholder cascades, scope
//! lookups (correction 1, items 1, 2, 5, 8).

mod common;

use common::*;
use pim_document::{AppCatalog, Code, Diagnostic, compile_definition};
use std::time::Instant;

fn doc(app: &str, body: &str) -> String {
    format!(
        "(pim {{:format :pim/document :version 1 :role :definition}}\n  (namespace p {{:app {app}}}\n{body}))"
    )
}

fn diags(cat: &AppCatalog, app: &str, body: &str) -> Vec<Diagnostic> {
    compile_definition(doc(app, body).as_bytes(), cat)
        .err()
        .unwrap_or_default()
}

fn issue(body: &str) -> Vec<(Code, Option<String>)> {
    diags(&issue_catalog(), "issue", body)
        .into_iter()
        .map(|d| (d.code, d.alias))
        .collect()
}

fn missing() -> (Code, Option<String>) {
    (Code::UnresolvedReference, Some("missing".into()))
}

// Item 1: a refused edge, label or ref still resolves its references.

#[test]
fn refused_edge_bad_type_still_resolves_endpoints() {
    assert_eq!(
        issue("(task a {:title \"A\"}) (edge e \"\" a missing)"),
        [(Code::BadArgument, None), missing()]
    );
}

#[test]
fn refused_edge_reserved_prop_still_resolves_endpoints() {
    assert_eq!(
        issue("(task a {:title \"A\"}) (edge e :blocks a missing {:pim-alias \"x\"})"),
        // Sorted by position: `missing` precedes the props map.
        [missing(), (Code::ReservedProperty, None)]
    );
}

#[test]
fn refused_edge_duplicate_alias_still_resolves_endpoints() {
    assert_eq!(
        issue("(task a {:title \"A\"}) (edge a :blocks a missing)"),
        [(Code::DuplicateAlias, Some("a".into())), missing()]
    );
}

#[test]
fn refused_label_and_ref_still_resolve_targets() {
    assert_eq!(
        issue("(label missing \"\")"),
        [missing(), (Code::BadArgument, None)]
    );
    assert_eq!(
        issue("(ref missing :nope \"x\")"),
        [missing(), (Code::BadArgument, None)]
    );
}

// Item 2: placeholders are order-independent and never beat a real
// declaration.

fn codes(body: &str) -> Vec<Code> {
    issue(body).into_iter().map(|d| d.0).collect()
}

#[test]
fn placeholder_never_blocks_a_real_declaration() {
    assert_eq!(codes("(story a) (task a)"), [Code::UnknownForm]);
    assert_eq!(codes("(task a) (story a)"), [Code::UnknownForm]);
    assert_eq!(codes("(task a 1 2) (task a)"), [Code::BadArity]);
    assert_eq!(codes("(task a) (task a 1 2)"), [Code::BadArity]);
    assert_eq!(codes("(namespace a) (task a)"), [Code::FormNotAllowedHere]);
}

#[test]
fn real_declaration_wins_in_either_order() {
    // `a` is really an edge, so labelling it is `bad_argument` whether the
    // refused `(story a)` comes before or after it.
    let before = issue("(story a) (edge a :related b b) (task b) (label a \"x\")");
    let after = issue("(edge a :related b b) (story a) (task b) (label a \"x\")");
    let c = |v: &[(Code, Option<String>)]| v.iter().map(|d| d.0).collect::<Vec<_>>();
    assert_eq!(c(&before), [Code::UnknownForm, Code::BadArgument]);
    assert_eq!(c(&after), [Code::UnknownForm, Code::BadArgument]);
}

#[test]
fn refused_forms_do_not_cascade() {
    for body in [
        "(story a) (task b) (depends-on d b a)",
        "(task a 1 2) (task b) (depends-on d b a)",
        "(namespace a) (task b) (depends-on d b a)",
        "(depends-on a b) (task b) (label a \"x\")",
    ] {
        assert_eq!(codes(body).len(), 1, "{body}: {:?}", issue(body));
    }
}

// Item 5: `S/A` lookups are indexed; duplicate scopes do not cascade.

fn process_catalog() -> AppCatalog {
    issue_catalog()
        .with(PROCESS_SKETCH_TOML.as_bytes())
        .unwrap()
}

#[test]
fn duplicate_scope_does_not_cascade() {
    let d = diags(
        &process_catalog(),
        "process",
        "(process s {:title \"t\"} (start a) (end b) (sequence-flow f a b))\n\
         (process s {:title \"u\"} (start c))\n\
         (sequence-flow g s/c s/a)",
    );
    assert_eq!(d.len(), 1, "{d:#?}");
    assert_eq!(d[0].code, Code::DuplicateAlias);
    assert_eq!(d[0].line_col(), Some((4, 10)));
}

fn scopes_doc(n: usize) -> String {
    let mut body = String::new();
    for i in 0..n {
        body.push_str(&format!(
            "(process s{i} {{:title \"t\"}} (start x) (end y))\n(sequence-flow f{i} s{i}/x s{i}/y)\n"
        ));
    }
    doc("process", &body)
}

#[test]
fn qualified_lookup_scales_linearly() {
    let cat = process_catalog();
    let time = |n: usize| {
        let s = scopes_doc(n);
        let t = Instant::now();
        let c = compile_definition(s.as_bytes(), &cat).unwrap();
        // Each scope is a minimal valid C12 process (P6 profile validation
        // runs on every compile): process + start + end.
        assert_eq!(c.definition.nodes.len(), 3 * n);
        t.elapsed().as_secs_f64()
    };
    time(200); // warm up
    let small = time(2_000);
    let large = time(20_000);
    // Linear work gives ~10x; the former quadratic lookup gave ~100x.
    assert!(large / small < 30.0, "2k: {small:.3}s, 20k: {large:.3}s");
}

// Item 8: file-like app names are locators.

#[test]
fn file_like_app_names_are_locators() {
    for app in [
        "\"issue.toml\"",
        "issue.edn",
        "\"apps/issue\"",
        "\"issue.pim\"",
    ] {
        let d = diags(&issue_catalog(), app, "(task a)");
        assert_eq!(d.len(), 1, "{app}");
        assert_eq!(d[0].code, Code::AppLocatorUnsupported, "{app}");
    }
}
