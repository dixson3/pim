---
type: Scope
okf_spec: OKF-PLAN
description: '#24 is a design/probe investigation, constrained by accepted plan-008 lifecycle decisions and stable edge identity; no production changes, cancellation, gate synthesis or destructive migration authorized.'
---
# Scope decisions

The operator requested planning for #24 after accepting and publishing plan-008's RQ-1 and AD-1–AD-8 in commit `30052b3`. This records inherited scope, not newly answered questions or approval of a deletion algorithm.

## Objective and deliverables

Investigate node deletion, incident-edge tombstones and disconnected ready components. Deliver a proposed deletion/topology ADR, impact-preview contract, deterministic concurrent/late-edge probes and explicit alternatives for survivor policy. No production implementation is included.

## Accepted inputs

- Shared state-independent per-object curation is required; participation follows the accepted P-style app-opt-in direction alongside read-only views. Exclusion is not deletion, completion or prerequisite satisfaction.
- Readiness is separate from visibility/participation. Hidden or excluded unfinished work still blocks. Removal of a constraint is not a successful completion observation.
- Stable birth-hash edge assertion identity, immutable endpoints/type, independent parallel assertions, per-key payload merge and no implicit restore on payload update are accepted directions. They are not all shipped APIs.
- Cross-namespace edges, non-task guidance/provenance, cycles and ontology relationships remain valid domain inputs. External refs are inert pointers during replay/materialization, not traversable dependencies.
- No active pim stores exist. Preserve intentional regression fixtures; no universal historical migration chain is required. Never import/delete real beads data or replace the installed bd executable.

## Alternatives, not preselected answers

Compare explicit atomic incident-edge tombstones against derived effective liveness from endpoint tombstones, plus an explicit hybrid only if required by evidence. Cover both edge directions and edge-type distinctions. The preferred node-tombstone/removes-incident-relations behavior is a hypothesis, not approval of an atomic cascade implementation.

Resolve how accepted AD-8's explicit, named, journaled edge-removal requirement constrains derived-liveness policies. A candidate that releases dependencies without satisfying that requirement must be rejected or proposed as an explicit amendment requiring fresh operator acceptance; it cannot silently redefine AD-8.

Restoration need not be supported universally: irreversible deletion is a valid alternative. If restoration is proposed, explain edge identity, explicit removals, lineage, late edges and independent edge updates without accidental resurrection. Also test candidate refusal/unsupported behavior.

Report affected frontier and newly ready sets across all surviving components, not one next node. Compare retaining all surviving components, operator-selected cancellation, app-specific cascade and explicitly authorized replacement synchronization. Do not automatically cancel downstream work or invent lost business intent from connectivity. Ready-walk root/scope interfaces belong here; complete run/app ownership belongs to #25, gate taxonomy to #8 and physical erasure to #26.

## Investigation before drafting

EXP-001: inspect shipped deletion, edge indexes, readiness and replay seams at `30052b3`; run bounded relevant baseline tests in isolation; identify representative contracts/scenarios from plan-007 and non-beads counterexamples. This experiment establishes a feasible execution plan, not the final deletion design.

## Upstream dispositions

Include #24 only. #7 is partial umbrella context and remains open. #23 is accepted input with its historical proposal superseded by the scoped operator record. #15/#16 are regression inputs, not automatic prerequisites or fixes. #25/#8/#26 are deferred downstream designs with interface obligations. #27/#28/#29/#30 remain separate; conformance requirements constrain the investigation, but none is closed by this plan. Plan-003 encryption remains untouched in scoping.

## Boundaries and success

Execution must distinguish shipped observations, candidate-model results, proposed contracts, unsupported cells and inference. Freeze scenario setup and expected obligations before candidate execution; preserve negatives and disagreements. No changing setup to manufacture coverage. Require independent semantic review and machine-checked evidence accounting. Approval of this plan will authorize only the investigation; accepting its eventual ADR and implementation will remain separate decisions.
