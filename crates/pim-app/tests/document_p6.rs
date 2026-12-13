//! Plan edn-native-pim P6 (pim-pan.7): bounded process execution under the
//! shipped `process` app (decisions-P6.md, Decision 1 = yes, Decision 2 =
//! A). Covers the F-04 run traces T1–T6 of fixture-matrix.md, N-36..N-38
//! through `instantiate`, activation versus dependency readiness, gateway
//! routing edge cases, and concurrent completion of one attempt (document
//! files and frozen LadybugDB stores). CLI parity is in
//! `crates/pim-cli/tests/doc_cli.rs` and `scripts/doc-parity.sh`.

// Helpers and imports used only by the tests that need a LadybugDB store.
#![cfg_attr(not(feature = "ladybug"), allow(unused_imports, dead_code))]

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Barrier};

use pim_app::document::file::{self, FileOptions};
use pim_app::document::frozen::{self, FrozenOptions};
use pim_app::document::surface;
use pim_app::document::{
    AppCatalog, Code, CompleteRequest, DocumentError, Instance, InstantiateOptions, ResumeOptions,
    export_instance, instantiate, instantiate_into, resume,
};
use pim_core::{Iota, Journal, Namespace};
use serde_json::{Value, json};

const ACTOR: &str = "planner";
const REPLICA: &str = "r-test";
const NS: &str = "research-process";
const INSTANCE_ID: &str = "6f1c2b9e-0000-4000-8000-0000000000f4";
const F04: &str = "valid/research-process.edn";

fn fixture(rel: &str) -> Vec<u8> {
    let p = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../pim-document/tests/fixtures")
        .join(rel);
    std::fs::read(&p).unwrap_or_else(|e| panic!("{}: {e}", p.display()))
}

/// The shipped catalog (compiled from the bundled apps/*.app.edn).
fn catalog() -> AppCatalog {
    AppCatalog::embedded()
}

fn opts() -> InstantiateOptions {
    InstantiateOptions::new(ACTOR)
        .with_replica(REPLICA)
        .with_instance_id(INSTANCE_ID)
        .with_source("research-process.edn")
}

fn load() -> Instance {
    instantiate(&fixture(F04), &catalog(), &opts()).unwrap_or_else(|e| panic!("{e}"))
}

fn el(e: &str) -> String {
    format!("research/{e}")
}

/// Occurrence target `RUN:research/<e>`.
fn occ(run: &str, e: &str) -> String {
    format!("{run}:research/{e}")
}

fn actionable(v: &Value) -> Vec<String> {
    v["actionable"]
        .as_array()
        .unwrap()
        .iter()
        .map(|a| a["element"].as_str().unwrap().to_string())
        .collect()
}

fn ready(i: &mut Instance, run: &str) -> Vec<String> {
    actionable(&i.run_ready(run).unwrap())
}

fn start(i: &mut Instance) -> String {
    let v = i.run_start("research", None).unwrap();
    v["run"].as_str().unwrap().to_string()
}

fn outputs(v: Value) -> CompleteRequest {
    CompleteRequest {
        outputs: Some(v),
        ..CompleteRequest::default()
    }
}

/// Claim and complete one occurrence; returns the completion payload.
fn step(i: &mut Instance, run: &str, e: &str, req: CompleteRequest) -> Value {
    i.run_claim(&occ(run, e), None)
        .unwrap_or_else(|x| panic!("claim {e}: {x}"));
    i.run_complete(&occ(run, e), &req, None)
        .unwrap_or_else(|x| panic!("complete {e}: {x}"))
}

/// element -> (status, selection, attempt count)
fn states(i: &mut Instance, run: &str) -> Vec<(String, String, Option<String>, usize)> {
    let v = i.run_show(run).unwrap();
    v["occurrences"]
        .as_array()
        .unwrap()
        .iter()
        .map(|o| {
            (
                o["element"].as_str().unwrap().to_string(),
                o["status"].as_str().unwrap().to_string(),
                o["selection"].as_str().map(str::to_string),
                o["attempts"].as_array().unwrap().len(),
            )
        })
        .collect()
}

fn status_of(i: &mut Instance, run: &str, e: &str) -> String {
    let v = i.run_show(run).unwrap();
    v["occurrences"]
        .as_array()
        .unwrap()
        .iter()
        .find(|o| o["element"] == el(e))
        .unwrap()["status"]
        .as_str()
        .unwrap()
        .to_string()
}

fn occurrence(v: &Value, e: &str) -> Value {
    v["occurrences"]
        .as_array()
        .unwrap()
        .iter()
        .find(|o| o["element"] == el(e))
        .unwrap()
        .clone()
}

fn strs(v: &[&str]) -> Vec<String> {
    v.iter().map(|s| s.to_string()).collect()
}

fn all_iotas(i: &Instance) -> Vec<Iota> {
    let j = i.store().journal();
    let mut out = Vec::new();
    for ns in j.namespaces().unwrap() {
        out.extend(j.replay(&ns).unwrap());
    }
    out
}

/// Walk T1/T2 up to (and including) the critique, with `route`.
fn to_gateway(i: &mut Instance, run: &str, route: Option<&str>) -> Vec<Vec<String>> {
    let mut seen = vec![ready(i, run)];
    for e in ["retrieve", "assess", "synthesize"] {
        step(i, run, e, outputs(json!({"artifact": e})));
        seen.push(ready(i, run));
    }
    let req = match route {
        Some(r) => outputs(json!({"route": r})),
        None => outputs(json!({"note": "no route"})),
    };
    step(i, run, "critique", req);
    seen.push(ready(i, run));
    seen
}

// ------------------------------------------------------------------- T1

