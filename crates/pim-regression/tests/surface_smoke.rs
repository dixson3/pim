//! Issue 4.1 / SC5: the real-CLI cells (I1/G1/P1 x Git) run the built `pim`
//! executable in fresh child processes against explicit scratch URIs and
//! assert JSON semantics after reopen. The three SQLite CLI cells and the
//! SQLite rust-facade cell are retired (plan `ladybugdb-option-b`: the
//! product refuses `sqlite:`), reported exactly as `not-run` with the
//! registry reason ([`pim_regression::retired`]). The existing Rust facade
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
    let v = std::env::var_os(var)
        .unwrap_or_else(|| panic!("{var} is required (run scripts/check-h0.sh surfaces)"));
    let p = PathBuf::from(v);
    assert!(p.is_file(), "{var}={} is not a file", p.display());
    p
}

fn corpus() -> Corpus {
    Corpus::load(&Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/regression")).unwrap()
}

#[test]
fn surface_cli_cells_assert_semantics_after_reopen_on_both_backends() {
    if !pim_regression::isolation::reexec_hermetic(
        "surface_cli_cells_assert_semantics_after_reopen_on_both_backends",
    ) {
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
    let (retired, recs): (Vec<_>, Vec<_>) = recs.into_iter().partition(|r| r.backend == "sqlite");
    assert_eq!(retired.len(), 3, "the three SQLite CLI cells are retired");
    for r in &retired {
        assert!(
            pim_regression::retired::is_retired_record(r),
            "{}: {r:?}",
            r.cell_id
        );
        assert_eq!(r.execution_outcome, ExecutionOutcome::NotRun);
        assert!(
            r.assertions.is_empty(),
            "{}: no evidence is forged",
            r.cell_id
        );
        // Exactly the registry record is a valid record (it is still not
        // evidence: a profile selecting it cannot certify); any other
        // not-run record for the cell is invalid.
        let spec = c.manifest.cells.iter().find(|x| x.id == r.cell_id).unwrap();
        pim_regression::result::validate_record(&c, spec, r, &retired, false)
            .unwrap_or_else(|e| panic!("{e}"));
        let mut forged = r.clone();
        forged.reason = Some("not-run for another reason".into());
        assert!(
            pim_regression::result::validate_record(&c, spec, &forged, &retired, false).is_err()
        );
    }
    assert_eq!(recs.len(), 3, "I1/G1/P1 x git");
    for r in &recs {
        assert_eq!(
            r.execution_outcome,
            ExecutionOutcome::Evaluated,
            "{}: {:?}",
            r.cell_id,
            r.reason
        );
        assert!(r.expectation_match, "{}: {:#?}", r.cell_id, r.assertions);
        assert_eq!(
            r.semantic_status,
            SemanticStatus::ShippedPass,
            "{}",
            r.cell_id
        );
        assert!(r.assertions.len() >= 3, "{}", r.cell_id);
        let obs = &r.evidence["observation"];
        assert_eq!(obs["store_backend"], r.backend.as_str());
        assert!(
            obs["processes"].as_u64().unwrap() >= 5,
            "one process per command"
        );
        // Review H5: exact returned ids and the effective spec are kept.
        let lm = r
            .label_map
            .as_ref()
            .unwrap_or_else(|| panic!("{} has no label map", r.cell_id));
        assert!(
            !lm["nodes"].as_object().unwrap().is_empty(),
            "{}",
            r.cell_id
        );
        for hex in lm["nodes"].as_object().unwrap().values() {
            assert_eq!(hex.as_str().unwrap().len(), 64, "{}", r.cell_id);
        }
        assert_eq!(
            r.appspec_digests,
            pim_regression::result::expected_appspec_digests(
                &c,
                c.manifest.cells.iter().find(|x| x.id == r.cell_id).unwrap()
            ),
            "{}",
            r.cell_id
        );
        assert_eq!(r.appspec_digests.len(), 1, "{}", r.cell_id);
        // Review H4: every reopened envelope is recorded in full.
        for (q, e) in obs["reopen"].as_object().unwrap() {
            for k in ["exit", "ok", "schema_version", "data_keys", "error_code"] {
                assert!(e.get(k).is_some(), "{} {q} lacks {k}", r.cell_id);
            }
        }
        let spec = c.manifest.cells.iter().find(|x| x.id == r.cell_id).unwrap();
        pim_regression::result::validate_record(&c, spec, r, &recs, false)
            .unwrap_or_else(|e| panic!("{e}"));
    }
    // CLI envelope / refusal / identity / spec controls detect their violation.
    let k = pim_regression::controls::run(&c, &recs);
    // Positive control (round 2, H4): a genuinely EMPTY ready list is valid.
    for r in recs.iter().filter(|r| r.family == "I1") {
        let e = &r.evidence["observation"]["reopen"]["ready"];
        assert_eq!(e["data_types"]["ready"], "array", "{}", r.cell_id);
        assert_eq!(e["value"], serde_json::json!([]), "{}", r.cell_id);
        let a = r
            .assertions
            .iter()
            .find(|a| a.id == "I1.cli-not-ready")
            .unwrap();
        assert_eq!(a.verdict, pim_regression::oracle::Verdict::ShippedPass);
    }
    for id in [
        "NC-cli-envelope-corrupted",
        "NC-cli-refusal-not-refused",
        "NC-cli-wrong-object",
        "NC-cli-spec-digest",
        "NC-cli-null-mutation-payload",
        "NC-cli-null-list-payload",
        "NC-cli-wrong-type-payload",
        "NC-cli-missing-payload",
        "NC-cli-id-less-elements",
        "NC-cli-mixed-array",
    ] {
        let x = k.iter().find(|x| x.id == id).unwrap();
        assert!(
            x.detected,
            "{id}: expected {} observed {}",
            x.expected, x.observed
        );
    }
    s.close().unwrap();
    assert_eq!(std::fs::read_dir(parent.path()).unwrap().count(), 0);
}

#[test]
fn surface_cli_missing_binary_is_infrastructure_failure() {
    if !pim_regression::isolation::reexec_hermetic(
        "surface_cli_missing_binary_is_infrastructure_failure",
    ) {
        return;
    }
    let c = corpus();
    let s = Scratch::new(None).unwrap();
    let opts = RunOptions {
        pim_bin: Some(PathBuf::from("/nonexistent/pim")),
        ..RunOptions::default()
    };
    // Retired SQLite cells are never run, so they cannot be setup errors.
    let live = |x: &pim_regression::fixture::CellSpec| {
        x.surface == "cli" && !pim_regression::retired::is_retired(&x.id)
    };
    let recs = run_cells_where(&c, &s, &opts, live);
    assert_eq!(recs.len(), 3);
    assert!(
        recs.iter()
            .all(|r| r.execution_outcome == ExecutionOutcome::SetupError)
    );
    let recs = run_cells_where(&c, &s, &RunOptions::default(), live);
    assert!(
        recs.iter()
            .all(|r| r.execution_outcome == ExecutionOutcome::SetupError)
    );
}

#[test]
fn surface_rust_facade_cells_are_labelled_and_runtime_cells_not_run() {
    if !pim_regression::isolation::reexec_hermetic(
        "surface_rust_facade_cells_are_labelled_and_runtime_cells_not_run",
    ) {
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
            "rust-facade" if r.backend == "sqlite" => {
                assert!(
                    pim_regression::retired::is_retired_record(r),
                    "{}: {r:?}",
                    r.cell_id
                );
            }
            "rust-facade" => {
                assert_eq!(
                    r.execution_outcome,
                    ExecutionOutcome::Evaluated,
                    "{}: {:?}",
                    r.cell_id,
                    r.reason
                );
                assert!(r.expectation_match, "{}: {:#?}", r.cell_id, r.assertions);
                assert_eq!(
                    r.evidence["observation"]["label"],
                    "rust-facade (not Node/Python runtime)"
                );
            }
            "node-runtime" | "python-runtime" => {
                assert_eq!(
                    r.execution_outcome,
                    ExecutionOutcome::NotRun,
                    "{}",
                    r.cell_id
                );
                assert_eq!(r.semantic_status, SemanticStatus::NotRun);
                assert!(
                    r.reason.as_deref().unwrap().contains("not"),
                    "{}",
                    r.cell_id
                );
            }
            other => panic!("unexpected surface {other}"),
        }
    }
    // A receipt with a failing facade test must not evaluate as a pass.
    let bad = tempfile::NamedTempFile::new().unwrap();
    let text = std::fs::read_to_string(opts.facade_receipt.as_ref().unwrap())
        .unwrap()
        .replacen(
            "test verbs_roundtrip_git ... ok",
            "test verbs_roundtrip_git ... FAILED",
            1,
        );
    std::fs::write(bad.path(), text).unwrap();
    let opts = RunOptions {
        facade_receipt: Some(bad.path().to_path_buf()),
        ..RunOptions::default()
    };
    let recs = run_cells_where(&c, &s, &opts, |x| x.id == "RF.main/git/rust-facade/suite");
    assert!(
        !recs[0].expectation_match,
        "a failing facade test is detected"
    );
}

#[test]
fn surface_check_script_rejects_unknown_modes() {
    let script = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../scripts/check-h0.sh");
    for args in [vec!["bogus"], vec![], vec!["all", "extra"]] {
        let out = Command::new("bash")
            .arg(&script)
            .args(&args)
            .output()
            .unwrap();
        assert_eq!(
            out.status.code(),
            Some(2),
            "{args:?}: {}",
            String::from_utf8_lossy(&out.stderr)
        );
    }
}

/// Round 3, H4: systematic per-element payload validation. Only genuinely
/// valid payloads (including a genuinely EMPTY list) pass; [{}], [null],
/// missing/null/wrong-type/short ids, non-object elements, mixed
/// valid+invalid arrays, null/object/absent lists and count mismatches fail.
#[test]
fn surface_payload_validation_matrix() {
    use pim_regression::surface::validate_payload;
    use serde_json::json;
    let id = "ab".repeat(32);
    let ready =
        json!({"id": id, "kind": "task", "status": "open", "ready": true, "blocked": false});
    let node =
        json!({"id": id, "kind": "task", "status": "open", "ns": "work", "tombstoned": false});
    let edge = json!({"id": id, "type": "supports", "from": id, "to": id});
    let ns =
        json!({"namespace": "work", "ambiguous": false, "app": "issue", "hash": id, "binding": id});
    let cases: Vec<(&str, serde_json::Value, bool)> = vec![
        ("ready", json!({"ready": []}), true),
        ("ready", json!({"ready": [ready.clone()]}), true),
        ("ready", json!({"ready": [{}]}), false),
        ("ready", json!({"ready": [null]}), false),
        ("ready", json!({"ready": [ready.clone(), {}]}), false),
        (
            "ready",
            json!({"ready": [{"id": null, "kind": "task", "status": "open", "ready": true, "blocked": false}]}),
            false,
        ),
        (
            "ready",
            json!({"ready": [{"id": 7, "kind": "task", "status": "open", "ready": true, "blocked": false}]}),
            false,
        ),
        (
            "ready",
            json!({"ready": [{"id": "abc", "kind": "task", "status": "open", "ready": true, "blocked": false}]}),
            false,
        ),
        (
            "ready",
            json!({"ready": [{"kind": "task", "status": "open", "ready": true, "blocked": false}]}),
            false,
        ),
        ("ready", json!({"ready": ["x"]}), false),
        ("ready", json!({"ready": null}), false),
        ("ready", json!({"ready": {}}), false),
        ("nodes", json!({"nodes": [], "count": 0}), true),
        ("nodes", json!({"nodes": [node.clone()], "count": 1}), true),
        ("nodes", json!({"nodes": [node.clone()], "count": 2}), false),
        ("nodes", json!({"nodes": [node.clone(), {"id": id}]}), false),
        ("edges", json!({"edges": [edge.clone()]}), true),
        (
            "edges",
            json!({"edges": [edge.clone(), {"id": id, "type": "x", "from": null, "to": id}]}),
            false,
        ),
        ("namespaces", json!({"namespaces": [ns.clone()]}), true),
        (
            "namespaces",
            json!({"namespaces": [{"namespace": "work"}]}),
            false,
        ),
        ("node", json!({"node": node.clone()}), true),
        ("node", json!({"node": {}}), false),
        ("node", json!({"node": null}), false),
        (
            "node",
            json!({"node": {"id": 1, "kind": "task", "status": "open", "ns": "w"}}),
            false,
        ),
        ("node", json!({"node": id}), true),
        ("node", json!({"node": "not-an-id"}), false),
    ];
    for (key, data, want) in cases {
        let got = validate_payload(key, &data).expect("schema'd key present");
        assert_eq!(got.is_ok(), want, "{key} {data}: {got:?}");
    }
    // An absent member is not validated as present (and the oracle requires presence).
    assert!(validate_payload("ready", &json!({})).is_none());
}
