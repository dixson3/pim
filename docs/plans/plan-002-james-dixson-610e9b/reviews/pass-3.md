---
type: Review
okf_spec: OKF-PLAN
description: "[red-team pass 3, execution] APPROVE — all checkers exit 0, ready-check green, every clause-form criterion RED-before-work with no false pass, all 14 prior resolutions re-verified; one low-medium measured hardening (CLI exit_code_for lacks appspec_violation=>2) folded into 1.1."
plan: plan-002-james-dixson-610e9b
pass: 3
date: 2026-10-22
---
# Plan Red-Team: plan-002-james-dixson-610e9b

## Verdict: APPROVE
**Mode:** execution

## Strengths
- All seven shipped checkers exit 0 (`doc_lint` 0/0, `plan_extract --strict` 4 epics / 14 issues, `gate_consistency` PASS 3 gates, `okf reindex --check` clean, `plan_manager audit` pass okf_native); the two optional repo checkers are absent, not failing.
- `ready-check --json` → exit 0, `ready: true`, `reasons: []`, `verdict: APPROVE`, `review_pass: 2`, `stale_approved: false`.
- Every clause-form SC was run independently with `bash -c` from the repo root. Only SC1 (build/lint/test baseline, a non-regression criterion) is GREEN; SC2–SC13 are RED for the right reason — the artifact or test name does not exist yet (`cargo test -p pim-cli -- --list` matches 0 of `node_|edge_|comment|convenience|appspec_reject|discovery|init_`; `fn open_store` still in `formula.rs`, `gate.rs`; `ready.rs` has 7 `iotas` hits; `pim-yzx` is `open`; 0 `pim-node` beads; no `docs/adr/0012*`, no `.pim/`, no `crates/pim-cli/apps/`). SC6 and SC12 exit 2 because `grep` targets a *named* path that does not exist yet (`tests/node_cli.rs`, `docs/adr/0012-cli-node-surface.md`) — not an unnamed-path failure.
- All 14 pass-1 resolutions (12 concerns + 2 Missing items) and both pass-2 resolutions re-verified by grep against `plan.md`: every one holds, zero phantom.
- Core-side claims re-measured: `Error::AppSpecViolation` → `code() = "appspec_violation"`, `exit_code() = 2` (`error.rs:68,75`); cycle → `Error::Conflict` (`store.rs:454-457`); `Envelope::from_error` honours `err.exit_code()` and is the sole core-error path in `main.rs:137`. ADR 0006:143-149 and the test-harness file list match the findings table.
- Repo working tree clean (`git status --porcelain` → 0 lines); the review wrote nothing.

## Concerns
| # | Severity | Basis | Concern | Recommendation |
| :-- | :-- | :-- | :-- | :-- |
| C1 | low-medium | measured: `sed -n '102,110p' crates/pim-cli/src/envelope.rs` → `exit_code_for` arms are `invalid_args=>2, not_found=>3, conflict=>4, db_busy=>5, _=>1`; `grep -n appspec_violation crates/pim-cli/src/envelope.rs` → exit 1 (no hits) | The findings row attributes the `appspec_violation → 2` mapping to `exit_code_for`; that function maps it to 1. Exit 2 is reached only via `Envelope::from_error(&core::Error)`. Core-originated rejections are fine, but any CLI-side rejection built with `Envelope::error("appspec_violation", …)` — e.g. 3.2's G3 same-kind check, which the plan says the CLI enforces because the AppSpec cannot — would exit 1 and fail the stated exit-2 contract. `appspec_violation` is also absent from the `ERROR_CODES` test constant. | In 1.1 (or 2.1) add `"appspec_violation" => 2` to `exit_code_for` and to `ERROR_CODES`; correct the findings row to cite `Error::exit_code()` / `from_error`. Non-blocking. |

