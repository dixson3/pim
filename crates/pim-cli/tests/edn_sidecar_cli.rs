//! The sidecar log of an `edn:` store through the CLI (ADR 0021, plan
//! `edn-file-journal`, task `sidecar`): `--sidecar-log` makes a command,
//! and every later one, append to `NAME-log.edn`; a sidecar that exists is
//! always loaded after the store file and receives new commands. Stores
//! are tempdir stores; cwd is explicit.
//!
//! Author: James Dixson (`dixson3`). License: MIT.

mod support;

use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::Stdio;

use pim_document::store_file::{LogMode, Sidecar, StoreContent, Tail, read_sidecar, read_store};
use serde_json::{Value, json};

const EDN: &str = "edn:notes.edn";

fn pim_stdin(cwd: &Path, args: &[&str], stdin: Option<&str>) -> (i32, Value) {
    let mut child = support::pim_command()
        .current_dir(cwd)
        .env("PIM_ACTOR", "tester")
        .env_remove("PIM_EDN_LOCK_TIMEOUT_MS")
        .arg("--json")
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    if let Some(s) = stdin {
        child.stdin.take().unwrap().write_all(s.as_bytes()).unwrap();
    }
    drop(child.stdin.take());
    let out = child.wait_with_output().unwrap();
    let v: Value = serde_json::from_slice(&out.stdout).unwrap_or_else(|e| {
        panic!(
            "pim {args:?}: stdout is not JSON ({e}): {}{}",
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        )
    });
    (out.status.code().unwrap(), v)
}

fn ok(cwd: &Path, args: &[&str]) -> Value {
    let (code, v) = pim_stdin(cwd, args, None);
    assert_eq!(code, 0, "pim {args:?}: {v}");
    v
}

/// Run a command that must be refused; its error code.
fn refused(cwd: &Path, args: &[&str]) -> String {
    let (code, v) = pim_stdin(cwd, args, None);
    assert_ne!(code, 0, "pim {args:?} was not refused: {v}");
    assert_eq!(v["ok"], json!(false), "{v}");
    v["error"]["code"].as_str().unwrap().to_string()
}

fn node_id(v: &Value) -> String {
    v["data"]["node"]["id"].as_str().unwrap().to_string()
}

fn count(cwd: &Path) -> u64 {
    ok(cwd, &["node", "list"])["data"]["count"]
        .as_u64()
        .unwrap()
}

fn files(dir: &Path) -> (PathBuf, PathBuf) {
    (dir.join("notes.edn"), dir.join("notes-log.edn"))
}

/// The store file and its sidecar, validated together.
fn content(dir: &Path) -> StoreContent {
    let (file, log) = files(dir);
    let sidecar = fs::read(&log).ok();
    read_store(&fs::read(&file).unwrap(), sidecar.as_deref())
        .unwrap_or_else(|e| panic!("the store does not validate: {e:?}"))
}

/// Number of commands in the sidecar, which must be live.
fn sidecar_commands(dir: &Path) -> usize {
    match content(dir).sidecar {
        Sidecar::Live(log) => log.commands.len(),
        other => panic!("no live sidecar: {other:?}"),
    }
}

/// Drop what differs between two separately run sequences: the store
/// locator and wall-clock timestamps.
fn scrub(v: &Value) -> Value {
    match v {
        Value::Object(m) => Value::Object(
            m.iter()
                .filter(|(k, _)| k.as_str() != "store")
                .map(|(k, v)| (k.clone(), scrub(v)))
                .collect(),
        ),
        // `node list` orders by creation time, then id: nodes that one
        // command creates may share a millisecond in one store and not in
        // the other, so listed nodes are compared in id order.
        Value::Array(a) => {
            let mut items: Vec<Value> = a.iter().map(scrub).collect();
            if !items.is_empty() && items.iter().all(|i| i["id"].is_string()) {
                items.sort_by(|x, y| x["id"].as_str().cmp(&y["id"].as_str()));
            }
            Value::Array(items)
        }
        Value::Number(n) if n.as_u64().is_some_and(|n| n >= 1_000_000_000_000) => json!(0),
        other => other.clone(),
    }
}

