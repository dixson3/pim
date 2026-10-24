---
type: Review
okf_spec: OKF-PLAN
description: "[red-team pass 5, execution] APPROVE — all checkers exit 0, every pass-4 resolution re-verified, every clause-form criterion RED-before-work except the declared SC1 guard; two low inferred hardenings (SC4b distinguished test name; clock-skew caveat for binding resolution in ADR 0012) applied."
plan: plan-002-james-dixson-610e9b
pass: 5
date: 2026-10-22
---
# Plan Red-Team: plan-002-james-dixson-610e9b

## Verdict: APPROVE
**Mode:** execution

Pass index 5 (four `reviews/pass-*.md` on disk). Second execution pass over the v2 design, first after the pass-4 resolutions (commit `d4b425d`). All shipped checkers pass; every pass-4 `resolved` cell re-verified against the current plan.md and holds; every clause-form Success Criterion ran and 17/18 are RED or not-yet-dischargeable, SC1 alone GREEN (declared regression guard). Zero `measured:` findings → converged.

## Strengths
- All twelve pass-4 resolutions are real text, not phantoms: single-spec-per-`Store` sequencing (`Opened::with_spec`, `with_appspec(bound_spec)`, "never writes to `_config` and a user namespace in the same `apply`"); "no core changes" wording gone (0 hits), S7 scoped to Store/journal/merge with the parse-only `[[commands]]` exception; argv pre-scan in 3.2 and R3 with flag-after-verb `dynamic_help` case; SC3b filter `resolve_ns_` (0 existing matches); 3.2 depends-on includes 2.2; `_config` merge semantics paragraph + R9 + two-replica `MemoryJournal` test in 1.2; `tabled` (MIT) named; closed named-check set `{same_kind, assignee_set_to_other}` with "a third is an ADR amendment"; `--set app/app_hash` refused unless `--raw`; static-tree fallback for `--help`; SC1 labelled regression guard. Both Missing items (namespace kind in `_config`; `--raw` refused on `_config`) folded into 1.2.
- Core claims re-checked against source: `with_appspec` consumes `self` and resets `blocking_edge_types` (store.rs:193-197) exactly as the Approach states; `Node.created_at: i64` (model.rs:351) exists for the binding-winner rule; `Namespace` is an unconstrained string newtype (ids.rs:188-190) so `_config` is representable with no core change; `envelope.rs` still lacks the `appspec_violation` arm (line 105 only `invalid_args => 2`), matching the Findings row and 1.1's scope; `AppSpec` is `deny_unknown_fields` (appspec.rs:152/163/206); `blake2` and `toml 0.9` already workspace deps.
- SC table: every criterion other than SC1 is RED today for the right reason (filter matches zero tests, or the named artifact is absent). The two exit-2 rows (SC6, SC12) name their paths explicitly in 2.1 and 4.3, so they are not unnamed-path no-such-file cases.
- `ready-check` now correctly blocks on pass-4's REVISE rather than pass-3's APPROVE over the superseded draft — pass-4 C5 is closed in practice.

## Concerns
| # | Severity | Basis | Concern | Recommendation |
| :-- | :-- | :-- | :-- | :-- |
| C1 | low | inferred: SC4b's list check is `grep -q init_`, a substring that any future test containing `init_` (e.g. a `gate_init_…` helper) would satisfy; the discharge half (`cargo test … init_`) still has to pass, so the criterion cannot go green on prior state today (measured exit 1) | Weaker specificity than SC3b/SC5/SC7, which grep for a distinguished test name. Non-blocking. | Optionally grep for a distinguished name (e.g. `init_creates_and_binds`) as the other rows do. |
| C2 | low | inferred: 1.2 resolves a binding by "greatest `(created_at, node id)`" and `Node.created_at` is a replica-local wall clock; two replicas with skewed clocks could pick the non-latest intent | Deterministic (the stated goal) but not necessarily "most recent"; the Approach already routes this to `app list` → `ambiguous` → `bind` repairs, which is an adequate operator path. | Record the clock-skew caveat in ADR 0012 (4.3); no plan change needed. |

