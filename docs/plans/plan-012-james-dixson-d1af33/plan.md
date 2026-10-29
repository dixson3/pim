---
type: Plan
okf_spec: OKF-PLAN
description: Establish reloadable multi-app regression foundation (#36) and bounded
  current-format admission/reload contract (#27)
id: plan-012-james-dixson-d1af33
author: james-dixson
created: '2026-10-28'
status: investigating
---
# Plan: Establish reloadable multi-app regression foundation (#36) and bounded current-format admission/reload contract (#27)

**ID:** plan-012-james-dixson-d1af33
**Author:** james-dixson
**Created:** 2026-10-28
**Status:** investigating

## Objective
Establish reloadable multi-app regression foundation (#36) and bounded current-format admission/reload contract (#27)

## Motivation
The operator requires a durable real-core regression foundation before later architecture hydration. Plan-010 is scoping/ordering only; this fresh bounded plan bootstraps the corpus and current-format contract without claiming future capability certification.

## Upstream Issues
| Issue | Title | Disposition | Notes | Resolved By |
|-------|-------|-------------|-------|-------------|

## Investigation Findings
EXP-001: locate real Rust/backend/CLI fixture paths and existing reload/sync/admission coverage; determine the smallest reusable loader/runner seam.

EXP-002: map accepted plan-008/009 decisions and frozen plan-007/008/009 oracles to bootstrap scenarios and distinguish implemented behavior from accepted-unimplemented semantics.

## Approach
Hypothesis: a Rust integration-test runner and versioned logical fixtures can exercise actual SQLite/Git plus CLI, emit per-case classifications, and retain frozen semantic evidence separately from replaceable encodings. Scope includes a bounded proposed current-format contract and explicit human acceptance before any new policy is treated as accepted. Excludes defect repairs #14–#22, new BPMN/ontology models, stable-edge implementation, restore/purge, migrations, tooling development and global installation. No actual beads DB or operator store may be used for probes. Python only via uv; new diagrams use Archify. #36 and #27 are partial dispositions until their full acceptance can be established; later per-capability certification remains separate.

## Epics
_To be determined._

## Gates
### Start Gate (mandatory)
- Type: human
- Approvers: operator

## Risks & Mitigations
| # | Risk | Severity | Mitigation |
| :-- | :-- | :-- | :-- |

## Success Criteria
| # | Criterion | Verification | Discharged-by |
| :-- | :-- | :-- | :-- |
