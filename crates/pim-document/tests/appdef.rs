//! P5: `:app-definition` documents (ADR 0014):
//! compile, canonical TOML, canonical export, round trips and
//! refusals. Deterministic; no file other than fixtures is read.

mod common;

use common::*;
use pim_core::AppSpec;
use pim_document::{
    AppCatalog, CatalogError, Code, Diagnostic, Severity, app_hash, compile_app_definition,
    compile_definition, export_app_definition, export_app_toml, parse, spec_to_toml, validate,
};

const GUIDANCE_TOML: &str = include_str!("../../../apps/compat/guidance.toml");
const PROVENANCE_TOML: &str = include_str!("../../../apps/compat/provenance.toml");
const PROCESS_TOML: &str = include_str!("../../../apps/compat/process.toml");
/// The former built-in `CONFIG_SPEC_TOML` text of `pim_app::config`, kept
/// byte-exact as a fixture.
const CONFIG_TOML: &str = include_str!("../../../apps/compat/_config.toml");

/// Every bundled app: (name, the authoritative EDN bytes on disk, the
/// pre-EDN TOML it replaced).
fn bundled_cases() -> Vec<(&'static str, Vec<u8>, &'static str)> {
    let root = format!("{}/../../apps", env!("CARGO_MANIFEST_DIR"));
    [
        ("issue", ISSUE_TOML),
        ("guidance", GUIDANCE_TOML),
        ("provenance", PROVENANCE_TOML),
        ("process", PROCESS_TOML),
        ("_config", CONFIG_TOML),
    ]
    .into_iter()
    .map(|(n, t)| {
        // ADR 0020: the process app's revision 1 (kept in apps/compat/) is
        // the one equal to the pre-EDN TOML; revision 2 is checked by
        // `process_revision_two_only_changes_version_and_help`. Likewise
        // the issue app's revision 1; revision 2 is checked by
        // `issue_revision_two_changes_claim_reopen_and_adds_unclaim`.
        let p = if n == "process" || n == "issue" {
            format!("{root}/compat/{n}.v1.app.edn")
        } else {
            format!("{root}/{n}.app.edn")
        };
        (
            n,
            std::fs::read(&p).unwrap_or_else(|e| panic!("{p}: {e}")),
            t,
        )
    })
    .collect()
}

fn s01() -> Vec<u8> {
    let p = format!("{}/tests/appdef/issue.app.edn", env!("CARGO_MANIFEST_DIR"));
    std::fs::read(&p).unwrap_or_else(|e| panic!("{p}: {e}"))
}

fn app_doc(body: &str) -> String {
    format!(
        "(pim {{:format :pim/document :version 1 :role :app-definition}}\n  (app t {{:version 1}}\n{body}))\n"
    )
}

fn errs(text: &str) -> Vec<Diagnostic> {
    compile_app_definition(text.as_bytes())
        .err()
        .unwrap_or_else(|| panic!("expected diagnostics for:\n{text}"))
}

fn one(text: &str) -> Diagnostic {
    let d = errs(text);
    assert_eq!(d.len(), 1, "{d:#?}");
    d.into_iter().next().unwrap()
}

/// TOML → AppSpec → EDN → AppSpec, plus fixpoints of both canonical forms.
fn round_trip(toml_text: &str) -> AppSpec {
    let spec = AppSpec::from_toml(toml_text).unwrap();
    let edn = export_app_definition(&spec).unwrap();
    let c = compile_app_definition(edn.as_bytes()).unwrap_or_else(|d| panic!("{edn}\n{d:#?}"));
    assert_eq!(c.spec, spec, "round trip of\n{edn}");
    // The export is a fixpoint, and so is the canonical TOML.
    assert_eq!(export_app_definition(&c.spec).unwrap(), edn);
    assert_eq!(spec_to_toml(&c.spec).unwrap(), c.toml);
    assert_eq!(AppSpec::from_toml(&c.toml).unwrap(), spec);
    assert_eq!(c.app_hash, app_hash(c.toml.as_bytes()));
    // The export is a valid, losslessly printed document.
    assert_eq!(parse(edn.as_bytes()).unwrap().print(), edn);
    assert!(validate(edn.as_bytes(), &AppCatalog::new()).is_empty());
    spec
}

