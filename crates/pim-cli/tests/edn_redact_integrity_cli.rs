//! A redacting `pim compress` leaves a store in which every command that
//! worked before still works (#76): content a process definition digest
//! covers, strings PIM reads back and numbers PIM reads back refuse the
//! command; everything else is replaced, and runs, guards, invocations
//! and gates answer as before. Stores are tempdir `edn:` stores.
//!
//! Author: James Dixson (`dixson3`). License: MIT.

mod support;

use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

use pim_core::gate::{self, Composition, Condition, GateSpec};
use pim_core::{Namespace, Props, ReplicaId};
use pim_document::store_file::read_store;
use pim_embed::REDACTION_MARKER as MARKER;
use serde_json::{Value, json};

const ROUNDS: &str = include_str!("../../../docs/tutorial/review-rounds.edn");
const EDN: &str = "edn:notes.edn";
/// A literal that cannot occur by accident.
const SECRET: &str = "zqsecret7781xv";
const DIGEST_MARK: &str = "(covered by a process definition digest)";
const READ_MARK: &str = "(read back by PIM)";
const NUMBER_MARK: &str = "(a number PIM reads back)";
const ID_MARK: &str = "(equals an id of the store)";

/// A definition whose success end declares a number, an integer and a
/// string output, with two tasks so a run can advance after the first.
const COUNTED: &str = r#"(pim {:format :pim/document :version 1 :role :definition :id "counted"}
  (namespace counts {:app process}
    (process tally {:title "Count things"}
      (start begin)
      (task count {:title "Count" :executor {:kind :agent :role "counter"}})
      (task confirm {:title "Confirm" :executor {:kind :agent :role "checker"}})
      (end done {:outputs {:total {:type :integer :from :count}
                           :ratio {:type :number :from :count}
                           :note {:type :string :from :count}}})
      (sequence-flow f1 begin count)
      (sequence-flow f2 count confirm)
      (sequence-flow f3 confirm done))))
"#;

