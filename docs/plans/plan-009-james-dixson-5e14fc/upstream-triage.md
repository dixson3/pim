---
type: Reference
okf_spec: OKF-PLAN
description: Disposition of each candidate upstream issue, with the reasoning behind
  it — the triage record behind plan.md's Upstream Issues table.
---
# Upstream Issue Triage: Node deletion, incident-edge tombstones and disconnected ready components for #24

Instructions: For each issue, set disposition to: include, exclude, partial, supersede, deferred.
Add notes as needed. When done, say "triage ready".

_Full issue bodies are inlined under `references/upstream-<N>.md` (regenerated on re-triage)._

## #24 — Investigate node deletion, incident-edge tombstones, and disconnected ready components

> ## Purpose and authority
Follow-up to #7. The operator's preferred model is that tombstoning a node removes that dependency by tombstoning its incident edges too. This can split a DAG into disconnecte...

**Disposition:**
**Notes:**

## #7 — Separate memory participation and persistence lifecycle from app workflow states
Labels: enhancement
> ## Latest clarification — test-only pim stores and beads replacement

The operator confirms **there are no active pim stores**: existing stores are repository test fixtures. Active-store migration req...

**Disposition:**
**Notes:**

## #8 — Investigate gate types, execution authority, and partial-success semantics
Labels: enhancement
> ## Current coordination update — post-plan-006 operator review

The authoritative updated decisions and recommended plan order are in #7. This supersedes the historical preference-only edge wording be...

**Disposition:**
**Notes:**

## #15 — plan-006 follow-up F2: Merged parent-child cycle: readiness lists one node per cycle, child readiness depends on id sort (S-LC-045)

> Plan: plan-006-james-dixson-f3ddb6 | Bundle: docs/plans/plan-006-james-dixson-f3ddb6 (repo-relative)
Discovered by plan-006 Issue 1.2 baseline probes (design-only plan: recorded, NOT fixed). Reproduce...

**Disposition:**
**Notes:**

## #16 — plan-006 follow-up F3: Merged blocks cycle not reported in ReadinessReport::cycles (S-EI-017)

> Plan: plan-006-james-dixson-f3ddb6 | Bundle: docs/plans/plan-006-james-dixson-f3ddb6 (repo-relative)
Discovered by plan-006 Issue 1.2 baseline probes (design-only plan: recorded, NOT fixed). Reproduce...

**Disposition:**
**Notes:**

## #23 — Investigate participation, views-only selection, and optional workflow state classes

> ## Added consumer constraint and migration scope

The operator's primary adoption target is replacing DAG-oriented beads usage in yoshiko-flow. #29 inventories the actual consumer contract, proposes `...

**Disposition:**
**Notes:**

## #25 — Investigate walk ownership, mixed-app completion, and durable run identity

> ## Purpose and authority
Follow-up to #7. The operator tentatively suggests the app of the first node determines completion of a walk, possibly using a session/run attribute that survives an ephemeral...

**Disposition:**
**Notes:**

## #26 — Investigate ephemeral app instances, node retention, and safe physical purge

> ## Purpose and authority
Follow-up to #7. Investigate whether an app-instance/namespace can be ephemeral and have nodes/edges physically removed on DAG completion, versus per-node retention attributes...

**Disposition:**
**Notes:**

## #27 — Define pre-v1 migration-forward policy and safe store upgrades

> ## Current deployment scope — operator clarification

**No active pim stores exist.** The operator reports that all pim stores created so far are repository test fixtures and will explicitly identify ...

**Disposition:**
**Notes:**

## #28 — Implement the accepted stable edge-instance identity direction after lifecycle and migration decisions

> ## Operator acceptance
In the post-plan-006 review, the operator explicitly accepted the edge-identity recommendation: stable birth-hash assertion-instance identity; payload updates under that identit...

**Disposition:**
**Notes:**

## #29 — Define yoshiko-flow beads compatibility contracts, pim apps, and conformance tests

> ## Goal and operator authority
A primary pim goal is replacing the operator's use of beads in yoshiko-flow. Define a compatibility/conformance suite for the DAG-oriented workflows actually depended on...

**Disposition:**
**Notes:**

## #30 — Implement beads-emulator CLI and JSON adapter backed by pim libraries

> ## Goal
Implement a `beads-emulator` application using pim underneath, enabling replacement of the operator's DAG-oriented beads usage in yoshiko-flow. Reproduce the selected beads CLI/JSON consumer c...

**Disposition:**
**Notes:**
