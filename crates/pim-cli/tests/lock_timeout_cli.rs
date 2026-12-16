//! `--lock-timeout-ms` through the CLI (issue #74): one flag, before or
//! after the subcommand, bounds all the EDN store-lock waits of one command
//! in total; on a `pim doc` subcommand that takes the flag it is the
//! instance-file lock wait, as before. Every child runs with
//! `PIM_EDN_LOCK_TIMEOUT_MS` removed unless a test sets it.
//!
//! Copyright (c) 2026 James Dixson (dixson3). MIT License.

mod support;

use std::collections::BTreeSet;
use std::fs::File;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::time::{Duration, Instant};

use pim_document::store_file::lock_path;
use serde_json::{Value, json};

const EDN: &str = "edn:notes.edn";

/// `(exit code, envelope, wall-clock time)` of `pim --json ARGS` in `cwd`.
fn pim_env(cwd: &Path, args: &[&str], envs: &[(&str, &str)]) -> (i32, Value, Duration) {
    let mut cmd = support::pim_command();
    cmd.current_dir(cwd)
        .env("PIM_ACTOR", "tester")
        .env_remove("PIM_EDN_LOCK_TIMEOUT_MS")
        .arg("--json")
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    for (k, v) in envs {
        cmd.env(k, v);
    }
    let start = Instant::now();
    let out = cmd.output().unwrap();
    let elapsed = start.elapsed();
    let v: Value = serde_json::from_slice(&out.stdout).unwrap_or_else(|e| {
        panic!(
            "pim {args:?}: stdout is not JSON ({e}): {}{}",
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        )
    });
    (out.status.code().unwrap(), v, elapsed)
}

fn pim(cwd: &Path, args: &[&str]) -> (i32, Value, Duration) {
    pim_env(cwd, args, &[])
}

fn ok(cwd: &Path, args: &[&str]) -> Value {
    let (code, v, _) = pim(cwd, args);
    assert_eq!(code, 0, "pim {args:?}: {v}");
    v
}

/// A fresh issue store at `notes.edn` in a new directory, made the default.
fn issue_store() -> (tempfile::TempDir, PathBuf) {
    let dir = tempfile::tempdir().unwrap();
    ok(dir.path(), &["init", "--store", EDN, "--app", "issue"]);
    let file = std::fs::canonicalize(dir.path().join("notes.edn")).unwrap();
    (dir, file)
}

/// The store's lock file on a descriptor of its own.
fn lock_file(store: &Path) -> File {
    std::fs::OpenOptions::new()
        .read(true)
        .write(true)
        .open(lock_path(store))
        .unwrap()
}

/// The exclusive store lock, held while the returned file lives.
fn hold(store: &Path) -> File {
    let f = lock_file(store);
    f.lock().unwrap();
    f
}

/// A lock-wait `db_busy`: exit 5, and `(waited_ms, lock_timeout_ms)`.
fn busy(args: &[&str], code: i32, v: &Value) -> (u64, u64) {
    assert_eq!(code, 5, "{args:?}: {v}");
    assert_eq!(v["error"]["code"], json!("db_busy"), "{args:?}: {v}");
    let d = &v["error"]["details"];
    let waited = d["waited_ms"]
        .as_u64()
        .unwrap_or_else(|| panic!("{args:?}: {v}"));
    let message = v["error"]["message"].as_str().unwrap();
    assert!(message.contains(&format!("waited {waited} ms")), "{v}");
    (waited, d["lock_timeout_ms"].as_u64().unwrap())
}

fn keys(v: &Value) -> BTreeSet<String> {
    v.as_object()
        .map(|m| m.keys().cloned().collect())
        .unwrap_or_default()
}

#[test]
fn redacting_compress_uses_the_cli_lock_timeout() {
    let (dir, store) = issue_store();
    let held = hold(&store);
    let args = &[
        "compress",
        "--redact-value",
        "absent-test-value",
        "--lock-timeout-ms=30",
    ];

    let (code, envelope, _) = pim_env(dir.path(), args, &[("PIM_EDN_LOCK_TIMEOUT_MS", "0")]);
    let (_, timeout) = busy(args, code, &envelope);
    assert_eq!(timeout, 30);

    drop(held);
    assert_eq!(ok(dir.path(), args)["data"]["redacted"], json!(0));
}

