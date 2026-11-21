//! Adversarial certifier probes (review H1). Each probe forges a real
//! report in memory — never on disk — and certifies it on the REAL path
//! (`allow_synthetic = false`). Every forgery must be refused as unusable
//! evidence (exit 2). The first three probes are the reviewers' exact
//! counterexamples.

use serde_json::json;

use crate::loader::Corpus;
use crate::oracle::Verdict;
use crate::result::{Report, SemanticStatus, certify};

#[derive(Clone, Debug, serde::Serialize)]
pub struct Probe {
    pub name: String,
    pub expected_exit: i32,
    pub exit: i32,
    pub first_reason: Option<String>,
}

fn forge_pass(r: &mut Report, ids: &[String]) {
    for c in r.cells.iter_mut().filter(|c| ids.contains(&c.cell_id)) {
        for a in &mut c.assertions {
            a.verdict = Verdict::ShippedPass;
        }
        c.semantic_status = SemanticStatus::ShippedPass;
        c.expectation_match = true;
    }
}

/// Edit one cell's observation and re-digest it consistently, so a refusal
/// must come from the evidence rules, not from a digest mismatch.
fn edit_obs(r: &mut Report, cell: &str, f: impl Fn(&mut serde_json::Value)) {
    if let Some(c) = r.cells.iter_mut().find(|c| c.cell_id == cell) {
        let o = &mut c.evidence["observation"];
        f(o);
        c.observation_sha256 = Some(crate::runner::observation_sha256(o));
        if c.label_map.is_some() && c.evidence["observation"].get("label_map").is_none() {
            c.label_map = None;
        }
    }
}

/// Round-2 residual H1: malformed-but-re-digested evidence in NON-selected
/// cells must make the whole report unusable (2), whatever the profile.
fn round2(r: &Report, name: &str) -> Option<Report> {
    let mut r = r.clone();
    let rpr = "P2.main/git/library/sync:rejected-push-retry";
    let n1 = "N1.main/sqlite/library/live";
    let p1x = "P1.main/sqlite/library/replay-exact";
    // The SQLite CLI cells are retired (`crate::retired`); the Git CLI cell
    // carries the same observation shape.
    let i1c = "I1.main/git/cli/reopen";
    match name {
        "r2: sync schedule relabelled and rejection assertion deleted" => {
            edit_obs(&mut r, rpr, |o| {
                o["sync"]["schedule"] = json!("a-then-b");
                o["sync"]["rejected_push"] = json!(false);
            });
            let c = r.cells.iter_mut().find(|c| c.cell_id == rpr)?;
            c.assertions
                .retain(|a| !a.id.ends_with("push-rejected-then-retried"));
        }
        "r2: sync operations trace deleted" => edit_obs(&mut r, rpr, |o| {
            o["sync"].as_object_mut().map(|m| m.remove("operations"));
        }),
        "r2: sync operations trace reordered" => edit_obs(&mut r, rpr, |o| {
            if let Some(a) = o["sync"]["operations"].as_array_mut() {
                a.swap(0, 2);
            }
        }),
        "r2: fixture step scope deleted" => edit_obs(&mut r, n1, |o| {
            o["scopes"].as_object_mut().map(|m| m.remove("a"));
        }),
        "r2: failed step recorded with expectation_met=true" => edit_obs(&mut r, n1, |o| {
            o["scopes"]["a"]["ok"] = json!(false);
            o["scopes"]["a"]["error"] = json!("conflict");
            o["scopes"]["a"]["journal_delta"] = json!(0);
        }),
        "r2: contradictory step (ok=true with an error)" => edit_obs(&mut r, n1, |o| {
            o["scopes"]["a"]["error"] = json!("conflict")
        }),
        "r2: exact-stream digest wrong" => edit_obs(&mut r, p1x, |o| {
            o["exact"]["stream_sha256"] = json!("0".repeat(64))
        }),
        "r2: exact-stream digests missing" => edit_obs(&mut r, p1x, |o| {
            let m = o["exact"].as_object_mut().unwrap();
            m.remove("stream_sha256");
            m.remove("replayed_sha256");
        }),
        "r2: exact-stream identity flag flipped" => edit_obs(&mut r, p1x, |o| {
            o["exact"]["iotas_identical"] = json!(false)
        }),
        "r2: label map removed" => edit_obs(&mut r, n1, |o| {
            o.as_object_mut().map(|m| m.remove("label_map"));
        }),
        "r2: label map with an invented label" => edit_obs(&mut r, n1, |o| {
            o["label_map"]["nodes"]["zz"] = json!("ab".repeat(32))
        }),
        "r2: label id not an id" => edit_obs(&mut r, n1, |o| {
            o["label_map"]["nodes"]["a"] = json!("not-an-id")
        }),
        "r2: CLI invocation removed" => edit_obs(&mut r, i1c, |o| {
            o["reopen"].as_object_mut().map(|m| m.remove("ready"));
        }),
        "r2: CLI payload types contradict keys" => edit_obs(&mut r, i1c, |o| {
            o["load"]["claim"]["data_types"]
                .as_object_mut()
                .map(|m| m.remove("node"));
        }),
        _ => return None,
    }
    Some(r)
}

