//! plan-002 Issue 1.4: `pim init`. Every store is a tempfile store and every
//! invocation runs with an explicit cwd (never the development repository).

use std::path::Path;
use std::process::Command;

use pim_git::GitJournal;
use serde_json::Value;

fn pim(cwd: &Path, args: &[&str]) -> (i32, Value) {
    let out = Command::new(env!("CARGO_BIN_EXE_pim"))
        .current_dir(cwd)
        .env("PIM_ACTOR", "tester")
        .arg("--json")
        .args(args)
        .output()
        .unwrap();
    let v: Value = serde_json::from_slice(&out.stdout).unwrap_or_else(|e| {
        panic!(
            "stdout is not JSON ({e}): {}{}",
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        )
    });
    (out.status.code().unwrap(), v)
}

fn ok(cwd: &Path, args: &[&str]) -> Value {
    let (code, v) = pim(cwd, args);
    assert_eq!(code, 0, "pim {args:?}: {v}");
    v["data"].clone()
}

#[test]
fn init_creates_and_binds() {
    let dir = tempfile::tempdir().unwrap();
    let d = ok(dir.path(), &["init", "--app", "issue"]);
    assert_eq!(d["namespace"], "local");
    assert_eq!(d["app"], "issue");
    assert_eq!(d["bound"], true);
    assert!(d["store"].as_str().unwrap().starts_with("sqlite:"));
    assert!(dir.path().join(".pim/pim.db").exists());
    let cfg = std::fs::read_to_string(dir.path().join(".pim/pim.toml")).unwrap();
    assert!(cfg.contains("store = \"sqlite:.pim/pim.db\""), "{cfg}");

    // No flags needed afterwards: pim.toml + settings.default_namespace.
    let list = ok(dir.path(), &["namespace", "list"]);
    let ns = &list["namespaces"][0];
    assert_eq!(ns["namespace"], "local");
    assert_eq!(ns["app"], "issue");
    assert_eq!(ns["default"], true);

    // Also resolvable from a subdirectory (pim.toml is found upward).
    let sub = dir.path().join("deep/er");
    std::fs::create_dir_all(&sub).unwrap();
    assert_eq!(ok(&sub, &["app", "list"])["apps"][0]["name"], "issue");
}

#[test]
fn init_is_idempotent_and_force_rebinds() {
    let dir = tempfile::tempdir().unwrap();
    let first = ok(dir.path(), &["init", "--app", "issue"]);
    let again = ok(dir.path(), &["init", "--app", "issue"]);
    assert_eq!(again["bound"], false, "already bound to the same spec");
    assert_eq!(again["imported"], false);
    assert_eq!(again["hash"], first["hash"]);
    let apps = ok(dir.path(), &["app", "list"]);
    assert_eq!(apps["apps"].as_array().unwrap().len(), 1);

    let (code, v) = pim(dir.path(), &["init", "--app", "guidance"]);
    assert_eq!(code, 4, "{v}");
    assert_eq!(v["error"]["code"], "conflict");
    let forced = ok(dir.path(), &["init", "--app", "guidance", "--force"]);
    assert_eq!(forced["bound"], true);
    let list = ok(dir.path(), &["namespace", "list"]);
    assert_eq!(list["namespaces"][0]["app"], "guidance");
}

#[test]
fn init_in_git_repo_uses_project_local_git_store() {
    let dir = tempfile::tempdir().unwrap();
    GitJournal::init(dir.path()).unwrap();
    let d = ok(
        dir.path(),
        &["init", "--app", "guidance", "--namespace", "rules"],
    );
    assert!(d["store"].as_str().unwrap().starts_with("git:"), "{d}");
    assert_eq!(d["namespace"], "rules");
    let cfg = std::fs::read_to_string(dir.path().join(".pim/pim.toml")).unwrap();
    assert!(cfg.contains("store = \"git:.\""), "{cfg}");
    assert!(dir.path().join(".pim/.gitignore").exists());
    let list = ok(dir.path(), &["namespace", "list"]);
    assert_eq!(list["namespaces"][0]["app"], "guidance");
}

#[test]
fn init_without_app_and_with_spec_file() {
    let dir = tempfile::tempdir().unwrap();
    let d = ok(dir.path(), &["init", "--namespace", "scratch"]);
    assert_eq!(d["app"], Value::Null);
    let spec = dir.path().join("mine.toml");
    std::fs::write(
        &spec,
        "[app]\nname = \"mine\"\nversion = 1\n\n[[kinds]]\nname = \"note\"\n",
    )
    .unwrap();
    let d = ok(
        dir.path(),
        &["init", "--app", "mine.toml", "--namespace", "notes"],
    );
    assert_eq!(d["app"], "mine");
    let (code, v) = pim(dir.path(), &["init", "--app", "nonexistent"]);
    assert_eq!(code, 2, "{v}");
}
