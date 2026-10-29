//! Non-logical cells: exact-stream replay, Git sync schedules, defect
//! companions and surface cells. Each lives in its own module.

use crate::RunOptions;
use crate::adapter::SetupError;
use crate::fixture::CellSpec;
use crate::loader::Corpus;
use crate::result::CellRecord;
use crate::runner::{base_record, setup_failed};
use crate::scratch::Scratch;

pub fn run(corpus: &Corpus, spec: &CellSpec, _scratch: &Scratch, _opts: &RunOptions) -> CellRecord {
    let r = base_record(corpus, spec);
    setup_failed(r, &SetupError(format!("no adapter for stage {} / surface {}", spec.stage, spec.surface)))
}
