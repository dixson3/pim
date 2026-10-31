//! plan-013 Issue 3.1 / SC4: the bounded H0 transition for #17/#18/#21.
//!
//! * the repaired observations, judged under the ORIGINAL expected-defect
//!   expectations, are `UnexpectedDefectPass` (the transition is driven by
//!   measurement, not by relabelling);
//! * the D17 / D21 semantic predicates are unchanged; D21 adds an explicit
//!   refusal-without-mutation assertion; D18 is a live mandatory cell;
//! * D22 is still a measured defect, owns the expected-defect classifier
//!   controls, and keeps whole `current-format-safety` at exit 1, while the
//!   narrow `safe-opening-identity` profile certifies 0;
//! * repaired-property controls introduce real faults; contradictory
//!   re-digested evidence is unusable (2); consistent semantic regressions
//!   are nonconformance (1); real forgeries are counted apart from no-ops.

use std::path::Path;
use std::sync::OnceLock;

use pim_regression::fixture::Assertion;
use pim_regression::loader::Corpus;
use pim_regression::oracle::{Verdict, judge};
use pim_regression::result::*;
use pim_regression::scratch::Scratch;
use pim_regression::{RunOptions, controls, run_cells_where};
use serde_json::{Value, json};

const D17: &str = "D17.main/sqlite/library/admission";
const D18: &str = "D18.main/sqlite/library/admission";
const D21: &str = "D21.main/sqlite/library/decode";
const D22: &str = "D22.main/git/library/recovery";

fn corpus() -> Corpus {
    Corpus::load(&Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/regression")).unwrap()
}

fn records() -> &'static Vec<CellRecord> {
    static R: OnceLock<Vec<CellRecord>> = OnceLock::new();
    R.get_or_init(|| {
        let c = corpus();
        let s = Scratch::new(None).unwrap();
        let recs = run_cells_where(&c, &s, &RunOptions::default(), |x| {
            [D17, D18, D21, D22].contains(&x.id.as_str())
        });
        s.close().unwrap();
        recs
    })
}

fn rec(id: &str) -> CellRecord {
    records()
        .iter()
        .find(|r| r.cell_id == id)
        .unwrap_or_else(|| panic!("no record {id}"))
        .clone()
}

fn oracle_assertion(id: &str) -> Value {
    let fam = id.split('.').next().unwrap();
    let text = std::fs::read_to_string(
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join(format!("../../tests/regression/oracles/{fam}.json")),
    )
    .unwrap();
    let o: Value = serde_json::from_str(&text).unwrap();
    o["assertions"]
        .as_array()
        .unwrap()
        .iter()
        .find(|a| a["id"] == id)
        .unwrap()
        .clone()
}

#[test]
fn safeopen_predicates_are_unchanged_and_d21_refusal_is_explicit() {
    // Byte-for-byte the plan-012 predicates (only `expect` moved).
    assert_eq!(
        oracle_assertion("D17.refuse-without-mutation")["check"],
        json!({"op": "all", "checks": [{"op": "eq", "path": "refused", "value": true}, {"op": "eq", "path": "target_unchanged", "value": true}]})
    );
    assert_eq!(
        oracle_assertion("D21.identity-preserved-or-refused")["check"],
        json!({"op": "any", "checks": [{"op": "eq", "path": "refused", "value": true}, {"op": "eq", "path": "identity_preserved", "value": true}]})
    );
    assert_eq!(
        oracle_assertion("D21.refused-without-mutation")["check"],
        json!({"op": "all", "checks": [{"op": "eq", "path": "refused", "value": true}, {"op": "eq", "path": "protected_unchanged", "value": true}]})
    );
    // D22 still expects its defect.
    let d22 = oracle_assertion("D22.recover-from-wal");
    assert_eq!(d22["expect"], "defect");
    assert!(d22.get("signature").is_some());
}