#[test]
fn t1_accept_skips_refine() {
    let mut i = load();
    let run = start(&mut i);
    let mut seen = to_gateway(&mut i, &run, Some("accept"));
    let g = step(&mut i, &run, "sufficient", CompleteRequest::default());
    assert_eq!(g["selection"], "accept");
    assert_eq!(status_of(&mut i, &run, "refine"), "skipped");
    seen.push(ready(&mut i, &run));
    let done = step(&mut i, &run, "package", outputs(json!({"report": "r.md"})));
    seen.push(ready(&mut i, &run));
    let want: Vec<Vec<String>> = [
        vec!["retrieve"],
        vec!["assess"],
        vec!["synthesize"],
        vec!["critique"],
        vec!["sufficient"],
        vec!["package"],
        vec![],
    ]
    .iter()
    .map(|s| s.iter().map(|e| el(e)).collect())
    .collect();
    assert_eq!(seen, want);
    assert_eq!(done["run_status"], "completed");
    assert_eq!(done["completed"], true);
    let st = states(&mut i, &run);
    for (e, s, sel, n) in &st {
        match e.as_str() {
            "research/refine" => assert_eq!((s.as_str(), *n), ("skipped", 0)),
            "research/start" | "research/end" => assert_eq!((s.as_str(), *n), ("succeeded", 0)),
            "research/sufficient" => {
                assert_eq!(
                    (s.as_str(), sel.as_deref(), *n),
                    ("succeeded", Some("accept"), 1)
                )
            }
            _ => assert_eq!((s.as_str(), *n), ("succeeded", 1), "{e}"),
        }
    }
    assert_eq!(st.len(), 9, "one occurrence per element (9 elements)");
    let v = i.run_show(&run).unwrap();
    assert_eq!(v["status"], "completed");
    // The package attempt recorded the reported outputs verbatim.
    assert_eq!(
        occurrence(&v, "package")["attempts"][0]["outputs"],
        json!({"report": "r.md"})
    );
    // A completed run refuses new claims.
    let e = i.run_claim(&occ(&run, "refine"), None).unwrap_err();
    assert_eq!(e.code(), "conflict");
}

// ------------------------------------------------------------------- T2

#[test]
fn t2_refine_route() {
    let mut i = load();
    let run = start(&mut i);
    to_gateway(&mut i, &run, Some("refine"));
    let g = step(&mut i, &run, "sufficient", CompleteRequest::default());
    assert_eq!(g["selection"], "refine");
    assert_eq!(ready(&mut i, &run), [el("refine")]);
    // `package` waits: f6 is inactive (unselected), f8 is pending.
    let v = i.run_show(&run).unwrap();
    assert_eq!(occurrence(&v, "package")["activation"], "waiting");
    assert_eq!(occurrence(&v, "package")["status"], "pending");
    step(&mut i, &run, "refine", outputs(json!({"draft": "v2"})));
    assert_eq!(ready(&mut i, &run), [el("package")]);
    let done = step(&mut i, &run, "package", CompleteRequest::default());
    assert_eq!(done["run_status"], "completed");
    let st = states(&mut i, &run);
    assert!(st.iter().all(|(_, s, _, _)| s == "succeeded"), "{st:?}");
}

// ------------------------------------------------------------------- T3

#[test]
fn t3_default_route_when_critique_gives_none() {
    let mut i = load();
    let run = start(&mut i);
    to_gateway(&mut i, &run, None);
    let g = step(&mut i, &run, "sufficient", CompleteRequest::default());
    assert_eq!(g["selection"], "refine", "the gateway's :default");
    let v = i.run_show(&run).unwrap();
    let gw = occurrence(&v, "sufficient");
    assert_eq!(gw["selection"], "refine");
    assert_eq!(
        gw["attempts"][0]["outputs"],
        json!({"route": null, "candidates": []}),
        "no route proposed"
    );
    // Then exactly as T2.
    assert_eq!(ready(&mut i, &run), [el("refine")]);
    step(&mut i, &run, "refine", CompleteRequest::default());
    assert_eq!(ready(&mut i, &run), [el("package")]);
    let done = step(&mut i, &run, "package", CompleteRequest::default());
    assert_eq!(done["run_status"], "completed");
}

// ------------------------------------------------------------------- T4

fn ids_of(v: &Value) -> BTreeSet<String> {
    let mut out = BTreeSet::from([v["run"].as_str().unwrap().to_string()]);
    for o in v["occurrences"].as_array().unwrap() {
        out.insert(o["occurrence"].as_str().unwrap().to_string());
        for a in o["attempts"].as_array().unwrap() {
            out.insert(a["attempt"].as_str().unwrap().to_string());
        }
    }
    out
}

#[test]
fn t4_two_runs_are_disjoint() {
    let mut i = load();
    let r1 = start(&mut i);
    let r2 = start(&mut i);
    assert_ne!(r1, r2);
    let r2_before = i.run_show(&r2).unwrap();
    step(&mut i, &r1, "retrieve", CompleteRequest::default());
    // R2 is unaffected by R1's progress.
    assert_eq!(ready(&mut i, &r2), [el("retrieve")]);
    assert_eq!(ready(&mut i, &r1), [el("assess")]);
    assert_eq!(i.run_show(&r2).unwrap(), r2_before);
    // Attempts on both runs: every run, occurrence and attempt id differs.
    step(&mut i, &r2, "retrieve", CompleteRequest::default());
    let (a, b) = (i.run_show(&r1).unwrap(), i.run_show(&r2).unwrap());
    let (ia, ib) = (ids_of(&a), ids_of(&b));
    assert_eq!(ia.len(), 1 + 9 + 1);
    assert_eq!(ib.len(), 1 + 9 + 1);
    assert!(ia.is_disjoint(&ib));
    // Both runs are instances of the same process node.
    assert_eq!(a["process"], b["process"]);
    // A run id given as an occurrence target of the other run is refused.
    let wrong = format!("{r1}:research/nope");
    assert_eq!(i.run_claim(&wrong, None).unwrap_err().code(), "not_found");
}

// ------------------------------------------------------------------- T5