fn call(cwd: &Path, actor: &str, args: &[&str]) -> (bool, Value, String) {
    let out = support::pim_command()
        .current_dir(cwd)
        .env("PIM_ACTOR", actor)
        .env_remove("PIM_EDN_LOCK_TIMEOUT_MS")
        .args(["--json", "--store", EDN])
        .args(args)
        .output()
        .unwrap();
    let text = format!(
        "{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    let v: Value = serde_json::from_slice(&out.stdout)
        .unwrap_or_else(|e| panic!("pim {args:?}: stdout is not JSON ({e}): {text}"));
    (v["ok"] == true, v, text)
}

/// The `data` of a command that must succeed.
fn ok(cwd: &Path, args: &[&str]) -> Value {
    let (ok, v, _) = call(cwd, "lead", args);
    assert!(ok, "pim {args:?}: {v}");
    v["data"].clone()
}

fn id_of(v: &Value) -> String {
    v["node"]["id"].as_str().unwrap().to_string()
}

fn text(v: &Value) -> String {
    v.as_str()
        .unwrap_or_else(|| panic!("not a string: {v}"))
        .to_string()
}

/// Every file under `dir`, by relative path.
fn tree(dir: &Path) -> BTreeMap<String, Vec<u8>> {
    fn walk(root: &Path, dir: &Path, out: &mut BTreeMap<String, Vec<u8>>) {
        for e in fs::read_dir(dir).unwrap() {
            let path = e.unwrap().path();
            if path.is_dir() {
                walk(root, &path, out);
            } else {
                let name = path.strip_prefix(root).unwrap().display().to_string();
                out.insert(name, fs::read(&path).unwrap());
            }
        }
    }
    let mut out = BTreeMap::new();
    walk(dir, dir, &mut out);
    out
}

fn has(bytes: &[u8], needle: &str) -> bool {
    bytes.windows(needle.len()).any(|w| w == needle.as_bytes())
}

/// Whether the store file or its sidecar holds `literal`.
fn in_store(dir: &Path, literal: &str) -> bool {
    ["notes.edn", "notes-log.edn"]
        .iter()
        .filter_map(|f| fs::read(dir.join(f)).ok())
        .any(|b| has(&b, literal))
}

fn copy_dir(from: &Path) -> tempfile::TempDir {
    let to = tempfile::tempdir().unwrap();
    for (name, bytes) in tree(from) {
        let dest = to.path().join(name);
        fs::create_dir_all(dest.parent().unwrap()).unwrap();
        fs::write(dest, bytes).unwrap();
    }
    to
}

/// The node of every record of the store, by node id.
fn nodes(dir: &Path) -> BTreeMap<String, Value> {
    let sidecar = fs::read(dir.join("notes-log.edn")).ok();
    let c = read_store(
        &fs::read(dir.join("notes.edn")).unwrap(),
        sidecar.as_deref(),
    )
    .unwrap();
    assert!(c.file.commands.is_empty(), "the store is not compressed");
    c.file
        .snapshot
        .expect("no snapshot")
        .base
        .records
        .iter()
        .map(|r| (r.node.id.to_hex(), r.to_value().unwrap()["node"].clone()))
        .collect()
}

/// `value` with every string leaf that contains `literal` replaced by the
/// marker, and without its `store` members (a copied store reports its
/// own path).
fn mapped(value: &Value, literal: &str) -> Value {
    match value {
        Value::String(s) if s.contains(literal) => json!(MARKER),
        Value::Array(items) => items.iter().map(|v| mapped(v, literal)).collect(),
        Value::Object(map) => map
            .iter()
            .filter(|(k, _)| k.as_str() != "store")
            .map(|(k, v)| (k.clone(), mapped(v, literal)))
            .collect::<serde_json::Map<_, _>>()
            .into(),
        other => other.clone(),
    }
}

/// A redaction of `literal` must be refused: nothing changes, the output
/// holds neither the literal nor any of `containing`, and it names each of
/// `marks`.
fn assert_refused(dir: &Path, literal: &str, containing: &[&str], marks: &[&str]) -> String {
    let before = tree(dir);
    let arg = format!("--redact-value={literal}");
    let (ok, v, out) = call(dir, "lead", &["compress", &arg]);
    assert!(!ok, "a redaction of {literal:?} was not refused: {v}");
    assert_eq!(v["error"]["code"], "invalid_args", "{out}");
    assert_eq!(tree(dir), before, "a refused redaction changed a file");
    assert!(!out.contains(literal), "{out}");
    for s in containing {
        assert!(!out.contains(s), "the output shows {s:?}: {out}");
    }
    for m in marks {
        assert!(out.contains(m), "no {m:?} in: {out}");
    }
    out
}

/// A redaction of `literal` must succeed and leave no copy in the store.
fn redact(dir: &Path, literal: &str) -> Value {
    assert!(in_store(dir, literal), "{literal:?} is not in the store");
    let arg = format!("--redact-value={literal}");
    let v = ok(dir, &["compress", &arg]);
    assert!(!in_store(dir, literal), "{literal:?} is still in the store");
    v
}

/// An issue-app store with the tutorial's review processes mounted as
/// `rv` in namespace `reviews`.
fn plan() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    let p = dir.path();
    fs::write(p.join("rounds.edn"), ROUNDS).unwrap();
    ok(p, &["init", "--app", "issue"]);
    ok(p, &["graph", "mount", "file:rounds.edn", "--as", "rv"]);
    fs::remove_file(p.join("rounds.edn")).unwrap();
    dir
}

fn run(dir: &Path, ns: &str, args: &[&str]) -> Value {
    ok(dir, &[&["--namespace", ns, "run"][..], args].concat())
}

/// A guarded epic sealed with `hook` under `plan`, and the round run
/// invoked for it with `params`: (epic, run, the review occurrence).
fn guarded(dir: &Path, hook: &str, plan: &str, params: &str) -> (String, String, String) {
    let epic = id_of(&ok(dir, &["create", "Guarded epic", "--kind", "epic"]));
    ok(dir, &["node", "guard", "enable", &epic]);
    ok(
        dir,
        &[
            "node", "guard", "seal", &epic, "--hook", hook, "--plan", plan,
        ],
    );
    let invoked = run(
        dir,
        "reviews",
        &[
            "invoke",
            "rv#round",
            "--owner",
            &epic,
            "--owner-namespace",
            "local",
            "--hook",
            hook,
            "--plan",
            plan,
            "--params",
            params,
        ],
    );
    let run_id = text(&invoked["run"]);
    let ready = run(dir, "reviews", &["ready", &run_id]);
    let occurrence = text(&ready["actionable"][0]["occurrence"]);
    (epic, run_id, occurrence)
}

