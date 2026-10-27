---
type: Evidence
okf_spec: OKF-PLAN
description: 'How plan-009 probes are isolated from production code, real stores, the network and installed tools; what is measured versus inferred.'
---
# Isolation of plan-009 probes

Machine-readable values are in `evidence/baseline.json` → `isolation`, `commands` and
`production_drift_vs_head`. This file explains them. Paths are bundle-root relative unless they
start with `<cache>` (default `$HOME/.cache/pim-plan009`) or `<repo>`.

## Pinned baseline

- **Baseline commit:** `30052b3fd30d9330b713be60cd40e36a5f76acf7` (plan-008 accepted lifecycle
  decisions). Execution worktree branch `plan-009-james-dixson-5e14fc-execute` was cut from `main`
  at `7fd4065`; each full run records the bundle head it ran from (`bundle_head`).
- **Drift disclosure (measured):** `git diff --stat <base> <head> -- crates Cargo.toml Cargo.lock apps`
  is empty, so production code at the execution head equals the baseline. run.sh re-measures this
  on every full run and records the result; a non-empty value would be reported, never silently
  tested.
- **Export, not checkout:** run.sh writes `git archive <base> Cargo.toml Cargo.lock
  rust-toolchain.toml apps crates` into `<cache>/src-30052b3`, copies the bundle's probe sources
  (`probes/baseline/*.rs` and the archived `findings/exp-001-probe.rs`) into that disposable tree's
  `tests/` directories, and builds with `CARGO_TARGET_DIR=<cache>/target`. The repository working
  tree, production crates and Cargo files are never edited.

## Measured invariants (full mode)

| Invariant | Mechanism | Recorded result |
| :-- | :-- | :-- |
| No network during probes | macOS `sandbox-exec` profile `(deny network*)` around every cargo test and the model run; `cargo fetch` runs **before**, outside the sandbox, and every test uses `--offline --locked` | self-test: an HTTPS connect under the profile was **denied** |
| No repository or real-store writes | same profile denies `file-write*` under the execution checkout, the primary checkout, `~/.pim`, `~/.config/pim`, `~/.beads` | self-test: `touch <checkout>/.plan009-sandbox-selftest` under the profile was **denied** |
| Repository unchanged | sorted `git status --porcelain` of the checkout (and, from an execution worktree, of the primary checkout excluding `.worktrees/`) before and after; nothing is excluded from the checkout because a full run writes **only** to `<cache>/stage` and publishes into `evidence/` after every stage has passed; the diff is kept in `evidence/logs/repo-status-diff.txt` | unchanged (empty diff) |
| `.beads` untouched | count of files under the primary checkout's `.beads/` newer than a run marker | 0 |
| No bd / pim / gh invocation | shim executables first on `PATH` log and exit 97 | 0 invocations |
| Disposable stores only | probes use `MemoryJournal`, `tempfile` SQLite databases and `tempfile` bare git repositories | by source inspection of `probes/baseline/*.rs` |

## Commands and counts

Eight commands ran at the pinned commit: four EXP-001 calibration selections (**29** existing
tests, an independent rerun, not EXP-001's own measurement), the archived EXP-001 scratch probe
(**3** tests), and the plan-009 shipped probes (**13** tests across `pim-core`, `pim-sqlite`,
`pim-git`). Totals: **45 passed, 0 failed, 0 ignored**. Exact command lines, exit codes, seconds,
per-command counts and SHA-256 of each log are in `evidence/baseline.json` → `commands`; logs are
under `evidence/logs/`.

Per-command wall times in the recorded run are warm-cache times. A cold first build of the export
took several minutes on the authoring host; run.sh allows 2400 s for the shipped stage and records a
timeout as INCONCLUSIVE.

## What this does not prove

- `sandbox-exec` is macOS-specific and deprecated by Apple. On a host without it, run.sh records
  `sandbox_exec: false` and the network/write invariants become **not enforced** rather than
  passing.
- The no-effect and no-resolution properties of shipped replay are partly inferred from source
  (`Store::rebuild` folds without dispatching triggers; `RefAdd` fold stores the string). The
  shipped cell `A-S-F09-01-1` (effects) is therefore recorded as `not-run`.
- Evidence is staged under `<cache>/stage` and copied into `evidence/` only after the shipped
  aggregate, the model run and the comparison all pass; a failed full run leaves the recorded
  evidence untouched. That final copy is the only write into the repository.
- Change scope: the execution branch differs from `main` only under
  `docs/plans/plan-009-james-dixson-5e14fc/` (re-verified at final review, Issue 3.3).
