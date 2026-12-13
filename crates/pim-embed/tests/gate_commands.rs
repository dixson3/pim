//! Gate-command policy (issue #96): a handle executes a gate's command
//! conditions only when its opener allowed it. Covered on an `edn:` store
//! (a context per call) and a `ladybug-memory:` store (a retained context),
//! on both paths that execute today: `gate.resolve` with `run`, and the
//! implicit run without it. The `ladybug-memory:` leg compiles only with the
//! `ladybug` feature; a build without the engine runs the `edn:` leg.
//!
//! Author: James Dixson (`dixson3`). License: MIT.

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use pim_app::envelope::error_details;
use pim_core::gate::{self, CommandOutcome, CommandRunner, Composition, Condition, GateSpec};
use pim_embed::args::GlobalArgs;
use pim_embed::{GateCommandPolicy, GateRunner, OpenOpts, Pim, coerce_args};
use serde_json::{Value, json};

/// The two store kinds every refusal test runs on.
#[derive(Clone, Copy, Debug)]
enum Kind {
    Edn,
    #[cfg(feature = "ladybug")]
    Memory,
}

#[cfg(feature = "ladybug")]
const KINDS: [Kind; 2] = [Kind::Edn, Kind::Memory];
#[cfg(not(feature = "ladybug"))]
const KINDS: [Kind; 1] = [Kind::Edn];

fn store_uri(kind: Kind, dir: &Path) -> String {
    match kind {
        Kind::Edn => format!("edn:{}", dir.join("work.edn").display()),
        #[cfg(feature = "ladybug")]
        Kind::Memory => "ladybug-memory:".into(),
    }
}

fn open(kind: Kind, dir: &Path, opts: OpenOpts) -> Pim {
    let mut pim = Pim::open(
        &store_uri(kind, dir),
        Some("work"),
        OpenOpts {
            actor: Some("agent".into()),
            cwd: Some(dir.to_path_buf()),
            create: true,
            ..opts
        },
    )
    .unwrap();
    pim.init(dir.to_str().unwrap(), "issue", Value::Null)
        .unwrap();
    pim
}

/// A shell command that creates `dir/name`.
fn touch(dir: &Path, name: &str) -> String {
    format!("touch '{}'", dir.join(name).display())
}

fn create_gate(pim: &mut Pim, spec: &GateSpec) -> String {
    create_gate_labelled(pim, spec, &[])
}

/// A gate node carrying `labels`. A `pim-alias:<name>` label is how a
/// document mount records a node's alias; `node_create` writes the same
/// label, so a test needs no mount to give a gate an alias.
fn create_gate_labelled(pim: &mut Pim, spec: &GateSpec, labels: &[&str]) -> String {
    let m = gate::create_gate(spec, Default::default()).unwrap();
    let props = serde_json::to_value(&m.op).unwrap()["props"].clone();
    let prop: Vec<String> = props
        .as_object()
        .unwrap()
        .iter()
        .map(|(k, v)| format!("{k}={v}"))
        .collect();
    let out = pim
        .verb(
            "node_create",
            json!({"kind": "gate", "prop": prop, "prop-str": ["title=g"], "label": labels}),
        )
        .unwrap();
    out.data["node"]["id"].as_str().unwrap().to_string()
}

fn resolve(pim: &mut Pim, args: Value) -> pim_core::Result<Value> {
    pim.builtin("gate.resolve", &coerce_args(args).unwrap())
        .map(|o| o.data)
}

fn show(pim: &mut Pim, gate: &str) -> Value {
    pim.builtin("gate.show", &coerce_args(json!({"gate": gate})).unwrap())
        .unwrap()
        .data
}

/// What a refused call must leave unchanged: the gate as `gate.show`
/// reports it, the node list, and on `edn:` the store file's bytes (the
/// journal, so its command count too).
fn snapshot(pim: &mut Pim, kind: Kind, dir: &Path, gate: &str) -> (Value, Value, Option<Vec<u8>>) {
    let nodes = pim.verb("node_list", json!({})).unwrap().data;
    let bytes = match kind {
        Kind::Edn => Some(std::fs::read(dir.join("work.edn")).unwrap()),
        #[cfg(feature = "ladybug")]
        Kind::Memory => None,
    };
    (show(pim, gate), nodes, bytes)
}

