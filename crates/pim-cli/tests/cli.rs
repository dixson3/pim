//! Integration tests that run the built `pim` binary.

use serde_json::Value;
use std::process::Command;

fn pim() -> Command {
    Command::new(env!("CARGO_BIN_EXE_pim"))
}

#[test]
fn json_status_emits_success_envelope() {
    let out = pim().args(["--json", "status"]).output().unwrap();
    assert!(out.status.success(), "status: {:?}", out.status);
    let v: Value = serde_json::from_slice(&out.stdout).expect("stdout is JSON");
    assert_eq!(v["schema_version"], 1);
    assert_eq!(v["ok"], true);
    assert_eq!(v["data"]["schema_version"], 1);
    assert_eq!(v["data"]["version"], env!("CARGO_PKG_VERSION"));
    assert!(v.get("error").is_none());
}

#[test]
fn human_status_is_not_json() {
    let out = pim().arg("status").output().unwrap();
    assert!(out.status.success());
    let text = String::from_utf8(out.stdout).unwrap();
    assert!(text.contains(env!("CARGO_PKG_VERSION")), "{text}");
    assert!(serde_json::from_str::<Value>(&text).is_err());
}

#[test]
fn unknown_subcommand_exits_2() {
    let out = pim().arg("definitely-not-a-command").output().unwrap();
    assert_eq!(out.status.code(), Some(2));
}

#[test]
fn unknown_subcommand_with_json_emits_error_envelope() {
    let out = pim()
        .args(["--json", "definitely-not-a-command"])
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(2));
    let v: Value = serde_json::from_slice(&out.stdout).expect("stdout is JSON");
    assert_eq!(v["schema_version"], 1);
    assert_eq!(v["ok"], false);
    assert_eq!(v["error"]["code"], "invalid_args");
    assert!(v["error"]["message"].is_string());
    assert_eq!(v["error"]["details"], serde_json::json!({}));
}
