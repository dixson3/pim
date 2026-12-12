//! The consumer-contract parity fixture (ADR 0020) driven through separate
//! `pim` processes, plus export/restore, offline inspection and same-host
//! recovery.
//!
//! Author: James Dixson (`dixson3`). License: MIT.
//!
//! `docs/contract/parity.scenario.json` is driven step by step on Ladybug
//! and EDN (disconnects SIGKILL the Ladybug owner). The recorded answers must equal
//! `docs/contract/parity.expected.json`, which the Python driver
//! (`crates/pim-py/tests/test_parity.py`) must also produce. Set
//! `PIM_PARITY_BLESS=1` to rewrite the expected transcript.

mod support;

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::Command;

use serde_json::{Value, json};

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn scenario() -> Value {
    serde_json::from_slice(
        &std::fs::read(root().join("docs/contract/parity.scenario.json")).unwrap(),
    )
    .unwrap()
}

/// `a.b.0.c`, `*` maps over an array, `#` is an array's length.
fn get(v: &Value, path: &str) -> Value {
    fn walk(v: &Value, parts: &[&str]) -> Value {
        let Some((p, rest)) = parts.split_first() else {
            return v.clone();
        };
        match *p {
            "*" => Value::Array(
                v.as_array()
                    .map(|a| a.iter().map(|x| walk(x, rest)).collect())
                    .unwrap_or_default(),
            ),
            "#" => json!(v.as_array().map_or(0, Vec::len)),
            p => match p.parse::<usize>() {
                Ok(i) => walk(v.get(i).unwrap_or(&Value::Null), rest),
                Err(_) => walk(v.get(p).unwrap_or(&Value::Null), rest),
            },
        }
    }
    let parts: Vec<&str> = path.split('.').collect();
    walk(v, &parts)
}

fn subst(s: &str, vars: &BTreeMap<String, String>) -> String {
    let mut out = s.to_string();
    for (k, v) in vars {
        out = out.replace(&format!("${{{k}}}"), v);
    }
    out
}

/// One driver: a store directory, owner runtime/state directories and the
/// actor environment.
struct Cli {
    cwd: PathBuf,
    owner_root: PathBuf,
}

impl Cli {
    fn cmd(&self, store: &str) -> Command {
        let mut c = Command::new(env!("CARGO_BIN_EXE_pim"));
        c.current_dir(&self.cwd)
            .env("PIM_OWNER_RUNTIME_DIR", self.owner_root.join("rt"))
            .env("PIM_OWNER_STATE_DIR", self.owner_root.join("st"))
            .env("PIM_OWNER_IDLE_TIMEOUT_MS", support::OWNER_IDLE_MS)
            .env("PIM_ACTOR", "lead")
            .args(["--json", "--store", store]);
        c
    }

    /// (ok, data or error object).
    fn call(&self, store: &str, args: &[String]) -> (bool, Value) {
        let out = self.cmd(store).args(args).output().unwrap();
        let v: Value = serde_json::from_slice(&out.stdout).unwrap_or_else(|e| {
            panic!(
                "{args:?}: {e}: {} {}",
                String::from_utf8_lossy(&out.stdout),
                String::from_utf8_lossy(&out.stderr)
            )
        });
        let ok = v["ok"] == true;
        (
            ok,
            if ok {
                v["data"].clone()
            } else {
                v["error"].clone()
            },
        )
    }

    fn stop(&self, dir: &str) {
        let _ = self
            .cmd("ladybug:unused")
            .args(["owner", "stop", "--store-dir", dir])
            .output();
    }

