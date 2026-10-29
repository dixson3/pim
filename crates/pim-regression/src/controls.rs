//! Runtime harness negative controls, run inside every bootstrap.
//!
//! Each control takes a REAL observation produced by this run, injects one
//! named violation, re-evaluates it with the unchanged oracle, and requires
//! the exact expected non-success verdict. A control whose subject cell is
//! missing or did not evaluate is itself undetected (setup failure never
//! satisfies an assertion-negative control).

use serde_json::{Value, json};

use crate::loader::Corpus;
use crate::oracle::Verdict;
use crate::result::{CellRecord, ControlResult, ExecutionOutcome, bootstrap_verdict};
use crate::runner::evaluate;

struct Ctl {
    id: &'static str,
    description: &'static str,
    cell: &'static str,
    /// Assertion that must change verdict.
    assertion: &'static str,
    expected: Verdict,
    tamper: fn(&mut Value),
}

const CONTROLS: &[Ctl] = &[
    Ctl {
        id: "NC-retained-visibility",
        description: "inverted retained-record visibility: the comment vanishes after reopen",
        cell: "I1.main/sqlite/library/reopen",
        assertion: "I1.comment",
        expected: Verdict::UnexpectedFailure,
        tamper: |o| o["nodes"]["t1"]["comments"] = json!([]),
    },
    Ctl {
        id: "NC-blocker-inverted",
        description: "inverted blocker result: the gated task reported ready before its gate resolves",
        cell: "I2.main/sqlite/library/live",
        assertion: "I2.completion-releases",
        expected: Verdict::UnexpectedFailure,
        tamper: |o| o["scopes"]["after_close"]["readiness"]["work"]["blocked"] = json!([]),
    },
    Ctl {
        id: "NC-parallel-collapsed",
        description: "collapsed parallel-edge ids",
        cell: "P2.main/git/library/live",
        assertion: "P2.two-distinct",
        expected: Verdict::UnexpectedFailure,
        tamper: |o| {
            let first = o["scopes"]["two"]["nodes"]["e"]["edges_out_ids"][0].clone();
            o["scopes"]["two"]["nodes"]["e"]["edges_out_ids"][1] = first;
        },
    },
    Ctl {
        id: "NC-cycle-rejected",
        description: "a legitimate nonblocking cycle rejected",
        cell: "N1.main/sqlite/library/live",
        assertion: "N1.cycle-accepted",
        expected: Verdict::UnexpectedFailure,
        tamper: |o| {
            o["scopes"]["ba"]["ok"] = json!(false);
            o["scopes"]["ba"]["error"] = json!("conflict");
            o["scopes"]["ba"]["journal_delta"] = json!(0);
        },
    },
    Ctl {
        id: "NC-ref-resolved",
        description: "an opaque ExternalRef wrongly resolved into a node",
        cell: "X1.main/git/library/rebuild",
        assertion: "X1.inert-ref",
        expected: Verdict::UnexpectedFailure,
        tamper: |o| o["unlabeled_nodes"] = json!(1),
    },
    Ctl {
        id: "NC-mutation-despite-refusal",
        description: "target mutation despite refusal: a rejected batch appended a record",
        cell: "F1.main/sqlite/library/live",
        assertion: "F1.batch-rejected",
        expected: Verdict::UnexpectedFailure,
        tamper: |o| o["scopes"]["doomed"]["journal_delta"] = json!(1),
    },
    Ctl {
        id: "NC-unexpected-defect-pass",
        description: "unexpected defect pass: #21 identity suddenly preserved must trigger review, not closure",
        cell: "D21.main/sqlite/library/decode",
        assertion: "D21.identity-preserved-or-refused",
        expected: Verdict::UnexpectedDefectPass,
        tamper: |o| o["identity_preserved"] = json!(true),
    },
    Ctl {
        id: "NC-defect-signature-changed",
        description: "#17 no longer refuses: the defect signature changed",
        cell: "D17.main/sqlite/library/admission",
        assertion: "D17.refuse-without-mutation",
        expected: Verdict::DefectSignatureChanged,
        tamper: |o| o["refused"] = json!(false),
    },
    Ctl {
        id: "NC-gap-counted-as-pass",
        description: "accepted-unimplemented target observed holding must not count silently",
        cell: "A9.target/sqlite/library/live",
        assertion: "A9.tombstone-not-completion",
        expected: Verdict::UnexpectedGapPass,
        tamper: |o| o["readiness"]["work"]["blocked"] = json!(["t1"]),
    },
];

pub fn run(corpus: &Corpus, cells: &[CellRecord]) -> Vec<ControlResult> {
    let mut out = Vec::new();
    for k in CONTROLS {
        let observed = (|| {
            let rec = cells.iter().find(|c| c.cell_id == k.cell)?;
            if rec.execution_outcome != ExecutionOutcome::Evaluated {
                return None;
            }
            let spec = corpus.manifest.cells.iter().find(|s| s.id == k.cell)?;
            let mut obs = rec.evidence.get("observation")?.clone();
            // The untampered observation must match first.
            let before = evaluate(corpus, spec, &obs, None).into_iter().find(|a| a.id == k.assertion)?;
            if !before.verdict.is_match() {
                return Some(format!("baseline already {:?}", before.verdict));
            }
            (k.tamper)(&mut obs);
            let after = evaluate(corpus, spec, &obs, None).into_iter().find(|a| a.id == k.assertion)?;
            Some(format!("{:?}", after.verdict))
        })();
        let observed = observed.unwrap_or_else(|| "subject cell missing or not evaluated".into());
        out.push(ControlResult {
            id: k.id.into(),
            description: k.description.into(),
            detected: observed == format!("{:?}", k.expected),
            expected: format!("{:?}", k.expected),
            observed,
        });
    }
    // Record-set controls: an omitted and a duplicated required result.
    let pick = cells.iter().position(|c| c.mandatory);
    for (id, description) in [
        ("NC-omitted-result", "an omitted required result makes the bootstrap inconclusive (exit 2)"),
        ("NC-duplicate-result", "a duplicated result makes the bootstrap inconclusive (exit 2)"),
    ] {
        let observed = match pick {
            None => "no mandatory cell".to_string(),
            Some(i) => {
                let mut v = cells.to_vec();
                if id == "NC-omitted-result" {
                    v.remove(i);
                } else {
                    v.push(cells[i].clone());
                }
                format!("exit {}", bootstrap_verdict(corpus, &v, &[ControlResult {
                    id: "x".into(), description: String::new(), detected: true, expected: String::new(), observed: String::new(),
                }]).exit)
            }
        };
        out.push(ControlResult {
            id: id.into(),
            description: description.into(),
            detected: observed == "exit 2",
            expected: "exit 2".into(),
            observed,
        });
    }
    out
}