// ------------------------------------------------------------------ S-01

#[test]
fn s01_completed_equals_shipped_issue_spec() {
    let c = compile_app_definition(&s01()).unwrap_or_else(|d| panic!("{d:#?}"));
    let shipped = AppSpec::from_toml(ISSUE_TOML).unwrap();
    // Semantic equality, section by section and as a whole.
    assert_eq!(c.spec.app, shipped.app);
    assert_eq!(c.spec.kinds, shipped.kinds);
    assert_eq!(c.spec.label_sets, shipped.label_sets);
    assert_eq!(c.spec.edge_types, shipped.edge_types);
    assert_eq!(c.spec.readiness, shipped.readiness);
    assert_eq!(c.spec.transitions, shipped.transitions);
    assert_eq!(c.spec.commands, shipped.commands);
    assert_eq!(c.spec, shipped);
    // Option A: the hash is blake2b of the generated TOML, not the shipped bytes.
    assert_eq!(c.app_hash, app_hash(c.toml.as_bytes()));
    assert_ne!(c.app_hash, ISSUE_HASH);
    assert_eq!(c.envelope.id.as_deref(), Some("app/issue"));
    assert_eq!(c.source_sha256.len(), 64);
    // Deterministic: same bytes, same TOML and hash.
    let again = compile_app_definition(&s01()).unwrap();
    assert_eq!(
        (again.toml, again.app_hash),
        (c.toml.clone(), c.app_hash.clone())
    );
    // The canonical TOML of the shipped spec is the same text.
    assert_eq!(spec_to_toml(&shipped).unwrap(), c.toml);
    assert!(validate(&s01(), &AppCatalog::new()).is_empty());
    // Lossless source model.
    assert_eq!(parse(&s01()).unwrap().print().as_bytes(), &s01()[..]);
}

#[test]
fn s01_pinned_toml_hash() {
    // Pins the canonical TOML layout (a change re-hashes every EDN app).
    let c = compile_app_definition(&s01()).unwrap();
    assert_eq!(
        c.app_hash,
        "bc4ad21526ca8df47c28bde93bf5d0d48f04f1d654d5e2d0d69c344d40dab505"
    );
}

#[test]
fn sketch_form_declarations_are_refused_not_dropped() {
    let d = validate(
        &fixture("sketch/app-definition-issue.sketch.edn"),
        &issue_catalog(),
    );
    let lines: Vec<_> = d.iter().map(|x| (x.code, x.line_col())).collect();
    assert_eq!(
        lines,
        [
            (Code::UnsupportedConstruct, Some((49, 5))),
            (Code::UnsupportedConstruct, Some((50, 5))),
            (Code::UnsupportedConstruct, Some((52, 5))),
        ]
    );
    for x in &d {
        assert_eq!(x.severity, Severity::Error);
        assert!(x.message.contains("form (B-3, proposed)"));
        assert_eq!(x.form.as_deref(), Some("form"));
    }
}

// ------------------------------------------------------------ round trips

#[test]
fn round_trip_shipped_apps() {
    for t in [
        ISSUE_TOML,
        GUIDANCE_TOML,
        PROVENANCE_TOML,
        PROCESS_TOML,
        CONFIG_TOML,
    ] {
        round_trip(t);
    }
}

// --------------------------------------------- bundled EDN defaults (pim-68y)

