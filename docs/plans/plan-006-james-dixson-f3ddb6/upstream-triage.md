---
type: Reference
okf_spec: OKF-PLAN
description: Disposition of each candidate upstream issue, with the reasoning behind
  it — the triage record behind plan.md's Upstream Issues table.
---
# Upstream Issue Triage: memory lifecycle and edge identity

Instructions: For each issue, set disposition to: include, exclude, partial, supersede, deferred.
Add notes as needed. When done, say "triage ready".

_Full issue bodies are inlined under `references/upstream-<N>.md` (regenerated on re-triage)._

## #7 — Separate memory participation and persistence lifecycle from app workflow states
Labels: enhancement
> ## Purpose and operator direction
Seed a future yf-plan investigation into memory-native lifecycle primitives, with an explicit ADR before implementation. The 2026-10-25 ADR audit exposed two status r...

**Disposition:** partial
**Notes:** Operator selected design and probes only on 2026-10-25. Include lifecycle alternatives, subsequent edge-identity evaluation, proposed ADRs, query/readiness and merge/migration contracts, and executable evidence. Defer all shipped behavior changes and implementation to a separately approved plan; leave #7 open.
