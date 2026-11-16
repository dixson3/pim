//! Every ready-P1 negative row of fixture-matrix.md (N-*), plus N-24/N-39.
//! Each asserts the exact code, detail (message / alias / form) and line:col.

mod common;

use common::*;
use pim_document::{Code, compile_definition};

struct Row {
    id: &'static str,
    file: &'static str,
    code: Code,
    at: (usize, usize),
    message: &'static str,
}

const ROWS: &[Row] = &[
    Row {
        id: "N-01",
        file: "invalid/unknown-form.edn",
        code: Code::UnknownForm,
        at: (5, 6),
        message: "unknown form `story`",
    },
    Row {
        id: "N-02",
        file: "invalid/bad-arity.edn",
        code: Code::BadArity,
        at: (6, 5),
        message: "`depends-on` expects 3–4 args, got 2",
    },
    Row {
        id: "N-03",
        file: "invalid/duplicate-alias.edn",
        code: Code::DuplicateAlias,
        at: (6, 17),
        message: "alias `research` is already declared in this scope",
    },
    Row {
        id: "N-04",
        file: "invalid/unresolved-reference.edn",
        code: Code::UnresolvedReference,
        at: (4, 39),
        message: "unresolved reference `reserach`",
    },
    Row {
        id: "N-05",
        file: "invalid/missing-format.edn",
        code: Code::MissingHeaderKey,
        at: (2, 6),
        message: "missing header key `:format`",
    },
    Row {
        id: "N-06",
        file: "invalid/unknown-format.edn",
        code: Code::UnknownFormat,
        at: (2, 15),
        message: "unknown format `:momotron/plan`",
    },
    Row {
        id: "N-07",
        file: "invalid/unsupported-version.edn",
        code: Code::UnsupportedVersion,
        at: (2, 38),
        message: "unsupported version `2`",
    },
    Row {
        id: "N-08",
        file: "invalid/unknown-role.edn",
        code: Code::UnknownRole,
        at: (2, 46),
        message: "unknown role `:template`",
    },
    Row {
        id: "N-09",
        file: "invalid/missing-role.edn",
        code: Code::MissingHeaderKey,
        at: (2, 6),
        message: "missing header key `:role`",
    },
    Row {
        id: "N-10",
        file: "invalid/unknown-header-key.edn",
        code: Code::UnknownHeaderKey,
        at: (2, 58),
        message: "unknown header key `:schema`",
    },
    Row {
        id: "N-11",
        file: "invalid/set-in-props.edn",
        code: Code::UnsupportedConstruct,
        at: (4, 46),
        message: "unsupported construct: set",
    },
    Row {
        id: "N-12",
        file: "invalid/tag-in-props.edn",
        code: Code::UnsupportedConstruct,
        at: (4, 45),
        message: "unsupported construct: tag `#inst`",
    },
    Row {
        id: "N-13",
        file: "invalid/char-in-props.edn",
        code: Code::UnsupportedConstruct,
        at: (4, 47),
        message: "unsupported construct: character",
    },
    Row {
        id: "N-14",
        file: "invalid/symbol-in-value.edn",
        code: Code::SymbolInValue,
        at: (4, 47),
        message: "symbol `alice` in value position; values are data, references are declarations",
    },
    Row {
        id: "N-15",
        file: "invalid/list-in-value.edn",
        code: Code::UnsupportedConstruct,
        at: (4, 46),
        message: "unsupported construct: list in value",
    },
    Row {
        id: "N-16",
        file: "invalid/duplicate-map-key.edn",
        code: Code::DuplicateMapKey,
        at: (4, 40),
        message: "duplicate map key `:title`",
    },
    Row {
        id: "N-17",
        file: "invalid/duplicate-property-key.edn",
        code: Code::DuplicatePropertyKey,
        at: (4, 40),
        message: "duplicate property key `title`",
    },
    Row {
        id: "N-18",
        file: "invalid/integer-out-of-range.edn",
        code: Code::IntegerOutOfRange,
        at: (4, 48),
        message: "integer `9223372036854775808` does not fit in i64",
    },
    Row {
        id: "N-19",
        file: "invalid/bigdec.edn",
        code: Code::UnsupportedConstruct,
        at: (4, 50),
        message: "unsupported construct: bigdec `1.5M`",
    },
    Row {
        id: "N-20",
        file: "invalid/reader-macro.edn",
        code: Code::InvalidToken,
        at: (4, 29),
        message: "invalid token `'`: Clojure reader macros are not EDN",
    },
    Row {
        id: "N-21",
        file: "invalid/not-pim-document.edn",
        code: Code::NotPimDocument,
        at: (2, 1),
        message: "top-level form is not `(pim HEADER ...)`",
    },
    Row {
        id: "N-22",
        file: "invalid/extra-top-level-form.edn",
        code: Code::ExtraTopLevelForm,
        at: (5, 1),
        message: "a document holds exactly one `(pim ...)` form",
    },
    Row {
        id: "N-23",
        file: "invalid/unbalanced.edn",
        code: Code::UnbalancedDelimiter,
        at: (3, 3),
        message: "unclosed `(`",
    },
    Row {
        id: "N-25",
        file: "invalid/yaml-content.edn",
        code: Code::InvalidToken,
        at: (1, 1),
        message: "invalid token `schema_version:`: symbol contains `:`",
    },
    Row {
        id: "N-26",
        file: "invalid/reserved-property.edn",
        code: Code::ReservedProperty,
        at: (4, 40),
        message: "reserved property `app_hash` is written by the loader only",
    },
    Row {
        id: "N-30",
        file: "invalid/multi-namespace.edn",
        code: Code::MultiNamespaceUnsupported,
        at: (5, 3),
        message: "a v1 definition holds exactly one namespace",
    },
    Row {
        id: "N-31",
        file: "invalid/app-unresolved.edn",
        code: Code::AppUnresolved,
        at: (3, 22),
        message: "app `nosuch` is not in the catalog",
    },
    Row {
        id: "N-32",
        file: "invalid/app-hash-mismatch.edn",
        code: Code::AppHashMismatch,
        at: (3, 38),
        message: "pinned app_hash does not match any catalog document of app `issue`",
    },
    Row {
        id: "N-33",
        file: "invalid/app-locator.edn",
        code: Code::AppLocatorUnsupported,
        at: (3, 22),
        message: "`:app` must name a catalog app, not a path or URL: \"https://example.invalid/apps/issue.toml\"",
    },
    Row {
        id: "N-34",
        file: "invalid/invalid-alias.edn",
        code: Code::InvalidAlias,
        at: (4, 12),
        message: "invalid alias `plan/research`",
    },
    Row {
        id: "N-35",
        file: "invalid/missing-app.edn",
        code: Code::AppRequired,
        at: (3, 16),
        message: "namespace header has no `:app`; generic unbound mode is not supported",
    },
];

