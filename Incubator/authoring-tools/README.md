---
title: Portable authoring tools
created: '2026-10-28'
tags:
- incubator
- authoring-tools
status: scoping
last_reviewed: '2026-10-28'
priority: high
aliases:
- authoring-tools
type: Incubator
okf_spec: OKF-INCUBATOR
---
# Portable authoring tools

## Resume

- **Last reviewed**: 2026-10-28 (UTC)
- **State**: Operator approved project-local incubation, separate from PIM architecture and product documentation. Initial overview prototype is established and verified; reusable skills are not yet delivered.
- **Next action**: Use the upstream tooling scopes in `upstream-roadmap.md` to plan the Archify adapter, maintained overview renderer, and structured review portal independently.
- **Open threads**: project-local skill discovery/override precedence; reproducible layout and source pins; stable review catalogs and reconciliation authority; future hoist to dixson3/yoshiko-flow.
- **Context to reload**: `references/operator-direction.md`, `upstream-roadmap.md`, and `prototype/`.

## Status

This is the tooling track, not a PIM ADR or product feature. The first pass delivers upstream scope and an initial tabbed PIM overview. Prototype renderer/test artifacts live here; PIM knowledge and its rendered diagrams live under repository path `docs/overview/`. Actual reusable skills will live under `.agents/skills/` after their separate implementation plans.

## Premise

Develop portable authoring helpers for Archify diagrams, layman-oriented living overviews and structured operator review. Use PIM as a consumer, not as a hard-coded dependency. Later hoist the tools into yoshiko-flow after validation.

## Open questions

- How should a project-local Archify adapter override the default d2 diagram path without editing global skill installations or breaking other projects?
- Which source contract supports tabs, diagrams, source pins, implementation status and stale-content detection across repositories?
- How can the review portal support plans, ADRs and diagrams while preserving full statements, partial reviews, comments/exceptions and explicit reconciliation?

## Decision log

Decisions are retained in the bundle `log.md`.

## Files

The bundle `index.md` lists tooling-only files. Do not move this work into PIM ADRs.

## Beads to file

Task tracking is in beads and mirrored upstream; see `upstream-roadmap.md`. No untracked task checklist is maintained here.
