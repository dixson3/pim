//! P6 (edn-native-pim, pim-pan.7): process runs through the CLI. `pim doc
//! run-*` on an F-04 instance (document mode and `--frozen`), N-36..N-38
//! through `pim doc validate`, two real concurrent `pim` processes
//! completing one attempt, and `pim run` on an opened store whose process
//! was written by generic verbs (runtime C12 validation).

use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};

use serde_json::Value;

const FIX: &str = "../pim-document/tests/fixtures";

fn pim() -> Command {
    let mut c = Command::new(env!("CARGO_BIN_EXE_pim"));
    c.env("PIM_ACTOR", "planner");
    c
}

fn json(out: &Output) -> Value {
    serde_json::from_slice(&out.stdout).unwrap_or_else(|e| {
        panic!(
            "{e}: stdout={} stderr={}",
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        )
    })
}

fn run_json(cwd: Option<&Path>, args: &[&str]) -> (Value, i32) {
    let mut c = pim();
    if let Some(d) = cwd {
        c.current_dir(d);
    }
    let out = c.arg("--json").args(args).output().unwrap();
    (json(&out), out.status.code().unwrap_or(-1))
}

fn ok(args: &[&str]) -> Value {
    let (v, code) = run_json(None, args);
    assert_eq!(code, 0, "{args:?}: {v}");
    v["data"].clone()
}

fn err(args: &[&str]) -> (Value, i32) {
    let (v, code) = run_json(None, args);
    assert_eq!(v["ok"], false, "{args:?}: {v}");
    (v["error"].clone(), code)
}

fn fixture(rel: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join(FIX).join(rel)
}

fn s(p: &Path) -> &str {
    p.to_str().unwrap()
}

fn actionable(v: &Value) -> Vec<String> {
    v["actionable"]
        .as_array()
        .unwrap()
        .iter()
        .map(|a| a["element"].as_str().unwrap().to_string())
        .collect()
}

fn setup() -> (tempfile::TempDir, PathBuf) {
    let dir = tempfile::tempdir().unwrap();
    let inst = dir.path().join("research.edn");
    ok(&[
        "doc",
        "instantiate",
        s(&fixture("valid/research-process.edn")),
        s(&inst),
    ]);
    (dir, inst)
}

fn step(flag: &str, inst: &Path, run: &str, el: &str, outputs: Option<&str>) -> Value {
    let o = format!("{run}:research/{el}");
    let mut a = vec!["doc", "run-claim", inst.to_str().unwrap(), &o];
    if !flag.is_empty() {
        a.insert(1, flag);
    }
    ok(&a);
    let mut a = vec!["doc", "run-complete", inst.to_str().unwrap(), &o];
    if let Some(x) = outputs {
        a.extend(["--outputs", x]);
    }
    if !flag.is_empty() {
        a.insert(1, flag);
    }
    ok(&a)["result"].clone()
}

#[test]
fn cli_t1_trace_and_frozen_continuation() {
    let (dir, inst) = setup();
    // Dependency readiness is not enabled by the process app.
    let (e, code) = err(&["doc", "ready", s(&inst)]);
    assert_eq!((e["code"].as_str(), code), (Some("invalid_args"), 2));

    let started = ok(&["doc", "run-start", s(&inst), "research"]);
    assert_eq!(started["written"], true);
    let run = started["result"]["run"].as_str().unwrap().to_string();
    assert_eq!(actionable(&started["result"]), ["research/retrieve"]);
    for (el, next) in [
        ("retrieve", "research/assess"),
        ("assess", "research/synthesize"),
        ("synthesize", "research/critique"),
    ] {
        let r = step("", &inst, &run, el, Some("{\"ok\":true}"));
        assert_eq!(actionable(&r), [next]);
    }
    let r = step("", &inst, &run, "critique", Some("{\"route\":\"accept\"}"));
    assert_eq!(actionable(&r), ["research/sufficient"]);
    let rd = ok(&["doc", "run-ready", s(&inst), &run]);
    assert_eq!(actionable(&rd), ["research/sufficient"]);

    // Freeze mid-run and continue with --frozen.
    let db = dir.path().join("research.db");
    ok(&["doc", "freeze", s(&inst), s(&db)]);
    let rd = ok(&["doc", "--frozen", "run-ready", s(&db), &run]);
    assert_eq!(actionable(&rd), ["research/sufficient"]);
    let r = step("--frozen", &db, &run, "sufficient", None);
    assert_eq!(r["selection"], "accept");
    assert_eq!(actionable(&r), ["research/package"]);
    let r = step("--frozen", &db, &run, "package", None);
    assert_eq!(r["run_status"], "completed");
    let show = ok(&["doc", "--frozen", "run-show", s(&db), &run]);
    assert_eq!(show["status"], "completed");
    let refine = show["occurrences"]
        .as_array()
        .unwrap()
        .iter()
        .find(|o| o["element"] == "research/refine")
        .unwrap();
    assert_eq!(refine["status"], "skipped");
    // The instance file still holds the mid-run state (the freeze copied it).
    let rd = ok(&["doc", "run-ready", s(&inst), &run]);
    assert_eq!(actionable(&rd), ["research/sufficient"]);
    // Errors keep the §D envelope: a non-actionable claim is a conflict.
    let (e, code) = err(&[
        "doc",
        "run-claim",
        s(&inst),
        &format!("{run}:research/package"),
    ]);
    assert_eq!((e["code"].as_str(), code), (Some("conflict"), 4));
    assert_eq!(e["details"]["document_code"], "conflict");
    // The instance validates with its run history.
    let v = ok(&["doc", "validate", s(&inst)]);
    assert_eq!(v["role"], "instance");
}

