//! Issue 3.2 / SC4: fresh D17/D21/D22 companions reproduce their owned
//! defects; every named negative control is detected; the fail-closed
//! certifier rejects omitted, duplicate, stale, empty, unknown, not-run,
//! tampered and defect-as-pass evidence; and one synthetic valid report
//! does certify (so an always-failing certifier cannot pass these tests).

use std::path::Path;
use std::sync::OnceLock;

use pim_regression::loader::Corpus;
use pim_regression::result::*;
use pim_regression::scratch::Scratch;
use pim_regression::{RunOptions, controls, run_cells_where};

fn corpus() -> Corpus {
    Corpus::load(&Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/regression")).unwrap()
}

/// Real records for the cells these tests need (run once).
fn records() -> &'static Vec<CellRecord> {
    static R: OnceLock<Vec<CellRecord>> = OnceLock::new();
    R.get_or_init(|| {
        let c = corpus();
        let s = Scratch::new(None).unwrap();
        let recs = run_cells_where(&c, &s, &RunOptions::default(), |x| {
            x.surface == "library"
                && (matches!(x.family.as_str(), "D17" | "D21" | "D22" | "D14" | "A9" | "N1" | "F1" | "I2" | "I1" | "P2" | "X1"))
                && !x.stage.starts_with("sync:")
                && x.stage != "replay-exact"
        });
        s.close().unwrap();
        recs
    })
}

fn rec(id: &str) -> CellRecord {
    records().iter().find(|r| r.cell_id == id).unwrap_or_else(|| panic!("no record {id}")).clone()
}

#[test]
fn report_fresh_defect_companions_reproduce_with_provenance_and_owner() {
    for (id, owner) in [
        ("D17.main/sqlite/library/admission", "#17"),
        ("D21.main/sqlite/library/decode", "#21"),
        ("D22.main/git/library/recovery", "#22"),
    ] {
        let r = rec(id);
        assert_eq!(r.execution_outcome, ExecutionOutcome::Evaluated, "{id}: {:?}", r.reason);
        assert_eq!(r.semantic_status, SemanticStatus::MeasuredDefect, "{id}");
        assert!(r.expectation_match, "{id}: the recorded defect signature matched");
        assert_eq!(r.owners, vec![owner.to_string()]);
        assert_eq!(r.identity_mode, "injected-raw");
        let obs = &r.evidence["observation"];
        assert!(obs["provenance"].as_str().unwrap().starts_with("hand-injected"), "{id}");
        assert!(r.historical.is_some(), "{id} keeps its historical record separately");
    }
    let d17 = rec("D17.main/sqlite/library/admission");
    let o = &d17.evidence["observation"];
    assert_eq!(o["refused"], true);
    assert_ne!(o["pre"]["files"], o["post"]["files"], "#17: refused but modified");
    let d22 = rec("D22.main/git/library/recovery");
    assert_eq!(d22.evidence["observation"]["wal_intact"], true);
    assert_eq!(d22.evidence["observation"]["replay_ok"], false);
}

#[test]
fn report_unrun_defects_are_explicit_not_run_records() {
    let r = rec("D14.main/none/library/record");
    assert_eq!(r.execution_outcome, ExecutionOutcome::NotRun);
    assert_eq!(r.semantic_status, SemanticStatus::NotRun);
    assert!(r.reason.as_deref().unwrap().contains("#14"));
    assert_eq!(r.owners, vec!["#14".to_string()]);
    assert_eq!(r.evidence["historical_status"], "historical-measured/current-not-run");
    assert!(r.evidence["current_observation"].is_null());
}

#[test]
fn report_every_named_negative_control_is_detected() {
    let c = corpus();
    let got = controls::run(&c, records());
    let ids: Vec<&str> = got.iter().map(|k| k.id.as_str()).collect();
    for want in [
        "NC-retained-visibility", "NC-blocker-inverted", "NC-parallel-collapsed", "NC-cycle-rejected", "NC-ref-resolved",
        "NC-mutation-despite-refusal", "NC-unexpected-defect-pass", "NC-defect-signature-changed", "NC-gap-counted-as-pass",
        "NC-omitted-result", "NC-duplicate-result",
    ] {
        assert!(ids.contains(&want), "{want}");
    }
    for k in got.iter().filter(|k| !k.id.starts_with("NC-cli-")) {
        assert!(k.detected, "{} expected {} observed {}", k.id, k.expected, k.observed);
    }
    // CLI subjects are not run here: those controls are NOT detected
    // (surface_smoke proves them with the real binary).
    assert!(got.iter().filter(|k| k.id.starts_with("NC-cli-")).all(|k| !k.detected));
    // A control whose subject did not evaluate is NOT counted as detected.
    let no_subjects: Vec<CellRecord> = records().iter().filter(|r| !r.cell_id.starts_with("I1.")).cloned().collect();
    let k = controls::run(&c, &no_subjects).into_iter().find(|k| k.id == "NC-retained-visibility").unwrap();
    assert!(!k.detected, "setup failure must not satisfy a negative control");
}

