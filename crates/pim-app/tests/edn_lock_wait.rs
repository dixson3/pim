//! An `edn:` lock wait that runs out is a typed `db_busy` with the wait
//! as numbers, and the app-command resolution a front end runs before
//! argument parsing keeps it typed, so an app command under a held lock
//! reports `db_busy` and not an unknown command.
//!
//! Copyright (c) 2026 James Dixson (dixson3). MIT License.

use std::time::{Duration, Instant};

use pim_app::envelope::error_details;
use pim_app::store::GlobalArgs;
use pim_app::{OpenMode, appcmd};
use serde_json::json;

#[test]
fn app_commands_under_a_held_lock_report_db_busy_with_the_wait() {
    // SAFETY: the only test in this binary; removed before any store is opened.
    unsafe { std::env::remove_var(pim_app::edn::LOCK_TIMEOUT_ENV) };
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("s.edn");
    drop(
        pim_app::edn::open(
            &path,
            pim_core::ReplicaId::new("setup"),
            OpenMode::Create,
            Duration::ZERO,
            false,
        )
        .unwrap(),
    );
    let holder = std::fs::OpenOptions::new()
        .read(true)
        .write(true)
        .open(pim_document::store_file::lock_path(&path))
        .unwrap();
    holder.lock().unwrap();

    let global = GlobalArgs {
        store: Some(format!("edn:{}", path.display())),
        namespace: Some("work".into()),
        lock_timeout_ms: Some(150),
        ..Default::default()
    };
    let start = Instant::now();
    let unresolved = appcmd::resolve_commands_typed(&global, dir.path()).unwrap_err();
    let elapsed = start.elapsed();
    let err = unresolved
        .typed()
        .expect("a typed store result, not an unknown command");
    assert_eq!(err.code(), "db_busy");
    assert_eq!(err.exit_code(), 5);
    assert!(elapsed >= Duration::from_millis(150), "{elapsed:?}");
    let details = serde_json::Value::Object(error_details(&err));
    assert!(details["waited_ms"].as_u64().unwrap() >= 150, "{details}");
    assert_eq!(details["lock_timeout_ms"], json!(150));
    let message = err.to_string();
    let waited = details["waited_ms"].as_u64().unwrap();
    assert!(
        message.contains(&format!("waited {waited} ms")),
        "the message states the time waited: {message}"
    );
}