/// What the read commands of a plan answer.
fn answers(dir: &Path, epic: &str, hook: &str, run_id: &str) -> Vec<Value> {
    vec![
        ok(dir, &["graph", "mounts"]),
        ok(dir, &["node", "guard", "show", epic]),
        run(
            dir,
            "reviews",
            &["rounds", epic, "--owner-namespace", "local", "--hook", hook],
        ),
        run(
            dir,
            "reviews",
            &["invocations", epic, "--owner-namespace", "local"],
        ),
        run(dir, "reviews", &["show", run_id]),
    ]
}

// (a), (d), (e), (j): a mounted definition with a run in progress.
#[test]
fn a_mounted_definition_and_its_running_run_survive_a_redaction() {
    let dir = plan();
    let p = dir.path();
    let params = json!({"note": format!("see {SECRET}"), "depth": 3}).to_string();
    let (epic, run_id, occurrence) = guarded(p, "zqhook8823", "zqplan4417", &params);
    run(p, "reviews", &["claim", &occurrence]);
    ok(p, &["comment", &epic, &format!("a remark with {SECRET}")]);

    // (a) Inside the definition: an element prop and a flow's alias.
    assert_refused(
        p,
        "the revis",
        &["Review the revision"],
        &["props.title", DIGEST_MARK],
    );
    assert_refused(
        p,
        "round/f1",
        &["rv#round/f1"],
        &["props.pim-alias", DIGEST_MARK],
    );
    // (d) A stored digest, and the plan, hook and owner of the invocation.
    let binding = run(
        p,
        "reviews",
        &["invocations", &epic, "--owner-namespace", "local"],
    )["invocations"][0]["binding"]
        .clone();
    for field in ["params_sha256", "key_sha256"] {
        let digest = text(&binding[field]);
        assert_refused(
            p,
            &digest[8..40],
            &[&digest],
            &[&format!("props.invocation.{field} {READ_MARK}")],
        );
    }
    let definition = text(&binding["definition"]["definition_sha256"]);
    assert_refused(
        p,
        &definition[8..40],
        &[&definition],
        &[
            &format!("props.definition_sha256 {READ_MARK}"),
            &format!("props.invocation.definition.definition_sha256 {READ_MARK}"),
        ],
    );
    assert_refused(
        p,
        "zqplan44",
        &["zqplan4417"],
        &[
            &format!("props.invocation.plan {READ_MARK}"),
            &format!("props.hook_seals[0].plan {READ_MARK}"),
        ],
    );
    assert_refused(
        p,
        "zqhook88",
        &["zqhook8823"],
        &[
            &format!("props.invocation.hook {READ_MARK}"),
            &format!("props.hook_seals[0].hooks[0] {READ_MARK}"),
        ],
    );
    assert_refused(
        p,
        &epic[10..40],
        &[&epic],
        &[&format!("props.invocation.owner {READ_MARK}")],
    );

    // A literal elsewhere: the comment and the invocation's params (j).
    let before = answers(p, &epic, "zqhook8823", &run_id);
    let v = redact(p, SECRET);
    assert_eq!(v["matched"], json!([2]), "{v}");
    let fields: Vec<String> = v["positions"]
        .as_array()
        .unwrap()
        .iter()
        .map(|x| text(&x["field"]))
        .collect();
    assert_eq!(fields, ["comments[0]", "props.invocation.params.note"]);
    let after = answers(p, &epic, "zqhook8823", &run_id);
    for (b, a) in before.iter().zip(&after) {
        assert_eq!(&mapped(b, SECRET), &mapped(a, MARKER));
    }
    let binding = &after[3]["invocations"][0]["binding"];
    assert_eq!(binding["params"], json!({"note": MARKER, "depth": 3}));
    // The digest of the removed params stays as it was.
    assert_eq!(
        binding["params_sha256"],
        before[3]["invocations"][0]["binding"]["params_sha256"]
    );

    // The same request is still the same invocation of the same run.
    let again = run(
        p,
        "reviews",
        &[
            "invoke",
            "rv#round",
            "--owner",
            &epic,
            "--owner-namespace",
            "local",
            "--hook",
            "zqhook8823",
            "--plan",
            "zqplan4417",
            "--params",
            &params,
        ],
    );
    assert_eq!(again["run"], json!(run_id), "{again}");

    // The run advances through its next step on its pinned definition.
    let done = run(
        p,
        "reviews",
        &[
            "complete",
            &occurrence,
            "--outputs",
            r#"{"verdict":"accept"}"#,
        ],
    );
    assert_eq!(done["completed"], true, "{done}");
    assert_eq!(done["outcome"]["outcome"], "succeeded", "{done}");
    // (e) The sealed guard reports its seal and closes its owner.
    let guard = ok(p, &["node", "guard", "show", &epic]);
    assert_eq!(guard["sealed"], true, "{guard}");
    assert_eq!(guard["hooks_sealed"], json!(["zqhook8823"]));
    assert_eq!(guard["closable"], true, "{guard}");
    let closed = ok(p, &["close", &epic]);
    assert_eq!(closed["node"]["effective_status"], "closed");
}

