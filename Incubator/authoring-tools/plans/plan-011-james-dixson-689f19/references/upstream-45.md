---
type: Reference
okf_spec: OKF-PLAN
description: 'Upstream #45: Tooling: yf-review-portal for full-statement approvals,
  comments, exceptions and reconciliation'
---
# Upstream #45: Tooling: yf-review-portal for full-statement approvals, comments, exceptions and reconciliation

URL: https://github.com/dixson3/pim/issues/45

State at capture: OPEN

Complete body captured after authorized publication (2026-10-28 UTC):

## Separate tooling scope
Create project-local .agents/skills/yf-review-portal/, with planning/evidence under Incubator/authoring-tools/ and later hoist to yoshiko-flow. Support plans, ADRs, architecture diagrams and other structured bulk reviews; no PIM-specific hard-coded IDs, source paths or vote counts.

## Required review contract
- Complete versioned statements and applicable diagrams, stable item IDs, source hashes/catalog fingerprint, no preselected choices, valid partial reviews, explicit accept/reject/defer, comments and exceptions/conditions.
- Rejection does not choose the opposite. Acceptance with an exception is not unconditional acceptance; design and test its representation/reconciliation policy rather than silently flattening it into a checkbox.
- Browser-local draft, export/import, repository Save/Load and subsequent reconciliation are distinct. Save is not ADR acceptance, implementation authority, commit or publication. Preserve raw drafts and append separate receipts for explicit operator-authorized reconciliation.
- Reject stale/altered catalogs, mismatched source versions, unsafe HTML, path traversal/symlinks, cross-origin writes and conflicting tab revisions. Atomic fixed-scope writes, auditable source/version history, honest self-reported reviewer identity and recovery/backups.
- Importing an older catalog never silently carries choices onto different statements; archive old versions and require explicit re-review. Preserve frozen review histories.

Extract/generalize the working plan-008/009 portal behavior; do not lose its provenance/security/concurrency tests. Add tests for arbitrary artifact types, diagrams and conditional acceptance, accessible desktop/mobile interaction, absent server, save failure and conflicting edits. Use Archify where diagrams help; do not require diagrams for text-only reviews or confuse artifact rendering validation with decision correctness.

Deliver a portable skill, schema, renderer/service, tests and a non-PIM example. No unattended acceptance or automatic Git/upstream write. Follow skill-authoring/attribution/license rules; only OSS dependencies.

## Sequence and ownership
Reusable diagram integration prerequisite: #43, shared source/status concepts coordinated with #44. No PIM architecture decision is a prerequisite; use plan-008/009 assets only as explicitly versioned prior-art fixtures.

