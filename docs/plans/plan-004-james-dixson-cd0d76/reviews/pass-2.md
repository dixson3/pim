---
type: Review
okf_spec: OKF-PLAN
description: "[red-team pass 2, reading] APPROVE — all 7 pass-1 resolutions and 4 missing items verified landed; Blocker role confirmed real with the right direction for provenance; one low inferred note (done_statuses is cross-kind) folded into 2.3's spec header."
plan: plan-004-james-dixson-cd0d76
pass: 2
date: 2026-10-22
---
# Plan Red-Team: plan-004-james-dixson-cd0d76

## Verdict: APPROVE
**Mode:** reading

## Strengths
- All seven pass-1 concerns and all four Missing items landed in `plan.md` (verified cell by cell, table below). No resolution is a phantom.
- `Blocker` is a real role: `crates/pim-core/src/appspec.rs:271` (`enum ReadinessRole { Dependency, Blocker, Parent, Children }`, `#[serde(rename_all = "kebab-case")]` so the TOML token is `"blocker"`). Its semantics (`appspec.rs:270`, `readiness.rs:28`, implementation `readiness.rs:256-262`): `from` holds back `to`; `to` is blocked until `from` is satisfied. `apps/provenance.toml:57-65` declares `supports`/`refutes` as `from = ["evidence","claim"] → to = ["claim"]`. So `readiness = "blocker"` yields "target claim pending while source evidence/claim is open" — exactly what Issue 2.3 states. Direction is correct.
- Every field the 2.3 `[readiness]` block names exists on `ReadinessSpec` (`actionable_statuses`, `done_statuses`, `exclude_kinds`, all `serde(default)`, `appspec.rs:294-313`); `gate_kinds`/`gate_labels` are optional so provenance need not declare gates. The statuses named (`proposed`, `contested`, `closed`, `accepted`, `retracted`) all exist in `apps/provenance.toml:31-42`. `readiness_role()` (`appspec.rs:257`) requires `blocking = true` for a role to take effect; 2.3 sets both.
- The four `from_toml` sites named in S4 are exact: `config.rs:80,120,507`, `init.rs:193`. `main.rs:191 fn builtin_names()` exists, so the 1.1 rename is grounded.
- Mechanical checkers all exit 0; gate placement unchanged and still reachable (toolchain gate blocks the root 1.1).
- SC2 (`builtins/` dir absent), SC5, SC7 (`grep -c 'pim .*ready' harness-smoke.sh` → 0), SC8, SC9, SC10 are RED today, so the criteria distinguish plan work from prior state.

## Concerns
| # | Severity | Basis | Concern | Recommendation |
| :-- | :-- | :-- | :-- | :-- |
| C1 | low | inferred: `done_statuses` is a single flat list applied to every kind (`readiness.rs:167` checks `node.kind` only against `exclude_kinds`) | Provenance `done_statuses = ["closed","accepted","retracted"]` mixes source/evidence statuses (`closed`) with claim statuses (`accepted`,`retracted`). This is the only way to express it with the current schema and the result is correct; noting it so 2.3's spec-header comment states that the list is cross-kind by design. | Add one sentence to the provenance spec header in 2.3; no plan change required. |

