//! Generated cases G-01..G-18 (except G-08/G-09, see positive.rs/oracle.rs).

mod common;

use common::*;
use pim_core::model::canonical_json;
use pim_document::diag::Pos;
use pim_document::profile::{print_value, value_to_json};
use pim_document::syntax::{MAX_SIZE, NodeKind};
use pim_document::{Code, compile_definition, parse, parse_str};
use serde_json::{Value, json};

fn canon(v: &Value) -> String {
    let mut s = String::new();
    canonical_json(v, &mut s);
    s
}

fn f01() -> String {
    fixture_str("valid/issue-plan.edn")
}

/// F-01 with `{:title "Decide"}` given an extra prop of `n` nested vectors.
/// `(pim (namespace (epic {` is 4 levels, so total depth = 4 + n.
fn f01_nested(n: usize) -> String {
    let deep = format!("{}1{}", "[".repeat(n), "]".repeat(n));
    let s = f01().replacen(
        "(epic e1 {:title \"Decide\"})",
        &format!("(epic e1 {{:title \"Decide\" :deep {deep}}})"),
        1,
    );
    assert_ne!(s, f01());
    s
}

#[test]
fn g01_depth_128_accepted() {
    let s = f01_nested(124);
    let c = compile_definition(s.as_bytes(), &issue_catalog()).unwrap();
    let mut v = &c.definition.node("e1").unwrap().props["deep"];
    let mut depth = 0;
    while let Value::Array(a) = v {
        depth += 1;
        v = &a[0];
    }
    assert_eq!(depth, 124);
}

#[test]
fn g02_depth_129_rejected_at_129th_opener() {
    let s = f01_nested(125);
    let d = compile_definition(s.as_bytes(), &issue_catalog()).unwrap_err();
    assert_eq!(d.len(), 1);
    assert_eq!(d[0].code, Code::DepthLimitExceeded);
    // The 125th `[` of the :deep value is the 129th opener overall.
    let first = s.find(":deep [").unwrap() + ":deep ".len();
    let off = first + 124;
    assert_eq!(&s[off..off + 1], "[");
    let p = Pos::of(&s, off);
    assert_eq!(d[0].span.unwrap().byte_start, off);
    assert_eq!(d[0].line_col(), Some((p.line, p.column)));
}

#[test]
fn g03_100k_openers_small_stack() {
    let r = std::thread::Builder::new()
        .stack_size(128 * 1024)
        .spawn(|| {
            let s = "[".repeat(100_000);
            let e = parse_str(&s).unwrap_err();
            // Also 100k nested inside discards and a full 100k-deep closed input.
            let e2 = parse_str(&"#_".repeat(100_000)).unwrap_err();
            let e3 =
                parse_str(&format!("{}{}", "(".repeat(100_000), ")".repeat(100_000))).unwrap_err();
            (e, e2, e3)
        })
        .unwrap()
        .join()
        .expect("no stack overflow or panic");
    assert_eq!(r.0.code, Code::DepthLimitExceeded);
    assert_eq!(r.0.line_col(), Some((1, 129)));
    assert_eq!(r.1.code, Code::DepthLimitExceeded);
    assert_eq!(r.2.code, Code::DepthLimitExceeded);
}

#[test]
fn g04_size_limit() {
    let big = vec![b' '; MAX_SIZE + 1];
    let d = parse(&big).unwrap_err();
    assert_eq!(d.code, Code::SizeLimitExceeded);
    assert!(d.span.is_none());
    // Exactly 16 MiB is not refused for size.
    let ok = vec![b' '; MAX_SIZE];
    assert!(parse(&ok).is_ok());
}

#[test]
fn g05_bom() {
    let mut b = vec![0xEF, 0xBB, 0xBF];
    b.extend(f01().as_bytes());
    let d = compile_definition(&b, &issue_catalog()).unwrap_err();
    assert_eq!(d[0].code, Code::InvalidEncoding);
    assert_eq!(d[0].line_col(), Some((1, 1)));
}

#[test]
fn g06_invalid_utf8_in_string() {
    let mut b = f01().into_bytes();
    let off = f01().find("\"Decide\"").unwrap() + 2;
    b[off] = 0xFF;
    let d = compile_definition(&b, &issue_catalog()).unwrap_err();
    assert_eq!(d.len(), 1);
    assert_eq!(d[0].code, Code::InvalidEncoding);
    let span = d[0].span.unwrap();
    assert_eq!(span.byte_start, off);
    let p = Pos::of(&f01(), off);
    assert_eq!((span.line, span.column), (p.line, p.column));
    assert_eq!((span.line, span.column), (17, 24));
}

