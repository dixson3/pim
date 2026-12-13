//! `pim_embed::front::env_actor` gives the actor the `pim` executable
//! takes from the environment (`appcli::env_actor`): for each environment
//! below, a comment written by `pim` and one written by a pim-embed handle
//! opened with `actor: env_actor()` record the same `by`.
//!
//! Copyright (c) 2026 James Dixson (dixson3). MIT License.

use std::path::Path;
use std::process::Command;

use pim_embed::front::env_actor;
use pim_embed::{OpenOpts, Pim};
use serde_json::{Value, json};

const VARS: [&str; 3] = ["PIM_ACTOR", "USER", "USERNAME"];

fn pim(env: &[(&str, Option<&str>)], cwd: &Path, args: &[String]) -> Value {
    let mut c = Command::new(env!("CARGO_BIN_EXE_pim"));
    c.current_dir(cwd).arg("--json").args(args);
    for (k, v) in env {
        match v {
            Some(v) => c.env(k, v),
            None => c.env_remove(k),
        };
    }
    let out = c.output().unwrap();
    let v: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(v["ok"], true, "pim {args:?}: {v}");
    v["data"].clone()
}

#[test]
fn env_actor_matches_the_cli() {
    let dir = tempfile::tempdir().unwrap();
    let cwd = dir.path();
    let store = format!("edn:{}", cwd.join("s.edn").display());
    let g = ["--store", store.as_str(), "--namespace", "work"];
    let with =
        |rest: &[&str]| -> Vec<String> { g.iter().chain(rest).map(|s| s.to_string()).collect() };
    pim(&[], cwd, &with(&["namespace", "create", "work"]));
    let id = pim(&[], cwd, &with(&["node", "create", "--kind", "task"]))["node"]["id"]
        .as_str()
        .unwrap()
        .to_string();

    let cases: [[Option<&str>; 3]; 4] = [
        [Some("pa"), Some("u"), Some("n")],
        [Some(""), Some("u"), Some("n")],
        [None, Some(""), Some("n")],
        [None, None, Some("n")],
    ];
    for (i, vals) in cases.iter().enumerate() {
        let env: Vec<(&str, Option<&str>)> =
            VARS.iter().copied().zip(vals.iter().copied()).collect();
        // SAFETY: the only test in this binary; no other thread reads the
        // environment while it changes.
        unsafe {
            for (k, v) in &env {
                match v {
                    Some(v) => std::env::set_var(k, v),
                    None => std::env::remove_var(k),
                }
            }
        }
        let text = format!("cli-{i}");
        let cli = pim(&env, cwd, &with(&["comment", &id, &text]));
        let cli_by = cli["node"]["comments"].as_array().unwrap().last().unwrap()["by"].clone();

        let mut p = Pim::open(
            &store,
            Some("work"),
            OpenOpts {
                actor: env_actor(),
                cwd: Some(cwd.to_path_buf()),
                ..Default::default()
            },
        )
        .unwrap();
        let out = p
            .verb("comment", json!({"id": id, "text": format!("embed-{i}")}))
            .unwrap();
        let embed_by = out.data["node"]["comments"]
            .as_array()
            .unwrap()
            .last()
            .unwrap()["by"]
            .clone();
        assert_eq!(embed_by, cli_by, "{env:?}");
        let expected = vals.iter().flatten().find(|v| !v.is_empty()).unwrap();
        assert_eq!(cli_by, json!(expected), "{env:?}");
    }
}
