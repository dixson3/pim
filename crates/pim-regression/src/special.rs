//! Non-logical cells: exact-stream replay, Git sync schedules, defect
//! companions and surface cells.

use serde_json::json;

use crate::RunOptions;
use crate::adapter::SetupError;
use crate::fixture::CellSpec;
use crate::loader::Corpus;
use crate::result::CellRecord;
use crate::runner::{base_record, evaluate, finish, setup_failed};
use crate::scratch::Scratch;

pub fn run(corpus: &Corpus, spec: &CellSpec, scratch: &Scratch, opts: &RunOptions) -> CellRecord {
    let r = base_record(corpus, spec);
    let out: Result<CellRecord, SetupError> = (|| {
        if spec.surface == "library" && spec.stage == "replay-exact" {
            let (mut obs, labels) =
                crate::replay::run(corpus, &spec.family, &spec.backend, scratch)?;
            obs["label_map"] = serde_json::to_value(&labels)?;
            let mut a = evaluate(corpus, spec, &obs);
            a.extend(crate::derived::assertions(spec, &obs, None).map_err(SetupError)?);
            return Ok(with_mode(
                finish(r.clone(), a, &obs),
                "exact-stream",
                "copied-journal replay of a captured valid stream (not transport sync)",
            ));
        }
        if spec.surface == "library"
            && let Some(sched) = spec.stage.strip_prefix("sync:")
        {
            let (mut obs, labels) = crate::sync::run(corpus, &spec.family, sched, scratch)?;
            obs["label_map"] = serde_json::to_value(&labels)?;
            let mut a = evaluate(corpus, spec, &obs);
            a.extend(crate::derived::assertions(spec, &obs, None).map_err(SetupError)?);
            return Ok(with_mode(
                finish(r.clone(), a, &obs),
                "logical-labels",
                "pim-git GitJournal::sync/push through a scratch bare remote",
            ));
        }
        if spec.surface == "library"
            && matches!(spec.stage.as_str(), "admission" | "decode" | "recovery")
        {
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
        Err(SetupError(format!(
            "no adapter for stage {} / surface {}",
            spec.stage, spec.surface
        )))
    })();
    out.unwrap_or_else(|e| setup_failed(r, &e))
}

fn with_mode(mut r: CellRecord, mode: &str, api: &str) -> CellRecord {
    r.identity_mode = mode.into();
    r.evidence["api"] = json!(api);
    r
}
