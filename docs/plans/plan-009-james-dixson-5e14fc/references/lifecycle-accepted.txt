---
type: Decision
okf_spec: OKF-PLAN
description: 'Operator accepted RQ-1 and AD-1–AD-8: shared per-object curation is required, activating P-style app-opt-in participation alongside views; implementation remains unauthorized.'
status: accepted
author: James Dixson
accepted: '2026-10-27'
---
# Accepted operator decisions — plan-008

## Authority and scope

**Current decision authority:** the operator accepted RQ-1 and all eight full ADR clauses in the saved review, then explicitly requested “reconcile and commit”. This document records that acceptance. It supersedes the original proposal's unresolved requirement and “no shared register now” recommendation where inconsistent with RQ-1.

Acceptance is scoped to the nine reviewed statements. It is not blanket acceptance of every EV/MG/HC/SB/LS clause, implementation detail, inferred cost, historical recommendation or downstream design in the investigation. Constraints explicitly referenced by the accepted clauses remain obligations, not claims that their implementation is complete.

No production implementation, new plan execution, upstream publication or push is authorized by this reconciliation. The completed execution plan and its approval fingerprint are unchanged.

## Provenance

- Reviewer: `james-dixson` (self-reported in the UI, confirmed by the subsequent operator instruction).
- Saved: `2026-10-27T20:01:47.631692+00:00`.
- Reviewed source commit: `b85730d591405fcf73f788e45b4174e4ce2b94ec`.
- Review SHA-256: `bf42f98ec58065ba390b398ab8e2182e0677e9ab0a02f761ba7760132b0817b3`.
- All nine items accepted; none rejected, deferred or unreviewed; no per-item or overall comments.
- Bundle-root snapshots: `references/operator-review-record.json`, `references/operator-review-catalog.json`, and `references/operator-reconciliation.json`.
- Working review input: repository path `docs/reviews/plan-008/review-record.json`.

The original JSON is preserved byte-for-byte, including its original `repositoryApplied: false` flag. That flag describes the saved input, not the state after this reconciliation. The separate reconciliation receipt records the application of the decisions; `implementationAuthorized` remains false in both.

## Reconciled direction

**Views and participation coexist.** Views remain the read-only visibility mechanism (AD-1/AD-2). RQ-1 establishes the additional need for shared, state-independent curation of individual nodes and edges. Views-only is therefore not a complete answer to the accepted requirements.

**AD-3's condition is now satisfied.** Shared per-object curation is required now. With AD-3 also accepted, the selected direction is P-style independent Included/Excluded decisions, opt-in per app and subject to AD-3's identity, operation and conflict-surfacing constraints. This does not create a universal core participation register or select AppSpec-derived participation D. The prior recommendation to postpone shared participation pending a requirement is no longer the current direction.

**Participation is not workflow, existence or readiness.** Inclusion does not reopen; exclusion does not close, tombstone or satisfy an unfinished prerequisite. Shared state is distinct from an agent-local filter. Optional derived progress classes remain a separate axis, never an independently mutable class register. Completion and reopening become authoritative app state rather than competing core open/closed state.

These are accepted design directions, not shipped capabilities. The corrected S-12/S-53 evidence and model limitations remain unchanged. Predicate syntax, serialization and conflict presentation, exact per-app opt-in and coupling rules, and downstream deletion/walk algorithms still require their own design and execution authority.

## Accepted statements

The following text is copied from the saved full-statement review. Existing evidence tags refer to the historical [lifecycle ADR](lifecycle-adr.md) and [decision package](decision-package.md); they are not new measurements.

### RQ-1 — Shared per-object curation is required now

> Pim needs a shared, state-independent way to exclude and re-include an individual node or edge for everyone, independently of its app workflow state—not merely hide it in one agent’s view. This capability is required now. Accept establishes the requirement; it does not automatically select P or authorize implementation.

RQ-1 alone establishes the requirement. P-style direction follows from accepting AD-3 together with it, not from RQ-1 by itself.

### AD-1 — Views for visibility

> Default visibility, recall and work listings are declarative views (node
> and edge predicates, including negation, endpoint, mixed-app and history-cutoff predicates) over
> authoritative app state. Evaluating a view is read-only and never writes a per-object,
> lifecycle or workflow field. Views never feed readiness or satisfaction.

### AD-2 — Shared view definitions and local narrowing

> A shared view definition is an explicit, journaled configuration object
> (one write to redefine; not a workflow transition, no effect). Agent-local narrowing is local
> configuration, never journaled or replicated. A shared view must not enumerate record ids as a
> substitute for participation. Concurrent redefinitions of one shared view must be surfaced
> rather than silently overridden, as AD-3 requires for decisions: today they converge by
> per-field LWW with the loser visible only in history [model: R-V-R-S29-a-vdef-conflict].

### AD-3 — P-style participation, conditional and app-opt-in

> No universal participation register in core now. If adopted, participation
> is P-style: opt-in per app, independent node and edge Included/Excluded decisions keyed by the
> object (edge decisions bound to edge identity, MG-7), batched with operation identity (EV-2),
> concurrent conflicting decisions surfaced rather than silently overridden, never derived from or
> coupled to Close, never a tombstone, and never feeding readiness.

### AD-4 — No universal progress classes or single I/A/E axis

> No universal progress classes. Included/Active/Excluded is not adopted as a
> single axis: Active is progress, participation is a separate optional decision.

### AD-5 — Optional derived classes

> An app may declare an optional progress classification derived from its
> authoritative state through a table versioned with its AppSpec; queries return explicit
> no-class / unbound / undeclared answers; derived boundary events are read-time derivations
> pinned to the spec in force at each journal position (SB-2). No independently mutable class
> register.

### AD-6 — Remove competing core workflow authority

> Core open/closed is removed as workflow authority: completion, reopen and
> close reason are app state (LS-3); legacy core Close/Reopen is read for completion only with
> divergences reported (LS-2); Close is never mapped to exclusion (LS-6); no active-store
> migration and no universal legacy upgrade chain (LS-7).

### AD-7 — Optional local ordering guards

> Close ordering (plan-007 HQ-04 / R-08) is an optional AppSpec-declared
> transition guard over edges evaluated only on local apply (as `refuse_if` is, MG-3), never during
> merge; without a declaration it remains consumer logic, and there is no hidden core backstop.

### AD-8 — Readiness and satisfaction remain independent

> Readiness and satisfaction are independent of visibility and participation:
> hidden or excluded unfinished prerequisites keep blocking, and only completion (or an explicit,
> named, journaled edge removal) releases a dependent. A P "operational-edge" release is not a
> default policy.

## Downstream handoff

- **#24 deletion:** distinguish exclusion, retraction, tombstone and explicit edge removal under the accepted readiness constraints. This acceptance does not choose a deletion algorithm.
- **#25 walk ownership:** use authoritative app state and keep selection separate from prerequisite satisfaction; cross-app/run ownership remains to be designed.
- **#8 gates / #26 retention:** gate resolution and temporary/durable retention do not collapse into participation or progress classes.
- **#29 conformance:** shared per-object curation is now an operator requirement, not a question whose absence supports views-only. Map concrete app workflows and extend conformance accordingly. The requirement was decided by the operator, not discovered retrospectively in plan-007 measurements.
- **#27 / #28:** operation and edge identity obligations still need implementation/format work; there are no active pim stores to migrate.
- **#30 emulator:** translate syntax/presentation only; authoritative semantics belong in pim libraries/apps, not a shadow graph engine.

No upstream issues are updated by this local commit. #7 and #29 remain open. Next numbered investigation remains #24, with this accepted record as input and a separately approved plan before execution.
