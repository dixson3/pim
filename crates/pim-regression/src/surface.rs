//! CLI and rust-facade surface cells (Issue 4.1).

use crate::RunOptions;
use crate::adapter::SetupError;
use crate::fixture::CellSpec;
use crate::loader::Corpus;
use crate::result::CellRecord;
use crate::scratch::Scratch;

pub fn run(_c: &Corpus, spec: &CellSpec, _s: &Scratch, _o: &RunOptions, _r: CellRecord) -> Result<CellRecord, SetupError> {
    Err(SetupError(format!("surface {} not implemented yet", spec.surface)))
}