fn outcome(bytes: &[u8]) -> String {
    match compile_definition(bytes, &issue_catalog()) {
        Ok(c) => format!("ok {}", c.semantic_hash),
        Err(d) => format!("{d:?}"),
    }
}

#[test]
fn g07_every_truncation_is_deterministic() {
    let mut n = 0;
    for f in ["valid/issue-plan.edn", "valid/research-process.edn"] {
        let b = fixture(f);
        for len in 0..b.len() {
            let a = outcome(&b[..len]);
            let again = outcome(&b[..len]);
            assert_eq!(a, again, "{f} prefix {len}");
            // Only a prefix that drops nothing but trailing whitespace may compile.
            let rest_is_ws = b[len..].iter().all(|c| c.is_ascii_whitespace());
            assert_eq!(
                a.starts_with("ok"),
                rest_is_ws && f.ends_with("issue-plan.edn"),
                "{f} prefix {len}: {a}"
            );
            n += 1;
        }
    }
    assert!(n > 4000);
}

#[test]
fn g10_empty_or_trivia_only() {
    for s in [
        "",
        "   \n\t,,",
        "; just a comment\n;; another",
        "#_(pim {})",
    ] {
        let d = compile_definition(s.as_bytes(), &issue_catalog()).unwrap_err();
        assert_eq!(d.len(), 1, "{s:?}");
        assert_eq!(d[0].code, Code::NotPimDocument, "{s:?}");
        assert!(d[0].span.is_none(), "{s:?}");
    }
}

#[test]
fn g11_float_overflow_and_lone_surrogate() {
    let s = f01().replacen("{:title \"Decide\"}", "{:title \"Decide\" :x 1e999}", 1);
    let d = compile_definition(s.as_bytes(), &issue_catalog()).unwrap_err();
    assert_eq!(d[0].code, Code::FloatOutOfRange);
    assert_eq!(d[0].line_col(), Some((17, 34)));
    let s = f01().replacen("{:title \"Decide\"}", "{:title \"\\ud800\"}", 1);
    let d = compile_definition(s.as_bytes(), &issue_catalog()).unwrap_err();
    assert_eq!(d[0].code, Code::InvalidEscape);
    assert_eq!(d[0].line_col(), Some((17, 23)));
}

fn read(text: &str) -> Value {
    let cst = parse_str(text).unwrap();
    value_to_json(&cst, cst.roots()[0]).unwrap()
}

#[test]
fn g12_float_one_stays_float() {
    let v = read("1.0");
    assert!(v.is_f64() && !v.is_i64());
    assert_eq!(print_value(&v).unwrap(), "1.0");
    assert_eq!(canon(&v), "1.0");
    let i = read("1");
    assert!(i.is_i64());
}

#[test]
fn g13_negative_zero() {
    let v = read("-0.0");
    let f = v.as_f64().unwrap();
    assert!(f == 0.0 && f.is_sign_negative());
    assert_eq!(print_value(&v).unwrap(), "-0.0");
    assert_eq!(canon(&v), "-0.0");
    assert_ne!(canon(&v), canon(&read("0.0")));
}

#[test]
fn g14_point_one_bit_exact() {
    let v = read("0.1");
    assert_eq!(v.as_f64().unwrap().to_bits(), 0x3FB999999999999A);
    assert_eq!(print_value(&v).unwrap(), "0.1");
}

#[test]
fn g15_1e300() {
    let a = read("1e300");
    let b = read("1e+300");
    assert_eq!(a.as_f64().unwrap().to_bits(), b.as_f64().unwrap().to_bits());
    assert_eq!(print_value(&a).unwrap(), "1e+300");
}

#[test]
fn g16_smallest_subnormal() {
    let v = read("5e-324");
    assert_eq!(v.as_f64().unwrap().to_bits(), 1);
    assert_eq!(print_value(&v).unwrap(), "5e-324");
}

#[test]
fn g17_i64_min() {
    let cst = parse_str("-9223372036854775808").unwrap();
    assert_eq!(cst.node(0).kind, NodeKind::Integer(i64::MIN));
    let v = read("-9223372036854775808");
    assert_eq!(v, json!(i64::MIN));
    assert_eq!(print_value(&v).unwrap(), "-9223372036854775808");
}