// (a): a repeat series keeps its rounds and continues after a redaction.
#[test]
fn a_repeat_series_continues_after_a_redaction() {
    let dir = plan();
    let p = dir.path();
    let epic = id_of(&ok(p, &["create", "Reviewed epic", "--kind", "epic"]));
    let repeat = |subject: &str, params: &str| {
        run(
            p,
            "reviews",
            &[
                "repeat",
                "rv#round",
                "--owner",
                &epic,
                "--owner-namespace",
                "local",
                "--hook",
                "review",
                "--plan",
                "p",
                "--subject",
                subject,
                "--max-rounds",
                "3",
                "--params",
                params,
            ],
        )
    };
    let rounds = || {
        run(
            p,
            "reviews",
            &[
                "rounds",
                &epic,
                "--owner-namespace",
                "local",
                "--hook",
                "review",
                "--plan",
                "p",
            ],
        )
    };
    let params = json!({"brief": format!("review with {SECRET}")}).to_string();
    let first = repeat("zqrev-4471-a", &params);
    let round = text(&first["current"]);
    let occurrence = text(&run(p, "reviews", &["ready", &round])["actionable"][0]["occurrence"]);
    let claim = [
        "--namespace",
        "reviews",
        "run",
        "claim",
        &occurrence,
        "--by",
        "rita",
    ];
    assert!(call(p, "rita", &claim).0);
    let outputs = json!({"verdict": "revise", "comment": format!("{SECRET} must go")}).to_string();
    run(
        p,
        "reviews",
        &["complete", &occurrence, "--outputs", &outputs],
    );

    // The subject under review is compared with the next request.
    assert_refused(
        p,
        "zqrev-4471",
        &["zqrev-4471-a"],
        &[&format!("props.invocation.round.subject {READ_MARK}")],
    );
    assert_refused(
        p,
        "revise",
        &[],
        &[
            &format!("props.outputs.verdict {READ_MARK}"),
            &format!("props.outputs.verdict.value {READ_MARK}"),
        ],
    );

    let before = rounds();
    let v = redact(p, SECRET);
    assert_eq!(v["matched"], json!([2]), "{v}");
    assert_eq!(rounds(), before);
    assert_eq!(before["rounds"][0]["verdict"], "revise");
    // A new subject starts round 2; the bound and the series are intact.
    let next = repeat("zqrev-4471-b", "{}");
    assert_eq!(next["action"], "continue", "{next}");
    assert_eq!(next["max_rounds"], 3);
    let list = next["rounds"].as_array().unwrap();
    assert_eq!(list.len(), 2, "{next}");
    assert_eq!(list[0]["decision"]["decision"], "continue");
    assert_eq!(list[1]["iteration"], 2);
    assert_ne!(next["current"], json!(round));
}

