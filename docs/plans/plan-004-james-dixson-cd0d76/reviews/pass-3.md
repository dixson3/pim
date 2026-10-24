---
type: Review
okf_spec: OKF-PLAN
description: "[red-team pass 3, execution] APPROVE — all checkers exit 0, ready-check green, SC2–SC10 RED-before-work, every prior resolution re-verified; one informational note (invariant sub-clauses inside otherwise-discriminating rows), no change required."
plan: plan-004-james-dixson-cd0d76
pass: 3
date: 2026-10-22
---
# Plan Red-Team: plan-004-james-dixson-cd0d76

## Verdict: APPROVE
**Mode:** execution

## Strengths
- All six shipped checkers exit 0, including `ready-check` (`ready: true`, last verdict APPROVE at pass 2, audit pass, not stale).
- Every clause-form Success Criteria row other than SC1 is RED today (SC2–SC10 all exit 1 against `→ exit 0`), so each criterion distinguishes the plan's work from the world's prior state. SC1 is GREEN by prior state and is explicitly declared a regression guard.
- Every `resolved` cell in pass-1 (7 concerns + 4 Missing items) and pass-2 (1 concern) re-verified against the current `plan.md` and the code it cites: 18/18 evidence commands hold, zero phantoms. Code-side premises still hold: `pub fn validate_spec(&self)` unchanged signature, `fn builtin_names` present in `main.rs` for the 1.1 rename, `Blocker` role present in `appspec.rs` and `readiness.rs`, `supports`/`refutes` target `claim`, four `from_toml` sites at `config.rs:80,120,507` / `init.rs:193`.
- Workspace is clean after the run (`git status --short` empty); no repo residue from the review.

## Concerns
| # | Severity | Basis | Concern | Recommendation |
| :-- | :-- | :-- | :-- | :-- |
| C1 | low | inferred: SC6's `! grep -q builtin apps/guidance.toml` and the three `diff -q` clauses, and SC7's `grep -q 'init --app issue'` and `bash scripts/harness-smoke.sh` clauses, each exit 0 today in isolation | These sub-clauses are invariants (nothing may regress) rather than work-detectors. Each row as a whole is still RED because of its positive clauses (`builtin = "readiness"` grep, `convenience_builtin_` tests, `pim .*ready` grep), so the rows do distinguish; this is informational only. | No change required. |

