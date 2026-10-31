---
type: Review
okf_spec: OKF-PLAN
description: Independent second reading APPROVE; prior cross-phase and schema-consistency clarifications hold, with no new revision concerns.
---
# Plan Red-Team: plan-013-james-dixson-079bc7

## Verdict: APPROVE
**Mode:** reading

Pass index 2. C1 and C2 are adequately resolved in both the plan and repair contract. No new blocking contradiction or necessary scope expansion was established. Approval concerns the plan’s readiness for the stated handoff—not implementation correctness or completed validation.

## Strengths

- **C1 now binds the actual cross-phase failure.** Issue 1.2 and contract C5 explicitly require valid-metadata/schema databases containing unknown typed Ops to refuse in both DELETE and closed-WAL-header modes without changing protected bytes or sidecars, including destruction. Shared decoding must cover the store’s namespaces; metadata acceptance cannot authorize premature conversion. This directly addresses the current SQLite-open → application-fold → replay sequence.
- **C2 is appropriately conditional.** Issue 2.1 and C4 require comparison of actual native schema output. Changed output requires master confirmation for the narrow generated schema/model refresh and the existing `test_schema_is_current`; unchanged output requires evidence. Neither blind regeneration nor stale generated artifacts is permitted. This is maintenance contingent on the chosen repair, not a new binding programme.
- **Production repair surfaces match the defects.** SQLite admission/initialization and application open-mode propagation address #17/#18. Shared typed journal deserialization and actual SQLite/Git consumers address #21. The contract does not mistake an annotation, a harness decoder or a synthetic observation for repaired production behavior.
- **The accepted sidecar boundary is preserved.** The retained operator answer is “Accept bounded refusal (Recommended)”. C3 permits unsupported refusal where coherent no-write admission cannot be established, while preserving DB/sidecars and supporting clean current stores, new creation and memory. It does not convert that permission into recovery, copying, locking architecture or universal race-safety claims.
- **Identity protections are specific rather than overbroad.** All thirteen Ops, unit variants, Iota and flattened payloads receive negative tests, while arbitrary property values, optional/default fields, custom references and valid identity/provenance receive positive tests. Birth-ID derivation and patch targets remain distinct.
- **H0 transition requirements address the existing control mechanisms.** The current controls target D17/D21 expected defects; current report tests assert those defects; the adversarial runner distinguishes identical mutations from real forgeries. C6–C7 and Issue 3.1 explicitly require coordinated changes rather than merely changing expectations:
  - Original expectations first produce `UnexpectedDefectPass` after real repair.
  - Expected-defect controls move to still-defective D22.
  - Repaired-property controls introduce actual refusal/preservation/identity failures.
  - Matching baselines, changed observations, named assertions, exact verdicts and diagnostics are required.
  - Consistent nonconformance remains exit 1; contradictory evidence remains exit 2; a genuinely usable narrow profile can exit 0.
- **Test selection is an explicit obligation.** The current gate selects particular backend and harness targets, so adding test files alone would not ensure execution. Issues 3.1/3.2 and C8 expressly require including new targets when existing selectors omit them, nonzero selection and exact integration-commit validation.
- Historical evidence stays immutable; D18 becomes live evidence; D22 continues to prevent full safety certification. The plan does not claim H0 bootstrap success establishes universal correctness.

## Concerns

| # | Severity | Basis | Concern | Recommendation |
| :-- | :-- | :-- | :-- | :-- |

No new concerns requiring plan revision. Prior C1/C2 are resolved at the planning-contract level; their implementation outcomes remain unverified.

## Measurements

Commands ran read-only from `/Users/james/workspace/dixson3/pim`. Let `P` denote `docs/plans/plan-013-james-dixson-079bc7`.

| Check | Command | Exit | Note |
| :-- | :-- | --: | :-- |
| C1 resolution text | `rg -n 'Explicit cross-phase case\|Metadata/schema recognition alone' "$P/design/repair-contract.md" "$P/plan.md"` | 0 | Matched C5 and Issue 1.2. Full surrounding text was also read; it includes both journal modes, destructor preservation and store-wide shared decoding. |
| C2 resolution text | `rg -n 'test_schema_is_current' "$P/design/repair-contract.md" "$P/plan.md"` | 0 | Matched C4 and Issue 2.1. Both require actual comparison and conditional master confirmation. |

`P` is presentation shorthand; the executed commands used the full relative paths.

No candidate repair, production test suite, H0 run or generated-schema comparison was executed in this reading pass. These measurements establish the resolution text, not future behavioral success.

## Missing

No additional planning artifact or scope decision is required by this review.

Outstanding execution evidence is correctly declared as future issue output: semantic baseline failures, repaired production tests, cross-phase preservation, schema-impact comparison, effective control deltas, integrated H0 results and independent implementation review. Their present absence is not a planning defect.

One concrete implementation check deserves attention without changing the contract: the existing app test `discovery_with_store_writes_and_reopens_on_both_backends` opens another handle without explicitly dropping the first. Do not assume every retained test represents clean closed-store admission. Execute the retained suite against the chosen bounded policy, distinguish live-handle admission from clean reopen, and resolve any actual mismatch transparently rather than deleting sidecars or relabelling valid H0 cells. C3/C5/C8 already require that discipline.

## Gate Assessment

The dependencies are coherent: baseline cases precede both repairs; combined regressions and H0 transition follow both; integrated validation follows those results.

The added cross-phase case couples Issues 1.2 and 2.1 without introducing a gate cycle. Issue 1.2 expressly retains that combined failing case until both repairs land; it must not be presented as fully discharged merely because metadata-only admission tests pass.

Standing authorization does not claim that the operator individually reviewed this future plan. Master verification of the exact reviewed scope/hashes precedes intake; prospective execution provenance belongs to the fresh executor. Conditional schema maintenance returns to master only if the actual implementation requires it.

No new recovery, YF, binding or approval programme is needed. Real preservation failures block delivery; tooling obstacles cannot waive product checks.

## Upstream Assessment

The retained issue bodies and triage support including exactly #17/#18/#21. Each has concrete production tasks and subsequent validation obligations. Reconciliation is appropriately delayed until demonstrated delivery.

#47 remains an excluded facade-coercion follow-up. Raw duplicate-key validation and universal birth-hash validation are explicitly outside this repair rather than silently claimed as solved.

#19/#20/#22 remain unresolved. D22 must remain a real measured defect and full `current-format-safety` certification must continue to refuse. #27/#36 remain partial; #46 bookkeeping remains deferred and nonblocking. Nothing in the two resolutions authorizes closing these broader or separate owners.

**Conclusion:** the revised plan is converged for this reading pass. Proceed through master scope/hash verification and the authorized fresh-executor handoff, retaining all stated production and evidence gates.

## Resolutions

| Concern | Severity | Resolution | Actor | Status |
| :-- | :-- | :-- | :-- | :-- |

No concerns to resolve. Frozen on presentation. Independent read-only dispatch: `b7cd836d-e6d0-48c`; main session wrote the returned report and matching review-pass log entry. Execution-mode pass 3 still precedes readiness.
