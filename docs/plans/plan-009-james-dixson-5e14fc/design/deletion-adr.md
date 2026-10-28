---
type: Decision
okf_spec: OKF-PLAN
status: proposed
description: 'Historical deletion ADR and evidence; current scoped acceptance of REC-01–REC-12 and INT-01/INT-02, with AD-8a rejected, is in operator-decisions.md. Safe restore and production preview enforcement remain follow-ups.'
---
# ADR (proposed): node deletion, incident edges and disconnected survivors

> **Subsequent operator reconciliation, 2026-10-28 UTC:** [Accepted decisions](operator-decisions.md) are the current authority: REC-01–REC-12, INT-01 and INT-02 accepted; AD-8a rejected. This document's proposed metadata, status line and pending-decision wording below describe the historical investigation. Measurements remain unchanged. Accepting the bounded clauses does not establish safe reversible restore: #34 owns that unresolved guarantee and release choice; #35 owns production preview/apply enforcement. No implementation is authorized.

**Historical status at delivery:**

**Status:** proposed — not accepted. Accepting this ADR, and any implementation, are separate
operator decisions. Nothing here changes pim at `30052b3`.

**Scope:** #24 (include), contribution to #7 (partial). Binding inputs: plan-008 RQ-1 and AD-1–AD-8
(`references/lifecycle-accepted.txt`) and the accepted edge-identity direction (`ID-1`,
`references/upstream-7.md`). Obligations OB-01–OB-18 and the frozen oracle are in `capture/`.
Evidence: `evidence/*.json`; machine-checked accounting: `probes/validate_package.py`.

## Context

Shipped pim tombstones a node with one record and **treats a tombstoned prerequisite as
satisfied** while its incident edges stay live; no removal and no completion is journaled
(measured, `evidence/baseline.json` B-01; the same mechanism releases late edges, B-04, and
merged-cycle members, B-09). Accepted AD-8 says only completion or an explicit, named, journaled
edge removal releases a dependent. The shipped behaviour is therefore an observed baseline that
differs from the accepted direction, not a design to keep. Shipped pim also has no deletion
operation, no operation-named / cause-bearing edge-removal record (`EdgeRemove{id}` does identify
the removed edge by its birth-derived `EdgeId`, but carries no operation name, cause or reason), no
restore, no edge-payload update and no multi-namespace apply (`evidence/baseline.json` →
`unsupported`).

Two candidates were compared against the same 54 frozen scenarios (15 families, 275 assertions,
265 binding):

- **C — explicit incident-edge tombstones.** 265/265 binding assertions pass — **conditionally**:
  INT-01-dependent passes: 29 (OB-02 release assertions in 29 scenarios pass only because at least
  one release they observe is a removal *emitted by the deletion operation*, counted as an explicit
  named removal). If INT-01 is rejected, C fails OB-02 in those 29 scenarios and **no modelled
  candidate satisfies the full frozen oracle**. (Review pass 1 counted 28 with a stricter classifier
  that ignored mixed deletion/standalone releases; see `evidence/independent-review.md`.)
- **L — endpoint-derived effective liveness.** 230/265 pass; all 35 failures are release
  mechanism (OB-02 in 34 scenarios, OB-09 once): L releases dependents through the endpoint
  tombstone with no edge record. This does not depend on any interpretation.
- **C0 — explicit removals first (supplemental, review R4).** Deletion refuses while any live
  blocking incident edge remains; the caller first issues standalone explicit named removals. It
  needs no INT-01. Run on *altered* setups (pre-removal steps inserted), so it is **supplemental and
  never counted toward the frozen oracle**: 245 binding pass, 2 fail (`A-S-F04-02-1`: incident edges
  are reported across two steps; `A-S-F08-04-1`: no partial mode), 18 not-run (four preview-apply
  scenarios, where a deletion-only token is stale by construction), plus 1 measurement failure
  (`A-S-F12-01-5`, PM-06: a node restore does not bring back standalone removals). The
  combined-batch preview C0 would need is **untested**.
- **Hybrid:** not evaluated beyond C0. L's failures are its defining mechanism, so no mixture of L
  was attempted.

