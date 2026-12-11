//! `edn:PATH` stores through the CLI (ADR 0021, plan `edn-file-journal`,
//! task `store`): one store file with an inline journal, one command form
//! per application command, the advisory lock, the torn-tail rule and the
//! refusal of every other defect. Stores are tempdir stores; cwd is
//! explicit.
//!
//! Author: James Dixson (`dixson3`). License: MIT.

mod support;

use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::Stdio;

use pim_document::store_file::{StoreFile, Tail, lock_path, read_store_file};
use serde_json::{Value, json};

const EDN: &str = "edn:notes.edn";

fn pim_env(cwd: &Path, args: &[&str], stdin: Option<&str>, envs: &[(&str, &str)]) -> (i32, Value) {
    let mut cmd = support::pim_command();
    cmd.current_dir(cwd)
        .env("PIM_ACTOR", "tester")
        .env_remove("PIM_EDN_LOCK_TIMEOUT_MS")
        .arg("--json")
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    for (k, v) in envs {
        cmd.env(k, v);
    }
    let mut child = cmd.spawn().unwrap();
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

fn pim(cwd: &Path, args: &[&str]) -> (i32, Value) {
    pim_env(cwd, args, None, &[])
}

/// Run a command that must succeed; the whole envelope.
fn ok(cwd: &Path, args: &[&str]) -> Value {
    let (code, v) = pim(cwd, args);
    assert_eq!(code, 0, "pim {args:?}: {v}");
    v
}

/// Run a command that must be refused; its error code.
fn refused(cwd: &Path, args: &[&str]) -> String {
    let (code, v) = pim(cwd, args);
    assert_ne!(code, 0, "pim {args:?} was not refused: {v}");
    assert_eq!(v["ok"], json!(false), "{v}");
    v["error"]["code"].as_str().unwrap().to_string()
}

fn node_id(v: &Value) -> String {
    v["data"]["node"]["id"].as_str().unwrap().to_string()
}

/// The validated store file.
fn store_file(path: &Path) -> StoreFile {
    read_store_file(&fs::read(path).unwrap())
        .unwrap_or_else(|e| panic!("{} does not validate: {e:?}", path.display()))
}

/// Number of command forms in the (valid) store file.
fn commands(path: &Path) -> usize {
    store_file(path).commands.len()
}

/// A fresh issue store at `notes.edn` in a new directory.
fn issue_store() -> (tempfile::TempDir, PathBuf) {
    let dir = tempfile::tempdir().unwrap();
    ok(dir.path(), &["init", "--store", EDN, "--app", "issue"]);
    let file = dir.path().join("notes.edn");
    (dir, file)
}

/// Drop what legitimately differs between backends: the store locator,
/// the owner's command receipt and wall-clock timestamps.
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
        Value::Number(n) if n.as_u64().is_some_and(|n| n >= 1_000_000_000_000) => json!(0),
        other => other.clone(),
    }
}