    /// SIGKILL the owner serving `dir` and wait until it is gone.
    fn crash(&self, dir: &str) {
        let (ok, v) = self.call(
            "ladybug:unused",
            &[
                "owner".into(),
                "status".into(),
                "--store-dir".into(),
                dir.into(),
            ],
        );
        assert!(ok, "{v}");
        let pid = v["endpoint"]["pid"]
            .as_u64()
            .expect("a live owner")
            .to_string();
        assert!(
            Command::new("kill")
                .args(["-9", &pid])
                .status()
                .unwrap()
                .success()
        );
        for _ in 0..200 {
            if !Command::new("kill")
                .args(["-0", &pid])
                .status()
                .unwrap()
                .success()
            {
                return;
            }
            std::thread::sleep(std::time::Duration::from_millis(25));
        }
        panic!("owner {pid} did not exit");
    }

    /// The argv of one abstract op.
    fn argv(step: &Value, vars: &BTreeMap<String, String>) -> Vec<String> {
        let s = |k: &str| subst(step[k].as_str().unwrap_or_default(), vars);
        let mut a: Vec<String> = vec!["--namespace".into(), s("ns")];
        match step["op"].as_str().unwrap() {
            "init" => a.extend(["init".into(), "--app".into(), s("app")]),
            "mount" => a.extend([
                "graph".into(),
                "mount".into(),
                s("file"),
                "--as".into(),
                s("as"),
            ]),
            "guard" => {
                a.extend(["node".into(), "guard".into(), s("sub"), s("id")]);
                for h in step["hooks"].as_array().into_iter().flatten() {
                    a.extend(["--hook".into(), h.as_str().unwrap().into()]);
                }
                if let Some(p) = step["plan"].as_str() {
                    a.extend(["--plan".into(), p.into()]);
                }
            }
            "node_show" => a.extend(["node".into(), "show".into(), s("id")]),
            "cmd" => {
                a.push(s("command"));
                let args = step["args"].as_array().cloned().unwrap_or_default();
                for x in &args {
                    if x.get(2) == Some(&json!(true)) {
                        a.push(subst(x[1].as_str().unwrap(), vars));
                    }
                }
                for x in &args {
                    if x.get(2) != Some(&json!(true)) {
                        a.push(format!("--{}", x[0].as_str().unwrap()));
                        // A boolean value is a switch.
                        if let Some(v) = x[1].as_str() {
                            a.push(subst(v, vars));
                        }
                    }
                }
                if let Some(by) = step["by"].as_str() {
                    a.extend(["--by".into(), by.into()]);
                }
            }
            "capabilities" => {
                a = vec!["capabilities".into()];
                if let Some(v) = step["require_contract"].as_u64() {
                    a.extend(["--require-contract".into(), v.to_string()]);
                }
                for r in step["require"].as_array().into_iter().flatten() {
                    a.extend(["--require".into(), r.as_str().unwrap().into()]);
                }
            }
            other => panic!("unknown op {other}"),
        }
        a
    }

    /// Run `steps`; returns (transcript, full answers by step name).
    fn drive(
        &self,
        store: &str,
        dir: &str,
        steps: &[Value],
        vars: &mut BTreeMap<String, String>,
    ) -> (Vec<Value>, BTreeMap<String, Value>) {
        let mut transcript = Vec::new();
        let mut answers = BTreeMap::new();
        for step in steps {
            let name = step["name"].as_str().unwrap().to_string();
            if step["op"] == "disconnect" {
                if store.starts_with("ladybug:") {
                    self.crash(dir);
                } // Each EDN CLI process already released its handle.
                transcript.push(json!({"name": name, "ok": true}));
                continue;
            }
            let snapshot = || {
                step["unchanged_run"].as_str().map(|run| {
                    let args = vec![
                        "--namespace".into(),
                        step["ns"].as_str().unwrap().into(),
                        "run".into(),
                        "show".into(),
                        subst(run, vars),
                    ];
                    let (ok, state) = self.call(store, &args);
                    assert!(ok, "{name}: {state}");
                    state
                })
            };
            let before = snapshot();
            let (ok, v) = self.call(store, &Self::argv(step, vars));
            assert_eq!(before, snapshot(), "{name}: run state changed");
            let entry = record(&name, step, ok, &v, vars);
            answers.insert(name, v);
            transcript.push(entry);
        }
        (transcript, answers)
    }
}

