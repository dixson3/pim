---
type: Review
okf_spec: OKF-PLAN
description: "[red-team] Pass 3 (execution): REVISE — one measured finding (OKF index drift)"
pass: 3
mode: execution
date: '2026-10-24'
---
# Plan Red-Team: plan-005-james-dixson-c37634

## Verdict: REVISE
**Status:** all 3 concerns resolved by main-session (2026-10-24). Frozen.
**Mode:** execution

One `measured:` finding (OKF index drift in the bundle); everything else measured holds. Per the convergence rule a non-zero measured finding blocks APPROVE; the fix is a bookkeeping edit to `index.md`, not a plan-content change.

## Strengths
- All shipped checkers that apply pass: `plan_extract --strict` (4 epics, 9 issues, 13 edges, 3 gates, 9 criteria, 0 unparsed), `gate_consistency` PASS, `plan_manager audit` "All checks passed", `doc_lint --path plan.md` and both review files 0 errors / 0 warnings.
- SC1 green in 10.5 s warm (`cargo fmt --check && cargo clippy --workspace -- -D warnings && cargo test --workspace` → exit 0); it is the regression guard the plan says it is.
- SC2–SC9 are all RED with correct polarity: each fails on exactly the artifact its Epic produces (no `crates/pim-app`, no `dependency-groups.dev`, no `package-lock.json`, no `scripts/binding-parity.sh`, no `## Bindings`, no `## Amendment 2`/`## Amendment 1`, beads open). No usage errors, no 126/127, no `command not found`.
- Capability gate measured green: `cargo clippy --version && node --version && npm --version && uv --version && uvx maturin --version` → exit 0 (clippy 0.1.99, node v24.20.0, npm 12.2.0, uv 0.13.3, maturin 1.15.0).
- Every resolved row of pass-1 and pass-2 is present in plan.md text (36 greps, all ≥1 hit; table below). Repo facts the resolutions rest on re-check: `with_appspec` consuming at `pim-core/src/store.rs:193`; `conflicts_with` at `node.rs:133`; `gate.resolve`/`gate.show` only in `apps/issue.toml:209,214`, provenance has only `readiness`; `generic_verb_names` at `main.rs:173` referenced from `builtins/mod.rs:174`; 58 `#[test]` across 13 binary-spawning test files.
- SC9 shape verified: `bd show pim-71y --json | jq '.[0].status'` → `"open"` (array envelope, as the SC assumes); all three beads open.

## Measurements
| Check / criterion | Command | Exit | Note |
| :-- | :-- | --: | :-- |
| doc_lint (as briefed) | `uv run $S/doc_lint.py <plan_dir>` | 2 | usage error — script takes `--path`; not a plan defect |
| doc_lint plan.md | `uv run $S/doc_lint.py --path <plan_dir>/plan.md` | 0 | 2 files, 0 err, 0 warn |
| doc_lint reviews | `uv run $S/doc_lint.py --path <plan_dir>/reviews/pass-{1,2}.md` | 0 / 0 | clean |
| plan_extract | `uv run $S/plan_extract.py <plan_dir>/plan.md --strict` | 0 | 0 unparsed |
| gate_consistency | `uv run $S/gate_consistency.py <plan_dir>` | 0 | 3 gates consistent |
| check_amendment_log | `uv run $S/check_amendment_log.py <plan_dir>` | absent | not shipped in SKILL_DIR nor repo `scripts/` |
| check-req-coverage | `uv run $S/check-req-coverage.py` | absent | not shipped; repo has no `scripts/checks/` |
| okf reindex --check | `uv run ~/.agents/skills/yf-okf/scripts/okf.py reindex --check <plan_dir>` | 1 | **drift**: 11 bundle files absent from `index.md` (see C1); same result from `$S/okf.py` |
| plan_manager audit | `uv run $S/plan_manager.py audit <plan_dir>` | 0 | all checks passed |
| Capability gate | gate Test string | 0 | green today |
| SC1 | `cargo fmt --check && cargo clippy … && cargo test --workspace` | 0 | 10.5 s wall (warm); regression guard |
| SC2 | `test -f crates/pim-app/src/lib.rs && …` | 1 | RED: `pim-app` absent — 1.1 |
| SC3 | `cargo test -p pim-app collect_args_ -- --list \| grep …` | 1 | RED: stderr `package ID specification 'pim-app' did not match any packages` — 1.1/1.2 |
| SC4 (npm clauses skipped) | `grep -q 'pim-app' crates/pim-node/Cargo.toml && …` | 1 | RED at first clause — 2.1. Subclauses `cargo check -p pim-node --no-default-features` → 0, `cargo test -p pim-node` → 0, `package-lock.json` absent → 1. `npm ci`/`npm run build` not run (would create `node_modules`) |
| SC5 | `uv run crates/pim-py/scripts/build_native.py && uv run --directory crates/pim-py --group dev pytest tests -q` | 2 | build_native → 0 (abi3 wheel built); pytest clause: `Group 'dev' is not defined` — 3.1 |
| SC6 | `test -x scripts/binding-parity.sh && bash …` | 1 | RED: script absent — 4.1 |
| SC7 | `grep -q '^## Bindings' skills/pim/SKILL.md && …` | 1 | RED at first clause — 4.2 |
| SC8 | `grep -q '^## Amendment 2' docs/adr/0012… && grep -q '^## Amendment 1' docs/adr/0010…` | 1 | RED: 0012 has only `## Amendment 1` (line 160); 0010 has none — 4.3 |
| SC9 (read-only) | `bd show pim-71y --json \| jq -e '.[0].status == "closed"' && …` | 1 | RED: `false` — beads open; `publish` clause also → 1 — 4.4 |