#[test]
fn t5_retry_keeps_failed_attempt_then_blocks() {
    let mut i = load();
    let run = start(&mut i);
    let a1 = i.run_claim(&occ(&run, "retrieve"), None).unwrap();
    assert_eq!(a1["n"], 1);
    let f = i
        .run_fail(
            &occ(&run, "retrieve"),
            Some("checks failed: citations"),
            None,
            None,
        )
        .unwrap();
    assert_eq!(
        (
            f["status"].as_str(),
            f["cycles"].as_u64(),
            f["max_cycles"].as_u64()
        ),
        (Some("pending"), Some(1), Some(2))
    );
    assert_eq!(ready(&mut i, &run), [el("retrieve")], "retryable");
    let a2 = i.run_claim(&occ(&run, "retrieve"), None).unwrap();
    assert_eq!(a2["n"], 2);
    assert_ne!(a1["attempt"], a2["attempt"]);
    i.run_complete(
        &occ(&run, "retrieve"),
        &outputs(json!({"sources": 4})),
        None,
    )
    .unwrap();
    let v = i.run_show(&run).unwrap();
    let r = occurrence(&v, "retrieve");
    assert_eq!(r["status"], "succeeded");
    let at = r["attempts"].as_array().unwrap();
    assert_eq!(at.len(), 2, "one occurrence, two attempts");
    assert_eq!(at[0]["attempt"], a1["attempt"]);
    assert_eq!(at[0]["status"], "failed");
    assert_eq!(at[0]["reason"], "checks failed: citations");
    assert_eq!(at[1]["status"], "succeeded");
    assert_eq!(at[1]["outputs"], json!({"sources": 4}));
    assert_eq!(ready(&mut i, &run), [el("assess")]);

    // Another run: three failures (max_cycles 2) block the occurrence.
    let r2 = start(&mut i);
    for k in 1..=3u64 {
        let c = i.run_claim(&occ(&r2, "retrieve"), None).unwrap();
        assert_eq!(c["n"], k);
        let f = i
            .run_fail(
                &occ(&r2, "retrieve"),
                Some(&format!("fail {k}")),
                None,
                None,
            )
            .unwrap();
        let want = if k < 3 { "pending" } else { "blocked" };
        assert_eq!(f["status"], want, "failure {k}");
    }
    let v = i.run_show(&r2).unwrap();
    let r = occurrence(&v, "retrieve");
    assert_eq!(r["status"], "blocked");
    assert_eq!(r["cycles"], 2);
    let at = r["attempts"].as_array().unwrap();
    assert_eq!(at.len(), 3);
    assert!(at.iter().all(|a| a["status"] == "failed"));
    assert_eq!(at[2]["exhausted"], true);
    assert_eq!(
        at.iter().map(|a| a["reason"].clone()).collect::<Vec<_>>(),
        [json!("fail 1"), json!("fail 2"), json!("fail 3")]
    );
    assert!(ready(&mut i, &r2).is_empty());
    // ADR 0017: an exhausted task ends the run (no error end declared:
    // outcome `exhausted`); nothing downstream stays pending.
    assert_eq!(v["status"], "completed");
    assert_eq!(v["outcome"]["outcome"], "exhausted");
    assert_eq!(v["outcome"]["success"], false);
    assert_eq!(occurrence(&v, "assess")["status"], "skipped");
    let e = i.run_claim(&occ(&r2, "retrieve"), None).unwrap_err();
    assert_eq!(e.code(), "conflict");
    let e = i.run_claim(&occ(&r2, "assess"), None).unwrap_err();
    assert_eq!(e.code(), "conflict");
    // The first run is untouched.
    assert_eq!(ready(&mut i, &run), [el("assess")]);
}

/// A task without `rework` gets Momotron's default budget of one retry.
#[test]
fn default_rework_budget_is_one_retry() {
    let mut i = load();
    let run = start(&mut i);
    step(&mut i, &run, "retrieve", CompleteRequest::default());
    i.run_claim(&occ(&run, "assess"), None).unwrap();
    let f = i.run_fail(&occ(&run, "assess"), None, None, None).unwrap();
    assert_eq!(
        (f["status"].as_str(), f["max_cycles"].as_u64()),
        (Some("pending"), Some(1))
    );
    i.run_claim(&occ(&run, "assess"), None).unwrap();
    let f = i.run_fail(&occ(&run, "assess"), None, None, None).unwrap();
    assert_eq!(f["status"], "blocked");
}

// ------------------------------------------------------------------- T6

fn instance_file(dir: &Path) -> PathBuf {
    let out = dir.join("research.edn");
    file::instantiate_file(
        &fixture(F04),
        &catalog(),
        &opts(),
        &out,
        &FileOptions::default(),
    )
    .unwrap();
    out
}

fn ropts(actor: &str) -> ResumeOptions {
    ResumeOptions::new(actor)
}

fn fstep<T>(path: &Path, f: impl FnOnce(&mut Instance) -> Result<T, DocumentError>) -> T {
    file::with_instance(path, &ropts("worker"), &FileOptions::default(), f)
        .unwrap_or_else(|e| panic!("{e}"))
        .0
}

fn zstep<T>(db: &Path, f: impl FnOnce(&mut Instance) -> Result<T, DocumentError>) -> T {
    frozen::with_frozen(db, &ropts("worker"), &FrozenOptions::default(), f)
        .unwrap_or_else(|e| panic!("{e}"))
        .0
}

fn claim_complete(
    i: &mut Instance,
    run: &str,
    e: &str,
    req: &CompleteRequest,
) -> Result<Value, DocumentError> {
    i.run_claim(&occ(run, e), None)?;
    i.run_complete(&occ(run, e), req, None)
}

