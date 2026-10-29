//! Defect companions (Issue 3.2).

use serde_json::Value;

use crate::adapter::SetupError;
use crate::fixture::CellSpec;
use crate::loader::Corpus;
use crate::result::AssertionResult;
use crate::scratch::Scratch;

pub fn run(_corpus: &Corpus, spec: &CellSpec, _scratch: &Scratch) -> Result<(Value, Vec<AssertionResult>), SetupError> {
    Err(SetupError(format!("defect companion for {} not implemented yet", spec.family)))
}
