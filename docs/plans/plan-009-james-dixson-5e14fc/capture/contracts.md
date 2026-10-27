---
type: Contract
okf_spec: OKF-PLAN
description: 'Frozen #24 obligation catalog: semantics resolutions, binding obligations (OB-*), policy measurements (PM-*), scenario families, oracle vocabulary, budgets and evidence layers, fixed before any C/L candidate code exists.'
status: frozen
---
# Frozen deletion obligations and evidence schema (Issue 1.1)

This file, `scenarios.json` and `coverage.json` in this folder are the **oracle**. They were
committed before any candidate (C or L) code existed; `coverage.json` → `freeze` records their
SHA-256. A later change to a frozen file is an **amendment**: it must be recorded in
`coverage.json` → `amendments` with a new identifier, and results against it are reported
separately. They never count toward the original frozen coverage.

Paths are relative to the bundle root (`docs/plans/plan-009-james-dixson-5e14fc/`).

## 1. Semantics resolved before candidate runs

**Edge direction and ownership.** An edge `from → to` is an assertion instance whose identity is
the birth hash of its add operation (accepted identity direction, `references/upstream-7.md`
*Current operator decisions*; `references/upstream-28.md`). Its endpoints and type are
immutable. Shipped pim stores the add under the `from` node's namespace (the EdgeAdd target is
`from`), so the **owner namespace of an edge is the namespace of `from`**. For a deleted node
`D`, **incoming** edges are `X → D` (owned by `X`'s namespace) and **outgoing** edges are `D → Y`
(owned by `D`'s namespace). A self-loop `D → D` is a single edge that is both incoming and
outgoing; it is counted once.

**Blocking versus lineage.** An edge type is **blocking** only when the app declares a readiness
role for it. Roles, as shipped in `crates/pim-core/src/appspec/readiness.rs`:
`dependency` (`from` waits on `to`), `blocker` (`to` waits on `from`), `parent` (`from`
inherits `to`'s blocked state), `children` (`from` waits on every parent-child of `to`). Every
other type is a **lineage/association relation** (`related`, `discovered-from`, `supersedes`,
`elaborates`, `cites`, ontology relations): it never affects readiness, and cycles in it are
data (NB-3). "Satisfied" means the prerequisite's authoritative app state is in the app's done
statuses (completion), or a gate predicate holds.

**Release mechanisms.** When a node goes from blocked to ready, or loses a blocker, the
mechanism is classified exactly as one of: `completion` (the blocker reached a done status by
an app-state write), `named-edge-removal` (the blocking edge instance was removed by a journaled
removal record that carries an operation name and the edge identity), `tombstone-satisfaction`
(shipped: a tombstoned blocker counts as satisfied), `derived-endpoint-tombstone` (the edge is
treated as dead because an endpoint is tombstoned, with no removal record), or `other`. AD-8
allows only `completion` and `named-edge-removal`.

**Interpretation flagged for the operator, not decided here.** Whether an edge removal that is
emitted *by* a deletion operation, enumerated by edge identity in a previewed manifest and
journaled per edge under the operation's name, is an "explicit, named, journaled edge removal"
in AD-8's sense is an interpretation. This investigation treats it as satisfying AD-8 and states
that interpretation in the ADR. A candidate that releases without any per-edge removal record
does not satisfy AD-8 under any interpretation.

**Snapshot boundary.** An impact statement is relative to a named snapshot: the set of
namespaces the actor can read, and for each a head (operation count plus the maximum stamp) and
a digest of the operation identities. Edges owned by a namespace outside the snapshot are
**unknown**, never assumed absent. A preview cannot promise unseen remote edges.

**Exclusion, deletion, completion, retention.** Exclusion is a participation decision (P-style,
app-opt-in, AD-3); it never changes existence, completion or readiness (AD-8). Deletion here is
a logical tombstone; it is not erasure (#26) and not completion. Completion is app state (AD-6).

**Authority.** An actor holds write authority over a set of namespaces and read visibility over a
set of namespaces. Writing an edge removal requires write authority over the edge's owner
namespace. Authority is evaluated at mutation time; a preview may bind the authority context it
was computed under, but does not grant authority. Two scopes are distinguished: a **preview** is
computed over what the actor can read (actor scope); **apply-time validation** is performed by
the store over every namespace it hosts (store scope), so it can detect foreign incoming edges the
actor cannot read and must then answer without disclosing them. A deployment whose store hosts
only some tenants (shipped tenant-scoped journals) cannot see foreign edges at all; that case is
the late-edge case (F11), not an authority check.

## 2. Binding obligations (OB-*)

Each obligation names its source. "Binding" means accepted decisions or required #24 outputs;
it is never a policy preference.

| ID | Obligation | Source |
| :-- | :-- | :-- |
| OB-01 | Deleting a node never records or implies a successful completion of it or of any other node. A survivor that loses a constraint has "no such constraint", never a success observation. | #24 Q1; AD-8; upstream-7 interpretation guidance |
| OB-02 | A dependent is released only by completion or an explicit, named, journaled edge removal. Tombstone-satisfaction and derived endpoint liveness are not release mechanisms. | AD-8 |
| OB-03 | Hidden or excluded unfinished prerequisites keep blocking; exclusion is not deletion, completion or satisfaction. | AD-8; AD-3; RQ-1 |
| OB-04 | Both incident directions are defined per readiness role; edge-type-specific handling (blocking vs lineage) is explicit. | #24 Q2 |
| OB-05 | Cross-namespace edges remain supported; deletion handles foreign-owned incoming edges with explicit authority, refusal or partial outcomes. Partial or refused outcomes never disclose identities the actor cannot read. | #24 Q2; R-26; plan review C3 |
| OB-06 | Edge identity is stable: every removal, restore or payload change refers to the birth identity; endpoints/type never change; parallel assertions remain distinct; removed edges stay followable in history. | upstream-7 ID decision; #28; #24 Q7 |
| OB-07 | Restoration (if offered) never resurrects an edge instance removed by a separate, independent removal, and a payload update never implicitly restores an edge. Irreversibility is an acceptable answer. | #24 Q3; upstream-7 ID decision |
| OB-08 | Merged journal replay converges regardless of delivery order; duplicate or retried operations are idempotent; cold rebuild equals incremental state. | #24 Q3; R-26; R-27 |
| OB-09 | Interrupted multi-step (multi-namespace) deletions leave a reported, safe partial state: no false release, no completion; retry under the same operation identity completes without duplicate effects. No single-namespace measurement is claimed as cross-namespace atomicity. | #24 Q3; R-26; R-27 |
| OB-10 | Late edges (added by a replica that did not observe the deletion) are handled deterministically and visibly; they do not silently release or silently strand dependents. | #24 Q3; R-20 |
| OB-11 | Impact is reported as sets across all surviving components: affected nodes/edges (both directions), newly ready, still blocked with reasons, components, frontier, lost synchronization. Empty sets are explicit, never a success claim. | #24 Q4; R-11; R-36 |
| OB-12 | Cycles (non-blocking data cycles, merged blocking cycles, parent cycles) are handled without claiming #15/#16 are fixed. | #24 Q4; #15; #16; NB-3 |
| OB-13 | A ready walk whose root is deleted gets an explicit scope outcome; no automatic re-rooting, cancellation or completion. | #24 Q5; R-06; R-35 |
| OB-14 | Four survivor policies are compared: retain-all, operator-selected component cancellation, app-specific cascade, explicit replacement synchronization. None runs automatically; cancellation is distinct from completion; synchronization requires an explicit authorized order. | #24 Q5–Q6; R-08; R-33 |
| OB-15 | A preview names its snapshot and authority context; a stale snapshot or changed authority is detected at apply and causes refusal/recomputation, never a silent apply. Ordering is deterministic. | #24 Q4/Q8; plan review C3 |
| OB-16 | Replay/fold/rebuild emits no external effects and never resolves external references; references are inert strings. | context constraint; R-22 |
| OB-17 | Non-task memory (guidance lineage, provenance evidence, ontology cycles) remains valid under deletion: no workflow completion imposed, lineage/evidence explanations retained. | NB-1..NB-4; plan scope |
| OB-18 | Container completion is not implied by disconnection; deletion does not close a container. | R-35; NB-5 |

## 3. Policy measurements (PM-*) — not binding

These are reported for comparison only. Neither candidate passes or fails on them.

| ID | Measurement |
| :-- | :-- |
| PM-01 | Journal records written per deletion. |
| PM-02 | Namespaces written per deletion (authority footprint). |
| PM-03 | Whether readiness in a namespace changes without a write in that namespace. |
| PM-04 | Edge records examined per readiness evaluation (read cost proxy). |
| PM-05 | Whether a late edge needs a follow-up explicit operation. |
| PM-06 | Restore expressiveness (what a node restore can and cannot bring back). |
| PM-07 | Whether dependents of a deleted prerequisite are released (the operator's *preferred direction* in #24, a hypothesis under test, not an accepted rule). |

## 4. Scenario families

Mandatory families need at least one **executed** case per candidate C and L. An executed case is
one whose assertions were actually evaluated against the candidate, including measured refusals
and incompatibilities. Unsupported/not-run cells never discharge a family.

| Family | Scope | Mandatory |
| :-- | :-- | :-- |
| F01 | Target state: unfinished, completed, excluded | yes |
| F02 | Incident direction per role (dependency, blocker, parent, children) | yes |
| F03 | Edge-type exceptions: blocking vs lineage vs association | yes |
| F04 | Parallel assertions, self-loops, irrelevant non-blocking edges | yes |
| F05 | Topology: diamond joins, splits into components, multi-ready frontier, empty frontier | yes |
| F06 | Cycles: ontology data cycle, merged blocking cycle (#16), parent cycle (#15) | yes |
| F07 | Edge payload change, independent removal, restore (identity) | yes |
| F08 | Cross-namespace ownership, authority, refusal, partial, non-disclosure, restricted visibility | yes |
| F09 | Opaque external refs; replay without effects or resolution | yes |
| F10 | Non-task memory: guidance supersession, provenance evidence, ontology | yes |
| F11 | Concurrency: late edges, concurrent delete/add, replica order, duplicates, retries, interruption, cold rebuild | yes |
| F12 | Restore conflicts: restore vs independent removal / payload update / late edge | yes |
| F13 | Preview: snapshot identity, stale snapshot, authority revocation, determinism, empty/multi sets | yes |
| F14 | Survivor policies and walk scope after root deletion | yes |
| F15 | Negative controls: deliberately wrong candidates/expectations the harness must reject | yes (harness validity; reported separately) |

## 5. Oracle vocabulary

Every assertion in `scenarios.json` has a stable ID `A-<scenario>-<n>`, an obligation ID, and a
`check` object evaluated identically for every candidate. Check kinds:

| Kind | Holds when |
| :-- | :-- |
| `ready` / `blocked_by` | The node's readiness / a named blocker matches `expect`. |
| `status` | The node's authoritative app status equals `expect` (unchanged unless a step set it). |
| `no_completion_fabricated` | No record written by a delete/restore/cascade step sets a done status, and no node's status changed except by explicit status steps. |
| `release_mechanisms` | Every release observed across the steps uses a mechanism in `allowed`. |
| `edge_effective` | The edge's effect on readiness/traversal (`true` = live). |
| `edge_history` | History still yields the edge by birth identity with unchanged endpoints/type and its removal records (if any) with names. |
| `tombstoned` | Node tombstone flag equals `expect`. |
| `outcome` | A step's result is `applied`, `refused`, `partial`, `stale-snapshot` or `stale-authority`. |
| `no_disclosure` | A step's response contains none of the listed identities. |
| `frontier` / `newly_ready` | The ready set / the set that became ready equals `expect` (sorted). |
| `components` | Weakly connected live components over effective edges equal `expect`. |
| `converges` | All delivery schedules produce one state digest. |
| `effects` / `resolver_calls` | Count of external effects / reference resolutions equals `expect`. |
| `participation` | The participation decision equals `expect`. |
| `stranded_reported` | Every survivor blocked only by a tombstoned endpoint is listed in the report's `dangling` set. |
| `preview` | A preview field equals `expect`. |
| `survivor` | A survivor-policy result field equals `expect`. |
| `outcome_in` | A step's result is one of `expect`. |
| `report_edge_count` | A step's report lists exactly `expect` distinct incident edge identities. |
| `ref_history` | The external reference string is retained, unresolved, on the node's history. |
| `rebuild_equal` | A cold rebuild from the journal equals the incremental state. |
| `removal_records` | The number of distinct removal records for an edge equals `expect` (or is at most `expect_max`). |
| `preview_equal` | Two previews of the same snapshot are byte-identical. |
| `walk` | A walk-scope field equals `expect`. |

An assertion is evaluated on the final state unless it names `at`: `setup` (after setup, before
any step), a checkpoint name, or a step index (state immediately after that step). Assertions
whose `obligation` starts with `PM-` are non-binding measurements: their outcome is reported
but never counts as a requirement pass or failure.

Outcomes recorded per assertion: `pass` (oracle held), `fail` (oracle violated; for OB-02 this is
an **AD-8 incompatibility**), `unsupported` (candidate does not define the operation — only
allowed when the candidate's contract explicitly excludes it), `not-run`, `inconclusive`
(timeout or harness error). A refusal that the oracle expects is a `pass` of an `outcome` check,
not a pass of any other obligation.

## 6. Evidence layers

| Layer | Meaning | File(s) |
| :-- | :-- | :-- |
| `shipped` | Measured against pinned production `30052b3` with disposable stores | `evidence/baseline.json` |
| `model` | Bundle-local candidate model run against frozen scenarios | `evidence/cascade.json`, `evidence/liveness.json`, `evidence/preview.json`, `evidence/survivors.json`, `evidence/merge-history.json` |
| `control` | Negative controls; prove detection, never counted as coverage | inside the files above, `layer: control` |
| `supplemental` | Altered setups or amendments; never counted as frozen coverage | `supplemental` arrays only |
| `proposed` | Contract text with no executable behaviour | `design/*.md` |

A model pass is never a shipped capability. Unavailable shipped APIs (restore, edge payload
update, multi-namespace apply) are recorded as `unsupported` in the shipped layer only; the
candidates must still be tested on them.

## 7. Budgets and schedule rules (frozen)

See `coverage.json` → `budgets`. Summary: concurrency scenarios enumerate every delivery order
of their non-setup records when the count is at most 6 (≤ 720 orders); otherwise a seeded sample
(`random.Random(9009)`) of 240 orders. A hard cap of 6000 schedules applies to the whole run.
Timeouts: model full run 300 s; shipped full run 2400 s including cold compile; bounded
`--verify-recorded` 240 s. A timeout is `inconclusive`. Budget-excluded combinations are listed in
`coverage.json` → `excluded_combinations` and limit the conclusions accordingly.
