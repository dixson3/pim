---
type: Review
okf_spec: OKF-PLAN
description: 'APPROVE: deletion investigation is feasible and correctly constrained; nonblocking input-hash, schedule-budget and authority-race refinements recorded.'
---
# Plan Red-Team: plan-009-james-dixson-5e14fc

## Verdict: APPROVE
**Mode:** reading

The plan is suitable for operator review and approval **as a design/probe investigation**, not implementation or acceptance of a deletion policy. No blocking finding was established. The concerns below are execution-time refinements, not grounds to reopen the accepted lifecycle direction.

## Strengths

- **Authority is explicit and internally consistent.** The objective, scope, decision-authority reference and Start Gate distinguish planning, investigation execution, eventual ADR acceptance and publication. The user’s request to plan #24 does not authorize execution.
- **The accepted participation decision is correctly applied.** RQ-1 plus AD-3 activates shared P-style, app-opt-in curation alongside views. The plan does not reuse the superseded “no shared requirement” premise.
- **C versus L is a genuine constrained comparison.** L receives the same frozen obligations as C, but releasing prerequisites without completion or explicit, named, journaled edge removal must remain an AD-8 incompatibility or an explicitly unaccepted amendment. Hybrid results cannot replace failed L results.
- **Baseline observation is not promoted into policy.** Shipped tombstone-based readiness release, retained incident edges and unchanged completion state are separated from accepted AD-8. Source inspection corroborates this distinction.
- **Cross-namespace feasibility is treated honestly.** The plan does not generalize a same-namespace batch into global atomicity. It includes scoped handles, incoming ownership, partial authorization, interruption/retry and unknown effects.
- **Preview and survivors are substantial deliverables.** Snapshot identity, stale-preview handling, both incident directions, multi-ready sets, disconnected components, lost synchronization and all four survivor alternatives are included. Cancellation and replacement synchronization require authorization.
- **Evidence integrity has concrete defenses.** Frozen scenarios, stable assertion IDs, distinct shipped/model layers, unsupported dispositions, mutation tests and independent semantic review reduce the risk of reporting model coverage as shipped capability.
- **The dependency graph is practical.** Obligations precede baseline calibration; both candidates precede preview and concurrency work; synthesis follows those results; independent review follows synthesis. #15/#16 are calibration inputs rather than hidden repair prerequisites.

## Concerns

| # | Severity | Basis | Concern | Recommendation |
| :-- | :-- | :-- | :-- | :-- |
| C1 | low | measured: M2 `ctx_execute` reference-manifest comparison → exit 0; output: `upstream snapshot count=12; in input-hashes=0` | The present hash manifest covers six lifecycle/consumer inputs, but not the upstream snapshots, including #7’s accepted identity direction and #24’s investigation obligations. This is not blocking because Issue 1.1 explicitly requires source hashes and frozen fingerprints before candidate execution. | In Issue 1.1, include all normative upstream snapshots in the frozen manifest, identify their capture provenance, and distinguish locally pinned content from independently verified upstream authenticity. Consider pinning the archived scratch probe as well. |
| C2 | medium | inferred: the plan specifies bounded schedules and representative pairwise interactions, but leaves the numerical budget and selection algorithm to execution | The scenario dimensions are extensive. Without an explicit cap, “bounded” can still become expensive, while permitting `unsupported`/`not-run` dispositions can leave a nominally complete matrix with weak empirical coverage. This is an execution risk, not an established coverage defect. | Freeze schedule-generation rules, seed/order, maximum schedules and timeout budget in 1.1. Identify minimum actually executed cases per candidate, and distinguish genuinely unavailable APIs from untested model behavior. Explain why uncovered interactions cannot support stronger conclusions. |
| C3 | medium | inferred: stale-preview and authority requirements are present, but no explicit case names permission changes between preview and mutation | An unchanged graph snapshot does not necessarily imply unchanged authorization. Preview recomputation alone might not catch a permission revocation or newly unauthorized incoming owner. | Include a preview-to-apply authority-change case. Define whether authority is rechecked at mutation, whether any token binds authority context, and how denial/partial results avoid disclosing inaccessible identities. Keep this a candidate-contract test, not an ACL implementation project. |

## Measurements

These were read-only checks. No Rust tests, full suite, implementation, beads operations, commits or upstream writes were performed.

| Check | Command | Exit | Note |
| :-- | :-- | --: | :-- |
| M1: pinned evidence integrity | `ctx_execute` JavaScript: SHA-256 each entry in `references/input-hashes.json`; compare snapshot bytes with `git show <sourceCommit>:<source>` | 0 | All six hashes matched; all six snapshots were byte-identical to their sources at `30052b3`; every `git show` exited 0. |
| Baseline production drift | `git diff --exit-code 30052b3 HEAD -- crates Cargo.toml Cargo.lock` | 0 | No committed production/dependency drift across those paths. This is not an assertion about every working-tree file. |
| M2: manifest coverage and source corroboration | `ctx_execute` JavaScript: enumerate `references/upstream-*.md`, compare against manifest entries, count scratch tests, and extract targeted tombstone/namespace source clauses | 0 | Twelve upstream snapshots, zero in the six-entry manifest; three archived scratch tests. Source excerpts corroborate the central baseline mechanisms. |

