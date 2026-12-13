//! A pim-app build without the `ladybug` feature (`cargo test -p pim-app
//! --no-default-features`): what it serves (`edn:` stores, `offline:`
//! inspection of EDN files, EDN archive interchange) and how it refuses the
//! rest with `unsupported`. Discovery and the `git:` message are covered by
//! the unit tests in `src/store.rs`.
//!
//! Author: James Dixson (`dixson3`). License: MIT.

#![cfg(not(feature = "ladybug"))]

use std::path::Path;

use clap::{CommandFactory, FromArgMatches};
use pim_app::document::{DocumentError, Instance, ResumeOptions, frozen};
use pim_app::node::{CreateArgs, NodeCommand};
use pim_app::store::{GlobalArgs, NO_ENGINE, OpenMode, StoreUri, open_uri, with_store};
use pim_app::{Context, capabilities, doccmd, graph, node};
use pim_core::{GraphRead, Namespace};
use serde_json::json;

fn edn(path: &Path) -> GlobalArgs {
    GlobalArgs {
        store: Some(format!("edn:{}", path.display())),
        namespace: Some("work".into()),
        actor: Some("tester".into()),
        ..GlobalArgs::default()
    }
}

fn with_store_uri(uri: String) -> GlobalArgs {
    GlobalArgs {
        store: Some(uri),
        namespace: Some("work".into()),
        ..GlobalArgs::default()
    }
}

fn create(cx: &mut Context, title: &str) {
    let cmd = NodeCommand::Create(CreateArgs {
        kind: "note".into(),
        props: vec![],
        prop_strs: vec![format!("title={title}")],
        labels: vec![],
        by: None,
    });
    node::run_in(&cmd, cx).unwrap();
}

fn titles(cx: &mut Context) -> Vec<String> {
    let ns = Namespace::new("work");
    let nodes = with_store!(cx.opened(), s => s.nodes_in(&ns)).unwrap();
    let mut t: Vec<String> = nodes
        .iter()
        .filter_map(|n| {
            n.props
                .get("title")
                .and_then(|v| v.as_str())
                .map(String::from)
        })
        .collect();
    t.sort();
    t
}

/// An `edn:` store at `dir/src.edn` holding two notes.
fn seeded(dir: &Path) -> std::path::PathBuf {
    let path = dir.join("src.edn");
    let mut cx = Context::open(&edn(&path), dir, OpenMode::Create).unwrap();
    create(&mut cx, "first");
    create(&mut cx, "second");
    drop(cx);
    path
}

fn assert_no_engine(e: &pim_core::Error, names: &str) {
    assert_eq!(e.code(), "unsupported", "{e}");
    let m = e.to_string();
    assert!(m.contains(NO_ENGINE), "{m}");
    assert!(m.contains(names), "{m} should name {names}");
}

fn assert_doc_no_engine(e: &DocumentError, names: &str) {
    assert_eq!(e.code(), "unsupported", "{e}");
    let m = e.to_string();
    assert!(m.contains(NO_ENGINE), "{m}");
    assert!(m.contains(names), "{m} should name {names}");
}

#[test]
fn edn_store_round_trips_through_app_commands() {
    let dir = tempfile::tempdir().unwrap();
    let path = seeded(dir.path());
    let mut cx = Context::open(&edn(&path), dir.path(), OpenMode::Existing).unwrap();
    assert_eq!(titles(&mut cx), ["first", "second"]);
    create(&mut cx, "third");
    drop(cx);
    let mut cx = Context::open(&edn(&path), dir.path(), OpenMode::ReadOnly).unwrap();
    assert_eq!(titles(&mut cx), ["first", "second", "third"]);
}

#[test]
fn offline_inspects_an_edn_store_file_and_an_edn_archive() {
    let dir = tempfile::tempdir().unwrap();
    let path = seeded(dir.path());
    graph::export(&edn(&path), dir.path(), Path::new("archive.edn")).unwrap();
    for file in [path.clone(), dir.path().join("archive.edn")] {
        let g = with_store_uri(format!("offline:{}", file.display()));
        let mut cx = Context::open(&g, dir.path(), OpenMode::ReadOnly).unwrap();
        assert_eq!(titles(&mut cx), ["first", "second"], "{}", file.display());
    }
}

#[test]
fn graph_export_import_and_fork_between_edn_stores_and_archives() {
    let dir = tempfile::tempdir().unwrap();
    let cwd = dir.path();
    let src = seeded(cwd);
    let (v, _) = graph::export(&edn(&src), cwd, Path::new("archive.edn")).unwrap();
    assert_eq!(v["events"], 2);
    let (v, _) = graph::import(&edn(&cwd.join("copy.edn")), cwd, Path::new("archive.edn")).unwrap();
    assert_eq!(
        v["store_id"], v["source_store_id"],
        "an import keeps the store ID"
    );
    let (v, _) = graph::fork(&edn(&cwd.join("fork.edn")), cwd, Path::new("archive.edn")).unwrap();
    assert_ne!(
        v["store_id"], v["source_store_id"],
        "a fork gets a new store ID"
    );
    for copy in ["copy.edn", "fork.edn"] {
        let mut cx = Context::open(&edn(&cwd.join(copy)), cwd, OpenMode::Existing).unwrap();
        assert_eq!(titles(&mut cx), ["first", "second"], "{copy}");
    }
}

