//! The lock wait of an `edn:` store (`lock_timeout_ms`): one budget for
//! all of a call's acquisitions, a per-call bound with `LockBudget`, and
//! the `db_busy` that reports the time actually waited.
//!
//! `PIM_EDN_LOCK_TIMEOUT_MS` is removed from the environment once, before
//! any store is opened; the precedence with the variable set is tested in
//! `edn_lock_wait_env.rs`, its own binary.
//!
//! Copyright (c) 2026 James Dixson (dixson3). MIT License.

use std::collections::BTreeMap;
use std::fs::File;
use std::path::{Path, PathBuf};
use std::sync::{Once, mpsc};
use std::time::{Duration, Instant};

use pim_embed::{LockBudget, OpenOpts, Pim, coerce_args};
use serde_json::{Value, json};

static NO_ENV: Once = Once::new();

fn no_env() {
    // SAFETY: run once, before any test of this binary opens a store or
    // reads the environment; no other code here touches the variable.
    NO_ENV.call_once(|| unsafe { std::env::remove_var(pim_app::edn::LOCK_TIMEOUT_ENV) });
}

/// A store with the `issue` app bound to namespace `iss`, set up with no
/// lock held.
fn setup() -> (tempfile::TempDir, PathBuf, String) {
    no_env();
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("s.edn");
    let store = format!("edn:{}", path.display());
    let mut p = Pim::open(
        &store,
        Some("iss"),
        OpenOpts {
            cwd: Some(dir.path().to_path_buf()),
            create: true,
            ..Default::default()
        },
    )
    .unwrap();
    p.init(dir.path().to_str().unwrap(), "issue", Value::Null)
        .unwrap();
    (dir, path, store)
}

fn handle(store: &str, cwd: &Path, lock_timeout_ms: Option<u64>) -> Pim {
    Pim::open(
        store,
        Some("iss"),
        OpenOpts {
            cwd: Some(cwd.to_path_buf()),
            lock_timeout_ms,
            ..Default::default()
        },
    )
    .unwrap()
}

/// The store's lock file, opened on its own descriptor.
fn lock_file(path: &Path) -> File {
    std::fs::OpenOptions::new()
        .read(true)
        .write(true)
        .open(pim_document::store_file::lock_path(path))
        .unwrap()
}

/// The exclusive lock, held while the returned file lives.
fn hold(path: &Path) -> File {
    let f = lock_file(path);
    f.lock().unwrap();
    f
}

fn create_args() -> BTreeMap<String, String> {
    coerce_args(json!({"title": "t"})).unwrap()
}

/// `(code, waited_ms, lock_timeout_ms)` of a lock-wait `db_busy`.
fn busy<T: std::fmt::Debug>(r: pim_core::Result<T>) -> (String, u64, u64) {
    let e = r.unwrap_err();
    let d = Value::Object(pim_app::envelope::error_details(&e));
    let waited = d["waited_ms"]
        .as_u64()
        .unwrap_or_else(|| panic!("{e}: {d}"));
    let waited_in_message = format!("waited {waited} ms");
    assert!(e.to_string().contains(&waited_in_message), "{e}");
    assert_eq!(e.exit_code(), 5);
    (
        e.code().to_string(),
        waited,
        d["lock_timeout_ms"].as_u64().unwrap(),
    )
}

#[test]
fn a_read_and_a_writing_app_command_wait_the_handle_value_once() {
    let (dir, path, store) = setup();
    let mut p = handle(&store, dir.path(), Some(200));
    let held = hold(&path);

    let start = Instant::now();
    let (code, waited, wait) = busy(p.verb("node_list", json!({})));
    let elapsed = start.elapsed();
    assert_eq!((code.as_str(), wait), ("db_busy", 200));
    assert!(waited >= 200, "{waited}");
    assert!(
        elapsed >= Duration::from_millis(200) && elapsed < Duration::from_secs(2),
        "{elapsed:?}"
    );

    let start = Instant::now();
    let (code, waited, wait) = busy(p.run("create", &create_args(), None));
    let elapsed = start.elapsed();
    assert_eq!((code.as_str(), wait), ("db_busy", 200));
    assert!(waited >= 200, "{waited}");
    assert!(
        elapsed >= Duration::from_millis(200) && elapsed < Duration::from_secs(2),
        "{elapsed:?}"
    );

    // (d) With the lock free the same calls succeed.
    drop(held);
    p.verb("node_list", json!({})).unwrap();
    let out = p.run("create", &create_args(), None).unwrap();
    assert!(out.data.is_object());
}

/// The reader open and the writer open of one writing app command share
/// one budget: the reader waits about 1000 ms, the writer only the rest.
#[cfg(unix)]
#[test]
fn the_reader_and_writer_opens_of_one_call_share_the_budget() {
    let (dir, path, store) = setup();
    let mut p = handle(&store, dir.path(), Some(1500));
    let (locked_tx, locked_rx) = mpsc::channel();
    let (stop_tx, stop_rx) = mpsc::channel::<()>();
    let lock_path = path.clone();
    let holder = std::thread::spawn(move || {
        let f = lock_file(&lock_path);
        f.lock().unwrap();
        locked_tx.send(()).unwrap();
        std::thread::sleep(Duration::from_millis(1000));
        // Convert the same descriptor to a shared lock and keep it.
        f.lock_shared().unwrap();
        stop_rx.recv().ok();
    });
    locked_rx.recv().unwrap();

    let start = Instant::now();
    let (code, waited, wait) = busy(p.run("create", &create_args(), None));
    let elapsed = start.elapsed();
    stop_tx.send(()).unwrap();
    holder.join().unwrap();
    assert_eq!((code.as_str(), wait), ("db_busy", 1500));
    assert!(waited >= 1500, "{waited}");
    assert!(
        elapsed >= Duration::from_millis(900),
        "the reader open waited for the exclusive holder: {elapsed:?}"
    );
    assert!(
        elapsed < Duration::from_millis(2200),
        "two full waits would take about 2500 ms: {elapsed:?}"
    );
}