#[test]
fn safeopen_original_expectations_now_judge_unexpected_defect_pass() {
    if !pim_regression::isolation::reexec_hermetic(
        "safeopen_original_expectations_now_judge_unexpected_defect_pass",
    ) {
        return;
    }
    // The plan-012 expected-defect expectations, reconstructed exactly.
    for (cell, assertion, signature) in [
        (
            D17,
            "D17.refuse-without-mutation",
            json!({"op": "all", "checks": [{"op": "eq", "path": "refused", "value": true}, {"op": "eq", "path": "target_unchanged", "value": false}]}),
        ),
        (
            D21,
            "D21.identity-preserved-or-refused",
            json!({"op": "all", "checks": [{"op": "eq", "path": "refused", "value": false}, {"op": "eq", "path": "identity_preserved", "value": false}]}),
        ),
    ] {
        let r = rec(cell);
        let obs = &r.evidence["observation"];
        let mut old = oracle_assertion(assertion);
        old["expect"] = json!("defect");
        old["signature"] = signature;
        let old: Assertion = serde_json::from_value(old).unwrap();
        assert_eq!(
            judge(&old, obs),
            Verdict::UnexpectedDefectPass,
            "{cell}: old expectation"
        );
        let cur: Assertion = serde_json::from_value(oracle_assertion(assertion)).unwrap();
        assert_eq!(
            judge(&cur, obs),
            Verdict::ShippedPass,
            "{cell}: current expectation"
        );
    }
}

#[test]
fn safeopen_cells_measure_repair_and_d22_stays_defective() {
    if !pim_regression::isolation::reexec_hermetic(
        "safeopen_cells_measure_repair_and_d22_stays_defective",
    ) {
        return;
    }
    let c = corpus();
    for id in [D17, D18, D21] {
        let spec = c.manifest.cells.iter().find(|s| s.id == id).unwrap();
        assert!(spec.mandatory, "{id} is mandatory");
        let r = rec(id);
        assert_eq!(
            (r.execution_outcome, r.semantic_status, r.expectation_match),
            (
                ExecutionOutcome::Evaluated,
                SemanticStatus::ShippedPass,
                true
            ),
            "{id}: {:?}",
            r.reason
        );
        let o = &r.evidence["observation"];
        assert_eq!(o["refused"], true, "{id}");
        assert_eq!(
            o["pre"]["files"], o["post"]["files"],
            "{id}: refused without mutation"
        );
        assert!(
            o["error_code"].is_string(),
            "{id}: refusal is an observed error, not a setup error"
        );
    }
    assert!(
        !c.manifest
            .cells
            .iter()
            .any(|s| s.id == "D18.main/none/library/record"),
        "D18 not-run record replaced"
    );
    assert!(
        c.family("D18").unwrap().historical.is_some(),
        "D18 keeps its historical provenance"
    );
    let d22 = rec(D22);
    assert_eq!(
        (d22.semantic_status, d22.expectation_match),
        (SemanticStatus::MeasuredDefect, true)
    );
}

#[test]
fn safeopen_profiles_keep_full_safety_refusing() {
    let c = corpus();
    let cells = |n: &str| {
        c.manifest
            .profiles
            .iter()
            .find(|p| p.name == n)
            .unwrap()
            .cells
            .clone()
    };
    assert_eq!(cells("current-format-safety"), vec![D17, D18, D21, D22]);
    assert_eq!(cells("safe-opening-identity"), vec![D17, D18, D21]);
}

#[test]
fn safeopen_controls_are_retargeted_and_introduce_real_faults() {
    if !pim_regression::isolation::reexec_hermetic(
        "safeopen_controls_are_retargeted_and_introduce_real_faults",
    ) {
        return;
    }
    let got = controls::run(&corpus(), records());
    let find = |id: &str| {
        got.iter()
            .find(|k| k.id == id)
            .unwrap_or_else(|| panic!("{id}"))
    };
    for (id, expected) in [
        ("NC-unexpected-defect-pass", "UnexpectedDefectPass"),
        ("NC-defect-signature-changed", "DefectSignatureChanged"),
        ("NC-d17-refused-after-mutation", "UnexpectedFailure"),
        ("NC-d17-admitted", "UnexpectedFailure"),
        ("NC-d18-stamped-and-adopted", "UnexpectedFailure"),
        ("NC-d18-refused-after-mutation", "UnexpectedFailure"),
        ("NC-d21-accepted-identity-loss", "UnexpectedFailure"),
        ("NC-d21-refused-after-mutation", "UnexpectedFailure"),
    ] {
        let k = find(id);
        assert!(
            k.detected,
            "{id}: expected {} observed {}",
            k.expected, k.observed
        );
        assert_eq!(k.expected, expected, "{id}");
    }
    assert!(
        find("NC-unexpected-defect-pass")
            .description
            .contains("#22")
    );
    assert!(
        find("NC-defect-signature-changed")
            .description
            .contains("#22")
    );
}