## Measurements
| Check | Command | Exit | Note |
| :-- | :-- | --: | :-- |
| doc_lint | `uv run $S/doc_lint.py --path $P/plan.md --json` | 0 | PASS, 2 files, 0 errors / 0 warnings |
| plan_extract | `uv run $S/plan_extract.py $P --json --strict` | 0 | 3 epics |
| gate_consistency | `uv run $S/gate_consistency.py $P --json` | 0 | PASS, 3 gates, 1 evaluated |
| okf reindex | `uv run $S/okf.py reindex --check $P --json` | 0 | clean |
| plan_manager audit | `uv run $S/plan_manager.py audit $P --json-output` | 0 | pass, okf_native |
| plan_manager ready-check | `uv run $S/plan_manager.py ready-check $P --json` | 3 | expected: last verdict is pass-1 REVISE; clears when this pass is written |
| check_amendment_log | `scripts/check_amendment_log.py` | absent | repo checker not present |
| check-req-coverage | `scripts/checks/check-req-coverage.py` | absent | repo checker not present |
| Blocker role exists | `grep -n Blocker crates/pim-core/src/appspec.rs` | 0 | line 271, kebab-case serde |
| Blocker direction | `sed -n 256-262p crates/pim-core/src/appspec/readiness.rs` | 0 | `edges_in(id)` with role Blocker and `!satisfied(e.from)` → target blocked by open source |
| provenance edge direction | `grep -A6 '^\[\[edge_types\]\]' apps/provenance.toml` | 0 | supports/refutes `from=[evidence,claim] to=[claim]` |
| S4 call sites | `grep -n from_toml crates/pim-cli/src/{config,init}.rs` | 0 | 80, 120, 507, 193 — match |
| SC2 pre-state | `test -d crates/pim-cli/src/builtins` | 1 | RED today |
| SC7 pre-state | `grep -c 'pim .*ready' scripts/harness-smoke.sh` | — | 0 → positive clause now RED today (pass-1 Missing #1 resolved) |

Pass-1 resolution verification (each read against current `plan.md`):

| Pass-1 item | Landed in plan.md | Basis |
| :-- | :-- | :-- |
| C1 validate_spec param | yes — S4 declares `AppSpec::validate_builtins(&self, known)` + four sites; 1.3 says `validate_spec` signature unchanged | measured: grep `validate_builtins` plan.md → S4, 1.3, R3 |
| C2 generic-name rejection | yes — 1.3 + SC3 `builtin_spec_rejects_generic_name`; R3 rewritten | measured: grep SC3 |
| C3 term clash | yes — 1.1 renames `builtin_names()` → `generic_verb_names()` | measured: grep 1.1 |
| C4 provenance readiness | yes — 2.3 full block + per-edge roles; R4 updated | measured: 2.3 text, cross-checked against code above |
| C5 intermediate state | yes — 1.2 shims, 2.2 deletes, file-absence moved to SC5; SC2 no longer asserts absence | measured: SC2/SC5 text |
| C6 embedded diff | yes — SC6 has three `diff -q` clauses | measured: SC6 text |
| C7 SC1 label | yes — label retained | measured: SC1 text |
| Missing: SC7 positive clause | yes — `grep -qE 'pim .*ready'` | measured: SC7 text |
| Missing: defaults type | yes — `BTreeMap<String, toml::Value>` scalars only | measured: 1.3 text |
| Missing: prime test | yes — `prime_lists_builtins` in 2.2 and SC5 | measured: SC5 text |
| Missing: envelope pin | yes — `builtin_envelope_*` golden tests in 1.2 and SC2 | measured: SC2 text |

## Missing
- None blocking. The plan is converged; no new gaps surfaced on a second reading.

## Gate Assessment
Unchanged from pass 1: Start (human), Rust-toolchain capability gate (auto/probe, blocks 1.1, condition independent of its Blocks set — reachable and frontloaded), Reconcile (auto). `gate_consistency.py` PASS. No additional gate warranted; the only outward writes (bead close in 3.3, upstream tracker at execute start) are operator-authorized by protocol.

## Upstream Assessment
`no-upstream-issues` remains correctly recorded with command and date. Coarse tracker deferred to execute start via `/yf-beads-upstream`, consistent with AGENTS.md. Follow-on for napi/pyo3 bindings (3.3) is a new bead extending `pim-71y`/`pim-1jg`, not scope creep. No supersedes or partials.

## Resolutions
| Concern | Severity | Resolution | Actor | Status |
| :-- | :-- | :-- | :-- | :-- |
| C1 done_statuses cross-kind | low | 2.3 spec header states it is cross-kind by design | main-session | resolved |

All concerns resolved by the main session on 2026-10-22; pass frozen.
