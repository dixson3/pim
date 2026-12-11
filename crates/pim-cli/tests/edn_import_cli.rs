//! `pim --store edn:NEW.edn graph import file:backup.edn` (ADR 0021, plan
//! `edn-file-journal`, task `import`): a new `edn:` store from a graph
//! export of a `ladybug:` store, with the same events and command
//! boundaries under a new store id. Stores are tempdir stores; cwd is
//! explicit.
//!
//! Author: James Dixson (`dixson3`). License: MIT.

mod support;

use std::fs;
use std::path::Path;

use pim_document::store_file::{LogMode, Sidecar, StoreContent, read_store};
use serde_json::{Value, json};

const EDN: &str = "edn:notes.edn";
const LADYBUG: &str = "ladybug:store";

fn pim(cwd: &Path, args: &[&str]) -> (i32, Value) {
    let out = support::pim_command()
        .current_dir(cwd)
        .env("PIM_ACTOR", "tester")
        .env_remove("PIM_EDN_LOCK_TIMEOUT_MS")
        .arg("--json")
        .args(args)
        .output()
        .unwrap();
    let v: Value = serde_json::from_slice(&out.stdout).unwrap_or_else(|e| {
        panic!(
            "pim {args:?}: stdout is not JSON ({e}): {}{}",
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        )
    });
    (out.status.code().unwrap(), v)
}

/// Run on `store`; the command must succeed.
fn ok(cwd: &Path, store: &str, args: &[&str]) -> Value {
    let full: Vec<&str> = ["--store", store].iter().chain(args).copied().collect();
    let (code, v) = pim(cwd, &full);
    assert_eq!(code, 0, "pim {full:?}: {v}");
    v
}

/// Run on `store`; the command must be refused. Its error code.
fn refused(cwd: &Path, store: &str, args: &[&str]) -> String {
    let full: Vec<&str> = ["--store", store].iter().chain(args).copied().collect();
    let (code, v) = pim(cwd, &full);
    assert_ne!(code, 0, "pim {full:?} was not refused: {v}");
    v["error"]["code"].as_str().unwrap().to_string()
}

fn node_id(v: &Value) -> String {
    v["data"]["node"]["id"].as_str().unwrap().to_string()
}

fn names(dir: &Path) -> Vec<String> {
    let mut v: Vec<String> = fs::read_dir(dir)
        .unwrap()
        .map(|e| e.unwrap().file_name().into_string().unwrap())
        .collect();
    v.sort();
    v
}

/// The edn store file and its sidecar, validated together.
fn content(dir: &Path) -> StoreContent {
    let sidecar = fs::read(dir.join("notes-log.edn")).ok();
    read_store(
        &fs::read(dir.join("notes.edn")).unwrap(),
        sidecar.as_deref(),
    )
    .unwrap_or_else(|e| panic!("the store does not validate: {e:?}"))
}

/// A `ladybug:` store with two namespaces bound to different apps, a
/// mounted definition and a completed process run, exported to
/// `backup.edn`. Returns the run id.
fn source(cwd: &Path) -> String {
    let lb = |args: &[&str]| ok(cwd, LADYBUG, args);
    lb(&["init", "--app", "issue"]);
    lb(&["init", "--app", "guidance", "--namespace", "rules"]);
    let a = node_id(&lb(&["create", "first task"]));
    let b = node_id(&lb(&["create", "second task", "--needs", &a]));
    lb(&["claim", &a]);
    lb(&["close", &a, "--reason", "done"]);
    lb(&["label", "add", &b, "late"]);
    lb(&["comment", &b, "a remark"]);
    lb(&["node", "update", &b, "--set", "note=draft"]);
    lb(&["edge", "add", &b, &a, "--type", "related"]);
    lb(&[
        "--namespace",
        "rules",
        "--raw",
        "node",
        "create",
        "--kind",
        "note",
        "--prop",
        "title=a rule",
    ]);

    let definition =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/tutorial/publication.edn");
    fs::copy(definition, cwd.join("a.edn")).unwrap();
    lb(&["graph", "mount", "file:a.edn", "--as", "pub-a"]);
    let started = lb(&["--namespace", "reviews", "run", "start", "pub-a#publish"]);
    let run = started["data"]["run"].as_str().unwrap().to_string();
    for _ in 0..6 {
        let shown = lb(&["--namespace", "reviews", "run", "show", &run]);
        if shown["data"]["completed"] == true {
            break;
        }
        let occurrence = shown["data"]["actionable"][0]["occurrence"]
            .as_str()
            .unwrap_or_else(|| panic!("nothing actionable: {shown}"))
            .to_string();
        lb(&["--namespace", "reviews", "run", "claim", &occurrence]);
        let mut complete = vec!["--namespace", "reviews", "run", "complete", &occurrence];
        // A gateway takes its route from its predecessor's outputs.
        if shown["data"]["actionable"][0]["kind"] != "exclusive-gateway" {
            complete.extend([
                "--result",
                "\"done\"",
                "--outputs",
                "{\"route\":\"accept\"}",
            ]);
        }
        lb(&complete);
    }
    let shown = lb(&["--namespace", "reviews", "run", "show", &run]);
    assert_eq!(shown["data"]["completed"], true, "{shown}");

    lb(&["graph", "export", "file:backup.edn"]);
    run
}