// ---- real report over D17/D18/D21/D22 (+ N1 for record-set controls) ------

fn subset(dir: &Path) -> Corpus {
    let src = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/regression");
    let mut m: Value =
        serde_json::from_str(&std::fs::read_to_string(src.join("manifest.json")).unwrap()).unwrap();
    m["corpus"] = "test-safeopen".into();
    let fams = ["N1", "D17", "D18", "D21", "D22"];
    m["families"] = m["families"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|f| fams.contains(&f["id"].as_str().unwrap()))
        .cloned()
        .collect();
    m["streams"] = json!([]);
    let keep = ["N1.main/sqlite/library/live", D17, D18, D21, D22];
    m["cells"] = m["cells"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|c| keep.contains(&c["id"].as_str().unwrap()))
        .cloned()
        .collect();
    m["profiles"] = json!([
        {"name": "repaired", "description": "D17/D18/D21", "cells": [D17, D18, D21]},
        {"name": "safety", "description": "D17/D18/D21/D22", "cells": [D17, D18, D21, D22]},
    ]);
    for rel in [
        "source-index.json",
        "fixtures/N1.json",
        "oracles/N1.json",
        "oracles/D17.json",
        "oracles/D18.json",
        "oracles/D21.json",
        "oracles/D22.json",
    ] {
        let to = dir.join(rel);
        std::fs::create_dir_all(to.parent().unwrap()).unwrap();
        std::fs::copy(src.join(rel), to).unwrap();
    }
    std::fs::write(
        dir.join("manifest.json"),
        serde_json::to_string_pretty(&m).unwrap(),
    )
    .unwrap();
    Corpus::load(dir).unwrap()
}

#[test]
fn safeopen_real_report_exits_and_forgeries() {
    if !pim_regression::isolation::reexec_hermetic("safeopen_real_report_exits_and_forgeries") {
        return;
    }
    let d = tempfile::tempdir().unwrap();
    let c = subset(d.path());
    let r = pim_regression::bootstrap(
        d.path(),
        &RunOptions {
            code_revision: "rev".into(),
            ..RunOptions::default()
        },
    )
    .unwrap();
    assert_eq!(r.bootstrap.exit, 0, "{:?}", r.bootstrap.reasons);
    assert!(
        validate_report(&c, &r, false).is_empty(),
        "{:?}",
        validate_report(&c, &r, false)
    );
    // Narrow repaired profile certifies; whole safety refuses for D22 only.
    let v = certify(&c, &r, "repaired", "rev", false);
    assert_eq!(v.exit, 0, "{:?}", v.reasons);
    let v = certify(&c, &r, "safety", "rev", false);
    assert_eq!(v.exit, 1, "{:?}", v.reasons);
    assert_eq!(
        v.reasons,
        vec![format!("{D22}: measured-defect (match=true)")]
    );

    for (profile, original) in [("repaired", 0), ("safety", 1)] {
        let probes = pim_regression::adversarial::probes(&c, &r, profile, "rev");
        assert_eq!(probes[0].exit, original, "{profile}: original");
        for p in &probes[1..] {
            assert_eq!(
                p.exit, p.expected_exit,
                "{profile}: {}: {:?}",
                p.name, p.first_reason
            );
        }
        let named = |prefix: &str| {
            probes
                .iter()
                .filter(|p| p.name.starts_with(prefix))
                .collect::<Vec<_>>()
        };
        let contra = named("contradiction:");
        let regress = named("regression:");
        assert_eq!(
            contra.len(),
            4,
            "{profile}: every repaired-cell contradiction ran"
        );
        assert!(contra.iter().all(|p| p.exit == 2), "{profile}");
        assert_eq!(
            regress.len(),
            3,
            "{profile}: every consistent regression ran"
        );
        assert!(
            regress.iter().all(|p| p.exit == 1),
            "{profile}: regressions are nonconformance, not unusable"
        );
        let noop = probes.iter().filter(|p| p.name.contains("(no-op")).count();
        let forged = probes[1..].iter().filter(|p| p.expected_exit == 2).count();
        eprintln!(
            "{profile}: real forgeries refused (2) = {forged}, consistent regressions (1) = {}, no-ops = {noop}",
            regress.len()
        );
        assert!(forged >= 12, "{profile}: {forged}");
    }
}
