---
type: Reference
okf_spec: OKF-PLAN
description: Disposition of each candidate upstream issue, with the reasoning behind
  it — the triage record behind plan.md's Upstream Issues table.
---
# Upstream Issue Triage: #23 participation versus views and optional workflow classes; #7 umbrella and #29 requirements are context only

Instructions: For each issue, set disposition to: include, exclude, partial, supersede, deferred.
Add notes as needed. When done, say "triage ready".

_Full issue bodies are inlined under `references/upstream-<N>.md` (regenerated on re-triage)._

## #23 — Investigate participation, views-only selection, and optional workflow state classes

> ## Added consumer constraint and migration scope

The operator's primary adoption target is replacing DAG-oriented beads usage in yoshiko-flow. #29 inventories the actual consumer contract, proposes `...

**Disposition:**
**Notes:**

## #7 — Separate memory participation and persistence lifecycle from app workflow states
Labels: enhancement
> ## Latest clarification — test-only pim stores and beads replacement

The operator confirms **there are no active pim stores**: existing stores are repository test fixtures. Active-store migration req...

**Disposition:**
**Notes:**

## #29 — Define yoshiko-flow beads compatibility contracts, pim apps, and conformance tests

> ## Goal and operator authority
A primary pim goal is replacing the operator's use of beads in yoshiko-flow. Define a compatibility/conformance suite for the DAG-oriented workflows actually depended on...

**Disposition:**
**Notes:**