/// Drop store identity and receipt fields.
fn scrub(v: &Value, top: bool) -> Value {
    match v {
        Value::Object(m) => Value::Object(
            m.iter()
                .filter(|(k, v)| {
                    !(k.as_str() == "store" || (top && k.as_str() == "command" && v.is_object()))
                })
                .map(|(k, v)| (k.clone(), scrub(v, false)))
                .collect(),
        ),
        Value::Array(a) => Value::Array(a.iter().map(|v| scrub(v, false)).collect()),
        other => other.clone(),
    }
}

/// Node list and, for every node, node show and edge list (both
/// directions) in every namespace; ready --explain, namespace list, app
/// list, run show and graph mounts.
fn reads(cwd: &Path, store: &str, run: &str) -> Vec<(String, Value)> {
    let mut out = Vec::new();
    let mut read = |args: &[&str]| -> Value {
        let v = ok(cwd, store, args);
        out.push((args.join(" "), scrub(&v, true)));
        v
    };
    for ns in ["local", "rules", "reviews"] {
        let listed = read(&["--namespace", ns, "node", "list"]);
        let ids: Vec<String> = listed["data"]["nodes"]
            .as_array()
            .unwrap()
            .iter()
            .map(|n| n["id"].as_str().unwrap().to_string())
            .collect();
        assert!(!ids.is_empty(), "{ns} is empty");
        for id in &ids {
            read(&["--namespace", ns, "node", "show", id]);
            read(&["--namespace", ns, "edge", "list", id]);
            read(&["--namespace", ns, "edge", "list", id, "--incoming"]);
        }
    }
    read(&["ready", "--explain"]);
    read(&["namespace", "list"]);
    read(&["app", "list"]);
    read(&["graph", "mounts"]);
    read(&["--namespace", "reviews", "run", "show", run]);
    out
}

/// Exported commands that carry events, and the export's events in
/// command order.
fn exported(cwd: &Path) -> (usize, Vec<pim_core::Iota>) {
    support::stop_owner(&cwd.join("store"));
    let backup = pim_ladybug::LadybugStore::backup_authority_at(cwd.join("store")).unwrap();
    let with_events = backup
        .commands
        .iter()
        .filter(|c| !c.envelope.events.is_empty())
        .count();
    let events = backup
        .commands
        .iter()
        .flat_map(|c| c.envelope.events.iter().map(|e| e.iota.clone()))
        .collect();
    (with_events, events)
}

#[test]
fn an_export_of_a_ladybug_store_becomes_an_edn_store_with_the_same_data() {
    let dir = tempfile::tempdir().unwrap();
    let p = dir.path();
    let run = source(p);
    let backup = fs::read(p.join("backup.edn")).unwrap();
    let expected = reads(p, LADYBUG, &run);

    let report = ok(p, EDN, &["graph", "import", "file:backup.edn"]);
    let got = reads(p, EDN, &run);
    assert_eq!(got.len(), expected.len());
    for ((name, g), (_, e)) in got.iter().zip(&expected) {
        assert_eq!(
            g, e,
            "`{name}` differs between the ladybug and the edn store"
        );
    }

    // The same events, in the same commands, under a new store id.
    let (commands, events) = exported(p);
    let c = content(p);
    assert_eq!(c.file.commands.len(), commands);
    assert!(commands > 15, "{commands}");
    assert!(c.file.snapshot.is_none());
    assert_eq!(c.file.header.log, LogMode::Inline);
    assert!(matches!(c.sidecar, Sidecar::Absent));
    let imported: Vec<pim_core::Iota> = c
        .file
        .commands
        .iter()
        .flat_map(|c| c.events.iter().cloned())
        .collect();
    assert!(
        imported == events,
        "events, actors, replicas and timestamps differ ({} imported, {} exported)",
        imported.len(),
        events.len()
    );
    assert!(c.file.commands.iter().all(|c| !c.events.is_empty()));
    let d = &report["data"];
    assert_eq!(d["commands"], json!(commands));
    assert_eq!(d["events"], json!(events.len()));
    assert_eq!(d["store_id"], json!(c.file.header.id));
    assert_ne!(d["store_id"], d["source_store_id"]);
    assert_eq!(d["head"], json!(c.head()));

    // The export is only read, and nothing else is left behind.
    assert_eq!(fs::read(p.join("backup.edn")).unwrap(), backup);
    assert_eq!(
        names(p),
        [
            ".pim",
            "a.edn",
            "backup.edn",
            "notes.edn",
            "notes.edn.lock",
            "store"
        ]
    );

    // A further write succeeds and its stamp is above every imported event.
    let high = events.iter().map(|e| e.lamport).max().unwrap();
    ok(p, EDN, &["create", "after the import"]);
    let now = content(p);
    assert_eq!(now.file.commands.len(), commands + 1);
    let written = &now.file.commands.last().unwrap().events;
    assert!(
        written.iter().all(|e| e.lamport > high),
        "{written:?} vs {high}"
    );
    assert_eq!(ok(p, EDN, &["node", "list"])["data"]["count"], json!(3));

    // The same file imports into a ladybug: store as before, and --fork still works there.
    ok(
        p,
        "ladybug:restored",
        &["graph", "import", "file:backup.edn"],
    );
    ok(
        p,
        "ladybug:forked",
        &["graph", "import", "file:backup.edn", "--fork"],
    );
    // A restore keeps the source identity, so only the fork is served
    // next to the source.
    assert!(p.join("restored").is_dir());
    let listed = ok(p, "ladybug:forked", &["node", "list"]);
    assert_eq!(listed["data"]["count"], json!(2));
    support::stop_owner(&p.join("forked"));
}

