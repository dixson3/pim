---
type: Review
okf_spec: OKF-PLAN
description: "[red-team] Pass 4 (execution): APPROVE — zero measured findings; converged"
pass: 4
mode: execution
date: '2026-10-24'
---
# Plan Red-Team: plan-005-james-dixson-c37634

## Verdict: APPROVE
**Mode:** execution

Pass 4, execution. Zero `measured:` findings. Every bundle checker exits 0 (including `okf.py reindex --check`, the single measured defect of pass-3), SC1 and the capability gate are green, SC2–SC9 are RED with correct polarity, and all three pass-3 resolutions plus a spot-check of pass-1/pass-2 hold against plan.md and the repository. Converged.

## Strengths
- Checker set clean: `doc_lint --path` on plan.md, pass-1/2/3 and both findings → 0 errors / 0 warnings each; `plan_extract --strict` 4 epics, 9 issues, 13 edges, 3 gates, 9 criteria, 0 unparsed; `gate_consistency` PASS; `plan_manager audit` all checks passed; `okf.py reindex --check` → `clean`.
- `index.md` now lists all 11 previously-missing entries with answer-carrying descriptions (finding verdicts, `Upstream issue #N - <title>`), plus `reviews/pass-3.md`.
- SC1 (fmt + clippy `-D warnings` + `cargo test --workspace`) exit 0 on a warm cache; capability gate exit 0 (clippy 0.1.99, node, npm, uv, maturin 1.15.0 all resolvable).
- SC2–SC9 fail on exactly the artifact their Epic produces: no `crates/pim-app`, `package ID specification 'pim-app' did not match`, no `package-lock.json`, `Group 'dev' is not defined`, no `scripts/binding-parity.sh`, no `## Bindings`, no `## Amendment 2`/`## Amendment 1`, beads `pim-71y`/`pim-1jg`/`pim-1ya` all `open`. No usage errors, no 126/127.
- The 12 modules 1.1 names for `git mv` are exactly the non-`main.rs` contents of `crates/pim-cli/src/` (`app appcmd builtins/ config dag envelope formula init node prime ref_cmd store`); SC2's negative clauses target files that exist today, so the criterion cannot pass before 1.1 runs.
- Repo facts the plan rests on re-measured: `with_appspec(mut self, …) -> Self` at `pim-core/src/store.rs:193` (consuming); `conflicts_with = "closed"` at `node.rs:133`; `generic_verb_names` at `main.rs:173` referenced from `builtins/mod.rs:174`; `gate.resolve`/`gate.show` enabled only in `apps/issue.toml:209,214`; 58 `#[test]` across `pim-cli/tests`.
- Pass-3's `.venv` residue did not recur; only `crates/pim-py/uv.lock` was created by the SC5 probe and was removed; `git status --short` is empty.

## Measurements
| Check / criterion | Command | Exit | Note |
| :-- | :-- | --: | :-- |
| doc_lint plan.md | `uv run $S/doc_lint.py --path <plan_dir>/plan.md` | 0 | 2 files, 0 err, 0 warn |
| doc_lint reviews | `… --path <plan_dir>/reviews/pass-{1,2,3}.md` | 0/0/0 | clean |
| doc_lint findings | `… --path <plan_dir>/findings/exp-00{1,2}-*.md` | 0/0 | clean |
| plan_extract | `uv run $S/plan_extract.py <plan_dir>/plan.md --strict` | 0 | 0 unparsed |
| gate_consistency | `uv run $S/gate_consistency.py <plan_dir>` | 0 | 3 gates consistent |
| check_amendment_log | `scripts/check_amendment_log.py` | absent | not in SKILL_DIR nor repo |
| check-req-coverage | `scripts/checks/check-req-coverage.py` | absent | repo has no `scripts/checks/` |
| okf reindex --check | `uv run ~/.agents/skills/yf-okf/scripts/okf.py reindex --check <plan_dir>` | 0 | `clean` — pass-3 C1 fixed |
| plan_manager audit | `uv run $S/plan_manager.py audit <plan_dir>` | 0 | all checks passed |
| Capability gate | gate Test string | 0 | green today |
| SC1 | `cargo fmt --check && cargo clippy --workspace -- -D warnings && cargo test --workspace` | 0 | regression guard; warm cache |
| SC2 | `test -f crates/pim-app/src/lib.rs && …` | 1 | RED: `pim-app` absent — 1.1 |
| SC3 | `cargo test -p pim-app collect_args_ -- --list \| grep …` | 1 | RED: `package ID specification 'pim-app' did not match any packages` — 1.1/1.2 |
| SC4 (npm clauses skipped) | `grep -q 'pim-app' crates/pim-node/Cargo.toml && … && test -f crates/pim-node/package-lock.json` | 1 | RED at first clause — 2.1. Sub-clauses: `cargo check -p pim-node --no-default-features` → 0, `cargo test -p pim-node` → 0, lockfile → 1. `npm ci`/`npm run build` not run: they would create `node_modules` in-tree (ignored at `.gitignore:3`, but still a write) |
| SC5 | `uv run crates/pim-py/scripts/build_native.py && uv run --directory crates/pim-py --group dev pytest tests -q` | 2 | build_native → 0 (abi3 wheel); pytest clause: `Group 'dev' is not defined in the project's 'dependency-groups' table` — 3.1 |
| SC6 | `test -x scripts/binding-parity.sh && bash …` | 1 | RED: script absent — 4.1 |
| SC7 | `grep -q '^## Bindings' skills/pim/SKILL.md && …` | 1 | RED at first clause; all four target files exist — 4.2 |
| SC8 | `grep -q '^## Amendment 2' docs/adr/0012… && grep -q '^## Amendment 1' docs/adr/0010…` | 1 | RED: 0012 has only `## Amendment 1` (line 160); 0010 has none — 4.3 |
| SC9 (read-only) | `bd show pim-71y --json \| jq -e '.[0].status == "closed"' && …` | 1 | RED: `false`; all three beads `open`; `publish` clause alone → 1 — 4.4 |

