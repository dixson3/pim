//! Plan edn-native-pim P5 (pim-pan.6): app definitions in PIM EDN (Option
//! A, contracts.md C6.7) and vocabulary resolution. F-01 under the shipped
//! TOML issue app and under the EDN-defined issue app (S-01 completed)
//! behaves the same; `import_app` writes `_config` through the existing
//! import/bind; a resumed instance keeps its pinned spec; unresolved apps,
//! unknown or proposed forms and unsupported fields refuse.

use std::path::Path;

use pim_app::config;
use pim_app::document::appdef::{self, ImportedApp, add_app_definition, compile_app, import_app};
use pim_app::document::surface;
use pim_app::document::{
    self, AppCatalog, Code, DocumentError, Instance, InstantiateOptions, ResumeOptions, SetRequest,
    Validated, export_instance, instantiate, resume, update,
};
use pim_core::{AppSpec, Journal, MemoryJournal, Op, ReplicaId, Store};
use serde_json::{Value, json};

const ISSUE_TOML: &str = include_str!("../../../apps/compat/issue.toml");
const ISSUE_HASH: &str = "6756aa8d567d2049980ecea6f36a0fbf49f063c389c4d65b9be31804c86664c5";
/// blake2b-256 of the canonical TOML generated from S-01 (pinned in
/// pim-document's `s01_pinned_toml_hash`).
const EDN_ISSUE_HASH: &str = "bc4ad21526ca8df47c28bde93bf5d0d48f04f1d654d5e2d0d69c344d40dab505";
const ACTOR: &str = "planner";
const REPLICA: &str = "r-test";
const INSTANCE_ID: &str = "6f1c2b9e-0000-4000-8000-000000000005";
const F01: &str = "valid/issue-plan.edn";

fn fixture(rel: &str) -> Vec<u8> {
    let p = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../pim-document/tests/fixtures")
        .join(rel);
    std::fs::read(&p).unwrap_or_else(|e| panic!("{}: {e}", p.display()))
}

/// S-01 completed: the issue app as an EDN app-definition.
fn s01() -> Vec<u8> {
    let p =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../pim-document/tests/appdef/issue.app.edn");
    std::fs::read(&p).unwrap_or_else(|e| panic!("{}: {e}", p.display()))
}

fn s01_text() -> String {
    String::from_utf8(s01()).unwrap()
}

fn toml_catalog() -> AppCatalog {
    AppCatalog::new().with(ISSUE_TOML.as_bytes()).unwrap()
}

fn edn_catalog() -> AppCatalog {
    let mut c = AppCatalog::new();
    add_app_definition(&mut c, &s01()).unwrap();
    c
}

fn opts() -> InstantiateOptions {
    InstantiateOptions::new(ACTOR)
        .with_replica(REPLICA)
        .with_instance_id(INSTANCE_ID)
        .with_source("issue-plan.edn")
}

fn strs(v: &[&str]) -> Vec<String> {
    v.iter().map(|s| s.to_string()).collect()
}

fn diag_code(e: &DocumentError) -> Code {
    match e {
        DocumentError::Diagnostics(d) => d[0].code,
        other => panic!("expected diagnostics, got {other:?}"),
    }
}

/// User-namespace node state by alias, without the `app_hash` stamp.
fn state(i: &Instance) -> Vec<(String, String, Value, Vec<String>)> {
    let map = i.aliases();
    let mut rows: Vec<_> = i
        .store()
        .nodes(&i.ns())
        .filter(|n| !n.tombstoned)
        .map(|n| {
            let mut props = n.props.clone();
            props.remove("app_hash");
            let mut labels: Vec<String> = n.labels.iter().cloned().collect();
            labels.sort();
            (
                map.alias_of(&n.id).unwrap(),
                n.kind.clone(),
                serde_json::to_value(props).unwrap(),
                labels,
            )
        })
        .collect();
    rows.sort_by(|a, b| a.0.cmp(&b.0));
    rows
}

// ----------------------------------------------------------------- S-01

