//! `pim formula pour` end-to-end: JSON shape matches `bd mol pour --json`
//! for the common keys, writes land in the SQLite journal, dry-run writes
//! nothing.

use serde_json::Value;
use std::process::Command;

const FORMULA: &str = r#"
formula = "demo"
[vars.topic]
required = true
[[steps]]
id = "a"
title = "A {{topic}}"
[[steps]]
id = "b"
title = "B"
needs = ["a"]
[steps.gate]
type = "human"
"#;

fn pim(dir: &std::path::Path, args: &[&str]) -> (i32, Value) {
    let out = Command::new(env!("CARGO_BIN_EXE_pim"))
        .current_dir(dir)
        .arg("--json")
        .args(args)
        .output()
        .unwrap();
    let v = serde_json::from_slice(&out.stdout)
        .unwrap_or_else(|e| panic!("not JSON ({e}): {}", String::from_utf8_lossy(&out.stdout)));
    (out.status.code().unwrap(), v)
}

fn setup(app: Option<&str>) -> tempfile::TempDir {
    let tmp = tempfile::tempdir().unwrap();
    let fdir = tmp.path().join(".pim/formulas");
    std::fs::create_dir_all(&fdir).unwrap();
    std::fs::write(fdir.join("demo.formula.toml"), FORMULA).unwrap();
    let mut init = vec!["init"];
    if let Some(a) = app {
        init.extend(["--app", a]);
    }
    let (code, v) = pim(tmp.path(), &init);
    assert_eq!(code, 0, "{v}");
    tmp
}

fn pour(dir: &std::path::Path, extra: &[&str]) -> Value {
    let out = Command::new(env!("CARGO_BIN_EXE_pim"))
        .current_dir(dir)
        .args(["--json", "formula", "pour", "demo", "--var", "topic=x"])
        .args(extra)
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stdout)
    );
    serde_json::from_slice(&out.stdout).unwrap()
}

#[test]
fn cli_formula_pour_emits_bd_compatible_json() {
    let tmp = setup(None);

    let dry = pour(tmp.path(), &["--dry-run"]);
    assert_eq!(dry["data"]["created"], 4);

    let v = pour(tmp.path(), &[]);
    assert_eq!(v["ok"], true);
    let d = &v["data"];
    assert!(d["new_epic_id"].is_string());
    assert_eq!(d["created"], 4);
    let m = d["id_mapping"].as_object().unwrap();
    let mut keys: Vec<&str> = m.keys().map(String::as_str).collect();
    keys.sort();
    assert_eq!(keys, ["demo", "demo.a", "demo.b", "demo.gate-b"]);
    assert_eq!(m["demo"], d["new_epic_id"]);
    // The dry run wrote nothing, so its predicted ids are exactly what the
    // real pour assigned.
    assert_eq!(dry["data"]["id_mapping"], d["id_mapping"]);
    assert!(tmp.path().join(".pim/pim.db").exists());

    // Second pour into the same db: fresh ids.
    let v2 = pour(tmp.path(), &[]);
    assert_ne!(v2["data"]["new_epic_id"], d["new_epic_id"]);
}

/// plan-002 1.5: on a bound namespace the binding's spec validates the
/// pour. The guidance app declares no `epic`/`task`/`gate` kinds, so the
/// pour is an `appspec_violation` (exit 2) — and `--raw` bypasses it.
#[test]
fn formula_pour_bound_namespace_validates_and_raw_bypasses() {
    let tmp = setup(Some("guidance"));
    let args = ["formula", "pour", "demo", "--var", "topic=x"];
    let (code, v) = pim(tmp.path(), &args);
    assert_eq!(code, 2, "{v}");
    assert_eq!(v["error"]["code"], "appspec_violation");

    let mut raw = args.to_vec();
    raw.push("--raw");
    let (code, v) = pim(tmp.path(), &raw);
    assert_eq!(code, 0, "{v}");
    assert_eq!(v["data"]["created"], 4);
}

/// On a namespace bound to `issue` the pour is accepted and every created
/// node is stamped with `app` / `app_hash`.
#[test]
fn formula_pour_bound_namespace_stamps_nodes() {
    use pim_core::{Namespace, ReplicaId, Store};
    let tmp = setup(Some("issue"));
    let v = pour(tmp.path(), &[]);
    let hash = pim(tmp.path(), &["app", "show", "issue"]).1["data"]["app"]["hash"].clone();
    let journal = pim_sqlite::SqliteJournal::open(tmp.path().join(".pim/pim.db")).unwrap();
    let store = Store::open(journal, ReplicaId::new("t")).unwrap();
    let ns = Namespace::new("local");
    let nodes: Vec<_> = store.nodes(&ns).collect();
    assert_eq!(nodes.len() as u64, v["data"]["created"].as_u64().unwrap());
    for n in nodes {
        assert_eq!(n.props["app"], "issue", "{n:?}");
        assert_eq!(n.props["app_hash"], hash);
    }
}