#[test]
fn opening_ladybug_stores_is_unsupported() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("store");
    for uri in [StoreUri::Ladybug(path.clone()), StoreUri::LadybugMemory] {
        for mode in [OpenMode::ReadOnly, OpenMode::Existing, OpenMode::Create] {
            let e = open_uri(&uri, "r", mode).err().expect("refused");
            assert_no_engine(&e, &format!("opening the store {uri}"));
        }
        let g = with_store_uri(uri.to_string());
        let e = Context::open(&g, dir.path(), OpenMode::Create)
            .err()
            .expect("refused");
        assert_no_engine(&e, &format!("opening the store {uri}"));
    }
    assert!(!path.exists());
}

#[test]
fn offline_of_a_store_directory_is_unsupported() {
    let dir = tempfile::tempdir().unwrap();
    let store = dir.path().join("stopped");
    std::fs::create_dir(&store).unwrap();
    let g = with_store_uri(format!("offline:{}", store.display()));
    let e = Context::open(&g, dir.path(), OpenMode::ReadOnly)
        .err()
        .expect("refused");
    assert_no_engine(&e, "offline inspection of the store directory");
}

/// A file that is neither an EDN archive nor an EDN store file would reach
/// the Ladybug backup decoding: refused for `offline:` and every import,
/// whether it is a well-formed map, malformed EDN or empty.
#[test]
fn files_that_are_not_edn_archives_are_unsupported() {
    let dir = tempfile::tempdir().unwrap();
    let cwd = dir.path();
    for (i, text) in ["{:format 1 :store-id \"x\"}\n", "{", ""]
        .iter()
        .enumerate()
    {
        let name = format!("backup-{i}.edn");
        let file = cwd.join(&name);
        std::fs::write(&file, text).unwrap();
        let g = with_store_uri(format!("offline:{}", file.display()));
        let e = Context::open(&g, cwd, OpenMode::ReadOnly)
            .err()
            .expect("refused");
        assert_no_engine(&e, "offline inspection of");
        assert_eq!(
            graph::offline_events(&file).unwrap_err().code(),
            "unsupported"
        );
        let dst = cwd.join(format!("dst-{i}.edn"));
        let e = graph::import(&edn(&dst), cwd, Path::new(&name)).unwrap_err();
        assert_no_engine(&e, "graph import of");
        let e = graph::fork(&edn(&dst), cwd, Path::new(&name)).unwrap_err();
        assert_no_engine(&e, "graph import --fork of");
        assert!(!dst.exists(), "nothing imported");
    }
}

#[test]
fn graph_interchange_with_a_ladybug_store_is_unsupported() {
    let dir = tempfile::tempdir().unwrap();
    let cwd = dir.path();
    let src = seeded(cwd);
    graph::export(&edn(&src), cwd, Path::new("archive.edn")).unwrap();
    let lb = with_store_uri("ladybug:store".into());
    let e = graph::export(&lb, cwd, Path::new("out.edn")).unwrap_err();
    assert_no_engine(&e, "graph export from the store ladybug:");
    let e = graph::import(&lb, cwd, Path::new("archive.edn")).unwrap_err();
    assert_no_engine(&e, "graph import into the store ladybug:");
    let e = graph::fork(&lb, cwd, Path::new("archive.edn")).unwrap_err();
    assert_no_engine(&e, "graph import --fork into the store ladybug:");
    assert!(!cwd.join("out.edn").exists());
    assert!(!cwd.join("store").exists());
}

const F01: &str = include_str!("fixtures/s02-instance-issue-plan.edn");

#[test]
fn frozen_instance_functions_are_unsupported() {
    let dir = tempfile::tempdir().unwrap();
    let db = dir.path().join("frozen");
    let inst_file = dir.path().join("inst.edn");
    std::fs::write(&inst_file, F01).unwrap();
    let opts = ResumeOptions::new("tester");
    let inst: Instance = pim_app::document::resume(F01.as_bytes(), &opts).unwrap();
    let errs: Vec<(DocumentError, &str)> = vec![
        (frozen::restore(F01.as_bytes(), &db).unwrap_err(), "restore"),
        (
            frozen::restore_with(F01.as_bytes(), &db, || panic!("no hook")).unwrap_err(),
            "restore",
        ),
        (frozen::freeze(&inst, &db).unwrap_err(), "freeze"),
        (
            frozen::freeze_file(&inst_file, &db, frozen::DEFAULT_BUSY_TIMEOUT).unwrap_err(),
            "freeze",
        ),
        (
            frozen::open_frozen(&db, &opts).expect_err("refused"),
            "open",
        ),
        (frozen::export_frozen(&db).unwrap_err(), "export"),
        (
            frozen::export_frozen_definition(&db).unwrap_err(),
            "definition export",
        ),
        (
            frozen::with_frozen(
                &db,
                &opts,
                &frozen::FrozenOptions::default(),
                |_| -> Result<(), DocumentError> { panic!("never runs") },
            )
            .expect_err("refused"),
            "operation",
        ),
    ];
    for (e, what) in errs {
        assert_doc_no_engine(&e, &format!("{what} of the frozen instance store"));
    }
    assert!(!db.exists());
    assert_eq!(std::fs::read_to_string(&inst_file).unwrap(), F01);
}