/// The issue flow and a process run. `store` is passed as `--store` to
/// every command after `init` when given; otherwise the commands find the
/// store through `.pim/pim.json`, which `init --store` wrote.
fn flow(cwd: &Path, locator: &str, explicit: bool) -> Vec<Value> {
    let mut out = Vec::new();
    ok(cwd, &["init", "--store", locator, "--app", "issue"]);
    let mut run = |args: &[&str], stdin: Option<&str>| -> Value {
        let mut full: Vec<&str> = Vec::new();
        if explicit {
            full.extend(["--store", locator]);
        }
        full.extend(args);
        let (code, v) = pim_env(cwd, &full, stdin, &[]);
        assert_eq!(code, 0, "pim {full:?}: {v}");
        out.push(scrub(&v, true));
        v
    };

    let a = node_id(&run(&["create", "first task"], None));
    let b = node_id(&run(&["create", "second task", "--needs", &a], None));
    run(&["ready", "--explain"], None);
    run(&["claim", &a], None);
    run(&["unclaim", &a], None);
    run(&["claim", &a], None);
    run(&["close", &a, "--reason", "done"], None);
    run(&["reopen", &a], None);
    run(&["node", "list", "--prop", "status=open"], None);
    let ops = json!([
        {"verb": "close", "args": {"id": a, "reason": "swept"}},
        {"verb": "label_add", "args": {"id": b, "label": "late"}},
        {"verb": "node update", "args": {"id": b, "set": ["note=late"]}},
    ])
    .to_string();
    run(&["batch"], Some(&ops));
    run(&["node", "list"], None);

    let definition =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/tutorial/publication.edn");
    fs::copy(definition, cwd.join("a.edn")).unwrap();
    run(&["graph", "mount", "file:a.edn", "--as", "pub-a"], None);
    let started = run(
        &["--namespace", "reviews", "run", "start", "pub-a#publish"],
        None,
    );
    let id = started["data"]["run"]
        .as_str()
        .map(str::to_string)
        .unwrap_or_else(|| {
            started["data"]["run"]["id"]
                .as_str()
                .expect("run id")
                .to_string()
        });
    let occurrence = started["data"]["actionable"][0]["occurrence"]
        .as_str()
        .unwrap()
        .to_string();
    run(
        &["--namespace", "reviews", "run", "claim", &occurrence],
        None,
    );
    run(
        &[
            "--namespace",
            "reviews",
            "run",
            "complete",
            &occurrence,
            "--result",
            "\"done\"",
        ],
        None,
    );
    run(&["--namespace", "reviews", "run", "show", &id], None);
    out
}

#[test]
fn issue_flow_and_process_run_match_a_ladybug_store() {
    let ladybug = tempfile::tempdir().unwrap();
    let expected = flow(ladybug.path(), "ladybug:store", false);
    support::stop_owner(&ladybug.path().join("store"));

    // `--store edn:PATH` on every command.
    let flagged = tempfile::tempdir().unwrap();
    let got = flow(flagged.path(), EDN, true);
    assert_eq!(got.len(), expected.len());
    for (i, (g, e)) in got.iter().zip(&expected).enumerate() {
        assert_eq!(g, e, "command {i} differs with --store");
    }

    // The same store found through `.pim/pim.json`.
    let configured = tempfile::tempdir().unwrap();
    let got = flow(configured.path(), EDN, false);
    for (i, (g, e)) in got.iter().zip(&expected).enumerate() {
        assert_eq!(g, e, "command {i} differs with .pim/pim.json");
    }
    let config: Value =
        serde_json::from_slice(&fs::read(configured.path().join(".pim/pim.json")).unwrap())
            .unwrap();
    assert_eq!(config["store"], json!(EDN));
    assert!(!configured.path().join(".pim/store").exists());

    // Both files validate and hold the same number of commands.
    let n = commands(&flagged.path().join("notes.edn"));
    assert_eq!(n, commands(&configured.path().join("notes.edn")));
    assert!(n > 10, "{n}");
}

#[test]
fn a_batch_appends_one_command_form_and_a_read_appends_nothing() {
    let (dir, file) = issue_store();
    let p = dir.path();
    let a = node_id(&ok(p, &["create", "a"]));
    let b = node_id(&ok(p, &["create", "b"]));
    let before = commands(&file);
    let bytes = fs::read(&file).unwrap();
    ok(p, &["node", "list"]);
    ok(p, &["ready", "--explain"]);
    assert_eq!(fs::read(&file).unwrap(), bytes);

    let ops = json!([
        {"verb": "close", "args": {"id": a, "reason": "swept"}},
        {"verb": "label_add", "args": {"id": b, "label": "late"}},
        {"verb": "node update", "args": {"id": b, "set": ["note=late"]}},
    ])
    .to_string();
    let (code, v) = pim_env(p, &["batch"], Some(&ops), &[]);
    assert_eq!(code, 0, "{v}");
    assert_eq!(v["data"]["count"], json!(3));
    let after = store_file(&file);
    assert_eq!(after.commands.len(), before + 1);
    assert!(after.commands.last().unwrap().events.len() >= 3);
    // One form per newline-terminated line.
    let text = fs::read_to_string(&file).unwrap();
    assert_eq!(text.lines().count(), after.commands.len() + 1);
    assert!(text.ends_with('\n'));
}