/// All five bundled `apps/*.app.edn`: the embedded bytes are the files on
/// disk; each compiles to the same typed AppSpec as the TOML it replaced
/// (`apps/compat/*.toml`, and for `_config` the former built-in text); the
/// file is the canonical export of that spec (file-to-file fixpoint); the
/// canonical TOML is a fixpoint; the hash is blake2b-256 of the compiled
/// TOML and differs from the raw pre-EDN bytes' hash.
#[test]
fn bundled_edn_defaults_equal_the_previous_toml() {
    let cases = bundled_cases();
    assert_eq!(cases.len(), pim_document::bundled_apps().len());
    for (name, edn, toml_text) in cases {
        let b = if name == "process" || name == "issue" {
            pim_document::bundled::historical_apps()
                .iter()
                .find(|h| h.name == name)
                .unwrap()
        } else {
            pim_document::bundled_app(name).unwrap()
        };
        assert_eq!(
            b.edn.as_bytes(),
            &edn[..],
            "{name}: embedded bytes drifted from apps/"
        );
        let c = compile_app_definition(&edn).unwrap_or_else(|d| panic!("{name}: {d:#?}"));
        let old = AppSpec::from_toml(toml_text).unwrap();
        assert_eq!(
            c.spec, old,
            "{name}: typed AppSpec differs from the pre-EDN TOML"
        );
        assert_eq!(c.spec.app.name, name);
        // Canonical fixpoints: the file is exactly the export of its spec,
        // and of the old TOML; the compiled TOML re-serializes to itself.
        let edn_text = std::str::from_utf8(&edn).unwrap();
        assert_eq!(export_app_definition(&c.spec).unwrap(), edn_text, "{name}");
        assert_eq!(export_app_toml(toml_text).unwrap(), edn_text, "{name}");
        assert_eq!(spec_to_toml(&c.spec).unwrap(), c.toml, "{name}");
        assert_eq!(spec_to_toml(&old).unwrap(), c.toml, "{name}");
        assert_eq!(parse(&edn).unwrap().print().as_bytes(), &edn[..]);
        // Identity: compiled-TOML hash, cached once, never the raw TOML's.
        assert_eq!(c.app_hash, app_hash(c.toml.as_bytes()));
        assert_eq!((&b.toml, &b.hash), (&c.toml, &c.app_hash), "{name}");
        assert_eq!(b.source_sha256, c.source_sha256);
        assert_ne!(c.app_hash, app_hash(toml_text.as_bytes()), "{name}");
    }
}

/// The historical raw-TOML hashes (ADR 0003 over the pre-EDN bytes) are
/// still what the compatibility files hash to: stores and documents pinned
/// to them keep their meaning.
#[test]
fn compat_toml_keeps_historical_hashes() {
    for (t, h) in [
        (
            ISSUE_TOML,
            "6756aa8d567d2049980ecea6f36a0fbf49f063c389c4d65b9be31804c86664c5",
        ),
        (
            GUIDANCE_TOML,
            "5a9e4a8cca06ef59757657bbf8a3db49059788c283630a7ce0d36b9549764187",
        ),
        (
            PROVENANCE_TOML,
            "0ea5031f1a97a6b201417315bf880bb6fc8d52b513515c84808b4377734ebfa5",
        ),
        (
            PROCESS_TOML,
            "35123b87035d45af01673932076fd5b27167cb17ed5dc81642ce8f6279ea9120",
        ),
    ] {
        assert_eq!(app_hash(t.as_bytes()), h);
    }
}

/// The embedded catalog is the four public bundled apps, and `_config` is
/// not among them.
#[test]
fn embedded_catalog_is_the_public_bundled_apps() {
    let c = AppCatalog::embedded();
    let got: Vec<(&str, &str)> = c
        .entries()
        .iter()
        .filter(|e| !e.pinned_only)
        .map(|e| (e.name.as_str(), e.hash.as_str()))
        .collect();
    let want: Vec<(&str, &str)> = ["issue", "guidance", "provenance", "process"]
        .iter()
        .map(|n| (*n, pim_document::shipped_app(n).unwrap().hash.as_str()))
        .collect();
    assert_eq!(got, want);
    assert!(pim_document::shipped_app("_config").is_none());
}

