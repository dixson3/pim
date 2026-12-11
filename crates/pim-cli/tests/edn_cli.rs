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

#[test]
fn shared_reader_admits_cli_readers_and_excludes_writers() {
    let (dir, path) = issue_store();
    let reader = pim_app::edn::open(
        &path,
        pim_core::ReplicaId::new("reader"),
        pim_app::OpenMode::ReadOnly,
        std::time::Duration::ZERO,
        false,
    )
    .unwrap();
    let run = |args: &[&str]| pim_env(dir.path(), args, None, &[("PIM_EDN_LOCK_TIMEOUT_MS", "0")]);
    let before = fs::read(&path).unwrap();
    let (code, value) = run(&["node", "list", "--store", EDN]);
    assert_eq!(code, 0, "{value}");
    let (code, value) = run(&["ready", "--store", EDN]);
    assert_eq!(code, 0, "{value}");
    let writer = ["node", "create", "--kind", "task", "--raw", "--store", EDN];
    assert_eq!(run(&writer).1["error"]["code"], "db_busy");
    assert_eq!(fs::read(&path).unwrap(), before);
    drop(reader);
    let (code, value) = run(&writer);
    assert_eq!(code, 0, "{value}");
}

#[test]
fn gate_child_opens_committed_edn_and_a_competing_commit_invalidates_the_parent() {
    use pim_core::gate::{Condition, GateSpec, create_gate};
    let (dir, path) = issue_store();
    for write in [false, true] {
        let command = if write {
            "node create --raw --kind task"
        } else {
            "node list"
        };
        let binary = if cfg!(windows) {
            "%PIM_TEST_BINARY%"
        } else {
            "$PIM_TEST_BINARY"
        };
        let target = if cfg!(windows) {
            "%PIM_TEST_TARGET%"
        } else {
            "$PIM_TEST_TARGET"
        };
        let script = format!(
            "\"{binary}\" --json --store edn:notes.edn node show \"{target}\" > observed.json && \"{binary}\" --store edn:notes.edn {command}"
        );
        let spec = GateSpec::single(Condition::command("child", script));
        let id = {
            let mut store = pim_app::edn::open(
                &path,
                pim_core::ReplicaId::new("seed"),
                pim_app::OpenMode::Existing,
                std::time::Duration::ZERO,
                false,
            )
            .unwrap();
            let gate = create_gate(&spec, pim_core::Props::new()).unwrap();
            store
                .apply(&pim_core::Namespace::new("local"), vec![gate])
                .unwrap()
                .created[0]
                .to_hex()
        };
        let before = commands(&path);
        let batch = json!([
            {"verb": "label_add", "args": {"id": id, "label": "staged"}},
            {"verb": "resolve", "args": {"gate": id}}
        ])
        .to_string();
        let (code, value) = pim_env(
            dir.path(),
            &["batch", "--store", EDN],
            Some(&batch),
            &[
                ("PIM_TEST_TARGET", &id),
                ("PIM_TEST_BINARY", env!("CARGO_BIN_EXE_pim")),
                ("PIM_EDN_LOCK_TIMEOUT_MS", "0"),
            ],
        );
        let observed: Value =
            serde_json::from_slice(&fs::read(dir.path().join("observed.json")).unwrap()).unwrap();
        assert_eq!(observed["data"]["node"]["id"], id);
        assert!(observed["data"]["node"].get("labels").is_none());
        let final_state = ok(dir.path(), &["node", "show", &id, "--store", EDN]);
        if write {
            assert!(final_state["data"]["node"].get("labels").is_none());
            assert_eq!(value["error"]["code"], "conflict", "{value}");
            let gate = ok(dir.path(), &["gate", &id, "--store", EDN]);
            assert_eq!(gate["data"]["closed"], false);
        } else {
            assert_eq!(code, 0, "{value}");
            assert_eq!(
                value["data"]["results"][1]["data"]["closed_now"], true,
                "{value}"
            );
            assert_eq!(final_state["data"]["node"]["labels"], json!(["staged"]));
        }
        assert_eq!(commands(&path), before + 1);
    }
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
    assert!(!configured.path().join(".pim/store.edn").exists());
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
    assert_eq!(refused(p, &["create", "refused"]), "wal_error");
    assert_eq!(fs::read(&file).unwrap(), flipped);

    // A file truncated inside its header.
    let short = &good[..20];
    fs::write(&file, short).unwrap();
    assert_eq!(refused(p, &["node", "list"]), "wal_error");
    assert_eq!(refused(p, &["node", "close", &id]), "wal_error");
    assert_eq!(refused(p, &["create", "refused"]), "wal_error");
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
        &["graph", "export", "file:busy.edn"][..],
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

    assert!(!p.join("busy.edn").exists());
    assert_eq!(
        ok(p, &["--store", "offline:notes.edn", "node", "list"])["data"]["count"],
        1
    );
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
fn graph_export_keeps_identity_and_rejects_a_log_named_base_path() {
    let (dir, file) = issue_store();
    let p = dir.path();
    let before = fs::read(&file).unwrap();
    let captured = &ok(p, &["graph", "export", "file:out.edn"])["data"];
    let store = store_file(&file);
    assert_eq!(captured["head"], store.head());
    assert_eq!(captured["store_id"], store.header.id);
    assert_eq!(captured["journal_id"], store.genesis());
    assert_eq!(fs::read(&file).unwrap(), before);
    assert_eq!(refused(p, &["graph", "export", "file:out.edn"]), "conflict");
    let retry = ok(p, &["graph", "export", "file:retry.edn"]);
    assert_eq!(retry["data"]["head"], captured["head"]);
    assert_eq!(
        fs::read(p.join("out.edn")).unwrap(),
        fs::read(p.join("retry.edn")).unwrap()
    );

    ok(
        p,
        &[
            "--store",
            "edn:exact.edn",
            "graph",
            "import",
            "file:out.edn",
        ],
    );
    assert_eq!(fs::read(p.join("exact.edn")).unwrap(), before);
    assert_eq!(
        refused(p, &["graph", "export", "file:notes-log.edn"]),
        "conflict"
    );
    #[cfg(unix)]
    {
        std::os::unix::fs::symlink(p, p.join("alias")).unwrap();
        assert_eq!(
            refused(p, &["graph", "export", "file:alias/notes-log.edn"]),
            "conflict"
        );
    }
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

#[test]
fn archived_snapshot_and_sidecar_restore_exactly_and_fork() {
    let (dir, file) = issue_store();
    let p = dir.path();
    ok(p, &["create", "before snapshot"]);
    ok(p, &["compress", "--log", "sidecar"]);
    ok(p, &["create", "after snapshot"]);
    let source = ok(p, &["node", "list"]);
    let snapshot = store_file(&file).snapshot.unwrap();
    let log_path = p.join("notes-log.edn");
    let log = fs::read(&log_path).unwrap();
    let commands = pim_document::store_file::read_sidecar(&log)
        .unwrap()
        .commands;
    let before = fs::read(&file).unwrap();
    let captured = ok(p, &["graph", "export", "file:archive.edn"]);
    assert_eq!(captured["data"]["snapshot_seq"], snapshot.seq);
    assert_eq!(captured["data"]["head"], commands.last().unwrap().digest());
    fs::write(p.join("archive-log.edn"), b"unrelated sidecar").unwrap();
    for uri in ["offline:archive.edn", "offline:notes.edn"] {
        let read = ok(p, &["--store", uri, "node", "list"]);
        assert_eq!(read["data"]["nodes"], source["data"]["nodes"]);
        assert_eq!(read["data"]["count"], 2);
    }
    assert_eq!(fs::read(&file).unwrap(), before);
    assert_eq!(fs::read(&log_path).unwrap(), log);
    fs::remove_file(&file).unwrap();
    fs::remove_file(&log_path).unwrap();
    let archive = p.join("archive.edn");
    let bytes = fs::read(&archive).unwrap();
    let orphan = p.join("orphan-log.edn");
    fs::write(&orphan, b"existing log").unwrap();
    assert_eq!(
        refused(
            p,
            &[
                "--store",
                "edn:orphan.edn",
                "graph",
                "import",
                "file:archive.edn"
            ]
        ),
        "conflict"
    );
    assert!(!p.join("orphan.edn").exists());
    assert_eq!(fs::read(&orphan).unwrap(), b"existing log");
    let restored = ok(p, &["--store", EDN, "graph", "import", "file:archive.edn"]);
    assert_eq!(restored["data"]["head"], captured["data"]["head"]);
    let copy = store_file(&file);
    assert_eq!(copy.header.id, captured["data"]["store_id"]);
    assert_eq!(copy.snapshot.as_ref(), Some(&snapshot));
    assert_eq!(copy.commands, commands);
    assert_eq!(
        refused(p, &["graph", "import", "file:archive.edn"]),
        "conflict"
    );
    ok(
        p,
        &[
            "--store",
            "edn:fork.edn",
            "graph",
            "import",
            "file:archive.edn",
            "--fork",
        ],
    );
    let fork = store_file(&p.join("fork.edn"));
    assert_ne!(fork.header.id, copy.header.id);
    assert_ne!(fork.head(), copy.head());
    let base = fork.snapshot.as_ref().unwrap();
    assert_eq!(base.seq, 0);
    assert_eq!(base.head, fork.genesis());
    assert_eq!(base.base, snapshot.base);
    assert_eq!(fork.commands.len(), commands.len());
    for (forked, original) in fork.commands.iter().zip(commands) {
        assert_eq!(forked.events, original.events);
    }
    ok(p, &["--store", "edn:fork.edn", "create", "after fork"]);
    assert_eq!(
        refused(
            p,
            &[
                "--store",
                "ladybug:db",
                "graph",
                "import",
                "file:archive.edn"
            ]
        ),
        "unsupported"
    );
    assert!(!p.join("db").exists());
    let last = bytes[..bytes.len() - 1]
        .iter()
        .rposition(|&b| b == b'\n')
        .unwrap();
    fs::write(&archive, &bytes[..=last]).unwrap();
    assert_eq!(
        refused(
            p,
            &[
                "--store",
                "edn:bad.edn",
                "graph",
                "import",
                "file:archive.edn"
            ]
        ),
        "invalid_args"
    );
    assert!(!p.join("bad.edn").exists());
}