/// A process written with generic verbs in the bound namespace `reviews`
/// (no mount, no alias on its elements): (process, task element).
fn generic_process(dir: &Path, alias: &str, title: &str) -> (String, String) {
    let node = |kind: &str, props: &[&str], labels: &[&str]| {
        let mut a = vec!["--namespace", "reviews", "node", "create", "--kind", kind];
        for p in props {
            a.extend(["--prop-str", p]);
        }
        for l in labels {
            a.extend(["--label", l]);
        }
        id_of(&ok(dir, &a))
    };
    let label = format!("pim-alias:{alias}");
    let process = node("process", &["title=A generic process"], &[&label]);
    let start = node("start-event", &[], &[]);
    let title = format!("title={title}");
    let task = id_of(&ok(
        dir,
        &[
            "--namespace",
            "reviews",
            "node",
            "create",
            "--kind",
            "task",
            "--prop",
            r#"executor={"kind":"agent"}"#,
            "--prop-str",
            &title,
        ],
    ));
    let end = node("end-event", &[], &[]);
    let edge = |from: &str, to: &str, ty: &str| {
        ok(
            dir,
            &[
                "--namespace",
                "reviews",
                "edge",
                "add",
                from,
                to,
                "--type",
                ty,
            ],
        );
    };
    for x in [&start, &task, &end] {
        edge(x, &process, "element-of");
    }
    edge(&start, &task, "sequence-flow");
    edge(&task, &end, "sequence-flow");
    (process, task)
}

// (b): a process created without a mount.
#[test]
fn an_unmounted_definition_is_covered_like_a_mounted_one() {
    let dir = plan();
    let p = dir.path();
    let (process, task) = generic_process(p, "plain", "Do the zqgeneric-4471 step");
    // Not pinned by any run yet: the definition is refused all the same.
    let out = assert_refused(
        p,
        "zqgeneric-44",
        &["zqgeneric-4471"],
        &["props.title", DIGEST_MARK],
    );
    assert!(out.contains(&format!("node {task} props.title")), "{out}");
    let started = run(p, "reviews", &["start", "plain"]);
    let run_id = text(&started["run"]);
    let occurrence = text(&started["actionable"][0]["occurrence"]);
    assert_refused(
        p,
        "zqgeneric-44",
        &["zqgeneric-4471"],
        &["props.title", DIGEST_MARK],
    );

    // The process node's own title is not read by the digest.
    assert_eq!(redact(p, "A generic proc")["matched"], json!([1]));
    ok(p, &["create", &format!("a task about {SECRET}")]);
    let before = run(p, "reviews", &["show", &run_id]);
    redact(p, SECRET);
    assert_eq!(run(p, "reviews", &["show", &run_id]), before);
    assert_eq!(before["process"], json!(process));
    run(p, "reviews", &["claim", &occurrence]);
    let done = run(
        p,
        "reviews",
        &["complete", &occurrence, "--result", "\"ok\""],
    );
    assert_eq!(done["completed"], true, "{done}");
    assert_eq!(done["outcome"]["outcome"], "succeeded", "{done}");
}

// (c): a literal in an attempt's outputs, and a routed output.
#[test]
fn redacted_outputs_keep_their_digest_and_their_answers() {
    let dir = plan();
    let p = dir.path();
    let (_, run_id, occurrence) = guarded(p, "review", "p", "{}");
    let attempt = text(&run(p, "reviews", &["claim", &occurrence])["attempt"]);
    let outputs = json!({
        "verdict": "accept",
        "note": format!("found {SECRET} in it"),
        "list": [1, {"deep": SECRET}],
        "route": "zqroute-6612",
    })
    .to_string();
    let result = json!({"log": format!("{SECRET} again")}).to_string();
    let done = run(
        p,
        "reviews",
        &[
            "complete",
            &occurrence,
            "--outputs",
            &outputs,
            "--result",
            &result,
        ],
    );
    let digest = text(&done["ack"]["result_sha256"]);

    // An output a gateway routes on, and the verdict a series compares.
    assert_refused(
        p,
        "zqroute-66",
        &["zqroute-6612"],
        &[&format!("props.outputs.route {READ_MARK}")],
    );
    assert_refused(
        p,
        "accept",
        &[],
        &[&format!("props.outputs.verdict {READ_MARK}")],
    );

    let plain = copy_dir(p);
    let v = redact(p, SECRET);
    assert_eq!(v["matched"], json!([3]), "{v}");
    let stored = nodes(p)[&attempt]["props"].clone();
    assert_eq!(stored["outputs"]["note"], MARKER);
    assert_eq!(stored["outputs"]["list"], json!([1, {"deep": MARKER}]));
    assert_eq!(stored["outputs"]["verdict"], "accept");
    assert_eq!(stored["outputs"]["route"], "zqroute-6612");
    assert_eq!(stored["result"], json!({"log": MARKER}));
    // The digest of the submitted result is a commitment to what was removed.
    assert_eq!(stored["result_sha256"], json!(digest));

    // The same and another submission for that attempt, on both stores.
    let other = json!({"verdict": "revise"}).to_string();
    for (what, outs) in [("identical", &outputs), ("different", &other)] {
        let args = [
            "--namespace",
            "reviews",
            "run",
            "complete",
            &occurrence,
            "--attempt",
            &attempt,
            "--outputs",
            outs,
            "--result",
            &result,
        ];
        let (ok_a, a, _) = call(p, "lead", &args);
        let (ok_b, b, _) = call(plain.path(), "lead", &args);
        assert_eq!(ok_a, ok_b, "{what}: {a} / {b}");
        assert_eq!(ok_a, what == "identical", "{what}: {a}");
        assert_eq!(mapped(&a, SECRET), mapped(&b, SECRET), "{what}");
        if what == "identical" {
            assert_eq!(a["data"]["replayed"], true, "{a}");
            assert_eq!(a["data"]["ack"]["result_sha256"], json!(digest));
        } else {
            assert!(
                text(&a["error"]["message"]).contains("result_conflict"),
                "{a}"
            );
        }
    }
    let show = run(p, "reviews", &["show", &run_id]);
    assert_eq!(
        mapped(&run(plain.path(), "reviews", &["show", &run_id]), SECRET),
        show
    );
}

