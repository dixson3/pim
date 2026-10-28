---
type: Reference
okf_spec: OKF-PLAN
description: 'Upstream #39: H2: Hydrate accepted lifecycle and app-owned state behavior
  in real pim'
---
# Upstream #39: H2: Hydrate accepted lifecycle and app-owned state behavior in real pim

URL: https://github.com/dixson3/pim/issues/39

State at capture: OPEN

Complete body captured after authorized publication (2026-10-28 UTC):

## Purpose
Integrate settled lifecycle decisions into real core/AppSpec/API code in small reviewed slices, rather than continuing indefinitely with sandbox-only models. This is distinct from #28 stable-edge implementation and from the later BPMN engine.

## Contract and scope
Use plan-008 accepted operator decisions: read-only views, shared state-independent P-style app-opt-in participation, app-owned completion, optional derived classes rather than a second universal mutable state register. Hidden/excluded unfinished prerequisites still block. Use plan-009 accepted explicit-removal direction and INT-01/INT-02, rejecting AD-8a; do not treat node deletion as successful completion.

First settle still-required operation serialization, conflict/replay rules, predicates and API shape in each slice's plan. An accepted direction is not an implemented contract. #28 supplies edge operations; do not duplicate them. Mixed-app predicates not yet settled by #25/core-app factoring remain explicitly unsupported instead of guessed.

## Hydration slices and evidence
Begin with independent app-owned completion/view behavior, then accepted participation capabilities, then supported deletion/repair behavior as its authority and operation contracts are available. Prove actual SQLite/Git reopen/replay and CLI/native parity with the regression corpus; retain guidance and provenance examples as well as issue workflows.

Safe reversible restore is gated by #34; a production deletion preview/apply guarantee is gated by #35. Neither blocks unrelated app-state/view slices. No cascade/cancellation policy is invented; retention/purge stays #26. Every slice must state shipped, accepted-unimplemented and unsupported behavior and update the layman overview.

## Completion
A reviewed implementation record for each included slice, passing applicable accepted-behavior oracles and explicit limitations. Do not close merely because one model runner is green; keep remaining slices open or separately tracked.


## Development and authority boundary
During the current architecture-hydration phase, backward compatibility and forward migrations are not requirements. Preserve reloadable regression datasets and accepted ADR behavior; this is not authority to erase existing data or the real beads database. Current-format integrity, identity/provenance and explicit unsupported input handling still matter. Model success is not real-backend proof. Filing this issue does not approve a particular architecture or execute its implementation plan.

## Sequence and ownership
Infrastructure prerequisite: #36. Consume #28 edge capabilities only where the individual slice requires them. #34/#35/#26 gate restore/production deletion preview/purge respectively, not every H2 slice.

