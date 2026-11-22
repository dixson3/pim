//! plan-002 Issue 1.3: `pim app` and `pim namespace` end-to-end. Every store
//! is a tempfile store and every invocation runs with an explicit cwd.

mod support;

use std::path::Path;

use serde_json::Value;

const ISSUE: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../apps/compat/issue.toml");
const GUIDANCE: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../apps/compat/guidance.toml"
);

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

fn err(cwd: &Path, args: &[&str]) -> (i32, String) {
    let (code, v) = pim(cwd, args);
    assert_ne!(code, 0, "pim {args:?} should fail: {v}");
    (code, v["error"]["code"].as_str().unwrap().to_string())
}

/// Both LadybugDB store formats: the default journal-authority store
/// (created on first use) and a legacy native-authoritative store.
fn stores(dir: &Path) -> [String; 2] {
    let legacy = dir.join("legacy");
    ok(
        dir,
        &[
            "owner",
            "init",
            "--legacy-native",
            "--store-dir",
            legacy.to_str().unwrap(),
        ],
    );
    [
        format!("ladybug:{}", dir.join("store").display()),
        format!("ladybug:{}", legacy.display()),
    ]
}

#[test]
fn app_roundtrip_import_export_byte_exact_on_both_store_formats() {
    let dir = tempfile::tempdir().unwrap();
    for (i, store) in stores(dir.path()).iter().enumerate() {
        let s = store.as_str();
        let imp = ok(dir.path(), &["--store", s, "app", "import", ISSUE]);
        assert_eq!(imp["app"], "issue");
        assert_eq!(imp["created"], true);
        let again = ok(dir.path(), &["--store", s, "app", "import", ISSUE]);
        assert_eq!(again["created"], false, "content-hash dedup");
        assert_eq!(again["node"], imp["node"]);

        let out = dir.path().join(format!("out-{i}.toml"));
        let exp = ok(
            dir.path(),
            &[
                "--store",
                s,
                "app",
                "export",
                "issue",
                "-o",
                out.to_str().unwrap(),
            ],
        );
        assert_eq!(exp["hash"], imp["hash"]);
        assert_eq!(
            std::fs::read(&out).unwrap(),
            std::fs::read(ISSUE).unwrap(),
            "export is byte-exact ({s})"
        );
        let hash = imp["hash"].as_str().unwrap();
        let by_hash = ok(
            dir.path(),
            &[
                "--store",
                s,
                "app",
                "export",
                &format!("issue@{}", &hash[..8]),
            ],
        );
        assert_eq!(
            by_hash["toml"].as_str().unwrap(),
            std::fs::read_to_string(ISSUE).unwrap()
        );
    }
}

#[test]
fn app_bind_unbind_roundtrip() {
    let dir = tempfile::tempdir().unwrap();
    let store = format!("ladybug:{}", dir.path().join("store").display());
    let s = store.as_str();
    ok(dir.path(), &["--store", s, "app", "import", ISSUE]);
    ok(dir.path(), &["--store", s, "app", "import", GUIDANCE]);

    let b = ok(dir.path(), &["--store", s, "app", "bind", "work", "issue"]);
    assert_eq!(b["app"], "issue");
    let list = ok(dir.path(), &["--store", s, "app", "list"]);
    assert_eq!(list["apps"].as_array().unwrap().len(), 2);
    let work = &list["namespaces"][0];
    assert_eq!(work["namespace"], "work");
    assert_eq!(work["app"], "issue");
    assert_eq!(work["ambiguous"], false);

    // Rebind to another app: one active binding remains.
    ok(
        dir.path(),
        &["--store", s, "app", "bind", "work", "guidance"],
    );
    let show = ok(dir.path(), &["--store", s, "app", "show", "guidance"]);
    assert_eq!(show["bound"], serde_json::json!(["work"]));
    let show = ok(dir.path(), &["--store", s, "app", "show", "issue"]);
    assert_eq!(show["bound"], serde_json::json!([]));

    let u = ok(dir.path(), &["--store", s, "app", "unbind", "work"]);
    assert_eq!(u["closed"], 1);
    let list = ok(dir.path(), &["--store", s, "namespace", "list"]);
    assert!(list["namespaces"][0].get("app").is_none());
    assert_eq!(
        err(dir.path(), &["--store", s, "app", "unbind", "work"]).1,
        "not_found"
    );
}

#[test]
fn app_errors_unknown_app_reserved_namespace_and_bad_spec() {
    let dir = tempfile::tempdir().unwrap();
    let store = format!("ladybug:{}", dir.path().join("store").display());
    let s = store.as_str();
    ok(dir.path(), &["--store", s, "app", "import", ISSUE]);
    assert_eq!(
        err(dir.path(), &["--store", s, "app", "bind", "w", "nope"]),
        (3, "not_found".into())
    );
    assert_eq!(
        err(
            dir.path(),
            &["--store", s, "app", "bind", "_config", "issue"]
        ),
        (2, "invalid_args".into())
    );
    let bad = dir.path().join("bad.toml");
    std::fs::write(
        &bad,
        "[app]\nname = \"x\"\n[[kinds]]\nname = \"k\"\nbogus = 1\n",
    )
    .unwrap();
    assert_eq!(
        err(
            dir.path(),
            &["--store", s, "app", "import", bad.to_str().unwrap()]
        )
        .1,
        "invalid_args"
    );
    // Reading a store that does not exist is not_found.
    let missing = format!("ladybug:{}", dir.path().join("missing").display());
    assert_eq!(err(dir.path(), &["--store", &missing, "app", "list"]).0, 3);
}

#[test]
fn app_namespace_create_default_and_list() {
    let dir = tempfile::tempdir().unwrap();
    let store = format!("ladybug:{}", dir.path().join("store").display());
    let s = store.as_str();
    assert_eq!(
        ok(dir.path(), &["--store", s, "namespace", "create", "a"])["created"],
        true
    );
    assert_eq!(
        ok(dir.path(), &["--store", s, "namespace", "create", "a"])["created"],
        false
    );
    ok(dir.path(), &["--store", s, "namespace", "default", "b"]);
    let list = ok(dir.path(), &["--store", s, "namespace", "list"]);
    let names: Vec<(&str, bool)> = list["namespaces"]
        .as_array()
        .unwrap()
        .iter()
        .map(|n| {
            (
                n["namespace"].as_str().unwrap(),
                n["default"].as_bool().unwrap(),
            )
        })
        .collect();
    assert_eq!(names, vec![("a", false), ("b", true)]);
}
