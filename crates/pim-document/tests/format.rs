//! C8.6 canonical definition export (`format_definition`, `pim doc format`):
//! semantic preservation, idempotence, layout goldens and exact refusals.

mod common;

use common::*;
use pim_document::{AppCatalog, Code, compile_definition, format_definition, parse};

/// The format inputs pin the historical `issue` hash, so they resolve
/// against the pre-EDN TOML documents (`apps/compat/*.toml`), not the EDN
/// defaults.
fn catalog() -> AppCatalog {
    compat_catalog()
}

fn fmt(bytes: &[u8]) -> Vec<u8> {
    format_definition(bytes, &catalog()).unwrap_or_else(|d| panic!("{d:#?}"))
}

fn hash(bytes: &[u8]) -> String {
    compile_definition(bytes, &catalog())
        .unwrap_or_else(|d| panic!("{d:#?}"))
        .semantic_hash
}

fn golden(name: &str) -> Vec<u8> {
    let p = format!("{}/tests/format/{name}", env!("CARGO_MANIFEST_DIR"));
    std::fs::read(&p).unwrap_or_else(|e| panic!("{p}: {e}"))
}

/// Every input of the preservation suite (fixture path under tests/fixtures).
const INPUTS: &[&str] = &[
    "valid/issue-plan.edn",
    "valid/issue-plan.generic.edn",
    "valid/issue-plan.reformatted.edn",
    "valid/research-process.edn",
    "../format/awkward.edn",
    "../format/process-scoped.edn",
];

#[test]
fn semantic_hash_is_preserved() {
    for f in INPUTS {
        let src = fixture(f);
        let out = fmt(&src);
        assert_eq!(hash(&src), hash(&out), "{f}");
        // The semantic form itself, not only its hash.
        let a = compile_definition(&src, &catalog()).unwrap();
        let b = compile_definition(&out, &catalog()).unwrap();
        assert_eq!(a.semantic, b.semantic, "{f}");
        // Header id / doc survive too (they are outside the semantic form).
        assert_eq!(a.definition.id, b.definition.id, "{f}");
        assert_eq!(a.definition.doc, b.definition.doc, "{f}");
        assert_eq!(a.definition.app.pinned, b.definition.app.pinned, "{f}");
    }
}

#[test]
fn format_is_idempotent() {
    for f in INPUTS {
        let once = fmt(&fixture(f));
        assert_eq!(fmt(&once), once, "{f}");
    }
}

#[test]
fn semantically_equal_documents_format_byte_identically() {
    let f01 = fmt(&fixture("valid/issue-plan.edn"));
    assert_eq!(fmt(&fixture("valid/issue-plan.generic.edn")), f01);
    assert_eq!(fmt(&fixture("valid/issue-plan.reformatted.edn")), f01);
}

#[test]
fn layout_goldens() {
    for (input, gold) in [
        ("valid/issue-plan.edn", "issue-plan.canonical.edn"),
        (
            "valid/research-process.edn",
            "research-process.canonical.edn",
        ),
        ("../format/awkward.edn", "awkward.canonical.edn"),
        (
            "../format/process-scoped.edn",
            "process-scoped.canonical.edn",
        ),
    ] {
        let out = fmt(&fixture(input));
        assert_eq!(
            String::from_utf8(out).unwrap(),
            String::from_utf8(golden(gold)).unwrap(),
            "{input}"
        );
    }
}

#[test]
fn layout_rules() {
    for f in INPUTS {
        let out = String::from_utf8(fmt(&fixture(f))).unwrap();
        assert!(out.ends_with("))\n") && !out.ends_with("\n\n"), "{f}");
        assert!(
            out.lines().all(|l| !l.trim_start().starts_with(';')),
            "{f}: comments are dropped"
        );
        let lines: Vec<&str> = out.lines().collect();
        assert!(lines[0].starts_with("(pim {:format :pim/document :version 1 :role :definition"));
        assert!(lines[1].starts_with("  (namespace "), "{f}");
        // Inside a scope form opened at 4 spaces (it has no closing paren
        // on its own line while its body follows).
        let mut in_scope = false;
        for l in &lines[2..] {
            let body = l.trim_start();
            let indent = l.len() - body.len();
            // Every declaration line opens one form at 4 (namespace body) or
            // 6 (scope body) spaces.
            assert!(body.starts_with('('), "{f}: {l}");
            match indent {
                4 => in_scope = body.starts_with("(process ") && !body.ends_with(')'),
                6 => assert!(in_scope, "{f}: element outside a scope: {l}"),
                _ => panic!("{f}: bad indentation: {l}"),
            }
        }
        // The output is a valid lossless document.
        assert_eq!(parse(out.as_bytes()).unwrap().print(), out);
    }
}

