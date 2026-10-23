# ADR 0001: The journal of iotas is the source of truth; the projection is disposable

**Status:** accepted
**Date:** 2026-10-20
**Plan:** plan-001-james-dixson-c3af0a (Issue 1.3)

## Context

pim needs one persistence story that works for two very different backends (a sqlite file
and a git object database) and for two deployment shapes (project-local and central
multi-tenant). The prior-art pass (exp-001) found that the three tracker designs it reviewed —
ybeads, git-work and dagmarch — had already each arrived at the same two-layer split: an
append-only log of small operations is the authoritative record, and any indexed or
materialized view of it is a cache that can be thrown away and regenerated. Where the notes
disagreed was on *where* the log lives (files vs git objects) and *which engine* holds the
cache (redb vs DuckDB vs sqlite), not on the split itself.

The alternative — a mutable row-per-node store with history bolted on — is what beads has in
Dolt. exp-002 §D lists what a replacement for Dolt must re-provide (per-row history and diff,
branch/merge with a resolver, remote sync, an unsynced class); a journal gives history and a
merge story for free and leaves the rest to the backend.

## Decision

The journal of iotas is the only authoritative state. Every projection (the in-memory
`Projection`, a sqlite index, a git-backend snapshot) is derived, disposable, and must be
reproducible from the journal alone.

Rules the code obeys:

- An **iota** is one operation on one node, stamped `(lamport, replica)` plus a display-only
  wall-clock `at`, carrying `ns`, `target`, optional `by`, and an `Op`
  (`Create`, `Set`, `Close`, `Reopen`, `Tombstone`, `EdgeAdd`, `EdgeRemove`, `LabelAdd`,
  `LabelRemove`, `RefAdd`, `RefRemove`, `Comment`, `GateResolve`). This is the wire form for
  every backend; a `Journal` implementation only has to `append`, `replay` (ordered by stamp)
  and enumerate `namespaces`.
- **Folding is deterministic and order-independent.** The `Materializer` applies a table-driven
  per-field policy (`Lww` default, `Union`, `Max`); LWW ties break on `(lamport, replica)`;
  labels, edges and refs are add/remove sets keyed by stamp. The test
  `shuffled_fold_order_converges` in `store.rs` asserts this.
- **Cold rebuild must equal live.** `Store::rebuild` clears the projection and re-folds every
  namespace from the journal. The test `cold_rebuild_matches_live_projection` asserts that the
  rebuilt projection equals the one produced incrementally, and that a *second* store opened
  over the same journal produces the same projection and clock.
- **`apply` is transactional.** `Store::apply` turns a batch of mutations into iotas, validates
  each against a scratch copy of the projection that already includes earlier iotas of the same
  batch, and only when all pass appends to the journal and folds into the live projection. On
  any error nothing is written and the live projection and clock are untouched
  (`blocking_cycle_rejected_transactionally`).
- Backends persist the journal and *may* persist a snapshot as an optimisation (grite-style
  `refs/pim/<ns>/snapshots/<ts>`; a sqlite table). A snapshot is a cache under this ADR: if it
  disagrees with replay, replay wins and the snapshot is rebuilt.
- The core never assumes a git repository; git is one `Journal` backend (exp-001 §4
  "No git-only assumptions in core").

## Consequences

- Backend parity has a mechanical test: replay the same iota stream through sqlite and git and
  compare projections (Issue 2.2 "rebuild-equivalence test").
- Cross-replica merge is a journal union followed by a fold, which is what makes grite's
  push-rebase-by-id-diff applicable to the git backend (ADR 0002 depends on this).
- Cold start is O(iotas) without a snapshot. Snapshots are an optimisation that each backend
  must add; exp-002 notes grite "adds snapshots from day 1" for exactly this reason.
- Every schema change to `Op` is a journal-format change and needs a migration or a versioned
  envelope. The `at` field is excluded from identity so clock skew between replicas never
  changes an id (ADR 0002).
- Benchmarks (Issue 2.6) must report cold-rebuild time on both backends; if replay cost
  dominates, snapshot cadence is the knob, not the truth model.

## Evidence

| Claim | Source | Quote |
| :-- | :-- | :-- |
| Convergence across all three tracker notes | [exp-001 §2 journal vs state](../plans/plan-001-james-dixson-c3af0a/findings/exp-001-prior-art-synthesis.md) line 35 | "No conflict: all three tracker notes converge on event log = truth, index = disposable (**measured:** SPEC.md:415 'The cache is never authoritative'; GUARDRAIL.md:66 'regenerable… not authoritative'). Adopt." |
| ybeads two-layer design | [exp-001 §1 journal row](../plans/plan-001-james-dixson-c3af0a/findings/exp-001-prior-art-synthesis.md) line 29 | "**Two layers**: portable iota journal (Lamport + replica_id) = truth; cache (redb default, sqlite opt-in, in-memory) = disposable; LWW per field table-driven, OR-set edges — SPEC.md:402-470, 534-566" |
| git-work op-log design | [exp-001 §1 journal row](../plans/plan-001-james-dixson-c3af0a/findings/exp-001-prior-art-synthesis.md) line 29 | "op-log per iota under `refs/iota/<id>` in git object DB; CRDT replay; … projection, regenerable, no daemon — GUARDRAIL.md:29-36, 65-70" |
| Cold-start rebuild is a hard requirement | [exp-001 §4](../plans/plan-001-james-dixson-c3af0a/findings/exp-001-prior-art-synthesis.md) line 82 | "Journal truth, cache disposable; cold-start rebuild must work (SPEC.md:402-416; GUARDRAIL #25)." |
| `apply` transactional is a hard requirement | [exp-001 §4](../plans/plan-001-james-dixson-c3af0a/findings/exp-001-prior-art-synthesis.md) line 83 | "`apply`/pour transactional, all-or-nothing (SPEC.md:476-480; GUARDRAIL #47)." |
| No git-only assumptions in core | [exp-001 §4](../plans/plan-001-james-dixson-c3af0a/findings/exp-001-prior-art-synthesis.md) line 85 | "No git-only assumptions in core; git is one profile (GR-025) — reconcile with git-object backend by keeping it a backend, not the substrate." |
| grite's cache is rebuildable; full read is O(appends) | [exp-002 §A](../plans/plan-001-james-dixson-c3af0a/findings/exp-002-beads-grite-source.md) lines 24, 27 | "sled is a rebuildable cache (`grite rebuild`)"; *inferred* "one-commit-per-append with no tree accumulation means a full read is a commit-chain walk, O(appends); snapshots exist precisely to bound that." |
| Dolt-replacement capabilities a backend owes | [exp-002 §D](../plans/plan-001-james-dixson-c3af0a/findings/exp-002-beads-grite-source.md) line 61 | *inferred* "a replacement backend must re-provide: per-row history + diff, branch/merge with a conflict table and a pluggable key-prefix resolver, remote push/pull, and an 'unsynced table' class." |
| Implemented: rebuild equals live | `crates/pim-core/src/store.rs`, tests `cold_rebuild_matches_live_projection`, `shuffled_fold_order_converges`, `blocking_cycle_rejected_transactionally` | `assert_eq!(s.projection(), &snapshot)` after `s.rebuild()`, and again for a fresh `Store::open` over a clone of the journal. |