#[test]
fn s01_compiles_to_the_shipped_issue_spec() {
    let c = compile_app(&s01()).unwrap();
    assert_eq!(c.spec, AppSpec::from_toml(ISSUE_TOML).unwrap());
    assert_eq!(c.app_hash, EDN_ISSUE_HASH);
    assert_ne!(c.app_hash, ISSUE_HASH);
    match document::validate(&s01(), &AppCatalog::new()).unwrap() {
        Validated::AppDefinition {
            name,
            version,
            app_hash,
            source_sha256,
        } => {
            assert_eq!((name.as_str(), version), ("issue", 1));
            assert_eq!(app_hash, EDN_ISSUE_HASH);
            assert_eq!(source_sha256, c.source_sha256);
        }
        v => panic!("{v:?}"),
    }
}

// ------------------------------------------------- equivalent behaviour

/// F-01 instantiated with (a) the shipped TOML issue app and (b) the
/// EDN-defined issue app: equivalent validation, commands and ready work.
/// Only the app hash (and so every stamped id) differs, by design.
#[test]
fn f01_equivalent_under_toml_and_edn_issue_apps() {
    let mut a = instantiate(&fixture(F01), &toml_catalog(), &opts()).unwrap();
    let mut b = instantiate(&fixture(F01), &edn_catalog(), &opts()).unwrap();
    assert_eq!(a.app().hash, ISSUE_HASH);
    assert_eq!(b.app().hash, EDN_ISSUE_HASH);
    assert_eq!(a.app().source_sha256, None);
    assert!(b.app().source_sha256.is_some());
    assert_eq!(a.app().name, b.app().name);
    assert_eq!(a.semantic_hash(), b.semantic_hash());
    assert_eq!(a.aliases().diagnostics(), b.aliases().diagnostics());
    assert_eq!(state(&a), state(&b));
    // Stamps carry each instance's own app hash.
    for (inst, hash) in [(&a, ISSUE_HASH), (&b, EDN_ISSUE_HASH)] {
        for n in inst.store().nodes(&inst.ns()) {
            assert_eq!(n.props["app_hash"], hash);
        }
    }

    type Step = fn(&mut Instance) -> Result<Value, DocumentError>;
    let steps: [(&str, Step); 6] = [
        ("claim research", |i| i.claim("research", None)),
        ("close research", |i| i.close("research", None, None)),
        ("claim decide", |i| i.claim("decide", None)),
        ("close decide", |i| i.close("decide", Some("done"), None)),
        ("reopen decide", |i| i.reopen("decide", None)),
        ("claim e1", |i| i.claim("e1", None)),
    ];
    assert_eq!(a.ready_aliases().unwrap(), b.ready_aliases().unwrap());
    assert_eq!(
        a.ready_aliases().unwrap(),
        strs(&["choose-engine", "e1", "research"])
    );
    for (what, step) in steps {
        step(&mut a).unwrap_or_else(|e| panic!("{what} (toml): {e}"));
        step(&mut b).unwrap_or_else(|e| panic!("{what} (edn): {e}"));
        assert_eq!(
            a.ready_aliases().unwrap(),
            b.ready_aliases().unwrap(),
            "{what}"
        );
        assert_eq!(state(&a), state(&b), "{what}");
    }
    assert_eq!(
        a.ready_aliases().unwrap(),
        strs(&["choose-engine", "decide"])
    );

    // Validation through the pinned spec: same refusals, same rules.
    let bad = SetRequest {
        sets: vec![("status".into(), json!("nonsense"))],
        ..SetRequest::default()
    };
    let ea = a.set("research", &bad, None).unwrap_err();
    let eb = b.set("research", &bad, None).unwrap_err();
    assert_eq!(ea.code(), "appspec_violation");
    assert_eq!(surface::error_details(&ea), surface::error_details(&eb));
    // Claiming work assigned to someone else is refused the same way.
    let ea = a.claim("e1", Some("intruder")).unwrap_err();
    let eb = b.claim("e1", Some("intruder")).unwrap_err();
    assert_eq!((ea.code(), eb.code()), ("conflict", "conflict"));
    // Same message apart from the (stamp-dependent) node id.
    let strip = |e: &DocumentError| {
        e.to_string()
            .split(" is assigned")
            .nth(1)
            .map(str::to_string)
    };
    assert_eq!(strip(&ea), strip(&eb));
    assert!(strip(&ea).is_some());

    // Definition-level validation errors are identical diagnostics.
    for f in [
        "invalid/missing-required-prop.edn",
        "invalid/unknown-status.edn",
    ] {
        let ea = instantiate(&fixture(f), &toml_catalog(), &opts()).unwrap_err();
        let eb = instantiate(&fixture(f), &edn_catalog(), &opts()).unwrap_err();
        assert_eq!(ea.diagnostics(), eb.diagnostics(), "{f}");
        assert_eq!(diag_code(&ea), Code::AppspecViolation, "{f}");
    }
}