Six negative controls (shipped-like tombstone satisfaction, LWW restore, completion-on-delete,
order-dependent fold, leaky refusal, inverted oracle) were all detected.

**Parent review PR-1 corrections** (`evidence/parent-review-resolution.md`). The frozen counts above
are unchanged. Four model behaviours were corrected and are covered by 22 **supplemental** regression
cases (`evidence/pr1-regressions.json`, never frozen coverage):
- retry now re-checks authority and reports unresolved work;
- the evaluator no longer silently allows a `propagated` mechanism (now interpretation INT-02);
- a dangling edge owned by the deleted node can be repaired;
- previews are token-bound to their node and mode.

These cases also document two counterexamples to broader claims that earlier text made:
- **cross-namespace parent propagation:** a child's readiness can change in another namespace
  with no write there;
- **dangling parent-role edges** do not block.

## Decision (proposed)

**REC-01 — Deletion is a named operation with explicit edge removals (candidate C).**
`delete(node, op)` journals, per live incident **blocking** edge, a removal record carrying the
edge's birth identity and the operation name as its cause, then the node tombstone. Releases are
then `named-edge-removal` (OB-02). Whether removals *emitted by* a previewed, enumerated deletion
operation are "explicit" in AD-8's sense is interpretation **INT-01**, which this ADR adopts and
the operator must confirm. **If INT-01 is rejected**, the same end state is reachable AD-8-strictly
with the C0 packaging: the caller issues the enumerated removals as standalone named removals, and
deletion refuses while any live blocking incident edge remains. C0 loses partial mode and a
cause-scoped restore of those edges, and needs a preview of the combined batch.