M1 resolved the two lifecycle source paths omitted from the manifest using the bundled provenance: plan-008’s `design/operator-decisions.md` and `references/operator-review-record.json`. Both comparisons passed.

M2’s relevant source results:

- `crates/pim-core/src/appspec/readiness.rs:208`: the satisfaction expression includes `node.tombstoned`.
- `crates/pim-core/src/merge.rs:329–332`: `Op::Tombstone` sets the node tombstone flag; that branch does not remove edges or record completion.
- `crates/pim-core/src/store.rs:435–446`: mutation-target namespace mismatch and tombstoned targets are rejected.
- The archived scratch source directly asserts unchanged status/absence of `closed_at`, retained incident indexes, reverse-fold equality and unchanged state after failed batches.

The reported **29 existing tests plus three scratch tests passing** remains investigator-run evidence. This review checked the archived source and central production mechanisms but did not independently reproduce those runs. The finding already discloses that limitation accurately.

## Missing

No essential planning artifact or prerequisite was found missing.

The schedule budget, detailed authorization race case and expanded frozen-input manifest remain execution-time details. They belong in Issue 1.1 and the candidate/preview contracts, not in an unauthorized implementation undertaken during this review.

The final probe runner, validators, decision package and independent-review evidence do not yet exist. Their absence is expected for this proposed investigation and is not a failed criterion or evidence of completion.

## Gate Assessment

**Start Gate:** correctly placed before 1.1. Operator approval requires no artifact produced behind that gate, so there is no reachability cycle. It also prevents the planning request from becoming execution authority.

**Reconcile Gate:** appropriately follows execution closure and final review. It does not independently authorize publication, pushing or acceptance of the proposed ADR; those remain subject to the explicit authorization boundary in the plan.

No additional capability gate is justified merely because current APIs lack restore or cross-namespace atomicity: this investigation explicitly permits unsupported results and bundle-local models. Execution should still verify tooling and pinned-baseline availability before producing measurements.

The issue preconditions are accounted for through declared predecessors. The independent review depends on package completion, and the final validation rerun is assigned to that review issue.

## Upstream Assessment

The dispositions are consistent with the captured scope:

- **#24 included:** its required ADR, preview, deterministic probes and survivor alternatives are assigned.
- **#7 partial:** delivery informs the umbrella without closing it.
- **#23 input-only:** completed investigation and scoped acceptance are respected without rerunning the selection.
- **#15/#16 deferred:** used to calibrate defects rather than silently expanding this investigation into fixes.
- **#25/#8/#26 and #27–#30:** explicit handoffs preserve separation from ownership, synchronization, purge, format, identity implementation, conformance and emulator work.

Closing #24 must mean authorized delivery of the investigation, not acceptance or implementation of its recommendation. The plan already makes that distinction.

## Unresolved Resolution Rows

| Concern | Status | Actor | Required disposition / evidence |
| :-- | :-- | :-- | :-- |
| C1 | unresolved | — | Main records acceptance or deferral; execution’s frozen manifest covers normative snapshots and passes hash validation. |
| C2 | unresolved | — | Main records disposition; frozen coverage defines budget, selection rules and minimum executed cases, with untested combinations reported. |
| C3 | unresolved | — | Main records disposition; an authority-change scenario and explicit revalidation/refusal contract are included or exclusion is justified. |

No prior passes or prior resolved findings exist to re-verify. These unresolved nonblocking concerns do not change the **APPROVE** verdict.

## Resolutions

| Concern | Severity | Resolution | Actor | Status |
| :-- | :-- | :-- | :-- | :-- |
| C1 | low | Expanded references/input-hashes.json to 19 verified entries, including all 12 upstream snapshots and scratch probe, with capture provenance and authenticity limitation. Issue 1.1 requires these pins before candidate execution. Verified by SHA-256 comparison of every snapshot. | main-session | resolved |
| C2 | medium | Issue 1.1 now explicitly freezes schedule selection/order/seed, numerical maximums and time budgets, minimum actually executed coverage per mandatory family per C/L, and exclusions. Refusal/incompatibility observations do not become requirement passes; unavailable shipped APIs remain distinct from untested models. This resolves the planning omission, not future execution coverage. Evidence: plan.md Issue 1.1. | main-session | resolved |
| C3 | medium | Issue 2.3 now names preview-to-apply permission revocation/owner authority changes with an unchanged graph, mutation-time revalidation/token context and non-disclosing denial/partial outcomes. This resolves the test-design omission, not an ACL implementation. Evidence: plan.md Issue 2.3. | main-session | resolved |
