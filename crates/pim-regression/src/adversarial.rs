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

/// Run every probe against `report` for `profile`.
pub fn probes(corpus: &Corpus, report: &Report, profile: &str, rev: &str) -> Vec<Probe> {
    let ids: Vec<String> = corpus
        .manifest
        .profiles
        .iter()
        .find(|p| p.name == profile)
        .map(|p| p.cells.clone())
        .unwrap_or_default();
    let mut variants: Vec<(&str, Box<dyn Fn(&mut Report)>)> = vec![
        ("reviewer-1: empty assertion sets relabelled shipped-pass", Box::new(|r: &mut Report| {
            for c in r.cells.iter_mut().filter(|c| ids.contains(&c.cell_id)) {
                c.assertions.clear();
                c.semantic_status = SemanticStatus::ShippedPass;
                c.expectation_match = true;
            }
        })),
        ("reviewer-2: verdicts forged to pass, observation removed", Box::new(|r: &mut Report| {
            forge_pass(r, &ids);
            for c in r.cells.iter_mut().filter(|c| ids.contains(&c.cell_id)) {
                c.evidence.as_object_mut().map(|m| m.remove("observation"));
            }
        })),
        ("reviewer-3: invented assertion ids with real defect observations", Box::new(|r: &mut Report| {
            forge_pass(r, &ids);
            for c in r.cells.iter_mut().filter(|c| ids.contains(&c.cell_id)) {
                for a in &mut c.assertions {
                    a.id = "made-up".into();
                }
            }
        })),
        ("verdicts forged to pass, observation kept", Box::new(|r: &mut Report| forge_pass(r, &ids))),
        ("duplicated assertion", Box::new(|r: &mut Report| {
            for c in r.cells.iter_mut().filter(|c| ids.contains(&c.cell_id)) {
                if let Some(a) = c.assertions.first().cloned() {
                    c.assertions.push(a);
                }
            }
        })),
        ("observation edited, digest kept", Box::new(|r: &mut Report| {
            for c in r.cells.iter_mut().filter(|c| ids.contains(&c.cell_id)) {
                c.evidence["observation"]["@forged"] = json!(true);
            }
        })),
        ("observation edited to look correct and re-digested", Box::new(|r: &mut Report| {
            for c in r.cells.iter_mut().filter(|c| ids.contains(&c.cell_id)) {
                let o = &mut c.evidence["observation"];
                for (k, v) in [("refused", json!(true)), ("target_unchanged", json!(true)), ("identity_preserved", json!(true)), ("replay_ok", json!(true)), ("replay_equals_full_wal", json!(true))] {
                    if o.get(k).is_some() {
                        o[k] = v;
                    }
                }
                c.observation_sha256 = Some(crate::runner::observation_sha256(o));
            }
        })),
        ("record metadata changed", Box::new(|r: &mut Report| {
            for c in r.cells.iter_mut().filter(|c| ids.contains(&c.cell_id)) {
                c.backend = "none".into();
            }
        })),
        ("stale oracle digest in record", Box::new(|r: &mut Report| {
            for c in r.cells.iter_mut().filter(|c| ids.contains(&c.cell_id)) {
                c.oracle_sha256 = Some("0".repeat(64));
            }
        })),
        ("selected record omitted", Box::new(|r: &mut Report| r.cells.retain(|c| !ids.contains(&c.cell_id)))),
        ("selected record duplicated", Box::new(|r: &mut Report| {
            let d: Vec<_> = r.cells.iter().filter(|c| ids.contains(&c.cell_id)).cloned().collect();
            r.cells.extend(d);
        })),
        ("unselected mandatory cell turned into a setup error, bootstrap summary kept", Box::new(|r: &mut Report| {
            if let Some(c) = r.cells.iter_mut().find(|c| c.mandatory && !ids.contains(&c.cell_id)) {
                c.execution_outcome = crate::result::ExecutionOutcome::SetupError;
                c.reason = Some("forged".into());
            }
        })),
        ("negative control relabelled", Box::new(|r: &mut Report| {
            if let Some(k) = r.negative_controls.first_mut() {
                k.observed = "forged".into();
            }
        })),
        ("report marked synthetic", Box::new(|r: &mut Report| r.run.synthetic = true)),
    ];
    let mut out = vec![{
        let v = certify(corpus, report, profile, rev, false);
        Probe { name: "original report".into(), expected_exit: -1, exit: v.exit, first_reason: v.reasons.first().cloned() }
    }];
    let original_exit = out[0].exit;
    for (name, f) in variants.drain(..) {
        let mut r = report.clone();
        f(&mut r);
        let v = certify(corpus, &r, profile, rev, false);
        // A "forgery" identical to the original (e.g. forcing pass on cells
        // that already pass) is not a forgery: it must certify as before.
        let (name, expected_exit) = if &r == report { (format!("{name} (no-op for this profile)"), original_exit) } else { (name.to_string(), 2) };
        out.push(Probe { name, expected_exit, exit: v.exit, first_reason: v.reasons.first().cloned() });
    }
    out
}