#[derive(clap::Parser)]
struct DocCli {
    #[command(flatten)]
    doc: doccmd::DocArgs,
}

fn doc(argv: &[&str], cwd: &Path) -> Result<serde_json::Value, DocumentError> {
    let m = DocCli::command()
        .try_get_matches_from(std::iter::once("doc").chain(argv.iter().copied()))
        .unwrap_or_else(|e| panic!("{argv:?}: {e}"));
    let cli = DocCli::from_arg_matches(&m).unwrap();
    doccmd::run(&cli.doc, &GlobalArgs::default(), cwd).map(|(v, _)| v)
}

/// Every positional and required option of subcommand `name`, filled in:
/// the first positional is the instance (or source file), `db` the store,
/// and `definition` (read before the store, by `update`) the document `doc`.
fn filled(name: &str, inst: &str, db: &str, doc: &str) -> Vec<String> {
    let cmd = DocCli::command();
    let sub = cmd.find_subcommand(name).expect(name);
    let mut argv = vec![name.to_string()];
    let mut first = true;
    for a in sub.get_arguments().filter(|a| a.is_required_set()) {
        let value = match a.get_id().as_str() {
            "db" => db.to_string(),
            "definition" => doc.to_string(),
            _ if first => inst.to_string(),
            "outputs" | "result" | "params" => "{}".to_string(),
            _ => "x".to_string(),
        };
        if a.is_positional() {
            first = false;
            argv.push(value);
        } else if let Some(long) = a.get_long() {
            argv.push(format!("--{long}"));
            argv.push(value);
        }
    }
    argv
}

#[test]
fn every_frozen_doc_form_and_freeze_and_restore_are_unsupported() {
    let dir = tempfile::tempdir().unwrap();
    let cwd = dir.path();
    std::fs::write(cwd.join("inst.edn"), F01).unwrap();
    let db = cwd.join("frozen");
    let db_s = db.display().to_string();
    let doc_s = cwd.join("inst.edn").display().to_string();
    let cmd = DocCli::command();
    let forms: Vec<String> = cmd
        .get_subcommands()
        .map(|s| s.get_name().to_string())
        .filter(|n| {
            [
                "show", "ready", "claim", "close", "reopen", "set", "update", "export",
            ]
            .contains(&n.as_str())
                || n.starts_with("run-")
        })
        .collect();
    assert!(forms.len() >= 14, "{forms:?}");
    for form in &forms {
        let mut argv = vec!["--frozen".to_string()];
        argv.extend(filled(form, &db_s, &db_s, &doc_s));
        let refs: Vec<&str> = argv.iter().map(String::as_str).collect();
        let e = doc(&refs, cwd).expect_err(form);
        assert_doc_no_engine(&e, "of the frozen instance store");
    }
    let e = doc(&["export", &db_s, "--definition", "--frozen"], cwd).unwrap_err();
    assert_doc_no_engine(&e, "open of the frozen instance store");
    for form in ["freeze", "restore"] {
        let argv = filled(form, &doc_s, &db_s, &doc_s);
        let refs: Vec<&str> = argv.iter().map(String::as_str).collect();
        let e = doc(&refs, cwd).expect_err(form);
        assert_doc_no_engine(&e, &format!("{form} of the frozen instance store"));
    }
    assert!(!db.exists());
}

#[test]
fn the_manifest_omits_the_ladybug_backends() {
    let m = capabilities::manifest();
    assert_eq!(m["contract"]["version"], capabilities::CONTRACT_VERSION);
    assert_eq!(m["contract"]["compatible"], json!(capabilities::COMPATIBLE));
    assert_eq!(m["build"]["features"], json!({"ladybug": false}));
    assert!(m["build"]["native"].is_null());
    let backends = m["backends"].as_object().unwrap();
    assert_eq!(
        backends.keys().map(String::as_str).collect::<Vec<_>>(),
        ["edn", "offline"]
    );
    let er = &m["capabilities"]["export_restore"];
    assert_eq!(er["backends"], json!(["edn"]));
    assert_eq!(er["owner_reconcile_backends"], json!([]));
    assert_eq!(
        er["operations"],
        json!(["graph export", "graph import", "graph import --fork"])
    );
    let oi = &m["capabilities"]["offline_inspection"];
    assert_eq!(oi["backends"], json!(["edn"]));
    assert_eq!(
        oi["sources"],
        json!(["graph export file", "edn store file"])
    );
    // No other entry names a Ladybug backend or the owner.
    let text = serde_json::to_string(&m).unwrap();
    assert!(!text.contains("ladybug:"), "{text}");
    assert!(!text.contains("\"ladybug-memory\""), "{text}");
    assert!(!text.contains("owner reconcile"), "{text}");
    assert!(!text.contains("stopped store directory"), "{text}");
}