#[test]
fn every_ready_p1_negative_row() {
    for r in ROWS {
        let d = one_error(r.file);
        assert_eq!(d.code, r.code, "{} {}: {d:#?}", r.id, r.file);
        assert_eq!(d.line_col(), Some(r.at), "{} {}: {d:#?}", r.id, r.file);
        assert_eq!(d.message, r.message, "{} {}", r.id, r.file);
    }
    assert_eq!(ROWS.len(), 31);
}

#[test]
fn detail_fields() {
    let d = one_error("invalid/unknown-form.edn");
    assert_eq!(d.form.as_deref(), Some("story"));
    let d = one_error("invalid/bad-arity.edn");
    assert_eq!(d.form.as_deref(), Some("depends-on"));
    let d = one_error("invalid/duplicate-alias.edn");
    assert_eq!(d.alias.as_deref(), Some("research"));
    assert_eq!(d.related.len(), 1);
    assert_eq!(d.related[0].span.line_col(), (4, 12));
    let d = one_error("invalid/unresolved-reference.edn");
    assert_eq!(d.alias.as_deref(), Some("reserach"));
    let d = one_error("invalid/invalid-alias.edn");
    assert_eq!(d.alias.as_deref(), Some("plan/research"));
}

#[test]
fn n24_extension_is_path_only() {
    let p = std::path::Path::new(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/tests/fixtures/invalid/extension-mismatch.toml"
    ));
    let d = pim_document::check_extension(p).unwrap_err();
    assert_eq!(d.code, Code::UnsupportedExtension);
    assert!(d.span.is_none());
    match pim_document::read_document_path(p) {
        Err(pim_document::envelope::PathError::Diagnostic(d)) => {
            assert_eq!(d.code, Code::UnsupportedExtension)
        }
        other => panic!("{other:?}"),
    }
    // The same bytes through the string/bytes API are accepted.
    compile("invalid/extension-mismatch.toml");
    for ok in ["a.edn", "a.pim"] {
        pim_document::check_extension(std::path::Path::new(ok)).unwrap();
    }
}

#[test]
fn n39_role_mismatch_before_body() {
    // Ready-P2 row; the role check itself lives in P1's envelope layer.
    let d = one_error("invalid/instance-role-to-instantiate.edn");
    assert_eq!(d.code, Code::RoleMismatch);
    assert_eq!(d.line_col(), Some((3, 46)));
}

#[test]
fn process_fixtures_unresolved_with_issue_catalog() {
    // N-36..N-38 with the issue-only catalog (the P1 catalog) stay
    // app_unresolved; with the shipped catalog (B-6 accepted, P6) they give
    // their C12 outcomes (tests/process.rs).
    for (f, at) in [
        ("invalid/process-cycle.edn", (4, 23)),
        ("invalid/process-parallel.edn", (4, 23)),
        ("invalid/process-undeclared-outcome.edn", (3, 23)),
    ] {
        let d = one_error(f);
        assert_eq!(d.code, Code::AppUnresolved, "{f}");
        assert_eq!(d.line_col(), Some(at), "{f}");
    }
}

#[test]
fn p2_negative_fixtures_compile_in_p1() {
    // N-27..N-29 fail only at apply (P2); P1 must accept them.
    for f in [
        "invalid/blocking-cycle.edn",
        "invalid/unknown-status.edn",
        "invalid/missing-required-prop.edn",
    ] {
        compile_definition(&fixture(f), &issue_catalog()).unwrap_or_else(|d| panic!("{f}: {d:#?}"));
    }
}
