---
type: Review
okf_spec: OKF-PLAN
description: "APPROVE: lifecycle investigation covers issue 23; one nonblocking consumer-traceability clarification."
---
# Plan Red-Team: plan-008-james-dixson-c340b7

## Verdict: APPROVE
**Mode:** reading

The plan adequately covers the #23 design investigation without authorizing production implementation or selecting a lifecycle model. One nonblocking traceability clarification would strengthen execution. Approval here is the review verdict, not operator consent to execute or acceptance of the eventual ADR.

## Strengths

- **Genuine views-only comparison.** V prohibits per-object participation disguised as view configuration and workflow writes performed merely to hide records. Shipped predicates and proposed richer predicates receive separate treatment. Freezing observable outcomes before implementing candidates, while avoiding shared hidden selection/satisfaction logic, addresses the principal bias identified in EXP-001.
- **Optional classes remain optional.** C is a bounded cross-cutting comparison, not a fourth mutually exclusive visibility mechanism. Derived classification versus independent registers, Active-as-progress, torn combinations, unmapped/no-class queries, supersession and reassessment are explicit. Rejecting universal classes remains a valid result.
- **Participation and edge semantics are separated appropriately.** P/D cover independent node/edge registers, coupling, overrides, clearing, re-inclusion, local narrowing and AppSpec rebinding. The plan distinguishes view exclusion from operational dependency participation and requires blocker identities rather than counts. Completed-but-included and unfinished-but-excluded cases prevent completion and participation from collapsing into one predicate.
- **Effects, merge and history have concrete obligations.** Both arrival orders, duplicate delivery versus distinct retries, losing transitions, same-class and boundary events, reclassification, and zero replay/rebuild/sync effects are specified. Event ordering is tested separately from convergence. Historical queries must identify cutoff and AppSpec interpretation; wall-clock history and exactly-once effects are not assumed.
- **Legacy authority removal is addressed rather than deferred away.** The plan requires a contract for removing core open/closed authority, preserved disposable fixtures and explicit Close/Reopen interpretation. It forbids silently translating Close into exclusion.
- **Non-beads workloads constrain the comparison.** NB-1–NB-6 are mandatory coverage inputs, including guidance, claims, cyclic ontology relations, cross-app linkage, durable completed records and ephemerality. Readiness and scheduling DAGs are not promoted into universal memory semantics.
- **Scope and evidence discipline are strong.** Current-library observations, executable candidate models and proposed contracts are distinct. Known library defects are controls, not evidence against an alternative. Production files, prior evidence and real stores remain immutable. Independent semantic review examines probes and source-backed claims rather than accepting validator success alone.

## Concerns

| # | Severity | Basis | Concern | Recommendation |
| :-- | :-- | :-- | :-- | :-- |
| C1 | low-medium | inferred: reading Issue 1.1, SC1 and the plan-007 handoff suggests that explicit coverage accounting is stronger for #23 question groups and NB-1–NB-6 than for the selected consumer requirements. | “Selected plan-006/007 evidence” leaves some discretion about which adoption constraints receive an explicit disposition. In particular, the three independent default filters, claim/resume eligibility and explicit container completion could be represented by broader lifecycle scenarios without preserving their consumer-specific distinctions. This is a traceability risk, not a demonstrated omission or approval blocker. | In Issue 1.1’s coverage manifest, identify the relevant plan-007 requirement IDs and handoff questions, with an explicit tested, proposed-contract, or deferred disposition and rationale. Preserve the distinction between consumer requirements and observed bd divergences; do not require a full #29 conformance suite. |

## Measurements

| Check | Command | Exit | Note |
| :-- | :-- | --: | :-- |
| Plan-007 input availability | `cd /Users/james/workspace/dixson3/pim && test -s docs/plans/plan-007-james-dixson-fe4b4c/capture/requirements.md && test -s docs/plans/plan-007-james-dixson-fe4b4c/capture/handoff.md && test -s docs/plans/plan-007-james-dixson-fe4b4c/capture/non-beads-scenarios.md` | 0 | measured: the three input files exist and are nonempty; this does not validate their substantive claims. |

This was a reading pass. The governing references, EXP-001, scope, conformance report and the three plan-007 inputs were read. EXP-001’s test results and the conformance measurements were not independently rerun and are not presented as this review’s measurements. Future probe artifacts and SC guards were not executed; their absence before execution is not a plan defect.

## Missing

- No material planning gap identified within the stated design-only scope.
- Explicit consumer-requirement disposition IDs would improve traceability as described in C1.
- Actual candidate results, final contracts and the recommendation are intentionally future deliverables. Their absence does not justify rejection of this plan.

## Gate Assessment

The start gate precedes oracle capture and requires operator consent and a fresh execution session. It does not depend on evidence produced by the work it blocks.

The reconciliation gate follows completed execution work. Its instructions retain separate landing/publication authorization and do not treat completion as ADR acceptance. Neither gate appears circular or unnecessarily late.

The issue dependency chain is coherent: frozen inputs precede calibration; calibration precedes V and P/D models; optional-class comparisons depend on those models; merge/history integrates all candidates; synthesis precedes independent review. No undeclared dependency on finalized beads apps, emulator completion or downstream implementation is apparent.

EXP-001 provides a reasonable basis for proceeding with bounded probes. It does not establish that every proposed semantic capability already exists, and the plan correctly treats unsupported APIs as explicit limitations. No additional capability gate is warranted merely to decide the lifecycle questions the investigation exists to answer.

## Upstream Assessment

The #23 inclusion is appropriate: the proposed ADR, executable views-only comparison, optional-class counterexamples, merge/history contracts and independent review match its requested output. Task 3.3 owns delivery, while publication remains separately authorized.

Plan-007 is available as an input now; the plan does not incorrectly wait for later #29 app mapping or #30 emulator work. It preserves the operator’s prohibition on treating adapter-owned graph behavior as a substitute for missing library semantics.

The separation from #24 deletion, #25 walk ownership, #8 gates, #26 retention, #27 format engineering and #28 edge implementation is appropriate. Interface obligations belong here; their implementation algorithms do not. #7 and #29 remain open, and neither plan completion nor #23 delivery implicitly accepts the recommendation.

The investigation can proceed without resolving inferred concern C1 first. Its outcome should remain open to V, P, D, optional classes, or a qualified rejection of universal classes.

## Resolutions

| Concern | Severity | Resolution | Actor | Status |
| :-- | :-- | :-- | :-- | :-- |
| C1 | low-medium | Issue 1.1 and SC1 now require handoff-question and requirement-ID dispositions. Named examples cover independent filters, claim/resume, readiness/satisfaction, completion/gates/tombstones and container completion while preserving consumer-versus-bd distinctions. Verify with `grep -n 'handoff questions\|handoff-question\|R-35' docs/plans/plan-008-james-dixson-c340b7/plan.md` (exit 0). | main-session | resolved |

Final status: C1 resolved; report frozen. The change clarifies traceability only; no major-concern revision or scope expansion.
