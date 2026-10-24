---
type: Reference
okf_spec: OKF-PLAN
description: 'Upstream issue #5 - pim app lint <ns>: D17 projection lint diffing app/app_hash
  stamps against the active spec'
---
# Upstream #5: pim app lint <ns>: D17 projection lint diffing app/app_hash stamps against the active spec

- **Number:** 5
- **Title:** pim app lint <ns>: D17 projection lint diffing app/app_hash stamps against the active spec
- **URL:** 
- **State:** OPEN
- **Labels:** 

## Body

Follow-on from plan-002 (ADR 0012 Consequences; architecture D17). Every node created on a bound namespace carries app/app_hash stamps. Add 'pim app lint <ns>' that re-validates the namespace's nodes (kinds, required props, statuses, label sets, edge types) against the currently bound spec and reports nodes stamped with a different hash or that the active spec would now reject; read-only, envelope output. Pairs with 'app bind --force' (R5). Bundle: docs/plans/plan-002-james-dixson-610e9b