// ----------------------------------------------------------- import_app

fn config_store() -> Store<MemoryJournal> {
    Store::new(MemoryJournal::new(), ReplicaId::new("r-import"))
}

#[test]
fn import_app_writes_config_through_existing_import_and_bind() {
    let mut s = config_store();
    let imp: ImportedApp = import_app(&mut s, &s01(), Some("work"), Some(ACTOR)).unwrap();
    assert!(imp.created);
    assert_eq!(imp.hash, EDN_ISSUE_HASH);
    assert_eq!((imp.name.as_str(), imp.version), ("issue", 1));
    assert!(s.appspec().is_none(), "the attached spec is restored");

    let view = config::fold(&s).unwrap();
    let entry = view.spec_by_hash(EDN_ISSUE_HASH).unwrap();
    assert_eq!(entry.node, imp.node);
    assert_eq!(entry.toml, compile_app(&s01()).unwrap().toml);
    assert_eq!(config::spec_hash(&entry.toml), EDN_ISSUE_HASH);
    assert_eq!(entry.edn_source_sha256, imp.source_sha256);
    assert_eq!(
        imp.source_sha256.as_deref(),
        Some(imp.compiled_source_sha256.as_str())
    );
    assert!(imp.source_recorded);
    assert_eq!(
        entry.spec().unwrap(),
        AppSpec::from_toml(ISSUE_TOML).unwrap()
    );
    let b = view.binding("work").unwrap();
    assert_eq!(Some(b.node), imp.binding);
    assert_eq!(b.appspec, imp.node);

    // The `_config` node carries exactly the existing props plus the
    // optional EDN source hash.
    let node = s.get(&imp.node).unwrap();
    let mut keys: Vec<&str> = node.props.keys().map(String::as_str).collect();
    keys.sort();
    assert_eq!(
        keys,
        [
            "edn_source_sha256",
            "hash",
            "name",
            "status",
            "toml",
            "version"
        ]
    );

    // Content-hash dedup: a second import writes nothing.
    let n = s.journal().len();
    let again = import_app(&mut s, &s01(), None, Some(ACTOR)).unwrap();
    assert!(!again.created);
    assert_eq!(again.node, imp.node);
    assert_eq!(s.journal().len(), n);

    // The shipped TOML app imports alongside it as a different document.
    s.set_appspec(Some(config::config_spec()));
    let t = config::import_spec(&mut s, ISSUE_TOML, None, None).unwrap();
    assert_eq!(t.hash, ISSUE_HASH);
    assert_eq!(config::fold(&s).unwrap().specs.len(), 2);

    // Refusals write nothing.
    let mut s = config_store();
    let e = import_app(
        &mut s,
        b"(pim {:format :pim/document :version 1 :role :app-definition} (app x (form f {})))",
        None,
        None,
    )
    .unwrap_err();
    assert_eq!(diag_code(&e), Code::UnsupportedConstruct);
    let e = import_app(&mut s, &s01(), Some("_config"), None).unwrap_err();
    assert_eq!(e.code(), "invalid_args");
    assert_eq!(s.journal().len(), 0);
}

#[test]
fn imported_app_drives_generic_app_dispatch() {
    // A `_config` written by import_app is resolved by the ordinary
    // resolution path, giving the same spec as the shipped app.
    let mut s = config_store();
    import_app(&mut s, &s01(), Some("work"), None).unwrap();
    let view = config::fold(&s).unwrap();
    let locator = pim_app::store::StoreLocator {
        namespace: Some("work".into()),
        ..Default::default()
    };
    let r = config::resolve(&view, &locator, None).unwrap();
    assert_eq!(r.spec, Some(AppSpec::from_toml(ISSUE_TOML).unwrap()));
}

// --------------------------------------------------------------- pinning

/// A newer app revision: version 2, and `reopen` removed.
fn s01_v2() -> Vec<u8> {
    let t = s01_text().replacen("(app issue {:version 1}", "(app issue {:version 2}", 1);
    let start = t.find("    (command reopen").unwrap();
    let end = start + t[start..].find("\n    ;; Built-in").unwrap();
    let t = format!("{}{}", &t[..start], &t[end + 1..]);
    assert!(!t.contains("command reopen"));
    t.into_bytes()
}