#[test]
fn g18_100k_random_floats_roundtrip() {
    let mut rng = Rng(0x9E3779B97F4A7C15);
    let mut n = 0;
    let mut all = Vec::new();
    while n < 100_000 {
        let f = f64::from_bits(rng.next());
        if !f.is_finite() {
            continue;
        }
        n += 1;
        let v = json!(f);
        let text = print_value(&v).unwrap();
        let back = read(&text);
        assert!(back.is_f64(), "{text}");
        assert_eq!(canon(&back), canon(&v), "{text}");
        if n <= 2000 {
            all.push(v);
        }
    }
    // The same values as props of a real document (one map, 2000 keys).
    let props: serde_json::Map<String, Value> = all
        .iter()
        .enumerate()
        .map(|(i, v)| (format!("f{i}"), v.clone()))
        .collect();
    let props = Value::Object(props);
    let ptext = print_value(&props).unwrap();
    let doc = f01().replacen(
        "{:title \"Decide\"}",
        &format!("{{:title \"Decide\" :nums {ptext}}}"),
        1,
    );
    let c = compile_definition(doc.as_bytes(), &issue_catalog()).unwrap();
    assert_eq!(
        canon(&c.definition.node("e1").unwrap().props["nums"]),
        canon(&props)
    );
}

/// Correction 1, item 3: only collections count toward the 128 depth limit;
/// `#_` / tag prefixes have their own bound.
#[test]
fn prefixes_inside_depth_128() {
    let deep = |inner: &str| {
        let s = f01().replacen(
            "(epic e1 {:title \"Decide\"})",
            &format!(
                "(epic e1 {{:title \"Decide\" :deep {}{inner}{}}})",
                "[".repeat(124),
                "]".repeat(124)
            ),
            1,
        );
        compile_definition(s.as_bytes(), &issue_catalog())
    };
    // A discard at collection depth 128 is accepted.
    let c = deep("#_ 0 1").unwrap();
    assert!(c.definition.node("e1").is_some());
    // A tag at depth 128 reaches the profile: unsupported_construct.
    let d = deep("#inst \"2026-01-01T00:00:00Z\"").unwrap_err();
    assert_eq!(d.len(), 1);
    assert_eq!(d[0].code, Code::UnsupportedConstruct);
    assert_eq!(d[0].message, "unsupported construct: tag `#inst`");
    // A discarded collection at depth 128 still opens a 129th collection.
    assert_eq!(
        deep("#_ [] 1").unwrap_err()[0].code,
        Code::DepthLimitExceeded
    );
    // Prefix chains: 128 pending prefixes are allowed, 129 are not.
    let ok = format!("[{} 1 {}]", "#_ ".repeat(128), "2 ".repeat(128));
    assert!(parse_str(&ok).is_ok());
    let bad = format!("[{} 1]", "#_ ".repeat(129));
    let e = parse_str(&bad).unwrap_err();
    assert_eq!(e.code, Code::DepthLimitExceeded);
    assert_eq!(e.message, "more than 128 pending `#_` / tag prefixes");
}

/// Correction 1, item 4: `validate` does not report unchecked bodies as valid.
#[test]
fn validate_warns_for_unchecked_roles() {
    use pim_document::{Severity, validate};
    assert!(validate(&fixture("valid/issue-plan.edn"), &issue_catalog()).is_empty());
    for (f, at) in [
        ("sketch/instance-issue-plan.sketch.edn", (11, 46)),
        ("invalid/instance-role-to-instantiate.edn", (3, 46)),
    ] {
        let d = validate(&fixture(f), &issue_catalog());
        assert_eq!(d.len(), 1, "{f}");
        assert_eq!(d[0].severity, Severity::Warning, "{f}");
        assert_eq!(d[0].code, Code::RoleMismatch, "{f}");
        assert_eq!(d[0].line_col(), Some(at), "{f}");
        assert!(
            d[0].message.contains("is not checked in this version"),
            "{f}"
        );
    }
    // Errors stay errors.
    let d = validate(&fixture("invalid/unknown-form.edn"), &issue_catalog());
    assert_eq!(d[0].severity, Severity::Error);
    // P5: an `:app-definition` body is fully checked (no warning). The S-01
    // sketch's three proposed `(form ...)` declarations are refused (B-3).
    let d = validate(
        &fixture("sketch/app-definition-issue.sketch.edn"),
        &issue_catalog(),
    );
    assert_eq!(d.len(), 3, "{d:#?}");
    for x in &d {
        assert_eq!(x.severity, Severity::Error);
        assert_eq!(x.code, Code::UnsupportedConstruct);
        assert!(x.message.contains("form (B-3, proposed)"), "{}", x.message);
    }
}
