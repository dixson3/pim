---
type: Plan
okf_spec: OKF-PLAN
description: 'Design-only comparison for issue 23: app-only views, shared participation,
  derived participation and optional progress classes; no production implementation.'
id: plan-008-james-dixson-c340b7
author: james-dixson
created: '2026-10-26'
status: investigating
---
# Plan: Investigate participation, views-only selection and optional workflow state classes for #23

**ID:** plan-008-james-dixson-c340b7
**Author:** james-dixson
**Created:** 2026-10-26
**Status:** investigating

## Objective
Prepare an evidence-backed lifecycle ADR and decision package for #23, comparing app-only declarative views, independent reversible Included/Excluded participation, AppSpec-derived participation with override policy, and optional progress classes. Actual views-only probes are required. This plan does not authorize production changes or acceptance of a preferred model.

## Motivation
Plan-006 did not separately exercise the app-only views alternative. Plan-007 captured yoshiko-flow adoption requirements and non-beads counterexamples, permitting #23 to begin without waiting for finished apps or an emulator. Pim must remain a general graph/memory platform. App workflow is the proposed sole domain-state authority; a common participation or classification mechanism must earn its additional authority through evidence, not familiarity with issue trackers.

## Upstream Issues
| Issue | Title | Disposition | Notes | Resolved By |
| :-- | :-- | :-- | :-- | :-- |
| #23 | Investigate participation, views-only selection, and optional workflow state classes | include | Target design investigation; closure depends on delivering its required output, not implementing or accepting the recommended design. | Pending final issue mapping |
| #7 | Lifecycle investigation umbrella | exclude | Context only; remains OPEN. No umbrella closure or design acceptance implied. | — |
| #29 | Consumer contracts and conformance | exclude | Stage-1 evidence is input; later app mapping and full conformance remain OPEN. | — |

## Investigation Findings
No new measurements yet. The planning scout will establish current code seams, reusable evidence and experimental feasibility before finalizing the execution DAG. Investigation tracking: `pim-wisp-iq7`.

## Approach
Planning question EXP-001: which current library/AppSpec/view/fold/query interfaces can exercise all four alternatives, and which require explicitly labeled candidate models? Inventory known defects so missing capabilities and existing defects are not silently treated as evidence against a lifecycle design.

Execution scope is design and disposable probes inside this bundle. Compare the same issue, guidance, provenance and ontology scenarios across all candidates. Separate current implementation observations, candidate semantics, consumer requirements and recommendations. Follow [scope-answers.md](scope-answers.md) and [references/operator-direction.md](references/operator-direction.md). No universal task states, scheduling DAG constraints or readiness semantics may be assumed for non-task memory.

## Epics
Pending planning-scout findings and synthesis. No execution is authorized by this scoping document.

## Gates
### Start Gate (mandatory)
- Type: human
- Approvers: operator

### Reconcile Gate
- Type: auto (all execution beads closed)
- Blocks: reconcile step

## Risks & Mitigations
| # | Risk | Severity | Mitigation |
| :-- | :-- | :-- | :-- |
| R1 | Favoring Included/Excluded biases the views-only comparison. | high | Equal scenarios and explicit rejection criteria; executable views-only candidate and independent review. |
| R2 | Beads behavior becomes universal memory semantics. | high | Non-beads counterexamples and app/core boundary claims in every candidate assessment. |
| R3 | Simulated semantics are mistaken for production capability. | high | Label current-library measurements and candidate-model results separately; preserve unsupported cases. |
| R4 | Scope absorbs deletion, walk ownership, gates or retention design. | med | Specify lifecycle interfaces and unresolved boundaries; defer algorithms and implementation to their existing issues. |

## Success Criteria
| # | Criterion | Verification | Discharged-by |
| :-- | :-- | :-- | :-- |
| SC1 | A reviewed execution plan covers all #23 questions with bounded probes and portable evidence. | manual: planning review and readiness audit before operator approval. | Pending synthesis |
