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

// CLI controls whose subject was a `*.main/sqlite/cli/reopen` cell now
// tamper the same family's Git CLI observation (same oracle assertions,
// same observation shape): the SQLite product-surface cells are retired
// (`crate::retired`) and produce no observation to tamper.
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
    // Expected-defect classifier controls are owned by #22, the defect that
    // is still live (plan-013 C7). #17/#21 were repaired, so their old
    // expected-defect controls could no longer introduce a real fault.
    Ctl {
        id: "NC-unexpected-defect-pass",
        description: "unexpected defect pass: #22 suddenly recovering from the WAL must trigger review, not closure",
        cell: "D22.main/git/library/recovery",
        assertion: "D22.recover-from-wal",
        expected: Verdict::UnexpectedDefectPass,
        tamper: |o| {
            o["replay_ok"] = json!(true);
            o["replay_equals_full_wal"] = json!(true);
        },
    },
    Ctl {
        id: "NC-defect-signature-changed",
        description: "#22 replay still fails but the WAL is no longer intact: the defect signature changed",
        cell: "D22.main/git/library/recovery",
        assertion: "D22.recover-from-wal",
        expected: Verdict::DefectSignatureChanged,
        tamper: |o| o["wal_intact"] = json!(false),
    },
    // Repaired-property regressions (plan-013 C7): each re-introduces the
    // repaired defect into a real observation and must be an unowned
    // UnexpectedFailure.
    Ctl {
        id: "NC-d17-refused-after-mutation",
        description: "#17 regression: the unsupported store is refused only after it was modified",
        cell: "D17.main/sqlite/library/admission",
        assertion: "D17.refuse-without-mutation",
        expected: Verdict::UnexpectedFailure,
        tamper: |o| o["target_unchanged"] = json!(false),
    },
    Ctl {
        id: "NC-d17-admitted",
        description: "#17 regression: the unsupported store is opened instead of refused",
        cell: "D17.main/sqlite/library/admission",
        assertion: "D17.refuse-without-mutation",
        expected: Verdict::UnexpectedFailure,
        tamper: |o| o["refused"] = json!(false),
    },
    Ctl {
        id: "NC-d18-stamped-and-adopted",
        description: "#18 regression: the unversioned store is adopted and silently stamped",
        cell: "D18.main/sqlite/library/admission",
        assertion: "D18.refuse-unversioned-without-stamp",
        expected: Verdict::UnexpectedFailure,
        tamper: |o| {
            o["refused"] = json!(false);
            o["target_unchanged"] = json!(false);
            o["version_row_absent_after"] = json!(false);
        },
    },
    Ctl {
        id: "NC-d18-refused-after-mutation",
        description: "#18 regression: refused, but only after the store was modified",
        cell: "D18.main/sqlite/library/admission",
        assertion: "D18.refuse-unversioned-without-stamp",
        expected: Verdict::UnexpectedFailure,
        tamper: |o| o["target_unchanged"] = json!(false),
    },
    Ctl {
        id: "NC-d21-accepted-identity-loss",
        description: "#21 regression: the unknown field is accepted and dropped, changing the identity",
        cell: "D21.main/sqlite/library/decode",
        assertion: "D21.identity-preserved-or-refused",
        expected: Verdict::UnexpectedFailure,
        tamper: |o| {
            o["refused"] = json!(false);
            o["identity_preserved"] = json!(false);
        },
    },
    Ctl {
        id: "NC-d21-refused-after-mutation",
        description: "#21 regression: refused, but the store bytes changed first",
        cell: "D21.main/sqlite/library/decode",
        assertion: "D21.refused-without-mutation",
        expected: Verdict::UnexpectedFailure,
        tamper: |o| o["protected_unchanged"] = json!(false),
    },
    Ctl {
        id: "NC-gap-counted-as-pass",
        description: "accepted-unimplemented target observed holding must not count silently",
        cell: "A9.target/sqlite/library/live",
        assertion: "A9.tombstone-not-completion",
        expected: Verdict::UnexpectedGapPass,
        tamper: |o| o["readiness"]["work"]["blocked"] = json!(["t1"]),
    },
    Ctl {
        id: "NC-cli-envelope-corrupted",
        description: "every reopened CLI query reports failure/unsupported schema while keeping its payload",
        cell: "G1.main/git/cli/reopen",
        assertion: "G1.cli-envelopes",
        expected: Verdict::UnexpectedFailure,
        tamper: |o| {
            if let Some(m) = o["reopen"].as_object_mut() {
                for v in m.values_mut() {
                    v["exit"] = json!(2);
                    v["ok"] = json!(false);
                    v["schema_version"] = json!(999);
                }
            }
        },
    },
    Ctl {
        id: "NC-cli-refusal-not-refused",
        description: "the AppSpec-invalid CLI write reported as a success envelope",
        cell: "I1.main/git/cli/reopen",
        assertion: "I1.cli-invalid-refused",
        expected: Verdict::UnexpectedFailure,
        tamper: |o| {
            o["reopen"]["invalid"]["exit"] = json!(0);
            o["reopen"]["invalid"]["ok"] = json!(true);
        },
    },
    Ctl {
        id: "NC-cli-wrong-object",
        description: "a fresh process returns a different object with the same payload",
        cell: "I1.main/git/cli/reopen",
        assertion: "I1.cli-identity",
        expected: Verdict::UnexpectedFailure,
        tamper: |o| o["reopen"]["show_t1"]["value"]["id"] = json!("0".repeat(64)),
    },
    Ctl {
        id: "NC-cli-spec-digest",
        description: "the namespace reported bound to a different spec digest",
        cell: "P1.main/git/cli/reopen",
        assertion: "P1.cli-effective-spec",
        expected: Verdict::UnexpectedFailure,
        tamper: |o| {
            o["reopen"]["app_list"]["value"]["namespaces"][0]["hash"] = json!("0".repeat(64))
        },
    },
    Ctl {
        id: "NC-cli-null-mutation-payload",
        description: "a successful claim returns data.node = null (round 2, H4)",
        cell: "I1.main/git/cli/reopen",
        assertion: "I1.cli-load",
        expected: Verdict::UnexpectedFailure,
        tamper: |o| {
            o["load"]["claim"]["data_types"]["node"] = json!("null");
            o["load"]["claim"]["node_keys"] = json!(null);
            o["load"]["claim"]["node_id_type"] = json!("absent");
        },
    },
    Ctl {
        id: "NC-cli-null-list-payload",
        description: "a successful ready returns data.ready = null, which must not read as an empty list (round 2, H4)",
        cell: "I1.main/git/cli/reopen",
        assertion: "I1.cli-envelopes",
        expected: Verdict::UnexpectedFailure,
        tamper: |o| {
            o["reopen"]["ready"]["data_types"]["ready"] = json!("null");
            o["reopen"]["ready"]["value"] = json!(null);
        },
    },
    Ctl {
        id: "NC-cli-wrong-type-payload",
        description: "a list payload returned as an object (round 2, H4)",
        cell: "G1.main/git/cli/reopen",
        assertion: "G1.cli-envelopes",
        expected: Verdict::UnexpectedFailure,
        tamper: |o| o["reopen"]["recall_repo"]["data_types"]["nodes"] = json!("object"),
    },
    Ctl {
        id: "NC-cli-missing-payload",
        description: "a required payload member is absent (round 2, H4)",
        cell: "P1.main/git/cli/reopen",
        assertion: "P1.cli-envelopes",
        expected: Verdict::UnexpectedFailure,
        tamper: |o| {
            let e = &mut o["reopen"]["incoming"];
            e["data_types"].as_object_mut().map(|m| m.remove("edges"));
            e["data_keys"] = json!(e["data_keys"].as_array().map(|a| {
                a.iter()
                    .filter(|k| *k != "edges")
                    .cloned()
                    .collect::<Vec<_>>()
            }));
        },
    },
    Ctl {
        id: "NC-cli-id-less-elements",
        description: "ready = [{}] (elements without ids) must not normalize to an empty list (round 3, H4)",
        cell: "I1.main/git/cli/reopen",
        assertion: "I1.cli-envelopes",
        expected: Verdict::UnexpectedFailure,
        tamper: |o| {
            o["reopen"]["ready"]["payload_valid"]["ready"] = json!(false);
            o["reopen"]["ready"]["payload_errors"]["ready"] =
                json!("ready[0]: field id is absent (want id)");
            o["reopen"]["ready"]["value"] = json!(null);
        },
    },
    Ctl {
        id: "NC-cli-mixed-array",
        description: "a list mixing valid and malformed elements is invalid, never a partial result (round 3, H4)",
        cell: "P1.main/git/cli/reopen",
        assertion: "P1.cli-envelopes",
        expected: Verdict::UnexpectedFailure,
        tamper: |o| {
            o["reopen"]["incoming"]["payload_valid"]["edges"] = json!(false);
            o["reopen"]["incoming"]["payload_errors"]["edges"] =
                json!("edges[1]: field id is null (want id)");
            o["reopen"]["incoming"]["value"] = json!(null);
        },
    },
];