/// ADR 0020: process revision 2 differs from revision 1 only in its
/// version and the `run` command's help; revision 1 keeps its hash and
/// stays resolvable by an explicit pin, never by name.
/// Issue revision 2 (#65, #66): `claim` refuses a blocked node, `unclaim`
/// is new, `reopen` clears the assignee; nothing else changed. Revision 1
/// stays a pin-only historical entry under its published hash.
#[test]
fn issue_revision_two_changes_claim_reopen_and_adds_unclaim() {
    let v1 = pim_document::bundled::historical_apps()
        .iter()
        .find(|h| h.name == "issue")
        .unwrap();
    let v2 = pim_document::shipped_app("issue").unwrap();
    assert_eq!(
        v1.hash,
        "bc4ad21526ca8df47c28bde93bf5d0d48f04f1d654d5e2d0d69c344d40dab505"
    );
    assert_ne!(v1.hash, v2.hash);
    assert_eq!((v1.spec.app.version, v2.spec.app.version), (1, 2));
    let cmd = |name: &str| {
        v2.spec
            .commands
            .iter()
            .find(|c| c.name == name)
            .unwrap()
            .update
            .clone()
            .unwrap()
    };
    assert!(cmd("claim").refuse_if.blocked);
    let un = cmd("unclaim");
    assert_eq!(un.unset, ["assignee"]);
    assert!(un.refuse_if.assignee_set_to_other);
    assert_eq!(un.refuse_if.status_not_in, ["in_progress"]);
    assert_eq!(cmd("reopen").unset, ["assignee"]);
    // Everything except the commands and the version is revision 1.
    let mut s = v2.spec.clone();
    s.app.version = 1;
    s.commands = v1.spec.commands.clone();
    assert_eq!(s, v1.spec);
}

#[test]
fn process_revision_two_only_changes_version_and_help() {
    let v1 = &pim_document::bundled::historical_apps()[0];
    let v2 = pim_document::shipped_app("process").unwrap();
    assert_eq!(
        v1.hash,
        "c306a45c2608c781ea54acd690cda8eb15959c9a47af6d18963b09f31d56095e"
    );
    assert_ne!(v1.hash, v2.hash);
    assert_eq!((v1.spec.app.version, v2.spec.app.version), (1, 2));
    let mut s = v2.spec.clone();
    s.app.version = 1;
    s.commands[0].description = v1.spec.commands[0].description.clone();
    assert_eq!(s, v1.spec);
    let help = v2.spec.commands[0].description.as_deref().unwrap();
    for op in [
        "cancel",
        "invoke",
        "invocations",
        "caller",
        "repeat",
        "rounds",
    ] {
        assert!(help.contains(op), "{help}");
    }
    let c = AppCatalog::embedded();
    let def = |app: &str| {
        format!(
            "(pim {{:format :pim/document :version 1 :role :definition}}\n  (namespace p {{:app process{app}}}\n    (process q {{:title \"Q\"}} (start s) (end e) (sequence-flow f s e))))\n"
        )
    };
    let unpinned = pim_document::compile_definition(def("").as_bytes(), &c).unwrap();
    assert_eq!(unpinned.definition.app.hash, v2.hash);
    let pinned = pim_document::compile_definition(
        def(&format!(" :app_hash \"{}\"", v1.hash)).as_bytes(),
        &c,
    )
    .unwrap();
    assert_eq!(pinned.definition.app.hash, v1.hash);
}

#[test]
fn export_app_toml_matches_export_of_spec() {
    let spec = AppSpec::from_toml(PROVENANCE_TOML).unwrap();
    assert_eq!(
        export_app_toml(PROVENANCE_TOML).unwrap(),
        export_app_definition(&spec).unwrap()
    );
    let e = export_app_toml("[app]\nname = \"\"\n").unwrap_err();
    assert_eq!(e.code, Code::BadArgument);
}

