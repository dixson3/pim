---
type: Plan
okf_spec: OKF-PLAN
description: 'Investigate node deletion, incident-edge tombstones and disconnected
  ready components for #24'
id: plan-009-james-dixson-5e14fc
author: james-dixson
created: '2026-10-27'
status: investigating
---
# Plan: Investigate node deletion, incident-edge tombstones and disconnected ready components for #24

**ID:** plan-009-james-dixson-5e14fc
**Author:** james-dixson
**Created:** 2026-10-27
**Status:** investigating

## Objective
Investigate node deletion, incident-edge tombstones and disconnected ready components for #24

## Motivation
Issue #24 follows accepted plan-008 lifecycle decisions. Exclusion, completion and deletion must remain distinct; deleting a blocker may remove constraints and split a graph without manufacturing successful work. The operator requested a design/probe plan before implementation.

## Upstream Issues
| Issue | Title | Disposition | Notes | Resolved By |
|-------|-------|-------------|-------|-------------|

## Investigation Findings
EXP-001 (pending): determine shipped deletion/readiness/replay behavior, executable seams, relevant consumer obligations and non-beads counterexamples at commit 30052b3. Tracked by investigation wisp pim-wisp-jpv. No result is assumed.

## Approach
Scope is recorded in scope-answers.md. Compare atomic incident-edge tombstones versus derived effective liveness (and only evidence-justified hybrid policies), covering both directions, late edges, permissions, restore and disconnected survivors. Accepted AD-8 requires explicit named journaled edge removal; a candidate that violates this needs an explicit proposed amendment, never a silent relaxation. Preserve library behavior; experiments and eventual executable probes only. Frozen scenarios distinguish core observations, candidate outcomes and proposed obligations. Full synthesis awaits EXP-001.

## Epics
_To be determined._

## Gates
### Start Gate (mandatory)
- Type: human
- Approvers: operator

## Risks & Mitigations
| # | Risk | Severity | Mitigation |
| :-- | :-- | :-- | :-- |

## Success Criteria
| # | Criterion | Verification | Discharged-by |
| :-- | :-- | :-- | :-- |