## Measurements
| Check | Command | Exit | Note |
| :-- | :-- | --: | :-- |
| doc_lint | `uv run $S/doc_lint.py --path $P/plan.md --json` | 0 | PASS, 2 files, 0 errors, 0 warnings |
| plan_extract | `uv run $S/plan_extract.py $P --json --strict` | 0 | 4 epics; 1.1,1.2,1.4,1.3 / 2.1–2.5 / 3.1–3.2 / 4.1–4.4 |
| gate_consistency | `uv run $S/gate_consistency.py $P --json` | 0 | PASS, 3 gates, 1 evaluated |
| check_amendment_log | `scripts/check_amendment_log.py` | absent | not in this repo |
| check-req-coverage | `scripts/checks/check-req-coverage.py` | absent | not in this repo |
| okf reindex | `uv run $S/okf.py reindex --check $P --json` | 0 | clean; ghost/missing/empty-dir 0 |
| plan_manager audit | `uv run $S/plan_manager.py audit $P --json-output` | 0 | pass, okf_native, not grandfathered |
| ready-check | `uv run $S/plan_manager.py ready-check $P --json` | 0 | ready=true, verdict APPROVE (pass 2), 15 criteria ran |
| SC1 | `cargo fmt --check && cargo clippy --workspace -- -D warnings && cargo test --workspace` | 0 | GREEN — baseline non-regression, intended |
| SC2 | `test "$(grep -l 'fn open_store' crates/pim-cli/src/*.rs \| wc -l)" -eq 0 && test -f crates/pim-cli/src/store.rs` | 1 | RED: 2 copies remain, no store.rs |
| SC3 | `cargo test -p pim-cli discovery -- --list \| grep -q discovery && …` | 1 | RED: no `discovery` tests |
| SC4 | `cargo run -q -p pim-cli -- ready --help \| grep -q -- --db && ! … --iotas` | 1 | RED: ready has no `--db` |
| SC4b | `cargo test -p pim-cli init_ -- --list \| grep -q init_ && …` | 1 | RED: no `init_` tests |
| SC5 | `… grep -q node_git_ && … grep -q node_sqlite_ && cargo test -p pim-cli node_` | 1 | RED: no `node_` tests |
| SC6 | `grep -q appspec_violation crates/pim-cli/tests/node_cli.rs && …` | 2 | not-yet-dischargeable: named file absent |
| SC7 | `cargo test -p pim-cli edge_ -- --list \| grep -q edge_ && …` | 1 | RED |
| SC8 | `cargo test -p pim-cli comment -- --list \| grep -q comment && …` | 1 | RED |
| SC9 | `cargo test -p pim-cli convenience -- --list \| grep -q convenience && …` | 1 | RED |
| SC10 | `grep -q 'node create' scripts/harness-smoke.sh && bash scripts/harness-smoke.sh` | 1 | RED — pass-1 C4 fix holds |
| SC11 | `for v in …; do grep -q "$v" skills/pim/SKILL.md \|\| exit 1; done` | 1 | RED |
| SC11b | `for v in …; do cargo run -q -p pim-cli -- --json prime \| grep -q "$v" \|\| exit 1; done` | 1 | RED: prime runs, verbs absent |
| SC12 | `grep -q '^## Decision' docs/adr/0012-cli-node-surface.md && …` | 2 | not-yet-dischargeable: named file absent |
| SC13 | `bd list --json \| grep -q 'pim-node' && bd show pim-yzx --json \| jq -e '.[0].status == "closed"'` | 1 | RED — pass-1 C3 fix holds; `pim-yzx` is `open` |
| pass-1 C1 | `grep -c appspec_violation plan.md` → 6; Issue 2.2 line `grep -c conflict` → 0; SC6 greps `tests/node_cli.rs` | 0 | holds |
| pass-1 C2 | `AppPolicy` ×3, `Option<AppSpec>` ×1, old R2 phrase ×0 | 0 | holds |
| pass-1 C3 | SC13 `jq -e '.[0].status == "closed"'` ×1 | 0 | holds |
| pass-1 C4 | SC10 `grep -q 'node create' scripts/harness-smoke.sh` ×1 | 0 | holds |
| pass-1 C5 | `cwd: &Path` ×1; `never \`set_current_dir\`` ×1 | 0 | holds |
| pass-1 C6 | `Issue 1.4: \`pim init` ×1; `\| SC4b` ×1 | 0 | holds |
| pass-1 C7 | `enum Opened { Sqlite(Store<SqliteJournal>), Git(Store<GitJournal>) }` ×1 | 0 | holds |
| pass-1 C8 | `stamp-tracker` ×1 | 0 | holds |
| pass-1 C9 | `^## Objective` ×1 | 0 | holds |
| pass-1 C10 | `2026-10-23` ×0 | 0 | holds |
| pass-1 C11 | `node_git_` ×2 | 0 | holds |
| pass-1 C12 | SC4 row matches `--db.*--iotas` | 0 | holds |
| pass-1 Missing G3 | Issue 3.2 line contains `G3` | 0 | holds |
| pass-1 Missing install.sh | Issue 4.2 line contains `manual step` | 0 | holds |
| pass-2 C1 | Issue 3.2 `depends-on: 2.2, 2.4` ×1 | 0 | holds |
| pass-2 C2 | `crates/pim-cli/apps/` ×1; `byte-equality` ×1 | 0 | holds |
| core: AppSpecViolation | `grep -n AppSpecViolation crates/pim-core/src/error.rs` → code `appspec_violation`, exit 2 | 0 | findings row correct for core |
| core: cycle | `sed -n '452,458p' crates/pim-core/src/store.rs` → `Error::Conflict(… would create a cycle)` | 0 | findings row correct |
| cli: exit_code_for | `grep -n appspec_violation crates/pim-cli/src/envelope.rs` | 1 | C1 above |
| repo clean | `git status --porcelain \| wc -l` → 0 | 0 | review left no residue |

## Missing
- Nothing blocking. C1 is a one-line hardening plus a one-word correction in the findings row.

## Gate Assessment
Unchanged and still correct. One capability gate (Rust toolchain) blocks 1.1 with a runnable probe (`cargo --version && cargo clippy --version && cargo build -q -p pim-cli`), install instructions, and a condition independent of its `Blocks` set — earliest legal position, no frontloading miss. `gate_consistency` PASS. Start and Reconcile gates standard. No issue has an unmet precondition: `store.rs` from 1.1, verbs from 2.x, shipped `apps/*.toml` exist on disk.

## Upstream Assessment
No open upstream issues (basis from pass 1 unchanged). Originating bead `pim-yzx` is `open` and resolved by 4.4; the coarse tracker is deferred to execute-start via `/yf-beads-upstream` + `stamp-tracker`, satisfying the AGENTS.md convention. Follow-on binding beads (4.4) carry `discovered-from`. No supersedes or partials.

## Resolutions
| Concern | Severity | Resolution | Actor | Status |
| :-- | :-- | :-- | :-- | :-- |
| C1 exit_code_for lacks appspec_violation | low-medium | 1.1 adds the `=> 2` arm + ERROR_CODES entry + unit test; findings row corrected to cite `Error::exit_code()`/`from_error` | main-session | resolved |

All concerns resolved by the main session on 2026-10-22; pass frozen.
