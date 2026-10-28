---
type: Reference
okf_spec: OKF-PLAN
description: 'Upstream #25: Investigate walk ownership, mixed-app completion, and
  durable run identity'
---
# Upstream #25: Investigate walk ownership, mixed-app completion, and durable run identity

URL: https://github.com/dixson3/pim/issues/25

State at capture: OPEN

Complete body captured after authorized publication (2026-10-28 UTC):

## Current operator direction — BPMN and architecture hydration (2026-10-28 UTC)

The new BPMN application makes reusable definition, process instance/run, step occurrence and attempt distinctions concrete. Investigate loops/rework, parallel and multi-instance steps, shared tasks, scope boundaries, event-triggered advancement, cross-namespace readiness and version-pinned interpretation. A single template node's mutable status cannot be assumed sufficient to represent repeated executions.

Use #37 standards/formalism requirements and work alongside #38 core/AppSpec factoring and #8 gates/events. Resolve mixed-app satisfaction using the target's intended app/version, including missing/unreadable/unbound/unknown cases. Keep terminal/successful/cancelled/deleted/excluded distinct and preserve root-deleted semantics. Determine durable evidence/occurrence membership when #41's planning steps generate multiple tasks and facts. These are requirements/questions, not a preselected token architecture.

Supply explicit slice-level run interfaces for #40. Do not block independent #28/#39 hydration or wait for all retention/restore work before investigating run ownership.

**Current development policy:** incremental real-core hydration is permitted as architectural points are settled, under scoped acceptance/execution gates. Backward compatibility and forward migrations are not requirements during this phase. Reloadable multi-app regression datasets must preserve established ADR behavior, identity/provenance and current-format safety; no permission to erase existing or real beads data is implied.

---

## Historical scope (retained; current direction above supersedes conflicting phase-policy/prerequisite wording)

## Purpose and authority
Follow-up to #7. The operator tentatively suggests the app of the first node determines completion of a walk, possibly using a session/run attribute that survives an ephemeral or tombstoned app instance. This is a hypothesis, not a selected authority rule.

## Separate two decisions
1. Who interprets each dependency's satisfaction? Compare prerequisite-node app, dependent-node app, edge contract and explicit adapters. Use named examples rather than ambiguous source/target wording.
2. Who decides that an overall run is complete? A run's initiating app can coordinate aggregation without redefining another app's local state.

## Investigation
- Replace accidental traversal order with an explicit root/owner/run identity if the first-node rule is retained. Define multi-root walks, multiple ready components, shared nodes participating in multiple runs, restart/resume, cancellation and failure.
- Compare graph-owned, namespace-owned and independently retained run records. Determine minimum provenance needed after initiator/root/app-instance deletion and whether the exact AppSpec/classification policy must be pinned.
- Distinguish all terminal from all successful, no candidates from no unfinished work, removed dependency from satisfied dependency, and empty scope from successful completion. Deferred/excluded/blocked nodes must not disappear from completion accounting accidentally.
- Define mixed-app disagreement and unbound/unknown app versions; no implicit assumption that retracted evidence equals successful task completion.
- Use the deletion impact/frontier contract to decide scope after DAG splitting. Coordinate #8 for all/any/n-of-m and gate authority rather than duplicate its gate taxonomy.
- Treat a run record/session mechanism as a candidate, not a required new scheduler or daemon.

## Required output
An ownership/satisfaction ADR with two-layer authority alternatives, reproducible mixed-app and multi-root probes, and a minimal durable-completion record proposal if needed. Depends on lifecycle and deletion contracts; supplies gate semantics and ephemeral-retention decisions.

## Upstream dependency sequence
Finalize after #23 and #24. Feeds #8 gate semantics and #26 ephemeral completion/retention. Coordinate #9 if app-instance bundles transport run identities. See #7 for the full sequence.