/// Check one answer against its step and build its transcript entry.
fn record(
    name: &str,
    step: &Value,
    ok: bool,
    v: &Value,
    vars: &mut BTreeMap<String, String>,
) -> Value {
    if step["error"].is_object() {
        assert!(!ok, "{name}: expected refusal, got {v}");
        let error = json!({"code": v["code"], "details": v["details"]});
        assert_eq!(error, step["error"], "{name}");
        return json!({"name": name, "ok": false, "error": error});
    }
    if let Some(want) = step["error"].as_str() {
        assert!(!ok, "{name}: expected {want}, got {v}");
        let msg = v["message"].as_str().unwrap_or_default();
        assert!(msg.contains(want), "{name}: {msg}");
        return json!({"name": name, "ok": false, "code": v["code"], "error": want});
    }
    assert!(ok, "{name}: {v}");
    for (k, path) in step["save"].as_object().into_iter().flatten() {
        let got = get(v, path.as_str().unwrap());
        vars.insert(
            k.clone(),
            got.as_str()
                .unwrap_or_else(|| panic!("{name}: {path} is {got}"))
                .to_string(),
        );
    }
    for (path, want) in step["expect"].as_object().into_iter().flatten() {
        let want = subst(want.as_str().unwrap(), vars);
        assert_eq!(get(v, path), json!(want), "{name}: {path}");
    }
    let values: serde_json::Map<String, Value> = step["record"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|p| {
            let p = p.as_str().unwrap();
            (p.to_string(), get(v, p))
        })
        .collect();
    json!({"name": name, "ok": true, "values": values})
}

fn strip_store(mut v: Value) -> Value {
    if let Some(o) = v.as_object_mut() {
        o.remove("store");
    }
    v
}

#[test]
fn ladybug_parity_scenario_and_same_host_recovery() {
    parity("ladybug", "store");
}

#[test]
fn edn_parity_scenario_export_offline_and_restore() {
    parity("edn", "store.edn");
}

