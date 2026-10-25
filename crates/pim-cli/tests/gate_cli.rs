//! The gate builtins as the shipped `issue` app exposes them — `pim
//! resolve` (`gate.resolve`) and `pim gate` (`gate.show`) — against a temp
//! SQLite store initialised with `pim init --app issue` (plan-004).

use std::path::Path;
use std::process::Command;

use pim_core::gate::{self, Composition, Condition, GateSpec};
use pim_core::{Namespace, NodeId, Props, ReplicaId, Store};
use pim_sqlite::SqliteJournal;
use serde_json::{Value, json};

/// `pim init --app issue` next to `db` (once), then seed one gate.
fn seed(db: &Path, spec: GateSpec) -> NodeId {
    let dir = db.parent().unwrap();
    if !db.exists() {
        let out = Command::new(env!("CARGO_BIN_EXE_pim"))
            .current_dir(dir)
            .args(["--json", "init", "--app", "issue", "--store"])
            .arg(format!("sqlite:{}", db.display()))
            .output()
            .unwrap();
        assert!(out.status.success(), "{out:?}");
    }
    let mut s = Store::open(SqliteJournal::open(db).unwrap(), ReplicaId::new("seed")).unwrap();
    let props = Props::from([("title".to_string(), json!("gate"))]);
    let m = gate::create_gate(&spec, props).unwrap();
    s.apply(&Namespace::new("local"), vec![m]).unwrap().created[0]
}

fn pim(db: &Path, args: &[&str]) -> (i32, Value) {
    let out = Command::new(env!("CARGO_BIN_EXE_pim"))
        .current_dir(db.parent().unwrap())
        .arg("--json")
        .args(args)
        .arg("--store")
        .arg(format!("sqlite:{}", db.display()))
        .args(["--namespace", "local"])
        .output()
        .unwrap();
    let v: Value = serde_json::from_slice(&out.stdout).expect("stdout is a JSON envelope");
    (out.status.code().unwrap(), v)
}

#[test]
fn gate_cli_failing_command_stays_open_then_human_closes() {
    let dir = tempfile::tempdir().unwrap();
    let db = dir.path().join("pim.db");
    let g = seed(
        &db,
        GateSpec::new(
            Composition::Any,
            vec![
                Condition::command("build", "exit 7"),
                Condition::approver("alice"),
            ],
        ),
    );
    let short = &g.to_hex()[..12];

    let (code, v) = pim(&db, &["resolve", short, "--run", "--by", "ci"]);
    assert_eq!(code, 0, "{v}");
    assert_eq!(v["ok"], true);
    assert_eq!(v["data"]["closed_now"], false);
    assert_eq!(v["data"]["state"]["satisfied"], false);
    assert_eq!(v["data"]["recorded"][0]["outcome"], "fail");
    assert_eq!(v["data"]["recorded"][0]["exit_code"], 7);

    // Wrong approver is rejected with an error envelope.
    let (code, v) = pim(
        &db,
        &["resolve", short, "--condition", "alice", "--by", "bob"],
    );
    assert_eq!(code, 2, "{v}");
    assert_eq!(v["error"]["code"], "invalid_args");

    let (code, v) = pim(&db, &["gate", short]);
    assert_eq!(code, 0);
    assert_eq!(v["data"]["closed"], false);

    let (code, v) = pim(&db, &["resolve", short, "--by", "alice"]);
    assert_eq!(code, 0, "{v}");
    assert_eq!(v["data"]["closed_now"], true);
    assert_eq!(v["data"]["state"]["closed"], true);

    // Already closed: conflict.
    let (code, v) = pim(&db, &["resolve", short, "--by", "alice"]);
    assert_eq!(code, 4, "{v}");
    assert_eq!(v["error"]["code"], "conflict");
}

#[test]
fn gate_cli_plain_resolve_runs_passing_command() {
    let dir = tempfile::tempdir().unwrap();
    let db = dir.path().join("pim.db");
    let g = seed(&db, GateSpec::single(Condition::command("ok", "exit 0")));
    let (code, v) = pim(&db, &["resolve", &g.to_hex()]);
    assert_eq!(code, 0, "{v}");
    assert_eq!(v["data"]["closed_now"], true);
    assert_eq!(v["data"]["recorded"][0]["exit_code"], 0);
}

#[test]
fn gate_cli_missing_store_and_node() {
    let dir = tempfile::tempdir().unwrap();
    // No store: no bound app, so no `resolve` verb at all.
    let db = dir.path().join("none.db");
    let (code, v) = pim(&db, &["resolve", "abc"]);
    assert_eq!(code, 2, "{v}");
    let msg = v["error"]["message"].as_str().unwrap();
    assert!(msg.contains("no app commands available"), "{msg}");
    let db = dir.path().join("pim.db");
    seed(&db, GateSpec::single(Condition::human("h")));
    let (code, v) = pim(&db, &["resolve", "ffffffff"]);
    assert_eq!(code, 2, "{v}");
    assert_eq!(v["error"]["code"], "invalid_args");
    let (code, v) = pim(&db, &["resolve", "ffffffffffff"]);
    assert_eq!(code, 3, "{v}");
    assert_eq!(v["error"]["code"], "not_found");
}
