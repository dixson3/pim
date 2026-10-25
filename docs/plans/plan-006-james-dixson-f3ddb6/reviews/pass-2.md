---
type: Review
okf_spec: OKF-PLAN
description: Second independent reading pass approves again; one measured cold-build cost concern and two low clarifications, none blocking.
---
# Plan Red-Team: plan-006-james-dixson-f3ddb6

## Verdict: APPROVE
**Mode:** reading

## Strengths

- **Authority boundary is stated once and repeated consistently.** Plan, `references/decision-authority.md`, `upstream-triage.md` and `references/upstream-7.md` agree: design and probes only; ADRs stay proposed in `design/`; #7 stays open with a `partial` disposition; stable edge-instance identity is a preference to test. No issue text drifts toward implementation.
- **Pass-1 resolutions hold against the current text.** C1: the Approach now specifies the `probes/run.sh` contract (one named target, sibling manifest, `mktemp -d` target/store, `--locked`, EXIT trap, exit propagation, negative controls) and a disposable-copy arrangement for the unchanged binding recipe. C2: Issue 5.2 requires a fresh read-only review of the finished package recorded in `evidence/final-handoff-review.md`, and SC6 names it. Both were re-read in `plan.md`, not taken from the pass-1 table.
- **Premise anchors re-verified in source.** `readiness.rs:204-216` returns satisfied for `node.tombstoned`; `merge.rs:198-209` `insert_edge` replaces `edges_out[i]` and inserts a new incoming entry without removing the old one; `store.rs:376-392` zeroes and re-derives `EdgeId` on public apply. The plan treats the stale-incoming-index effect as a probe question, not a confirmed bug — correct given no reproducer ran.
- **Lifecycle-before-identity is enforced structurally** (3.1 depends-on 2.2) rather than by a gate, which is the right instrument for ordering that needs no operator attention.
- **Evidence layers are kept apart** with labelling obligations (baseline on real backends vs. model results that cannot certify production or a future client), and SC2-SC5 require nonzero case counts rather than file existence.
- **Isolation contract is compatible with the repository.** Root `Cargo.toml` lists explicit members with no glob over `docs/`, so a nested `probes/` package with its own `[workspace]` is not pulled into `--workspace` builds, clippy or fmt; path dependencies into unchanged member crates resolve normally and leave root `Cargo.lock` untouched. Binding-parity prerequisites (`jq`, `node`, `uv`, `cargo`) are present on this host.
- **Checkers pass**: doc_lint, strict extraction (9 issues, 8 edges, 6 criteria, 0 unparsed), OKF reindex check and portability audit all exit 0.

## Concerns

| # | Severity | Basis | Concern | Recommendation |
| :-- | :-- | :-- | :-- | :-- |
| C1 | low-medium | measured: `CARGO_TARGET_DIR=$(mktemp -d) cargo build --locked --offline -p pim-core -p pim-sqlite -p pim-git -p pim-cli --tests` → exit 0 in 21.4 s wall, 2m27 s CPU, 1.5 GB target dir on this host | The `run.sh` contract mandates a fresh `mktemp -d` **target** directory per invocation, so every SC2-SC5 run is a cold build of the pim dependency tree (gix, rusqlite bundled) plus the probe crate. On this machine that is roughly 25-40 s per row and ~6 GB of write-then-delete across the four rows; on a slower host or under the red-team execution-pass 60 s bound it is likely to time out, which would be recorded as a failed criterion rather than a slow one. The fresh-per-run requirement protects the store, not the build cache. | Keep the store directory fresh per run, but let the target directory be supplied via an env override (e.g. `PIM_PROBES_TARGET_DIR`, must be outside the checkout) with `mktemp -d` as the default. Record which mode a given evidence run used. |
| C2 | low | inferred: Issue 5.1 says "verify no production diff against execution-start commit" while the Approach enumerates the protected path set; plan bookkeeping commits (`plan.md`, `log.md`, `evidence/`, `design/`) will legitimately differ from execution start. | A literal reading of 5.1 would flag the plan's own bundle writes as a production diff, or a lenient one would skip the check. The intended scope exists in the Approach but 5.1 does not cite it. | In 5.1 (or 5.2's validation report), name the diff scope explicitly: `git diff --stat <exec-start> -- crates apps Cargo.lock Cargo.toml schemas` (adjust to the Approach list) must be empty; anything under the plan directory is expected. |
| C3 | low | inferred: Issue 4.1's current-backend measurements (append/replay/snapshot/sync/cold-rebuild equivalence, closed Op decoding, version refusal) do not consume 3.2's output, yet 4.1 depends-on 3.2 only. | The DAG is fully serial. The baseline half of 4.1 could run alongside Epics 2-3, and freezing legacy bytes early would give 2.1/3.1 fixtures to cite. This is a scheduling choice, not a defect. | Optionally split 4.1 into a baseline-fixtures issue (depends-on 1.2) and a merge/migration-contract issue (depends-on 3.2). If left as is, no change needed. |

None of these blocks approval.

## Measurements