pub const ROUND2: &[&str] = &[
    "r2: sync schedule relabelled and rejection assertion deleted",
    "r2: sync operations trace deleted",
    "r2: sync operations trace reordered",
    "r2: fixture step scope deleted",
    "r2: failed step recorded with expectation_met=true",
    "r2: contradictory step (ok=true with an error)",
    "r2: exact-stream digest wrong",
    "r2: exact-stream digests missing",
    "r2: exact-stream identity flag flipped",
    "r2: label map removed",
    "r2: label map with an invented label",
    "r2: label id not an id",
    "r2: CLI invocation removed",
    "r2: CLI payload types contradict keys",
];

const D17: &str = "D17.main/sqlite/library/admission";
const D18: &str = "D18.main/sqlite/library/admission";
const D21: &str = "D21.main/sqlite/library/decode";

/// Change the first recorded post-state digest (a real byte change claim).
fn bump_post(o: &mut serde_json::Value) {
    if let Some(m) = o["post"]["files"].as_object_mut()
        && let Some(v) = m.values_mut().next()
    {
        *v = json!("f".repeat(64));
    }
}

/// Re-derive one record and the whole-report summary honestly from an
/// edited observation, exactly as a genuine run would have recorded it.
fn recompute(corpus: &Corpus, r: &mut Report, cell: &str) -> Option<()> {
    let spec = corpus.manifest.cells.iter().find(|s| s.id == cell)?;
    let c = r.cells.iter_mut().find(|c| c.cell_id == cell)?;
    let obs = c.evidence.get("observation")?.clone();
    let a = crate::runner::evaluate(corpus, spec, &obs);
    let mut n = crate::runner::finish(crate::runner::base_record(corpus, spec), a, &obs);
    n.identity_mode = c.identity_mode.clone();
    n.evidence["api"] = c.evidence["api"].clone();
    *c = n;
    r.negative_controls = crate::controls::run(corpus, &r.cells);
    r.totals = crate::result::totals(corpus, &r.cells);
    r.bootstrap = crate::result::bootstrap_verdict(corpus, &r.cells, &r.negative_controls);
    Some(())
}