/// Canonical order (ADR 0014): within a scope, nodes, then labels, then edges, then refs,
/// each sorted.
#[test]
fn declaration_order_is_l3() {
    let out = String::from_utf8(fmt(&fixture("../format/awkward.edn"))).unwrap();
    let heads: Vec<&str> = out
        .lines()
        .skip(2)
        .map(|l| l.trim_start().split(' ').next().unwrap())
        .collect();
    let rank = |h: &str| match h {
        "(node" => 0,
        "(label" => 1,
        "(edge" => 2,
        "(ref" => 3,
        other => panic!("unexpected head {other}"),
    };
    let ranks: Vec<i32> = heads.iter().map(|h| rank(h)).collect();
    let mut sorted = ranks.clone();
    sorted.sort();
    assert_eq!(ranks, sorted);
}

#[test]
fn exact_numbers_survive() {
    let out = String::from_utf8(fmt(&fixture("../format/awkward.edn"))).unwrap();
    for n in [
        " 1.0 ",
        " -0.0 ",
        " 5e-324 ",
        " -9223372036854775808 ",
        " 9223372036854775807 ",
        " 1e+300 ",
        " 1000000000000000.0 ",
        " 1e+16]",
        "[1 ",
    ] {
        assert!(out.contains(n), "missing {n:?} in {out}");
    }
    // Integer vs float kind is preserved through the semantic form.
    let c = compile_definition(out.as_bytes(), &catalog()).unwrap();
    let b = &c.definition.node("zed").unwrap().props["b"];
    assert!(b[0].is_i64() && b[2].is_f64() && b[1].is_f64());
    assert!(b[1].as_f64().unwrap().is_sign_negative());
    assert_eq!(b[5].as_i64(), Some(i64::MIN));
    assert_eq!(b[4].as_f64(), Some(5e-324));
}

#[test]
fn refusals_keep_their_exact_codes() {
    let appdef = std::fs::read(format!(
        "{}/tests/appdef/issue.app.edn",
        env!("CARGO_MANIFEST_DIR")
    ))
    .unwrap();
    let instance = std::fs::read(format!(
        "{}/../pim-app/tests/fixtures/s02-instance-issue-plan.edn",
        env!("CARGO_MANIFEST_DIR")
    ))
    .unwrap();
    for (what, bytes, code) in [
        ("instance", instance, Code::RoleMismatch),
        ("app-definition", appdef, Code::RoleMismatch),
        (
            "malformed",
            fixture("invalid/unbalanced.edn"),
            compile_definition(&fixture("invalid/unbalanced.edn"), &catalog()).unwrap_err()[0].code,
        ),
        (
            "unresolved app",
            fixture("invalid/app-unresolved.edn"),
            Code::AppUnresolved,
        ),
        (
            "unresolved reference",
            fixture("invalid/unresolved-reference.edn"),
            Code::UnresolvedReference,
        ),
        (
            "set in props",
            fixture("invalid/set-in-props.edn"),
            Code::UnsupportedConstruct,
        ),
    ] {
        let got = format_definition(&bytes, &catalog()).unwrap_err();
        let want = compile_definition(&bytes, &catalog()).unwrap_err();
        assert_eq!(got, want, "{what}: same diagnostics as compile");
        assert_eq!(got[0].code, code, "{what}: {got:#?}");
    }
}

/// Formatting never happens implicitly: the lossless reader still prints
/// every input byte-for-byte (C2.2), comments included.
#[test]
fn no_op_read_write_is_byte_preserving() {
    for f in INPUTS {
        let src = fixture(f);
        assert_eq!(parse(&src).unwrap().print().as_bytes(), src, "{f}");
    }
}