#[cfg(feature = "ladybug")]
#[test]
fn t6_resume_mid_run_in_document_mode_and_through_a_frozen_store() {
    let dir = tempfile::tempdir().unwrap();
    let path = instance_file(dir.path());
    // Each step is its own lock / resume / export / atomic replace cycle.
    let run = fstep(&path, |i| i.run_start("research", None))["run"]
        .as_str()
        .unwrap()
        .to_string();
    for e in ["retrieve", "assess", "synthesize"] {
        fstep(&path, |i| {
            claim_complete(i, &run, e, &CompleteRequest::default())
        });
    }
    fstep(&path, |i| {
        claim_complete(i, &run, "critique", &outputs(json!({"route": "accept"})))
    });

    // Close: capture everything, then reopen from the file.
    let mut before = file::open_instance(&path, &ropts("reader")).unwrap();
    let show = before.run_show(&run).unwrap();
    let iotas = all_iotas(&before);
    let frontier = before.frontier();
    assert_eq!(ready(&mut before, &run), [el("sufficient")]);
    drop(before);

    let mut back = file::open_instance(&path, &ropts("other")).unwrap();
    assert_eq!(all_iotas(&back), iotas, "same history, `at` included");
    assert_eq!(back.run_show(&run).unwrap(), show, "same ids and state");
    assert_eq!(back.frontier(), frontier);
    assert_eq!(ready(&mut back, &run), [el("sufficient")]);
    // The export round-trips byte-identically.
    let saved = export_instance(&back).unwrap();
    let mut again = resume(&saved, &ropts("x")).unwrap();
    assert_eq!(again.run_show(&run).unwrap(), show);
    drop(back);

    // Freeze into a (LadybugDB) frozen store, then continue with `--frozen` semantics.
    let db = dir.path().join("research.db");
    frozen::freeze_file(&path, &db, file::DEFAULT_LOCK_TIMEOUT).unwrap();
    let mut fz = frozen::open_frozen(&db, &ropts("reader")).unwrap();
    assert_eq!(all_iotas(&fz), iotas, "verbatim restore");
    assert_eq!(fz.run_show(&run).unwrap(), show);
    assert_eq!(ready(&mut fz, &run), [el("sufficient")]);
    drop(fz);
    let max = iotas.iter().map(|x| x.lamport).max().unwrap();
    let g = zstep(&db, |i| {
        claim_complete(i, &run, "sufficient", &CompleteRequest::default())
    });
    assert_eq!(g["selection"], "accept");
    assert_eq!(actionable(&g), [el("package")]);
    let done = zstep(&db, |i| {
        claim_complete(i, &run, "package", &CompleteRequest::default())
    });
    assert_eq!(done["run_status"], "completed");
    let mut fz = frozen::open_frozen(&db, &ropts("reader")).unwrap();
    let after = all_iotas(&fz);
    assert_eq!(&after[..iotas.len()], &iotas[..], "history kept");
    assert!(after[iotas.len()..].iter().all(|x| x.lamport > max));
    let end = fz.run_show(&run).unwrap();
    assert_eq!(end["status"], "completed");
    assert_eq!(occurrence(&end, "refine")["status"], "skipped");
    // Ids are unchanged across the freeze.
    assert!(ids_of(&show).is_subset(&ids_of(&end)));
    // The frozen store export resumes to the same state.
    let mut back = resume(&frozen::export_frozen(&db).unwrap(), &ropts("y")).unwrap();
    assert_eq!(back.run_show(&run).unwrap(), end);
    // The instance file itself was never changed by the frozen writes.
    let mut file_inst = file::open_instance(&path, &ropts("z")).unwrap();
    assert_eq!(file_inst.run_show(&run).unwrap(), show);
}

// ------------------------------------------------- N-36..N-38 (instantiate)

#[test]
fn n36_n37_n38_refused_before_apply() {
    for (f, code, rule, at, env) in [
        (
            "invalid/process-cycle.edn",
            Code::InvalidProcess,
            Some("process_cycle_unsupported"),
            (12, 7),
            "invalid_args",
        ),
        (
            "invalid/process-parallel.edn",
            Code::UnsupportedBpmnConstruct,
            None,
            (7, 8),
            "unsupported",
        ),
        (
            "invalid/process-undeclared-outcome.edn",
            Code::InvalidProcess,
            Some("undeclared_outcome"),
            (9, 45),
            "invalid_args",
        ),
    ] {
        let mut slot: Option<Instance> = None;
        let e = instantiate_into(&mut slot, &fixture(f), &catalog(), &opts()).unwrap_err();
        let d = e.diagnostics();
        assert_eq!(d.len(), 1, "{f}: {d:#?}");
        assert_eq!(d[0].code, code, "{f}");
        assert_eq!(d[0].rule.as_deref(), rule, "{f}");
        assert_eq!(d[0].line_col(), Some(at), "{f}");
        assert!(slot.is_none(), "{f}: nothing applied");
        assert_eq!(surface::error_code(&e), env, "{f}");
        if let Some(r) = rule {
            assert_eq!(surface::error_details(&e)["rule"], r);
        }
    }
}

// ------------------------------------------- activation versus readiness

#[test]
fn activation_never_appears_as_dependency_readiness() {
    let mut i = load();
    // The process app enables no readiness builtin: `ready` is "no such verb".
    let e = i.ready().unwrap_err();
    assert_eq!(e.code(), "invalid_args");
    assert!(e.to_string().contains("readiness"), "{e}");
    let run = start(&mut i);
    let e = i.ready().unwrap_err();
    assert_eq!(e.code(), "invalid_args");
    // The run's activation output never says `ready`.
    let v = i.run_ready(&run).unwrap();
    assert!(v.get("ready").is_none());
    assert_eq!(actionable(&v), [el("retrieve")]);

    // Issue-app readiness is unchanged, and issue instances have no `run`.
    let issue = AppCatalog::embedded();
    let mut f01 = instantiate(
        &fixture("valid/issue-plan.edn"),
        &issue,
        &InstantiateOptions::new(ACTOR).with_replica(REPLICA),
    )
    .unwrap();
    assert_eq!(
        f01.ready_aliases().unwrap(),
        strs(&["choose-engine", "e1", "research"])
    );
    let e = f01.run_start("choose-engine", None).unwrap_err();
    assert_eq!(e.code(), "invalid_args");
    assert!(e.to_string().contains("process"), "{e}");
    assert_eq!(
        f01.ready_aliases().unwrap(),
        strs(&["choose-engine", "e1", "research"])
    );
}

#[test]
fn run_nodes_have_no_aliases_and_live_in_the_definition_namespace() {
    let mut i = load();
    let before = i.aliases();
    let run = start(&mut i);
    step(&mut i, &run, "retrieve", CompleteRequest::default());
    assert_eq!(i.aliases(), before, "run nodes carry no alias");
    let ns = Namespace::new(NS);
    let kinds: BTreeSet<String> = i.store().nodes(&ns).map(|n| n.kind.clone()).collect();
    for k in ["process-run", "occurrence", "attempt"] {
        assert!(kinds.contains(k), "{k} in {NS}");
    }
    // Every run node is stamped with the bound app.
    for n in i.store().nodes(&ns) {
        assert_eq!(n.props["app"], "process", "{}", n.kind);
    }
}

// ------------------------------------------------------ gateway edge cases

const EXEC: &str = "{:kind :agent :role \"w\"}";

