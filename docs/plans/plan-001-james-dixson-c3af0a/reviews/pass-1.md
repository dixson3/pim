---
type: Review
okf_spec: OKF-PLAN
description: "[red-team pass 1, reading] REVISE — 9 concerns, none high: index.md drift (measured), 6.1 not an ancestor of 8.1 so the harness gate is unenforced in the DAG, SC9 dischargeable by empty dirs, SC7 test placed in the wrong crate, cdylib link check should be frontloaded to Epic 1, S6 tracking issue has no owner, /yf-research close condition undefined, two hash schemes unexplained, tests must not use the dev repo's .git."
plan: plan-001-james-dixson-c3af0a
pass: 1
date: 2026-10-20
---
# Plan Red-Team: plan-001-james-dixson-c3af0a

## Verdict: REVISE
**Mode:** reading

## Strengths
- Every approach choice in the table cites the finding and line range it rests on; the four findings are themselves mostly `measured:` with `inferred:` items labelled and the uncorroborated ones (single iota schema, gix ergonomics, pyo3 link behaviour) carried forward as R1/R2/R6 rather than silently assumed.
- The premise correction in exp-002 (beads formulas do have `loop`/`expand`) is reflected in 4.1's grammar list and R5 — the plan did not keep the wrong premise.
- The Harness CLI gate is correctly placed after its evidence (6.1) and the plan says so explicitly; R9 names the mid-DAG cost honestly.
- Three capability-gate probes pass on this host now (measured: `cargo --version && cargo fmt --version && cargo clippy --version` → 0; node v24.20.0 satisfies ≥22.19 and `packages/durable` exists; `uv tool run maturin --version` → 0), so no gate is a surprise at execution.
- The pre-execution Success Criteria state is correct: every clause-form row is RED today (measured: SC9 `test -d crates/pim-node` → 1; SC12 grep → 2; `docs/adr` absent), so none can be satisfied by prior state (#384).
- Mechanical checkers pass: `doc_lint` PASS (0 errors), `plan_extract --strict` exit 0, `gate_consistency` PASS (6 gates, 4 evaluated), `plan_manager.py audit` pass.

## Concerns
| # | Severity | Basis | Concern | Recommendation |
| :-- | :-- | :-- | :-- | :-- |
| C1 | medium | measured: `uv run okf.py reindex --check <plan_dir> --json` → exit 1, verdict `drift`, 6 `missing` findings (both `diagrams/*`, all four `findings/*`) | `index.md` does not list the findings or the diagram. The bundle's portability claim ("cold reader understands the plan from the folder alone") is broken at the index level; the plan's Investigation Findings table links to files the index does not acknowledge. | Run `okf.py reindex` (apply mode) or add the six entries by hand; re-run `--check` to exit 0 before approval. |
| C2 | medium | inferred: Issue 8.1 `depends-on: 1.3, 2.6, 3.4, 4.3, 5.3, 6.4, 7.3`; 6.4 depends on 6.2, 6.3; nothing in that closure names 6.1 | The Harness CLI gate blocks 8.1 and its test is `bash scripts/harness-smoke.sh`, a 6.1 artifact — but 6.1 is not an ancestor of 8.1. 6.1 has no downstream consumer at all, so 8.1 can become ready (and the gate can be attempted) with 6.1 still open; the gate's "reads evidence produced by 6.1" claim is true in prose and unenforced in the DAG. | Add `6.1` to 8.1's `depends-on` (or make 6.4 depend on 6.1, since ADR 0010 should record the CLI-skill measurement anyway). |
| C3 | medium | inferred: SC9 Verification is `test -d crates/pim-node && test -d crates/pim-py` while the Criterion text is "bindings build and round-trip a node" | SC9 is dischargeable by two empty directories. It is the only criterion covering 6.2/6.3 and it measures nothing the issues promise (build, round-trip, build-time numbers). | Replace with a build/test clause, e.g. `cargo build -p pim-node -p pim-py` → exit 0 plus `cargo test -p pim-py roundtrip` (or `uv run --with maturin pytest` for the wheel); keep the dir check out. |
| C4 | low-medium | inferred: SC7 names `cargo test -p pim-core loop_terminates`, but 5.2's loop "implemented as a formula partial re-poured by the trigger" requires `pim-formula` (4.2), which itself depends on `pim-core` | A test in `pim-core` that re-pours a formula needs `pim-formula` as a dev-dependency of the crate it depends on. Cargo permits dev-dep cycles but the test more naturally lives in `pim-formula` or an integration crate; as written the SC command may grep zero tests and still exit 0 (cargo exits 0 on a filter that matches nothing). | Point SC7 at the crate that will own the test (`-p pim-formula` or a `crates/pim-tests` integration crate) and consider the same filter-matches-nothing hazard for SC5, SC5b, SC6b (all `-p pim-core <filter>`). |
| C5 | low-medium | inferred: exp-003 closes with "Follow-up experiment: a 20-line crate that depends on gix + rusqlite(bundled) and builds as napi cdylib and pyo3 cdylib"; the plan's first cdylib build is 6.2/6.3, after 2.1 and the whole of Epic 2 | The two uncorroborated link inferences (exp-003 §7) are the premise of S2 (embedding in scope) and of the bindings order in the Approach table, yet they are not converted to measurements until Epic 6. If gix or bundled SQLite fails to link as a cdylib on this host, Epics 2–5 have been built against an embedding story that may not hold. This is a frontloading miss, not a gate issue. | Add a half-day issue in Epic 1 (e.g. 1.4, depends-on 1.1): the 20-line spike crate, napi + pyo3 cdylib builds, record exit codes in `docs/adr/0010` stub or a finding. Or state explicitly that embedding failure is an acceptable late finding. |
| C6 | low | inferred: S6 says "one coarse GitHub tracking issue"; the Upstream Issues table is empty with a `no-upstream-issues` note; no issue in Epics 1–8 creates the tracking issue | The only declared upstream side effect has no owner. | Either drop the S6 clause or assign the tracking-issue creation to the start-of-execution step / 1.1 (via `/yf-beads-upstream`, not a raw `gh issue create`). |
| C7 | low | inferred: 7.1 and 7.2 invoke `/yf-research`, a multi-session beads-tracked skill with its own gate and coordinator loop; context.md notes it needs `bd ≥ 1.1.0` but the plan does not say how a `/yf-research` epic nests under a plan issue | An execution agent claiming 7.1 will pour a second beads epic and hit yf-research's own human gate. Whether 7.1 closes when the research is *started* or when it is *packaged* is undefined, and 7.3/8.1 depend on it. | State in 7.1/7.2 the close condition (research status `packaged` and `docs/research/00N-*/index.md` present) and that these issues are operator-driven across sessions. |
| C8 | low | inferred: 1.2 fixes `NodeId` = sha256 of the create iota; 2.2 fixes event id = BLAKE2b-256 (grite wire format); exp-002 §E also recommends "use both" random/short human ids | Two content-hash algorithms over two different preimages, plus a possible third short-id scheme, are implied without a stated reason. Not wrong, but ADR 0002 will have to explain it and 1.2 as written does not ask for that. | Add to 1.3 / ADR 0002's remit: node-id hash vs event-id hash, and why they differ (or unify on one). |
| C9 | low | inferred: 2.3 says project-local shape = "the project's own `.git`"; isolation and rebuild tests will write `refs/pim/*` | Tests that target the project's own `.git` leave refs behind in the pim repo. context.md confines side effects to the repo, which technically covers it, but stray `refs/pim/*` in the development repo would confound later 2.4 sync tests. | Require tests to use `tempfile` repos; project-local is a shape, not a test fixture. |

## Measurements
| Check | Command | Exit | Note |
| :-- | :-- | --: | :-- |
| doc_lint | `uv run doc_lint.py --path <plan>/plan.md --json` | 0 | PASS, 0 errors / 0 warnings |
| plan_extract | `uv run plan_extract.py <plan_dir> --json --strict` | 0 | 8 epics, 27 issues parsed |
| gate_consistency | `uv run gate_consistency.py <plan_dir> --json` | 0 | PASS, 6 gates, 4 evaluated |
| okf reindex | `uv run okf.py reindex --check <plan_dir> --json` | 1 | drift: 6 bundle files absent from index.md (C1) |
| plan_manager audit | `uv run plan_manager.py audit <plan_dir> --json-output` | 0 | pass, okf_native |
| Rust gate | `cargo --version && cargo fmt --version && cargo clippy --version` | 0 | cargo 1.99.1 |
| Node gate | `node --version` + `test -d ~/workspace/3rdparty/pi/packages/durable` | 0 | v24.20.0 ≥ 22.19; dir present |
| Python gate | `uv tool run maturin --version` | 0 | maturin 1.15.0 |
| SC9 pre-state | `test -d crates/pim-node` | 1 | RED before work, as expected |
| SC12 pre-state | `grep -q "Follow-on plan" docs/architecture.md` | 2 | RED before work, as expected |

## Missing
- No issue produces the `S6` tracking issue (C6).
- exp-007 recommendation 3 (read `jhonsfran/pi-durable-memory` and `kevinqz/optchat-durable` for extension shape before designing 6.2) is not carried into 6.2's text.
- Requirement 7's "loops possibly expressible as a formula partial that the store can re-trigger" is covered by 5.2, but the plan nowhere says what `on_close`/`on_gate_resolved` subscriptions mean across the git backend's multi-clone sync (does a trigger fire on a remote-originated close after fetch?). 5.3's ADR should be asked to answer it.
- No `Verification` for the Approach-level claim "core is front-end-free, no `println!`" (exp-001 §4 hard requirements). A one-line `! rg -n 'println!' crates/pim-core/src` clause would make the hard-requirement list checkable.

## Gate Assessment
- Rust / Node / Python capability gates: conditions are probes, all currently satisfiable (measured above); placement at the earliest consumer (1.1, 6.2, 6.3) is correct.
- Harness CLI verification: human, reads 6.1's artifact, so it cannot be hoisted — correct reasoning. Its `Blocks: 8.1` is reachable, but the DAG does not make 6.1 an ancestor of 8.1 (C2), so the gate can be reached with its evidence unbuilt.
- Start gate and Reconcile gate: standard.
- No gate cycles: no gate's condition depends on evidence inside its own `Blocks` set.

## Upstream Assessment
- `gh issue list` returned `[]` on 2026-10-20 (repo created that day); the `no-upstream-issues` marker is appropriate. No dispositions to assess. S6's single tracking issue is unassigned (C6).

## Resolutions

All concerns resolved by the main session on 2026-10-20; pass frozen.
| Concern | Severity | Resolution | Actor | Status |
| :-- | :-- | :-- | :-- | :-- |
| C1 index.md drift | medium | `okf.py reindex --write` run; `--check` now `clean` exit 0 | main-session | resolved |
| C2 6.1 not ancestor of 8.1 | medium | 8.1 depends-on now includes 6.1 (and 1.5); 6.4 also depends on 6.1 and ADR 0010 records the harness measurement | main-session | resolved |
| C3 SC9 dischargeable by empty dirs | medium | SC9 replaced with `cargo build -p pim-node` + `cargo test -p pim-node roundtrip` (list-guarded) + `uv run ... pytest crates/pim-py/tests`; 6.2/6.3 text names the roundtrip tests | main-session | resolved |
| C4 SC7 crate placement / empty-filter hazard | low-medium | SC7 moved to `-p pim-formula`; SC5/SC5b/SC6/SC6b/SC7/SC9 all guard with `-- --list | grep -q <filter> &&` so a filter matching nothing fails | main-session | resolved |
| C5 frontload cdylib link spike | low-medium | New Issue 1.4 `crates/pim-linkprobe` (napi + pyo3 cdylib of gix + rusqlite) writing `findings/exp-010-cdylib-link.md`; 6.2/6.3 depend on it; SC8b added | main-session | resolved |
| C6 S6 tracking issue unowned | low | New Issue 1.5 files the tracking issue via `/yf-beads-upstream` + `stamp-tracker`; SC8c added; 8.1 depends on 1.5 | main-session | resolved |
| C7 /yf-research close condition | low | 7.1/7.2 now state: operator-driven across sessions; close only at research status `packaged` with `docs/research/00N-*/index.md` present; research epic is separate from the plan epic | main-session | resolved |
| C8 two hash schemes | low | 1.3 / ADR 0002 remit now requires explaining node-id sha256 vs event-id BLAKE2b and whether the short id is a third scheme or a display prefix | main-session | resolved |
| C9 tests on project .git | low | 2.3 now requires `tempfile` repositories for all tests; project-local is a shape, never the dev repo | main-session | resolved |