## Measurements
| Check | Command | Exit | Note |
| :-- | :-- | --: | :-- |
| doc_lint | `uv run $SKILL_DIR/scripts/doc_lint.py --path $P/plan.md --json` | 0 | PASS, 2 files, 0 findings |
| plan_extract | `uv run $SKILL_DIR/scripts/plan_extract.py $P --json --strict` | 0 | 4 epics, 17 issues |
| gate_consistency | `uv run $SKILL_DIR/scripts/gate_consistency.py $P --json` | 0 | PASS, 3 gates, 1 evaluated |
| check_amendment_log | `scripts/check_amendment_log.py` | absent | repo checker not present |
| check-req-coverage | `scripts/checks/check-req-coverage.py` | absent | repo checker not present |
| okf reindex | `uv run $SKILL_DIR/scripts/okf.py reindex --check $P --json` | 0 | clean |
| audit | `uv run $SKILL_DIR/scripts/plan_manager.py audit $P --json-output` | 0 | pass, okf_native |
| ready-check | `uv run $SKILL_DIR/scripts/plan_manager.py ready-check $P --json` | 3 | ready:false — blocked by pass-4 REVISE (expected; this pass lifts it); 18 criteria ran, 0 failures |
| SC1 | `cargo fmt --check && cargo clippy --workspace -- -D warnings && cargo test --workspace` | 0 | GREEN by prior state; declared regression guard |
| SC2 | `test "$(grep -l 'fn open_store' …\| wc -l)" -eq 0 && test -f …/store.rs` | 1 | RED, expected |
| SC3 | `cargo test -p pim-cli discovery -- --list \| grep -q discovery && …` | 1 | RED, expected |
| SC3b | `cargo test -p pim-cli resolve_ns_ -- --list \| grep -q resolve_ns_bound && …` | 1 | RED now (pass-4 C4 fixed); `grep -c resolve_ns_` on list → 0 |
| SC3c | `cargo test -p pim-cli app_ …` | 1 | RED, expected |
| SC4 | `… ready --help \| grep -q -- --namespace && ! … --iotas` | 1 | RED, expected |
| SC4b | `cargo test -p pim-cli init_ …` | 1 | RED, expected |
| SC5 | `cargo test -p pim-cli node_ …` | 1 | RED, expected |
| SC6 | `grep -q appspec_violation crates/pim-cli/tests/node_cli.rs && …` | 2 | not-yet-dischargeable; path named in 2.1 |
| SC7 | `cargo test -p pim-cli edge_ …` | 1 | RED, expected |
| SC8 | `cargo test -p pim-cli label_comment …` | 1 | RED, expected |
| SC9 | `cargo test -p pim-core commands_ … && cargo test -p pim-cli convenience_ …` | 1 | RED, expected |
| SC9b | `cargo test -p pim-cli dynamic_help …` | 1 | RED, expected |
| SC10 | `grep -q 'claim' scripts/harness-smoke.sh && bash scripts/harness-smoke.sh` | 1 | RED, expected |
| SC11 | `for v in …; do grep -q -- "$v" skills/pim/SKILL.md \|\| exit 1; done` | 1 | RED, expected |
| SC11b | `cargo run -q -p pim-cli -- --json prime \| grep -q resolution` | 1 | RED; `grep -c resolution` → 0 |
| SC12 | `grep -q '^## Decision' docs/adr/0012-… && …` | 2 | not-yet-dischargeable; path named in 4.3 |
| SC13 | `bd list --json \| grep -q 'pim-node' && … jq -e '.[0].status == "closed"'` | 1 | RED; `pim-yzx` status `open`, no `pim-node` bead |
| p4-C1 holds | `grep -q 'One spec per .Store. handle'`; `grep -q 'Opened::with_spec' && grep -q 'with_appspec(bound_spec)'`; 1.2 line contains `spec attach/swap sequencing`; `grep -c 'a command never writes to'` | 0 | 1 hit each |
| p4-C2 holds | `! grep -qi 'no core changes' plan.md && grep -q 'No changes to .Store., journals or merge' && grep -q parse-only` | 0 | holds |
| p4-C3 holds | 3.2 line and `\| R3` row contain `argv pre-scan`; 3.2 contains `flag after the verb` | 0 | holds |
| p4-C4 holds | SC3b row contains `resolve_ns_ -- --list` and `grep -q resolve_ns_bound` | 0 | holds; 0 existing tests match |
| p4-C5 holds | `test -f reviews/pass-4.md && grep -q '^## Verdict: REVISE' reviews/pass-4.md`; ready-check keys on pass 4 | 0 | holds |
| p4-C6 holds | `grep -A1 'Issue 3.2' \| grep -q 'depends-on: 3.1, 2.2, 2.4, 2.5'` | 0 | holds |
| p4-C7 holds | `grep -c 'Merge semantics for'` → 1; `grep -c 'as .ambiguous.'` → 1; `grep -c '^\| R9'` → 1; 1.2 contains `two-replica .MemoryJournal. merge` | 0 | holds |
| p4-C8 holds | 2.3 line contains `new dependency .tabled., MIT` | 0 | holds |
| p4-C9 holds | 3.1 contains `same_kind., .assignee_set_to_other`; `grep -q 'Adding a third is an ADR amendment'` | 0 | holds |
| p4-C10 holds | 2.2 contains `--set app=…`/`app_hash=…` refused with `invalid_args` unless `--raw` | 0 | holds |
| p4-C11 holds | 3.2 contains `falls back to the static tree` and `--help` outside any store | 0 | holds |
| p4-C12 holds | SC1 row contains `regression guard` | 0 | holds |
| p4-Missing folded | 1.2 contains `a .namespace. kind recording created user namespaces` and `--raw. is refused on it` | 0 | holds |
| core: with_appspec | `grep -n 'pub fn with_appspec' -A6 store.rs` | 0 | resets `blocking_edge_types` then sets spec (193-197) |
| core: created_at | `grep -n created_at model.rs` | 0 | `Node.created_at: i64` at 351 |
| core: Namespace | `grep -n Namespace ids.rs` | 0 | plain string newtype, default `local`; `_config` representable |
| core: envelope arm | `grep -n 'appspec_violation\|=> 2' envelope.rs` | 0 | only `invalid_args => 2` at 105; 1.1 adds the arm |
| residue | `git status --short \| wc -l`; `/tmp/sc_*` removed | 0 | 0 changed files; no sandbox spike needed this pass |