Residue: SC5 probe created `crates/pim-py/uv.lock` and `crates/pim-py/.venv`; both removed, `git status --short` empty.

## Prior-resolution verification
All rows re-verified by `grep -c '<committed text>' plan.md` (count ≥ 1 = holds). Pass-1 items are also cross-checked against pass-2's own table, which found the same.

| Pass | Concern | Evidence (grep target in plan.md) | Result |
| :-- | :-- | :-- | :-- |
| 1 | C1 envelope | `envelope.rs` (`Envelope`, `exit_code_for`…) moves to `pim-app`; `*wrapping* (main::outcome_of), printing and process exit stay in pim-cli/src/main.rs` | measured: holds (1, 1) |
| 1 | C2 serde | `serde::Deserialize` (2), `argnames_match_clap` (1) | measured: holds |
| 1 | C3 stale Resolved | `recomputes `Resolved` (2); `already-open handle followed by `run` (1) | measured: holds |
| 1 | C4 switches | `collect_args_switch_` (1); `string \| boolean` (1) | measured: holds |
| 1 | C5 facade | `binding-neutral `facade` module` (1); SC4 `cargo check -p pim-node --no-default-features` (1) | measured: holds |
| 1 | C6 SC7 clause | `grep -q '^## Bindings' skills/pim/SKILL.md` (1); clause RED today | measured: holds |
| 1 | C7 SC9 | `test("typed wrappers"; "i")` (1) | measured: holds |
| 1 | C8 wording | `byte-for-byte (imports and the `check_spec` call site change)` (2) | measured: holds |
| 1 | Missing ×6 | `sync` is **not** exposed (1); `init(dir: string, app: string)` (1); `PIM_ACTOR=parity` (2); `\| R7 \|` (1); `npm … ci && … run build` (1); `uvx maturin --version` (2); `coarse upstream tracker` (1) | measured: holds |
| 2 | C1 set_spec | `Opened::set_spec` (2) | measured: holds |
| 2 | C2 fixture ns | `create --kind gate` (1); `negative case` (1) | measured: holds |
| 2 | C3 serde rule | `get_long().unwrap_or(get_id())` (1); `hoist the 14 inline-variant verbs` (1); `#[serde(default)]` (2); `two boolean encodings` (2) | measured: holds |
| 2 | C4 pytest | `[dependency-groups] dev = ["pytest", "maturin"]` (1); SC5 `--group dev pytest` (1); SC5 RED with exactly that error | measured: holds |
| 2 | C5 npm ci | `package-lock.json` (3); `test -f crates/pim-node/pim.node` (1) | measured: holds |
| 2 | C6 conflicts | `conflicts_rechecked` (1) | measured: holds |
| 2 | C7 open create | `create?: boolean` (1) | measured: holds |
| 2 | Missing ×3 | `CLI-only verbs with no binding method` (1); `with_store!` and `Opened` become `pub` (1); `config_spec()` passes `&[]` (1) | measured: holds |

