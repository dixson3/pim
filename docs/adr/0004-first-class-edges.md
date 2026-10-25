# ADR 0004: Edges are first-class, carry `props`, are removed by tombstone, and blocking types are AppSpec-declared and cycle-checked at write

**Status:** accepted
**Date:** 2026-10-20
**Plan:** plan-001-james-dixson-c3af0a (Issue 1.3)

## Context

Two models of an edge were in the prior art:

- **Inline edge.** ybeads stores `(issue, depends_on, type)` with four built-in blocking types
  and open custom types; an edge has no attributes of its own, and blocking cycles are rejected
  at write. beads is the same shape: a typed edge list with a fixed blocking/soft/actor
  vocabulary and `metadata` only on issues.
- **First-class edge.** git-work made the edge its own iota (`kind: edge`) with `edge_type`,
  `from`, `to`, an optional rationale and an optional **confidence**; removal is a tombstone.

claim-atlas, the only reviewed note that models provenance, needs confidence and evidence
attributes on *relations* (`supports`, `refutes`, `qualifies`, `cites`) as much as on claims.
exp-001 observed that ybeads' edge-add / edge-remove iotas are already equivalent to
first-class edges at the journal layer, so the question was only whether the model exposes
edge attributes.

## Decision

Edges are first-class values with their own id and `props`; the set of blocking edge types is
declared by the AppSpec and enforced by a cycle check at write.

- **Model.** `Edge { id: EdgeId, from: NodeId, to: NodeId, ty: String, props: Props }`.
  `EdgeId` is the sha256 of the `EdgeAdd` iota with the embedded `edge.id` zeroed (ADR 0002),
  so an edge is addressable and deduplicates across replicas. `ty` is an open string,
  constrained by the AppSpec, not by core.
- **`props` on edges and nodes.** Confidence, evidence type, rationale and any other
  app-defined attribute ride in `props` on whichever object they describe. Core imposes no
  schema; an AppSpec may require specific props per edge type (ADR 0003).
- **Journal ops.** `Op::EdgeAdd(Edge)` and `Op::EdgeRemove { id }`, both targeted at the
  edge's `from` node. Removal is a **tombstone**: the projection keeps per-edge
  `(stamp, present)` state and the latest stamp wins, so a concurrent add and remove converge
  identically on every replica. There is no hard delete; replay (ADR 0001) reproduces the
  removal.
- **Edge props are LWW as a whole in the materializer.** When replay supplies a later
  `EdgeAdd` with the same id, it replaces the edge (and its props) wholesale and can restore
  its presence; there is no per-prop merge on edges. This is replay behavior, **not a public
  identity-preserving update or re-add API**: `Store::apply` always zeroes the supplied id
  and derives a fresh `EdgeId` from the newly stamped iota. Per-field merge policy applies
  to node props only.
- **Blocking edge types are AppSpec-declared.** The core `Store` holds a configurable
  `blocking_edge_types: BTreeSet<String>` (default `{"blocks"}`, replaced via
  `with_blocking_edge_types`). Issue 3.1's AppSpec `edge_types` entries carry
  `blocking: bool`, and the loader populates this set. Readiness (Issue 3.3) is computed from
  the same set.
- **Cycle check at write.** An `EdgeAdd` whose `ty` is blocking and which would create a cycle
  over blocking edges is rejected inside `Store::apply`'s scratch pass with a `conflict`
  error, and the whole batch is rolled back (`blocking_cycle_rejected_transactionally`,
  `longer_blocking_cycle_rejected`). Self-loops count as cycles. Non-blocking types may form
  cycles (`non_blocking_edge_types_allow_cycles`), for example `related` when declared
  non-blocking. Names alone do not imply that property: the shipped provenance spec now
  declares `supports` and `refutes` blocking (ADR 0012 Amendment 1), so those reject cycles.
- **Structural rules.** `EdgeAdd` requires a non-empty `ty`, an existing non-tombstoned `to`,
  and a `from` in the iota's namespace; `EdgeRemove` requires the edge to exist on `from`.

## Consequences

- claim-atlas-style provenance needs no special edge kind: `supports` with
  `props.confidence = 0.8` is an ordinary edge an AppSpec validates.
- A cycle check on replay is not performed; merging replicas that each wrote a non-cyclic
  edge can introduce a cycle. ADR 0001 keeps both edges in the journal. Readiness now
  reports merged blocking cycles in `ReadinessReport::cycles` and terminates safely
  (`crates/pim-core/src/appspec/readiness.rs`); detection is no longer owed.
- Edge removal does not delete history, so a formula or audit can ask "what blocked this and
  when was it unblocked" from the journal alone.
- Edge `props` are not merged per field. If an app needs concurrent independent edits of two
  props on one edge, it should model that as a node (ADR 0003 open kind) rather than an edge.
- The default blocking set `{"blocks"}` exists so core tests run without an AppSpec; apps
  that borrow beads' vocabulary will declare `blocks`, `parent-child`, `waits-for` and
  `conditional-blocks` as blocking and the rest as soft (exp-002 §D).

## Audit clarification (2026-10-25)