## Measurements
| Check | Command | Exit | Note |
| :-- | :-- | --: | :-- |
| doc_lint | `uv run $S/doc_lint.py --path $P/plan.md --json` | 0 | PASS, 2 files, 0 errors / 0 warnings |
| plan_extract | `uv run $S/plan_extract.py $P --json --strict` | 0 | 3 epics, 9 issues |
| gate_consistency | `uv run $S/gate_consistency.py $P --json` | 0 | PASS, 3 gates, 1 evaluated |
| check_amendment_log | `scripts/check_amendment_log.py` | absent | repo checker not present |
| check-req-coverage | `scripts/checks/check-req-coverage.py` | absent | repo checker not present |
| okf reindex | `uv run $S/okf.py reindex --check $P --json` | 0 | clean; 0 ghost / 0 missing / 0 empty-dir |
| plan_manager audit | `uv run $S/plan_manager.py audit $P --json-output` | 0 | pass, okf_native |
| plan_manager ready-check | `uv run $S/plan_manager.py ready-check $P --json` | 0 | ready: true, verdict APPROVE, review_pass 2 |
| SC1 | `cargo fmt --check && cargo clippy --workspace -- -D warnings && cargo test --workspace` | 0 | 237 passed / 0 failed; GREEN by prior state — declared regression guard |
| SC2 | `test -d crates/pim-cli/src/builtins && …` | 1 | `builtins/` absent — not-yet-dischargeable |
| SC3 | `cargo test -p pim-core builtin_spec_ -- --list \| grep -q …` | 1 | no `builtin_spec_*` tests — not-yet-dischargeable |
| SC4 | `cargo test -p pim-cli builtin_dispatch_ …` | 1 | no `builtin_dispatch_*` tests — not-yet-dischargeable |
| SC5 | `! cargo run -q -p pim-cli -- --help \| grep -qE '^  (ready\|gate) ' && …` | 1 | `ready`/`gate` still top-level — not-yet-dischargeable |
| SC6 | `grep -q 'builtin = "readiness"' apps/issue.toml && …` | 1 | first clause RED; diff/guidance clauses green (C1) — not-yet-dischargeable |
| SC7 | `grep -q 'init --app issue' … && grep -qE 'pim .*ready' … && bash scripts/harness-smoke.sh` | 1 | `pim .*ready` clause RED; smoke itself passes today — not-yet-dischargeable |
| SC8 | `grep -q 'builtin' skills/pim/SKILL.md && grep -qi 'shape' …` | 1 | RED — not-yet-dischargeable |
| SC9 | `grep -q '^## Amendment 1' docs/adr/0012-…md` | 1 | RED — not-yet-dischargeable |
| SC10 | `bd show pim-0cz --json \| jq -e '.[0].status == "closed"' && …` | 1 | bead `open` — not-yet-dischargeable |
| P1-C1 holds | `grep -c 'validate_builtins(&self, known: &[&str])' plan.md` → 2; `grep 'pub fn validate_spec(&self)' appspec.rs` | 0 | measured: holds |
| P1-C1 sites | `grep -n from_toml config.rs init.rs \| grep -cE ':(80\|120\|507\|193):'` → 4 | 0 | measured: holds |
| P1-C2 holds | `grep builtin_spec_rejects_generic_name plan.md && grep 'reserved at import' plan.md` | 0 | measured: holds |
| P1-C3 holds | `grep 'generic_verb_names()' plan.md && grep 'fn builtin_names' main.rs` | 0 | measured: holds |
| P1-C4 holds | `grep actionable_statuses/blocker/derived-from…dependency plan.md` | 0 | measured: holds |
| P1-C5 holds | `grep 'thin shims' plan.md && grep 'delete … shims' plan.md && grep '! test -f …ready.rs' plan.md`; SC2 row has no `test -f` | 0 | measured: holds |
| P1-C6 holds | SC6 row `grep -o 'diff -q' \| wc -l` → 3 | 0 | measured: holds |
| P1-C7 holds | `grep 'green today by design' plan.md` | 0 | measured: holds |
| P1-M1..M4 hold | SC7 `pim .*ready` clause; `toml::Value … scalars`; `prime_lists_builtins` ×≥2; `builtin_envelope_` ×≥2 | 0 | measured: holds (4/4) |
| P2-C1 holds | `grep 'done_statuses. is cross-kind by design' plan.md` | 0 | measured: holds |
| P2 premises | `grep Blocker appspec.rs readiness.rs`; provenance `supports` → `to = ["claim"]` | 0 | measured: holds |
| repo residue | `git status --short` | 0 | empty |

## Missing
- None. Zero `measured:` findings; the plan is converged.

## Gate Assessment
Unchanged and still correct: Start (human/operator), Rust-toolchain capability gate (auto/probe, blocks 1.1 the root, condition independent of its Blocks set — reachable and frontloaded; `cargo build` is green so the gate will pass at execute), Reconcile (auto). `gate_consistency.py` PASS. The only outward writes (bead close in 3.3, upstream tracker at execute start) are operator-authorized by protocol; no extra gate warranted.

## Upstream Assessment
`no-upstream-issues` recorded with command and date. Coarse tracker deferred to execute start via `/yf-beads-upstream`, consistent with AGENTS.md. Follow-on for napi/pyo3 bindings (3.3) is a new bead extending `pim-71y`/`pim-1jg`. No supersedes or partials to assess.

## Resolutions
| Concern | Severity | Resolution | Actor | Status |
| :-- | :-- | :-- | :-- | :-- |
| C1 invariant sub-clauses | low | informational; rows remain RED via positive clauses; no change | main-session | resolved |

Pass frozen 2026-10-22.
