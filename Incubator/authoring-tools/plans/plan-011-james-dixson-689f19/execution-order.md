---
type: Reference
okf_spec: OKF-PLAN
description: 'Preferred separate authoring-tool plan sequence: Archify adapter first, review portal before major ADR batches, generic overview maintenance afterward; no hard dependency between portal and overview.'
---
# Recommended tooling plan order — 2026-10-29 UTC

## Preferred sequence

| Priority | Issue | Plan outcome | Actual dependency |
| :-- | :-- | :-- | :-- |
| 1 | [#43](https://github.com/dixson3/pim/issues/43) | A tested project-local Archify adapter/routing contract, without editing global installations | No PIM architecture prerequisite |
| 2 | [#45](https://github.com/dixson3/pim/issues/45) | Reusable full-statement review with comments/exceptions, provenance and explicit reconciliation | Existing scope depends on #43's shared diagram integration |
| 3 | [#44](https://github.com/dixson3/pim/issues/44) | Generalize the initial overview's source, tabs, renderer and freshness/update workflow | Existing scope depends on #43, **not** #45 |

Prefer the portal before the generic overview tool because upcoming architectural reviews benefit directly from structured decisions, while the initial product overview already works and can be maintained manually. This is a priority choice, not a new portal-to-overview dependency. #44/#45 can proceed in parallel after the shared adapter contract if capacity permits.

## Boundaries

This tooling lane can proceed alongside PIM correctness work and standards research. It is not a prerequisite to running the regression corpus or reading BPMN. Do not delay product overview maintenance until #44 is complete; the current source/renderer can be updated now.

The prototype does not prove reusable skill discovery, project override behavior, conditional approval semantics or source-safe reconciliation. Each issue needs a bounded plan and explicit execution approval. No global installation change, hoist to yoshiko-flow or automatic review acceptance is authorized by this order.

The fully paginated upstream review covered all 35 open GitHub issues. These three are the complete tooling subset; their bodies/local mappings are in `references/open-issue-order-snapshot.json`. All three remain open and mapped. No issue status or dependency was changed.

## What could change this priority

An immediate documentation publication requirement could move #44 ahead of #45. In the current architecture-heavy phase, the review portal has higher immediate reuse value. Such a change would be scheduling, not an architectural dependency or permission to skip the shared diagram contract.