The distinction between replay and public mutation follows `crates/pim-core/src/merge.rs`
(`Op::EdgeAdd` fold) and `crates/pim-core/src/store.rs` (`build_iota`, starting at line 354
at audit time). Content-derived edge identity remains the accepted rule. Whether to add an
identity-preserving update/re-add operation, or retain fresh-identity replacement only,
remains pending an operator decision; this clarification chooses neither new API nor a
lifecycle redesign. The readiness correction records implemented behavior, not a new rule.

### Options awaiting a decision

| Option | Identity and mutation contract | Trade-off |
| :-- | :-- | :-- |
| A: Fresh identity per replacement | Keep current add/remove operations. Replace by removing the old edge and adding a new edge in one apply batch; the new edge has a new ID. | No new wire operation; callers tracking an edge must follow replacements explicitly. Concurrent replacements can create parallel edges. |
| B: Stable edge-instance identity | Keep the hash of the original create/add as identity, like a node. Add explicit updates to props and, if later approved, restoration/participation operations targeting that ID. Keep endpoints/type immutable unless separately decided. | Preserves citations and parallel edges; needs new ops, validation, merge/conflict rules and wire compatibility. Whole-prop versus per-property updates is another decision. |
| C: Identity by relation key | Derive identity from a scoped `(from, type, to)` relation key rather than an occurrence's creation stamp. | Natural deduplication, but changes current identity semantics and collapses parallel assertions unless qualifiers join the key; migration and merge implications are larger. |

No option is selected. **Operator follow-up (2026-10-25): leaning toward B, with the decision
explicitly deferred until the lifecycle investigation is complete.** Current behavior remains
A; no new edge-update API is authorized. Option B can preserve content-derived birth identity
without hashing every later property value into a new identity; it is not the same as option C.
Coordinate any new participation/restoration behavior with the
[lifecycle investigation and planning handoff](https://github.com/dixson3/pim/issues/7), and
define whether an edge models a relationship instance or a distinct evidence assertion before
choosing.

## Evidence

| Claim | Source | Quote |
| :-- | :-- | :-- |
| git-work first-class edges with confidence; removal = tombstone | [exp-001 §1 Edge row](../plans/plan-001-james-dixson-c3af0a/findings/exp-001-prior-art-synthesis.md) line 23 | "**Edge is a first-class iota** (`kind: edge`), directed, carries `edge_type,from,to` + optional rationale/**confidence**; removal = tombstone — GUARDRAIL.md:56-61" |
| ybeads inline edges, blocking cycle rejected at write | [exp-001 §1 Edge row](../plans/plan-001-james-dixson-c3af0a/findings/exp-001-prior-art-synthesis.md) line 23 | "`(issue, depends_on, type)`; 4 blocking types, open custom types ≤50 chars; blocking-cycle rejected at write — SPEC.md:222-244" |
| claim-atlas relation vocabulary | [exp-001 §1 Edge row](../plans/plan-001-james-dixson-c3af0a/findings/exp-001-prior-art-synthesis.md) line 23 | "`supports, refutes, qualifies, cites, defines, …` — README.md:67" |
| Recommendation: first-class edges with `props` | [exp-001 §2 Edges](../plans/plan-001-james-dixson-c3af0a/findings/exp-001-prior-art-synthesis.md) line 40 | "git-work made edges first-class iotas with metadata (confidence) (**measured** GUARDRAIL.md:56). ybeads edge-add/remove iotas are equivalent at the journal layer. Adopt first-class edges with an optional `props` map so claim-atlas confidence rides on edges and nodes alike." |
| Blocking cycles rejected at write is a hard requirement | [exp-001 §4](../plans/plan-001-james-dixson-c3af0a/findings/exp-001-prior-art-synthesis.md) line 89 | "Blocking-edge cycles rejected at write (SPEC.md:242-244)." |
| beads edge vocabulary split blocking / soft | [exp-002 §D](../plans/plan-001-james-dixson-c3af0a/findings/exp-002-beads-grite-source.md) line 57 | "blocking: `blocks parent-child conditional-blocks waits-for`; soft: `related discovered-from replies-to relates-to duplicates supersedes`; actor: `authored-by assigned-to approved-by attests`" |
| Which edge kinds to borrow | [exp-002 §E](../plans/plan-001-james-dixson-c3af0a/findings/exp-002-beads-grite-source.md) line 92 | "borrow `blocks/parent-child/waits-for/related/discovered-from/supersedes`; drop actor-edges" |
| grite labels/deps are add/remove sets | [exp-002 §A](../plans/plan-001-james-dixson-c3af0a/findings/exp-002-beads-grite-source.md) line 25 | "LWW on `(ts, actor, event_id)` for scalars, add/remove sets for labels/assignees/deps (`docs/data-model.md` 'Deterministic Projection')" |
| AppSpec declares `blocking: bool` per edge type | [plan Issue 3.1](../plans/plan-001-james-dixson-c3af0a/plan.md) line 150 | "`edge_types` (with `blocking: bool`), `transitions` (status state machine)" |
| Implemented | `crates/pim-core/src/model.rs` (`Edge`, `Op::EdgeAdd`, `Op::EdgeRemove`), `crates/pim-core/src/merge.rs` (`meta.edges: (stamp, bool)`, `would_cycle`), `crates/pim-core/src/store.rs` (`blocking_edge_types`, `validate`) | Tests `blocking_cycle_rejected_transactionally`, `longer_blocking_cycle_rejected`, `non_blocking_edge_types_allow_cycles`, `ref_remove_and_edge_ids_are_derived`. |
