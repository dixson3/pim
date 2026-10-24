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

/// plan-002 4.1: prime lists the global options, the resolution order, the
/// generic verbs, the bound namespace's app verbs and the bindings.
#[test]
fn prime_lists_resolution_order_and_app_verbs_when_bound() {
    let tmp = tempfile::tempdir().unwrap();
    assert!(
        pim(tmp.path(), &["init", "--app", "guidance"])
            .status
            .success()
    );
    let out = pim(tmp.path(), &["--json", "prime"]);
    assert!(out.status.success());
    let d = &serde_json::from_slice::<Value>(&out.stdout).unwrap()["data"];
    assert!(d["resolution"]["store"].as_array().unwrap().len() >= 3);
    assert!(
        d["resolution"]["namespace"][0]
            .as_str()
            .unwrap()
            .contains("--namespace")
    );
    let flags: Vec<&str> = d["global_options"]
        .as_array()
        .unwrap()
        .iter()
        .map(|c| c["name"].as_str().unwrap())
        .collect();
    assert!(flags.iter().any(|f| f.starts_with("--store")));
    let verbs: Vec<&str> = d["commands"]
        .as_array()
        .unwrap()
        .iter()
        .map(|c| c["name"].as_str().unwrap())
        .collect();
    assert!(verbs.iter().any(|v| v.starts_with("node create")));
    assert!(verbs.iter().any(|v| v.starts_with("edge add")));
    let app: Vec<&str> = d["app_commands"]
        .as_array()
        .unwrap()
        .iter()
        .map(|c| c["name"].as_str().unwrap())
        .collect();
    assert!(
        app.iter()
            .any(|v| v.starts_with("remember TEXT --scope SCOPE")),
        "{app:?}"
    );
    assert_eq!(d["store"]["app"], "guidance");
    assert_eq!(d["store"]["bindings"][0]["namespace"], "local");
    assert_eq!(d["store"]["bindings"][0]["default"], true);

    // Unbound namespace: no app verbs; the human primer names the order.
    let out = pim(tmp.path(), &["--json", "prime", "--namespace", "scratch"]);
    let d = &serde_json::from_slice::<Value>(&out.stdout).unwrap()["data"];
    assert_eq!(d["app_commands"], serde_json::json!([]));
    let human = String::from_utf8(pim(tmp.path(), &["prime"]).stdout).unwrap();
    assert!(
        human.contains("## Resolution order") && human.contains("## App verbs"),
        "{human}"
    );
}

/// plan-004 2.2: built-ins are app verbs, listed under the bound app with
/// their fixed usage and registry id; the generic table has no ready/gate.
#[test]
fn prime_lists_builtins() {
    let tmp = tempfile::tempdir().unwrap();
    assert!(
        pim(tmp.path(), &["init", "--app", "issue"])
            .status
            .success()
    );
    let out = pim(tmp.path(), &["--json", "prime"]);
    assert!(out.status.success());
    let d = &serde_json::from_slice::<Value>(&out.stdout).unwrap()["data"];
    let generic: Vec<&str> = d["commands"]
        .as_array()
        .unwrap()
        .iter()
        .map(|c| c["name"].as_str().unwrap())
        .collect();
    assert!(
        !generic
            .iter()
            .any(|v| v.starts_with("ready") || v.starts_with("gate")),
        "{generic:?}"
    );
    let app = d["app_commands"].as_array().unwrap();
    let find = |id: &str| {
        app.iter()
            .find(|c| c["builtin"] == id)
            .unwrap_or_else(|| panic!("{id}: {app:?}"))
    };
    assert_eq!(find("readiness")["name"], "ready [--explain]");
    assert!(
        find("gate.resolve")["name"]
            .as_str()
            .unwrap()
            .starts_with("resolve GATE [--condition ID]")
    );
    assert_eq!(find("gate.show")["name"], "gate GATE");
    // Template verbs carry no builtin id.
    assert!(
        app.iter()
            .any(|c| c["name"] == "claim NODE" && c.get("builtin").is_none())
    );
    let human = String::from_utf8(pim(tmp.path(), &["prime"]).stdout).unwrap();
    assert!(
        human.contains("- `pim ready [--explain]`:") && human.contains("(builtin `readiness`)"),
        "{human}"
    );
}