/// plan-013 C7 probes on the repaired cells, when present in the report.
/// `contradiction:` edits are re-digested but internally inconsistent and
/// must be unusable (2). `regression:` edits are consistent semantic
/// regressions with honestly recomputed records/summary and must be
/// observed nonconformance (1), not unusable evidence.
fn repaired(corpus: &Corpus, r: &Report, name: &str) -> Option<(Report, i32)> {
    let has = |id: &str| {
        r.cells
            .iter()
            .any(|c| c.cell_id == id && c.evidence.get("observation").is_some())
    };
    let mut r = r.clone();
    let exit = match name {
        "contradiction: D17 post digest changed, target_unchanged kept true" if has(D17) => {
            edit_obs(&mut r, D17, bump_post);
            2
        }
        "contradiction: D18 version row counted present, claimed absent" if has(D18) => {
            edit_obs(&mut r, D18, |o| o["version_rows_after"] = json!(1));
            2
        }
        "contradiction: D21 refused yet a decoded identity recorded" if has(D21) => {
            edit_obs(&mut r, D21, |o| {
                o["derived_after_decode"] = o["stored_target"].clone()
            });
            2
        }
        "contradiction: D21 post digest changed, protected_unchanged kept true" if has(D21) => {
            edit_obs(&mut r, D21, bump_post);
            2
        }
        "regression: D17 consistently modified before refusal" if has(D17) => {
            edit_obs(&mut r, D17, |o| {
                bump_post(o);
                o["target_unchanged"] = json!(false);
            });
            recompute(corpus, &mut r, D17)?;
            1
        }
        "regression: D18 consistently adopted and stamped" if has(D18) => {
            edit_obs(&mut r, D18, |o| {
                bump_post(o);
                o["refused"] = json!(false);
                o["error_code"] = json!(null);
                o["error_message"] = json!(null);
                o["target_unchanged"] = json!(false);
                o["version_rows_after"] = json!(1);
                o["version_row_absent_after"] = json!(false);
            });
            recompute(corpus, &mut r, D18)?;
            1
        }
        "regression: D21 consistently accepted with identity loss" if has(D21) => {
            edit_obs(&mut r, D21, |o| {
                o["refused"] = json!(false);
                o["refusal_phase"] = json!(null);
                o["error_code"] = json!(null);
                o["error_message"] = json!(null);
                o["derived_after_decode"] = json!("1".repeat(64));
                o["identity_preserved"] = json!(false);
            });
            recompute(corpus, &mut r, D21)?;
            1
        }
        _ => return None,
    };
    Some((r, exit))
}

pub const REPAIRED: &[&str] = &[
    "contradiction: D17 post digest changed, target_unchanged kept true",
    "contradiction: D18 version row counted present, claimed absent",
    "contradiction: D21 refused yet a decoded identity recorded",
    "contradiction: D21 post digest changed, protected_unchanged kept true",
    "regression: D17 consistently modified before refusal",
    "regression: D18 consistently adopted and stamped",
    "regression: D21 consistently accepted with identity loss",
];

/// Run every probe against `report` for `profile`.
/// A labelled in-memory tamper applied to a copy of the report before re-certification.
type Variant<'a> = (&'a str, Box<dyn Fn(&mut Report) + 'a>);

