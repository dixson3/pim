---
type: Plan
okf_spec: OKF-PLAN
description: 'Production safe opening and identity/decode fixes for #17, #18 and #21'
id: plan-013-james-dixson-079bc7
author: james-dixson
created: '2026-10-30'
status: investigating
---
# Plan: Production safe opening and identity/decode fixes for #17, #18 and #21

**ID:** plan-013-james-dixson-079bc7
**Author:** james-dixson
**Created:** 2026-10-30
**Status:** investigating

## Objective
Production safe opening and identity/decode fixes for #17, #18 and #21

## Motivation
The next ordered production slice follows delivered H0 at main `0c3b247b3e226b390711001abeecd7bacf95406d`. Unsupported SQLite opening currently mutates data before refusing; absent version metadata is adopted; unknown wire fields can lose identity on decode. Fix these bounded defects without compatibility or migration, preserving real stores and H0 semantic oracles. H0 formal bookkeeping remains deferred and is not part of this plan.

## Upstream Issues
| Issue | Title | Disposition | Notes | Resolved By |
|-------|-------|-------------|-------|-------------|

## Investigation Findings
Pre-investigation checkpoint: EXP-001 pins #17/#18 opening reproductions and the minimum real SQLite/core/CLI repair surface; EXP-002 pins #21 wire identity loss and shared decode consumers; EXP-003 assesses H0 expectation/forgery-control changes and remaining #22 defect boundaries. All experiments use owned disposable state, never operator stores or beads. Delegates are read-only in the repository and have no outer planner or Herdr duties.

## Approach
Hypothesis: recognize existing SQLite content without writable setup, refuse ambiguous/unrecognized existing data, then initialize only proven fresh stores; reject identity-losing decode rather than repairing or migrating it. Exact contract awaits source/probe review. Scope is #17/#18/#21 only, with H0 regression adjustments and explanation impact. No journal/sync recovery (#19/#20/#22), lifecycle, edge, BPMN, ontology or auth redesign. Standing ordered authorization permits preparation without routine approval questions, but master must verify exact ready content before intake or fresh execution; no plan-specific personal review is asserted. Plan-010 is ordering only; plan-012 H0 is delivered, not a duplicate execution target.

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
