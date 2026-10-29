//! Non-logical cells: exact-stream replay, Git sync schedules, defect
//! companions and surface cells.

use serde_json::{Value, json};

use crate::RunOptions;
use crate::adapter::{Labels, SetupError};
use crate::fixture::CellSpec;
use crate::loader::Corpus;
use crate::oracle::Verdict;
use crate::result::{AssertionResult, CellRecord};
use crate::runner::{base_record, evaluate, finish, setup_failed};
use crate::scratch::Scratch;

pub fn run(corpus: &Corpus, spec: &CellSpec, scratch: &Scratch, opts: &RunOptions) -> CellRecord {
    let r = base_record(corpus, spec);
    let out: Result<CellRecord, SetupError> = (|| {
        if spec.surface == "library" && spec.stage == "replay-exact" {
            let (obs, labels) = crate::replay::run(corpus, &spec.family, &spec.backend, scratch)?;
            let mut a = evaluate(corpus, spec, &obs, None);
            a.extend(synth(&spec.family, "exact", crate::replay::exact_checks(&obs)));
            return Ok(with_mode(finish(r.clone(), a, &obs), "exact-stream", &labels, "copied-journal replay of a captured valid stream (not transport sync)"));
        }
        if spec.surface == "library"
            && let Some(sched) = spec.stage.strip_prefix("sync:")
        {
            let (obs, labels) = crate::sync::run(corpus, &spec.family, sched, scratch)?;
            let mut a = evaluate(corpus, spec, &obs, None);
            a.extend(synth(&spec.family, &format!("sync.{sched}"), crate::sync::checks(&obs)));
            return Ok(with_mode(finish(r.clone(), a, &obs), "logical-labels", &labels, "pim-git GitJournal::sync/push through a scratch bare remote"));
        }
        if spec.surface == "library" && matches!(spec.stage.as_str(), "admission" | "decode" | "recovery") {
            return crate::defects::run(corpus, spec, scratch).map(|(obs, a)| {
                let mut rec = finish(r.clone(), a, &obs);
                rec.identity_mode = "injected-raw".into();
                rec.evidence["api"] = json!("real backend open/replay on a scratch copy after hand-injection (crate::defects)");
                rec
            });
        }
        if matches!(spec.surface.as_str(), "cli" | "rust-facade") {
            return crate::surface::run(corpus, spec, scratch, opts, r.clone());
        }
        Err(SetupError(format!("no adapter for stage {} / surface {}", spec.stage, spec.surface)))
    })();
    out.unwrap_or_else(|e| setup_failed(r, &e))
}

fn with_mode(mut r: CellRecord, mode: &str, labels: &Labels, api: &str) -> CellRecord {
    r.identity_mode = mode.into();
    r.label_map = Some(serde_json::to_value(labels).unwrap_or(Value::Null));
    r.evidence["api"] = json!(api);
    r
}

/// Turn named boolean checks into accepted-P2 assertions.
pub fn synth(family: &str, group: &str, checks: Vec<(String, String, bool)>) -> Vec<AssertionResult> {
    checks
        .into_iter()
        .map(|(id, description, ok)| AssertionResult {
            id: format!("{family}.{group}.{id}"),
            authority: crate::fixture::Authority::Accepted,
            source: vec!["accepted P2 reload/identity boundary; design/corpus-contract.md mandatory floor".into()],
            description,
            expect: crate::fixture::Expectation::Pass,
            verdict: if ok { Verdict::ShippedPass } else { Verdict::UnexpectedFailure },
            owner: None,
        })
        .collect()
}
