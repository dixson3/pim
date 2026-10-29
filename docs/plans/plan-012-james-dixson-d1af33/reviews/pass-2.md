---
type: Review
okf_spec: OKF-PLAN
description: "APPROVE reading pass 2: prior clarifications are incorporated; bounded feasibility and operator-only policy gates remain intact."
---
# Plan Red-Team: plan-012-james-dixson-d1af33

## Verdict: APPROVE
**Mode:** reading

This is a red-team recommendation, **not** operator approval, acceptance of P1–P3, authorization to execute, or capability certification. Continue to the required execution-mode review and readiness checks before presenting the plan to the master.

## Strengths

- **The three prior clarifications are incorporated substantively.** They change the actual execution obligations, not merely the resolution log:
  - Issue 3.1 and the corpus floor require effective namespace/app/spec verification after reopen on both backends, followed by an AppSpec-invalid mutation that must leave journal and projection unchanged.
  - Validated, unchanged captured-stream replay is explicitly distinct from deliberately malformed negative injection.
  - Four exact retained-suite commands are provided, with `surfaces` and `all` ownership and failure behavior.
- **The app-binding clarification matches an existing implementation seam.** `crates/pim-app/src/context.rs` exposes `Context::enter_user`, which refreshes configuration, resolves the binding and attaches its spec. The plan now requires observing that effective configuration rather than merely repeating an input digest. Deliberately unbound N1 remains separate.
- **Exact replay is feasible without introducing a competing engine.** `crates/pim-sqlite/tests/journal.rs` already demonstrates captured-iota append, exact projection comparison and rebuild. The proposed replay mode strengthens identity/provenance assertions without conflating this with malformed-input admission or SQLite transport sync.
- **The retained-suite selectors correspond to existing targets.** Inspection confirmed journal/sync targets across the selected backend packages, both CLI targets, all three named pim-node targets, and core/app/formula packages. Their presence supports the recipe’s feasibility; it does not establish that the unrun suites pass.
- **The foundation remains bounded.** The 21-family profile, named backend stages, four Git schedules, six CLI cells and selected fresh D17/D21/D22 companions provide a concrete execution floor without making every upstream repair a prerequisite.
- **Bootstrap and certification remain meaningfully different.** Separate execution outcomes and semantic statuses, explicit denominators, unexpected-defect-pass handling, negative controls and a positive certifier control prevent a successful bootstrap from silently certifying defective or absent capabilities.
- **Source authority and data protection remain explicit.** Historical evidence is immutable; logical regeneration requires mappings; exact replay preserves identity/provenance. All probes target owned scratch stores, never actual beads or operator data.

## Concerns

| # | Severity | Basis | Concern | Recommendation |
| :-- | :-- | :-- | :-- | :-- |

None identified in this reading pass. No additional concern is warranted merely to extend the review loop.

## Prior-Pass Resolution Assessment

| Prior concern | Assessment | Evidence inspected |
| :-- | :-- | :-- |
| C1 — App binding after reopen | Addressed in the plan text; implementation remains future work. | Issue 3.1 and the second mandatory-floor bullet require effective binding/spec verification, invalid-write rejection and unchanged journal/projection on both backends. `Context::enter_user` supplies the actual resolution seam. |
| C2 — Valid replay versus injection | Addressed without broadening production admission scope. | The strict-admission section explicitly defines two scratch-only stream modes and prohibits malformed injection from becoming an ordinary-loader bypass. |
| C3 — Retained-suite selectors | Addressed with concrete commands and mode ownership. | Verification packaging lists all four commands, preserves missing-target/zero-selection failures and labels previously unmeasured suites as execution obligations. |

These are independent reading assessments, not fresh measurements of the prior resolution commands. The next execution-mode pass must rerun the recorded resolution evidence.

## Review Evidence and Limits

Read directly:

- `plan.md`, `scope-answers.md`, `upstream-triage.md`
- `design/corpus-contract.md`
- `design/current-format-contract.md`
- `reviews/pass-1.md`, including its resolutions
- `reviews/conformance.md`
- `findings/exp-001-real-backend-seams.md`
- Preserved upstream #36 and #27 bodies
- `crates/pim-app/src/context.rs`
- Relevant portions of `crates/pim-sqlite/tests/journal.rs`
- Existing integration-test target paths under `crates/`

No commands, runtime suites or bundle checkers were executed in this reading pass. Investigator results and prior checker receipts remain attributed evidence, not measurements by this reviewer. No repository files were edited, investigation worktrees accessed, or real beads/operator stores probed.

## Missing

No approval-blocking omission was established for the bounded scope.

The actual manifest, assertion-level authority mappings, fresh defect signatures, adapters, classifier, preservation receipts and repeatability reports are implementation deliverables. Their absence during planning is expected.

The next pass must perform the installed execution-mode procedure: full applicable bundle checkers, clause-form success-criterion commands and prior resolved-evidence checks. Expected failures caused by not-yet-created implementation artifacts must be distinguished from defective criteria or checker failures.

## Gate Assessment

The policy gate remains reachable and appropriately frontloaded. P1–P3 are already available for operator review; their acceptance does not depend on evidence produced inside the blocked issue set. Issue 1.1 can inventory current source without publishing new policy, while Issue 1.2 and subsequent implementation remain gated.

The file-existence test is explicitly only a consent-record check. Actual authorization requires the master-session operator’s answer, the accepted decision set and matching reviewed digests. Neither this review’s APPROVE nor a green existence test substitutes for that authority.

The issue chain supplies the required predecessor artifacts: inventory and accepted policy precede schemas, fixtures precede adapters, adapters precede classification, and those precede surface and repeatability evidence. No new dependency cycle or unmet planning precondition was found.

If execution reveals a conflict with accepted semantics or a need for new policy, the affected work must return to the master. Study authorization cannot accept unknown results.

## Upstream Assessment

The partial dispositions remain consistent with the preserved current #36/#27 bodies:

- **#36:** finite real-backend bootstrap, loader, reporting and certification machinery—not universal capability certification or whole-issue completion.
- **#27:** explicitly accepted bounded policy and inventory—not production admission/recovery repairs, migrations or active-store obligations.

#14–#22 retain individual ownership. Fresh D17/D21/D22 companions do not imply that the other defects have been reproduced or resolved; historical/current-not-run records remain explicit. Unexpected passes trigger review, not closure.

The plan does not release #40 prerequisites, implement #28/#39, introduce a BPMN/ontology model, expand native bindings, or absorb plan-011 tooling. No additional scope or architectural acceptance is recommended.

## Resolutions

| Concern | Severity | Resolution | Actor | Status |
| :-- | :-- | :-- | :-- | :-- |

No concerns. **Final status:** resolved; pass frozen.
