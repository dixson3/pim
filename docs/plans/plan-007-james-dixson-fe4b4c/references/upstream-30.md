---
type: Reference
okf_spec: OKF-PLAN
description: 'Upstream issue #30 - Implement beads-emulator CLI and JSON adapter backed
  by pim libraries'
---
# Upstream #30: Implement beads-emulator CLI and JSON adapter backed by pim libraries

- **Number:** 30
- **Title:** Implement beads-emulator CLI and JSON adapter backed by pim libraries
- **URL:** https://github.com/dixson3/pim/issues/30
- **State:** OPEN
- **Labels:** 

## Body

## Goal
Implement a `beads-emulator` application using pim underneath, enabling replacement of the operator's DAG-oriented beads usage in yoshiko-flow. Reproduce the selected beads CLI/JSON consumer contract and closely equivalent workflows, not every beads feature. Upstream-oriented features are explicitly excluded and will be solved separately.

This issue captures the requested implementation effort; execution requires a separate approved plan. Do not claim a drop-in replacement before the selected yoshiko-flow workflows pass end to end.

## Product boundary: pim is broader than beads
**Pim is intended as a superset platform, not merely an alternative beads implementation.** Beads compatibility is one application and one conformance target; it must not define the limits of pim's graph, memory, lifecycle or query model.

The operator anticipates ontology and provenance use cases, potentially including storing ontologies, validation and provenance operations. [Protégé](https://protege.stanford.edu/) is a direction/reference for this broader domain, not a commitment here to implement Protégé compatibility, a particular ontology language, reasoner, or validation standard.

Do not overfit core abstractions to task/issue workflows. In particular, do not impose universal open/closed or progress classes, require all graphs to be DAGs, or interpret every relationship as a scheduling dependency. DAG constraints and readiness rules should apply to the relevant application/relation scope; ontology and provenance structures must retain their own semantics.

Place beads-specific vocabulary and policy in the `beads-*.toml` apps and appropriate pim app facilities; keep CLI/JSON adaptation in the emulator. Promote a capability into core only with a justified general graph/memory abstraction, not simply because bd exposes a command. All authoritative state management still goes through pim libraries: broader scope does not permit a shadow beads engine in the adapter.

#29's compatibility tests are a necessary adoption gate, not the complete pim specification. Architecture review must also use representative non-beads cases (ontology relationships that need not be acyclic, persistent claims/evidence, supersession and provenance queries) to detect issue-workflow assumptions. This is an anti-overfitting review requirement, not a demand to implement a full ontology subsystem before shipping the emulator.

## Required architecture
- Define and ship an appropriate `beads-*.toml` pim app set for the behavior selected by the consumer-contract inventory.
- The emulator translates command/option syntax, IDs where needed, JSON envelopes/fields, errors, exit behavior and output formatting.
- All authoritative DAG/graph/memory/state management must go through pim libraries and their app facilities. This includes readiness, dependency changes, node/edge lifecycle, gates, formula/loop behavior and ephemeral retention. No shadow database, graph cache acting as a second authority, adapter-only scheduler/readiness evaluator or workflow implementation that bypasses pim semantics.
- A missing beads behavior requires a capability assessment: can it be expressed through app definitions or existing pim facilities, does it justify a reusable library extension, or does it require an explicitly agreed compatibility limitation? It does not automatically justify a beads-specific core primitive. Implement approved capabilities through pim libraries/apps; do not fake missing semantics in JSON while leaving the backing state different.
- Preserve tenant/namespace authorization and replay/no-host-side-effects boundaries. Any needed host execution for gates requires the authority contract from #8, not implicit shell execution by the adapter.

## Compatibility target
Use the separate yoshiko-flow beads conformance inventory as the exact supported surface: tasks/epics, gates, formulas, loops, wisps, ready walks, dependencies, references, claims/transitions and DAG care-and-feeding as actually used. Match required flags, JSON and exit codes. Clearly diagnose excluded/unsupported commands rather than silently succeeding. Local external-reference metadata may be in scope; upstream synchronization is not.

## Acceptance evidence
Run the shared differential scenarios against pinned real bd and the emulator on isolated disposable stores, then run the selected yoshiko-flow helper/workflow integration tests against the emulator. Assert graph/state effects as well as output shape. Cover repeat/retry, failure paths, partial success, cycles, disconnected components, formula/loop behavior and ephemeral cleanup. Publish supported-command coverage, explicit deviations and remaining pim gaps. Test actual process invocation and executable selection; whether it can be installed as `bd` is a deployment decision, not assumed authority to replace the existing executable.

## Dependencies and rollout
The consumer-contract matrix/app mapping comes first. Implement incrementally once the applicable contracts from #23/#24/#25/#8/#26 are accepted; #28 matters where identity-preserving edge operations are needed. #27 supplies safe format handling, but there are no active pim stores to migrate today. Full conformance gates switching yoshiko-flow from bd, not starting lifecycle investigation. Keep the existing beads installation and data untouched until the operator authorizes cutover. Migrating existing beads data is a separate cutover scope, not implied by this request or by the absence of active pim stores. Umbrella: #7.

## Contract prerequisite
#29 owns the consumer inventory, proposed app set and shared conformance suite. This issue implements against that contract; it does not define a second behavior specification.

