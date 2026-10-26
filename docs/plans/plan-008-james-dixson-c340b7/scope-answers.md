---
type: Scope
okf_spec: OKF-PLAN
description: '#23 is a design-and-probes investigation comparing four lifecycle alternatives, with no production implementation or automatic design acceptance.'
---
# Scope

## Objective and authority

The operator asked to start yf-plan on #23 after plan-007 landed. The issue explicitly authorizes investigation/design only. Carry forward the issue's scope rather than requesting already-recorded decisions again. Planning approval and a new execution session are required before executing the eventual plan. No git push or upstream publication is authorized merely by starting planning.

## Alternatives

1. App-only authoritative workflow state and declarative default views, no stored participation field.
2. Shared orthogonal reversible Included/Excluded for nodes and edges, optionally coupled by apps and locally narrowed.
3. Participation derived from AppSpec mappings with an explicit override/preference policy.
4. Optional classes: derived authoritative-state classification versus independently mutable register. Test Included/Active/Excluded and whether Active belongs to progress instead of participation. Reject universal classes if counterexamples warrant it.

Do not combine alternatives 1 and 3: a view predicate is not automatically a shared participation contract. The operator favors Included/Excluded, but this is a preference to test, not a settled choice.

## Required comparisons

- Visibility, participation, workflow progress/completion, existence and retention remain distinct.
- Completed-but-included records and excluded-but-unfinished prerequisites; node and edge selection independently; opt-in coupling, precedence, overrides, atomic updates and re-inclusion.
- Unbound/unmapped kinds, mixed-app queries and AppSpec changes; authoritative app state must not acquire a competing implicit core status.
- Same-class moves, boundary crossings and re-crossings, retries, replay, concurrent merges and reclassification after AppSpec change. Fold/rebuild/sync cannot run host side effects.
- Object revisions/supersession, validity/assessment, AppSpec version and storage version are different dimensions. Include correction, retraction and as-of provenance examples with explicit historical AppSpec interpretation.
- Explicitly propose removal of core open/closed as workflow authority; preserve old meaning in disposable regression fixtures without silently interpreting Close as exclusion.

## Evidence and deliverables

Use pinned plan-007 requirements and handoff and plan-006 measured/model distinctions. Deliver an ADR, a shared scenario matrix, reproducible executable probes, merge/history/event contracts, counterexamples, limitations, and a recommendation subject to operator acceptance. An inconclusive or rejected candidate is legitimate; no synthetic pass may stand in for unsupported current-library behavior.

## Boundaries

No production Rust/CLI/binding/schema changes, finalized beads apps, full conformance suite, emulator or active-store migration. There are no active pim stores, only fixtures; existing beads stores remain non-disposable and must not be used as test targets. No broad historical-fixture migration chain. Preserve deliberate regressions.

Deletion algorithms (#24), walk ownership (#25), gate design (#8), ephemerality/purge (#26), compatibility engineering (#27) and edge identity implementation (#28) remain separate. Record interface obligations and boundary questions without deciding their full designs here. #29 app mapping and #30 emulator stay open.

Pim is a graph/memory superset: guidance supersession, reassessable claims, ontology cycles/multiple parents, cross-app citations and durable completed records are first-class comparison scenarios. Protégé is a domain reference, not an ontology-standard or reasoner commitment.