#[test]
fn cli_n36_n37_n38() {
    for (f, env, dcode, rule, line, col, exit) in [
        (
            "invalid/process-cycle.edn",
            "invalid_args",
            "invalid_process",
            Some("process_cycle_unsupported"),
            12,
            7,
            2,
        ),
        (
            "invalid/process-parallel.edn",
            "unsupported",
            "unsupported_bpmn_construct",
            None,
            7,
            8,
            1,
        ),
        (
            "invalid/process-undeclared-outcome.edn",
            "invalid_args",
            "invalid_process",
            Some("undeclared_outcome"),
            9,
            45,
            2,
        ),
    ] {
        let (e, code) = err(&["doc", "validate", s(&fixture(f))]);
        assert_eq!(e["code"], env, "{f}: {e}");
        assert_eq!(code, exit, "{f}");
        assert_eq!(e["details"]["document_code"], dcode, "{f}");
        assert_eq!(e["details"]["rule"].as_str(), rule, "{f}");
        let d = &e["details"]["diagnostics"];
        assert_eq!(d.as_array().unwrap().len(), 1, "{f}");
        assert_eq!(d[0]["span"]["line"], line, "{f}");
        assert_eq!(d[0]["span"]["column"], col, "{f}");
        // instantiate refuses the same way and writes nothing.
        let dir = tempfile::tempdir().unwrap();
        let out = dir.path().join("x.edn");
        let (e, _) = err(&["doc", "instantiate", s(&fixture(f)), s(&out)]);
        assert_eq!(e["details"]["document_code"], dcode, "{f}");
        assert!(!out.exists(), "{f}");
    }
}

/// Two real `pim` processes complete the same running attempt: exactly one
/// wins, the other exits 4 with `conflict`.
#[test]
fn cli_concurrent_completions_exactly_one_wins() {
    let (_dir, inst) = setup();
    let run = ok(&["doc", "run-start", s(&inst), "research"])["result"]["run"]
        .as_str()
        .unwrap()
        .to_string();
    let o = format!("{run}:research/retrieve");
    ok(&["doc", "run-claim", s(&inst), &o]);
    let kids: Vec<_> = (0..2)
        .map(|k| {
            pim()
                .args([
                    "--json",
                    "doc",
                    "run-complete",
                    s(&inst),
                    &o,
                    "--outputs",
                    &format!("{{\"by\":{k}}}"),
                    "--by",
                    &format!("w{k}"),
                ])
                .stdout(Stdio::piped())
                .stderr(Stdio::piped())
                .spawn()
                .unwrap()
        })
        .collect();
    let outs: Vec<Output> = kids
        .into_iter()
        .map(|c| c.wait_with_output().unwrap())
        .collect();
    let codes: Vec<i32> = outs.iter().map(|o| o.status.code().unwrap()).collect();
    assert_eq!(codes.iter().filter(|c| **c == 0).count(), 1, "{codes:?}");
    let loser = outs.iter().find(|o| o.status.code() != Some(0)).unwrap();
    assert_eq!(loser.status.code(), Some(4));
    let v = json(loser);
    assert_eq!(v["error"]["code"], "conflict");
    let show = ok(&["doc", "run-show", s(&inst), &run]);
    let r = show["occurrences"]
        .as_array()
        .unwrap()
        .iter()
        .find(|o| o["element"] == "research/retrieve")
        .unwrap();
    assert_eq!(r["status"], "succeeded");
    assert_eq!(r["attempts"].as_array().unwrap().len(), 1);
}

