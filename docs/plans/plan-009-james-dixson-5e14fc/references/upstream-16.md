---
type: Reference
okf_spec: OKF-PLAN
description: 'Upstream issue #16 - plan-006 follow-up F3: Merged blocks cycle not
  reported in ReadinessReport::cycles (S-EI-017)'
---
# Upstream #16: plan-006 follow-up F3: Merged blocks cycle not reported in ReadinessReport::cycles (S-EI-017)

- **Number:** 16
- **Title:** plan-006 follow-up F3: Merged blocks cycle not reported in ReadinessReport::cycles (S-EI-017)
- **URL:** https://github.com/dixson3/pim/issues/16
- **State:** OPEN
- **Labels:** 

## Body

Plan: plan-006-james-dixson-f3ddb6 | Bundle: docs/plans/plan-006-james-dixson-f3ddb6 (repo-relative)
Discovered by plan-006 Issue 1.2 baseline probes (design-only plan: recorded, NOT fixed). Reproducer: docs/plans/plan-006-james-dixson-f3ddb6/probes/tests/baseline.rs; evidence: docs/plans/plan-006-james-dixson-f3ddb6/evidence/baseline.md (Follow-up section).

A blocks cycle created by merge is not listed in ReadinessReport::cycles (nodes silently block each other), contradicting ADR 0004:66-68 which says readiness reports merged blocking cycles.