#[test]
fn twenty_concurrent_processes_each_commit_one_chained_command() {
    let (dir, file) = issue_store();
    let p = dir.path();
    let before = commands(&file);
    let children: Vec<_> = (0..20)
        .map(|i| {
            support::pim_command()
                .current_dir(p)
                .env("PIM_ACTOR", "tester")
                .env_remove("PIM_EDN_LOCK_TIMEOUT_MS")
                .args(["--json", "create", &format!("node {i}")])
                .stdout(Stdio::piped())
                .stderr(Stdio::piped())
                .spawn()
                .unwrap()
        })
        .collect();
    for child in children {
        let out = child.wait_with_output().unwrap();
        assert!(
            out.status.success(),
            "{}{}",
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        );
    }
    // `read_store_file` checks every sequence number, parent and digest.
    let after = store_file(&file);
    assert_eq!(after.commands.len(), before + 20);
    assert_eq!(after.tail, Tail::Clean);
    for (i, c) in after.commands.iter().enumerate() {
        assert_eq!(c.seq, i as u64 + 1);
    }
    let listed = ok(p, &["node", "list", "--prop", "status=open"]);
    assert_eq!(listed["data"]["count"], json!(20));
}

#[test]
fn a_torn_tail_is_ignored_by_a_reader_and_truncated_by_a_writer() {
    let (dir, file) = issue_store();
    let p = dir.path();
    ok(p, &["create", "kept"]);
    let prior = fs::read(&file).unwrap();
    ok(p, &["create", "torn"]);
    let full = fs::read(&file).unwrap();
    let torn = &full[..full.len() - 25];
    assert!(torn.len() > prior.len());
    fs::write(&file, torn).unwrap();

    // A reader shows the prior state and leaves the file alone.
    let listed = ok(p, &["node", "list"]);
    assert_eq!(listed["data"]["count"], json!(1));
    assert_eq!(fs::read(&file).unwrap(), torn);

    // A writer truncates the tail and commits.
    ok(p, &["create", "after"]);
    let now = fs::read(&file).unwrap();
    assert!(now.starts_with(&prior));
    let after = store_file(&file);
    assert_eq!(after.tail, Tail::Clean);
    assert_eq!(
        after.commands.len(),
        read_store_file(&prior).unwrap().commands.len() + 1
    );
    let listed = ok(p, &["node", "list"]);
    assert_eq!(listed["data"]["count"], json!(2));
}

#[test]
fn a_missing_final_newline_is_restored_by_the_next_write() {
    let (dir, file) = issue_store();
    let p = dir.path();
    ok(p, &["create", "kept"]);
    let mut bytes = fs::read(&file).unwrap();
    assert_eq!(bytes.pop(), Some(b'\n'));
    fs::write(&file, &bytes).unwrap();
    let before = read_store_file(&bytes).unwrap();
    assert!(matches!(before.tail, Tail::Unterminated { .. }));

    // The command without its newline is committed: a reader shows it.
    assert_eq!(ok(p, &["node", "list"])["data"]["count"], json!(1));
    assert_eq!(fs::read(&file).unwrap(), bytes);

    ok(p, &["create", "next"]);
    let after = store_file(&file);
    assert_eq!(after.tail, Tail::Clean);
    assert_eq!(after.commands.len(), before.commands.len() + 1);
    let text = fs::read_to_string(&file).unwrap();
    assert_eq!(text.lines().count(), after.commands.len() + 1);
    assert_eq!(ok(p, &["node", "list"])["data"]["count"], json!(2));
}

