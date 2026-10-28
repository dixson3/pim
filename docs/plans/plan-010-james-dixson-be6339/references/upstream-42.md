---
type: Reference
okf_spec: OKF-PLAN
description: 'Upstream #42: Maintain a layman PIM overview with traceable ADR status
  and interactive diagrams'
---
# Upstream #42: Maintain a layman PIM overview with traceable ADR status and interactive diagrams

URL: https://github.com/dixson3/pim/issues/42

State at capture: OPEN

Complete body captured after authorized publication (2026-10-28 UTC):

## Requirement
Maintain a readable explanation of pim from this point forward, grounded in its actual data model, core/app functions and accepted ADRs. The source may be an OKF-style bundle; publish a portable tabbed HTML document with Archify diagrams, not d2.

## Product content
Explain nodes, typed edges, namespaces, app rules, journals/history, readiness versus execution, views/participation/completion/existence/retention, templates versus runs, provenance and the desired BPMN use case. Distinguish implemented, accepted-unimplemented, proposed, contradicted/known defect and unsupported status with source/commit pins. Show small examples and a glossary; do not sell an unimplemented design as an existing feature.

## Maintenance and acceptance
An ADR acceptance, amendment or code-hydration milestone requires an impact check and update or explicit no-change rationale. Version source and diagrams, detect stale source pins, test links/accessibility/tab keyboard behavior/mobile layout/offline operation, and retain reproducible build and verification evidence. The document is explanatory, not a competing ADR authority. Rejected choices and unresolved guarantees remain visible where readers could otherwise be misled.

The initial baseline is a first contribution, not completion of all future update obligations. Renderer/skill design, plans and artifacts are a separate tooling track; keep them out of this PIM knowledge document and PIM ADRs.

## Sequence and ownership
Initial baseline is being established in the present intake. Future #28/#39/#40/#41 hydration and ADR decisions require an overview impact check. This issue remains open for the maintenance contract; first HTML output is not the entire deliverable.

