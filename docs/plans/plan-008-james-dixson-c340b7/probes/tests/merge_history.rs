//! plan-008 Issue 3.1: MERGE, EVENT and HISTORY stress of every candidate,
//! results kept separate per candidate:
//!
//! | candidate  | layer            | result ids   |
//! | baseline   | current-library  | `R-H-B-...`  |
//! | V-rich     | candidate-model  | `R-H-V-...`  |
//! | P          | candidate-model  | `R-H-P-...`  |
//! | D          | candidate-model  | `R-H-D-...`  |
//! | C-derived  | candidate-model  | `R-H-CD-...` |
//! | C-register | candidate-model  | `R-H-CR-...` |
//!
//! Candidate models are the Issue 2.1-2.3 files included UNCHANGED by
//! `#[path]` (`views_only/model.rs`, `participation/{fixture,common,cand,
//! p_model,d_model}.rs`, `classes/{c_derived,c_register,layer}.rs`); this
//! suite adds only the two-replica laboratory, neutral history helpers and
//! the proposed-contract models it names (SB-PIN, H-RET, LS-W,
//! LEGACY-CLOSE-1; see `merge_history/README.md` and `capture/contracts.md`).
//! V-shipped is not run here (no state of its own; its F-07/F-10/F-11/F-12
//! cells are in `views_only`).
//!
//! In-suite coverage obligation (checked at the end of a normal run): for
//! every scenario in [`SCOPE`] and every candidate whose coverage.json
//! disposition for the scenario's family is `tested` or `unsupported`, every
//! oracle assertion has at least one result here.
//!
//! Run: `bash docs/plans/plan-008-james-dixson-c340b7/probes/run.sh --only merge_history`.
//!
//! MIT, James Dixson.

#[path = "classes/c_derived.rs"]
mod c_derived;
#[path = "classes/c_register.rs"]
mod c_register;
#[path = "participation/cand.rs"]
mod cand;
#[path = "participation/common.rs"]
mod common;
#[path = "merge_history/conflicts.rs"]
mod conflicts;
#[path = "participation/d_model.rs"]
mod d_model;
#[path = "participation/fixture.rs"]
mod fixture;
#[path = "merge_history/history.rs"]
mod history;
#[path = "merge_history/lab.rs"]
mod lab;
#[path = "classes/layer.rs"]
mod layer;
#[path = "participation/p_model.rs"]
mod p_model;
#[path = "views_only/model.rs"]
mod v_model;

use lab::{ALL, H};
use pim_plan008_probes::{Oracle, Suite, negative_control};
use serde_json::Value;

const CMD: &str = "probes/run.sh --only merge_history";

const COVERAGE_JSON: &str = include_str!("../../capture/coverage.json");

/// Scenarios this suite covers per candidate (= the merge_history
/// mandatory-measurement scenarios plus S-39 for the legacy-status write
/// contract).
const SCOPE: &[&str] = &[
    "S-18", "S-19", "S-20", "S-25", "S-26", "S-27", "S-28", "S-29", "S-30", "S-31", "S-32", "S-33",
    "S-35", "S-37", "S-38", "S-39", "S-56", "S-58",
];

/// Negative controls of the families this suite covers.
const CONTROLS: &[&str] = &[
    "NC-07-1", "NC-09-1", "NC-09-2", "NC-10-1", "NC-11-1", "NC-12-1", "NC-18-1",
];

type CaseFn = fn(&mut Suite, H);

fn cases() -> Vec<(&'static str, CaseFn)> {
    use conflicts::*;
    use history::*;
    vec![
        ("S-18", s18),
        ("S-19", s19),
        ("S-20", s20),
        ("S-25", s25),
        ("S-26", s26),
        ("S-27", s27),
        ("S-28", s28),
        ("S-29", s29),
        ("S-30", s30),
        ("S-31", s31),
        ("S-32", s32),
        ("S-33", s33),
        ("S-35", s35),
        ("S-37", s37),
        ("S-38", s38),
        ("S-39", s39),
        ("S-56", s56),
        ("S-58", s58),
    ]
}

/// coverage.json disposition of `cand` for the family of scenario `s`.
fn disposition(cov: &Value, s: &str, cand: &str) -> String {
    for fc in cov["family_candidate"].as_array().unwrap() {
        if fc["scenarios"].as_array().unwrap().iter().any(|x| x == s) {
            return fc["candidates"][cand]["disposition"]
                .as_str()
                .unwrap()
                .to_string();
        }
    }
    panic!("scenario {s} not in coverage.json");
}

#[test]
fn merge_history() {
    let cov: Value = serde_json::from_str(COVERAGE_JSON).unwrap();
    let oracle = Oracle::load();
    let nc = negative_control();
    let mut done: Vec<(Suite, Vec<&str>)> = vec![];
    for h in ALL {
        let mut su = Suite::new("merge_history", h.prefix(), "3.1", h.name(), h.layer(), CMD);
        let mut ran = 0;
        for (name, f) in cases() {
            let d = disposition(&cov, name, h.name());
            if d != "tested" && d != "unsupported" {
                continue;
            }
            ran += 1;
            su.case(name, |s| f(s, h));
        }
        // Under a negative control only the targeted scenario runs; a
        // candidate whose disposition excludes that scenario (V-rich: F-18
        // not-applicable) has an empty suite there, which is expected.
        let target_runs = match &nc {
            Some(id) => {
                let (a, _) = oracle.control(id).clone();
                let scen = a.split_once('.').unwrap().0.to_string();
                let d = disposition(&cov, &scen, h.name());
                SCOPE.contains(&scen.as_str()) && (d == "tested" || d == "unsupported")
            }
            None => true,
        };
        if ran > 0 && target_runs {
            let declared: Vec<&str> = CONTROLS
                .iter()
                .copied()
                .filter(|c| {
                    let (a, _) = oracle.control(c).clone();
                    let scen = a.split_once('.').unwrap().0.to_string();
                    let d = disposition(&cov, &scen, h.name());
                    d == "tested" || d == "unsupported"
                })
                .collect();
            done.push((su, declared));
        }
    }
    // Finish only after every candidate ran, so one candidate's failure
    // does not hide another's results.
    let mut panics = vec![];
    for (su, declared) in done {
        if let Err(e) =
            std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| su.finish(&declared)))
        {
            panics.push(
                e.downcast_ref::<String>()
                    .cloned()
                    .or_else(|| e.downcast_ref::<&str>().map(|s| s.to_string()))
                    .unwrap_or_default(),
            );
        }
    }
    assert!(panics.is_empty(), "suite failures: {panics:?}");
    if nc.is_none() {
        let got = lab::emitted();
        let mut missing = vec![];
        for h in ALL {
            for s in SCOPE {
                let d = disposition(&cov, s, h.name());
                if d != "tested" && d != "unsupported" {
                    continue;
                }
                for a in oracle.assertions(s) {
                    if !got.contains(&(h.name().to_string(), a.clone())) {
                        missing.push(format!("{}:{a}", h.name()));
                    }
                }
            }
        }
        println!(
            "COVERAGE-SELF-CHECK scope={} candidates={} missing={}",
            SCOPE.len(),
            ALL.len(),
            missing.len()
        );
        assert!(
            missing.is_empty(),
            "in-suite coverage cells without a result: {missing:?}"
        );
    }
}
