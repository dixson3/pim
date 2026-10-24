//! `pim prime` end-to-end: works before any store exists, and summarizes a
//! store once a formula has been poured into it.

use serde_json::Value;
use std::process::Command;

const FORMULA: &str = r#"
formula = "demo"
[[steps]]
id = "a"
title = "A"
[[steps]]
id = "b"
title = "B"
needs = ["a"]
"#;

fn pim(dir: &std::path::Path, args: &[&str]) -> std::process::Output {
    Command::new(env!("CARGO_BIN_EXE_pim"))
        .current_dir(dir)
        .args(args)
        .output()
        .unwrap()
}

#[test]
fn prime_without_store_reports_contract() {
    let tmp = tempfile::tempdir().unwrap();
    let out = pim(tmp.path(), &["--json", "prime"]);
    assert!(out.status.success());
    let v: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(v["ok"], true);
    assert_eq!(v["schema_version"], 1);
    let d = &v["data"];
    assert_eq!(d["schema_version"], 1);
    assert_eq!(d["store"]["exists"], false);
    assert_eq!(d["store"]["nodes"], 0);
    assert_eq!(d["exit_codes"]["invalid_args"], 2);
    let names: Vec<&str> = d["commands"]
        .as_array()
        .unwrap()
        .iter()
        .map(|c| c["name"].as_str().unwrap())
        .collect();
    assert!(names.contains(&"status") && names.contains(&"prime"));
    assert!(!tmp.path().join(".pim").exists(), "prime writes nothing");

    let human = pim(tmp.path(), &["prime"]);
    assert!(human.status.success());
    let text = String::from_utf8(human.stdout).unwrap();
    assert!(text.starts_with("# pim "), "{text}");
    assert!(text.contains("not present"));
}

#[test]
fn prime_summarizes_existing_store() {
    let tmp = tempfile::tempdir().unwrap();
    let fdir = tmp.path().join(".pim/formulas");
    std::fs::create_dir_all(&fdir).unwrap();
    std::fs::write(fdir.join("demo.formula.toml"), FORMULA).unwrap();
    assert!(pim(tmp.path(), &["init"]).status.success());
    let poured = pim(tmp.path(), &["--json", "formula", "pour", "demo"]);
    assert!(
        poured.status.success(),
        "{}",
        String::from_utf8_lossy(&poured.stdout)
    );
    let created = serde_json::from_slice::<Value>(&poured.stdout).unwrap()["data"]["created"]
        .as_u64()
        .unwrap();

    let out = pim(tmp.path(), &["--json", "prime"]);
    assert!(out.status.success());
    let v: Value = serde_json::from_slice(&out.stdout).unwrap();
    let s = &v["data"]["store"];
    assert_eq!(s["exists"], true);
    assert_eq!(s["nodes"].as_u64().unwrap(), created);
    assert_eq!(s["open"].as_u64().unwrap(), created);
    assert!(
        s["namespaces"]
            .as_array()
            .unwrap()
            .contains(&"local".into())
    );
}