fn node(dir: &Path, kind: &str, props: &[&str], labels: &[&str]) -> String {
    let mut a = vec!["node", "create", "--kind", kind];
    for p in props {
        a.extend(["--prop", p]);
    }
    for l in labels {
        a.extend(["--label", l]);
    }
    let (v, code) = run_json(Some(dir), &a);
    assert_eq!(code, 0, "{v}");
    v["data"]["node"]["id"].as_str().unwrap().to_string()
}

fn edge(dir: &Path, from: &str, to: &str, ty: &str, props: &[&str]) {
    let mut a = vec!["edge", "add", from, to, "--type", ty];
    for p in props {
        a.extend(["--prop", p]);
    }
    let (v, code) = run_json(Some(dir), &a);
    assert_eq!(code, 0, "{v}");
}

/// `pim run` on an opened store (no document): a process written by
/// generic verbs is checked against C12 when a run starts.
#[test]
fn generic_store_run_with_runtime_validation() {
    let dir = tempfile::tempdir().unwrap();
    let d = dir.path();
    let (v, code) = run_json(Some(d), &["init", "--app", "process"]);
    assert_eq!(code, 0, "{v}");
    let p = node(d, "process", &["title=\"P\""], &["pim-alias:p"]);
    let st = node(d, "start-event", &[], &[]);
    let t = node(d, "task", &["executor={\"kind\":\"agent\"}"], &[]);
    let g = node(
        d,
        "exclusive-gateway",
        &["outcomes=[\"again\",\"done\"]"],
        &[],
    );
    let en = node(d, "end-event", &[], &[]);
    for x in [&st, &t, &g, &en] {
        edge(d, x, &p, "element-of", &[]);
    }
    edge(d, &st, &t, "sequence-flow", &[]);
    edge(d, &t, &g, "sequence-flow", &[]);
    edge(d, &g, &en, "sequence-flow", &["outcome=\"done\""]);
    edge(d, &g, &t, "sequence-flow", &["outcome=\"again\""]);
    // Core accepted the loop; the run refuses it.
    let (v, code) = run_json(Some(d), &["run", "start", "p"]);
    assert_eq!(code, 2, "{v}");
    assert_eq!(v["error"]["code"], "invalid_args");
    let msg = v["error"]["message"].as_str().unwrap();
    assert!(msg.contains("process_cycle_unsupported"), "{msg}");

    // A valid generic process runs through `pim run`.
    let q = node(d, "process", &["title=\"Q\""], &["pim-alias:q"]);
    let s2 = node(d, "start-event", &[], &[]);
    let t2 = node(d, "task", &["executor={\"kind\":\"agent\"}"], &[]);
    let e2 = node(d, "end-event", &[], &[]);
    for x in [&s2, &t2, &e2] {
        edge(d, x, &q, "element-of", &[]);
    }
    edge(d, &s2, &t2, "sequence-flow", &[]);
    edge(d, &t2, &e2, "sequence-flow", &[]);
    let (v, code) = run_json(Some(d), &["run", "start", "q"]);
    assert_eq!(code, 0, "{v}");
    let run = v["data"]["run"].as_str().unwrap().to_string();
    assert_eq!(v["data"]["actionable"][0]["element_id"], t2.as_str());
    let o = v["data"]["actionable"][0]["occurrence"]
        .as_str()
        .unwrap()
        .to_string();
    let (v, code) = run_json(Some(d), &["run", "claim", &o]);
    assert_eq!(code, 0, "{v}");
    let (v, code) = run_json(Some(d), &["run", "complete", &o, "--result", "\"done\""]);
    assert_eq!(code, 0, "{v}");
    assert_eq!(v["data"]["run_status"], "completed");
    let (v, _) = run_json(Some(d), &["run", "show", &run]);
    assert_eq!(v["data"]["completed"], true);
    // Flags that do not apply to an operation are refused.
    let (v, code) = run_json(Some(d), &["run", "ready", &run, "--reason", "x"]);
    assert_eq!(
        (v["error"]["code"].as_str(), code),
        (Some("invalid_args"), 2)
    );
}

// ------------------------------------------------------- correction 1