#[test]
fn any_other_defect_is_refused_and_the_file_is_unchanged() {
    let (dir, file) = issue_store();
    let p = dir.path();
    let id = node_id(&ok(p, &["create", "kept"]));
    let good = fs::read(&file).unwrap();

    // A flipped byte in an earlier command.
    let second_line = good.iter().position(|b| *b == b'\n').unwrap() + 1;
    let mut flipped = good.clone();
    flipped[second_line + 120] ^= 0x01;
    fs::write(&file, &flipped).unwrap();
    assert_eq!(refused(p, &["node", "list"]), "wal_error");
    assert_eq!(refused(p, &["node", "close", &id]), "wal_error");
    assert_eq!(fs::read(&file).unwrap(), flipped);

    // A file truncated inside its header.
    let short = &good[..20];
    fs::write(&file, short).unwrap();
    assert_eq!(refused(p, &["node", "list"]), "wal_error");
    assert_eq!(refused(p, &["node", "close", &id]), "wal_error");
    assert_eq!(fs::read(&file).unwrap(), short);

    // Restored, the store opens again.
    fs::write(&file, &good).unwrap();
    assert_eq!(ok(p, &["node", "list"])["data"]["count"], json!(1));
}

#[cfg(unix)]
#[test]
fn creating_a_store_where_files_cannot_be_created_leaves_nothing() {
    use std::os::unix::fs::PermissionsExt;
    let dir = tempfile::tempdir().unwrap();
    let p = dir.path();
    let locked = p.join("ro");
    fs::create_dir(&locked).unwrap();
    fs::set_permissions(&locked, fs::Permissions::from_mode(0o555)).unwrap();
    let (code, v) = pim(
        p,
        &["init", "--store", "edn:ro/notes.edn", "--app", "issue"],
    );
    fs::set_permissions(&locked, fs::Permissions::from_mode(0o755)).unwrap();
    assert_ne!(code, 0, "{v}");
    assert_eq!(v["ok"], json!(false));
    let left: Vec<_> = fs::read_dir(&locked)
        .unwrap()
        .map(|e| e.unwrap().file_name())
        .collect();
    assert!(left.is_empty(), "{left:?}");
}

#[test]
fn a_missing_file_is_not_found_in_existing_mode_and_created_in_create_mode() {
    let dir = tempfile::tempdir().unwrap();
    let p = dir.path();
    assert_eq!(refused(p, &["--store", EDN, "node", "list"]), "not_found");
    assert_eq!(
        refused(p, &["--store", EDN, "node", "close", &"ab".repeat(32)]),
        "not_found"
    );
    assert_eq!(fs::read_dir(p).unwrap().count(), 0, "nothing is created");

    let app = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../apps/issue.app.edn");
    ok(p, &["--store", EDN, "app", "import", app.to_str().unwrap()]);
    let file = p.join("notes.edn");
    let created = store_file(&file);
    assert_eq!(created.commands.len(), 1);
    let text = fs::read_to_string(&file).unwrap();
    assert!(
        text.starts_with("(pim {:format :pim/store :version 1 :id "),
        "{text}"
    );
    assert!(text.lines().next().unwrap().ends_with(":log :inline})"));

    // A namespace create also creates the file.
    let other = tempfile::tempdir().unwrap();
    ok(
        other.path(),
        &["--store", EDN, "namespace", "create", "work"],
    );
    store_file(&other.path().join("notes.edn"));
}

