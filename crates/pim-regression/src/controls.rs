//! Runtime harness negative controls (filled in by Issue 3.2).

use crate::loader::Corpus;
use crate::result::{CellRecord, ControlResult};

pub fn run(_corpus: &Corpus, _cells: &[CellRecord]) -> Vec<ControlResult> {
    Vec::new()
}