No phantom or half-made resolution found.

## Concerns
| # | Severity | Basis | Concern | Recommendation |
| :-- | :-- | :-- | :-- | :-- |
| C1 | medium | measured: `uv run ~/.agents/skills/yf-okf/scripts/okf.py reindex --check docs/plans/plan-005-james-dixson-c37634` → exit 1, `drift`: `[missing]` `diagrams/layers.d2`, `diagrams/layers.png`, `findings/exp-001-clap-coupling.md`, `findings/exp-002-gix-in-addons.md`, `references/upstream-{1..5}.md`, `reviews/pass-{1,2}.md` | `index.md` lists only plan/context/log/upstream-triage; the two findings the Approach cites, the diagram, five upstream references and both review passes are not in the bundle index, so a cold reader of the "portable" folder does not see them and the OKF check the execution procedure names fails. `plan_manager audit` does not catch this (it passed). | Reindex `index.md` (e.g. `okf.py reindex <plan_dir>` without `--check`, or add the 11 entries by hand with `description`-style one-liners: finding verdicts, `Upstream issue #N - <title>`, `[red-team] Pass N: REVISE`) and re-run `reindex --check` → 0. |
| C2 | low | inferred: Approach layer 1 line 102 says "~5.2k lines move unchanged; one missing symbol" while 1.1 now hoists 14 inline-variant verbs into named arg structs; `grep -nE '^\s+[A-Z]\w+ \{' crates/pim-cli/src/{node,dag,app,ref_cmd}.rs` → 18 (16 verb variants + `SpecInfo`/`NsInfo` output structs; `Import`/`Export` CLI-only ⇒ 14 consistent) | The "unchanged" wording survives from before pass-2 C3; an executor reading the Approach alone under-estimates the 1.1 diff. Count itself checks out. | Change line 102 to "~5.2k lines move; the 14 inline-variant verbs are hoisted into arg structs (1.1)". |
| C3 | low | inferred: SC4 and 4.1 both invoke `npm --prefix crates/pim-node ci`; `npm ci` hard-fails without a lockfile, and `package-lock.json` is a 2.1 deliverable | Correct as planned, but SC4 cannot be exercised at all by a reviewer without creating `node_modules` in-tree; nothing in the plan says the executor should `.gitignore` `crates/pim-node/node_modules` (not currently ignored — not checked here, would need a write to confirm). | In 2.1 add "ensure `crates/pim-node/node_modules` is gitignored" alongside committing `package-lock.json`. |

## Missing
- Nothing measured. The briefed `doc_lint.py <plan_dir>` form is a usage error (exit 2); the skill's own red-team procedure uses `--path`. Not a plan defect, but the dispatch brief should use the `--path` form.

## Gate Assessment
- Start Gate: human, standard.
- Capability Gate (Native toolchains): measured green (exit 0); Blocks 2.1/3.1, depends on nothing those issues produce; `gate_consistency` PASS. No frontloading miss — 1.1/1.2 need only cargo, which SC1 already proves.
- Reconcile Gate: standard auto.

## Upstream Assessment
- #4 include → 2.2, 3.1 (D3): unchanged, correct; bead `pim-1ya` open. #5 and #1–#3 exclude justified. `references/upstream-1..5.md` exist but are unindexed (C1).

## Resolutions
| Concern | Severity | Resolution | Actor | Status |
| :-- | :-- | :-- | :-- | :-- |
| C1 | medium | `okf.py reindex --write <plan_dir>` regenerated `index.md` with the 11 missing entries (findings with verdict lines, upstream refs, diagram, reviews); `reindex --check` → exit 0 | main-session | resolved |
| C2 | low | Approach line reworded: "~5.2k lines move; the 14 inline-variant verbs are hoisted into arg structs in 1.1" | main-session | resolved |
| C3 | low | `crates/pim-node/.gitignore:3` already ignores `node_modules` (measured); 2.1 now states it explicitly | main-session | resolved |