/// A generic store with process `q` (start -> t -> end) and one run.
/// Returns (dir, run, task element id, task occurrence id).
fn generic_run() -> (tempfile::TempDir, String, String, String) {
    let dir = tempfile::tempdir().unwrap();
    let d = dir.path();
    let (v, code) = run_json(Some(d), &["init", "--app", "process"]);
    assert_eq!(code, 0, "{v}");
    let q = node(d, "process", &["title=\"Q\""], &["pim-alias:q"]);
    let s0 = node(d, "start-event", &[], &[]);
    let t = node(
        d,
        "task",
        &["executor={\"kind\":\"agent\"}", "rework={\"max_cycles\":1}"],
        &[],
    );
    let e0 = node(d, "end-event", &[], &[]);
    for x in [&s0, &t, &e0] {
        edge(d, x, &q, "element-of", &[]);
    }
    edge(d, &s0, &t, "sequence-flow", &[]);
    edge(d, &t, &e0, "sequence-flow", &[]);
    let (v, code) = run_json(Some(d), &["run", "start", "q"]);
    assert_eq!(code, 0, "{v}");
    let run = v["data"]["run"].as_str().unwrap().to_string();
    let occ = v["data"]["actionable"][0]["occurrence"]
        .as_str()
        .unwrap()
        .to_string();
    (dir, run, t, occ)
}

fn refused(d: &Path, args: &[&str], code: &str, exit: i32, needle: &str) -> Value {
    let (v, c) = run_json(Some(d), args);
    assert_eq!(v["ok"], false, "{args:?}: {v}");
    assert_eq!(
        (v["error"]["code"].as_str(), c),
        (Some(code), exit),
        "{args:?}: {v}"
    );
    let msg = v["error"]["message"].as_str().unwrap();
    assert!(msg.contains(needle), "{args:?}: {msg}");
    v
}

/// Run nodes and links are written only by the `run` verb; `--raw` is the
/// explicit bypass; malformed run shapes are classified, never internal.
#[test]
fn generic_writes_to_run_state_are_refused() {
    let (dir, run, t, occ) = generic_run();
    let d = dir.path();
    let p = "run_state_protected";
    refused(
        d,
        &[
            "node",
            "create",
            "--kind",
            "occurrence",
            "--prop",
            "element=\"x\"",
        ],
        "appspec_violation",
        2,
        p,
    );
    refused(
        d,
        &["node", "create", "--kind", "attempt", "--prop", "n=1"],
        "appspec_violation",
        2,
        p,
    );
    refused(
        d,
        &["node", "update", &occ, "--set", "status=\"succeeded\""],
        "appspec_violation",
        2,
        p,
    );
    refused(
        d,
        &["node", "update", &run, "--status", "completed"],
        "appspec_violation",
        2,
        p,
    );
    refused(d, &["node", "rm", &occ, "--yes"], "appspec_violation", 2, p);
    refused(d, &["label", "add", &run, "x"], "appspec_violation", 2, p);
    refused(d, &["comment", &occ, "hi"], "appspec_violation", 2, p);
    refused(
        d,
        &["edge", "add", &occ, &run, "--type", "in-run"],
        "appspec_violation",
        2,
        p,
    );
    refused(
        d,
        &["edge", "add", &occ, &t, "--type", "occurrence-of"],
        "appspec_violation",
        2,
        p,
    );
    let (v, _) = run_json(Some(d), &["edge", "list", &occ]);
    let eid = v["data"]["edges"][0]["id"].as_str().unwrap().to_string();
    refused(d, &["edge", "rm", &occ, &eid], "appspec_violation", 2, p);
    // The run is intact.
    let (v, code) = run_json(Some(d), &["run", "ready", &run]);
    assert_eq!(code, 0, "{v}");
    assert_eq!(v["data"]["actionable"][0]["occurrence"], occ.as_str());

    // --raw bypasses the guard: a forged second occurrence of the task.
    let (v, code) = run_json(
        Some(d),
        &[
            "--raw",
            "node",
            "create",
            "--kind",
            "occurrence",
            "--prop",
            "element=\"t\"",
        ],
    );
    assert_eq!(code, 0, "{v}");
    let dup = v["data"]["node"]["id"].as_str().unwrap().to_string();
    for (to, ty) in [(&t, "occurrence-of"), (&run, "in-run")] {
        let (v, code) = run_json(Some(d), &["--raw", "edge", "add", &dup, to, "--type", ty]);
        assert_eq!(code, 0, "{v}");
    }
    let v = refused(
        d,
        &["run", "show", &run],
        "invalid_args",
        2,
        "malformed_run",
    );
    assert!(
        v["error"]["message"]
            .as_str()
            .unwrap()
            .contains("two occurrences")
    );
    // Remove the forgery and the original: a missing occurrence.
    for x in [&dup, &occ] {
        let (v, code) = run_json(Some(d), &["--raw", "node", "rm", x, "--yes"]);
        assert_eq!(code, 0, "{v}");
    }
    let v = refused(
        d,
        &["run", "show", &run],
        "invalid_args",
        2,
        "malformed_run",
    );
    assert!(
        v["error"]["message"]
            .as_str()
            .unwrap()
            .contains("no occurrence")
    );
}