// (g): a completed run that pins a definition revised afterwards.
#[test]
fn a_completed_run_on_a_revised_definition_does_not_block_a_redaction() {
    let dir = plan();
    let p = dir.path();
    let (_, task) = generic_process(p, "plain", "Do the first step");
    let started = run(p, "reviews", &["start", "plain"]);
    let run_id = text(&started["run"]);
    let occurrence = text(&started["actionable"][0]["occurrence"]);
    run(p, "reviews", &["claim", &occurrence]);
    let outputs = json!({"note": format!("kept {SECRET}")}).to_string();
    run(
        p,
        "reviews",
        &["complete", &occurrence, "--outputs", &outputs],
    );
    // The revision: the run is complete, so the definition may change.
    ok(
        p,
        &[
            "--namespace",
            "reviews",
            "node",
            "update",
            &task,
            "--set-str",
            "title=Do the zqrevised-3381 step",
        ],
    );
    let before = run(p, "reviews", &["show", &run_id]);
    assert_eq!(before["definition_current"], false, "{before}");
    assert_eq!(before["status"], "completed");

    // The current definition is still covered by its digest.
    assert_refused(
        p,
        "zqrevised-33",
        &["zqrevised-3381"],
        &["props.title", DIGEST_MARK],
    );
    // What only the run's own snapshot of the old definition holds is not.
    assert_eq!(redact(p, "the first st")["matched"], json!([1]));
    let v = redact(p, SECRET);
    assert_eq!(v["matched"], json!([1]), "{v}");
    let after = run(p, "reviews", &["show", &run_id]);
    assert_eq!(after, mapped(&before, SECRET));
    assert_eq!(after["definition_current"], false);
    // A new run of the revised definition starts and completes.
    let started = run(p, "reviews", &["start", "plain"]);
    let occurrence = text(&started["actionable"][0]["occurrence"]);
    run(p, "reviews", &["claim", &occurrence]);
    let done = run(p, "reviews", &["complete", &occurrence]);
    assert_eq!(done["completed"], true, "{done}");
}

// (h): a hex secret in a user prop, and a leaf that is an id of the store.
#[test]
fn a_hex_secret_is_replaced_and_a_stored_id_is_not() {
    let dir = tempfile::tempdir().unwrap();
    let p = dir.path();
    ok(p, &["init", "--app", "issue"]);
    let a = id_of(&ok(p, &["create", "one"]));
    let b = id_of(&ok(p, &["create", "two"]));
    let hex = "9f3c5a1e77b2d4c8e6a0f1b3d5c7e9a1b2c3d4e5f60718293a4b5c6d7e8f9a0b";
    assert_eq!(hex.len(), 64);
    ok(
        p,
        &[
            "node",
            "update",
            &a,
            "--set-str",
            &format!("api_key={hex}"),
            "--set-str",
            &format!("see_also={b}"),
        ],
    );
    // The whole secret, and a part of it.
    let half = copy_dir(p);
    assert_eq!(redact(half.path(), &hex[10..50])["matched"], json!([1]));
    let v = redact(p, hex);
    assert_eq!(v["matched"], json!([1]), "{v}");
    assert_eq!(v["positions"][0]["field"], "props.api_key");
    let props = ok(p, &["node", "show", &a])["node"]["props"].clone();
    assert_eq!(props["api_key"], MARKER);
    assert_eq!(props["see_also"], json!(b));

    let out = assert_refused(p, &b[6..58], &[&b], &[ID_MARK]);
    assert!(
        out.contains(&format!("node {a} props.see_also {ID_MARK}")),
        "{out}"
    );
}