| Check | Command | Exit | Note |
| :-- | :-- | --: | :-- |
| doc_lint | `uv run $SKILL_DIR/scripts/doc_lint.py --path <plan>/plan.md --json` | 0 | PASS, 0 findings |
| plan_extract | `uv run $SKILL_DIR/scripts/plan_extract.py <plan_dir> --json --strict` | 0 | 5 epics, 9 issues, 8 edges, 2 gates, 6 SC, 9 risks, 0 unparsed |
| gate_consistency | `uv run $SKILL_DIR/scripts/gate_consistency.py <plan_dir> --json` | 2 | INCONCLUSIVE: no issue-kind Blocks set; expected for Start/Reconcile-only plans |
| okf reindex | `uv run $SKILL_DIR/scripts/okf.py reindex --check <plan_dir> --json` | 0 | clean |
| plan audit | `uv run $SKILL_DIR/scripts/plan_manager.py audit <plan_dir> --json-output` | 0 | pass, okf_native |
| cold-build spike | `CARGO_TARGET_DIR=$(mktemp -d) cargo build --locked --offline -p pim-core -p pim-sqlite -p pim-git -p pim-cli --tests` | 0 | 21.4 s wall, 1.5 GB; temp dir removed; `git status --porcelain` empty after |
| pass-1 C1 evidence | `grep -n 'probes/run.sh\|disposable copy' plan.md` | 0 | holds (line 54) |
| pass-1 C2 evidence | `grep -n 'fresh read-only reviewer must' plan.md` | 0 | holds (Issue 5.2) |
| tooling | `command -v node jq cargo rustc` | 0 | all present; node v24.20.0 |

SC2-SC5 commands were not run: `probes/run.sh` does not exist yet, so they are `not-yet-dischargeable`, which is the expected pre-execution state. No SC is green before any issue has run.

## Missing

- An explicit diff scope for the "no production change" check (C2).
- A statement of which target-dir mode (fresh vs. cached) each evidence run used, if C1 is adopted.
- Nothing missing against #7's requested outputs: lifecycle ADR with alternatives and app-by-app examples (2.2), default vs. historical query/traversal policy (2.2 policy matrix), migration and merge contracts (4.1), executable probes for hidden blockers, followability, cross-app consistency, concurrency and replay equivalence (1.2, 2.1, 3.1, 4.1).

## Gate Assessment

Start Gate: human consent to investigate; condition depends on nothing produced inside the DAG. Correct and earliest-legal.

Reconcile Gate: auto on all beads closed; no cycle.

No mid-run human gate is warranted. The only decision an operator could be asked for mid-run is architecture acceptance, and the plan explicitly keeps that outside the DAG because its evidence does not exist before 5.2. Ordering between lifecycle and identity is enforced by dependency edges, which is cheaper than a gate and correct here. No frontloading miss.

Precondition cross-check: 1.2 needs 1.1's scenario IDs (declared); 2.1 needs 1.2's fixtures and wrapper (declared); 3.1 needs 2.2's dispositions (declared); 4.1 needs the wrapper and fixtures (transitively declared); 5.1 needs runnable probes and an execution-start commit (the latter is recorded by the execute session's log, not an issue — acceptable); 5.2 needs 5.1's review (declared). No unmet preconditions.

## Upstream Assessment

`#7 partial`, resolved-by 5.2, is accurate. The captured issue asks for an ADR before implementation and states "this issue authorizes context capture, not a lifecycle migration"; the plan delivers the ADR package and leaves implementation as a recorded remainder. The plan does not treat the operator's option-B lean as a decision, does not equate historical Close with archive, and does not treat replay's same-ID acceptance as a public update API — all three distinctions the issue asks to preserve. Adjacent issues #8 and #9 and plan-003 encryption are excluded with interface-constraint capture only. No upstream write is authorized by the plan; routing through `yf-beads-upstream` is stated.

This was a read-only reading pass over the plan, pass-1, both findings, both references, triage, context, log and selected repository sources (`Cargo.toml`, `scripts/binding-parity.sh`, `readiness.rs`, `merge.rs`, `store.rs`, CI workflow). One sandbox build spike ran in a temporary directory and was removed; the working tree is unchanged. No investigation worktrees were accessed and no files were written.

## Resolutions

| Concern | Severity | Resolution | Actor | Status |
| :-- | :-- | :-- | :-- | :-- |
| C1 | low-medium | `run.sh` contract now keeps the store/fixture-output directory fresh per run, accepts `PIM_PROBES_TARGET_DIR` (must resolve outside the checkout) with `mktemp -d` as default, and prints the selected target mode for evidence. Evidence: `grep -n 'PIM_PROBES_TARGET_DIR' docs/plans/plan-006-james-dixson-f3ddb6/plan.md` → exit 0. | main-session | resolved |
| C2 | low | Issue 5.1 names the exact diff scope (`git diff --stat <execution-start> -- crates apps Cargo.toml Cargo.lock rust-toolchain.toml scripts examples skills` empty; plan-directory changes expected). The reviewer's suggested `schemas` root path does not exist; generated schemas live under `crates/pim-py/schema/` and are covered by `crates`. Evidence: `grep -n 'git diff --stat <execution-start>' docs/plans/plan-006-james-dixson-f3ddb6/plan.md` → exit 0. | main-session | resolved |
| C3 | low | Split adopted: 4.1 freezes legacy fixtures and baseline measurements (depends-on 1.2, runs alongside Epics 2–3); 4.2 writes the merge/migration contract and candidate cases (depends-on 3.2, 4.1); 5.1 now depends on 4.2. Plan has 10 issues. Evidence: `grep -n 'Issue 4.2' docs/plans/plan-006-james-dixson-f3ddb6/plan.md` → exit 0; strict `plan_extract` → exit 0. | main-session | resolved |

All concerns resolved by main-session on 2026-10-25. This pass is frozen. These are plan clarifications, not claims that execution deliverables have passed.