/// Init (with `init_flags`), then the issue flow and a process run, with
/// no further options. Returns the output of every read verb at the end.
fn flow(cwd: &Path, init_flags: &[&str]) -> Vec<(String, Value)> {
    let mut init = vec!["init", "--store", EDN, "--app", "issue"];
    init.extend(init_flags);
    ok(cwd, &init);
    let after_init = fs::read(cwd.join("notes.edn")).unwrap();

    let a = node_id(&ok(cwd, &["create", "first task"]));
    let b = node_id(&ok(cwd, &["create", "second task", "--needs", &a]));
    ok(cwd, &["claim", &a]);
    ok(cwd, &["unclaim", &a]);
    ok(cwd, &["close", &a, "--reason", "done"]);
    ok(cwd, &["reopen", &a]);
    let ops = json!([
        {"verb": "close", "args": {"id": a, "reason": "swept"}},
        {"verb": "label_add", "args": {"id": b, "label": "late"}},
        {"verb": "node update", "args": {"id": b, "set": ["note=late"]}},
    ])
    .to_string();
    let (code, v) = pim_stdin(cwd, &["batch"], Some(&ops));
    assert_eq!(code, 0, "{v}");
    ok(cwd, &["comment", &b, "a remark"]);
    let definition =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/tutorial/publication.edn");
    fs::copy(definition, cwd.join("a.edn")).unwrap();
    ok(cwd, &["graph", "mount", "file:a.edn", "--as", "pub-a"]);
    let started = ok(
        cwd,
        &["--namespace", "reviews", "run", "start", "pub-a#publish"],
    );
    let run = started["data"]["run"].as_str().unwrap().to_string();
    let occurrence = started["data"]["actionable"][0]["occurrence"]
        .as_str()
        .unwrap()
        .to_string();
    ok(
        cwd,
        &["--namespace", "reviews", "run", "claim", &occurrence],
    );
    ok(
        cwd,
        &[
            "--namespace",
            "reviews",
            "run",
            "complete",
            &occurrence,
            "--result",
            "\"done\"",
        ],
    );

    if init_flags.contains(&"--sidecar-log") {
        assert_eq!(
            fs::read(cwd.join("notes.edn")).unwrap(),
            after_init,
            "the store file is as init left it"
        );
    }

    let reads: Vec<Vec<&str>> = vec![
        vec!["node", "list"],
        vec!["node", "list", "--prop", "status=open"],
        vec!["node", "show", &a],
        vec!["node", "show", &b],
        vec!["ready", "--explain"],
        vec!["edge", "list", &b],
        vec!["namespace", "list"],
        vec!["app", "list"],
        vec!["app", "show", "issue"],
        vec!["graph", "mounts"],
        vec!["--namespace", "reviews", "node", "list"],
        vec!["--namespace", "reviews", "run", "show", &run],
        vec!["prime"],
    ];
    reads
        .iter()
        .map(|args| (args.join(" "), scrub(&ok(cwd, args))))
        .collect()
}

#[test]
fn a_sidecar_store_keeps_every_command_in_the_log_and_reads_like_an_inline_store() {
    let inline = tempfile::tempdir().unwrap();
    let expected = flow(inline.path(), &[]);
    assert!(!inline.path().join("notes-log.edn").exists());

    let dir = tempfile::tempdir().unwrap();
    let got = flow(dir.path(), &["--sidecar-log"]);
    assert_eq!(got.len(), expected.len());
    for ((name, g), (_, e)) in got.iter().zip(&expected) {
        assert_eq!(
            g, e,
            "`{name}` differs between a sidecar and an inline store"
        );
    }

    // The store file is its header alone, set to `:log :sidecar`; every
    // command, init's included, is in the log.
    let (file, _) = files(dir.path());
    let text = fs::read_to_string(&file).unwrap();
    assert_eq!(text.lines().count(), 1, "{text}");
    assert!(text.ends_with(":log :sidecar})\n"), "{text}");
    let c = content(dir.path());
    assert_eq!(c.file.header.log, LogMode::Sidecar);
    assert!(c.file.commands.is_empty());
    let Sidecar::Live(log) = &c.sidecar else {
        panic!("no live sidecar")
    };
    assert_eq!(log.header.store, c.file.header.id);
    assert_eq!(log.header.base, c.file.genesis());
    assert_eq!(log.header.seq, 0);
    assert_eq!(log.tail, Tail::Clean);
    let inline_commands = content(inline.path()).file.commands.len();
    assert_eq!(log.commands.len(), inline_commands);
    let names: Vec<String> = fs::read_dir(dir.path())
        .unwrap()
        .map(|e| e.unwrap().file_name().into_string().unwrap())
        .filter(|n| n.contains(".tmp-"))
        .collect();
    assert!(names.is_empty(), "{names:?}");
}