#[test]
fn the_flag_bounds_a_read_and_a_writing_app_command() {
    let (dir, store) = issue_store();
    let p = dir.path();
    let plain_ready = ok(p, &["ready"]);
    let plain_create = ok(p, &["create", "first"]);
    let held = hold(&store);

    let commands: [&[&str]; 4] = [
        &["--lock-timeout-ms", "200", "ready"],
        &["ready", "--lock-timeout-ms=200"],
        &["--lock-timeout-ms=200", "create", "t"],
        &["create", "t", "--lock-timeout-ms", "200"],
    ];
    for args in commands {
        let (code, v, elapsed) = pim(p, args);
        let (waited, wait) = busy(args, code, &v);
        assert_eq!(wait, 200, "{args:?}: {v}");
        assert!(waited >= 200, "{args:?}: {v}");
        assert!(elapsed < Duration::from_secs(3), "{args:?}: {elapsed:?}");
    }

    // 0: one attempt, no waiting.
    for args in [
        &["--lock-timeout-ms", "0", "ready"][..],
        &["create", "t", "--lock-timeout-ms", "0"],
    ] {
        let (code, v, elapsed) = pim(p, args);
        let (waited, wait) = busy(args, code, &v);
        assert_eq!(wait, 0, "{v}");
        assert!(waited < 100, "{args:?}: {v}");
        assert!(
            elapsed < Duration::from_millis(1500),
            "{args:?}: {elapsed:?}"
        );
    }

    // The flag overrides the environment.
    let slow = [("PIM_EDN_LOCK_TIMEOUT_MS", "5000")];
    for args in [
        &["--lock-timeout-ms", "200", "ready"][..],
        &["create", "t", "--lock-timeout-ms", "200"],
    ] {
        let (code, v, elapsed) = pim_env(p, args, &slow);
        let (_, wait) = busy(args, code, &v);
        assert_eq!(wait, 200, "{v}");
        assert!(elapsed < Duration::from_secs(3), "{args:?}: {elapsed:?}");
    }

    // An unparsable value is a usage error before any lock is taken (the
    // environment's 5000 ms would otherwise show).
    for args in [
        &["--lock-timeout-ms", "abc", "ready"][..],
        &["ready", "--lock-timeout-ms=-1"],
        &["create", "t", "--lock-timeout-ms", "1.5"],
    ] {
        let (code, v, elapsed) = pim_env(p, args, &slow);
        assert_eq!(code, 2, "{args:?}: {v}");
        assert_eq!(v["error"]["code"], json!("invalid_args"), "{v}");
        assert!(
            v["error"]["message"]
                .as_str()
                .unwrap()
                .contains("--lock-timeout-ms"),
            "{v}"
        );
        assert!(
            elapsed < Duration::from_millis(1500),
            "{args:?}: {elapsed:?}"
        );
    }

    // With the lock free the commands succeed, with the envelope's keys.
    drop(held);
    for args in [
        &["--lock-timeout-ms", "200", "ready"][..],
        &["ready", "--lock-timeout-ms", "200"],
    ] {
        let v = ok(p, args);
        assert_eq!(keys(&v), keys(&plain_ready), "{v}");
        assert_eq!(keys(&v["data"]), keys(&plain_ready["data"]), "{v}");
    }
    let v = ok(p, &["create", "second", "--lock-timeout-ms", "200"]);
    assert_eq!(keys(&v), keys(&plain_create), "{v}");
    assert_eq!(keys(&v["data"]), keys(&plain_create["data"]), "{v}");
    assert_eq!(v["error"], Value::Null);
}

/// The reader open and the writer open of one writing app command share
/// one budget: the reader waits about 1500 ms, the writer only the rest.
#[cfg(unix)]
#[test]
fn the_waits_of_one_command_share_one_budget() {
    let (dir, store) = issue_store();
    let (locked_tx, locked_rx) = std::sync::mpsc::channel();
    let (stop_tx, stop_rx) = std::sync::mpsc::channel::<()>();
    let holder = std::thread::spawn(move || {
        let f = lock_file(&store);
        f.lock().unwrap();
        locked_tx.send(()).unwrap();
        std::thread::sleep(Duration::from_millis(1500));
        // Convert the same descriptor to a shared lock and keep it.
        f.lock_shared().unwrap();
        stop_rx.recv().ok();
    });
    locked_rx.recv().unwrap();
    let args = ["--lock-timeout-ms", "2500", "create", "t"];
    let (code, v, elapsed) = pim(dir.path(), &args);
    stop_tx.send(()).unwrap();
    holder.join().unwrap();
    let (waited, wait) = busy(&args, code, &v);
    assert_eq!(wait, 2500, "{v}");
    assert!(waited >= 2500, "{v}");
    assert!(
        elapsed < Duration::from_millis(3500),
        "two full waits would take about 4000 ms: {elapsed:?}"
    );
}

const F01: &str = "../pim-document/tests/fixtures/valid/issue-plan.edn";

/// On a `pim doc` subcommand the flag is the instance-file lock wait, after
/// the subcommand and before it, ending in `lock_unavailable` as before.
#[test]
fn on_pim_doc_the_flag_is_the_instance_file_lock_wait() {
    let dir = tempfile::tempdir().unwrap();
    let p = dir.path();
    let def = p.join("issue-plan.edn");
    std::fs::copy(Path::new(env!("CARGO_MANIFEST_DIR")).join(F01), &def).unwrap();
    let inst = p.join("plan.edn");
    let (def_s, inst_s) = (def.to_str().unwrap(), inst.to_str().unwrap());
    ok(p, &["doc", "instantiate", def_s, inst_s]);
    let held = pim_app::document::file::lock(&inst, Duration::from_secs(60)).unwrap();

    let set = ["doc", "set", inst_s, "e1", "--set", "size=3"];
    let after: Vec<&str> = set
        .iter()
        .copied()
        .chain(["--lock-timeout-ms", "200"])
        .collect();
    let before: Vec<&str> = ["--lock-timeout-ms", "200"]
        .into_iter()
        .chain(set)
        .collect();
    for args in [&after, &before] {
        let (code, v, elapsed) = pim(p, args);
        assert_eq!(code, 5, "{args:?}: {v}");
        assert_eq!(v["error"]["code"], json!("db_busy"), "{v}");
        assert_eq!(
            v["error"]["details"]["document_code"],
            json!("lock_unavailable"),
            "{v}"
        );
        assert!(v["error"]["details"].get("waited_ms").is_none(), "{v}");
        assert!(
            v["error"]["message"]
                .as_str()
                .unwrap()
                .contains("waited 200 ms"),
            "the value reached the instance-file lock: {v}"
        );
        assert!(elapsed < Duration::from_secs(3), "{args:?}: {elapsed:?}");
    }
    // A subcommand with no lock flag accepts the global, with no effect.
    ok(p, &["doc", "ready", inst_s, "--lock-timeout-ms", "5"]);
    drop(held);
    ok(p, &after);
}