pub fn probes(corpus: &Corpus, report: &Report, profile: &str, rev: &str) -> Vec<Probe> {
    let ids: Vec<String> = corpus
        .manifest
        .profiles
        .iter()
        .find(|p| p.name == profile)
        .map(|p| p.cells.clone())
        .unwrap_or_default();
    let mut variants: Vec<Variant<'_>> = vec![
        (
            "reviewer-1: empty assertion sets relabelled shipped-pass",
            Box::new(|r: &mut Report| {
                for c in r.cells.iter_mut().filter(|c| ids.contains(&c.cell_id)) {
                    c.assertions.clear();
                    c.semantic_status = SemanticStatus::ShippedPass;
                    c.expectation_match = true;
                }
            }),
        ),
        (
            "reviewer-2: verdicts forged to pass, observation removed",
            Box::new(|r: &mut Report| {
                forge_pass(r, &ids);
                for c in r.cells.iter_mut().filter(|c| ids.contains(&c.cell_id)) {
                    c.evidence.as_object_mut().map(|m| m.remove("observation"));
                }
            }),
        ),
        (
            "reviewer-3: invented assertion ids with real defect observations",
            Box::new(|r: &mut Report| {
                forge_pass(r, &ids);
                for c in r.cells.iter_mut().filter(|c| ids.contains(&c.cell_id)) {
                    for a in &mut c.assertions {
                        a.id = "made-up".into();
                    }
                }
            }),
        ),
        (
            "verdicts forged to pass, observation kept",
            Box::new(|r: &mut Report| forge_pass(r, &ids)),
        ),
        (
            "duplicated assertion",
            Box::new(|r: &mut Report| {
                for c in r.cells.iter_mut().filter(|c| ids.contains(&c.cell_id)) {
                    if let Some(a) = c.assertions.first().cloned() {
                        c.assertions.push(a);
                    }
                }
            }),
        ),
        (
            "observation edited, digest kept",
            Box::new(|r: &mut Report| {
                for c in r.cells.iter_mut().filter(|c| ids.contains(&c.cell_id)) {
                    c.evidence["observation"]["@forged"] = json!(true);
                }
            }),
        ),
        (
            "observation edited to look correct and re-digested",
            Box::new(|r: &mut Report| {
                for c in r.cells.iter_mut().filter(|c| ids.contains(&c.cell_id)) {
                    let o = &mut c.evidence["observation"];
                    for (k, v) in [
                        ("refused", json!(true)),
                        ("target_unchanged", json!(true)),
                        ("identity_preserved", json!(true)),
                        ("replay_ok", json!(true)),
                        ("replay_equals_full_wal", json!(true)),
                    ] {
                        if o.get(k).is_some() {
                            o[k] = v;
                        }
                    }
                    c.observation_sha256 = Some(crate::runner::observation_sha256(o));
                }
            }),
        ),
        (
            "record metadata changed",
            Box::new(|r: &mut Report| {
                for c in r.cells.iter_mut().filter(|c| ids.contains(&c.cell_id)) {
                    c.backend = "none".into();
                }
            }),
        ),
        (
            "stale oracle digest in record",
            Box::new(|r: &mut Report| {
                for c in r.cells.iter_mut().filter(|c| ids.contains(&c.cell_id)) {
                    c.oracle_sha256 = Some("0".repeat(64));
                }
            }),
        ),
        (
            "selected record omitted",
            Box::new(|r: &mut Report| r.cells.retain(|c| !ids.contains(&c.cell_id))),
        ),
        (
            "selected record duplicated",
            Box::new(|r: &mut Report| {
                let d: Vec<_> = r
                    .cells
                    .iter()
                    .filter(|c| ids.contains(&c.cell_id))
                    .cloned()
                    .collect();
                r.cells.extend(d);
            }),
        ),
        (
            "unselected mandatory cell turned into a setup error, bootstrap summary kept",
            Box::new(|r: &mut Report| {
                if let Some(c) = r
                    .cells
                    .iter_mut()
                    .find(|c| c.mandatory && !ids.contains(&c.cell_id))
                {
                    c.execution_outcome = crate::result::ExecutionOutcome::SetupError;
                    c.reason = Some("forged".into());
                }
            }),
        ),
        (
            "negative control relabelled",
            Box::new(|r: &mut Report| {
                if let Some(k) = r.negative_controls.first_mut() {
                    k.observed = "forged".into();
                }
            }),
        ),
        (
            "report marked synthetic",
            Box::new(|r: &mut Report| r.run.synthetic = true),
        ),
    ];
    let mut out = vec![{
        let v = certify(corpus, report, profile, rev, false);
        Probe {
            name: "original report".into(),
            expected_exit: -1,
            exit: v.exit,
            first_reason: v.reasons.first().cloned(),
        }
    }];
    let original_exit = out[0].exit;
    for name in ROUND2 {
        // Probes whose subject cell is not in this report are not run.
        let Some(r) = round2(report, name) else {
            continue;
        };
        if &r == report {
            continue;
        }
        let v = certify(corpus, &r, profile, rev, false);
        out.push(Probe {
            name: (*name).into(),
            expected_exit: 2,
            exit: v.exit,
            first_reason: v.reasons.first().cloned(),
        });
    }
    for name in REPAIRED {
        // Probes whose subject cell is not in this report are not run; an
        // edit that leaves the report unchanged is not a forgery.
        let Some((r, expected_exit)) = repaired(corpus, report, name) else {
            continue;
        };
        if &r == report {
            continue;
        }
        let v = certify(corpus, &r, profile, rev, false);
        out.push(Probe {
            name: (*name).into(),
            expected_exit,
            exit: v.exit,
            first_reason: v.reasons.first().cloned(),
        });
    }
    for (name, f) in variants.drain(..) {
        let mut r = report.clone();
        f(&mut r);
        let v = certify(corpus, &r, profile, rev, false);
        // A "forgery" identical to the original (e.g. forcing pass on cells
        // that already pass) is not a forgery: it must certify as before.
        let (name, expected_exit) = if &r == report {
            (format!("{name} (no-op for this profile)"), original_exit)
        } else {
            (name.to_string(), 2)
        };
        out.push(Probe {
            name,
            expected_exit,
            exit: v.exit,
            first_reason: v.reasons.first().cloned(),
        });
    }
    out
}