**REC-02 — L is not adopted.** L is AD-8-incompatible. Adopting it would require amendment
**AD-8a** ("a node tombstone counts as an explicit, named, journaled removal of every incident
edge"), which is proposed only, unaccepted, and was never counted as satisfying the frozen oracle.

**REC-03 — A tombstone never satisfies readiness.** Shipped readiness must change (handoff to
#28/#27). Deletion is not completion: no completion record, no status change, no closed state
(OB-01; zero fabricated completions across all C/L runs).

**REC-04 — Edges a deletion cannot remove keep blocking and are reported (dependency, blocker,
children roles).** Some edges stay live against a tombstoned endpoint:
- late edges from replicas that did not see the deletion;
- foreign edges outside authority (partial mode);
- edges invisible to a tenant-scoped store.

The dependent stays blocked and appears in the candidate's `dangling` query (dependency,
blocker and children roles only). That query is a
proposed API of C; in this investigation the model computes it, and it was not measured in pim. The
dependent is released only by a later explicit named removal, the analogue of consumer
dangling-edge repair (CC-C-20).

When the dangling edge is owned by the deleted node itself (for example a late outgoing `supports`
edge), the ordinary removal refuses, because it may not touch a tombstoned node. The fix is a
**narrowly scoped, authorized dangling-edge repair**: a named removal of a dangling **blocking-role**
edge that is allowed even though its owner is tombstoned, and that needs write authority over the
owner namespace (supplemental PR1-3a). It is refused without authority (PR1-3b), and it is refused
for retained lineage edges (PR1-3c).

**Exception — parent role:** a dangling `parent-child` edge does **not** block. Parent semantics
propagate only the parent's own blockage, and a deleted parent whose blocking edges were removed has
none (PR1-2b).

Dangling edges are C's main operational cost. L releases them silently, which is exactly its AD-8
failure.

**REC-05 — Atomic per namespace, phased across namespaces.** Phase 1 (home namespace): owned
removals + tombstone in one append. Later phases: each foreign owner namespace's removals, under the
same operation name. Interruption alone leaves dependents blocked and reported (never falsely released; a concurrent restore plus retry is the PR1-1j exception below)
(`S-F11-05`). **Retry** works as follows:
- it re-derives the remaining work from the journal, using the edge manifest recorded in the
  operation's tombstone record, so it never sweeps up late edges;
- it **re-checks write authority for each phase at mutation time**;
- it reports unauthorized work as unresolved (`partial`), never as `applied` (PR1-1a, PR1-1b, PR1-1f);
- it completes once authority exists (PR1-1c);
- only the node's **currently active** deletion can be resumed, **as seen by the retrying
  replica**: a restored or re-deleted node refuses retry of the superseded operation, so retry does
  not re-delete a restored node or journal removals under a superseded name on that replica's view
  (PR1-1g, PR1-1h);
  - *limitation (PR1-1j):* a retry on one replica, concurrent with a restore on another, still
    removes the edge under the old name. After the merge the node is live, the edge stays removed
    and the dependent is released. Neither restore nor retry can undo this; only an explicit re-add,
    which creates a new identity, can. AD-8 is formally met, because the removal is named and
    journaled. Closing this gap would need restore to supersede later same-cause removals, or a
    coordination protocol; neither is proposed here;
- operation names are unique per store: a deletion under a name already used is refused (PR1-1k);
- an operation interrupted before its first phase reports `not-started` and writes nothing (PR1-1i).

Restart recovery from replayed records is modelled: a fresh replica resumes the operation and still
re-checks authority (PR1-1d, PR1-1e). These are supplemental model cases. The frozen scenario covers
only an uninterrupted in-memory retry.

Shipped pim refuses a two-namespace apply (B-03); no cross-namespace atomicity is claimed.

**REC-06 — Strict by default; partial is explicit; no disclosure.** Strict refuses before
writing if any required removal is outside the actor's write authority, checked at apply in store
scope. Partial applies authorized phases and reports unresolved effects as a boolean. Responses never
carry identities from unreadable namespaces (`S-F08-02`, `S-F08-04`, `S-F13-04`).

**REC-07 — Lineage is retained.** Non-blocking (lineage/association) incident edges stay live and
followable; every edge, removed or not, remains addressable by birth identity with its removal
names, endpoints and type unchanged (OB-06, OB-17; provenance citations, guidance supersession,
ontology cycles).

**REC-08 — Restore is optional and cause-scoped.** If offered, restoring operation `op` restores
the node and only edges whose active removal cause is `op` (except after the PR1-1j retry/restore race, where the same-cause removal arrives after the restore and cannot be restored); an independent removal (before or
concurrent) is never resurrected, a payload update never restores, and an edge to another deleted
endpoint stays removed (`S-F12-*`, control NC-02). Shipping deletion as **irreversible first** is
acceptable; re-adding a relationship then creates a new identity (CC-C-21, B-06).

**REC-09 — Impact preview contract.** As in `design/impact-preview.md`:
- a snapshot- and authority-bound token; apply accepts only an issued, unmodified preview and acts
  on the node and mode bound to it;
- `stale-authority` is checked before `stale-snapshot`;
- authority is revalidated at mutation time;
- impact sets are deterministic across components, empty sets are explicit, and nothing is promised
  beyond the snapshot.

Token binding and partial-mode preview are **supplemental** model evidence (PR1-4a–4f); frozen F13
covers snapshot and authority staleness only. Token integrity in the model is a replica-side registry
of issued previews, not a cryptographic design.

**REC-10 — Survivors.** Retain-all is the only automatic outcome. Operator-selected component
cancellation, app-declared cascade and explicit replacement synchronization are explicit, authorized
steps; canceled is not completed; no ordering is inferred.

**REC-11 — Walk scope.** A walk whose root is deleted reports `root-deleted` with explicit options;
no re-rooting (minimal interface for #25).

**REC-12 — Record format.** Edge-removal records need an **operation name / cause** (and a reason
such as `endpoint-deleted` or `dangling-repair`). The deletion-operation information is also new:
the operation name and the edge manifest, carried by the tombstone record in the model.

Shipped `EdgeRemove{id}` **already carries the edge's birth-derived identity**:
- `crates/pim-core/src/model.rs` `Op::EdgeRemove { id: EdgeId }`;
- `EdgeId` is the hash of the canonical creating iota;
- `store.rs` `build_iota` assigns it on `EdgeAdd`;
- `crates/pim-app/src/dag.rs` journals `EdgeRemove { id }`.

What shipped removals lack is any cause or operation name. That is why the shipped cell
`A-S-F07-02-1` (`removed_by: manual-1`) fails. Format work belongs to #27/#28; there are no active
pim stores to migrate.

## Edge handling by direction and role (OB-04)

| Edge (deleted node D) | Role | C | Effect on survivors |
| :-- | :-- | :-- | :-- |
| `X → D` incoming | dependency (`X` waits on `D`) | named removal (owner = `X`'s namespace) | `X` loses the constraint: "no such constraint", not success |
| `D → Y` outgoing | dependency (`D` waits on `Y`) | named removal (home) | `Y` unchanged; `Y` loses a consumer (reported as lost sync) |
| `D → C` outgoing | blocker (`C` waits on `D`, e.g. supporting evidence) | named removal | `C` released by removal, never accepted (NB-2) |
| `K → D` incoming | parent (`K` inherits `D`'s blocked state) | named removal | `K` becomes a root. If the edge cannot be removed (foreign/late), it does **not** keep `K` blocked: a deleted parent with no remaining blockers passes nothing down (PR1-2a/2b) |
| `K → P` (D = K) | parent, under a `waits-for` | named removal | the waiter no longer waits on `K` |
| any | lineage/association | retained, non-blocking | explanations and citations stay current |
| `D → D` | self-loop (non-blocking) | counted once | none |

## Consequences

| Aspect | C | L |
| :-- | :-- | :-- |
| AD-8 | compatible (under INT-01) | incompatible without AD-8a |
| Records per deletion (model) | 2–4 (removals + tombstone + phase markers) | 1 |
| Namespaces written | home + each foreign owner of a removed blocking edge | home only |
| Readiness in a foreign namespace changes without a write there | never from a tombstone alone; **yes** through parent-role propagation of an authorized named removal or completion in another namespace (INT-02; PR1-2a) — the same propagation completion has in shipped readiness | yes, from the tombstone itself |
| Late / unauthorized edges | dependency/blocker/children roles stay blocking and reported; explicit (dangling) repair needed; parent-role edges do not block | silently released |
| Read cost per edge test | 1 lookup | 3 lookups (edge + both endpoints) |
| Restore | cause-scoped; needs authority over each restored edge's owner | flip one register; also revives late edges |
| Convergence (bounded schedules) | 9/9 replica scenarios, 1620 orders (6 enumerated, 3 sampled at 240) | 9/9, 84 orders (all enumerated) |

Costs are model record and lookup counts, not wall time (`evidence/comparison.json`). Preview cost
was **not measured**.

## Cycles

Deleting a member of a merged blocking cycle (#16 input, S-F06-02) under C removes both incident
blocking edges by name, so the surviving member is released by `named-edge-removal`; a third node
waiting on the survivor stays blocked by it. Deleting a member of a merged parent cycle (#15 input,
S-F06-03) leaves the other member's ordinary dependency intact. Ontology cycles (NB-3) are lineage:
retained, never blocking. None of this fixes #15/#16: shipped `ReadinessReport::cycles` still reports
one node per merged parent cycle and none for a merged blocks cycle (reproduced, B-08/B-09).

## Interfaces and handoffs

- **#25** walk ownership: `root-deleted` state and options; survivor frontier is a set across
  components.
- **#8** gates: replacement synchronization authority, placement and explicit order
  (`design/impact-preview.md` §5); no gate synthesis here.
- **#26** retention: deletion is a logical tombstone; history (records, birth identities, removal
  names) is retained; no purge.
- **#27** format: named removal and deletion-operation records; no active-store migration.
- **#28** edge instances: removal/restore by birth identity; cause-scoped restore; the stale
  incoming index (#14, reproduced in B-12) still needs repair.
- **#29** conformance: traced rows R-15, R-20, R-26, R-27, R-33, R-35 and CC-C-19/20/21/27; not
  completed. **#15/#16** remain open defects (reproduced in B-08/B-09, not fixed).

## Not decided here

Acceptance of this ADR; INT-01; INT-02 (parent-propagated releases take their root mechanism); AD-8a (recommended **not** to accept); whether to ship restore at
all; app cancel states and cascade rules; gate taxonomy; run ownership; purge.
