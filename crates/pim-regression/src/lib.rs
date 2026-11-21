//! `pim-regression`: the non-published H0 regression harness.
//!
//! * [`fixture`] — strict manifest/fixture/oracle schemas;
//! * [`loader`] — corpus admission before any store side effect;
//! * [`oracle`] — check evaluation over real observations;
//! * [`adapter`] — the real `pim-app`/core library adapter;
//! * [`runner`] — stage execution and per-cell classification;
//! * [`result`] — report, bootstrap verdict and fail-closed certifier;
//! * [`ladybug`] — native LadybugDB loaders and native-vs-reference parity.
//!
//! Production crates are consumed, never changed. Expected behavior comes
//! from the corpus oracles, never from the implementation under test.

pub mod adapter;
pub mod adversarial;
pub mod authority_fixture;
pub mod controls;
pub mod defects;
pub mod derived;
pub mod evidence;
pub mod fixture;
pub mod isolation;
pub mod ladybug;
pub mod legacy_sqlite;
pub mod loader;
pub mod oracle;
pub mod replay;
pub mod result;
pub mod retired;
pub mod runner;
pub mod scratch;
pub mod special;
pub mod surface;
pub mod sync;

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use crate::fixture::{CellPlan, CellSpec};
use crate::loader::Corpus;
use crate::result::*;
use crate::scratch::Scratch;

/// Options for one bootstrap run.
#[derive(Clone, Debug, Default)]
pub struct RunOptions {
    /// Code revision recorded in the report (from `git rev-parse HEAD`).
    pub code_revision: String,
    /// Parent for the scratch root (tests); default: system temp dir.
    pub scratch_parent: Option<PathBuf>,
    /// The real `pim` executable, for `cli` surface cells.
    pub pim_bin: Option<PathBuf>,
    /// Captured output of the retained pim-node facade selector
    /// (`cargo test --locked -p pim-node --test roundtrip --test
    /// verbs_roundtrip --test app_verbs`), for `rust-facade` cells.
    pub facade_receipt: Option<PathBuf>,
}

/// Admit the corpus, run every cell, classify, and judge the bootstrap.
pub fn bootstrap(corpus_root: &Path, opts: &RunOptions) -> Result<Report, String> {
    // Admission first: nothing is created if the corpus is refused.
    let corpus = Corpus::load(corpus_root).map_err(|e| e.to_string())?;
    // Ambient Git overrides are refused before any scratch/store exists.
    isolation::check()?;
    let scratch =
        Scratch::new(opts.scratch_parent.as_deref()).map_err(|e| format!("scratch: {e}"))?;
    let cells = run_cells(&corpus, &scratch, opts);
    let controls = runner_controls(&corpus, &cells);
    let totals = totals(&corpus, &cells);
    let bootstrap = bootstrap_verdict(&corpus, &cells, &controls);
    let report = Report {
        schema: REPORT_SCHEMA.into(),
        run: RunMeta {
            code_revision: opts.code_revision.clone(),
            corpus_digest: corpus.corpus_digest.clone(),
            manifest_sha256: corpus.manifest_sha256.clone(),
            harness: format!("pim-regression {}", env!("CARGO_PKG_VERSION")),
            synthetic: false,
        },
        cells,
        negative_controls: controls,
        totals,
        bootstrap,
    };
    scratch
        .close()
        .map_err(|e| format!("scratch cleanup: {e}"))?;
    Ok(report)
}

fn runner_controls(corpus: &Corpus, cells: &[CellRecord]) -> Vec<ControlResult> {
    controls::run(corpus, cells)
}

/// Run every manifest cell exactly once.
pub fn run_cells(corpus: &Corpus, scratch: &Scratch, opts: &RunOptions) -> Vec<CellRecord> {
    run_cells_where(corpus, scratch, opts, |_| true)
}

/// Run the manifest cells selected by `pick` (tests; bootstrap runs all).
pub fn run_cells_where(
    corpus: &Corpus,
    scratch: &Scratch,
    opts: &RunOptions,
    pick: impl Fn(&CellSpec) -> bool,
) -> Vec<CellRecord> {
    let mut out: Vec<CellRecord> = Vec::new();
    if let Err(e) = isolation::check() {
        // Nothing runs: every selected cell is an infrastructure failure.
        return corpus
            .manifest
            .cells
            .iter()
            .filter(|s| pick(s))
            .map(|s| {
                runner::setup_failed(
                    runner::base_record(corpus, s),
                    &adapter::SetupError(e.clone()),
                )
            })
            .collect();
    }
    let mut logical: BTreeMap<(String, String), Vec<&CellSpec>> = BTreeMap::new();
    let mut other: Vec<&CellSpec> = Vec::new();
    for spec in corpus.manifest.cells.iter().filter(|s| pick(s)) {
        if retired::is_retired(&spec.id) {
            out.push(retired::record(corpus, spec));
        } else if spec.plan != CellPlan::Evaluate {
            out.push(runner::not_run_record(corpus, spec));
        } else if spec.surface == "library"
            && matches!(
                spec.stage.as_str(),
                "live" | "reopen" | "rebuild" | "full-wal"
            )
        {
            logical
                .entry((spec.family.clone(), spec.backend.clone()))
                .or_default()
                .push(spec);
        } else {
            other.push(spec);
        }
    }
    for ((family, backend), specs) in &logical {
        let run = match corpus.fixtures.get(family) {
            None => Err(adapter::SetupError(format!(
                "family {family} has no fixture"
            ))),
            Some((fx, _)) => {
                let full = specs.iter().any(|s| s.stage == "full-wal");
                runner::run_logical(fx, backend, scratch, full)
            }
        };
        out.extend(runner::logical_records(corpus, &run, specs));
    }
    for spec in other {
        out.push(special::run(corpus, spec, scratch, opts));
    }
    // The producer holds itself to the certifier's evidence rules: an
    // incomplete or inconsistent observation is a harness setup error.
    for r in &mut out {
        if r.execution_outcome != ExecutionOutcome::Evaluated {
            continue;
        }
        let Some(spec) = corpus.manifest.cells.iter().find(|s| s.id == r.cell_id) else {
            continue;
        };
        let Some(obs) = r.evidence.get("observation").cloned() else {
            continue;
        };
        if let Err(e) = evidence::check(corpus, spec, &obs) {
            *r = runner::setup_failed(runner::base_record(corpus, spec), &adapter::SetupError(e));
        }
    }
    // Stable order = manifest order.
    let order: BTreeMap<&str, usize> = corpus
        .manifest
        .cells
        .iter()
        .enumerate()
        .map(|(i, c)| (c.id.as_str(), i))
        .collect();
    out.sort_by_key(|r| order.get(r.cell_id.as_str()).copied().unwrap_or(usize::MAX));
    out
}
