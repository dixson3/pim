---
type: Decision
okf_spec: OKF-PLAN
status: proposed
description: 'Proposed ADR for #24: node deletion journals named removals of incident blocking edges (candidate C); tombstones never satisfy readiness; dangling edges are reported; deletion is phased per namespace; restore is optional and cause-scoped; L is incompatible with accepted AD-8 without an unaccepted amendment.'
---
# ADR (proposed): node deletion, incident edges and disconnected survivors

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
operation, no named edge removal, no restore, no edge-payload update and no multi-namespace apply
(`evidence/baseline.json` → `unsupported`).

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

**REC-04 — Edges a deletion cannot remove keep blocking and are reported.** Late edges from
replicas that did not see the deletion, foreign edges outside authority (partial mode) and edges
invisible to a tenant-scoped store remain live against a tombstoned endpoint. The dependent stays
blocked, appears in the candidate's `dangling` query (a proposed API of C; in this investigation it
is computed by the model, not measured in pim), and is released only by a later explicit named removal
(the analogue of consumer dangling-edge repair, CC-C-20). This is C's main operational cost: L
releases these silently, which is exactly its AD-8 failure.

**REC-05 — Atomic per namespace, phased across namespaces.** Phase 1 (home namespace): owned
removals + tombstone in one append. Later phases: each foreign owner namespace's removals, under the
same operation name. Interruption leaves dependents blocked and reported (never falsely released);
retry is idempotent (`S-F11-05`). Shipped pim refuses a two-namespace apply (B-03); no
cross-namespace atomicity is claimed.

**REC-06 — Strict by default; partial is explicit; no disclosure.** Strict refuses before
writing if any required removal is outside the actor's write authority, checked at apply in store
scope. Partial applies authorized phases and reports unresolved effects as a boolean. Responses never
carry identities from unreadable namespaces (`S-F08-02`, `S-F08-04`, `S-F13-04`).

**REC-07 — Lineage is retained.** Non-blocking (lineage/association) incident edges stay live and
followable; every edge, removed or not, remains addressable by birth identity with its removal
names, endpoints and type unchanged (OB-06, OB-17; provenance citations, guidance supersession,
ontology cycles).

**REC-08 — Restore is optional and cause-scoped.** If offered, restoring operation `op` restores
the node and only edges whose active removal cause is `op`; an independent removal (before or
concurrent) is never resurrected, a payload update never restores, and an edge to another deleted
endpoint stays removed (`S-F12-*`, control NC-02). Shipping deletion as **irreversible first** is
acceptable; re-adding a relationship then creates a new identity (CC-C-21, B-06).

**REC-09 — Impact preview contract.** As in `design/impact-preview.md`: snapshot- and
authority-bound token, `stale-authority` before `stale-snapshot`, mutation-time revalidation,
deterministic sets across components, explicit empty sets, no promise beyond the snapshot.

**REC-10 — Survivors.** Retain-all is the only automatic outcome. Operator-selected component
cancellation, app-declared cascade and explicit replacement synchronization are explicit, authorized
steps; canceled is not completed; no ordering is inferred.

**REC-11 — Walk scope.** A walk whose root is deleted reports `root-deleted` with explicit options;
no re-rooting (minimal interface for #25).

**REC-12 — Record format.** Edge-removal records need an operation name/cause and the birth
identity; a deletion-operation record (with phases) is new. Shipped `EdgeRemove{id}` has neither
(`A-S-F07-02-1` fails in the shipped layer). Format work belongs to #27/#28; there are no active pim
stores to migrate.

## Edge handling by direction and role (OB-04)

| Edge (deleted node D) | Role | C | Effect on survivors |
| :-- | :-- | :-- | :-- |
| `X → D` incoming | dependency (`X` waits on `D`) | named removal (owner = `X`'s namespace) | `X` loses the constraint: "no such constraint", not success |
| `D → Y` outgoing | dependency (`D` waits on `Y`) | named removal (home) | `Y` unchanged; `Y` loses a consumer (reported as lost sync) |
| `D → C` outgoing | blocker (`C` waits on `D`, e.g. supporting evidence) | named removal | `C` released by removal, never accepted (NB-2) |
| `K → D` incoming | parent (`K` inherits `D`'s blocked state) | named removal | `K` becomes a root |
| `K → P` (D = K) | parent, under a `waits-for` | named removal | the waiter no longer waits on `K` |
| any | lineage/association | retained, non-blocking | explanations and citations stay current |
| `D → D` | self-loop (non-blocking) | counted once | none |

## Consequences

| Aspect | C | L |
| :-- | :-- | :-- |
| AD-8 | compatible (under INT-01) | incompatible without AD-8a |
| Records per deletion (model) | 2–4 (removals + tombstone + phase markers) | 1 |
| Namespaces written | home + each foreign owner of a removed blocking edge | home only |
| Readiness in a foreign namespace changes without a write there | no | yes |
| Late / unauthorized edges | stay blocking, reported; explicit follow-up needed | silently released |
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

Acceptance of this ADR; INT-01; AD-8a (recommended **not** to accept); whether to ship restore at
all; app cancel states and cascade rules; gate taxonomy; run ownership; purge.