/// Every field of the closed AppSpec structure, including names that are
/// not symbols or keywords, kind-agnostic transitions, an empty list
/// template, builtin defaults of every admitted type and escapes.
#[test]
fn round_trip_every_field() {
    let toml_text = r#"
[app]
name = "odd app"
version = 0

[[kinds]]
name = "my kind"
required_props = ["title", "with space"]
statuses = ["new", "in review", "done", "nil", "true"]
initial_status = "in review"

[[kinds]]
name = "plain"
statuses = ["new", "done"]

[[label_sets]]
name = "tier"
values = ["a/b", "x y", "ok"]
exclusive = false
applies_to = ["my kind"]

[[edge_types]]
name = "holds"
blocking = true
readiness = "blocker"
from = ["plain"]
to = ["my kind", "plain"]
required_props = ["weight"]

[[edge_types]]
name = "kids"
blocking = true
readiness = "parent"

[[edge_types]]
name = "waits"
blocking = true
readiness = "children"

[[edge_types]]
name = "free"

[readiness]
actionable_statuses = ["new", "open"]
done_statuses = ["done", "closed"]
gate_kinds = ["plain"]
gate_labels = ["gate:yes"]
exclude_kinds = []

[[transitions]]
kind = "my kind"
from = "new"
to = ["in review"]

[[transitions]]
from = "new"
to = []

[[commands]]
name = "make"
description = "quote \" backslash \\ tab \t newline \n unicode é \u0001"
args = [
  { name = "text", positional = true, required = true, help = "" },
  { name = "to", flag = true, node = true },
  { name = "k", flag = true, default = "my kind", enum = ["my kind", "plain"] },
]
[commands.create]
kind = "{k}"
props = { title = "{text}", "with space" = "x", at = "{now}" }
labels = ["tier:ok"]
edges = [{ when = "to", to = "{to}", type = "holds", props = { weight = "1" }, same_kind = false, then_set_target = { status = "done" } }]

[[commands]]
name = "touch"
args = [{ name = "id", positional = true, required = true, node = true }]
[commands.update]
target = "{id}"
set = { owner = "{actor}" }
add_labels = ["tier:a/b"]
remove_labels = ["tier:ok"]
reason = "r"
comment = "c"
edges = [{ to = "{id}", type = "free" }]
refuse_if = { assignee_set_to_other = false }

[[commands]]
name = "everything"
[commands.list]

[[commands]]
name = "filtered"
args = [{ name = "s", flag = true }]
[commands.list]
filter = { kind = "plain", status = "{s}", labels = ["tier:ok"], open = true }
show = ["title", "with space"]

[[commands]]
name = "next"
builtin = "readiness"
defaults = { explain = true, n = -3, by = "ci" }
"#;
    let spec = round_trip(toml_text);
    assert_eq!(spec.commands.len(), 5);
    assert!(spec.commands[2].list.is_some());
    let edn = export_app_definition(&spec).unwrap();
    // Non-symbol names become strings; status names keywords where possible.
    assert!(edn.contains("(app \"odd app\" {:version 0}"), "{edn}");
    assert!(edn.contains("(kind \"my kind\""), "{edn}");
    assert!(
        edn.contains(":statuses [:new \"in review\" :done :nil :true]"),
        "{edn}"
    );
    assert!(edn.contains("(transition {:from :new})"), "{edn}");
    assert!(edn.contains("(command everything {:list {}})"), "{edn}");
}

// ------------------------------------------------------------- catalog

