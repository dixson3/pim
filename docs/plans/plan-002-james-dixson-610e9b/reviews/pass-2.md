---
type: Review
okf_spec: OKF-PLAN
description: "[red-team pass 2, reading] APPROVE — all 12 pass-1 resolutions verified landed; SC10/SC13 now RED before work; two low inferred concerns (3.2 should depend on 2.2; include_str! path ties pim-cli to workspace layout) taken as hardening."
plan: plan-002-james-dixson-610e9b
pass: 2
date: 2026-10-22
---
# Plan Red-Team: plan-002-james-dixson-610e9b

## Verdict: APPROVE
**Mode:** reading

## Strengths
- Every pass-1 resolution landed in `plan.md` (verified by grep, table below). No phantom resolutions.
- All mechanical checkers exit 0; ready-check exits 3 solely because the last verdict on disk is pass-1's REVISE.
- The two #384 "green before work" rows from pass 1 are now RED: SC13 closed-half `jq -e '.[0].status == "closed"'` → exit 1, `bd list | grep pim-node` → exit 1; SC10 `grep -q 'node create' scripts/harness-smoke.sh` → exit 1. SC2–SC13 all RED pre-execution; only SC1 (build/lint/test baseline, a non-regression criterion) is green, which is its intent.
- The C2 fix (`AppPolicy::Required|Optional`, `Option<AppSpec>`) is a coherent rule: it resolves the S2/R2 contradiction, scopes the one behaviour change (`formula pour` validated when `.pim/app.toml` exists) and tests it in 1.2. The contradicting R2 sentence is gone.
- C5 fix is complete: `open(&StoreArgs, cwd: &Path)`, unit tests never `set_current_dir`, chdir only via `Command::current_dir` on tempfile repos.
- Issue 1.4 (`pim init`) closes the bootstrap gap; SC4b added; shipped apps exist (`apps/{issue,guidance,provenance}.toml`).
- SC11b/SC12 verifications are runnable as written: global `--json` is parsed from raw argv (`main.rs:122`), and the `docs/architecture.md` D1/D2 rows (lines 221–222) have a status cell the `(done|landed)` regex can match once 4.3 edits it.

## Concerns
| # | Severity | Basis | Concern | Recommendation |
| :-- | :-- | :-- | :-- | :-- |
| C1 | low | inferred: Issue 3.2 `--supersedes` "moves the old node to `superseded`" is a status change; 3.2 `depends-on: 2.4` only, and 2.4 depends on 2.1, not 2.2 (update/status verb) | 3.2's status-move composes `Op::Set(status)` at the Mutation level, which core already supports, so this is not a hard precondition gap — but the declared DAG lets 3.2 become ready before 2.2 has settled the status-update path and its `transition_allowed` test. | Add `depends-on: 2.2, 2.4` to Issue 3.2. Non-blocking. |
| C2 | low | inferred: Issue 1.4 says `include_str!` from `apps/*.toml`; `include_str!` paths are relative to the source file, so a `../../../apps/issue.toml` reference ties the crate to the workspace layout | Fine for a workspace build; `cargo package`/publish of `pim-cli` alone would fail unless the files are included. No publishing is in scope. | One clause in 1.4 or ADR 0012: "crate is workspace-built; not publishable standalone" — or copy the apps under `crates/pim-cli/apps/`. Non-blocking. |

