---
type: Reference
okf_spec: OKF-PLAN
description: 'Upstream issue #28 - Implement the accepted stable edge-instance identity
  direction after lifecycle and migration decisions'
---
# Upstream #28: Implement the accepted stable edge-instance identity direction after lifecycle and migration decisions

- **Number:** 28
- **Title:** Implement the accepted stable edge-instance identity direction after lifecycle and migration decisions
- **URL:** https://github.com/dixson3/pim/issues/28
- **State:** OPEN
- **Labels:** 

## Body

## Operator acceptance
In the post-plan-006 review, the operator explicitly accepted the edge-identity recommendation: stable birth-hash assertion-instance identity; payload updates under that identity; per-top-level-key payload merge; independent presence and participation concerns; immutable endpoints/type, using a new instance when the relationship changes. Removal versus concurrent payload update leaves the instance removed while retaining the update for a later permitted restore. Preserve parallel assertions and historical citations; do not silently retarget old citations to replacements.

This supersedes the earlier leaning-toward-B/deferred-selection wording in #7 and ADR0004's historical audit note. Acceptance of the summarized direction is NOT acceptance of every unresolved ED clause, not acceptance of A2 over views-only, and not approval to start implementation now. The bundled proposed ADR remains the plan-006 historical artifact until a future plan records the precise accepted contract.

## Future implementation scope
- Resolve lifecycle-dependent participation, incident-node deletion and restoration semantics using the preceding investigations; retain only the parts actually approved.
- Settle remaining edge replacement inheritance, authorization, concurrent register/update rules and API shape explicitly. Do not add mutable endpoints/type under the same ID.
- Address or demonstrate elimination of #14's stale incoming-index defect, including historical same-ID changed-endpoint records. Future immutability alone does not repair old replay data.
- Define operations, fold/rebuild/sync convergence, historical lookup, tenant isolation, CLI/native parity and migration-forward fixtures. Coordinate #15/#16 for readiness/cycle regressions.
- Preserve birth identity without requiring perpetual old-reader compatibility. Introduce new-format operations only under the migration-forward contract.

## Dependencies and completion
Implementation follows approved lifecycle/deletion contracts and safe migration support. Walk/retention findings feed the finalized lifecycle contract; they need not block independent index repair. A separate yf-plan must capture ADR acceptance scope and obtain execution approval. Do not mark this implementation done because the recommendation was accepted or the model probes passed.

## Upstream dependency sequence
Future implementation follows #23/#24 lifecycle contracts, affected #25/#26 ownership/retention decisions and #27 safe upgrades. #14 is an explicit index/replay prerequisite; #15/#16 supply cycle/readiness regression coverage. Existing defects can be repaired independently. See #7 for the full sequence.

