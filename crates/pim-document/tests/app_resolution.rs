//! App resolution A-01/A-02 and the other C6 behaviours.

mod common;

use common::*;
use pim_document::{AppCatalog, Code, app_hash, compile_definition};

fn f01_with_app(header: &str) -> String {
    fixture_str("valid/issue-plan.edn").replacen("{:app issue}", header, 1)
}

#[test]
fn issue_hash_reproduces_adr_0012() {
    assert_eq!(app_hash(ISSUE_TOML.as_bytes()), ISSUE_HASH);
    assert_eq!(issue_catalog().entries()[0].hash, ISSUE_HASH);
}

#[test]
fn a01_reserved_label_set() {
    let toml = format!(
        "{}\n[[label_sets]]\nname = \"pim-alias\"\nvalues = [\"x\"]\n",
        ISSUE_TOML.replacen("name = \"issue\"", "name = \"issue-x\"", 1)
    );
    let cat = issue_catalog().with(toml.as_bytes()).unwrap();
    let doc = f01_with_app("{:app issue-x}");
    let d = compile_definition(doc.as_bytes(), &cat).unwrap_err();
    assert_eq!(d.len(), 1, "{d:#?}");
    assert_eq!(d[0].code, Code::ReservedLabelSet);
    assert_eq!(d[0].line_col(), Some((7, 33)));
    assert_eq!(
        &doc[d[0].span.unwrap().byte_start..d[0].span.unwrap().byte_end],
        "issue-x"
    );
}

#[test]
fn a02_form_name_collision() {
    let toml = "[app]\nname = \"lab\"\nversion = 1\n\n[[kinds]]\nname = \"label\"\n";
    let cat = AppCatalog::new().with(toml.as_bytes()).unwrap();
    let doc = "(pim {:format :pim/document :version 1 :role :definition}\n  (namespace p {:app lab}\n    (node x :label {})\n    (undeclared-form y)))";
    let d = compile_definition(doc.as_bytes(), &cat).unwrap_err();
    assert_eq!(d.len(), 1, "{d:#?}");
    assert_eq!(d[0].code, Code::FormNameCollision);
    assert_eq!(d[0].form.as_deref(), Some("label"));
    assert_eq!(d[0].line_col(), Some((2, 22)));
    assert_eq!(
        d[0].message,
        "form name `label` is claimed by a generic form and an app kind"
    );
}

#[test]
fn vocabulary_mismatch_for_issue_alias_table() {
    // An app named `issue` without the `blocks` edge type breaks `depends-on`.
    let toml = "[app]\nname = \"issue\"\nversion = 2\n\n[[kinds]]\nname = \"task\"\n\n[[kinds]]\nname = \"epic\"\n\n[[edge_types]]\nname = \"parent-child\"\n";
    let cat = AppCatalog::new().with(toml.as_bytes()).unwrap();
    let d = compile_definition(&fixture("valid/issue-plan.edn"), &cat).unwrap_err();
    assert_eq!(d.len(), 1, "{d:#?}");
    assert_eq!(d[0].code, Code::VocabularyMismatch);
    assert_eq!(d[0].form.as_deref(), Some("depends-on"));
}

#[test]
fn pinned_hash_ok_ambiguous_and_invalid() {
    let doc = f01_with_app(&format!("{{:app issue :app_hash \"{ISSUE_HASH}\"}}"));
    let c = compile_definition(doc.as_bytes(), &issue_catalog()).unwrap();
    assert!(c.definition.app.pinned);
    assert_eq!(c.semantic["app"]["hash"], ISSUE_HASH);
    // Pinning changes the semantic hash (app identity is part of it).
    assert_ne!(
        c.semantic_hash,
        compile("valid/issue-plan.edn").semantic_hash
    );

    let other = format!("{ISSUE_TOML}\n# variant\n");
    let cat = issue_catalog().with(other.as_bytes()).unwrap();
    let d = compile_definition(&fixture("valid/issue-plan.edn"), &cat).unwrap_err();
    assert_eq!(d[0].code, Code::AppAmbiguous);
    assert_eq!(d[0].line_col(), Some((7, 33)));
    // Pinning resolves the ambiguity.
    assert!(compile_definition(doc.as_bytes(), &cat).is_ok());

    let bad = f01_with_app("{:app issue :app_hash \"abc\"}");
    let d = compile_definition(bad.as_bytes(), &issue_catalog()).unwrap_err();
    assert_eq!(d[0].code, Code::InvalidAppHash);
    assert_eq!(d[0].line_col(), Some((7, 49)));
}

#[test]
fn identical_bytes_are_one_entry_and_embedded_matches() {
    let cat = issue_catalog().with(ISSUE_TOML.as_bytes()).unwrap();
    assert_eq!(cat.entries().len(), 1);
    let emb = AppCatalog::embedded();
    assert_eq!(emb.entries()[0].text, ISSUE_TOML);
    assert!(compile_definition(&fixture("valid/issue-plan.edn"), &emb).is_ok());
}
