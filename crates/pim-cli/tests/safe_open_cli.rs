//! plan-013 1.2, as amended by plan `ladybugdb-option-b` (SQLite retired):
//! the real `pim` binary refuses every SQLite store — explicit, configured
//! or implicit, valid or not — without modifying it, including commands
//! that pre-resolve the store before final argument parsing, and a refused
//! `pim init` writes no local configuration and creates no replacement
//! store. Every store is an owned temporary store and every invocation runs
//! with an explicit cwd.

mod support;

use std::collections::BTreeMap;
use std::path::Path;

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
    let out = support::pim_command()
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

/// Bytes shaped like a pre-retirement SQLite journal (header magic plus
/// payload; nothing reads past the locator, so no SQLite library is needed).
fn sqlite_bytes() -> Vec<u8> {
    let mut b = b"SQLite format 3\0".to_vec();
    b.extend(std::iter::repeat_n(0x5a, 4080));
    b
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
fn explicit_sqlite_store_is_refused_without_config_or_replacement() {
    let d = tempfile::tempdir().unwrap();
    let db = d.path().join("s.db");
    std::fs::write(&db, sqlite_bytes()).unwrap();
    let store = format!("sqlite:{}", db.display());
    for (case, args) in [
        ("list", vec!["--store", store.as_str(), "node", "list"]),
        (
            "init",
            vec!["--store", store.as_str(), "init", "--app", "issue"],
        ),
        (
            "create",
            vec!["--store", store.as_str(), "node", "create", "--kind", "t"],
        ),
    ] {
        refused_unchanged(d.path(), &args, case);
    }
    assert!(!d.path().join(".pim").exists(), "init wrote local config");
    // An absent SQLite path is refused too: nothing is created there.
    let absent = format!("sqlite:{}", d.path().join("absent.db").display());
    refused_unchanged(d.path(), &["--store", &absent, "init"], "absent");
    assert!(!d.path().join("absent.db").exists());
}

#[test]
fn configured_and_implicit_sqlite_stores_are_refused_unchanged() {
    // Configured in .pim/pim.toml.
    let d = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(d.path().join(".pim")).unwrap();
    std::fs::write(d.path().join(".pim/pim.db"), sqlite_bytes()).unwrap();
    std::fs::write(
        d.path().join(".pim/pim.toml"),
        "store = \"sqlite:.pim/pim.db\"\n",
    )
    .unwrap();
    for args in [vec!["node", "list"], vec!["init", "--app", "issue"]] {
        refused_unchanged(d.path(), &args, "configured");
    }
    // Implicit (.pim/pim.db, no config): never replaced by a new empty
    // LadybugDB store.
    std::fs::remove_file(d.path().join(".pim/pim.toml")).unwrap();
    for args in [
        vec!["node", "list"],
        vec!["init"],
        vec!["node", "create", "--kind", "t"],
    ] {
        refused_unchanged(d.path(), &args, "implicit");
    }
    assert!(
        !d.path().join(".pim/store").exists(),
        "no replacement store"
    );
}

#[test]
fn pre_resolution_with_bad_arguments_does_not_modify_store() {
    let d = tempfile::tempdir().unwrap();
    let db = d.path().join("s.db");
    std::fs::write(&db, sqlite_bytes()).unwrap();
    let store = format!("sqlite:{}", db.display());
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
fn valid_existing_ladybug_store_still_works() {
    let d = tempfile::tempdir().unwrap();
    let store = format!("ladybug:{}", d.path().join("store").display());
    assert_eq!(pim(d.path(), &["--store", &store, "init"]), (0, None));
    assert_eq!(
        pim(d.path(), &["--store", &store, "node", "list"]),
        (0, None)
    );
    support::stop_owner(&d.path().join("store"));
}