/// The real H0 corpus requires every control subject to be enumerated;
/// smaller test corpora run only the controls whose subject they contain.
pub const FULL_CORPUS: &str = "h0-bootstrap";

pub fn run(corpus: &Corpus, cells: &[CellRecord]) -> Vec<ControlResult> {
    let mut out = Vec::new();
    let full = corpus.manifest.corpus == FULL_CORPUS;
    for k in CONTROLS {
        let in_manifest = corpus
            .manifest
            .cells
            .iter()
            .any(|s| s.id == k.cell && s.mandatory);
        if !full && !in_manifest {
            continue;
        }
        let observed = (|| {
            let rec = cells.iter().find(|c| c.cell_id == k.cell)?;
            if rec.execution_outcome != ExecutionOutcome::Evaluated {
                return None;
            }
            let spec = corpus.manifest.cells.iter().find(|s| s.id == k.cell)?;
            let mut obs = rec.evidence.get("observation")?.clone();
            // The untampered observation must match first.
            let before = evaluate(corpus, spec, &obs)
                .into_iter()
                .find(|a| a.id == k.assertion)?;
            if !before.verdict.is_match() {
                return Some(format!("baseline already {:?}", before.verdict));
            }
            let original = obs.clone();
            (k.tamper)(&mut obs);
            // A tamper that changes nothing is a no-op, never a detection.
            if obs == original {
                return Some("no-op tamper (observation unchanged)".into());
            }
            let after = evaluate(corpus, spec, &obs)
                .into_iter()
                .find(|a| a.id == k.assertion)?;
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
    // Record-set controls (review H6): detection requires the SPECIFIC
    // diagnostic the mutation introduces, absent from the baseline. An
    // unrelated setup failure or pre-existing gap never counts.
    let stub = [ControlResult {
        id: "x".into(),
        description: String::new(),
        detected: true,
        expected: String::new(),
        observed: String::new(),
    }];
    let pick = cells.iter().find(|c| {
        c.mandatory && c.execution_outcome == ExecutionOutcome::Evaluated && c.expectation_match
    });
    for (id, description) in [
        (
            "NC-omitted-result",
            "an omitted required result is reported as that missing cell",
        ),
        (
            "NC-duplicate-result",
            "a duplicated result is reported as that duplicated cell",
        ),
    ] {
        let (expected, observed, detected) = match pick {
            None => (
                "a usable evaluated subject".to_string(),
                "no evaluated, matching mandatory cell".to_string(),
                false,
            ),
            Some(subject) => {
                let want = if id == "NC-omitted-result" {
                    format!("missing result for required cell {}", subject.cell_id)
                } else {
                    format!("2 results for cell {}", subject.cell_id)
                };
                let baseline = bootstrap_verdict(corpus, cells, &stub);
                let mut v: Vec<CellRecord> = cells.to_vec();
                if id == "NC-omitted-result" {
                    v.retain(|c| c.cell_id != subject.cell_id);
                } else {
                    v.push(subject.clone());
                }
                let mutated = bootstrap_verdict(corpus, &v, &stub);
                let introduced = mutated.exit == 2
                    && mutated.reasons.contains(&want)
                    && !baseline.reasons.contains(&want);
                (
                    format!("exit 2 with {want:?}"),
                    format!("exit {} introduced={introduced}", mutated.exit),
                    introduced,
                )
            }
        };
        out.push(ControlResult {
            id: id.into(),
            description: description.into(),
            detected,
            expected,
            observed,
        });
    }
    out
}