/// Correction 3: while a run is running, generic writes that would change
/// its process are refused up front (`process_definition_changed`); a
/// `--raw` change (the explicit bypass) is caught by the run's digest on
/// every run operation, and `params` is covered by that digest.
#[test]
fn generic_definition_change_mid_run_is_refused() {
    let (dir, run, t, occ) = generic_run();
    let d = dir.path();
    let pc = "process_definition_changed";
    // The guard: props (params, rework), labels, flows, new members.
    refused(
        d,
        &["node", "update", &t, "--set", "params={\"q\":2}"],
        "conflict",
        4,
        pc,
    );
    refused(
        d,
        &["node", "update", &t, "--set", "rework={\"max_cycles\":3}"],
        "conflict",
        4,
        pc,
    );
    refused(
        d,
        &["label", "add", &t, "pim-alias:renamed"],
        "conflict",
        4,
        pc,
    );
    let extra = node(d, "task", &["executor={\"kind\":\"agent\"}"], &[]);
    let (v, _) = run_json(Some(d), &["run", "show", &run]);
    let q = v["data"]["process"].as_str().unwrap().to_string();
    refused(
        d,
        &["edge", "add", &extra, &q, "--type", "element-of"],
        "conflict",
        4,
        pc,
    );
    refused(
        d,
        &["edge", "add", &t, &extra, "--type", "sequence-flow"],
        "conflict",
        4,
        pc,
    );
    // Harmless writes pass: a comment on the element.
    let (v, code) = run_json(Some(d), &["comment", &t, "note"]);
    assert_eq!(code, 0, "{v}");

    // --raw bypasses the guard; the digest (which covers `params`) then
    // refuses every run operation.
    let (v, code) = run_json(
        Some(d),
        &["--raw", "node", "update", &t, "--set", "params={\"q\":2}"],
    );
    assert_eq!(code, 0, "{v}");
    for args in [
        vec!["run", "ready", run.as_str()],
        vec!["run", "show", run.as_str()],
        vec!["run", "claim", occ.as_str()],
    ] {
        let v = refused(d, &args, "conflict", 4, pc);
        assert!(
            v["error"]["message"].as_str().unwrap().contains(&run),
            "{v}"
        );
    }
    // Restoring the definition restores the run.
    let (v, code) = run_json(
        Some(d),
        &["--raw", "node", "update", &t, "--set", "params=null"],
    );
    assert_eq!(code, 0, "{v}");
    let (v, code) = run_json(Some(d), &["run", "claim", &occ]);
    assert_eq!(code, 0, "{v}");
}

/// Runtime C12 checks on generic definitions: `invalid_rework`, and two
/// elements sharing a key (`ambiguous_alias`).
#[test]
fn generic_invalid_rework_and_duplicate_keys() {
    let dir = tempfile::tempdir().unwrap();
    let d = dir.path();
    run_json(Some(d), &["init", "--app", "process"]);
    let q = node(d, "process", &["title=\"Q\""], &["pim-alias:q"]);
    let s0 = node(d, "start-event", &[], &[]);
    let t = node(
        d,
        "task",
        &[
            "executor={\"kind\":\"agent\"}",
            "rework={\"max_cycles\":\"two\"}",
        ],
        &[],
    );
    let e0 = node(d, "end-event", &[], &[]);
    for x in [&s0, &t, &e0] {
        edge(d, x, &q, "element-of", &[]);
    }
    edge(d, &s0, &t, "sequence-flow", &[]);
    edge(d, &t, &e0, "sequence-flow", &[]);
    refused(
        d,
        &["run", "start", "q"],
        "invalid_args",
        2,
        "invalid_rework",
    );

    let r = node(d, "process", &["title=\"R\""], &["pim-alias:r"]);
    let s1 = node(d, "start-event", &[], &["pim-alias:r/x"]);
    let t1 = node(
        d,
        "task",
        &["executor={\"kind\":\"agent\"}"],
        &["pim-alias:r/x"],
    );
    let e1 = node(d, "end-event", &[], &[]);
    for x in [&s1, &t1, &e1] {
        edge(d, x, &r, "element-of", &[]);
    }
    edge(d, &s1, &t1, "sequence-flow", &[]);
    edge(d, &t1, &e1, "sequence-flow", &[]);
    refused(
        d,
        &["run", "start", "r"],
        "invalid_args",
        2,
        "ambiguous_alias",
    );
}

