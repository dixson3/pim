---
type: Reference
okf_spec: OKF-PLAN
description: 'Upstream issue #4 - pim-node/pim-py: expose builtins by registry id
  (readiness, gate.resolve, gate.show)'
---
# Upstream #4: pim-node/pim-py: expose builtins by registry id (readiness, gate.resolve, gate.show)

- **Number:** 4
- **Title:** pim-node/pim-py: expose builtins by registry id (readiness, gate.resolve, gate.show)
- **URL:** 
- **State:** OPEN
- **Labels:** 

## Body

Follow-on from plan-004 (docs/plans/plan-004-james-dixson-cd0d76, ADR 0012 Amendment 1). ready/gate are no longer generic CLI verbs: they are builtins in crates/pim-cli/src/builtins/ enabled by an AppSpec [[commands]] row (builtin = "<id>", defaults = {...}). The napi (pim-node) and pyo3 (pim-py) wrappers should expose builtins by registry id — readiness, gate.resolve, gate.show — honouring the bound spec's enablement and defaults, alongside the generic verbs and the [[commands]] runner. Extends pim-71y (napi) and pim-1jg (pyo3). Likely requires moving the registry (or its run functions) out of the pim-cli binary crate into a library both wrappers can link.
