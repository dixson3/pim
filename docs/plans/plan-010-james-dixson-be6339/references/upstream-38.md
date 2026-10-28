---
type: Reference
okf_spec: OKF-PLAN
description: 'Upstream #38: Determine process graph factoring, AppSpec expressiveness
  and cross-ADR implications'
---
# Upstream #38: Determine process graph factoring, AppSpec expressiveness and cross-ADR implications

URL: https://github.com/dixson3/pim/issues/38

State at capture: OPEN

Complete body captured after authorized publication (2026-10-28 UTC):

## Purpose
Consume the BPMN/formalism evidence and determine which capabilities belong to general pim core versus application rules. Do not make core a BPMN-only engine or move authoritative execution into a CLI adapter.

## Decisions to investigate
- Distinguish AppSpec, process definition and version, namespace binding, process instance/run, and step occurrence/attempt. Loops, retries, parallel branches and multiple concurrent runs must not be collapsed into one mutable task state. Decide rather than assume token-node, edge-marking or event-sourced factoring.
- Specify declarative app expressiveness: typed node/edge roles, constrained graph patterns, permitted transitions, predicates/guards, input/output mappings, derived facts, scope and cardinality constraints, extension capability negotiation and validation. Identify which need generic primitives versus app-level declarations; no arbitrary embedded executable code by default.
- Determine mixed-app satisfaction through the target's applicable app/version; define missing, unreadable, unbound, stale and unknown state rather than interpreting a foreign task using the caller's AppSpec. Snapshot/read-set consistency, authority and data visibility must be explicit.
- Distinguish readiness from execution: durable transition intents, correlation, consumption/claim rules, idempotency, concurrent completions, retries, deterministic reconstruction and host side effects. Compare derived versus journaled advancement; do not promise exactly-once external effects without a protocol.
- Keep non-task ontology/provenance/guidance graphs and cycles valid. A sequence/control edge is not automatically a dependency, parent, message or evidence edge.

## ADR impact deliverable
For each accepted edge/lifecycle/deletion/command/binding/reference decision, record compatible extension, unresolved dependency or explicit amendment proposal with counterexample. Plan-008/009 accepted records control over historical proposed artifacts. Preserve no tombstone-only completion, opt-in participation, retained lineage, immutable assertion endpoints and pointer-only replay; any needed change requires an explicit review, not reinterpretation in code.

Coordinate peer investigations #25 (run ownership), #8 (gates/events/host authority), #9 (definition/binding portability), #26 (retention), #34 (safe restore) and #35 (deletion preview). Do not duplicate or subsume those owners. Draft interfaces may be explored together; avoid circular all-issues-must-close dependencies.

## Output
Proposed generic primitives and AppSpec contracts, worked BPMN/issue/provenance examples, core-vs-app decision table, ADR amendment register and executable acceptance scenarios. Existing command substitution and close callbacks are not assumed to provide a durable process engine. Subsequent hydration requires scope-specific acceptance and execution approval.


## Development and authority boundary
During the current architecture-hydration phase, backward compatibility and forward migrations are not requirements. Preserve reloadable regression datasets and accepted ADR behavior; this is not authority to erase existing data or the real beads database. Current-format integrity, identity/provenance and explicit unsupported input handling still matter. Model success is not real-backend proof. Filing this issue does not approve a particular architecture or execute its implementation plan.

## Sequence and ownership
Research input: #37. Peer contracts: #25, #8 and #9. Runtime consumer: #40. These peer investigations may exchange draft interfaces; there is no circular all-closed gate.

