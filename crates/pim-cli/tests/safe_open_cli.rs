//! plan-013 1.2: the real `pim` binary refuses unrecognised existing SQLite
//! stores without modifying them — including commands that pre-resolve the
//! store before final argument parsing — and a refused `pim init` writes no
//! local configuration. Every store is an owned temporary store and every
//! invocation runs with an explicit cwd.

use std::collections::BTreeMap;
use std::path::Path;
use std::process::Command;

fn tree(dir: &Path) -> BTreeMap<String, Vec<u8>> {
    let mut out = BTreeMap::new();
    let mut stack = vec![dir.to_path_buf()];
    while let Some(d) = stack.pop() {
        for e in std::fs::read_dir(&d).unwrap() {
            let e = e.unwrap();
            let p = e.path();
            let rel = p.strip_prefix(dir).unwrap().display().to_string();
            if e.file_type().unwrap().is_dir() {
                out.insert(format!("{rel}/"), Vec::new());
                stack.push(p);
            } else {
                out.insert(rel, std::fs::read(&p).unwrap());
            }
        }
    }
    out
}

/// Exit code and the envelope's error code (`None` on success).
fn pim(cwd: &Path, args: &[&str]) -> (i32, Option<String>) {
    let out = Command::new(env!("CARGO_BIN_EXE_pim"))
        .current_dir(cwd)
        .env("PIM_ACTOR", "tester")
        .arg("--json")
        .args(args)
        .output()
        .unwrap();
    let v: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap_or_default();
    let code = v["error"]["code"].as_str().map(str::to_string);
    (out.status.code().unwrap(), code)
}

/// Valid store via the CLI itself, then a raw edit in DELETE mode.
fn store_with(dir: &Path, sql: &str) -> String {
    let db = dir.join("s.db");
    let store = format!("sqlite:{}", db.display());
    assert_eq!(
        pim(dir, &["--store", &store, "init", "--app", "issue"]).0,
        0,
        "setup init"
    );
    // Drop the local config the setup wrote; the edited store is the input.
    let _ = std::fs::remove_dir_all(dir.join(".pim"));
    // Raw edit through an admitted production handle, closed cleanly.
    let j = pim_sqlite::SqliteJournal::open(&db).unwrap();
    j.connection()
        .execute_batch(&format!("PRAGMA journal_mode=DELETE; {sql}"))
        .unwrap();
    drop(j);
    store
}

#[track_caller]
fn refused_unchanged(dir: &Path, args: &[&str], case: &str) {
    let before = tree(dir);
    let (code, err) = pim(dir, args);
    assert_ne!(code, 0, "{case}: succeeded");
    // A store refusal, not an argument error that never reached the store.
    assert!(
        matches!(err.as_deref(), Some("internal_error" | "unsupported")),
        "{case}: exit {code} with {err:?}, not a store refusal"
    );
    assert!(
        tree(dir) == before,
        "{case}: refused (exit {code}) but files changed"
    );
}

#[test]
fn zero_byte_store_is_refused_by_list_and_init() {
    let d = tempfile::tempdir().unwrap();
    let db = d.path().join("z.db");
    std::fs::write(&db, b"").unwrap();
    let store = format!("sqlite:{}", db.display());
    refused_unchanged(d.path(), &["--store", &store, "node", "list"], "node list");
    refused_unchanged(d.path(), &["--store", &store, "init"], "init");
    assert!(!d.path().join(".pim").exists(), "init wrote local config");
}

#[test]
fn future_and_missing_version_are_refused_without_config_or_stamp() {
    for (case, sql) in [
        (
            "future",
            "UPDATE meta SET value = '999' WHERE key = 'schema_version';",
        ),
        ("missing", "DELETE FROM meta WHERE key = 'schema_version';"),
    ] {
        let d = tempfile::tempdir().unwrap();
        let store = store_with(d.path(), sql);
        refused_unchanged(d.path(), &["--store", &store, "node", "list"], case);
        refused_unchanged(d.path(), &["--store", &store, "init"], case);
        assert!(
            !d.path().join(".pim").exists(),
            "{case}: init wrote local config"
        );
    }
}

#[test]
fn pre_resolution_with_bad_arguments_does_not_modify_store() {
    let d = tempfile::tempdir().unwrap();
    let store = store_with(d.path(), "DELETE FROM meta WHERE key = 'schema_version';");
    // App verbs are resolved by opening the store before final argument
    // parsing; an unknown verb / bad flag must still leave the store as found.
    for args in [
        vec!["--store", store.as_str(), "node", "list", "--no-such-flag"],
        vec!["--store", store.as_str(), "no-such-app-verb"],
    ] {
        let before = tree(d.path());
        let (code, _) = pim(d.path(), &args);
        assert_ne!(code, 0, "{args:?}");
        assert!(
            tree(d.path()) == before,
            "{args:?}: store or config changed"
        );
    }
}

#[test]
fn valid_existing_store_still_works() {
    let d = tempfile::tempdir().unwrap();
    let store = store_with(d.path(), "SELECT 1;");
    assert_eq!(
        pim(d.path(), &["--store", &store, "node", "list"]),
        (0, None)
    );
    assert_eq!(pim(d.path(), &["--store", &store, "init"]), (0, None));
}