fn assert_refused(
    e: &pim_core::Error,
    gate: &str,
    alias: Option<&str>,
    conditions: &[(&str, &str)],
    cwd: &Path,
) {
    assert_eq!(e.code(), "unsupported", "{e}");
    let d = error_details(e);
    assert_eq!(d["reason"], "gate_command_refused", "{d:?}");
    assert_eq!(d["gate"], gate, "{d:?}");
    assert_eq!(d["alias"], json!(alias), "{d:?}");
    let want: Vec<Value> = conditions
        .iter()
        .map(|(c, cmd)| json!({"condition": c, "command": cmd, "cwd": cwd.display().to_string()}))
        .collect();
    assert_eq!(d["commands"], Value::Array(want), "{d:?}");
}

fn process_cwd() -> PathBuf {
    std::env::current_dir().unwrap()
}

/// (1), (3), (4): a refused explicit `run` writes nothing, spawns nothing,
/// names both command conditions and is refused again on a second call.
#[test]
fn refused_run_writes_nothing_and_names_every_command() {
    for kind in KINDS {
        let dir = tempfile::tempdir().unwrap();
        let mut pim = open(kind, dir.path(), OpenOpts::default());
        let (a, b) = (touch(dir.path(), "a"), touch(dir.path(), "b"));
        let g = create_gate(
            &mut pim,
            &GateSpec::new(
                Composition::All,
                vec![Condition::command("a", &a), Condition::command("b", &b)],
            ),
        );
        let before = snapshot(&mut pim, kind, dir.path(), &g);
        for _ in 0..2 {
            let e = resolve(&mut pim, json!({"gate": g, "run": true})).unwrap_err();
            assert_refused(&e, &g, None, &[("a", &a), ("b", &b)], &process_cwd());
            assert!(pim.last_command().is_none(), "{kind:?}");
            assert_eq!(snapshot(&mut pim, kind, dir.path(), &g), before, "{kind:?}");
            assert!(!dir.path().join("a").exists(), "{kind:?}");
            assert!(!dir.path().join("b").exists(), "{kind:?}");
        }
        // The `cwd` argument is what the refusal reports; a relative one
        // is reported joined to the process's working directory, as the
        // shell would resolve it.
        let e = resolve(
            &mut pim,
            json!({"gate": g, "run": true, "condition": "b", "cwd": dir.path().to_str().unwrap()}),
        )
        .unwrap_err();
        assert_refused(&e, &g, None, &[("b", &b)], dir.path());
        let e = resolve(
            &mut pim,
            json!({"gate": g, "run": true, "condition": "b", "cwd": "sub/dir"}),
        )
        .unwrap_err();
        assert_refused(&e, &g, None, &[("b", &b)], &process_cwd().join("sub/dir"));
        let v = resolve(&mut pim, json!({"gate": g, "cwd": "sub"})).unwrap();
        assert_eq!(
            v["commands_not_run"][0]["cwd"],
            process_cwd().join("sub").display().to_string(),
            "{v}"
        );
    }
}

/// The refusal names the gate's alias when its node carries one, and
/// reports `null` otherwise (the case above).
#[test]
fn a_refusal_reports_the_gate_alias() {
    for kind in KINDS {
        let dir = tempfile::tempdir().unwrap();
        let mut pim = open(kind, dir.path(), OpenOpts::default());
        let a = touch(dir.path(), "a");
        let g = create_gate_labelled(
            &mut pim,
            &GateSpec::single(Condition::command("a", &a)),
            &["pim-alias:release-check", "ci"],
        );
        let e = resolve(&mut pim, json!({"gate": g, "run": true})).unwrap_err();
        assert_refused(&e, &g, Some("release-check"), &[("a", &a)], &process_cwd());
        assert!(e.to_string().contains("(release-check)"), "{e}");
        assert!(!dir.path().join("a").exists(), "{kind:?}");
    }
}

