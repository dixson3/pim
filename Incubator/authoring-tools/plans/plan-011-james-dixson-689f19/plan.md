---
type: Plan
okf_spec: OKF-PLAN
description: 'Separate tooling scoping: Archify project routing, maintained overview
  renderer and structured review portal; initial prototype is not delivery of reusable
  skills.'
id: plan-011-james-dixson-689f19
author: james-dixson
created: '2026-10-27'
status: scoping
---
# Plan: Portable authoring tools

**ID:** plan-011-james-dixson-689f19
**Author:** james-dixson
**Created:** 2026-10-27
**Status:** scoping

## Objective
Capture separate coarse scopes for `yf-diagrams-archify`, `yf-overview-document` and `yf-review-portal`, intended for later hoist to yoshiko-flow. This is a scoping record, not an approved all-tools implementation plan.

## Motivation
Repeated PIM review pages already need a reusable provenance-preserving review service. The operator also requires a maintained layman explanation with tabbed HTML and Archify diagrams. Developing those authoring tools inside PIM ADRs would mix tooling mechanics with product architecture; the operator explicitly chose a separate project-local incubator.

## Upstream Issues
| Issue | Title | Disposition | Notes | Resolved By |
| :-- | :-- | :-- | :-- | :-- |
| #43 | Project-local Archify adapter/routing | deferred | Prove actual override/discovery behavior | Future scoped implementation |
| #44 | Maintained overview source/render/update contract | partial | Generalize initial prototype and test non-PIM use | Future scoped implementation |
| #45 | Structured review portal | deferred | Generalize full-statement reviews, comments/exceptions and reconciliation | Future scoped implementation |

## Investigation Findings
Installed Archify produces validated native HTML diagrams. The existing plan-008/009 review pages are useful prior art but have per-plan paths/catalogs; they are not already generic skills. The baseline overview prototype is under the incubator `prototype/` directory, with machinery/evidence separated from PIM-specific content. No claim of generic skill discovery, override correctness or completed portal semantics follows from that prototype.

## Approach
Use the incubator `upstream-roadmap.md` and `references/operator-direction.md`. The complete open-issue review recommends the preferred separate tooling sequence in [execution-order.md](execution-order.md): #43, then #45, then #44; the latter two share #43 rather than depending on each other. Establish #43's reusable diagram and project-routing contract first, then develop #44/#45 against it. Keep fixed source/version identity, no automatic acceptance, portability, attribution and real browser tests. Prototype output is allowed before full reusable tooling is complete.

Future installed/project skill sources belong under `.agents/skills/`; all planning/test/tool artifacts stay in this incubator or the respective skill. Do not write tooling design into PIM ADRs or knowledge pages. No global installation modification or yoshiko-flow hoist is approved.

## Epics
No executable epics are approved or poured. Select and detail a bounded deliverable before planning execution. The mapped upstream issues own ongoing work; this document does not create a second task checklist.

## Gates
### Start Gate (mandatory)
- Type: human
- Approvers: operator

The operator authorized local incubation and an initial overview. Detailed reusable skill implementation still requires its selected scope, acceptance tests and execution approval.

## Risks & Mitigations
| # | Risk | Severity | Mitigation |
| :-- | :-- | :-- | :-- |
| R1 | Different skill name mistaken for a working override | high | Test actual project routing and default d2 references |
| R2 | Save/review silently grants architectural or implementation authority | high | Separate raw input, explicit reconciliation, commit and execution authorization |
| R3 | Exceptions flattened into unconditional approval | high | Dedicated conditional-review schema and reconciliation tests |
| R4 | Prototype hard-codes PIM or machine paths | med | Non-PIM fixtures, explicit tool paths/config and cold rebuild tests |
| R5 | Diagram/browser validation treated as semantic proof | high | Source-aware content review and explicit evidence limits |

## Success Criteria
Detailed execution criteria are not drafted yet. These intake criteria are not evidence that #43–#45 are implemented. This scoping record has no approved fingerprint and is not ready to execute.

| # | Criterion | Verification | Discharged-by |
| :-- | :-- | :-- | :-- |
| SC1 | Publish separate portable-tool scopes without placing their design in PIM ADRs | manual: inspect issue snapshots, publication receipt and incubator layout | Intake record; no execution bead |
| SC2 | Keep baseline renderer/test machinery isolated and identify its limitations | manual: inspect prototype README, source/browser receipts and product-content separation | Initial prototype; not reusable skill delivery |