#[test]
fn edn_app_in_catalog_resolves_definitions() {
    let mut cat = AppCatalog::new();
    let doc = cat.add_app_definition(&s01()).unwrap().clone();
    let c = compile_app_definition(&s01()).unwrap();
    assert_eq!(doc.hash, c.app_hash);
    assert_eq!(doc.text, c.toml);
    assert_eq!(doc.source_sha256.as_deref(), Some(c.source_sha256.as_str()));
    // F-01 compiles against the EDN-defined issue app, with the same
    // resolved graph and semantic hash apart from the app hash.
    let f01 = compile_definition(&fixture("valid/issue-plan.edn"), &cat).unwrap();
    assert_eq!(f01.definition.app.hash, c.app_hash);
    assert_eq!(f01.definition.app.source_sha256, doc.source_sha256);
    let shipped = compile("valid/issue-plan.edn");
    assert_eq!(f01.definition.nodes.len(), shipped.definition.nodes.len());
    assert_eq!(f01.plan("a").steps().len(), shipped.plan("a").steps().len());

    // Both issue apps in one catalog: ambiguous without a pin.
    let both = cat.clone().with(ISSUE_TOML.as_bytes()).unwrap();
    let e = compile_definition(&fixture("valid/issue-plan.edn"), &both).unwrap_err();
    assert_eq!(e[0].code, Code::AppAmbiguous);
    // A pin selects the EDN-defined app; a wrong pin is refused.
    let f01_text = fixture_str("valid/issue-plan.edn");
    let pinned = f01_text.replacen(
        "{:app issue}",
        &format!("{{:app issue :app_hash \"{}\"}}", c.app_hash),
        1,
    );
    assert_ne!(pinned, f01_text);
    let ok = compile_definition(pinned.as_bytes(), &both).unwrap();
    assert_eq!(ok.definition.app.hash, c.app_hash);
    let wrong = f01_text.replacen(
        "{:app issue}",
        &format!("{{:app issue :app_hash \"{}\"}}", "0".repeat(64)),
        1,
    );
    let e = compile_definition(wrong.as_bytes(), &both).unwrap_err();
    assert_eq!(e[0].code, Code::AppHashMismatch);
    // An EDN app that fails to compile is a catalog error carrying §D codes.
    match AppCatalog::new().add_app_definition(app_doc("    (bogus x)").as_bytes()) {
        Err(CatalogError::Document(d)) => assert_eq!(d[0].code, Code::UnknownForm),
        other => panic!("{other:?}"),
    }
}

// ------------------------------------------------------------- refusals

#[test]
fn refuses_unknown_form() {
    let d = one(&app_doc("    (kind a)\n    (widget w {})"));
    assert_eq!(d.code, Code::UnknownForm);
    assert_eq!(d.line_col(), Some((4, 6)));
    assert_eq!(d.form.as_deref(), Some("widget"));
}

#[test]
fn refuses_proposed_form_declaration() {
    let d = one(&app_doc(
        "    (kind task)\n    (form issue {:node-kind task})",
    ));
    assert_eq!(d.code, Code::UnsupportedConstruct);
    assert!(d.message.contains("form (B-3, proposed)"));
    assert_eq!(d.line_col(), Some((4, 5)));
}

#[test]
fn refuses_unresolved_kind_reference() {
    let d = one(&app_doc(
        "    (kind task)\n    (edge-type blocks {:blocking true :from [task ghost]})",
    ));
    assert_eq!(d.code, Code::UnresolvedReference);
    assert_eq!(d.alias.as_deref(), Some("ghost"));
    assert_eq!(d.line_col(), Some((4, 51)));
    // Every kind-reference position resolves; forward references are fine.
    let d = errs(&app_doc(
        "    (label-set l {:values [:a] :applies_to [later nope1]})\n    (readiness {:gate_kinds [nope2] :exclude_kinds [later]})\n    (transition nope3 {:from :open})\n    (kind later)",
    ));
    let got: Vec<_> = d.iter().map(|x| (x.code, x.alias.clone())).collect();
    assert_eq!(
        got,
        [
            (Code::UnresolvedReference, Some("nope1".into())),
            (Code::UnresolvedReference, Some("nope2".into())),
            (Code::UnresolvedReference, Some("nope3".into())),
        ]
    );
}

#[test]
fn refuses_unresolved_status() {
    let d = one(&app_doc(
        "    (kind task {:statuses [:open :closed] :initial_status :doing})",
    ));
    assert_eq!(d.code, Code::UnresolvedReference);
    assert_eq!(d.alias.as_deref(), Some("doing"));
    let d = one(&app_doc(
        "    (kind task)\n    (transition task {:from :open :to [:closed :gone]})",
    ));
    assert_eq!(
        (d.code, d.alias.as_deref()),
        (Code::UnresolvedReference, Some("gone"))
    );
}

