//! Historical product-surface cells retired by plan `ladybugdb-option-b`
//! (step `defaults-retirement`).
//!
//! SQLite was removed from every shipped product surface: the `pim` CLI,
//! `pim-app` and the Node/Python facades refuse every `sqlite:` locator
//! unchanged. The four H0 cells below observed SQLite *through a product
//! surface* (the real CLI on a `sqlite:` store, and the `rust-facade`
//! receipt's `verbs_roundtrip_sqlite` test). Their historical oracles
//! cannot be satisfied by the current product without forging evidence, so
//! the harness records each as `not-run` with [`REASON`] instead of
//! evaluating it. The corpus (manifest, fixtures, oracles) is unchanged.
//!
//! This registry is closed and exact: only these cell ids, only with this
//! reason, are accepted as not-run by the bootstrap verdict. A certifier
//! profile that contains one of them still refuses (they are not evidence).
//! Library-level SQLite cells keep running on the harness-only
//! [`crate::legacy_sqlite`] reference journal; the product's refusal of
//! SQLite is tested by the `defaults_retirement` target.

use serde_json::json;

use crate::fixture::CellSpec;
use crate::loader::Corpus;
use crate::result::{CellRecord, ExecutionOutcome, SemanticStatus};

/// The retired cell ids (exact).
pub const CELLS: &[&str] = &[
    "I1.main/sqlite/cli/reopen",
    "G1.main/sqlite/cli/reopen",
    "P1.main/sqlite/cli/reopen",
    "RF.main/sqlite/rust-facade/suite",
];

/// The only reason a retired cell may carry.
pub const REASON: &str = "retired: SQLite was removed from every shipped product surface by plan \
ladybugdb-option-b (step defaults-retirement); the product refuses sqlite: locators unchanged, so \
this historical product-surface SQLite cell cannot be evaluated without forging evidence. \
Library-level SQLite cells still run on the harness-only legacy_sqlite reference journal; the \
refusal is tested by pim-regression --test defaults_retirement.";

/// True if `cell_id` is a retired cell.
pub fn is_retired(cell_id: &str) -> bool {
    CELLS.contains(&cell_id)
}

/// True if `rec` is exactly a retired cell's not-run record.
pub fn is_retired_record(rec: &CellRecord) -> bool {
    is_retired(&rec.cell_id)
        && rec.execution_outcome == ExecutionOutcome::NotRun
        && rec.semantic_status == SemanticStatus::NotRun
        && rec.reason.as_deref() == Some(REASON)
        && rec.assertions.is_empty()
}

/// The not-run record of a retired cell.
pub fn record(corpus: &Corpus, spec: &CellSpec) -> CellRecord {
    let mut r = crate::runner::base_record(corpus, spec);
    r.execution_outcome = ExecutionOutcome::NotRun;
    r.semantic_status = SemanticStatus::NotRun;
    r.reason = Some(REASON.to_string());
    r.evidence = json!({
        "retired_by": "ladybugdb-option-b/defaults-retirement",
        "historical_status": spec.historical_status,
        "current_observation": null,
    });
    r
}