#[test]
fn resume_uses_the_pinned_edn_app_not_a_newer_catalog_version() {
    let v1 = compile_app(&s01()).unwrap();
    let v2 = compile_app(&s01_v2()).unwrap();
    assert_ne!(v1.app_hash, v2.app_hash);
    assert_eq!(v2.spec.app.version, 2);

    let mut inst = instantiate(&fixture(F01), &edn_catalog(), &opts()).unwrap();
    inst.claim("research", None).unwrap();
    inst.close("research", None, None).unwrap();
    let saved = export_instance(&inst).unwrap();
    let ready = inst.ready_aliases().unwrap();
    drop(inst);

    // The catalog now only knows v2; resume never consults it.
    let mut newer = AppCatalog::new();
    add_app_definition(&mut newer, &s01_v2()).unwrap();
    let mut back = resume(&saved, &ResumeOptions::new("worker")).unwrap();
    assert_eq!(back.app().hash, v1.app_hash);
    assert_eq!(back.app().text, v1.toml);
    assert_eq!(back.app().version, 1);
    assert!(back.app().pinned);
    assert_eq!(
        back.app().source_sha256.as_deref(),
        Some(v1.source_sha256.as_str())
    );
    assert_eq!(back.ready_aliases().unwrap(), ready);
    // `reopen` exists in the pinned v1 spec (it is gone from v2).
    back.reopen("research", None).unwrap();
    assert_eq!(
        back.ready_aliases().unwrap(),
        strs(&["choose-engine", "e1", "research"])
    );
    // A v2 instance really lacks it: the difference is the pin, not luck.
    let mut v2_inst = instantiate(&fixture(F01), &newer, &opts()).unwrap();
    v2_inst.claim("research", None).unwrap();
    v2_inst.close("research", None, None).unwrap();
    assert!(v2_inst.reopen("research", None).is_err());

    // update keeps the pin too (it resolves only the bound app).
    let f01 = String::from_utf8(fixture(F01)).unwrap();
    let revised = f01.replace(
        "(label decide \"priority:p1\")",
        "(label decide \"priority:p1\")\n    (issue extra {:title \"Extra\"})",
    );
    update(&mut back, revised.as_bytes()).unwrap();
    assert_eq!(back.app().hash, v1.app_hash);
    let resaved = export_instance(&back).unwrap();
    let again = resume(&resaved, &ResumeOptions::new("w2")).unwrap();
    assert_eq!(again.app().hash, v1.app_hash);
    assert!(again.node_id("extra").is_ok());
}

#[test]
fn pinned_hash_selects_the_edn_app_and_mismatch_refuses() {
    let both = edn_catalog().with(ISSUE_TOML.as_bytes()).unwrap();
    let f01 = String::from_utf8(fixture(F01)).unwrap();
    // Two documents named `issue`: no silent choice.
    let e = instantiate(f01.as_bytes(), &both, &opts()).unwrap_err();
    assert_eq!(diag_code(&e), Code::AppAmbiguous);
    let pin = |h: &str| {
        f01.replacen(
            "{:app issue}",
            &format!("{{:app issue :app_hash \"{h}\"}}"),
            1,
        )
    };
    let inst = instantiate(pin(EDN_ISSUE_HASH).as_bytes(), &both, &opts()).unwrap();
    assert_eq!(inst.app().hash, EDN_ISSUE_HASH);
    // The EDN hash pinned against a catalog holding only the TOML app.
    let e = instantiate(pin(EDN_ISSUE_HASH).as_bytes(), &toml_catalog(), &opts()).unwrap_err();
    assert_eq!(diag_code(&e), Code::AppHashMismatch);
    assert_eq!(surface::error_code(&e), "invalid_args");
    // And the reverse.
    let e = instantiate(pin(ISSUE_HASH).as_bytes(), &edn_catalog(), &opts()).unwrap_err();
    assert_eq!(diag_code(&e), Code::AppHashMismatch);
}

// -------------------------------------------------------------- refusals