/// A per-call bound does not change the handle's setting for later calls.
#[test]
fn a_call_bound_applies_to_that_call_only() {
    let (dir, path, store) = setup();
    let mut p = handle(&store, dir.path(), Some(5000));
    let held = hold(&path);

    let start = Instant::now();
    let r = {
        let _bound = LockBudget::enter(Some(0));
        p.verb("node_list", json!({}))
    };
    let (code, _, wait) = busy(r);
    assert_eq!((code.as_str(), wait), ("db_busy", 0));
    assert!(
        start.elapsed() < Duration::from_millis(500),
        "fails at once"
    );

    let release = std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(300));
        drop(held);
    });
    let start = Instant::now();
    p.verb("node_list", json!({})).unwrap();
    let elapsed = start.elapsed();
    release.join().unwrap();
    assert!(
        elapsed >= Duration::from_millis(250) && elapsed < Duration::from_secs(5),
        "the next call waits within the handle's 5000 ms: {elapsed:?}"
    );
}

/// A front end places several calls under one budget: what
/// `app_commands` waited is not available to the following `run`.
#[test]
fn one_budget_spans_app_commands_and_a_following_run() {
    let (dir, path, store) = setup();
    let mut p = handle(&store, dir.path(), Some(300));
    let _held = hold(&path);
    let _budget = LockBudget::enter(None);

    let start = Instant::now();
    let unresolved = p.app_commands().unwrap_err();
    let first = start.elapsed();
    let e = unresolved.typed().expect("db_busy, not an unknown command");
    let (code, waited, wait) = busy::<()>(Err(e));
    assert_eq!((code.as_str(), wait), ("db_busy", 300));
    assert!(
        waited >= 300 && first >= Duration::from_millis(300),
        "{first:?}"
    );

    let start = Instant::now();
    let (code, waited, wait) = busy(p.run("create", &create_args(), None));
    let second = start.elapsed();
    assert_eq!((code.as_str(), wait), ("db_busy", 300));
    assert!(waited >= 300, "the total of both calls: {waited}");
    assert!(
        second < Duration::from_millis(200),
        "nothing was left: one attempt: {second:?}"
    );
}

/// A read session and the free and handle functions that open the store
/// themselves honour the option.
#[test]
fn read_sessions_store_identity_and_graph_export_honour_the_option() {
    let (dir, path, store) = setup();
    let mut p = handle(&store, dir.path(), Some(200));
    let held = hold(&path);

    for (what, r) in [
        ("read_session", p.read_session().map(|_| ())),
        ("store_identity", p.store_identity().map(|_| ())),
    ] {
        let (code, waited, wait) = busy(r);
        assert_eq!((code.as_str(), wait), ("db_busy", 200), "{what}");
        assert!(waited >= 200, "{what}: {waited}");
    }
    let opts = json!({"store": store, "lock-timeout-ms": 200, "cwd": dir.path()});
    let start = Instant::now();
    let (code, waited, wait) = busy(pim_embed::graph_export_value("file:out.edn", opts.clone()));
    assert_eq!((code.as_str(), wait), ("db_busy", 200));
    assert!(waited >= 200 && start.elapsed() < Duration::from_secs(2));

    drop(held);
    p.read_session().unwrap();
    p.store_identity().unwrap();
    pim_embed::graph_export_value("file:out.edn", opts).unwrap();
}

#[cfg(feature = "ladybug")]
#[test]
fn a_store_other_than_edn_accepts_the_option() {
    no_env();
    let mut p = Pim::open(
        "ladybug-memory:",
        Some("work"),
        OpenOpts {
            create: true,
            lock_timeout_ms: Some(0),
            ..Default::default()
        },
    )
    .unwrap();
    p.verb("node_create", json!({"kind": "task"})).unwrap();
    assert_eq!(p.verb("node_list", json!({})).unwrap().data["count"], 1);
    let _bound = LockBudget::enter(Some(0));
    p.verb("node_list", json!({})).unwrap();
}

#[test]
fn the_options_refuse_unknown_keys_and_values_that_are_not_whole_milliseconds() {
    no_env();
    let code = |r: pim_core::Result<()>| r.unwrap_err().code();
    let open = |v: Value| OpenOpts::from_value(v).map(|_| ());
    let global = |v: Value| pim_embed::global_args(v).map(|_| ());
    assert!(open(json!({"lock_timeout_ms": 5})).is_ok());
    assert_eq!(
        OpenOpts::from_value(json!({})).unwrap().lock_timeout_ms,
        None
    );
    for bad in [json!(-1), json!(1.5), json!("5")] {
        assert_eq!(code(open(json!({"lock_timeout_ms": bad}))), "invalid_args");
        assert_eq!(
            code(global(json!({"lock-timeout-ms": bad}))),
            "invalid_args"
        );
    }
    assert_eq!(
        code(open(json!({"lock_timeout_ms": 5, "lock-timeout": 5}))),
        "invalid_args"
    );
    assert_eq!(code(open(json!({"bogus": 1}))), "invalid_args");
    assert!(global(json!({"lock-timeout-ms": 5})).is_ok());
    assert_eq!(
        code(global(json!({"lock_timeout_ms": 5}))),
        "invalid_args",
        "GlobalOpts keys are kebab-case"
    );
    assert_eq!(code(global(json!({"bogus": 1}))), "invalid_args");
}