## Missing
- None measured. The two `inferred:` notes above are ADR-0012 content suggestions, not plan gaps.

## Gate Assessment
Unchanged from pass 4 and still correct: Start gate human; the Rust toolchain capability gate blocks 1.1 only, its condition (`cargo --version && cargo clippy --version && cargo build -q -p pim-cli`) is independent of its `Blocks` set (no cycle) and 1.1 is the root of the DAG, so it sits at the earliest legal position. Its condition is exercised by the SC1 run (exit 0). Reconcile gate standard. `gate_consistency` PASS.

## Upstream Assessment
`no-upstream-issues` justified with dated evidence (`gh issue list` → `[]`, closed #1 noted). Coarse tracker filed at execute start via `/yf-beads-upstream` per AGENTS.md. Local follow-on `pim-yzx` is `open` today (measured) and is closed by 4.4/SC13. Pass-4 C5's upstream yoshiko-flow follow-on (ready-check comparing plan.md hash vs latest pass) is recorded as to-be-filed at land-the-plane with `pim-o5u`; this pass has no further upstream items.

## Resolutions
| Concern | Severity | Resolution | Actor | Status |
| :-- | :-- | :-- | :-- | :-- |
| C1 SC4b weak list filter | low | SC4b greps `init_creates_and_binds`; 1.4 names the test | main-session | resolved |
| C2 clock-skew on binding resolution | low | 4.3 ADR 0012 remit records the caveat and the repair path | main-session | resolved |

All concerns resolved by the main session on 2026-10-22; pass frozen.
