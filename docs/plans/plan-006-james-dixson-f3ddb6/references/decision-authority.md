---
type: Reference
okf_spec: OKF-PLAN
description: Operator authorized design and probes, not migration or a new lifecycle API.
---
# Decision authority and adjacent scope

## Operator decisions, 2026-10-25

The operator requested a plan for GitHub issue #7. During scoping the operator selected:

- **Design and probes:** produce grounded ADRs, query/readiness and merge/migration contracts, plus executable probes; keep shipped behavior unchanged and use a follow-up implementation plan.
- **Still blocks dependents:** hiding or archiving alone must not satisfy a dependency as the starting hypothesis. Explicit historical traversal and app-specific completion remain investigation topics.

The issue records a preference for stable edge-instance identity. It is not a decision; complete lifecycle investigation before selecting an edge contract. Neither a three-field lifecycle representation nor immutable edge endpoints/types has been approved.

## ADR grounding

Related standard proposal: [yoshiko-flow #453](https://github.com/dixson3/yoshiko-flow/issues/453), read during planning on 2026-10-25. It is an open proposal, not an installed rule change. Apply its evidence discipline locally: identify reused/amended/partially superseded ADR provisions, distinguish measurements from inferences, preserve historical decisions, and map proposed requirements to probes. Assistant recommendations and observed implementation behavior are not operator approval.

The execution deliverable may recommend decisions but must keep new ADRs **proposed** until explicit operator acceptance. Plan approval authorizes the investigation, not its eventual conclusions. A rejected or inconclusive candidate is a valid measured result; it must not become an accepted contract through a green model test alone.

## Adjacent work

- [pim #8](https://github.com/dixson3/pim/issues/8): gate types and execution authority are independent; capture readiness/participation interface constraints only.
- [pim #9](https://github.com/dixson3/pim/issues/9): distinguish AppSpec documents, binding manifests and portable instances; do not redesign portability here.
- `docs/plans/plan-003-james-dixson-8e42f8`: encryption remains scoping.
- ADR0013: pointer-only external references remain inert during apply/fold/rebuild/sync. No resolver implementation is included.

Issue #7 is only **partially** addressed by this design plan. Leave implementation open; do not close the upstream issue merely because the design package is delivered.