/// Two real `pim run claim` processes on one generic SQLite store: the
/// write transaction serializes them; exactly one wins, the other gets
/// `conflict`.
#[test]
fn generic_sqlite_concurrent_claims_exactly_one_wins() {
    for round in 0..3 {
        let (dir, run, _, occ) = generic_run();
        let d = dir.path();
        let kids: Vec<_> = (0..2)
            .map(|k| {
                pim()
                    .current_dir(d)
                    .args(["--json", "run", "claim", &occ, "--by", &format!("w{k}")])
                    .stdout(Stdio::piped())
                    .stderr(Stdio::piped())
                    .spawn()
                    .unwrap()
            })
            .collect();
        let outs: Vec<Output> = kids
            .into_iter()
            .map(|c| c.wait_with_output().unwrap())
            .collect();
        let codes: Vec<i32> = outs.iter().map(|o| o.status.code().unwrap()).collect();
        assert_eq!(
            codes.iter().filter(|c| **c == 0).count(),
            1,
            "round {round}: {codes:?}"
        );
        let loser = outs.iter().find(|o| o.status.code() != Some(0)).unwrap();
        // The loser is refused by the `run` write transaction (`conflict`,
        // exit 4) or, if it opens the store while the winner commits, by
        // the existing generic open path's admission check, which refuses
        // without modification ("changed during admission"; the CLI's
        // command resolver reports it as `invalid_args`, exit 2, or the
        // open itself as `unsupported`, exit 1: a pre-existing open-path
        // classification, outside P6). Either way
        // nothing is written: one attempt (asserted below).
        let v = json(loser);
        let msg = v["error"]["message"].as_str().unwrap_or_default();
        match loser.status.code() {
            Some(4) => assert_eq!(v["error"]["code"], "conflict", "round {round}"),
            // `unsupported` (exit 1) when the verb's own open hits the race.
            Some(1 | 2) => assert!(
                msg.contains("changed during admission") && msg.contains("without modification"),
                "round {round}: {v}"
            ),
            other => panic!("round {round}: loser exit {other:?}: {v}"),
        }
        let (v, _) = run_json(Some(d), &["run", "show", &run]);
        let task = v["data"]["occurrences"]
            .as_array()
            .unwrap()
            .iter()
            .find(|o| o["kind"] == "task")
            .unwrap()
            .clone();
        assert_eq!(task["status"], "running");
        assert_eq!(
            task["attempts"].as_array().unwrap().len(),
            1,
            "round {round}"
        );
    }
}

/// Git stores serve `run ready` / `run show` but refuse `run` writes.
#[test]
fn git_store_refuses_run_writes() {
    let dir = tempfile::tempdir().unwrap();
    let d = dir.path();
    let git = |args: &[&str]| {
        let ok = Command::new("git")
            .current_dir(d)
            .args(["-c", "user.email=t@t", "-c", "user.name=t"])
            .args(args)
            .status()
            .unwrap()
            .success();
        assert!(ok, "git {args:?}");
    };
    git(&["init", "-q", "."]);
    git(&["commit", "-q", "--allow-empty", "-m", "i"]);
    let store = format!("git:{}", d.display());
    let (v, code) = run_json(Some(d), &["--store", &store, "init", "--app", "process"]);
    assert_eq!(code, 0, "{v}");
    let (v, code) = run_json(
        Some(d),
        &[
            "--store",
            &store,
            "node",
            "create",
            "--kind",
            "process",
            "--prop",
            "title=\"P\"",
            "--label",
            "pim-alias:p",
        ],
    );
    assert_eq!(code, 0, "{v}");
    let v = refused(
        d,
        &["--store", &store, "run", "start", "p"],
        "unsupported",
        1,
        "pim doc --frozen",
    );
    assert!(v["error"]["message"].as_str().unwrap().contains("SQLite"));
    // Reads stay allowed (an unknown run is a plain not_found, not unsupported).
    let (v, _) = run_json(
        Some(d),
        &["--store", &store, "run", "ready", "ffffffffffffffff"],
    );
    assert_eq!(v["error"]["code"], "not_found", "{v}");
}