#[test]
fn refuses_unsupported_command_field_and_rule() {
    let d = one(&app_doc(
        "    (kind task)\n    (command run {:args [] :shell \"rm -rf /\"})",
    ));
    assert_eq!(d.code, Code::UnsupportedConstruct);
    assert!(d.message.contains("field `shell`"), "{}", d.message);
    assert_eq!(d.line_col(), Some((4, 28)));
    // A named check outside the closed set (an unsupported rule).
    let d = one(&app_doc(
        "    (kind task)\n    (command c {:args [{:name \"id\" :positional true :node true}] :update {:target \"{id}\" :refuse_if {:cycle_free true}}})",
    ));
    assert_eq!(d.code, Code::UnsupportedConstruct);
    assert!(d.message.contains("field `cycle_free`"), "{}", d.message);
    // An AppSpec key that does not exist on that section.
    let d = one(&app_doc("    (kind task {:closed_props [\"x\"]})"));
    assert_eq!(d.code, Code::UnsupportedConstruct);
    // The name is positional only.
    let d = one(&app_doc("    (kind task {:name \"task\"})"));
    assert_eq!(d.code, Code::UnsupportedConstruct);
    assert!(d.message.contains("positionally"));
}

#[test]
fn refuses_duplicates_arity_and_types() {
    let d = one(&app_doc("    (kind task)\n    (kind task)"));
    assert_eq!(d.code, Code::DuplicateDeclaration);
    assert_eq!(d.line_col(), Some((4, 11)));
    assert_eq!(d.related.len(), 1);
    let d = one(&app_doc("    (readiness {})\n    (readiness {})"));
    assert_eq!(d.code, Code::DuplicateDeclaration);
    // A kind and a label set may share a name (separate AppSpec sections).
    assert!(
        compile_app_definition(
            app_doc("    (kind source)\n    (label-set source {:values [:web]})").as_bytes()
        )
        .is_ok()
    );
    let d = one(&app_doc("    (kind)"));
    assert_eq!((d.code, d.line_col()), (Code::BadArity, Some((3, 5))));
    let d = one(&app_doc("    (transition a b {} c)"));
    assert_eq!(d.code, Code::BadArity);
    let d = one(&app_doc("    (kind task {:statuses [:open closed]})"));
    assert_eq!(d.code, Code::SymbolInValue);
    let d = one(&app_doc("    (kind task {:required_props \"title\"})"));
    assert_eq!(d.code, Code::BadArgument);
    let d = one(&app_doc(
        "    (edge-type e {:blocking true :readiness :sideways})",
    ));
    assert_eq!(d.code, Code::BadArgument);
    let d = one(&app_doc("    (kind task {:statuses #{:open}})"));
    assert_eq!(d.code, Code::UnsupportedConstruct);
    let d = one(&app_doc(
        "    (command c {:builtin \"readiness\" :defaults {:x 1.5}})",
    ));
    assert_eq!(d.code, Code::BadArgument);
    let d = one(&app_doc(
        "    (kind task {:statuses [:a] \"statuses\" [:b]})",
    ));
    assert_eq!(d.code, Code::DuplicatePropertyKey);
    let d = one(&app_doc("    (namespace x {:app issue})"));
    assert_eq!(d.code, Code::FormNotAllowedHere);
    let d = one(&app_doc("    (transition {:to [:open]})"));
    assert_eq!(d.code, Code::BadArgument);
    assert!(d.message.contains("required field `from`"));
}

#[test]
fn refuses_app_level_shape() {
    let base = "(pim {:format :pim/document :version 1 :role :app-definition}";
    let d = errs(&format!("{base})"));
    assert_eq!(d[0].code, Code::BadArity);
    let d = errs(&format!("{base} (app a) (app b))"));
    assert_eq!(d[0].code, Code::DuplicateDeclaration);
    let d = errs(&format!("{base} (app a {{:version -1}}))"));
    assert_eq!(d[0].code, Code::BadArgument);
    let d = errs(&format!("{base} (app a {{:verison 1}}))"));
    assert_eq!(d[0].code, Code::UnsupportedConstruct);
    let d = errs(&format!("{base} (namespace n {{:app issue}}))"));
    let codes: Vec<_> = d.iter().map(|x| x.code).collect();
    assert_eq!(codes, [Code::BadArity, Code::FormNotAllowedHere]);
    // Role is never inferred.
    let d = errs(&fixture_str("valid/issue-plan.edn"));
    assert_eq!(d[0].code, Code::RoleMismatch);
    let e = compile_definition(&s01(), &issue_catalog()).unwrap_err();
    assert_eq!(e[0].code, Code::RoleMismatch);
}