// (i): numbers PIM reads back.
#[test]
fn a_declared_number_output_is_refused_and_other_numbers_are_replaced() {
    let dir = tempfile::tempdir().unwrap();
    let p = dir.path();
    fs::write(p.join("counted.edn"), COUNTED).unwrap();
    ok(p, &["init", "--app", "issue"]);
    ok(p, &["graph", "mount", "file:counted.edn", "--as", "ct"]);
    fs::remove_file(p.join("counted.edn")).unwrap();
    let started = run(p, "counts", &["start", "ct#tally"]);
    let run_id = text(&started["run"]);
    let count = text(&started["actionable"][0]["occurrence"]);
    let attempt = text(&run(p, "counts", &["claim", &count])["attempt"]);
    let outputs = json!({
        "total": 482_913_577_201_643_u64,
        "ratio": 7_719_355_120_043.5_f64,
        "note": format!("a note with {SECRET}"),
        "extra": 661_204_773_915_228_u64,
        "inner": {"total": 915_377_204_661_882_u64},
    })
    .to_string();
    run(p, "counts", &["complete", &count, "--outputs", &outputs]);
    let user = id_of(&ok(p, &["create", "a task with a number"]));
    ok(
        p,
        &["node", "update", &user, "--set", "pin=339471205586127"],
    );

    // The declared integer and number outputs.
    assert_refused(
        p,
        "482913577201643",
        &[],
        &[&format!("node {attempt} props.outputs.total {NUMBER_MARK}")],
    );
    assert_refused(
        p,
        "7719355120043.5",
        &[],
        &[&format!("node {attempt} props.outputs.ratio {NUMBER_MARK}")],
    );
    // A number in a user prop, an undeclared output and a number inside
    // a declared output's value are replaced.
    for (digits, field) in [
        ("339471205586127", "props.pin"),
        ("661204773915228", "props.outputs.extra"),
        ("915377204661882", "props.outputs.inner.total"),
    ] {
        let v = redact(p, digits);
        assert_eq!(v["positions"][0]["field"], field, "{v}");
    }
    assert_eq!(
        ok(p, &["node", "show", &user])["node"]["props"]["pin"],
        MARKER
    );
    let v = redact(p, SECRET);
    assert_eq!(v["positions"][0]["field"], "props.outputs.note", "{v}");
    let stored = nodes(p)[&attempt]["props"]["outputs"].clone();
    assert_eq!(stored["total"], json!(482_913_577_201_643_u64));
    assert_eq!(stored["note"], MARKER);
    assert_eq!(stored["extra"], MARKER);

    // The run reads its outputs and reaches its success end.
    let ready = run(p, "counts", &["ready", &run_id]);
    let confirm = text(&ready["actionable"][0]["occurrence"]);
    run(p, "counts", &["claim", &confirm]);
    let done = run(p, "counts", &["complete", &confirm]);
    assert_eq!(done["completed"], true, "{done}");
    assert_eq!(done["outcome"]["outcome"], "succeeded", "{done}");
    let outs = &done["outcome"]["outputs"];
    assert_eq!(outs["total"]["value"], json!(482_913_577_201_643_u64));
    assert_eq!(outs["note"]["value"], MARKER);

    // In the completed run's own output references the same rules hold.
    assert_refused(
        p,
        "482913577201643",
        &[],
        &[&format!(
            "node {run_id} props.outputs.total.value {NUMBER_MARK}"
        )],
    );
}

/// Seed a gate through the library (the CLI has no verb for it).
fn seed_gate(dir: &Path, spec: &GateSpec) -> String {
    let mut store = pim_app::edn::open(
        &dir.join("notes.edn"),
        ReplicaId::new("local"),
        pim_app::OpenMode::Existing,
        std::time::Duration::from_secs(10),
        false,
    )
    .unwrap();
    let props = Props::from([("title".to_string(), json!("sign-off"))]);
    let m = gate::create_gate(spec, props).unwrap();
    let id = pim_core::CommandStore::apply(&mut store, &Namespace::new("local"), vec![m])
        .unwrap()
        .created[0];
    id.to_hex()
}