## Measurements
| Check | Command | Exit | Note |
| :-- | :-- | --: | :-- |
| doc_lint | `uv run $S/doc_lint.py --path $P/plan.md --json` | 0 | PASS, 0 errors, 0 warnings |
| plan_extract | `uv run $S/plan_extract.py $P --json --strict` | 0 | 4 epics; issues 1.1,1.2,1.4,1.3 / 2.1–2.5 / 3.1–3.2 / 4.1–4.4 |
| gate_consistency | `uv run $S/gate_consistency.py $P --json` | 0 | PASS, 3 gates, 1 evaluated |
| check_amendment_log | `scripts/check_amendment_log.py` | absent | repo checker not present |
| check-req-coverage | `scripts/checks/check-req-coverage.py` | absent | repo checker not present |
| okf reindex | `uv run $S/okf.py reindex --check $P --json` | 0 | clean |
| plan_manager audit | `uv run $S/plan_manager.py audit $P --json-output` | 0 | pass, okf_native |
| ready-check | `uv run $S/plan_manager.py ready-check $P --json` | 3 | only reason: pass-1 verdict is REVISE; SC1 holds; SC2–5,7–11b,13 exit 1 (RED); SC6, SC12 exit 2 (not-yet-dischargeable) |
| SC13 closed-half now | `bd show pim-yzx --json \| jq -e '.[0].status == "closed"'` | 1 | RED — pass-1 C3 fix effective |
| SC10 discriminator now | `grep -q 'node create' scripts/harness-smoke.sh` | 1 | RED — pass-1 C4 fix effective |
| SC11b path | `cargo run -q -p pim-cli -- --json prime` | 0 | emits JSON envelope; verification shape valid |

Resolution re-verification (all `grep` against `plan.md`):

| Pass-1 concern | Evidence | Result |
| :-- | :-- | :-- |
| C1 | `appspec_violation` ×6; no `conflict` on the Issue 2.2 line; findings row names exit 2 + `conflict`/4 for cycles | holds |
| C2 | `AppPolicy` ×3, `Option<AppSpec>` ×1, contradicting R2 phrase ×0 | holds |
| C3 | `jq -e '.[0].status == "closed"'` ×1 in SC13 | holds |
| C4 | `grep -q 'node create' scripts/harness-smoke.sh` ×1 in SC10 | holds |
| C5 | `cwd: &Path` ×1; `set_current_dir` mentioned once, as a prohibition | holds |
| C6 | Issue 1.4 `pim init` ×1; SC4b ×1; `include_str` ×1 | holds |
| C7 | `enum Opened { Sqlite(...), Git(...) }` ×1 | holds |
| C8 | `stamp-tracker` note under Upstream Issues ×1 | holds |
| C9 | `^## Objective` ×1 | holds |
| C10 | `2026-10-23` ×0 | holds |
| C11 | `node_git_` ×2 (issue 2.1 and SC5) | holds |
| C12 | SC4 row contains `--db` presence AND `--iotas` absence | holds |
| Missing: G3 | `G3` ×1 in Issue 3.2 (CLI enforces same-kind) | holds |
| Missing: install.sh | "manual step" ×1 in Issue 4.2 | holds |

## Missing
- Nothing blocking. The two low notes above are optional tightenings.

## Gate Assessment
Unchanged from pass 1 and still correct: one capability gate (Rust toolchain) blocking 1.1 with a runnable probe (`cargo --version && cargo clippy --version && cargo build -q -p pim-cli`), install instructions, and a condition independent of its `Blocks` set. Earliest legal position; no frontloading miss. Start and Reconcile gates standard. Issue 1.4 was added without a gate and needs none — it depends only on 1.1 and the shipped `apps/*.toml`, which exist.

## Upstream Assessment
No open upstream issues (`gh issue list` → `[]`, pass 1). Originating bead `pim-yzx` resolved by 4.4; the coarse tracker is now explicitly deferred to execute-start via `/yf-beads-upstream` + `stamp-tracker`, satisfying the AGENTS.md convention. Follow-on binding beads (4.4) are specific about what they carry and link back with `discovered-from`. No supersedes or partials to assess.

## Resolutions
| Concern | Severity | Resolution | Actor | Status |
| :-- | :-- | :-- | :-- | :-- |
| C1 3.2 missing dep on 2.2 | low | 3.2 now `depends-on: 2.2, 2.4` | main-session | resolved |
| C2 include_str! workspace coupling | low | 1.4 embeds copies under `crates/pim-cli/apps/` kept byte-equal to `apps/*.toml` by a unit test | main-session | resolved |

All concerns resolved by the main session on 2026-10-22; pass frozen.
