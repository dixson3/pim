---
type: Reference
okf_spec: OKF-PLAN
description: 'Upstream issue #15 - plan-006 follow-up F2: Merged parent-child cycle:
  readiness lists one node per cycle, child readiness depends on id sort (S-LC-045)'
---
# Upstream #15: plan-006 follow-up F2: Merged parent-child cycle: readiness lists one node per cycle, child readiness depends on id sort (S-LC-045)

- **Number:** 15
- **Title:** plan-006 follow-up F2: Merged parent-child cycle: readiness lists one node per cycle, child readiness depends on id sort (S-LC-045)
- **URL:** https://github.com/dixson3/pim/issues/15
- **State:** OPEN
- **Labels:** 

## Body

Plan: plan-006-james-dixson-f3ddb6 | Bundle: docs/plans/plan-006-james-dixson-f3ddb6 (repo-relative)
Discovered by plan-006 Issue 1.2 baseline probes (design-only plan: recorded, NOT fixed). Reproducer: docs/plans/plan-006-james-dixson-f3ddb6/probes/tests/baseline.rs; evidence: docs/plans/plan-006-james-dixson-f3ddb6/evidence/baseline.md (Follow-up section).

ReadinessReport cycles lists only one node per merged parent-child cycle, contradicting readiness.rs:38-42 doc comment; whether a child of a blocked parent is ready depends on which node id sorts first.
