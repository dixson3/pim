---
type: Reference
okf_spec: OKF-PLAN
description: 'Upstream issue #17 - plan-006 follow-up F4: SQLite open switches to
  WAL mode and creates tables before schema-version check, so a newer-version DB is
  modified before refusal (CM-09/S-CM-002)'
---
# Upstream #17: plan-006 follow-up F4: SQLite open switches to WAL mode and creates tables before schema-version check, so a newer-version DB is modified before refusal (CM-09/S-CM-002)

- **Number:** 17
- **Title:** plan-006 follow-up F4: SQLite open switches to WAL mode and creates tables before schema-version check, so a newer-version DB is modified before refusal (CM-09/S-CM-002)
- **URL:** https://github.com/dixson3/pim/issues/17
- **State:** OPEN
- **Labels:** 

## Body

Plan: plan-006-james-dixson-f3ddb6 | Bundle: docs/plans/plan-006-james-dixson-f3ddb6 (repo-relative)
Discovered by plan-006 Issue 4.1 compatibility baseline probes (design-only plan: recorded, NOT fixed). Reproducer: docs/plans/plan-006-james-dixson-f3ddb6/probes/tests/compatibility.rs; evidence: docs/plans/plan-006-james-dixson-f3ddb6/evidence/compatibility-baseline.md (Follow-up section).

SQLite open switches to WAL mode and creates tables before schema-version check, so a newer-version DB is modified before refusal (CM-09/S-CM-002)
