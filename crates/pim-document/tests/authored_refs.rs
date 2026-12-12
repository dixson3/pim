//! Authored ref shorthand resolves to the existing typed reference model.

mod common;

use common::issue_catalog;
use pim_core::model::RefKind;
use pim_document::{Code, Compiled, compile_definition, format_definition, mount_digest};

fn document(forms: &str) -> String {
    format!(
        "(pim {{:format :pim/document :version 1 :role :definition}}\n  (namespace p {{:app issue}} (node a :task) {forms}))"
    )
}

fn compile(src: &str) -> Compiled {
    compile_definition(src.as_bytes(), &issue_catalog()).unwrap_or_else(|d| panic!("{src}: {d:#?}"))
}

#[test]
fn short_ref_infers_kind_and_preserves_locator_text() {
    use RefKind::{Path, Url};
    for (locator, kind, stored) in [
        ("docs/a", Path, "docs/a"),
        ("FiLe:./docs/a", Path, "./docs/a"),
        (r"C:\docs\a", Path, r"C:\docs\a"),
        ("x:/drive-path", Path, "x:/drive-path"),
        ("x://server/a", Url, "x://server/a"),
        ("docs/a:b", Path, "docs/a:b"),
        ("1invalid:x", Path, "1invalid:x"),
        ("X+1.b-c:Foo", Url, "X+1.b-c:Foo"),
        ("x:opaque", Url, "x:opaque"),
        ("FILE://host/share/a", Url, "FILE://host/share/a"),
        ("file:///tmp/a", Url, "file:///tmp/a"),
        ("FiLe:a?v=1", Url, "FiLe:a?v=1"),
        ("file:a#frag", Url, "file:a#frag"),
        ("FILE:a%2Fb", Url, "FILE:a%2Fb"),
    ] {
        let src = document(&format!("(ref a {locator:?} {{}})"));
        let def = compile(&src).definition;
        let [reference] = def.refs.as_slice() else {
            panic!("expected one reference for {locator:?}");
        };
        assert_eq!(reference.kind, kind, "{locator}");
        assert_eq!(reference.locator, stored, "{locator}");
        assert_eq!(reference.role, None, "{locator}");
    }
}

#[test]
fn short_refs_round_trip_with_legacy_typed_identity() {
    let typed = document(
        r#"(ref a :path "docs/a") (ref a :url "urn:isbn:9780306406157" {:role "source"})"#,
    );
    let legacy = compile(&typed);
    // SHA-256 of the typed semantic JSON, with an unpinned and pinned app respectively.
    assert_eq!(
        legacy.semantic_hash,
        "8ce92ba2ce60c19937c66571c4974085fa9d2858802a1b41e550d03d2e18ce64"
    );
    assert_eq!(
        mount_digest(&legacy.definition),
        "96c14ae7e94c44e73a5fdc5d806066811ce22d8792c2556ef79630dc47bd738d"
    );
    let canonical = format_definition(typed.as_bytes(), &issue_catalog()).unwrap();
    for path in ["docs/a", "file:docs/a"] {
        let src = document(&format!(
            r#"(ref a "{path}") (ref a "urn:isbn:9780306406157" {{:role "source"}})"#
        ));
        let short = compile(&src);
        assert_eq!(short.semantic, legacy.semantic);
        assert_eq!(short.semantic_hash, legacy.semantic_hash);
        assert_eq!(
            mount_digest(&short.definition),
            mount_digest(&legacy.definition)
        );
        let formatted = format_definition(src.as_bytes(), &issue_catalog()).unwrap();
        assert_eq!(formatted, canonical);
        assert_eq!(
            compile_definition(&formatted, &issue_catalog())
                .unwrap()
                .semantic,
            legacy.semantic
        );
    }
}

#[test]
fn invalid_short_refs_and_equivalent_duplicates_have_diagnostics() {
    for (forms, code) in [
        ("(ref a)", Code::BadArity),
        (r#"(ref a "")"#, Code::BadArgument),
        (r#"(ref a " \t")"#, Code::BadArgument),
        (r#"(ref a "FILE:")"#, Code::BadArgument),
        (r#"(ref a "docs/a" [])"#, Code::BadArgument),
        (r#"(ref a "docs/a" {:role 3})"#, Code::BadArgument),
        (r#"(ref a "docs/a" {:other "x"})"#, Code::BadArgument),
        (r#"(ref a "docs/a" {} {})"#, Code::BadArity),
        (
            r#"(ref a :path "docs/a") (ref a "docs/a")"#,
            Code::DuplicateDeclaration,
        ),
        (
            r#"(ref a "FILE:docs/a" {:role "x"}) (ref a :path "docs/a" {:role "x"})"#,
            Code::DuplicateDeclaration,
        ),
    ] {
        let diagnostics =
            compile_definition(document(forms).as_bytes(), &issue_catalog()).unwrap_err();
        assert!(
            diagnostics
                .iter()
                .any(|d| d.code == code && d.form.as_deref() == Some("ref")),
            "{forms}: {diagnostics:#?}"
        );
    }
}