#[test]
fn an_interrupted_init_is_completed_by_rerunning_it() {
    let (dir, file) = issue_store();
    let p = dir.path();
    let whole = store_file(&file);
    assert!(
        whole.commands.len() > 1,
        "init appends its steps as separate commands"
    );

    // Keep the header and the first step only, as if init had been
    // interrupted between two of its commands.
    let bytes = fs::read(&file).unwrap();
    let mut ends = bytes
        .iter()
        .enumerate()
        .filter(|(_, b)| **b == b'\n')
        .map(|(i, _)| i + 1);
    let cut = ends.nth(1).unwrap();
    fs::write(&file, &bytes[..cut]).unwrap();
    ok(p, &["init", "--store", EDN, "--app", "issue"]);
    assert_eq!(store_file(&file).commands.len(), whole.commands.len());
    ok(p, &["create", "works"]);

    // Rerunning a complete init writes nothing.
    let done = fs::read(&file).unwrap();
    ok(p, &["init", "--store", EDN, "--app", "issue"]);
    assert_eq!(fs::read(&file).unwrap(), done);
}

#[cfg(unix)]
#[test]
fn a_held_lock_ends_in_db_busy_also_through_a_symlink() {
    let (dir, file) = issue_store();
    let p = dir.path();
    let id = node_id(&ok(p, &["create", "kept"]));
    std::os::unix::fs::symlink(&file, p.join("link.edn")).unwrap();
    let canonical = fs::canonicalize(&file).unwrap();
    let holder = fs::OpenOptions::new()
        .read(true)
        .write(true)
        .open(lock_path(&canonical))
        .unwrap();
    holder.lock().unwrap();

    let short = [("PIM_EDN_LOCK_TIMEOUT_MS", "300")];
    let start = std::time::Instant::now();
    for args in [
        &["node", "list"][..],
        &["node", "close", &id][..],
        &["--store", "edn:link.edn", "node", "list"][..],
    ] {
        let (code, v) = pim_env(p, args, None, &short);
        assert_ne!(code, 0, "{args:?}: {v}");
        assert_eq!(v["error"]["code"], json!("db_busy"), "{args:?}: {v}");
    }
    assert!(start.elapsed() < std::time::Duration::from_secs(8));
    let (code, v) = pim_env(
        p,
        &["node", "list"],
        None,
        &[("PIM_EDN_LOCK_TIMEOUT_MS", "soon")],
    );
    assert_ne!(code, 0, "{v}");
    assert_eq!(v["error"]["code"], json!("invalid_args"), "{v}");

    holder.unlock().unwrap();
    ok(p, &["--store", "edn:link.edn", "node", "close", &id]);
    assert_eq!(
        ok(p, &["node", "list", "--prop", "status=closed"])["data"]["count"],
        json!(1)
    );
    assert!(
        !p.join("link.edn.lock").exists(),
        "the lock follows the canonical path"
    );
}

#[test]
fn an_integer_above_i64_is_refused_with_nothing_written() {
    let (dir, file) = issue_store();
    let p = dir.path();
    let id = node_id(&ok(p, &["create", "kept"]));
    let before = fs::read(&file).unwrap();
    assert_eq!(
        refused(
            p,
            &["node", "update", &id, "--set", "n=18446744073709551615"]
        ),
        "invalid_args"
    );
    assert_eq!(fs::read(&file).unwrap(), before);
    assert_eq!(ok(p, &["node", "list"])["data"]["count"], json!(1));
    ok(
        p,
        &["node", "update", &id, "--set", "n=9223372036854775807"],
    );
    assert_eq!(
        commands(&file),
        read_store_file(&before).unwrap().commands.len() + 1
    );
}

#[test]
fn graph_export_and_a_log_named_base_path_are_refused() {
    let (dir, file) = issue_store();
    let p = dir.path();
    let before = fs::read(&file).unwrap();
    assert_eq!(
        refused(p, &["graph", "export", "file:out.edn"]),
        "unsupported"
    );
    assert_eq!(fs::read(&file).unwrap(), before);
    assert!(!p.join("out.edn").exists());

    assert_eq!(
        refused(p, &["--store", "edn:notes-log.edn", "node", "list"]),
        "invalid_args"
    );
    assert_eq!(
        refused(
            p,
            &[
                "--store",
                "edn:notes-log.edn",
                "namespace",
                "create",
                "work"
            ]
        ),
        "invalid_args"
    );
    assert!(!p.join("notes-log.edn").exists());
}
