---
type: Scope
okf_spec: OKF-PLAN
description: Stage 1 captures consumer contracts and a representative beads baseline; implementation and app design remain deferred.
---
# Scope decisions

The operator requested a new plan for #29 requirements capture only, following the staged sequence discussed after plan-006. Subsequent plans follow its results.

## Included

Inventory the actual yoshiko-flow consumer surface at a pinned source revision, reconcile relevant installed-skill differences, capture CLI/JSON/exit/state assumptions, and measure a bounded representative set of real-bd behaviors in disposable isolated stores. Deliver a portable requirements matrix, evidence and runnable baseline recipes, explicit exclusions/unknowns, non-beads counterexamples, and a handoff that lets #23 start without waiting for all of #29.

## Excluded

No production pim/yoshiko-flow changes; no finalized `beads-*.toml` apps; no emulator; no complete differential or consumer-integration harness; no acceptance of lifecycle/ontology architecture; no installation replacement; no upstream sync emulation; no active-store migration or data deletion. All existing pim stores are test fixtures per operator. Existing real beads stores must not be used for behavioral experiments. Upstream writes require the normal authorized reconciliation process; execution must not close #29 for this partial delivery.

## Product constraints

Pim is a general graph/memory platform, intended to support ontology and provenance workloads as well as work tracking. Beads is one application/conformance target, not the definition of core. Record each candidate requirement at its likely boundary (adapter syntax, app policy, general library capability, or unresolved) without selecting an implementation. Include durable claims/evidence, guidance supersession, and non-DAG ontology relations as counterexamples to universal issue-workflow assumptions. Protégé is a domain reference, not a required standard or reasoner.

## Investigation before drafting

One bounded planning scout will locate the relevant yoshiko-flow source/installed surfaces and determine source-pin and safe-sandbox feasibility. It must not perform the full requirements inventory or implementation. Hypothesis: source inventory can proceed on a pinned checkout and representative bd probes can run in disposable stores; the planning scout must report gaps rather than assume this.

## Completion boundary

The plan completes on requirements evidence and a reviewed #23 handoff, not on compatibility implementation. #29 stays open for later app mapping and conformance work; #30 remains unimplemented. No requirement to finish #29 before beginning #23.