#[test]
fn core_spec_errors_are_refused() {
    // Structural rules only `AppSpec::from_toml` knows are refused and
    // anchored on the declaration the core message names.
    let d = one(&app_doc("    (edge-type e {:readiness :parent})"));
    assert_eq!(d.code, Code::BadArgument);
    assert!(d.message.contains("not blocking"), "{}", d.message);
    assert_eq!(d.line_col(), Some((3, 16)));
    assert_eq!(
        (d.form.as_deref(), d.alias.as_deref()),
        (Some("edge-type"), Some("e"))
    );
    let d = one(&app_doc("    (kind a)\n    (label-set l {})"));
    assert_eq!(d.code, Code::BadArgument);
    assert!(d.message.contains("no values"), "{}", d.message);
    assert_eq!(d.line_col(), Some((4, 16)));
    // A command template naming an undeclared argument.
    let d = one(&app_doc(
        "    (kind task)\n    (edge-type x)\n    (command mk {:create {:kind \"{nope}\"}})",
    ));
    assert_eq!(d.line_col(), Some((5, 14)), "{}", d.message);
    assert_eq!(d.form.as_deref(), Some("command"));
    // A message naming no declaration falls back to the `app` form.
    let d = one(&app_doc(
        "    (edge-type w {:blocking true :readiness :children})",
    ));
    assert!(d.message.contains("children"), "{}", d.message);
    assert_eq!(
        (d.line_col(), d.form.as_deref()),
        (Some((2, 3)), Some("app"))
    );
}

#[test]
fn diagnostics_are_sorted_and_deterministic() {
    let text = app_doc(
        "    (zap)\n    (kind task {:bogus 1})\n    (edge-type e {:from [ghost]})\n    (form f {})",
    );
    let a = errs(&text);
    let b = errs(&text);
    assert_eq!(a, b);
    let codes: Vec<_> = a.iter().map(|d| d.code).collect();
    assert_eq!(
        codes,
        [
            Code::UnknownForm,
            Code::UnsupportedConstruct,
            Code::UnresolvedReference,
            Code::UnsupportedConstruct,
        ]
    );
}

// ------------------------------------------------------- nonrepresentable

#[test]
fn export_refuses_nonrepresentable_defaults() {
    let mut spec = AppSpec::from_toml(PROVENANCE_TOML).unwrap();
    let i = spec
        .commands
        .iter()
        .position(|c| c.builtin.is_some())
        .unwrap();
    let dt: toml::Value = toml::from_str::<toml::Table>("at = 1979-05-27T07:32:00Z")
        .unwrap()
        .remove("at")
        .unwrap();
    spec.commands[i].defaults.insert("since".into(), dt);
    let e = export_app_definition(&spec).unwrap_err();
    assert_eq!(e.code, Code::NonrepresentableValue);
    let field = format!("commands[{i}].defaults.since");
    // The field path is in the message; `alias` is for source aliases (§D).
    assert_eq!(e.alias, None);
    assert!(
        e.message.contains(&format!("field `{field}`")),
        "{}",
        e.message
    );
    assert!(e.message.contains("datetime"), "{}", e.message);
    // Floats, arrays and tables are refused the same way (never dropped).
    for v in [
        toml::Value::Float(0.5),
        toml::Value::Array(vec![]),
        toml::Value::Table(toml::Table::new()),
    ] {
        spec.commands[i].defaults.insert("since".into(), v);
        let e = export_app_definition(&spec).unwrap_err();
        assert_eq!(e.code, Code::NonrepresentableValue);
        assert_eq!(e.alias, None);
        assert!(e.message.contains(&field), "{}", e.message);
        assert!(spec_to_toml(&spec).is_err());
    }
}
