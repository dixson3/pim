//! Issue 3.1 / SC3: every mandatory real-backend library cell — the 48 seed
//! live/reopen/rebuild cells, Git full-WAL, exact-stream replay on both
//! backends, the four Git schedules for P2 and X1, and the G2/X2/A8/A9
//! calibration cells — runs on actual SQLite/Git stores through pim-app and
//! core APIs, is evaluated (never skipped) and matches its oracle.

use std::collections::BTreeSet;
use std::path::Path;

use pim_regression::loader::Corpus;
use pim_regression::result::{ExecutionOutcome, SemanticStatus};
use pim_regression::scratch::Scratch;
use pim_regression::{RunOptions, run_cells_where};

fn corpus() -> Corpus {
    Corpus::load(&Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/regression")).unwrap()
}

fn is_backend_cell(s: &pim_regression::fixture::CellSpec) -> bool {
    s.surface == "library"
        && s.mandatory
        && (matches!(
            s.stage.as_str(),
            "live" | "reopen" | "rebuild" | "full-wal" | "replay-exact"
        ) || s.stage.starts_with("sync:"))
}

#[test]
fn backend_matrix_every_mandatory_backend_cell_runs_and_matches() {
    if !pim_regression::isolation::reexec_hermetic(
        "backend_matrix_every_mandatory_backend_cell_runs_and_matches",
    ) {
        return;
    }
    let c = corpus();
    let parent = tempfile::tempdir().unwrap();
    let scratch = Scratch::new(Some(parent.path())).unwrap();
    let recs = run_cells_where(&c, &scratch, &RunOptions::default(), is_backend_cell);
    let want: BTreeSet<&str> = c
        .manifest
        .cells
        .iter()
        .filter(|s| is_backend_cell(s))
        .map(|s| s.id.as_str())
        .collect();
    let got: BTreeSet<&str> = recs.iter().map(|r| r.cell_id.as_str()).collect();
    assert_eq!(want, got, "every selected cell has exactly one record");
    assert_eq!(recs.len(), want.len());
    assert!(
        want.len() >= 48 + 1 + 6 + 8 + 16,
        "floor: {} cells",
        want.len()
    );
    for r in &recs {
        assert_eq!(
            r.execution_outcome,
            ExecutionOutcome::Evaluated,
            "{}: {:?}",
            r.cell_id,
            r.reason
        );
        assert!(!r.assertions.is_empty(), "{} has assertions", r.cell_id);
        assert!(
            r.expectation_match,
            "{}: {:#?}",
            r.cell_id,
            r.assertions
                .iter()
                .filter(|a| !a.verdict.is_match())
                .collect::<Vec<_>>()
        );
        assert!(
            matches!(r.backend.as_str(), "sqlite" | "git"),
            "{}",
            r.cell_id
        );
    }
    // Two-dimensional statuses: the A9 target is accepted-unimplemented,
    // never shipped-pass, even though its cell executed.
    for b in ["sqlite", "git"] {
        let a9 = recs
            .iter()
            .find(|r| r.cell_id == format!("A9.target/{b}/library/live"))
            .unwrap();
        assert_eq!(a9.semantic_status, SemanticStatus::AcceptedUnimplemented);
    }
    // Identity modes are explicit.
    for r in &recs {
        let want = if r.stage == "replay-exact" {
            "exact-stream"
        } else {
            "logical-labels"
        };
        assert_eq!(r.identity_mode, want, "{}", r.cell_id);
    }
    drop(recs);
    scratch.close().unwrap();
    assert_eq!(
        std::fs::read_dir(parent.path()).unwrap().count(),
        0,
        "scratch removed"
    );
}

#[test]
fn backend_matrix_reopen_restores_effective_spec_and_still_refuses_invalid_writes() {
    if !pim_regression::isolation::reexec_hermetic(
        "backend_matrix_reopen_restores_effective_spec_and_still_refuses_invalid_writes",
    ) {
        return;
    }
    let c = corpus();
    let scratch = Scratch::new(None).unwrap();
    let recs = run_cells_where(&c, &scratch, &RunOptions::default(), |s| {
        s.family == "I1" && s.stage == "reopen" && s.surface == "library"
    });
    assert_eq!(recs.len(), 2);
    for r in &recs {
        let obs = &r.evidence["observation"];
        assert_eq!(
            obs["effective_binding"]["work"]["app"], "issue",
            "{}",
            r.cell_id
        );
        assert_eq!(obs["effective_binding"]["work"]["spec_attached"], true);
        for p in ["invalid_kind", "invalid_status"] {
            assert_eq!(
                obs["scopes"][p]["error"], "appspec_violation",
                "{} {p}",
                r.cell_id
            );
            assert_eq!(obs["scopes"][p]["journal_delta"], 0);
        }
        assert_eq!(obs["journal"], obs["scopes"]["after_probes"]["journal"]);
    }
}

#[test]
fn backend_matrix_git_snapshot_plus_tail_differs_from_full_wal_storage() {
    if !pim_regression::isolation::reexec_hermetic(
        "backend_matrix_git_snapshot_plus_tail_differs_from_full_wal_storage",
    ) {
        return;
    }
    let c = corpus();
    let scratch = Scratch::new(None).unwrap();
    let recs = run_cells_where(&c, &scratch, &RunOptions::default(), |s| {
        s.family == "P2" && s.backend == "git" && matches!(s.stage.as_str(), "rebuild" | "full-wal")
    });
    let snap = |stage: &str| {
        recs.iter().find(|r| r.stage == stage).unwrap().evidence["observation"]["storage"]["snapshot_refs"]["p2"].clone()
    };
    assert_eq!(snap("rebuild"), 1, "snapshot-plus-tail");
    assert_eq!(snap("full-wal"), 0, "full WAL");
    let nodes = |stage: &str| {
        recs.iter().find(|r| r.stage == stage).unwrap().evidence["observation"]["nodes"].clone()
    };
    assert_eq!(
        nodes("rebuild"),
        nodes("full-wal"),
        "both reconstructions agree"
    );
}