fn gateway_doc(default: &str) -> String {
    format!(
        "(pim {{:format :pim/document :version 1 :role :definition :id \"g\"}}
  (namespace gw {{:app process}}
    (process p {{:title \"P\"}}
      (start s)
      (task a {{:title \"A\" :executor {EXEC}}})
      (exclusive-gateway g {{:title \"G\" :outcomes [:x :y]{default}}})
      (task b {{:title \"B\" :executor {EXEC}}})
      (task c {{:title \"C\" :executor {EXEC}}})
      (end e)
      (sequence-flow f1 s a)
      (sequence-flow f2 a g)
      (sequence-flow f3 g b {{:outcome :x}})
      (sequence-flow f4 g c {{:outcome :y}})
      (sequence-flow f5 b e)
      (sequence-flow f6 c e))))
"
    )
}

fn gw(default: &str) -> (Instance, String) {
    let mut i = instantiate(
        gateway_doc(default).as_bytes(),
        &catalog(),
        &InstantiateOptions::new(ACTOR).with_replica(REPLICA),
    )
    .unwrap_or_else(|e| panic!("{e}"));
    let run = i.run_start("p", None).unwrap()["run"]
        .as_str()
        .unwrap()
        .to_string();
    (i, run)
}

fn pstep(
    i: &mut Instance,
    run: &str,
    e: &str,
    req: CompleteRequest,
) -> Result<Value, DocumentError> {
    i.run_claim(&format!("{run}:p/{e}"), None)?;
    i.run_complete(&format!("{run}:p/{e}"), &req, None)
}

#[test]
fn gateway_routes_fallbacks_and_failure() {
    // Declared route.
    let (mut i, run) = gw("");
    pstep(&mut i, &run, "a", outputs(json!({"route": "y"}))).unwrap();
    let g = pstep(&mut i, &run, "g", CompleteRequest::default()).unwrap();
    assert_eq!(g["selection"], "y");
    assert_eq!(actionable(&g), ["p/c"]);

    // Undeclared route with a default: the default.
    let (mut i, run) = gw(" :default :x");
    pstep(&mut i, &run, "a", outputs(json!({"route": "zzz"}))).unwrap();
    let g = pstep(&mut i, &run, "g", CompleteRequest::default()).unwrap();
    assert_eq!(g["selection"], "x");
    let v = i.run_show(&run).unwrap();
    let go = v["occurrences"]
        .as_array()
        .unwrap()
        .iter()
        .find(|o| o["element"] == "p/g")
        .unwrap()
        .clone();
    assert_eq!(
        go["attempts"][0]["outputs"],
        json!({"route": "zzz", "candidates": ["zzz"]})
    );

    // No route and no default: the gateway fails; downstream is blocked.
    let (mut i, run) = gw("");
    pstep(&mut i, &run, "a", CompleteRequest::default()).unwrap();
    let g = pstep(&mut i, &run, "g", CompleteRequest::default()).unwrap();
    assert_eq!(g["status"], "failed");
    assert!(g.get("selection").is_none());
    assert!(actionable(&g).is_empty());
    let v = i.run_show(&run).unwrap();
    // ADR 0017: a run that cannot progress ends in `exception`.
    assert_eq!(v["status"], "completed");
    assert_eq!(v["outcome"]["outcome"], "exception");
    for o in v["occurrences"].as_array().unwrap() {
        if o["element"] == "p/b" || o["element"] == "p/c" {
            assert_eq!(o["status"], "skipped");
        }
    }

    // A gateway takes no outputs: routing comes from its predecessors.
    let (mut i, run) = gw(" :default :x");
    pstep(&mut i, &run, "a", CompleteRequest::default()).unwrap();
    i.run_claim(&format!("{run}:p/g"), None).unwrap();
    let e = i
        .run_complete(&format!("{run}:p/g"), &outputs(json!({"route": "y"})), None)
        .unwrap_err();
    assert_eq!(e.code(), "invalid_args");
}

#[test]
fn claims_and_completions_are_checked() {
    let mut i = load();
    let run = start(&mut i);
    // Not actionable yet.
    let e = i.run_claim(&occ(&run, "assess"), None).unwrap_err();
    assert_eq!(e.code(), "conflict");
    // Start/end auto-succeed: never claimable.
    let e = i.run_claim(&occ(&run, "start"), None).unwrap_err();
    assert_eq!(e.code(), "conflict");
    // Complete without a claim.
    let e = i
        .run_complete(&occ(&run, "retrieve"), &CompleteRequest::default(), None)
        .unwrap_err();
    assert_eq!(e.code(), "conflict");
    let c = i
        .run_claim(&occ(&run, "retrieve"), Some("agent-7"))
        .unwrap();
    // Double claim.
    let e = i.run_claim(&occ(&run, "retrieve"), None).unwrap_err();
    assert_eq!(e.code(), "conflict");
    // A stale attempt pin.
    let e = i
        .run_complete(
            &occ(&run, "retrieve"),
            &CompleteRequest {
                attempt: Some("00000000000000".into()),
                ..CompleteRequest::default()
            },
            None,
        )
        .unwrap_err();
    assert_eq!(e.code(), "conflict");
    // Outputs must be an object.
    let e = i
        .run_complete(&occ(&run, "retrieve"), &outputs(json!([1, 2])), None)
        .unwrap_err();
    assert_eq!(e.code(), "invalid_args");
    // By occurrence id, with the attempt pinned, recording the claimant.
    let v = i
        .run_complete(
            c["occurrence"].as_str().unwrap(),
            &CompleteRequest {
                attempt: Some(c["attempt"].as_str().unwrap().into()),
                result: Some(json!({"status": "succeeded", "summary": "ok"})),
                ..CompleteRequest::default()
            },
            None,
        )
        .unwrap();
    assert_eq!(v["status"], "succeeded");
    let show = i.run_show(&run).unwrap();
    let a = &occurrence(&show, "retrieve")["attempts"][0];
    assert_eq!(a["actor"], "agent-7");
    assert_eq!(a["result"], json!({"status": "succeeded", "summary": "ok"}));
    // Unknown targets.
    assert_eq!(i.run_start("nope", None).unwrap_err().code(), "not_found");
    assert_eq!(
        i.run_ready("ffffffffffffffff").unwrap_err().code(),
        "not_found"
    );
}

// --------------------------------------------------------------- concurrency

fn assert_one_winner(results: Vec<Result<Value, DocumentError>>) {
    let ok = results.iter().filter(|r| r.is_ok()).count();
    assert_eq!(ok, 1, "{results:?}");
    for r in results.iter().filter_map(|r| r.as_ref().err()) {
        // The §D surface envelope the CLI and the bindings report.
        let env = serde_json::to_value(surface::error_envelope(r)).unwrap();
        assert_eq!(env["error"]["code"], "conflict", "{env}");
        let dc = env["error"]["details"]["document_code"].as_str();
        assert!(
            matches!(dc, Some("conflict" | "revision_conflict")),
            "{env}"
        );
    }
}

/// Two writers complete the same attempt of one occurrence at once: one
/// wins; the other gets `conflict` (it sees a succeeded occurrence) or
/// `revision_conflict` (it pinned the frontier both read).
#[cfg(feature = "ladybug")]
#[test]
fn concurrent_completions_of_one_attempt() {
    for pin_frontier in [false, true] {
        // Document files.
        let dir = tempfile::tempdir().unwrap();
        let path = instance_file(dir.path());
        let run = fstep(&path, |i| i.run_start("research", None))["run"]
            .as_str()
            .unwrap()
            .to_string();
        fstep(&path, |i| i.run_claim(&occ(&run, "retrieve"), None));
        let frontier = file::open_instance(&path, &ropts("r")).unwrap().frontier();
        let barrier = Arc::new(Barrier::new(2));
        let handles: Vec<_> = (0..2)
            .map(|k| {
                let (path, run, frontier, barrier) =
                    (path.clone(), run.clone(), frontier.clone(), barrier.clone());
                std::thread::spawn(move || {
                    let mut fo = FileOptions::default();
                    if pin_frontier {
                        fo = fo.expecting(frontier);
                    }
                    barrier.wait();
                    file::with_instance(&path, &ropts(&format!("w{k}")), &fo, |i| {
                        i.run_complete(&occ(&run, "retrieve"), &outputs(json!({"by": k})), None)
                    })
                    .map(|(v, _)| v)
                })
            })
            .collect();
        assert_one_winner(handles.into_iter().map(|h| h.join().unwrap()).collect());
        let mut i = file::open_instance(&path, &ropts("r")).unwrap();
        let v = i.run_show(&run).unwrap();
        let at = occurrence(&v, "retrieve")["attempts"]
            .as_array()
            .unwrap()
            .clone();
        assert_eq!(at.len(), 1);
        assert_eq!(at[0]["status"], "succeeded");
        assert_eq!(ready(&mut i, &run), [el("assess")]);

        // Frozen (LadybugDB) stores.
        let db = dir.path().join("c.db");
        frozen::freeze_file(&path, &db, file::DEFAULT_LOCK_TIMEOUT).unwrap();
        zstep(&db, |i| i.run_claim(&occ(&run, "assess"), None));
        let frontier = frozen::open_frozen(&db, &ropts("r")).unwrap().frontier();
        let barrier = Arc::new(Barrier::new(2));
        let handles: Vec<_> = (0..2)
            .map(|k| {
                let (db, run, frontier, barrier) =
                    (db.clone(), run.clone(), frontier.clone(), barrier.clone());
                std::thread::spawn(move || {
                    let fo = FrozenOptions {
                        expected_frontier: pin_frontier.then_some(frontier),
                        ..FrozenOptions::default()
                    };
                    barrier.wait();
                    frozen::with_frozen(&db, &ropts(&format!("z{k}")), &fo, |i| {
                        i.run_complete(&occ(&run, "assess"), &CompleteRequest::default(), None)
                    })
                    .map(|(v, _)| v)
                })
            })
            .collect();
        assert_one_winner(handles.into_iter().map(|h| h.join().unwrap()).collect());
        let mut fz = frozen::open_frozen(&db, &ropts("r")).unwrap();
        let v = fz.run_show(&run).unwrap();
        assert_eq!(
            occurrence(&v, "assess")["attempts"]
                .as_array()
                .unwrap()
                .len(),
            1
        );
        assert_eq!(ready(&mut fz, &run), [el("synthesize")]);
    }
}

// ------------------------------------------- correction 1: gateway chains

/// The reviewer's `gg.edn`: g1 feeds g2. g1's own result carries
/// `outputs.route` (Momotron `gateway_route`), so g2 routes on it.
const GG: &str = r#"(pim {:format :pim/document :version 1 :role :definition :id "gg"}
  (namespace gg {:app process}
    (process p {:title "GG"}
      (start s)
      (task t {:executor {:kind :agent}})
      (exclusive-gateway g1 {:outcomes [:x :y] :default :y})
      (exclusive-gateway g2 {:outcomes [:x :z]})
      (task a {:executor {:kind :agent}})
      (task b {:executor {:kind :agent}})
      (task c {:executor {:kind :agent}})
      (end e)
      (sequence-flow f1 s t)
      (sequence-flow f2 t g1)
      (sequence-flow f3 g1 g2 {:outcome :x})
      (sequence-flow f4 g1 b {:outcome :y})
      (sequence-flow f5 g2 a {:outcome :x})
      (sequence-flow f6 g2 c {:outcome :z})
      (sequence-flow f9 c e)
      (sequence-flow f7 a e)
      (sequence-flow f8 b e))))
"#;

fn start_doc(src: &str, process: &str) -> (Instance, String) {
    let mut i = instantiate(
        src.as_bytes(),
        &catalog(),
        &InstantiateOptions::new(ACTOR).with_replica(REPLICA),
    )
    .unwrap_or_else(|e| panic!("{e}"));
    let run = i.run_start(process, None).unwrap()["run"]
        .as_str()
        .unwrap()
        .to_string();
    (i, run)
}

#[test]
fn gateway_feeds_gateway() {
    let (mut i, run) = start_doc(GG, "p");
    pstep(&mut i, &run, "t", outputs(json!({"route": "x"}))).unwrap();
    let g1 = pstep(&mut i, &run, "g1", CompleteRequest::default()).unwrap();
    assert_eq!(g1["selection"], "x");
    assert_eq!(actionable(&g1), ["p/g2"]);
    let g2 = pstep(&mut i, &run, "g2", CompleteRequest::default()).unwrap();
    assert_eq!(g2["selection"], "x", "g1's outputs.route reaches g2");
    assert_eq!(actionable(&g2), ["p/a"]);
    let v = i.run_show(&run).unwrap();
    let find = |e: &str| {
        v["occurrences"]
            .as_array()
            .unwrap()
            .iter()
            .find(|o| o["element"] == e)
            .unwrap()
            .clone()
    };
    assert_eq!(
        find("p/g1")["attempts"][0]["outputs"],
        json!({"route": "x", "candidates": ["x"]})
    );
    assert_eq!(find("p/b")["status"], "skipped");
    assert_eq!(find("p/c")["status"], "skipped");
    let done = pstep(&mut i, &run, "a", CompleteRequest::default()).unwrap();
    assert_eq!(done["run_status"], "completed");
}

#[test]
fn gateway_feeds_gateway_which_uses_its_own_default() {
    // g1 defaults to x (towards g2) and proposes no route; g2 then has no
    // route either and takes its own default z.
    let src = GG
        .replace(
            ":outcomes [:x :y] :default :y",
            ":outcomes [:x :y] :default :x",
        )
        .replace("{:outcomes [:x :z]}", "{:outcomes [:x :z] :default :z}");
    let (mut i, run) = start_doc(&src, "p");
    pstep(&mut i, &run, "t", CompleteRequest::default()).unwrap();
    let g1 = pstep(&mut i, &run, "g1", CompleteRequest::default()).unwrap();
    assert_eq!(g1["selection"], "x");
    let g2 = pstep(&mut i, &run, "g2", CompleteRequest::default()).unwrap();
    assert_eq!(g2["selection"], "z");
    assert_eq!(actionable(&g2), ["p/c"]);
}

// ------------------------------- correction 1: runs pin their definition

fn f04_text() -> String {
    String::from_utf8(fixture(F04)).unwrap()
}

/// The reviewer's def2: the gateway default changes.
fn def_default_changed() -> String {
    f04_text().replace(
        ":outcomes [:accept :refine] :default :refine",
        ":outcomes [:accept :refine] :default :accept",
    )
}

/// The reviewer's def3: an additive element and flows.
fn def_additive() -> String {
    f04_text()
        .replace(
            ":outcomes [:accept :refine] :default :refine",
            ":outcomes [:accept :refine :extra] :default :refine",
        )
        .replace(
            "      (end end)",
            "      (task extra {:title \"x\" :executor {:kind :agent}})\n      (end end)",
        )
        .replace(
            "(sequence-flow f9 package end))))",
            "(sequence-flow f9 package end)\n      (sequence-flow f10 sufficient extra {:outcome :extra})\n      (sequence-flow f11 extra package))))",
        )
}

fn assert_definition_changed(e: &DocumentError) {
    assert_eq!(diag_code(e), Code::ProcessDefinitionChanged, "{e}");
    let env = serde_json::to_value(surface::error_envelope(e)).unwrap();
    assert_eq!(env["error"]["code"], "conflict", "{env}");
    assert_eq!(
        env["error"]["details"]["document_code"],
        "process_definition_changed"
    );
    assert_ne!(env["error"]["code"], "internal_error");
}

fn diag_code(e: &DocumentError) -> Code {
    match e {
        DocumentError::Diagnostics(d) => d[0].code,
        other => panic!("expected diagnostics, got {other:?}"),
    }
}

#[test]
fn update_refuses_definition_changes_while_a_run_is_running() {
    for (name, def) in [
        ("default", def_default_changed()),
        ("additive", def_additive()),
    ] {
        let mut i = load();
        let run = start(&mut i);
        step(&mut i, &run, "retrieve", CompleteRequest::default());
        let before = export_instance(&i).unwrap();
        let e = pim_app::document::update(&mut i, def.as_bytes()).unwrap_err();
        assert_definition_changed(&e);
        assert!(e.to_string().contains(&run), "{name}: names the run: {e}");
        assert_eq!(export_instance(&i).unwrap(), before, "{name}: unchanged");
        // The run continues on its own definition.
        assert_eq!(ready(&mut i, &run), [el("assess")], "{name}");
    }
}

#[test]
fn update_is_allowed_once_no_run_is_running() {
    let mut i = load();
    let run = start(&mut i);
    to_gateway(&mut i, &run, Some("accept"));
    step(&mut i, &run, "sufficient", CompleteRequest::default());
    let done = step(&mut i, &run, "package", CompleteRequest::default());
    assert_eq!(done["run_status"], "completed");
    let before = i.run_show(&run).unwrap();
    assert_eq!(before["definition_current"], true);
    let r = pim_app::document::update(&mut i, def_additive().as_bytes()).unwrap();
    assert!(r.iotas > 0);
    // Correction 2: the completed run's history stays readable from its
    // journaled state, flagged as no longer current.
    let v = i.run_show(&run).unwrap();
    assert_eq!(v["status"], "completed");
    assert_eq!(v["definition_current"], false);
    assert_eq!(v["definition_sha256"], before["definition_sha256"]);
    assert_eq!(v["occurrences"], before["occurrences"], "same history");
    assert_eq!(v["occurrences"].as_array().unwrap().len(), 9);
    let rd = i.run_ready(&run).unwrap();
    assert_eq!(rd["completed"], true);
    assert_eq!(rd["definition_current"], false);
    assert!(actionable(&rd).is_empty());
    // A write to that completed run is still refused, classified.
    let e = i.run_claim(&occ(&run, "refine"), None).unwrap_err();
    assert_definition_changed(&e);
    // A new run uses the new definition (10 elements now) and is current.
    let r2 = start(&mut i);
    let v = i.run_show(&r2).unwrap();
    assert_eq!(v["occurrences"].as_array().unwrap().len(), 10);
    assert_eq!(v["definition_current"], true);
    assert_ne!(v["definition_sha256"], before["definition_sha256"]);
}

// ------------------------------------- correction 1: concurrent claims

#[cfg(feature = "ladybug")]
#[test]
fn concurrent_claims_of_one_occurrence() {
    let dir = tempfile::tempdir().unwrap();
    let path = instance_file(dir.path());
    let run = fstep(&path, |i| i.run_start("research", None))["run"]
        .as_str()
        .unwrap()
        .to_string();
    let barrier = Arc::new(Barrier::new(2));
    let handles: Vec<_> = (0..2)
        .map(|k| {
            let (path, run, barrier) = (path.clone(), run.clone(), barrier.clone());
            std::thread::spawn(move || {
                barrier.wait();
                file::with_instance(
                    &path,
                    &ropts(&format!("w{k}")),
                    &FileOptions::default(),
                    |i| i.run_claim(&occ(&run, "retrieve"), None),
                )
                .map(|(v, _)| v)
            })
        })
        .collect();
    assert_one_winner(handles.into_iter().map(|h| h.join().unwrap()).collect());
    let mut i = file::open_instance(&path, &ropts("r")).unwrap();
    let v = i.run_show(&run).unwrap();
    assert_eq!(
        occurrence(&v, "retrieve")["attempts"]
            .as_array()
            .unwrap()
            .len(),
        1
    );

    // Frozen: the next occurrence.
    fstep(&path, |i| {
        i.run_complete(&occ(&run, "retrieve"), &CompleteRequest::default(), None)
    });
    let db = dir.path().join("claims.db");
    frozen::freeze_file(&path, &db, file::DEFAULT_LOCK_TIMEOUT).unwrap();
    let barrier = Arc::new(Barrier::new(2));
    let handles: Vec<_> = (0..2)
        .map(|k| {
            let (db, run, barrier) = (db.clone(), run.clone(), barrier.clone());
            std::thread::spawn(move || {
                barrier.wait();
                frozen::with_frozen(
                    &db,
                    &ropts(&format!("z{k}")),
                    &FrozenOptions::default(),
                    |i| i.run_claim(&occ(&run, "assess"), None),
                )
                .map(|(v, _)| v)
            })
        })
        .collect();
    assert_one_winner(handles.into_iter().map(|h| h.join().unwrap()).collect());
    let mut fz = frozen::open_frozen(&db, &ropts("r")).unwrap();
    let v = fz.run_show(&run).unwrap();
    assert_eq!(
        occurrence(&v, "assess")["attempts"]
            .as_array()
            .unwrap()
            .len(),
        1
    );
}

// ------------------------------------------------------- correction 3

fn params_set() -> pim_app::document::SetRequest {
    pim_app::document::SetRequest {
        sets: vec![("params".into(), json!({"question": "changed"}))],
        ..Default::default()
    }
}

/// `params` (executor packet input) is covered by the run digest: a
/// mid-run `update` that changes it is refused.
#[test]
fn update_changing_params_mid_run_is_refused() {
    let mut i = load();
    let run = start(&mut i);
    let before = export_instance(&i).unwrap();
    let def = f04_text().replace(
        ":outputs [\"sources\"]",
        ":outputs [\"sources\"]\n         :params {:question \"changed\"}",
    );
    assert_ne!(def, f04_text());
    let e = pim_app::document::update(&mut i, def.as_bytes()).unwrap_err();
    assert_definition_changed(&e);
    assert_eq!(export_instance(&i).unwrap(), before);
    assert_eq!(ready(&mut i, &run), [el("retrieve")]);
}

/// `doc set` (document and `--frozen`) on a definition element of a process
/// with a running run is refused and rolled back; allowed once it ends.
#[cfg(feature = "ladybug")]
#[test]
fn doc_set_on_a_running_process_is_refused_and_rolled_back() {
    let mut i = load();
    let run = start(&mut i);
    let before = export_instance(&i).unwrap();
    let e = i.set("research/retrieve", &params_set(), None).unwrap_err();
    assert_definition_changed(&e);
    assert_eq!(export_instance(&i).unwrap(), before, "rolled back");
    assert_eq!(ready(&mut i, &run), [el("retrieve")]);

    // Frozen.
    let dir = tempfile::tempdir().unwrap();
    let path = instance_file(dir.path());
    let run = fstep(&path, |i| i.run_start("research", None))["run"]
        .as_str()
        .unwrap()
        .to_string();
    let db = dir.path().join("set.db");
    frozen::freeze_file(&path, &db, file::DEFAULT_LOCK_TIMEOUT).unwrap();
    let frontier = frozen::open_frozen(&db, &ropts("r")).unwrap().frontier();
    let e = frozen::with_frozen(&db, &ropts("w"), &FrozenOptions::default(), |i| {
        i.set("research/retrieve", &params_set(), None)
    })
    .unwrap_err();
    assert_definition_changed(&e);
    let mut fz = frozen::open_frozen(&db, &ropts("r")).unwrap();
    assert_eq!(fz.frontier(), frontier, "nothing appended");
    assert_eq!(ready(&mut fz, &run), [el("retrieve")]);

    // Once no run is running, `doc set` is allowed.
    let mut i = load();
    let run = start(&mut i);
    to_gateway(&mut i, &run, Some("accept"));
    step(&mut i, &run, "sufficient", CompleteRequest::default());
    step(&mut i, &run, "package", CompleteRequest::default());
    i.set("research/retrieve", &params_set(), None).unwrap();
}

/// The re3 case: a completed run read after its definition changed reports
/// its start-time snapshot, never today's element props or `max_cycles`.
#[test]
fn historical_read_uses_the_start_time_snapshot() {
    let mut i = load();
    let run = start(&mut i);
    to_gateway(&mut i, &run, Some("accept"));
    step(&mut i, &run, "sufficient", CompleteRequest::default());
    step(&mut i, &run, "package", CompleteRequest::default());
    let before = i.run_show(&run).unwrap();
    assert_eq!(occurrence(&before, "retrieve")["max_cycles"], 2);
    // def3 (additive) plus a rework change on retrieve.
    let def = def_additive().replacen(":rework {:max_cycles 2}", ":rework {:max_cycles 5}", 1);
    pim_app::document::update(&mut i, def.as_bytes()).unwrap();
    let after = i.run_show(&run).unwrap();
    assert_eq!(after["definition_current"], false);
    assert_eq!(
        occurrence(&after, "retrieve")["max_cycles"],
        2,
        "snapshot, not today's 5"
    );
    assert_eq!(after["occurrences"], before["occurrences"]);
    assert_eq!(after["process_key"], before["process_key"]);
    // A new run sees today's definition.
    let r2 = start(&mut i);
    let now = i.run_show(&r2).unwrap();
    assert_eq!(occurrence(&now, "retrieve")["max_cycles"], 5);
}