#[test]
fn an_inline_store_starts_a_sidecar_on_request_and_keeps_using_it() {
    let dir = tempfile::tempdir().unwrap();
    let p = dir.path();
    let (file, log) = files(p);
    ok(p, &["init", "--store", EDN, "--app", "issue"]);
    ok(p, &["create", "inline"]);
    let store_bytes = fs::read(&file).unwrap();
    let before = content(p);
    assert_eq!(before.file.header.log, LogMode::Inline);
    assert!(!log.exists());

    // An app verb with the option: the sidecar continues from the head.
    ok(p, &["create", "first in the log", "--sidecar-log"]);
    assert_eq!(fs::read(&file).unwrap(), store_bytes);
    let sidecar = read_sidecar(&fs::read(&log).unwrap()).unwrap();
    assert_eq!(sidecar.header.store, before.file.header.id);
    assert_eq!(sidecar.header.base, before.head());
    assert_eq!(sidecar.header.seq, before.seq());
    assert_eq!(sidecar.commands.len(), 1);
    assert_eq!(sidecar.commands[0].seq, before.seq() + 1);

    // Later writes without the option go to the sidecar as well.
    ok(p, &["create", "second in the log"]);
    let id = node_id(&ok(
        p,
        &[
            "node",
            "create",
            "--kind",
            "task",
            "--prop",
            "title=generic",
        ],
    ));
    ok(p, &["node", "close", &id]);
    assert_eq!(fs::read(&file).unwrap(), store_bytes);
    assert_eq!(sidecar_commands(p), 4);
    assert_eq!(content(p).seq(), before.seq() + 4);

    // Reads see inline and sidecar commands.
    assert_eq!(count(p), 4);
    assert_eq!(
        ok(p, &["node", "list", "--prop", "status=closed"])["data"]["count"],
        json!(1)
    );
    let log_bytes = fs::read(&log).unwrap();
    ok(p, &["node", "list", "--sidecar-log"]);
    assert_eq!(fs::read(&log).unwrap(), log_bytes, "a read writes nothing");

    // Without the sidecar the store file's state alone is shown.
    fs::remove_file(&log).unwrap();
    assert_eq!(count(p), 1);
    assert_eq!(fs::read(&file).unwrap(), store_bytes);
    assert!(!log.exists());
}

#[test]
fn a_sidecar_for_another_store_or_another_head_is_refused_unchanged() {
    let dir = tempfile::tempdir().unwrap();
    let p = dir.path();
    let (file, log) = files(p);
    ok(p, &["init", "--store", EDN, "--app", "issue"]);
    let id = node_id(&ok(p, &["create", "kept"]));

    // A sidecar continuing from this head, set aside.
    ok(p, &["create", "in the old log", "--sidecar-log"]);
    let old_log = fs::read(&log).unwrap();
    fs::remove_file(&log).unwrap();
    // The store file moves on; the old sidecar now names an older head.
    ok(p, &["node", "close", &id]);
    assert!(!log.exists());
    let store_bytes = fs::read(&file).unwrap();
    fs::write(&log, &old_log).unwrap();
    for args in [&["node", "list"][..], &["node", "reopen", &id][..]] {
        assert_eq!(refused(p, args), "wal_error", "{args:?}");
        assert_eq!(fs::read(&file).unwrap(), store_bytes);
        assert_eq!(fs::read(&log).unwrap(), old_log);
    }

    // A sidecar copied from a different store.
    let other = tempfile::tempdir().unwrap();
    ok(
        other.path(),
        &["init", "--store", EDN, "--app", "issue", "--sidecar-log"],
    );
    let foreign = fs::read(files(other.path()).1).unwrap();
    fs::write(&log, &foreign).unwrap();
    for args in [&["node", "list"][..], &["node", "reopen", &id][..]] {
        assert_eq!(refused(p, args), "wal_error", "{args:?}");
        assert_eq!(fs::read(&file).unwrap(), store_bytes);
        assert_eq!(fs::read(&log).unwrap(), foreign);
    }

    // Without it the store opens again.
    fs::remove_file(&log).unwrap();
    assert_eq!(count(p), 1);
}