/// (2), (4): the implicit run on a refusing handle runs nothing and fails
/// nothing: it re-checks the gate and lists the commands it did not run.
#[test]
fn implicit_run_checks_instead_and_lists_commands_not_run() {
    for kind in KINDS {
        let dir = tempfile::tempdir().unwrap();
        let mut pim = open(kind, dir.path(), OpenOpts::default());
        let a = touch(dir.path(), "a");
        let g = create_gate(&mut pim, &GateSpec::single(Condition::command("a", &a)));
        let before = snapshot(&mut pim, kind, dir.path(), &g);
        for _ in 0..2 {
            let v = resolve(&mut pim, json!({"gate": g})).unwrap();
            assert_eq!(v["recorded"], json!([]), "{v}");
            assert_eq!(v["closed_now"], false, "{v}");
            assert_eq!(
                v["commands_not_run"],
                json!([{"condition": "a", "command": a, "cwd": process_cwd().display().to_string()}]),
                "{v}"
            );
            assert_eq!(snapshot(&mut pim, kind, dir.path(), &g), before, "{kind:?}");
            assert!(!dir.path().join("a").exists(), "{kind:?}");
        }
    }
}

/// (8): a timer is still evaluated on the implicit path and can close the
/// gate; the command condition is listed as not run.
#[test]
fn implicit_run_evaluates_timers_on_a_refusing_handle() {
    for kind in KINDS {
        let dir = tempfile::tempdir().unwrap();
        let mut pim = open(kind, dir.path(), OpenOpts::default());
        let a = touch(dir.path(), "a");
        let g = create_gate(
            &mut pim,
            &GateSpec::new(
                Composition::Any,
                vec![Condition::timer_until("t", 1), Condition::command("a", &a)],
            ),
        );
        let v = resolve(&mut pim, json!({"gate": g})).unwrap();
        assert_eq!(v["recorded"], json!([]), "{v}");
        assert_eq!(v["closed_now"], true, "{v}");
        assert_eq!(v["state"]["satisfied"], true, "{v}");
        assert_eq!(v["commands_not_run"][0]["condition"], "a", "{v}");
        assert_eq!(v["commands_not_run"].as_array().unwrap().len(), 1, "{v}");
        assert!(!dir.path().join("a").exists(), "{kind:?}");
        assert_eq!(show(&mut pim, &g)["closed"], true);
    }
}

/// (9): explicit `run` with no open command condition spawns nothing and
/// proceeds as today; earlier refusals keep their codes.
#[test]
fn run_without_open_commands_proceeds_and_earlier_answers_come_first() {
    for kind in KINDS {
        let dir = tempfile::tempdir().unwrap();
        let mut pim = open(kind, dir.path(), OpenOpts::default());
        let g = create_gate(&mut pim, &GateSpec::single(Condition::human("alice")));
        let v = resolve(&mut pim, json!({"gate": g, "run": true})).unwrap();
        assert_eq!(v["recorded"], json!([]), "{v}");
        assert_eq!(v["closed_now"], false, "{v}");
        assert!(v.get("commands_not_run").is_none(), "{v}");

        let e = resolve(
            &mut pim,
            json!({"gate": g, "run": true, "condition": "alice"}),
        )
        .unwrap_err();
        assert_eq!(e.code(), "invalid_args", "{e}");
        let e = resolve(&mut pim, json!({"gate": g, "run": true, "condition": "zz"})).unwrap_err();
        assert_eq!(e.code(), "not_found", "{e}");
        let e = resolve(&mut pim, json!({"gate": g, "run": true, "reject": true})).unwrap_err();
        assert_eq!(e.code(), "invalid_args", "{e}");
        let e = resolve(&mut pim, json!({"gate": "ffffffffffff", "run": true})).unwrap_err();
        assert_eq!(e.code(), "not_found", "{e}");

        // Report by hand is unaffected; then the gate is resolved: `conflict`.
        let other = create_gate(
            &mut pim,
            &GateSpec::new(
                Composition::Any,
                vec![
                    Condition::human("alice"),
                    Condition::command("a", touch(dir.path(), "a")),
                ],
            ),
        );
        let v = resolve(
            &mut pim,
            json!({"gate": other, "condition": "alice", "by": "alice"}),
        )
        .unwrap();
        assert_eq!(v["closed_now"], true, "{v}");
        let e = resolve(&mut pim, json!({"gate": other, "run": true})).unwrap_err();
        assert_eq!(e.code(), "conflict", "{e}");
        // A node that is not a gate.
        let task = pim
            .verb(
                "node_create",
                json!({"kind": "task", "prop-str": ["title=t"]}),
            )
            .unwrap();
        let t = task.data["node"]["id"].as_str().unwrap().to_string();
        let e = resolve(&mut pim, json!({"gate": t, "run": true})).unwrap_err();
        assert_eq!(e.code(), "invalid_args", "{e}");
        assert!(!dir.path().join("a").exists());
    }
}