fn parity(backend: &str, source: &str) {
    let store = format!("{backend}:{source}");
    let restored = if backend == "edn" {
        "edn:restored.edn"
    } else {
        "ladybug:restored"
    };
    let dir = tempfile::tempdir().unwrap();
    let cwd = dir.path().to_path_buf();
    std::fs::copy(
        root().join("docs/tutorial/review-rounds.edn"),
        cwd.join("rounds.edn"),
    )
    .unwrap();
    let owner_dir = tempfile::Builder::new()
        .prefix("pimpar-")
        .tempdir_in("/tmp")
        .unwrap();
    let owner_root = owner_dir.path().to_path_buf();
    let cli = Cli {
        cwd: cwd.clone(),
        owner_root: owner_root.clone(),
    };
    let sc = scenario();
    let mut vars = BTreeMap::new();
    let (mut transcript, _) = cli.drive(&store, source, sc["steps"].as_array().unwrap(), &mut vars);
    let queries = sc["queries"].as_array().unwrap();
    let (qt, live) = cli.drive(&store, source, queries, &mut vars);
    transcript.extend(qt);

    // The transcript is the contract both drivers must produce.
    let expected_path = root().join("docs/contract/parity.expected.json");
    let got = serde_json::to_string_pretty(&transcript).unwrap() + "\n";
    if backend == "ladybug" && std::env::var("PIM_PARITY_BLESS").as_deref() == Ok("1") {
        std::fs::write(&expected_path, &got).unwrap();
    }
    let expected = std::fs::read_to_string(&expected_path).unwrap();
    assert_eq!(
        got, expected,
        "CLI transcript differs from parity.expected.json"
    );

    let live: BTreeMap<String, Value> =
        live.into_iter().map(|(k, v)| (k, strip_store(v))).collect();
    let answers = |store: &str, dir: &str, vars: &mut BTreeMap<String, String>, c: &Cli| {
        let (_, a) = c.drive(store, dir, queries, vars);
        a.into_iter()
            .map(|(k, v)| (k, strip_store(v)))
            .collect::<BTreeMap<_, _>>()
    };

    // Export, then offline inspection of the export and of the stopped
    // store: the same answers, no owner registered.
    let (ok, v) = cli.call(
        &store,
        &[
            "graph".into(),
            "export".into(),
            "file:plan.graph.edn".into(),
        ],
    );
    assert!(ok, "{v}");
    if backend == "ladybug" {
        cli.stop(source);
    }
    for offline in ["offline:plan.graph.edn", &format!("offline:{source}")] {
        assert_eq!(
            answers(offline, "", &mut vars.clone(), &cli),
            live,
            "{offline}"
        );
    }
    let (ok, e) = cli.call(
        "offline:plan.graph.edn",
        &[
            "--namespace".into(),
            "work".into(),
            "create".into(),
            "x".into(),
        ],
    );
    assert!(
        !ok && e["message"].as_str().unwrap().contains("read_only"),
        "{e}"
    );

    // Restore under fresh owner state and runtime: the same answers.
    let fresh = Cli {
        cwd: cwd.clone(),
        owner_root: owner_root.join("fresh"),
    };
    std::fs::create_dir_all(&fresh.owner_root).unwrap();
    let (ok, v) = fresh.call(
        restored,
        &[
            "graph".into(),
            "import".into(),
            "file:plan.graph.edn".into(),
        ],
    );
    assert!(ok, "{v}");
    assert_eq!(
        answers(restored, "restored", &mut vars.clone(), &fresh),
        live,
        "restored"
    );
    if backend == "edn" {
        return;
    }
    fresh.stop("restored");

    // Same host, original identity registered: a verbatim copy is refused
    // while the original exists; a fork gets a fresh identity and serves
    // the same answers next to the original.
    let (ok, v) = cli.call(
        "ladybug:copy",
        &[
            "graph".into(),
            "import".into(),
            "file:plan.graph.edn".into(),
        ],
    );
    assert!(ok, "{v}");
    let (ok, e) = cli.call(
        "ladybug:copy",
        &[
            "--namespace".into(),
            "work".into(),
            "node".into(),
            "show".into(),
            vars["E1"].clone(),
        ],
    );
    assert!(
        !ok && e["message"]
            .as_str()
            .unwrap()
            .contains("duplicate_identity"),
        "{e}"
    );
    let (ok, f) = cli.call(
        "ladybug:fork",
        &[
            "graph".into(),
            "import".into(),
            "file:plan.graph.edn".into(),
            "--fork".into(),
        ],
    );
    assert!(ok, "{f}");
    assert_ne!(f["store_id"], f["source_store_id"]);
    assert_eq!(
        answers("ladybug:fork", "fork", &mut vars.clone(), &cli),
        live,
        "fork"
    );
    // The original store still serves.
    let (ok, _) = cli.call(
        "ladybug:store",
        &[
            "--namespace".into(),
            "work".into(),
            "node".into(),
            "show".into(),
            vars["E1"].clone(),
        ],
    );
    assert!(ok);

    // Takeover: retire the original, reconcile the copy, and it serves.
    cli.stop("store");
    std::fs::remove_dir_all(cwd.join("store")).unwrap();
    let (ok, r) = cli.call(
        "ladybug:unused",
        &[
            "owner".into(),
            "reconcile".into(),
            "--store-dir".into(),
            "copy".into(),
        ],
    );
    assert!(ok, "{r}");
    assert_eq!(
        answers("ladybug:copy", "copy", &mut vars.clone(), &cli),
        live,
        "takeover"
    );
    for d in ["copy", "fork"] {
        cli.stop(d);
    }
}
