//! Issue 3.2 / SC4: fresh D17/D21/D22 companions reproduce their owned
//! defects; every named negative control is detected; the fail-closed
//! certifier rejects omitted, duplicate, stale, empty, unknown, not-run,
//! tampered and defect-as-pass evidence; and one synthetic valid report
//! does certify (so an always-failing certifier cannot pass these tests).

use std::path::Path;
use std::sync::OnceLock;

use pim_regression::fixture::Profile;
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
    for k in &got {
        assert!(k.detected, "{} expected {} observed {}", k.id, k.expected, k.observed);
    }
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

/// A report around `cells` (synthetic: built for classifier tests).
fn report(c: &Corpus, cells: Vec<CellRecord>, synthetic: bool) -> Report {
    Report {
        schema: REPORT_SCHEMA.into(),
        run: RunMeta {
            code_revision: "rev".into(),
            corpus_digest: c.corpus_digest.clone(),
            manifest_sha256: c.manifest_sha256.clone(),
            harness: "test".into(),
            synthetic,
        },
        totals: totals(c, &cells),
        cells,
        negative_controls: Vec::new(),
        bootstrap: Verdicts { exit: 0, reasons: Vec::new() },
    }
}

fn with_profile(mut c: Corpus, name: &str, cells: &[&str]) -> Corpus {
    c.manifest.profiles.push(Profile { name: name.into(), description: "test".into(), cells: cells.iter().map(|s| s.to_string()).collect() });
    c
}

#[test]
fn report_certify_refuses_defects_gaps_and_unusable_evidence() {
    let c = corpus();
    let all = records().clone();
    let r = report(&c, all.clone(), true);
    // Owned defects and accepted gaps refuse (exit 1, observed nonconformance).
    assert_eq!(certify(&c, &r, "current-format-safety", "rev", true).exit, 1);
    assert_eq!(certify(&c, &r, "accepted-deletion-semantics", "rev", true).exit, 1);
    // Synthetic evidence never certifies on the real path.
    assert_eq!(certify(&c, &r, "current-format-safety", "rev", false).exit, 2);
    // Unknown / empty profile.
    assert_eq!(certify(&c, &r, "no-such-profile", "rev", true).exit, 2);
    let ce = with_profile(c.clone(), "empty", &[]);
    assert_eq!(certify(&ce, &report(&ce, all.clone(), true), "empty", "rev", true).exit, 2);
    // Stale corpus digest and wrong code revision.
    let mut stale = r.clone();
    stale.run.corpus_digest = "0".repeat(64);
    assert_eq!(certify(&c, &stale, "current-format-safety", "rev", true).exit, 2);
    assert_eq!(certify(&c, &r, "current-format-safety", "other-rev", true).exit, 2);
    assert_eq!(certify(&c, &r, "current-format-safety", "", true).exit, 2);
    // Failed bootstrap evidence is unusable.
    let mut nb = r.clone();
    nb.bootstrap.exit = 1;
    assert_eq!(certify(&c, &nb, "current-format-safety", "rev", true).exit, 2);
    // Omitted and duplicate required results.
    let pass_id = "N1.main/sqlite/library/live";
    let cp = with_profile(c.clone(), "seed", &[pass_id, "N1.main/git/library/rebuild"]);
    let omitted: Vec<CellRecord> = all.iter().filter(|x| x.cell_id != pass_id).cloned().collect();
    assert_eq!(certify(&cp, &report(&cp, omitted, true), "seed", "rev", true).exit, 2);
    let mut dup = all.clone();
    dup.push(rec(pass_id));
    assert_eq!(certify(&cp, &report(&cp, dup, true), "seed", "rev", true).exit, 2);
    // A not-run record in the selection is missing evidence.
    let cn = with_profile(c.clone(), "nr", &["D14.main/none/library/record"]);
    assert_eq!(certify(&cn, &report(&cn, all.clone(), true), "nr", "rev", true).exit, 2);
}

#[test]
fn report_certify_rejects_a_defect_counted_as_pass() {
    let c = corpus();
    let id = "D17.main/sqlite/library/admission";
    let cp = with_profile(c.clone(), "d17", &[id]);
    // Status relabelled only: does not follow from the verdicts.
    let mut a = records().clone();
    let i = a.iter().position(|x| x.cell_id == id).unwrap();
    a[i].semantic_status = SemanticStatus::ShippedPass;
    let v = certify(&cp, &report(&cp, a.clone(), true), "d17", "rev", true);
    assert_eq!(v.exit, 2, "{:?}", v.reasons);
    // Verdicts forged too: the recorded observation does not support them.
    for x in &mut a[i].assertions {
        x.verdict = pim_regression::oracle::Verdict::ShippedPass;
    }
    let v = certify(&cp, &report(&cp, a, true), "d17", "rev", true);
    assert_eq!(v.exit, 2, "{:?}", v.reasons);
    assert!(v.reasons[0].contains("evidence does not support"), "{:?}", v.reasons);
}

#[test]
fn report_certify_positive_control_synthetic_valid_report_passes() {
    // Without this, a certifier that always refuses would pass every test above.
    let c = corpus();
    let ids = ["N1.main/sqlite/library/live", "N1.main/git/library/rebuild", "I2.main/sqlite/library/reopen"];
    let cp = with_profile(c.clone(), "synthetic-ok", &ids);
    let mut cells = records().clone();
    for x in cells.iter_mut().filter(|x| ids.contains(&x.cell_id.as_str())) {
        assert_eq!(x.semantic_status, SemanticStatus::ShippedPass, "{}", x.cell_id);
        x.synthetic = true;
    }
    let r = report(&cp, cells, true);
    let v = certify(&cp, &r, "synthetic-ok", "rev", true);
    assert_eq!(v.exit, 0, "{:?}", v.reasons);
    assert_eq!(certify(&cp, &r, "synthetic-ok", "rev", false).exit, 2, "but never on the real path");
}
