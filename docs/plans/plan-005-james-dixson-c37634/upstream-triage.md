---
type: Reference
okf_spec: OKF-PLAN
description: Disposition of each candidate upstream issue, with the reasoning behind
  it — the triage record behind plan.md's Upstream Issues table.
---
# Upstream Issue Triage: pim-node pim-py napi pyo3 bindings builtins commands runner

Instructions: For each issue, set disposition to: include, exclude, partial, supersede, deferred.
Add notes as needed. When done, say "triage ready".

_Full issue bodies are inlined under `references/upstream-<N>.md` (regenerated on re-triage)._

## #5 — pim app lint <ns>: D17 projection lint diffing app/app_hash stamps against the active spec

> Follow-on from plan-002 (ADR 0012 Consequences; architecture D17). Every node created on a bound namespace carries app/app_hash stamps. Add 'pim app lint <ns>' that re-validates the namespace's nodes ...

**Disposition:**
**Notes:**

## #4 — pim-node/pim-py: expose builtins by registry id (readiness, gate.resolve, gate.show)

> Follow-on from plan-004 (docs/plans/plan-004-james-dixson-cd0d76, ADR 0012 Amendment 1). ready/gate are no longer generic CLI verbs: they are builtins in crates/pim-cli/src/builtins/ enabled by an App...

**Disposition:**
**Notes:**

## #3 — plan-004-james-dixson-cd0d76 execution tracking

> Coarse upstream tracking issue for plan plan-004-james-dixson-cd0d76 (spec-enabled built-in verbs: readiness and gate operations move into a Rust builtin registry exposed only through AppSpec [[comman...

**Disposition:**
**Notes:**

## #2 — plan-002-james-dixson-610e9b execution tracking

> Coarse upstream tracking issue for plan plan-002-james-dixson-610e9b (store-backed pim CLI: --store/--namespace/--app, journal-resident AppSpec bindings in _config, generic node/edge/label/comment ver...

**Disposition:**
**Notes:**

## #1 — plan-001-james-dixson-c3af0a execution tracking

> Coarse upstream tracking issue for plan plan-001-james-dixson-c3af0a (pim experiment plan: Rust agent-memory core, sqlite/git backends, formulas, memory apps, gates, embeddings, DSL/ontology research)...

**Disposition:**
**Notes:**