Residue: `crates/pim-py/uv.lock` created by SC5, removed; `git status --short` → 0 lines.

## Prior-resolution verification
| Pass | Concern | Evidence | Result |
| :-- | :-- | :-- | :-- |
| 3 | C1 index drift | `okf.py reindex --check <plan_dir>` → exit 0 `clean`; `grep -c <path> index.md` = 1 for `diagrams/layers.{d2,png}`, both findings, `references/upstream-{1,5}.md`, `reviews/pass-{1,2,3}.md` | measured: holds |
| 3 | C2 "move unchanged" | `grep -c 'move unchanged' plan.md` → 0; `grep -c 'hoisted into arg structs in 1.1' plan.md` → 1 | measured: holds |
| 3 | C3 node_modules ignored | `sed -n 3p crates/pim-node/.gitignore` → `node_modules`; `grep -c 'already present at line 3' plan.md` → 1 | measured: holds |
| 1/2 spot-check | set_spec, argnames_match_clap, collect_args_switch_, conflicts_rechecked, `create?: boolean`, `PIM_ACTOR=parity`, `[dependency-groups] dev`, CLI-only verb list, binding-neutral facade, `create --kind gate` | `grep -c` in plan.md → 2,1,1,1,1,2,1,1,1,1 | measured: holds |
| 1/2 repo facts | `with_appspec` consuming (store.rs:193); `conflicts_with` (node.rs:133); `generic_verb_names` (main.rs:173 ← builtins/mod.rs:174); 58 binary tests | grep/awk as listed in Strengths | measured: holds |

No phantom resolution found.

## Concerns
| # | Severity | Basis | Concern | Recommendation |
| :-- | :-- | :-- | :-- | :-- |

(none — converged)

Non-blocking `inferred:` note, not a concern: SC4's `npm ci`/`npm run build` clauses remain unexercisable by a read-only reviewer by construction (they write `node_modules`, correctly gitignored). The executor's first green SC4 run will be the first real measurement of those two clauses; R2/R5 and the parity harness in 4.1 already cover the downstream effect.

## Missing
- Nothing measured. `index.md` carries no `description:` frontmatter key, but it is the OKF-reserved bundle file (`okf_version: 0.2`), exempt under REQ-DATA-075; `okf.py reindex --check` accepts it.

## Gate Assessment
- Start Gate: human, standard.
- Capability Gate (Native toolchains): measured exit 0; Blocks 2.1/3.1; condition depends on nothing those issues produce; `gate_consistency` PASS. 1.1/1.2 need only cargo, already proven by SC1 — no frontloading miss.
- Reconcile Gate: standard auto.

## Upstream Assessment
- #4 include → 2.2, 3.1 (D3): bead `pim-1ya` open, consistent. #5 and #1–#3 exclude justified. `references/upstream-1..5.md` now indexed.

## Resolutions
| Concern | Severity | Resolution | Actor | Status |
| :-- | :-- | :-- | :-- | :-- |
