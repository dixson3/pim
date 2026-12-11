//! plan-002 Issue 1.4: `pim init`. Every store is a tempfile store and every
//! invocation runs with an explicit cwd (never the development repository).

mod support;

use std::path::Path;

use serde_json::Value;

fn pim(cwd: &Path, args: &[&str]) -> (i32, Value) {
    let out = support::pim_command()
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
    assert!(d["store"].as_str().unwrap().starts_with("edn:"), "{d}");
    assert!(support::project_store(dir.path()).is_file());
    let cfg = std::fs::read_to_string(dir.path().join(".pim/pim.json")).unwrap();
    assert_eq!(
        serde_json::from_str::<serde_json::Value>(&cfg).unwrap()["store"],
        "edn:.pim/store.edn"
    );

    // No flags needed afterwards: pim.json + settings.default_namespace.
    let list = ok(dir.path(), &["namespace", "list"]);
    let ns = &list["namespaces"][0];
    assert_eq!(ns["namespace"], "local");
    assert_eq!(ns["app"], "issue");
    assert_eq!(ns["default"], true);

    // Also resolvable from a subdirectory (pim.json is found upward).
    let sub = dir.path().join("deep/er");
    std::fs::create_dir_all(&sub).unwrap();
    assert_eq!(ok(&sub, &["app", "list"])["apps"][0]["name"], "issue");
}