#[test]
fn report_bootstrap_verdict_flags_mismatch_missing_and_setup_errors() {
    let c = corpus();
    // Build a complete record set from real records plus not-run stand-ins.
    let mut all: Vec<CellRecord> = c
        .manifest
        .cells
        .iter()
        .map(|s| records().iter().find(|r| r.cell_id == s.id).cloned().unwrap_or_else(|| {
            let mut r = pim_regression::runner::not_run_record(&c, s);
            // Stand-in for cells this test did not run: evaluated shipped-pass.
            if s.plan == pim_regression::fixture::CellPlan::Evaluate {
                r.execution_outcome = ExecutionOutcome::Evaluated;
                r.semantic_status = SemanticStatus::ShippedPass;
                r.assertions = rec("N1.main/sqlite/library/live").assertions;
                r.reason = None;
            }
            r
        }))
        .collect();
    let ok = [ControlResult { id: "k".into(), description: String::new(), detected: true, expected: String::new(), observed: String::new() }];
    assert_eq!(bootstrap_verdict(&c, &all, &ok).exit, 0, "{:?}", bootstrap_verdict(&c, &all, &ok).reasons);
    assert_eq!(bootstrap_verdict(&c, &all, &[]).exit, 2, "no controls ran");
    let failed = [ControlResult { detected: false, ..ok[0].clone() }];
    assert_eq!(bootstrap_verdict(&c, &all, &failed).exit, 1, "a failed control fails bootstrap");
    // Unexpected defect pass: the record mismatches its expectation -> exit 1.
    let i = all.iter().position(|r| r.cell_id == "D21.main/sqlite/library/decode").unwrap();
    all[i].expectation_match = false;
    assert_eq!(bootstrap_verdict(&c, &all, &ok).exit, 1);
    all[i].expectation_match = true;
    // A mandatory cell downgraded to not-run is inconclusive.
    let j = all.iter().position(|r| r.mandatory).unwrap();
    let saved = all[j].clone();
    all[j].execution_outcome = ExecutionOutcome::NotRun;
    all[j].reason = Some("keep it green".into());
    assert_eq!(bootstrap_verdict(&c, &all, &ok).exit, 2);
    all[j] = saved;
    // Setup error is inconclusive, never a semantic failure.
    all[j].execution_outcome = ExecutionOutcome::SetupError;
    assert_eq!(bootstrap_verdict(&c, &all, &ok).exit, 2);
}




// ---- certification on a complete REAL report (review H1) ------------------

/// A copy of the committed corpus reduced to N1 (seed) and D17 (defect),
/// so a complete real report needs no CLI binary or facade receipt.
fn subset_corpus(dir: &Path) -> Corpus {
    let src = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/regression");
    let mut m: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(src.join("manifest.json")).unwrap()).unwrap();
    m["corpus"] = "test-subset".into();
    m["families"] = m["families"].as_array().unwrap().iter().filter(|f| matches!(f["id"].as_str(), Some("N1" | "D17"))).cloned().collect();
    m["streams"] = serde_json::json!([]);
    let keep = ["N1.main/sqlite/library/live", "N1.main/sqlite/library/reopen", "N1.main/sqlite/library/rebuild", "N1.main/git/library/live", "D17.main/sqlite/library/admission"];
    m["cells"] = m["cells"].as_array().unwrap().iter().filter(|c| keep.contains(&c["id"].as_str().unwrap())).cloned().collect();
    m["profiles"] = serde_json::json!([
        {"name": "seed", "description": "N1 cells", "cells": &keep[..4]},
        {"name": "safety", "description": "D17", "cells": [keep[4]]},
        {"name": "empty", "description": "nothing", "cells": []},
    ]);
    for rel in ["source-index.json", "fixtures/N1.json", "oracles/N1.json", "oracles/D17.json"] {
        let to = dir.join(rel);
        std::fs::create_dir_all(to.parent().unwrap()).unwrap();
        std::fs::copy(src.join(rel), to).unwrap();
    }
    std::fs::write(dir.join("manifest.json"), serde_json::to_string_pretty(&m).unwrap()).unwrap();
    Corpus::load(dir).unwrap()
}

