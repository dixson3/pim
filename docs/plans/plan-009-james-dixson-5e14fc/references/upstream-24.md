---
type: Reference
okf_spec: OKF-PLAN
description: 'Upstream issue #24 - Investigate node deletion, incident-edge tombstones,
  and disconnected ready components'
---
# Upstream #24: Investigate node deletion, incident-edge tombstones, and disconnected ready components

- **Number:** 24
- **Title:** Investigate node deletion, incident-edge tombstones, and disconnected ready components
- **URL:** https://github.com/dixson3/pim/issues/24
- **State:** OPEN
- **Labels:** 

## Body

## Purpose and authority
Follow-up to #7. The operator's preferred model is that tombstoning a node removes that dependency by tombstoning its incident edges too. This can split a DAG into disconnected components and is logically acceptable. Treat this as a design direction to test, not an approved cascade algorithm or a statement that current pim implements it.

## Required investigation
- Distinguish deleting a dependency relation from declaring the deleted work successfully completed. For a surviving dependent, no edge means no such constraint; it must not manufacture a success observation.
- Define both incoming and outgoing edges, edge-type-specific exceptions, cross-namespace ownership/authorization and references that preserve historical lineage. Cross-namespace edges remain supported.
- Compare atomic incident-edge tombstones with derived effective liveness from endpoint tombstones. Cover offline replicas, late edge additions, concurrent restore/update, replay order, retries, and whether node restoration can resurrect edges intentionally removed separately.
- Report the affected frontier, newly ready nodes, disconnected components and loss of synchronization. Readiness is potentially a set across several components, not necessarily a single next node. Cover cycles using #15 and #16.
- Define a ready walk's root/scope after deletion. Explicitly compare: retain all surviving components; operator-selected component cancellation; app-specific cascade; explicit replacement synchronization. Do not silently delete downstream work or synthesize ordering gates.
- If a synchronization node can be synthesized, specify who authorizes it, where it belongs, and how its intended order is obtained; connectivity alone cannot recover deleted business intent. Coordinate #8.
- Trace the accepted stable edge identity/immutable endpoint direction through historical queries, cascade explanations and restoration.

## Required output
A deletion/topology ADR, impact-preview contract, deterministic concurrent/late-edge probes, and explicit alternatives for survivor policy. This issue does not authorize a destructive migration. Depends on the lifecycle investigation's contracts; feeds walk ownership, gate composition and ephemeral cleanup.

## Upstream dependency sequence
Finalize after #23. Outputs feed #25 and #8, then #26. #15/#16 are independent current-model defect fixes and readiness regression inputs. See #7 for the full sequence.