// (k): a gate with a command condition.
#[test]
fn a_gate_keeps_its_command_and_gives_up_its_captured_output() {
    let dir = tempfile::tempdir().unwrap();
    let p = dir.path();
    ok(p, &["init", "--app", "issue"]);
    // The command prints a text its own source does not contain.
    let command = "printf 'zq%s-9931 leaked' detail >&2; exit 3";
    let spec = GateSpec::new(
        Composition::Any,
        vec![
            Condition::command("zqbuild-cond", command),
            Condition::approver("zqapprover-alice"),
        ],
    );
    let gate = seed_gate(p, &spec);
    let first = ok(p, &["resolve", &gate, "--run", "--by", "ci"]);
    assert_eq!(first["recorded"][0]["exit_code"], 3, "{first}");
    assert!(in_store(p, "zqdetail-9931"), "the output was not captured");

    // The command text, a condition name, an approver and the result's
    // outcome, actor and exit code.
    assert_refused(
        p,
        "leaked' detail",
        &[command],
        &[&format!(
            "props.gate.conditions[zqbuild-cond].command {READ_MARK}"
        )],
    );
    assert_refused(
        p,
        "zqbuild",
        &["zqbuild-cond"],
        &[&format!(
            "props.gate.conditions[{}].id {READ_MARK}",
            "<withheld>"
        )],
    );
    assert_refused(
        p,
        "zqapprover",
        &["zqapprover-alice"],
        &["props.gate.conditions[", READ_MARK],
    );
    assert_refused(p, "fail", &[], &[&format!(".outcome {READ_MARK}")]);
    assert_refused(
        p,
        "3",
        &[],
        &[&format!(
            "props.gate_result:zqbuild-cond.exit_code {NUMBER_MARK}"
        )],
    );

    // The captured output is a value.
    let before = ok(p, &["gate", &gate]);
    let v = redact(p, "zqdetail-9931");
    assert_eq!(v["matched"], json!([1]), "{v}");
    assert_eq!(
        v["positions"][0]["field"],
        "props.gate_result:zqbuild-cond.detail"
    );
    let after = ok(p, &["gate", &gate]);
    assert_eq!(after, mapped(&before, "zqdetail-9931"));
    let node = nodes(p)[&gate].clone();
    assert_eq!(node["props"]["gate"]["conditions"][0]["command"], command);
    assert_eq!(node["props"]["gate_result:zqbuild-cond"]["detail"], MARKER);
    assert_eq!(node["props"]["gate_result:zqbuild-cond"]["exit_code"], 3);

    // Resolving runs the same command as before.
    let again = ok(p, &["resolve", &gate, "--run", "--by", "ci"]);
    assert_eq!(again["recorded"], first["recorded"], "{again}");
    assert!(in_store(p, "zqdetail-9931"));
}

// (l): the assignee and the alias of a mounted edge.
#[test]
fn an_assignee_and_a_mounted_edge_alias_are_refused() {
    let dir = plan();
    let p = dir.path();
    let task = id_of(&ok(p, &["create", "claimed work"]));
    ok(p, &["claim", &task]);
    ok(
        p,
        &[
            "node",
            "update",
            &task,
            "--set-str",
            "assignee=zqworker-5530",
        ],
    );
    let out = assert_refused(
        p,
        "zqworker",
        &["zqworker-5530"],
        &[&format!("node {task} props.assignee {READ_MARK}")],
    );
    assert!(!out.contains(DIGEST_MARK), "{out}");
    // A membership edge is not part of the digest; its alias is read back.
    assert_refused(
        p,
        "begin#element-of",
        &["rv#round/begin#element-of"],
        &[&format!("props.pim-alias {READ_MARK}")],
    );
    // A flow's alias is.
    assert_refused(
        p,
        "article/f2",
        &["rv#article/f2"],
        &[&format!("props.pim-alias {DIGEST_MARK}")],
    );
    // The lifecycle status is read back on every node.
    assert_refused(
        p,
        "in_progress",
        &[],
        &[&format!("node {task} props.status {READ_MARK}")],
    );
}
