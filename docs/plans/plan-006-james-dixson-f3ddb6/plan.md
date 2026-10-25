---
type: Plan
okf_spec: OKF-PLAN
description: 'Issue #7: investigate memory lifecycle and edge identity; deliver ADRs,
  compatibility contracts and executable probes without changing shipped behavior'
id: plan-006-james-dixson-f3ddb6
author: james-dixson
created: '2026-10-25'
status: investigating
---
# Plan: Issue #7: investigate memory lifecycle and edge identity; deliver ADRs, compatibility contracts and executable probes without changing shipped behavior

**ID:** plan-006-james-dixson-f3ddb6
**Author:** james-dixson
**Created:** 2026-10-25
**Status:** investigating

## Objective
Issue #7: investigate memory lifecycle and edge identity; deliver ADRs, compatibility contracts and executable probes without changing shipped behavior

## Motivation
Issue #7 records competing core and application statuses, deletion that can release dependencies, and edge removal that breaks current traversal. The operator wants historical memory to remain followable without forcing it into normal views. This plan delivers design and executable probes only; production lifecycle migration requires a separate plan.

## Upstream Issues
| Issue | Title | Disposition | Notes | Resolved By |
|-------|-------|-------------|-------|-------------|
| #7 | Separate memory participation and persistence lifecycle from app workflow states | partial | Design and probes only; implementation remains deferred | Pending decomposition |

## Investigation Findings
Planning investigations:

- EXP-001: Ground the lifecycle alternatives in all three apps, ADRs and current query/readiness/traversal code; identify the evidence the execution plan must produce.
- EXP-002: Ground compatibility and edge-identity investigation requirements in journal/replay/merge and API boundaries. No edge-identity selection until lifecycle investigation completes.

## Approach
Operator scoping decisions (2026-10-25): design and probes, not implementation. Excluded unfinished work should still block dependents as the starting hypothesis. Compare app-defined views, explicit participation, and derived participation without assuming three stored fields. Stable edge-instance identity is a preference to test, not an approved API. Keep #8 gate redesign, #9 binding portability and plan-003 encryption outside implementation scope. Planning baseline is 60e5caa7bec392181b6ba0d8d23f214d8528a48d.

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
