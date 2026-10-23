---
type: Review
okf_spec: OKF-PLAN
description: "[red-team pass 1, reading] REVISE — 12 concerns: AppSpec rejections are appspec_violation/exit 2 not conflict; S2 default silently AppSpec-validates formula pour and contradicts R2; SC13/SC10 green before work; chdir-based discovery tests race; no .pim/app.toml bootstrap; OpenedStore dispatch mechanism unstated; tracker issue unfiled; duplicate Objective heading; future-dated lines; SC4/SC5 weak."
plan: plan-002-james-dixson-610e9b
pass: 1
date: 2026-10-22
---
# Plan Red-Team: plan-002-james-dixson-610e9b

## Verdict: REVISE
**Mode:** reading

## Strengths
- Investigation citations hold. Verified against source: `Op` enum at `model.rs:103-160`, `Mutation::{create,on,edge_add}` at `store.rs:67-88`, `ApplyReport.created` at `store.rs:128-130`, `Store::apply` at `:261`, `with_appspec` at `:193`, `with_blocking_edge_types` at `:186`, `Store::nodes` at `:230`; `AppSpec::{from_toml,load,kind,label_set,edge_type,transition_allowed,prepare_op,check_create}` at `appspec.rs:366-579`; ADR 0006 Consequences at `:143-149` says exactly what the plan quotes; `apps/issue.toml` transitions at `:86-114`; `apps/guidance.toml` kinds/statuses/`scope`/`supersedes` at `:20-63`; `open_store` copies in `formula.rs:75` and `gate.rs:95`, `ready.rs` uses `--iotas` + `MemoryJournal`.
- Approach is correctly layered: no new core ops are needed; `check_op` already covers `Set(status)`, `Close`, `Reopen`, `LabelAdd`, `EdgeAdd` (`appspec.rs:605+`), and blocking-cycle rejection is in `Store::validate` (`store.rs:454`).
- Epic DAG is acyclic and the single capability gate is reachable and frontloaded (blocks 1.1, condition does not depend on plan output).
- Prefix-resolution helper already exists (`gate.rs:102`, `ref_cmd.rs:229`) so 2.1's "unique prefix" is cheap.
- All mechanical checkers pass (below); most SC rows are RED now, as expected pre-execution.

