//! Issue 4.1 / SC5: the six real-CLI cells (I1/G1/P1 x SQLite/Git) run the
//! built `pim` executable in fresh child processes against explicit scratch
//! URIs and assert JSON semantics after reopen; the existing Rust facade
//! tests are consumed as labelled `rust-facade` cells; Node/Python runtime
//! cells stay explicit `not-run`, never filled by facade evidence.
//!
//! Inputs come from `scripts/check-h0.sh surfaces`:
//! `PIM_REGRESSION_PIM_BIN` and `PIM_REGRESSION_FACADE_RECEIPT`. Their
//! absence FAILS this target (an infrastructure failure, not a skip).

use std::path::{Path, PathBuf};
use std::process::Command;

use pim_regression::loader::Corpus;
use pim_regression::result::{ExecutionOutcome, SemanticStatus};
use pim_regression::scratch::Scratch;
use pim_regression::{RunOptions, run_cells_where};

fn input(var: &str) -> PathBuf {
    let v = std::env::var_os(var).unwrap_or_else(|| panic!("{var} is required (run scripts/check-h0.sh surfaces)"));
    let p = PathBuf::from(v);
    assert!(p.is_file(), "{var}={} is not a file", p.display());
    p
}

fn corpus() -> Corpus {
    Corpus::load(&Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/regression")).unwrap()
}

#[test]
fn surface_cli_cells_assert_semantics_after_reopen_on_both_backends() {
    if !pim_regression::isolation::reexec_hermetic("surface_cli_cells_assert_semantics_after_reopen_on_both_backends") {
        return;
    }
    let opts = RunOptions {
        pim_bin: Some(input("PIM_REGRESSION_PIM_BIN")),
        ..RunOptions::default()
    };
    let c = corpus();
    let parent = tempfile::tempdir().unwrap();
    let s = Scratch::new(Some(parent.path())).unwrap();
    let recs = run_cells_where(&c, &s, &opts, |x| x.surface == "cli");
    assert_eq!(recs.len(), 6, "I1/G1/P1 x sqlite/git");
    for r in &recs {
        assert_eq!(r.execution_outcome, ExecutionOutcome::Evaluated, "{}: {:?}", r.cell_id, r.reason);
        assert!(r.expectation_match, "{}: {:#?}", r.cell_id, r.assertions);
        assert_eq!(r.semantic_status, SemanticStatus::ShippedPass, "{}", r.cell_id);
        assert!(r.assertions.len() >= 3, "{}", r.cell_id);
        let obs = &r.evidence["observation"];
        assert_eq!(obs["store_backend"], r.backend.as_str());
        assert!(obs["processes"].as_u64().unwrap() >= 5, "one process per command");
        // Review H5: exact returned ids and the effective spec are kept.
        let lm = r.label_map.as_ref().unwrap_or_else(|| panic!("{} has no label map", r.cell_id));
        assert!(!lm["nodes"].as_object().unwrap().is_empty(), "{}", r.cell_id);
        for hex in lm["nodes"].as_object().unwrap().values() {
            assert_eq!(hex.as_str().unwrap().len(), 64, "{}", r.cell_id);
        }
        assert_eq!(r.appspec_digests, pim_regression::result::expected_appspec_digests(&c, c.manifest.cells.iter().find(|x| x.id == r.cell_id).unwrap()), "{}", r.cell_id);
        assert_eq!(r.appspec_digests.len(), 1, "{}", r.cell_id);
        // Review H4: every reopened envelope is recorded in full.
        for (q, e) in obs["reopen"].as_object().unwrap() {
            for k in ["exit", "ok", "schema_version", "data_keys", "error_code"] {
                assert!(e.get(k).is_some(), "{} {q} lacks {k}", r.cell_id);
            }
        }
        let spec = c.manifest.cells.iter().find(|x| x.id == r.cell_id).unwrap();
        pim_regression::result::validate_record(&c, spec, r, &recs, false).unwrap_or_else(|e| panic!("{e}"));
    }
    // CLI envelope / refusal / identity / spec controls detect their violation.
    let k = pim_regression::controls::run(&c, &recs);
    // Positive control (round 2, H4): a genuinely EMPTY ready list is valid.
    for r in recs.iter().filter(|r| r.family == "I1") {
        let e = &r.evidence["observation"]["reopen"]["ready"];
        assert_eq!(e["data_types"]["ready"], "array", "{}", r.cell_id);
        assert_eq!(e["value"], serde_json::json!([]), "{}", r.cell_id);
        let a = r.assertions.iter().find(|a| a.id == "I1.cli-not-ready").unwrap();
        assert_eq!(a.verdict, pim_regression::oracle::Verdict::ShippedPass);
    }
    for id in [
        "NC-cli-envelope-corrupted", "NC-cli-refusal-not-refused", "NC-cli-wrong-object", "NC-cli-spec-digest",
        "NC-cli-null-mutation-payload", "NC-cli-null-list-payload", "NC-cli-wrong-type-payload", "NC-cli-missing-payload",
    ] {
        let x = k.iter().find(|x| x.id == id).unwrap();
        assert!(x.detected, "{id}: expected {} observed {}", x.expected, x.observed);
    }
    s.close().unwrap();
    assert_eq!(std::fs::read_dir(parent.path()).unwrap().count(), 0);
}

#[test]
fn surface_cli_missing_binary_is_infrastructure_failure() {
    if !pim_regression::isolation::reexec_hermetic("surface_cli_missing_binary_is_infrastructure_failure") {
        return;
    }
    let c = corpus();
    let s = Scratch::new(None).unwrap();
    let opts = RunOptions {
        pim_bin: Some(PathBuf::from("/nonexistent/pim")),
        ..RunOptions::default()
    };
    let recs = run_cells_where(&c, &s, &opts, |x| x.surface == "cli");
    assert!(recs.iter().all(|r| r.execution_outcome == ExecutionOutcome::SetupError));
    let recs = run_cells_where(&c, &s, &RunOptions::default(), |x| x.surface == "cli");
    assert!(recs.iter().all(|r| r.execution_outcome == ExecutionOutcome::SetupError));
}

#[test]
fn surface_rust_facade_cells_are_labelled_and_runtime_cells_not_run() {
    if !pim_regression::isolation::reexec_hermetic("surface_rust_facade_cells_are_labelled_and_runtime_cells_not_run") {
        return;
    }
    let opts = RunOptions {
        facade_receipt: Some(input("PIM_REGRESSION_FACADE_RECEIPT")),
        ..RunOptions::default()
    };
    let c = corpus();
    let s = Scratch::new(None).unwrap();
    let recs = run_cells_where(&c, &s, &opts, |x| x.family == "RF");
    assert_eq!(recs.len(), 4);
    for r in &recs {
        match r.surface.as_str() {
            "rust-facade" => {
                assert_eq!(r.execution_outcome, ExecutionOutcome::Evaluated, "{}: {:?}", r.cell_id, r.reason);
                assert!(r.expectation_match, "{}: {:#?}", r.cell_id, r.assertions);
                assert_eq!(r.evidence["observation"]["label"], "rust-facade (not Node/Python runtime)");
            }
            "node-runtime" | "python-runtime" => {
                assert_eq!(r.execution_outcome, ExecutionOutcome::NotRun, "{}", r.cell_id);
                assert_eq!(r.semantic_status, SemanticStatus::NotRun);
                assert!(r.reason.as_deref().unwrap().contains("not"), "{}", r.cell_id);
            }
            other => panic!("unexpected surface {other}"),
        }
    }
    // A receipt with a failing facade test must not evaluate as a pass.
    let bad = tempfile::NamedTempFile::new().unwrap();
    let text = std::fs::read_to_string(opts.facade_receipt.as_ref().unwrap())
        .unwrap()
        .replacen("test verbs_roundtrip_git ... ok", "test verbs_roundtrip_git ... FAILED", 1);
    std::fs::write(bad.path(), text).unwrap();
    let opts = RunOptions { facade_receipt: Some(bad.path().to_path_buf()), ..RunOptions::default() };
    let recs = run_cells_where(&c, &s, &opts, |x| x.id == "RF.main/git/rust-facade/suite");
    assert!(!recs[0].expectation_match, "a failing facade test is detected");
}

#[test]
fn surface_check_script_rejects_unknown_modes() {
    let script = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../scripts/check-h0.sh");
    for args in [vec!["bogus"], vec![], vec!["all", "extra"]] {
        let out = Command::new("bash").arg(&script).args(&args).output().unwrap();
        assert_eq!(out.status.code(), Some(2), "{args:?}: {}", String::from_utf8_lossy(&out.stderr));
    }
}