type Calls = Arc<Mutex<Vec<(String, Option<PathBuf>)>>>;

struct Recording(Calls);

impl CommandRunner for Recording {
    fn run(&self, command: &str) -> CommandOutcome {
        self.run_in(command, None)
    }

    fn run_in(&self, command: &str, cwd: Option<&Path>) -> CommandOutcome {
        self.0
            .lock()
            .unwrap()
            .push((command.to_string(), cwd.map(Path::to_path_buf)));
        CommandOutcome {
            exit_code: Some(0),
            stdout: String::new(),
            stderr: String::new(),
        }
    }
}

/// (5): a supplied runner receives the command and the `cwd` argument, and
/// its passing outcome closes the gate. It wins over `gate_commands`.
#[test]
fn a_supplied_runner_runs_the_commands() {
    let legs = [
        (Kind::Edn, false),
        #[cfg(feature = "ladybug")]
        (Kind::Memory, true),
    ];
    for (kind, shell_too) in legs {
        let dir = tempfile::tempdir().unwrap();
        let calls: Calls = Arc::default();
        let opts = OpenOpts {
            gate_commands: shell_too,
            gate_runner: Some(GateRunner::new(Recording(calls.clone()))),
            ..Default::default()
        };
        let mut pim = open(kind, dir.path(), opts);
        let a = touch(dir.path(), "a");
        let g = create_gate(&mut pim, &GateSpec::single(Condition::command("a", &a)));
        let v = resolve(
            &mut pim,
            json!({"gate": g, "run": true, "cwd": dir.path().to_str().unwrap()}),
        )
        .unwrap();
        assert_eq!(v["closed_now"], true, "{v}");
        assert_eq!(v["recorded"][0]["exit_code"], 0, "{v}");
        assert_eq!(
            *calls.lock().unwrap(),
            vec![(a.clone(), Some(dir.path().to_path_buf()))],
            "{kind:?}"
        );
        // The supplied runner was used, not the shell.
        assert!(!dir.path().join("a").exists(), "{kind:?}");
    }
}

/// A supplied runner that fails every command with exit code 3.
struct Failing;

impl CommandRunner for Failing {
    fn run(&self, _command: &str) -> CommandOutcome {
        CommandOutcome {
            exit_code: Some(3),
            stdout: String::new(),
            stderr: "boom".into(),
        }
    }
}

/// (5): a supplied runner's failing outcome is recorded as a failure and
/// the gate stays open, as with the shell runner and a non-zero exit.
#[test]
fn a_supplied_runner_failure_is_recorded_and_the_gate_stays_open() {
    for kind in KINDS {
        let dir = tempfile::tempdir().unwrap();
        let opts = OpenOpts {
            gate_runner: Some(GateRunner::new(Failing)),
            ..Default::default()
        };
        let mut pim = open(kind, dir.path(), opts);
        let g = create_gate(&mut pim, &GateSpec::single(Condition::command("a", "make")));
        for args in [json!({"gate": g, "run": true}), json!({"gate": g})] {
            let v = resolve(&mut pim, args).unwrap();
            assert_eq!(v["closed_now"], false, "{v}");
            assert_eq!(v["state"]["satisfied"], false, "{v}");
            assert_eq!(v["recorded"][0]["condition"], "a", "{v}");
            assert_eq!(v["recorded"][0]["outcome"], "fail", "{v}");
            assert_eq!(v["recorded"][0]["exit_code"], 3, "{v}");
            assert_eq!(v["recorded"][0]["detail"], "boom", "{v}");
            assert_eq!(show(&mut pim, &g)["closed"], false, "{kind:?}");
        }
    }
}