## Concerns
| # | Severity | Basis | Concern | Recommendation |
| :-- | :-- | :-- | :-- | :-- |
| C1 | medium-high | measured: `grep -n AppSpecViolation crates/pim-core/src/error.rs` → `code() = "appspec_violation"`, `exit_code() = 2`; `grep -n Conflict store.rs:454-457` → cycle is `Conflict` | Issue 2.2 says an illegal transition is "rejected with `conflict`"; the core returns `appspec_violation` / exit 2, not `conflict` / exit 4. The findings-table exit contract omits `appspec_violation` entirely. SC6 says "stable codes" without naming them, so a test could pass against either. Only the cycle case (2.4) is genuinely `conflict`. | Fix 2.2 and the findings row to `appspec_violation` (exit 2), or state explicitly that the CLI remaps it and why. Name the expected code in SC6's verification (`grep -q appspec_violation`). |
| C2 | medium-high | measured: `grep -in appspec crates/pim-cli/src/{formula,gate,ref_cmd,prime}.rs` → only a prime summary string; none loads an AppSpec today | S2 ("validation on by default") + Issue 1.2 (migrate `formula`/`gate`/`ref` onto `open()`, which attaches the AppSpec) silently makes `formula pour` AppSpec-validated whenever `.pim/app.toml` exists. Formulas whose kinds are not declared in that app will start failing. Tests "pass unchanged" only because the test tempdirs have no `app.toml`. Separately, Issue 1.1 says `open()` errors `invalid_args` when no app is found unless `--no-app`, while R2 says the absence is an error "only for commands that write node content" — the two are contradictory. | Decide and write down one rule in 1.1: either `open()` returns `Option<AppSpec>` and each verb declares whether it requires one (R2's position), or the AppSpec is always attached (S2's position) and the behaviour change for `formula pour` is acknowledged with a test. Remove the contradicting sentence. |
| C3 | medium | measured: `bd show pim-yzx --json \| grep -c '"status": *"closed"'` → 1 (from nested `pim-mol-m2f`, status closed); `test ... -ge 1` → exit 0 while `pim-yzx` is `open` | SC13's closed-half is GREEN before execution (#384): `bd show` embeds related issues, so a closed neighbour satisfies the grep. Once 4.4 files the `pim-node` bead, SC13 passes without `pim-yzx` ever being closed. | `bd show pim-yzx --json \| jq -e '.[0].status == "closed"'`. |
| C4 | medium | measured: ready-check SC10 `bash scripts/harness-smoke.sh` → exit 0, holds_now=true | SC10 is GREEN today; it cannot distinguish 4.2's work from the current smoke script. | Add a discriminating assertion, e.g. `grep -q 'node create' scripts/harness-smoke.sh && bash scripts/harness-smoke.sh`. |
| C5 | medium | inferred: Issue 1.1 "unit tests for every branch using `tempfile`" + R1 "tests set cwd"; cargo runs unit tests in parallel threads and `set_current_dir` is process-global | Discovery tests that chdir will race each other and can leak a `GitJournal` write into the dev repo (R1's exact failure). | Make discovery take the start directory explicitly (`discover(cwd: &Path, args)`) and unit-test that; keep chdir-based coverage to integration tests via `Command::current_dir`. State this in 1.1. |
| C6 | medium | measured: `ls .pim` → No such file; `grep -rn app.toml skills/pim/SKILL.md scripts/harness-smoke.sh` → no hits | Nothing in the plan creates `.pim/app.toml`. With S2's default, a fresh project cannot run `pim node create` without `--app apps/issue.toml` or `--no-app`, and the shipped apps live in the pim source tree, not on the user's machine. | Add either a tiny `pim init --app issue` (copies/links the shipped spec) to Epic 1 or 4, or make the SKILL.md rule explicit that `--app` must point at an installed app file and have `skills/install.sh` install `apps/*.toml`. |
| C7 | low-medium | inferred: `Store<J: Journal>` is generic (`store.rs:136`); no `impl Journal for Box<dyn Journal>` exists (`grep -rn 'Journal for Box' crates/pim-core/src` → none); `ref_cmd.rs:118-125` dispatches with a `match` per backend | Issue 1.1's `OpenedStore` "exposes the `Store`" for two backends; the plan does not say how (enum, blanket `Box<dyn Journal>` impl in core, or a closure/`match` helper). Picking the blanket impl touches `pim-core`, which S5 says the plan does not do. | Name the mechanism in 1.1 (recommend an `enum Opened { Sqlite(Store<SqliteJournal>), Git(Store<GitJournal>) }` plus a `with_store(|s| ...)` helper, CLI-only). |
| C8 | low-medium | inferred: AGENTS.md "one coarse tracking issue per plan"; plan Upstream table is empty and no issue mentions filing one | Repo convention expects a coarse tracking issue; the plan neither files one nor says it is deferred to `/yf-beads-upstream` at execute. | Add one line under Upstream Issues: tracker is filed at execute via `/yf-beads-upstream`, or add it to 4.4. |
| C9 | low | measured: `grep -n '^## Objective' plan.md` → lines 18 and 19 | Duplicate `## Objective` heading. | Delete line 19. |
| C10 | low | measured: plan `created: 2026-10-22`; Upstream note and findings say "2026-10-23"; today is 2026-10-22 | Future-dated evidence lines. | Correct the dates. |
| C11 | low | inferred: SC5 verification greps only test names containing `node_` | SC5 claims "both backends" but nothing in the command checks a git-backend test exists. | Add `grep -q node_.*git` (or name tests `node_git_*`) to the verification. |
| C12 | low | inferred: SC4 `! cargo run ... \| grep -q -- --iotas` passes vacuously if the build fails | Weak criterion. | `cargo run -q -p pim-cli -- ready --help \| grep -q -- --db && ! ... \| grep -q -- --iotas`. |

## Measurements
| Check | Command | Exit | Note |
| :-- | :-- | --: | :-- |
| doc_lint | `uv run $S/doc_lint.py --path $P/plan.md --json` | 0 | PASS, 0 errors 0 warnings |
| plan_extract | `uv run $S/plan_extract.py $P --json --strict` | 0 | 4 epics, 14 issues parsed |
| gate_consistency | `uv run $S/gate_consistency.py $P --json` | 0 | PASS, 3 gates, 1 evaluated |
| check_amendment_log | `scripts/check_amendment_log.py` | absent | repo checker not present |
| check-req-coverage | `scripts/checks/check-req-coverage.py` | absent | repo checker not present |
| okf reindex | `uv run $S/okf.py reindex --check $P --json` | 0 | clean |
| plan_manager audit | `uv run $S/plan_manager.py audit $P --json-output` | 0 | pass, okf_native |
| ready-check | `uv run $S/plan_manager.py ready-check $P --json` | 3 | not ready: no red-team verdict yet (expected); SC1, SC10 hold now; SC2-9, 11, 11b, 13 RED; SC12 not-yet-dischargeable |
| test-name probe | `cargo test -p pim-cli -- --list` | 0 | 19 tests; 0 matches for `node_`, `edge_`, `comment`, `convenience`, `appspec_reject`, `discovery` — SC3,5-9 are honestly RED |
| SC2 now | `grep -l 'fn open_store' crates/pim-cli/src/*.rs \| wc -l` | — | 2 (formula.rs, gate.rs) — RED as expected |

## Missing
- An `app.toml` bootstrap path (C6).
- The `OpenedStore` backend-dispatch design (C7).
- The CLI's expected error code for AppSpec rejections stated once, used by 2.2, 2.4, SC6 and SKILL.md (C1).
- G3 from `apps/guidance.toml` (supersedes connects same-kind nodes) is unenforced by the AppSpec; Issue 3.2 handles G1 and G2 in the CLI but not G3. One sentence in 3.2 either enforcing it or listing it as deliberately absent.
- Issue 4.2 re-runs `skills/install.sh`, which writes outside the repo; note this as an operator-side effect or make it a documented manual step.

## Gate Assessment
One capability gate (Rust toolchain) blocking 1.1 with a runnable probe and install instructions; condition does not depend on anything inside its `Blocks` set, and it sits at the earliest position. Start and Reconcile gates are standard. No frontloading misses; no gates missing — every issue's preconditions are produced by a declared predecessor (`store.rs` from 1.1, verbs from 2.x) or by the toolchain gate.

## Upstream Assessment
`gh issue list` returning `[]` is a reasonable no-upstream basis and the originating bead `pim-yzx` is correctly identified and resolved by 4.4. The only gap is the repo's own convention of one coarse tracking issue per plan (C8). Follow-on dispositions (binding wrappers deferred to beads with `discovered-from`) are specific enough.

## Resolutions

All concerns resolved by the main session on 2026-10-22 (G3 and the install.sh side effect from Missing also addressed in 3.2 / 4.2); pass frozen.
| Concern | Severity | Resolution | Actor | Status |
| :-- | :-- | :-- | :-- | :-- |
| C1 appspec_violation vs conflict | medium-high | Findings row, 2.2, 2.4 and SC6 now name `appspec_violation`/exit 2 for AppSpec rejections and `conflict`/exit 4 only for cycles; SC6 greps the code in tests/node_cli.rs | main-session | resolved |
| C2 AppSpec default contradiction / formula pour | medium-high | 1.1 rewritten: `open()` returns `Option<AppSpec>`; each verb declares `AppPolicy::Required|Optional`; ref/gate/formula/prime/ready are Optional; the formula-pour-validated-when-app-exists change is acknowledged and tested in 1.2; R2 rewritten to match | main-session | resolved |
| C3 SC13 green before work | medium | SC13 now `bd show pim-yzx --json | jq -e '.[0].status == "closed"'` | main-session | resolved |
| C4 SC10 green before work | medium | SC10 now also requires `grep -q "node create" scripts/harness-smoke.sh` | main-session | resolved |
| C5 chdir discovery tests race | medium | 1.1: `open(&StoreArgs, cwd: &Path)` takes cwd explicitly; unit tests never set_current_dir; chdir only in integration tests via Command::current_dir on tempfile repos | main-session | resolved |
| C6 no app.toml bootstrap | medium | New Issue 1.4 `pim init [--app issue|guidance|provenance|<path>]` embeds the shipped apps via include_str! and writes .pim/app.toml; SC4b added | main-session | resolved |
| C7 OpenedStore dispatch unstated | low-medium | 1.1 names `enum Opened { Sqlite(Store<SqliteJournal>), Git(Store<GitJournal>) }` + `with_store` helper, CLI-only, no core change | main-session | resolved |
| C8 tracker issue unfiled | low-medium | Upstream Issues note: tracker filed at execute start via /yf-beads-upstream + stamp-tracker | main-session | resolved |
| C9 duplicate Objective heading | low | Removed | main-session | resolved |
| C10 future-dated lines | low | Dates corrected to 2026-10-22 | main-session | resolved |
| C11 SC5 git backend unchecked | low | SC5 now requires both `node_git_` and `node_sqlite_` test names to list | main-session | resolved |
| C12 SC4 vacuous on build failure | low | SC4 now asserts `--db` is present AND `--iotas` absent | main-session | resolved |
