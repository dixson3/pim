---
type: Reference
okf_spec: OKF-PLAN
description: 'Upstream #34: Define safe reversible deletion under concurrent retry/restore
  and choose restore rollout'
---
# Upstream #34: Define safe reversible deletion under concurrent retry/restore and choose restore rollout

URL: https://github.com/dixson3/pim/issues/34

State at capture: OPEN

Complete body captured after authorized publication (2026-10-28 UTC):

## Current operator direction — BPMN and architecture hydration (2026-10-28 UTC)

BPMN requirements add possible cancellation/compensation and repeated-occurrence scenarios, to be sourced by #37 and factored by #38/#25. Do not equate BPMN compensation with graph restore: they may have different effects, scope and guarantees. Preserve PR1-1j and the unresolved D4 shipping choice.

This issue gates safe-reversal claims, not independent H0/H1/H2 corpus, stable identity or app-state work. Backward compatibility and forward migrations are not required during this architecture phase; the stronger restore semantics, current-format integrity and regression evidence still require explicit decisions.

**Current development policy:** incremental real-core hydration is permitted as architectural points are settled, under scoped acceptance/execution gates. Backward compatibility and forward migrations are not requirements during this phase. Reloadable multi-app regression datasets must preserve established ADR behavior, identity/provenance and current-format safety; no permission to erase existing or real beads data is implied.

---

## Historical scope (retained; current direction above supersedes conflicting phase-policy/prerequisite wording)

## Purpose and authority

Follow-up to #24 / plan-009. The operator accepted INT-01, INT-02 and REC-01–REC-12, rejected AD-8a, and explicitly requested this follow-up to resolve limited restore semantics and the absence of a safe reversible-restore guarantee.

Those decisions select the explicit, operation-named removal direction; they do **not** establish safe concurrent restore or authorize production implementation. REC-08 permits optional restore and irreversible-first delivery, but the actual release choice (D4) is still open. This issue must resolve that choice and the required safety boundary rather than treating acceptance of the documented exception as permission to market restore as safe.

## Demonstrated counterexample: PR1-1j

1. Replica A begins deletion `del1`; its home phase commits, while a foreign edge-removal phase is pending.
2. Replica B observes the deletion and restores the node.
3. A has not seen the restore and retries the pending phase, emitting an edge removal under `del1`.
4. After merge, the node is live, the edge remains removed and the dependent can become ready.
5. The modeled restore/retry APIs cannot recover that original relationship; explicit re-add creates a new assertion identity.

A local active-operation guard prevents retry after an **observed** restore, but does not solve this offline concurrent race. The removal can meet AD-8's named/journaled requirement under accepted INT-01 while still violating the stronger intuitive promise of reversible deletion. Semantic convergence alone is not proof of safe reversal.

Evidence: [landed ADR, REC-05/REC-08](https://github.com/dixson3/pim/blob/1a939eda2b43637d7548dcdefd4808ddafb2a471/docs/plans/plan-009-james-dixson-5e14fc/design/deletion-adr.md), PR1-1j in the bundle's `evidence/pr1-regressions.json`, and `evidence/parent-review-resolution.md`. This is a demonstrated **candidate-model** limitation, not a claim that pim already ships deletion/restore APIs.

## Required investigation and decision

- Specify what reversible deletion guarantees: which operation and edge identities restoration covers, when it is complete, and how pending, superseded, refused and partially restored states are exposed.
- Compare causal operation/restore semantics, suppression of later same-cause removals, explicit coordination/finalization, and a bounded refusal/unsupported policy. Do not preselect a protocol or claim an unconditional offline guarantee without evidence.
- Preserve independent edge removals and their identity/provenance; payload updates must not resurrect edges, and a restore must not erase another authorized actor's independent removal.
- Cover unseen same-cause removals, superseded operations, late edges, duplicate/reordered delivery, interruption, restart/rebuild, authority revocation, cross-namespace phases and concurrent deletion/restoration of both endpoints.
- Decide how a run observes and reacts to readiness changes during a reversal. Removing a constraint is not successful completion; do not invent cancellation or synchronization. Coordinate #25 and #8.
- Treat immutable birth-derived identity, accepted INT-01/INT-02, rejected AD-8a, current authority checks, strict/partial non-disclosure and lineage preservation as constraints. A needed change must be an explicit proposed amendment, not a silent relaxation.
- Separate model replay from SQLite/git crash durability and phase atomicity. Name the production evidence required before shipping any restore guarantee.
- Resolve D4 explicitly: irreversible-first, restore-enabled after a defined safety gate, or another documented release boundary. Until then, do not silently choose a shipping policy from acceptance of optional restore.

## Required output and boundaries

A proposed restore/operation contract and release decision, a retained PR1-1j regression plus adversarial deterministic schedules, explicit guarantee/failure limits, and implementation acceptance criteria. No production implementation is authorized by filing this issue; a separately approved execution plan is required.

#28 owns stable-edge API implementation; #27 owns record-format implications; #25 owns run/walk completion; #8 owns gates; #26 owns retention/purge. Do not duplicate those scopes or require their wholesale completion before investigating this counterexample. No active pim stores exist; protect regression fixtures and real beads data.

