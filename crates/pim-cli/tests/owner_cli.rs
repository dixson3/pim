//! `pim owner`: the CLI owner entrypoints. Auto-start launches this very
//! `pim` executable (`pim owner serve`), never a PATH lookup; a second live
//! owner is refused with the owner protocol's exit code 3.

use std::path::Path;
use std::process::Command;

use serde_json::Value;

fn pim(env: &Path, args: &[&str]) -> (i32, Value) {
    let out = Command::new(env!("CARGO_BIN_EXE_pim"))
        .arg("--json")
        .args(args)
        .env("PIM_OWNER_RUNTIME_DIR", env.join("rt"))
        .env("PIM_OWNER_STATE_DIR", env.join("st"))
        // An unrelated `pim` earlier on PATH must never be launched.
        .env("PATH", "/nonexistent")
        .output()
        .unwrap();
    let stdout = String::from_utf8_lossy(&out.stdout);
    let v: Value = serde_json::from_str(stdout.lines().last().unwrap_or(""))
        .unwrap_or_else(|e| panic!("{e}: {stdout} {}", String::from_utf8_lossy(&out.stderr)));
    (out.status.code().unwrap_or(-1), v)
}

#[test]
fn pim_owner_entrypoints_start_serve_status_and_stop_one_owner() {
    let tmp = tempfile::Builder::new()
        .prefix("pc")
        .tempdir_in("/tmp")
        .unwrap();
    let env = std::fs::canonicalize(tmp.path()).unwrap();
    let store = env.join("store");
    let s = store.to_str().unwrap();

    let (code, v) = pim(&env, &["owner", "init", "--store-dir", s]);
    assert_eq!(code, 0, "{v}");
    assert_eq!(v["schema_version"], 1);
    let (code, v) = pim(&env, &["owner", "status", "--store-dir", s]);
    assert_eq!(code, 0);
    assert_eq!(v["data"]["state"], "stopped");

    // A client auto-starts `pim owner serve` (PATH is unusable).
    let (code, v) = pim(
        &env,
        &[
            "owner",
            "client",
            "--store-dir",
            s,
            "--owner-idle-timeout-ms",
            "5000",
            "--replica",
            "cli",
            "create",
            "--title",
            "x",
        ],
    );
    assert_eq!(code, 0, "{v}");
    let pid = v["data"]["owner"]["pid"].as_u64().unwrap();
    let (_, st) = pim(&env, &["owner", "status", "--store-dir", s]);
    assert_eq!(st["data"]["state"], "running");
    assert_eq!(st["data"]["owner"]["pid"].as_u64(), Some(pid));

    // A second owner is refused (exit 3) and the live one keeps serving.
    let (code, v) = pim(&env, &["owner", "serve", "--store-dir", s]);
    assert_eq!(code, 3, "{v}");
    assert_eq!(v["error"]["code"], "already_owned");
    let (code, v) = pim(
        &env,
        &["owner", "client", "--store-dir", s, "--no-start", "list"],
    );
    assert_eq!(code, 0);
    assert_eq!(v["data"]["count"], 1);

    let (code, v) = pim(&env, &["owner", "stop", "--store-dir", s]);
    assert_eq!(code, 0, "{v}");
    assert_eq!(v["data"]["was_running"], true);
    let (code, v) = pim(
        &env,
        &["owner", "client", "--store-dir", s, "--no-start", "list"],
    );
    assert_ne!(code, 0);
    assert_eq!(v["error"]["code"], "owner_unavailable");
    // A non-store path is refused by safe-open, unchanged.
    let (code, v) = pim(
        &env,
        &[
            "owner",
            "status",
            "--store-dir",
            env.join("rt").to_str().unwrap(),
        ],
    );
    assert_ne!(code, 0, "{v}");
}