/// (6): `gate_commands: true` executes with the shell, as today, on both
/// paths.
#[test]
fn gate_commands_true_runs_with_the_shell() {
    for kind in KINDS {
        let dir = tempfile::tempdir().unwrap();
        let opts = OpenOpts {
            gate_commands: true,
            ..Default::default()
        };
        let mut pim = open(kind, dir.path(), opts);
        let g = create_gate(
            &mut pim,
            &GateSpec::single(Condition::command("a", touch(dir.path(), "a"))),
        );
        let v = resolve(&mut pim, json!({"gate": g, "run": true})).unwrap();
        assert_eq!(v["closed_now"], true, "{v}");
        assert!(dir.path().join("a").exists(), "{kind:?}");

        let h = create_gate(
            &mut pim,
            &GateSpec::single(Condition::command("b", touch(dir.path(), "b"))),
        );
        let v = resolve(&mut pim, json!({"gate": h})).unwrap();
        assert_eq!(v["closed_now"], true, "{v}");
        assert!(v.get("commands_not_run").is_none(), "{v}");
        assert!(dir.path().join("b").exists(), "{kind:?}");
    }
}

/// (7): `Pim::open_global` refuses with a `GlobalArgs` that chose no
/// policy, on both paths, and executes with the shell policy the CLI sets.
#[test]
fn open_global_refuses_by_default_and_runs_with_the_cli_policy() {
    for policy in [GateCommandPolicy::Refuse, GateCommandPolicy::Shell] {
        let shell = matches!(policy, GateCommandPolicy::Shell);
        let dir = tempfile::tempdir().unwrap();
        let global = GlobalArgs {
            store: Some(store_uri(Kind::Edn, dir.path())),
            namespace: Some("work".into()),
            actor: Some("agent".into()),
            gate_commands: policy,
            ..Default::default()
        };
        if !shell {
            assert!(matches!(
                GlobalArgs::default().gate_commands,
                GateCommandPolicy::Refuse
            ));
        }
        let mut pim = Pim::open_global(global, dir.path(), true).unwrap();
        pim.init(dir.path().to_str().unwrap(), "issue", Value::Null)
            .unwrap();
        let a = touch(dir.path(), "a");
        let g = create_gate(&mut pim, &GateSpec::single(Condition::command("a", &a)));
        let explicit = resolve(&mut pim, json!({"gate": g, "run": true}));
        let h = create_gate(
            &mut pim,
            &GateSpec::single(Condition::command("b", touch(dir.path(), "b"))),
        );
        let implicit = resolve(&mut pim, json!({"gate": h})).unwrap();
        if shell {
            assert_eq!(explicit.unwrap()["closed_now"], true);
            assert_eq!(implicit["closed_now"], true, "{implicit}");
            assert!(dir.path().join("a").exists());
            assert!(dir.path().join("b").exists());
        } else {
            assert_refused(
                &explicit.unwrap_err(),
                &g,
                None,
                &[("a", &a)],
                &process_cwd(),
            );
            assert_eq!(
                implicit["commands_not_run"][0]["condition"], "b",
                "{implicit}"
            );
            assert!(!dir.path().join("a").exists());
            assert!(!dir.path().join("b").exists());
        }
    }
}

/// `Context::in_memory` and `Context::from_handle` take the locator's
/// policy, so a context built from a default locator refuses.
#[test]
fn a_default_locator_refuses() {
    assert!(!pim_app::StoreLocator::default().gate_commands.allows());
    assert!(!OpenOpts::default().gate_command_policy().allows());
    let o = OpenOpts::from_value(json!({"gate_commands": true})).unwrap();
    assert!(matches!(o.gate_command_policy(), GateCommandPolicy::Shell));
    // A binding's options cannot supply a runner.
    let e = OpenOpts::from_value(json!({"gate_runner": "sh"})).unwrap_err();
    assert_eq!(e.code(), "invalid_args", "{e}");
}