#[test]
fn unresolved_app_binding_refuses_without_fallback() {
    // A catalog with only other apps (an EDN app under another name with
    // the very same spec included): F-01's `issue` is unresolved.
    let renamed = s01_text().replacen("(app issue", "(app issue2", 1);
    let mut c = AppCatalog::new()
        .with(include_str!("../../../apps/compat/guidance.toml").as_bytes())
        .unwrap();
    add_app_definition(&mut c, renamed.as_bytes()).unwrap();
    let e = instantiate(&fixture(F01), &c, &opts()).unwrap_err();
    assert_eq!(diag_code(&e), Code::AppUnresolved);
    assert_eq!(surface::error_code(&e), "not_found");
    // The embedded shipped apps are not a fallback for an empty catalog.
    let e = instantiate(&fixture(F01), &AppCatalog::new(), &opts()).unwrap_err();
    assert_eq!(diag_code(&e), Code::AppUnresolved);
}

fn app_doc(body: &str) -> Vec<u8> {
    format!(
        "(pim {{:format :pim/document :version 1 :role :app-definition}}\n  (app issue {{:version 1}}\n    (kind task)\n{body}))\n"
    )
    .into_bytes()
}

/// First source wins: `ImportedApp.source_sha256` reports what is stored
/// on the `appspec` node, not the source compiled for this call.
#[test]
fn import_app_dedup_reports_the_stored_source() {
    let first = compile_app(&s01()).unwrap();
    // Same EDN twice: the stored source is this document's.
    let mut s = config_store();
    import_app(&mut s, &s01(), None, None).unwrap();
    let again = import_app(&mut s, &s01(), None, None).unwrap();
    assert!(!again.created);
    assert!(again.source_recorded);
    assert_eq!(
        again.source_sha256.as_deref(),
        Some(first.source_sha256.as_str())
    );

    // A different EDN source (extra comment) with the same canonical TOML:
    // nothing is written; the first source stays recorded.
    let other = format!(";; another source of the same app\n{}", s01_text());
    let o = import_app(&mut s, other.as_bytes(), None, None).unwrap();
    assert!(!o.created);
    assert_eq!(o.hash, EDN_ISSUE_HASH);
    assert_ne!(o.compiled_source_sha256, first.source_sha256);
    assert_eq!(
        o.source_sha256.as_deref(),
        Some(first.source_sha256.as_str())
    );
    assert!(!o.source_recorded);

    // The canonical TOML imported as plain TOML first: no source recorded.
    let mut s = config_store();
    s.set_appspec(Some(config::config_spec()));
    config::import_spec(&mut s, &first.toml, None, None).unwrap();
    s.set_appspec(None);
    let n = s.journal().len();
    let e = import_app(&mut s, &s01(), Some("work"), None).unwrap();
    assert!(!e.created);
    assert_eq!(e.source_sha256, None);
    assert!(!e.source_recorded);
    assert_eq!(e.compiled_source_sha256, first.source_sha256);
    assert!(e.binding.is_some());
    assert!(s.journal().len() > n, "only the binding is written");
    let view = config::fold(&s).unwrap();
    assert_eq!(view.specs.len(), 1);
    assert_eq!(view.specs[0].edn_source_sha256, None);
}

/// Front-end (`builtins::check_spec`) refusals are anchored on the command.
#[test]
fn front_end_errors_are_located_on_the_command() {
    for (body, at) in [
        ("    (command node {:builtin \"readiness\"})", (4, 14)),
        (
            "    (command r {:builtin \"readiness\" :defaults {:bogus true}})",
            (4, 14),
        ),
        ("    (command r {:builtin \"shell.exec\"})", (4, 14)),
    ] {
        let e = compile_app(&app_doc(body)).unwrap_err();
        let d = &e.diagnostics()[0];
        assert_eq!(d.code, Code::BadArgument, "{body}");
        assert_eq!(d.line_col(), Some(at), "{body}: {}", d.message);
        assert_eq!(d.form.as_deref(), Some("command"));
    }
}

