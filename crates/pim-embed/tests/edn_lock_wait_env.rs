//! Precedence of the `edn:` lock wait: a value given for one call, then
//! the handle's `lock_timeout_ms`, then `PIM_EDN_LOCK_TIMEOUT_MS`, then 10
//! seconds. The environment is not read when an option decides, so an
//! invalid value of the variable is `invalid_args` only when no option
//! overrides it. The variable is read at each call, also on a handle opened
//! before it was set.
//!
//! One test function: the environment is process-wide.
//!
//! Copyright (c) 2026 James Dixson (dixson3). MIT License.

use std::path::Path;

use pim_embed::{LockBudget, OpenOpts, Pim};
use serde_json::{Value, json};

fn handle(store: &str, cwd: &Path, lock_timeout_ms: Option<u64>) -> Pim {
    Pim::open(
        store,
        Some("work"),
        OpenOpts {
            cwd: Some(cwd.to_path_buf()),
            create: true,
            lock_timeout_ms,
            ..Default::default()
        },
    )
    .unwrap()
}

/// The code and, for a lock wait, the wait in force of `r`.
fn outcome<T>(r: pim_core::Result<T>) -> (String, Option<u64>) {
    match r {
        Ok(_) => ("ok".into(), None),
        Err(e) => {
            let d = Value::Object(pim_app::envelope::error_details(&e));
            (e.code().to_string(), d["lock_timeout_ms"].as_u64())
        }
    }
}

fn set_env(value: Option<&str>) {
    // SAFETY: the only test in this binary, on the main test thread; no
    // other thread reads the environment while it changes.
    unsafe {
        match value {
            Some(v) => std::env::set_var(pim_app::edn::LOCK_TIMEOUT_ENV, v),
            None => std::env::remove_var(pim_app::edn::LOCK_TIMEOUT_ENV),
        }
    }
}

#[test]
fn call_then_handle_then_environment() {
    set_env(None);
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("s.edn");
    let store = format!("edn:{}", path.display());
    // Opened before the variable is set, so it is read per call.
    let mut plain = handle(&store, dir.path(), None);
    let mut with = handle(&store, dir.path(), Some(60));
    plain.verb("node_create", json!({"kind": "task"})).unwrap();

    let holder = std::fs::OpenOptions::new()
        .read(true)
        .write(true)
        .open(pim_document::store_file::lock_path(&path))
        .unwrap();
    holder.lock().unwrap();
    let read = |p: &mut Pim| outcome(p.verb("node_list", json!({})));

    set_env(Some("40"));
    assert_eq!(
        read(&mut plain),
        ("db_busy".into(), Some(40)),
        "environment"
    );
    assert_eq!(
        read(&mut with),
        ("db_busy".into(), Some(60)),
        "handle over environment"
    );
    {
        let _bound = LockBudget::enter(Some(0));
        assert_eq!(
            read(&mut with),
            ("db_busy".into(), Some(0)),
            "call over handle"
        );
        assert_eq!(
            read(&mut plain),
            ("db_busy".into(), Some(0)),
            "call over environment"
        );
    }

    // An invalid variable is refused only when no option decides.
    set_env(Some("soon"));
    assert_eq!(read(&mut plain), ("invalid_args".into(), None));
    assert_eq!(
        read(&mut with),
        ("db_busy".into(), Some(60)),
        "the environment is not read when the handle's value decides"
    );
    {
        let _bound = LockBudget::enter(Some(0));
        assert_eq!(
            read(&mut plain),
            ("db_busy".into(), Some(0)),
            "nor when the call's does"
        );
    }
    let opts = |extra: Value| {
        let mut o = json!({"store": store, "namespace": "work", "cwd": dir.path()});
        o.as_object_mut()
            .unwrap()
            .extend(extra.as_object().unwrap().clone());
        o
    };
    assert_eq!(
        outcome(pim_embed::graph_export_value("file:a.edn", opts(json!({})))).0,
        "invalid_args"
    );
    assert_eq!(
        outcome(pim_embed::graph_export_value(
            "file:a.edn",
            opts(json!({"lock-timeout-ms": 30}))
        )),
        ("db_busy".into(), Some(30))
    );

    set_env(None);
    drop(holder);
    assert_eq!(read(&mut plain).0, "ok");
    assert_eq!(read(&mut with).0, "ok");
}