#[test]
fn reading_a_missing_default_store_leaves_the_project_untouched() {
    for in_git in [false, true] {
        let dir = tempfile::tempdir().unwrap();
        if in_git {
            support::git_init(dir.path());
        }
        let (code, v) = pim(dir.path(), &["node", "list"]);
        assert_eq!(code, 3, "{v}");
        assert_eq!(v["error"]["code"], "not_found");
        assert!(!dir.path().join(".pim").exists());
        assert!(!dir.path().join(".git/pim").exists());
    }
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
fn init_in_git_repo_uses_the_shared_edn_store() {
    let dir = tempfile::tempdir().unwrap();
    support::git_init(dir.path());
    let d = ok(
        dir.path(),
        &["init", "--app", "guidance", "--namespace", "rules"],
    );
    let store = d["store"].as_str().unwrap();
    assert!(
        store.starts_with("edn:") && store.ends_with(".git/pim/store.edn"),
        "the Git common directory's shared store: {d}"
    );
    assert_eq!(d["namespace"], "rules");
    // Rediscovered from every worktree: no per-worktree pim.json is written.
    assert!(!dir.path().join(".pim/pim.json").exists());
    assert!(dir.path().join(".git/pim/store.edn").is_file());
    let list = ok(dir.path(), &["namespace", "list"]);
    assert_eq!(list["namespaces"][0]["app"], "guidance");
    // Nothing was written to the project repository's refs.
    assert!(support::git_refs(dir.path(), "refs/pim/").is_empty());
}

#[test]
fn init_with_retired_git_store_is_refused_without_fallback() {
    let dir = tempfile::tempdir().unwrap();
    support::git_init(dir.path());
    let (code, v) = pim(
        dir.path(),
        &[
            "init",
            "--app",
            "guidance",
            "--namespace",
            "rules",
            "--store",
            "git:.",
        ],
    );
    assert_ne!(code, 0, "{v}");
    assert_eq!(v["error"]["code"], "unsupported", "{v}");
    assert!(
        v["error"]["message"].as_str().unwrap().contains("retired"),
        "{v}"
    );
    // The refused locator creates neither a store nor a config.
    assert!(!dir.path().join(".pim").exists());
    assert!(!dir.path().join(".git/pim").exists());
    assert!(support::git_refs(dir.path(), "refs/pim/").is_empty());
}

#[test]
fn init_refuses_a_repository_holding_retired_git_journal_data() {
    let dir = tempfile::tempdir().unwrap();
    support::git_init(dir.path());
    let head = support::plant_legacy_git_journal(dir.path(), "local");
    let (code, v) = pim(dir.path(), &["init", "--app", "issue"]);
    assert_ne!(code, 0, "{v}");
    assert_eq!(v["error"]["code"], "unsupported", "{v}");
    let msg = v["error"]["message"].as_str().unwrap();
    assert!(
        msg.contains("retired") && msg.contains("--store ladybug:"),
        "{v}"
    );
    // The legacy data is untouched and no store was started beside it.
    assert_eq!(
        support::git_refs(dir.path(), "refs/pim/"),
        ["refs/pim/local/wal"]
    );
    assert_eq!(
        support::git(dir.path(), &["rev-parse", "refs/pim/local/wal"]),
        head
    );
    assert!(!dir.path().join(".git/pim").exists());
    // An explicit LadybugDB store still works alongside it.
    let d = ok(
        dir.path(),
        &["init", "--app", "issue", "--store", "ladybug:.pim/store"],
    );
    assert!(d["store"].as_str().unwrap().starts_with("ladybug:"), "{d}");
    assert_eq!(
        support::git_refs(dir.path(), "refs/pim/"),
        ["refs/pim/local/wal"]
    );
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

/// blake2b-256 of the pre-EDN `apps/compat/issue.toml`: the hash every
/// store initialized before the EDN defaults pinned for `issue`.
const OLD_ISSUE_HASH: &str = "6756aa8d567d2049980ecea6f36a0fbf49f063c389c4d65b9be31804c86664c5";

/// Every original event of the default EDN store, as JSON.
fn journal(dir: &Path) -> Vec<String> {
    support::events(&support::project_store(dir))
        .iter()
        .map(|i| serde_json::to_string(i).unwrap())
        .collect()
}

fn compat(name: &str) -> String {
    format!(
        "{}/../../apps/compat/{name}.toml",
        env!("CARGO_MANIFEST_DIR")
    )
}

/// Fresh `init --app X` binds the TOML compiled from the bundled
/// `apps/X.app.edn` (hash = blake2b-256 of that TOML, recorded with its EDN
/// source hash), for each public app; repeating it is a no-op.
#[test]
fn init_shipped_apps_bind_the_compiled_edn_defaults() {
    for app in ["issue", "guidance", "provenance", "process"] {
        let dir = tempfile::tempdir().unwrap();
        let d = ok(dir.path(), &["init", "--app", app]);
        let hash = d["hash"].as_str().unwrap().to_string();
        let shown = ok(dir.path(), &["app", "export", app]);
        let toml = shown["toml"].as_str().unwrap();
        assert!(
            toml.starts_with(&format!("[app]\nname = \"{app}\"\n")),
            "{app}"
        );
        assert_eq!(shown["hash"], hash);
        let compat_text = std::fs::read_to_string(compat(app)).unwrap();
        assert_ne!(toml, compat_text, "{app}: not the raw pre-EDN TOML");
        let again = ok(dir.path(), &["init", "--app", app]);
        assert_eq!(
            (&again["hash"], &again["imported"], &again["bound"]),
            (&d["hash"], &Value::Bool(false), &Value::Bool(false))
        );
        assert_eq!(
            ok(dir.path(), &["app", "list"])["apps"]
                .as_array()
                .unwrap()
                .len(),
            1
        );
        // The explicit EDN file and the default are one document.
        let edn = format!("{}/../../apps/{app}.app.edn", env!("CARGO_MANIFEST_DIR"));
        let imp = ok(dir.path(), &["app", "import", &edn]);
        assert_eq!(
            (&imp["hash"], &imp["created"]),
            (&d["hash"], &Value::Bool(false))
        );
    }
}

/// A store initialized from the historical raw TOML (as before the EDN
/// defaults) keeps its stored bytes and hash: it reopens and operates,
/// `--app issue@OLD` still matches, the new default's hash is refused, and
/// a later `init --app issue` never silently rebinds it.
#[test]
fn old_hash_store_reloads_and_is_never_silently_rebound() {
    let dir = tempfile::tempdir().unwrap();
    let p = dir.path();
    let d = ok(p, &["init", "--app", &compat("issue")]);
    assert_eq!(d["hash"], OLD_ISSUE_HASH);
    let t = ok(p, &["create", "Old task"])["node"]["id"]
        .as_str()
        .unwrap()
        .to_string();

    // Reopen: the stored document is the authority.
    let n = ok(p, &["node", "show", &t]);
    assert_eq!(n["node"]["props"]["app_hash"], OLD_ISSUE_HASH);
    ok(p, &["claim", &t]);
    ok(p, &["close", &t, "--reason", "done"]);
    ok(
        p,
        &[
            "--app",
            &format!("issue@{}", &OLD_ISSUE_HASH[..12]),
            "ready",
        ],
    );

    // The new default's hash does not match the old binding.
    let fresh = tempfile::tempdir().unwrap();
    let new_hash = ok(fresh.path(), &["init", "--app", "issue"])["hash"]
        .as_str()
        .unwrap()
        .to_string();
    assert_ne!(new_hash, OLD_ISSUE_HASH);
    let (code, v) = pim(
        p,
        &[
            "--app",
            &format!("issue@{}", &new_hash[..12]),
            "node",
            "list",
        ],
    );
    assert_eq!(
        (code, v["error"]["code"].as_str()),
        (4, Some("conflict")),
        "{v}"
    );
    // ...and the reverse: a new-default store refuses the old hash.
    let (code, v) = pim(
        fresh.path(),
        &[
            "--app",
            &format!("issue@{}", &OLD_ISSUE_HASH[..12]),
            "node",
            "list",
        ],
    );
    assert_eq!(
        (code, v["error"]["code"].as_str()),
        (4, Some("conflict")),
        "{v}"
    );

    // Re-running init with the new default refuses to rebind, and writes
    // nothing: no second spec, journal byte-for-byte unchanged.
    let before = journal(p);
    let (code, v) = pim(p, &["init", "--app", "issue"]);
    assert_eq!(journal(p), before, "a refused init wrote to the journal");
    let apps = ok(p, &["app", "list"]);
    assert_eq!(apps["apps"].as_array().unwrap().len(), 1, "{apps}");
    assert_eq!(apps["apps"][0]["hash"], OLD_ISSUE_HASH);
    let exported = ok(p, &["app", "export", "issue"]);
    assert_eq!(exported["hash"], OLD_ISSUE_HASH);
    assert_eq!(
        (code, v["error"]["code"].as_str()),
        (4, Some("conflict")),
        "{v}"
    );
    let ns = ok(p, &["namespace", "list"]);
    assert_eq!(ns["namespaces"][0]["hash"], OLD_ISSUE_HASH);
    let n = ok(p, &["node", "show", &t]);
    assert_eq!(n["node"]["props"]["app_hash"], OLD_ISSUE_HASH);
    assert_eq!(n["node"]["status"], "closed");
    // Re-running init with the same historical document is a no-op.
    let again = ok(p, &["init", "--app", &compat("issue")]);
    assert_eq!(
        (&again["hash"], &again["bound"]),
        (&Value::from(OLD_ISSUE_HASH), &Value::Bool(false))
    );
    // The stored document is byte-exact the historical TOML.
    let exported = ok(
        p,
        &["app", "export", &format!("issue@{}", &OLD_ISSUE_HASH[..12])],
    );
    assert_eq!(
        exported["toml"],
        std::fs::read_to_string(compat("issue")).unwrap()
    );
}

/// An unbound namespace holding nodes stamped by another app: `init` without
/// `--force` is refused before importing anything; `--force` keeps its
/// behaviour (import, then bind).
#[test]
fn init_refused_for_foreign_stamps_writes_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let p = dir.path();
    ok(p, &["init", "--app", "issue"]);
    ok(p, &["create", "Task"]);
    ok(p, &["app", "unbind", "local"]);
    let before = journal(p);
    let (code, v) = pim(p, &["init", "--app", "guidance"]);
    assert_eq!(
        (code, v["error"]["code"].as_str()),
        (4, Some("conflict")),
        "{v}"
    );
    assert_eq!(journal(p), before, "a refused init wrote to the journal");
    assert_eq!(ok(p, &["app", "list"])["apps"].as_array().unwrap().len(), 1);
    let forced = ok(p, &["init", "--app", "guidance", "--force"]);
    assert_eq!(forced["bound"], true);
    assert_eq!(ok(p, &["app", "list"])["apps"].as_array().unwrap().len(), 2);
}

/// #68: a second `init` adds a namespace without repointing the store
/// default; `--default` moves it; `namespace default` reads it.
#[test]
fn init_keeps_the_default_namespace_unless_asked() {
    let dir = tempfile::tempdir().unwrap();
    let d = ok(dir.path(), &["init", "--app", "issue", "--namespace", "a"]);
    assert_eq!(d["default_changed"], true, "{d}");
    assert_eq!(d["default_namespace"], "a");

    let d = ok(
        dir.path(),
        &["init", "--app", "guidance", "--namespace", "g"],
    );
    assert_eq!(d["bound"], true);
    assert_eq!(d["default_changed"], false, "{d}");
    assert_eq!(d["default_namespace"], "a");
    assert_eq!(ok(dir.path(), &["node", "list"])["ns"], "a");
    assert_eq!(
        ok(dir.path(), &["namespace", "default"])["default_namespace"],
        "a"
    );

    let d = ok(dir.path(), &["init", "--namespace", "g", "--default"]);
    assert_eq!(d["default_changed"], true, "{d}");
    assert_eq!(
        ok(dir.path(), &["namespace", "default"])["default_namespace"],
        "g"
    );
    // Setting it explicitly still works and is reported the same way.
    let d = ok(dir.path(), &["namespace", "default", "a"]);
    assert_eq!(d["default_namespace"], "a");
    assert_eq!(ok(dir.path(), &["node", "list"])["ns"], "a");
}
