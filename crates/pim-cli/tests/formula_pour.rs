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
    let tmp = tempfile::tempdir().unwrap();
    let fdir = tmp.path().join(".pim/formulas");
    std::fs::create_dir_all(&fdir).unwrap();
    std::fs::write(fdir.join("demo.formula.toml"), FORMULA).unwrap();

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