#[test]
fn an_import_creates_the_store_whole_or_not_at_all() {
    let dir = tempfile::tempdir().unwrap();
    let p = dir.path();
    ok(p, LADYBUG, &["init", "--app", "issue"]);
    let a = node_id(&ok(p, LADYBUG, &["create", "kept"]));
    ok(p, LADYBUG, &["close", &a, "--reason", "done"]);
    ok(p, LADYBUG, &["graph", "export", "file:backup.edn"]);
    let (commands, _) = exported(p);
    let work = p.join("work");
    fs::create_dir(&work).unwrap();
    let backup = fs::read(p.join("backup.edn")).unwrap();
    fs::write(work.join("backup.edn"), &backup).unwrap();
    let w = work.as_path();

    // --fork is refused: the import always creates a new identity.
    assert_eq!(
        refused(w, EDN, &["graph", "import", "file:backup.edn", "--fork"]),
        "invalid_args"
    );
    assert_eq!(names(w), ["backup.edn"]);

    // A backup whose last command is corrupted: no destination, no temporary file.
    let text = String::from_utf8(backup.clone()).unwrap();
    let at = text
        .rfind("\"closed\"")
        .expect("the close in the last command");
    let mut bad = text.clone();
    bad.replace_range(at..at + 8, "\"closeD\"");
    fs::write(w.join("bad.edn"), &bad).unwrap();
    let (code, v) = pim(w, &["--store", EDN, "graph", "import", "file:bad.edn"]);
    assert_ne!(code, 0, "{v}");
    assert_eq!(names(w), ["backup.edn", "bad.edn"]);
    // Truncated inside its last command.
    fs::write(w.join("bad.edn"), &backup[..backup.len() - 40]).unwrap();
    let (code, v) = pim(w, &["--store", EDN, "graph", "import", "file:bad.edn"]);
    assert_ne!(code, 0, "{v}");
    assert_eq!(names(w), ["backup.edn", "bad.edn"]);
    fs::remove_file(w.join("bad.edn")).unwrap();
    assert_eq!(
        refused(w, EDN, &["graph", "import", "file:missing.edn"]),
        "io_error"
    );
    assert_eq!(
        refused(
            w,
            "edn:notes-log.edn",
            &["graph", "import", "file:backup.edn"]
        ),
        "invalid_args"
    );
    assert_eq!(names(w), ["backup.edn"]);

    // With --sidecar-log every imported command is in the store file and
    // the next write creates the sidecar.
    ok(
        w,
        EDN,
        &["graph", "import", "file:backup.edn", "--sidecar-log"],
    );
    assert_eq!(names(w), ["backup.edn", "notes.edn", "notes.edn.lock"]);
    let c = content(w);
    assert_eq!(c.file.header.log, LogMode::Sidecar);
    assert_eq!(c.file.commands.len(), commands);
    let imported = fs::read(w.join("notes.edn")).unwrap();
    ok(w, EDN, &["reopen", &a]);
    assert_eq!(fs::read(w.join("notes.edn")).unwrap(), imported);
    let Sidecar::Live(log) = content(w).sidecar else {
        panic!("no live sidecar")
    };
    assert_eq!(log.commands.len(), 1);
    assert_eq!(log.header.base, c.head());

    // An existing destination is refused and unchanged: a store, and any other file.
    let log_bytes = fs::read(w.join("notes-log.edn")).unwrap();
    assert_eq!(
        refused(w, EDN, &["graph", "import", "file:backup.edn"]),
        "conflict"
    );
    assert_eq!(fs::read(w.join("notes.edn")).unwrap(), imported);
    assert_eq!(fs::read(w.join("notes-log.edn")).unwrap(), log_bytes);
    fs::write(w.join("other.edn"), b"not a store\n").unwrap();
    assert_eq!(
        refused(w, "edn:other.edn", &["graph", "import", "file:backup.edn"]),
        "conflict"
    );
    assert_eq!(fs::read(w.join("other.edn")).unwrap(), b"not a store\n");
    assert!(!w.join("other.edn.lock").exists());

    // Two imports of one export are two stores.
    ok(w, "edn:second.edn", &["graph", "import", "file:backup.edn"]);
    let second = fs::read_to_string(w.join("second.edn")).unwrap();
    assert_ne!(
        second.lines().next(),
        String::from_utf8(imported).unwrap().lines().next()
    );
    assert_eq!(fs::read(w.join("backup.edn")).unwrap(), backup);
}