fn subset_report() -> &'static (tempfile::TempDir, Corpus, Report) {
    static R: OnceLock<(tempfile::TempDir, Corpus, Report)> = OnceLock::new();
    R.get_or_init(|| {
        let d = tempfile::tempdir().unwrap();
        let c = subset_corpus(d.path());
        let opts = RunOptions { code_revision: "rev".into(), ..RunOptions::default() };
        let r = pim_regression::bootstrap(d.path(), &opts).unwrap();
        (d, c, r)
    })
}

#[test]
fn report_genuine_real_report_validates_and_certifies_its_true_status() {
    let (_, c, r) = subset_report();
    assert_eq!(r.bootstrap.exit, 0, "{:?}", r.bootstrap.reasons);
    assert!(validate_report(c, r, false).is_empty(), "{:?}", validate_report(c, r, false));
    // Positive control on the REAL path: a certifier that refuses
    // everything would fail here.
    let v = certify(c, r, "seed", "rev", false);
    assert_eq!(v.exit, 0, "{:?}", v.reasons);
    // The owned defect refuses as observed nonconformance.
    assert_eq!(certify(c, r, "safety", "rev", false).exit, 1);
}

#[test]
fn report_every_forgery_of_a_real_report_is_refused() {
    let (_, c, r) = subset_report();
    for profile in ["safety", "seed"] {
        let probes = pim_regression::adversarial::probes(c, r, profile, "rev");
        assert_eq!(probes[0].exit, if profile == "safety" { 1 } else { 0 }, "{profile}: original");
        assert!(probes.len() >= 15);
        for p in &probes[1..] {
            assert_eq!(p.exit, p.expected_exit, "{profile}: {}: {:?}", p.name, p.first_reason);
        }
        let refused = probes[1..].iter().filter(|p| p.expected_exit == 2).count();
        assert!(refused >= 12, "{profile}: {refused} genuine forgeries refused");
    }
}

#[test]
fn report_certify_refuses_unusable_selection_and_identity() {
    let (_, c, r) = subset_report();
    assert_eq!(certify(c, r, "no-such-profile", "rev", false).exit, 2);
    assert_eq!(certify(c, r, "empty", "rev", false).exit, 2);
    assert_eq!(certify(c, r, "seed", "other-rev", false).exit, 2);
    assert_eq!(certify(c, r, "seed", "", false).exit, 2);
    let mut stale = r.clone();
    stale.run.corpus_digest = "0".repeat(64);
    assert_eq!(certify(c, &stale, "seed", "rev", false).exit, 2);
    // Synthetic evidence certifies only on the explicit test-only path.
    let mut syn = r.clone();
    syn.run.synthetic = true;
    for x in &mut syn.cells {
        x.synthetic = true;
    }
    assert_eq!(certify(c, &syn, "seed", "rev", false).exit, 2);
    assert_eq!(certify(c, &syn, "seed", "rev", true).exit, 0);
}

#[test]
fn report_record_set_controls_need_the_specific_introduced_diagnostic() {
    let (_, c, r) = subset_report();
    let got = controls::run(c, &r.cells);
    for id in ["NC-omitted-result", "NC-duplicate-result"] {
        let k = got.iter().find(|k| k.id == id).unwrap();
        assert!(k.detected, "{id}: {}", k.observed);
        assert!(k.expected.contains("cell "), "{id} names its subject: {}", k.expected);
    }
    // When every cell is an unrelated setup failure there is no usable
    // subject: an exit 2 must NOT count as detection (review H6).
    let broken: Vec<CellRecord> = r
        .cells
        .iter()
        .cloned()
        .map(|mut x| {
            x.execution_outcome = ExecutionOutcome::SetupError;
            x.reason = Some("unrelated".into());
            x
        })
        .collect();
    let got = controls::run(c, &broken);
    for id in ["NC-omitted-result", "NC-duplicate-result"] {
        assert!(!got.iter().find(|k| k.id == id).unwrap().detected, "{id}");
    }
}