#[test]
fn a_torn_sidecar_tail_is_repaired_by_a_writer_and_a_torn_header_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    let p = dir.path();
    let (file, log) = files(p);
    ok(
        p,
        &["init", "--store", EDN, "--app", "issue", "--sidecar-log"],
    );
    let id = node_id(&ok(p, &["create", "kept"]));
    let prior = fs::read(&log).unwrap();
    let store_bytes = fs::read(&file).unwrap();
    ok(p, &["create", "torn"]);
    let full = fs::read(&log).unwrap();
    let torn = &full[..full.len() - 25];
    assert!(torn.len() > prior.len());
    fs::write(&log, torn).unwrap();

    // A reader shows the prior state and changes nothing.
    assert_eq!(count(p), 1);
    assert_eq!(fs::read(&log).unwrap(), torn);

    // A writer truncates the tail and commits.
    let commands = sidecar_commands(p);
    ok(p, &["node", "close", &id]);
    assert!(fs::read(&log).unwrap().starts_with(&prior));
    assert_eq!(sidecar_commands(p), commands + 1);
    let Sidecar::Live(now) = content(p).sidecar else {
        panic!("no live sidecar")
    };
    assert_eq!(now.tail, Tail::Clean);
    assert_eq!(count(p), 1);
    assert_eq!(fs::read(&file).unwrap(), store_bytes);

    // A sidecar truncated inside its header is refused and left alone.
    let good = fs::read(&log).unwrap();
    let short = &good[..20];
    fs::write(&log, short).unwrap();
    for args in [&["node", "list"][..], &["node", "reopen", &id][..]] {
        assert_eq!(refused(p, args), "wal_error", "{args:?}");
        assert_eq!(fs::read(&log).unwrap(), short);
        assert_eq!(fs::read(&file).unwrap(), store_bytes);
    }
    fs::write(&log, &good).unwrap();
    assert_eq!(count(p), 1);
}

#[test]
fn a_header_set_to_sidecar_creates_its_log_without_the_option() {
    let dir = tempfile::tempdir().unwrap();
    let p = dir.path();
    let (file, log) = files(p);
    // Any create-mode open with the option records the setting.
    ok(
        p,
        &[
            "--store",
            EDN,
            "--sidecar-log",
            "namespace",
            "create",
            "work",
        ],
    );
    let store_bytes = fs::read(&file).unwrap();
    assert_eq!(sidecar_commands(p), 1);

    // The log is gone (deleted by hand): the next write starts a new one
    // from the store file's head, with no option given.
    fs::remove_file(&log).unwrap();
    ok(p, &["--store", EDN, "namespace", "create", "work"]);
    assert_eq!(fs::read(&file).unwrap(), store_bytes);
    assert_eq!(sidecar_commands(p), 1);
    let listed = ok(p, &["--store", EDN, "namespace", "list"]);
    assert_eq!(listed["data"]["namespaces"].as_array().unwrap().len(), 1);
}

#[test]
fn the_option_is_unsupported_on_other_backends() {
    let dir = tempfile::tempdir().unwrap();
    let p = dir.path();
    let memory = ["--store", "ladybug-memory:", "--sidecar-log"];
    for rest in [
        &["namespace", "create", "work"][..],
        &["node", "list", "--namespace", "work"][..],
        // An app verb: its globals come from the argv pre-scan.
        &["create", "a task"][..],
        &["init", "--app", "issue"][..],
    ] {
        let args: Vec<&str> = memory.iter().chain(rest).copied().collect();
        assert_eq!(refused(p, &args), "unsupported", "{args:?}");
    }
    // Without the option the same store works.
    ok(
        p,
        &["--store", "ladybug-memory:", "namespace", "create", "work"],
    );
    assert_eq!(fs::read_dir(p).unwrap().count(), 0);

    // A missing edn: store is still not_found, and nothing is created.
    assert_eq!(
        refused(p, &["--store", EDN, "--sidecar-log", "node", "list"]),
        "not_found"
    );
    assert_eq!(fs::read_dir(p).unwrap().count(), 0);

    // `pim prime` and `pim --help` list the option.
    let prime = ok(p, &["prime"]);
    assert!(
        prime["data"]["global_options"]
            .as_array()
            .unwrap()
            .iter()
            .any(|o| o["name"] == "--sidecar-log"),
        "{prime}"
    );
    let help = support::pim_command()
        .current_dir(p)
        .arg("--help")
        .output()
        .unwrap();
    assert!(
        String::from_utf8(help.stdout)
            .unwrap()
            .contains("--sidecar-log")
    );
}