#[test]
fn app_definition_refusals_map_to_the_surface() {
    let cases: [(&str, Code, &str); 6] = [
        ("    (widget w)", Code::UnknownForm, "invalid_args"),
        (
            "    (form issue {:node-kind task})",
            Code::UnsupportedConstruct,
            "unsupported",
        ),
        (
            "    (edge-type blocks {:from [ghost]})",
            Code::UnresolvedReference,
            "invalid_args",
        ),
        (
            "    (command run {:exec [\"sh\"]})",
            Code::UnsupportedConstruct,
            "unsupported",
        ),
        // Front-end checks (builtins::check_spec): unknown builtin id and a
        // command name colliding with a generic verb.
        (
            "    (command run {:builtin \"shell.exec\"})",
            Code::BadArgument,
            "invalid_args",
        ),
        (
            "    (command node {:builtin \"readiness\"})",
            Code::BadArgument,
            "invalid_args",
        ),
    ];
    for (body, code, surface_code) in cases {
        let bytes = app_doc(body);
        let e = compile_app(&bytes).unwrap_err();
        assert_eq!(diag_code(&e), code, "{body}");
        assert_eq!(surface::error_code(&e), surface_code, "{body}");
        // Never added to a catalog, never imported.
        let mut c = AppCatalog::new();
        assert!(add_app_definition(&mut c, &bytes).is_err());
        assert!(c.entries().is_empty());
        let mut s = config_store();
        assert!(import_app(&mut s, &bytes, Some("w"), None).is_err());
        assert_eq!(s.journal().len(), 0);
        // validate reports it as an error, not a warning.
        assert!(document::validate(&bytes, &AppCatalog::new()).is_err());
    }
}

#[test]
fn export_app_round_trips_and_refuses_nonrepresentable() {
    for t in [
        ISSUE_TOML,
        include_str!("../../../apps/compat/guidance.toml"),
        include_str!("../../../apps/compat/provenance.toml"),
    ] {
        let edn = appdef::export_app(t).unwrap();
        let c = compile_app(edn.as_bytes()).unwrap();
        assert_eq!(c.spec, AppSpec::from_toml(t).unwrap());
    }
    // A builtin default with no app-definition form (a TOML datetime). The
    // AppSpec structure admits it (though `from_toml` validation and
    // `builtins::check_spec` refuse it), so export refuses it by name.
    let mut spec = AppSpec::from_toml(ISSUE_TOML).unwrap();
    let i = spec
        .commands
        .iter()
        .position(|c| c.name == "ready")
        .unwrap();
    let dt = toml::from_str::<toml::Table>("at = 1979-05-27T07:32:00Z")
        .unwrap()
        .remove("at")
        .unwrap();
    spec.commands[i].defaults.insert("explain".into(), dt);
    let e: DocumentError = pim_document::export_app_definition(&spec)
        .unwrap_err()
        .into();
    assert_eq!(diag_code(&e), Code::NonrepresentableValue);
    assert_eq!(surface::error_code(&e), "unsupported");
    let msg = e.to_string();
    assert!(
        msg.contains(&format!("commands[{i}].defaults.explain")),
        "{msg}"
    );
    // Through TOML text the same value is already refused by `from_toml`.
    let t = format!(
        "{ISSUE_TOML}\n[[commands]]\nname = \"since\"\nbuiltin = \"readiness\"\ndefaults = {{ explain = 1979-05-27T07:32:00Z }}\n"
    );
    assert_eq!(
        diag_code(&appdef::export_app(&t).unwrap_err()),
        Code::BadArgument
    );
}

/// The EDN-defined app's `_config` record is part of the instance and
/// survives the instance document round trip verbatim.
#[test]
fn edn_source_hash_travels_in_the_instance_config() {
    let inst = instantiate(&fixture(F01), &edn_catalog(), &opts()).unwrap();
    let src = inst.app().source_sha256.clone().unwrap();
    let cfg = config::fold(inst.store()).unwrap();
    assert_eq!(cfg.specs.len(), 1);
    assert_eq!(
        cfg.specs[0].edn_source_sha256.as_deref(),
        Some(src.as_str())
    );
    let created = inst
        .store()
        .journal()
        .replay(&config::config_ns())
        .unwrap()
        .into_iter()
        .find(|i| matches!(&i.op, Op::Create { kind, .. } if kind == "appspec"))
        .unwrap();
    match &created.op {
        Op::Create { props, .. } => assert_eq!(props["edn_source_sha256"], src.as_str()),
        _ => unreachable!(),
    }
    let back = resume(&export_instance(&inst).unwrap(), &ResumeOptions::new("w")).unwrap();
    assert_eq!(back.app().source_sha256.as_deref(), Some(src.as_str()));
}
