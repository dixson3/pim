---
type: Reference
okf_spec: OKF-PLAN
description: 'Upstream #26: Investigate ephemeral app instances, node retention, and
  safe physical purge'
---
# Upstream #26: Investigate ephemeral app instances, node retention, and safe physical purge

URL: https://github.com/dixson3/pim/issues/26

State at capture: OPEN

Complete body captured after authorized publication (2026-10-28 UTC):

## Current operator direction — BPMN and architecture hydration (2026-10-28 UTC)

Include process definitions, runs, repeated occurrences, generated issue tasks and evidence/facts in retention examples. A durable provenance fact may cite ephemeral work or a prior occurrence. Specify what remains resolvable after retention changes, compaction or authorized purge without silently retargeting a citation or resurrecting a removed assertion.

Coordinate #25 identity/ownership and #38 graph factoring. Ontology/provenance cycles remain legitimate non-workflow data. Physical purge and cross-replica erasure guarantees remain separate from logical deletion and from #34 safe restore. Retention decisions gate actual purge features, not unrelated regression-corpus or app-state hydration.

**Current development policy:** incremental real-core hydration is permitted as architectural points are settled, under scoped acceptance/execution gates. Backward compatibility and forward migrations are not requirements during this phase. Reloadable multi-app regression datasets must preserve established ADR behavior, identity/provenance and current-format safety; no permission to erase existing or real beads data is implied.

---

## Historical scope (retained; current direction above supersedes conflicting phase-policy/prerequisite wording)

## Purpose and authority
Follow-up to #7. Investigate whether an app-instance/namespace can be ephemeral and have nodes/edges physically removed on DAG completion, versus per-node retention attributes. This is a feature/design request, NOT authorization to erase data now. The operator suggests an ephemeral node implies ephemeral incident edges; test ownership and boundary consequences before adopting it.

## Required investigation
- Distinguish participation exclusion, logical tombstone, journal compaction, local physical reclamation and erasure from every replica/backup. Ordinary historical guarantees need not apply to explicitly ephemeral payloads, but the retained contract must be honest.
- Compare namespace/app-instance defaults with per-node overrides and explicit retention domains. Do not assume namespace, app instance and run are already interchangeable identities.
- For an edge spanning durable and ephemeral endpoints, determine lifecycle/retention ownership and whether the durable side keeps an allowed summary/reference. Cover shared nodes and nodes belonging to multiple runs.
- Define completion using the walk-ownership contract, including failed/cancelled, deferred/hidden work, disconnected components, pending side effects and outstanding readers. Cleanup must not infer completion from an empty ready list.
- Compare never-journaled or separate ephemeral journals with purging an already replicated journal. Account for Git history, SQLite/WAL, snapshots, caches, offline replicas and backups. Removing current materialization is not physical erasure; no unsupported global erasure promise.
- Specify anti-resurrection/replica retirement or purge epochs if required, crashes during purge, dry-run impact, authorization, pinning/export before deletion and minimum durable run receipts. A receipt may be metadata without retaining ephemeral payloads.
- Preserve accepted stable identities for retained objects. Explicitly decide what references resolve to after purge and how provenance queries expose missing/expired material.

## Required output
A retention/ephemerality ADR, threat/failure model, backend-specific achievable guarantees, and destructive-operation acceptance tests. Depends on lifecycle, deletion and run-completion contracts, plus applicable gate decisions from #8; informs #9 app-instance portability and migration design.

## Upstream dependency sequence
Finalize after #23, #24, #25 and the relevant #8 gate decisions. Outputs feed #27 migrations and #9 app-instance portability. See #7 for the full sequence.

