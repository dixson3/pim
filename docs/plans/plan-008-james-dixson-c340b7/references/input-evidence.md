---
type: Reference
okf_spec: OKF-PLAN
description: 'Portable, provenance-pinned excerpts of plan-007 requirements/handoff/NB scenarios, plan-006 measured-vs-model distinctions, and pim source on which plan-008 oracles depend.'
---
# Input evidence (Issue 1.1)

Everything a cold reader needs to check plan-008's frozen oracles without a neighbouring
checkout. All repository paths are relative to the pim repository root and pinned at
`a2c2679ab8b4fc4ee825dd9991ea2315224686dd` (the "baseline"). The machine-readable pins (sha256,
git blob ids, baseline-identity checks) are in `capture/source-manifest.json`; copied fixtures
are under `capture/fixtures/` (verbatim, hashes in the manifest).

Labels used below: **verbatim** = copied text, unchanged; **excerpt** = contiguous verbatim
subset; **paraphrase** = plan-008 wording, marked as such. Nothing in this file is a plan-008
measurement.

## 1. Plan-007 requirements (excerpt)

Source: `docs/plans/plan-007-james-dixson-fe4b4c/capture/requirements.json`
(sha256 `db6b6f67cceb1997c237677877898f2626bdc83a104e98e9befcfec22ec6a79c`, copied verbatim to
`capture/fixtures/plan-007-requirements.json`) and its table form `capture/requirements.md`
(sha256 `445a726e855ee3c12d9bb1987153a55bc47df11d81c93a982f2754311086b0d0`).

Vocabulary (requirements.md "How to read", excerpt): *strength* is the consumer's need;
*evidence_status* is what was **measured on bd 1.3.1**; *boundary* is a **hypothesis** about
where the capability would live in pim. "Nothing here selects a pim API, app or lifecycle
model."

Every requirement plan-008 maps (statement and notes verbatim from requirements.json):

| ID | Title / strength / evidence / boundary | Statement (verbatim) | Notes (verbatim) |
| :-- | :-- | :-- | :-- |
| R-02 | Create typed nodes with props and edges in one call / required / measured-consistent / library-capability | Create a node of a given type (task, epic, gate) with priority, verbatim multi-line description, parent, blocking dependencies, labels and a JSON metadata map in one call, returning the new id. | Single-call atomicity of create+edges+metadata is assumed by consumers; partial failure inside one create was not probed. Gate creation with structured metadata is evidenced under R-16 (S-F5-01). |
| R-04 | Complete enumeration with filters; default view hides closed / required / measured-mixed / library-capability | Enumerate the whole store including closed nodes, and filter by parent, type, status, label, metadata field and external ref. The default listing hides closed nodes; consumers request history explicitly. Consumers must never receive a silently truncated set. | The closed-hidden default is a beads view policy (app-policy), not a memory rule (NB-5). |
| R-05 | Gates excluded from default listings and readiness / required / measured-mixed / app-policy | Gate nodes do not appear in plain listings or in the ready frontier; they are enumerated explicitly (by type or include-gates) with their metadata. | Consistent: gates never appear in ready or plain listings; ready --include-gates is rejected. Divergent from consumer documentation: gate list --json does carry metadata (coordinator.md's table says it does not). See S-F5-01. |
| R-06 | Containment hierarchy with direct-children queries / required / measured-consistent / library-capability | Nodes have at most one structural parent (parent-child edge); consumers query direct children (including gates and closed children) and walk deeper levels themselves. | Dotted child ids (<parent>.N) were observed; whether any consumer REQUIRES the dotted form is unresolved (CC-A-15). Multi-parent tolerance (CC-C-03) was not probed. |
| R-07 | Beads status lifecycle and terminal predicate / required / measured-consistent / app-policy | Statuses open, in_progress, blocked, closed; close stores a reason that round-trips verbatim (used as a tombstone record); reopen is update to open; 'terminal' means status == closed, gates included. | This is the strongest overfitting risk: guidance and provenance apps have different, non-terminal-by-design state machines. |
| R-08 | Consumer-enforced close ordering; bd refusal as backstop / optional / measured-consistent / app-policy | yf-plan orders gate-resolve before wrapper-close and checks this itself; bd 1.3.1 additionally refuses to close a node with an open blocking dependency unless forced, and allows closing a blocker with open dependents. The refusal is a backstop the consumer does not rely on (CC-A-16 incidental), and R-33's deferral needs close NOT to refuse. | Resolves the CC-A-16/CC-D-22 contradiction as a measurement only; the requirement is the consumer's own ordering (independent review F3). |
| R-09 | Claim / required / measured-consistent / app-policy | Claim sets in_progress and the actor as assignee in one step; re-claim by the same actor is idempotent; a claimed node leaves the ready frontier. | Contention between two actors was not probed. |
| R-10 | Mutations target explicit ids / required / measured-divergent / adapter-syntax | Consumers always pass the id to close/update and treat an implicit 'last touched' target as a hazard. | (none) |
| R-11 | Multi-ready frontier / required / measured-mixed / library-capability | General capability: a frontier of nodes whose blocking dependencies are all satisfied, optionally scoped to a subtree, with several nodes ready at once and the frontier advancing as blockers close. Beads app policy on top: eligible = open, unclaimed, non-gate; consumers drain it as the work queue. | Divergent: open epics are returned by ready at every nesting level (S-F5-01, S-F3-06), while yoshiko-flow's loop drains ready until empty and closes containers only in its own cascade, so it must filter containers itself. ready --parent is recursive (includes grandchildren), unlike list --parent (R-06). Which edge types block and which states are eligible is app policy (NB-1/2/3). |
| R-12 | Typed dependency edges; only blocking types gate readiness / required / measured-consistent / library-capability | Edges carry a type (blocks, parent-child, discovered-from, related, ...). blocks withholds readiness; discovered-from and related do not. Dependencies are listable in both directions. | (none) |
| R-13 | Epic-blocking rule / convention / measured-divergent / app-policy | yoshiko-flow never makes a task block an epic and creates child epics with --parent only, citing a bd 1.0.5 rejection. | (none) |
| R-14 | Blocking-cycle prevention / optional / measured-consistent / app-policy | Consumers run a cycles check only as an advisory print; bd 1.3.1 refuses the edge that would close a blocking cycle at write time. | Cycle rejection must be per edge type in a general store: ontology relations may be cyclic (NB-3). |
| R-15 | Removal by tombstone, not deletion / required / measured-mixed / unresolved | Consumers never delete; removal is close -r with a reason. Hygiene repairs dangling edges and records removed edges for restore. | bd delete removes incident edges (no dangling edge on that path) and an edge to a deleted id cannot be re-added, so hygiene's restore-to-deleted path (CC-C-21) cannot work as written. Deletion/retention semantics belong to #24. |
| R-16 | Gates: structured metadata, explicit resolution / required / measured-mixed / app-policy | A gate is a node with structured metadata (gate_type, test, test_class, cwd) that blocks work until resolved with a reason; resolution is a close. Human gates are never auto-resolved. | No bd auto-resolution: a gate whose blockers have closed stays open (S-F5-02). The documented 'reconcile gate auto-resolves' must be consumer or app logic. |
| R-17 | Complete gate enumeration / required / measured-consistent / adapter-syntax | Gate enumeration must return every gate; consumers pass explicit limits because the default page truncates silently. | gate list's default page returned 50 of 52 with exit 0, and which 50 varied between repeats; list --type gate returned all 52 even without a limit. |
| R-18 | Template instantiation (formula pour) / required / measured-divergent / library-capability | General capability: instantiate a store-local template with variable substitution into a subgraph, returning the root id and a step-key -> id mapping; template dependency chains become blocking edges. Beads app policy on top: a gate step becomes a 'Begin:' wrapper plus a real gate linked by blocks; the poured root is a molecule. | (none) |
| R-20 | Loop growth during execution / required / measured-consistent / library-capability | Create nodes mid-execution with discovered-from provenance and a parent, fan out dynamically, and add blocking edges onto existing not-yet-ready nodes; the frontier updates immediately. | (none) |
| R-21 | Ephemeral instantiation (wisps) / optional / measured-consistent / unresolved | Instantiate a formula as ephemeral nodes hidden from default listings, then burn (delete) them non-interactively. | Only yf-plan's investigation wisp uses this; retention/ephemerality semantics belong to #26. |
| R-22 | Local external reference per node / required / measured-consistent / library-capability | One external_ref string per node: set, read on show and list rows, and filter by it. Never-clobber is consumer policy; bd overwrites silently. | Upstream sync itself is excluded (R-31); only local ref persistence is required. |
| R-23 | Per-node metadata map / required / measured-consistent / library-capability | A JSON metadata map per node (plan, plan_dir, plan_issue, upstream, disposition, yf_attempts, agent, context): whole-object update merges, per-key set/unset preserves siblings, list rows carry it and can be filtered by a field. | Whole-object merge (CC-B-08, unresolved in source) is measured true on 1.3.1. Numeric strings are coerced to numbers. |
| R-26 | Atomic batch of writes / required / measured-consistent / library-capability | Apply many writes (dep wiring) as one transaction; any failing line rolls back the whole batch. | (none) |
| R-27 | Resume after crash / required / measured-consistent / app-policy | Find in_progress (claimed) nodes left by a crashed session and reset them to open so they re-enter the frontier; never auto-close. Retry counting is consumer metadata. | (none) |
| R-33 | Gate deferral by tombstoning blocked work / unresolved / measured-mixed / app-policy | A failing gate whose instructions define deferral tombstones the beads it blocks with close -r and the run continues. | S-F2-02 shows close of a blocked bead is refused without --force; deferral by plain close -r as described would fail on 1.3.1 unless forced or the gate is resolved first. Consumer-side open question. |
| R-35 | Container completion is explicit / required / measured-mixed / app-policy | Containers (plan molecule, child epics) are closed only by the consumer's own bottom-up close cascade, after verifying children; the consumer expects no automatic container close. | Plain epics did not auto-close when their last child closed (S-F3-06). A poured molecule root DID auto-close ('all steps complete') when its last step closed (S-F6-01): divergent for molecules. Question for #23: is automatic container completion a derived view or a state transition? (independent review F2) |
| R-36 | No reliance on row order / unresolved / measured-consistent / adapter-syntax | Consumers must not rely on the order of list rows, ready rows or embedded dependency arrays. | In 10 of 34 run scenarios the two repeats differ only in array order (rows keyed by random ids); in S-F5-03 the default gate list page selects different rows. Check outcomes were identical across repeats in all 34. Contracts index [0] only on single-element show arrays (CC-B-16); whether any consumer depends on list order was not established for every caller (independent review F6). |

**ID-meaning check (plan-008).** Every ID named in plan-008 Issue 1.1 was checked against
requirements.json. R-04, R-05, R-21 are the three default filters; R-09/R-27 claim and resume;
R-11/R-12 frontier and blocking edge types; R-07/R-15/R-16 status lifecycle, tombstone removal,
gates; R-35 explicit container completion. All match the plan's description; **no ID
discrepancy was found.** One nuance is recorded rather than bent: R-15's "tombstone" is bd's
`close -r` with a reason (a *closed* record), not pim's `Op::Tombstone` (existence removal). The
two must not be conflated in oracles (see family F-17, scenario S-53 in `capture/scenarios.json`).

### 1.1 Measured bd 1.3.1 divergences (verbatim from requirements.md; version-specific)

> All are **version-specific** observations of bd 1.3.1 embedded mode, not pim requirements.

1. **Formula gate steps pour a gate-typed wrapper** (R-18, S-F6-01).
2. **Poured molecule roots auto-close** when their last step closes (`close_reason: "all steps complete"`; R-35, S-F6-01); plain epics do not (S-F3-06). yoshiko-flow expects its own cascade to close containers.
3. **Open epics (not molecule roots) are in the ready frontier** at every nesting level, and `ready --parent` is recursive while `list --parent` is direct-only (R-11, R-06, S-F5-01, S-F3-06). A consumer loop that drains `ready` must filter containers.
4. **Epic-blocking rule not enforced** (R-13, S-F3-02, S-F3-05) in either direction.
5. **Plain `list --json` returned 55 of 55** despite the help's stated default limit of 50 *(harness environment; unexplained)*; `gate list` truncates at 50 and *which* 50 varies between runs (R-04, R-17, S-F1-04, S-F5-03).
6. **`gate list` carries metadata** (R-05, S-F5-01), contrary to coordinator.md's table.
7. **No gate auto-resolution** (R-16, S-F5-02): "the reconcile gate auto-resolves" is not bd behavior.
8. **Id-less `close` is refused** *(harness environment)* (R-10, S-F2-04).

(Item texts 1–8 are the first sentence(s) of each requirements.md item; elided tails are
marked by the item's end.) plan-008 records these as `kind: observed-bd-1.3.1-divergence` in
`capture/coverage.json`; none is used as an oracle expectation.

## 2. Plan-007 handoff to #23 (verbatim)

Source: `docs/plans/plan-007-james-dixson-fe4b4c/capture/handoff.md`
(sha256 `e8dbba8420ba3004c5ab380c42186f8bb0412a8cefd6fe3d0ed4f9def66acaf5`), section "For #23",
items in source order (note the source numbers `7a` before `7`). plan-008 ids HQ-xx in brackets.

- [HQ-01] 1. **Default visibility is a bundle of beads view policies.** Plain listings hide closed nodes (R-04), gates (R-05) and ephemeral nodes (R-21); yoshiko-flow asks for each explicitly (`--all`, `--type gate`/`--include-gates`, `--include-ephemeral`) when it needs them. *Question:* is "views-only" (#23 option 1) sufficient to reproduce three independent default filters, and are they app-declared views rather than a stored participation field? NB-5 shows a completed node that must remain recallable.
- [HQ-02] 2. **Readiness is the central workflow computation** (R-11): open, unclaimed, non-gate, all *blocking-type* dependencies closed, optionally scoped to a subtree; multi-ready. Only `blocks` withholds readiness; `discovered-from`/`related` do not (R-12). **Measured divergence:** bd 1.3.1 puts open epics in the frontier at every level and scopes `ready --parent` recursively, while yoshiko-flow's loop drains `ready` until empty and closes containers itself (S-F5-01, S-F3-06). Whether containers belong in a frontier is a view/eligibility question. *Question:* where does "which edge types block" and "which states are eligible" live, given NB-1/NB-2/NB-3, where readiness is meaningless or edges carry props?
- [HQ-03] 3. **Completion is `status == closed`, gates included** (R-07), with a verbatim close reason used as a tombstone record (R-15) and reopen by status change. *Question:* how does a beads app express this without making open/closed a core authority (#23 "removal of core open/closed")? NB-1 (superseded, never closed) and NB-2 (accepted can return to contested) are the counterexamples.
- [HQ-04] 4. **Close ordering is enforced by the consumer** (R-08, corrected after review F3): yf-plan resolves the gate before closing the wrapper and checks this itself. bd 1.3.1 also refuses to close a node with an open blocker unless forced, but that refusal is a backstop yoshiko-flow does not rely on, and its gate-deferral path (R-33) would need close *not* to refuse. *Question:* should ordering be an app transition guard over edges (cf. provenance P8), or stay consumer logic?
- [HQ-05] 5. **Gates are ordinary nodes** with structured metadata, resolved by closing, never auto-resolved (R-16, S-F5-02), excluded from readiness (R-05). *Question for #8/#23:* is "gate" a kind with its own participation in readiness, or a blocking edge with a condition?
- [HQ-06] 6. **Removal is tombstoning, not deletion** (R-15): consumers never delete; bd's delete removes incident edges. Deletion semantics are #24's, but #23 must not map Close to exclusion silently.
- [HQ-07] 7a. **Container completion is explicit for the consumer** (R-35): yoshiko-flow closes containers bottom-up in its own cascade and expects no auto-close. bd 1.3.1 leaves plain epics open but **auto-closes a poured molecule root** when its last step closes (S-F6-01, review F2). *Question:* is "all children terminal" a derived view, an app rule, or a stored transition, and does it fire on replay/merge?
- [HQ-08] 7. **Claims and resume are state + assignee** (R-09, R-27): claimed nodes leave the frontier; resume resets in_progress to open. Retry counts are consumer metadata (R-23).
- [HQ-09] 8. **Typed edges and per-node metadata are general needs** (R-12, R-22, R-23): plausible library capabilities, independent of beads.
- [HQ-10] 9. **Row order is not a contract** (R-36): repeats differ in array order; consumers should not depend on it, and #23's views should not promise one.

"**Lifecycle questions this capture does NOT answer:** concurrent claims by two actors; merged
concurrent transitions; replay/re-fold of transitions; as-of historical queries (bd's Dolt
history was not exercised); behavior under AppSpec change; cross-app edges. #23 must
investigate these directly." (verbatim). plan-008 ids: HQ-11 concurrent claims, HQ-12 merged
concurrent transitions, HQ-13 replay/re-fold, HQ-14 as-of historical queries, HQ-15 AppSpec
change, HQ-16 cross-app edges.

Handoff "Deferred" (excerpt): "**#29 later stages:** `beads-*.toml` app mapping; a conformance
suite derived from `scenarios.json` …; **#30 emulator:** CLI/JSON impedance (R-01, R-17, R-25,
R-28) … Must not hide missing readiness/gate/formula/loop/wisp semantics in an adapter-owned
graph engine (operator direction). **#24 deletion, #25 walk ownership, #26 ephemerality, #8
gates:** inputs R-15, R-06, R-21, R-16 respectively."

## 3. Non-beads counterexamples NB-1..NB-6 (verbatim)

Source: `docs/plans/plan-007-james-dixson-fe4b4c/capture/non-beads-scenarios.md`
(sha256 `45ff3ebe5a348802ccbc31a1e97a932511b1bd8aa502934cb815b084e4293a82`). Status in source:
"Everything here is **model** (reasoned use case), not a measurement". `F#` in these quotes are
**plan-007's** consumer families F1–F10, not plan-008 families (F-01…) nor defects F1–F9.

**NB-1 Guidance supersession: replaced, never completed.** A rule `R1` ("use bd batch for dep wiring") is superseded by `R2`. pim's guidance app models this as a `supersedes` edge `R2 → R1` and moves `R1` to `superseded`; nodes are *retired, never closed* (`apps/guidance.toml` header, invariants G2/G3).
- **Breaks if universal:** a single open/closed lifecycle (F2), "closed means done", and close reasons as the record of completion. `superseded` is not success or failure; `R1` stays queryable, and "what did we believe on date D" needs it.
- **Breaks if universal:** `supersedes` read as a blocking dependency (F3). `R2` does not wait for `R1`; neither is "ready". A readiness frontier is meaningless for this kind.
- **Constraint for #23:** participation (is `R1` in default views?) is separate from workflow progress; a superseded rule may be excluded from a default view yet must remain addressable.

**NB-2 Claims, evidence and retraction: confidence on edges, non-terminal states.** `claim` C is `proposed`; evidence E1 `supports` C (confidence 0.8) and E2 `refutes` C (0.6). Per `apps/provenance.toml` P8, C may become `accepted` only with a support ≥ 0.7 and no higher-confidence refutation. Later E3 refutes at 0.9; C becomes `contested`, then the author `retracted` it.
- **Breaks if universal:** edges as untyped blockers without props (F3). Here the edge carries a required numeric `confidence`, and the *same* edge type participates in a state guard.
- **Breaks if universal:** `closed` as the only terminal state (F2). `accepted` and `retracted` are both "done" for listing purposes (`done_statuses` is cross-kind), but `accepted` can return to `contested` when new evidence arrives — terminal is not irreversible.
- **Breaks if universal:** "reopen" as an exceptional correction (F2). For claims, re-assessment is the normal path.
- **Constraint for #23:** retraction must not erase history: as-of queries ("was C accepted on date D, on what evidence?") need retained edges and states.

**NB-3 Ontology relations: not a DAG, cycles may be legitimate.** Concepts `Dog`, `Canine`, `Mammal`: `Dog subClassOf Canine`, `Canine equivalentTo Dog` (symmetric), `Mammal hasPart Organ`, `Organ partOf Mammal` (inverse pair). An `equivalentTo` or `sameAs` pair is a two-node cycle by construction; mutual `relatedTo` links are common.
- **Breaks if universal:** cycle rejection or cycle warnings on every edge type (F4). yoshiko-flow runs `bd dep cycles` as a health signal; for ontology relations a cycle is data.
- **Breaks if universal:** parent/child containment as the only hierarchy (F9). An ontology class can have many superclasses; `subClassOf` is a typed many-to-many relation, not a container.
- **Breaks if universal:** readiness computed over *all* edges (F3). Only edge types an app declares as blocking may participate.
- **Not claimed:** that pim should reason over these relations (transitive closure, classification). That is explicitly out of scope.

**NB-4 Cross-app linkage: a claim citing work.** Provenance claim C cites issue I ("bd 1.3.1 types the start wrapper as gate" — see the baseline) and guidance rule R2 is linked to C by a **hypothetical cross-app edge**. No shipped AppSpec defines such an edge: guidance's `elaborates` runs guidance → rule *within* the guidance app (`apps/guidance.toml`). The scenario is a model of a plausible need, not grounded in a shipped definition.
- **Breaks if universal:** external refs as the only cross-object linkage (F9) and single-app stores. Links cross kinds and apps; closing I must not change C's assessment.
- **Constraint:** whether cross-app edges participate in readiness or views is an app-policy question, not a core default.

**NB-5 Durable records: completion that stays included.** A closed issue documenting a postmortem, an accepted claim, and an active rule are all "finished" from a workflow view yet are exactly what an agent should recall.
- **Breaks if universal:** "closed ⇒ excluded from default listings" (F1: `bd list` hides closed unless `--all`; yoshiko-flow passes `--all` deliberately where it needs history). The default filter is a beads-app view, not a memory rule.

**NB-6 Ephemeral work without a workflow.** A scratch exploration (a pim analogue of a wisp, F8) holding hypotheses that are later either promoted into durable claims or discarded.
- **Breaks if universal:** ephemerality tied to molecules/epics or to a burn-with-digest lifecycle. Retention and promotion are separate from issue structure.

## 4. Plan-007 correction notes (excerpt)

Source: `docs/plans/plan-007-james-dixson-fe4b4c/evidence/execution-corrections.md`
(sha256 `33ea77a3574044abcae2d15bef63191ffa112d949edde8cdbca63a3ca7a6aaa3`).

- "Current state (`evidence/baseline/results.json` counts): 37 scenarios, 34 run twice, 3 not-run (S-F4-03, S-F10-04, S-F10-05)." (verbatim)
- R-36 first draft said "11 of 35 run scenarios" differ only in order; corrected to "10 of 34 (S-F5-03 differs in content)". (excerpt of the stale-figures table)
- Issue 2.2 run summary: "9 scenarios with unmatched checks; 8 diverging by recorded verdict". (excerpt)
- Portability repair: AppSpec links in non-beads-scenarios.md are permalinks to `d0b17f0`, "whose `apps/guidance.toml` and `apps/provenance.toml` blobs (`d3016a30`, `48fa9faf`) are identical to the execution base `9f97cd5`. Meaning is unchanged." (excerpt)

Also from requirements.md (verbatim): "Two checks were mis-specified and are documented rather
than changed: S-F5-01's empty-frontier check (revision R1) and S-F10-03's error-key check (R5)."
plan-008 follows the same discipline via `capture/oracle-amendments.md`.

## 5. Plan-006 measured-versus-model distinctions and the A1 erratum

Source: `docs/plans/plan-006-james-dixson-f3ddb6/design/decision-package.md`
(sha256 `9e84b476d83e1728d0ad2e9c0afd9892cf696fe290ebe04c30c704f0fd033bde`), shipped code then
at `e0d3abc`.

Labels (verbatim): "**measured** = a command run on real pim (shipped code at `e0d3abc`,
unchanged). **model** = an isolated reference model; never proof of production behaviour."

Erratum FH-1 (verbatim): "A1's remaining counterexamples come from the per-node hide writing
domain state **plus the absence of edge exclusion** (S-LC-015). Not only the former."
Erratum FH-2 (verbatim): "every "A3 2/1 V under issue v2" count holds **only under the
re-include reading of LC-17 (OD-14)**. The proposed OD-14 default equals A2's semantics. Under
A2, a spec-level "closed is default-hidden" intent must be expressed as an app domain view."

A1 is not views-only (verbatim, `docs/plans/plan-006-james-dixson-f3ddb6/probes/tests/lifecycle_models.rs:12-13`,
sha256 `969a4244a6af3d0a562fae02361306532e558b0512a143710bbeebb39297ace9`):
"A1 app-only domain state + declarative default views (hide = an app state transition into the
kind's declared hide state);". Decision package §4.2 D4 (verbatim): "A1-shared: 8–11 V caused by
the per-node hide writing domain state. A1-local: 4–5 V | A1-views-only was **not run** as its
own candidate (inferred)". §5 (verbatim): "**A1-views-only was not run** as a separate candidate
(R5.1-C3). Its evidence is inferred from the A1 traces under issue v2."

Measured current behaviour at `e0d3abc` (§4.1, verbatim rows relevant here):

| # | Behaviour | Evidence |
| :-- | :-- | :-- |
| M1 | No participation primitive exists. `Op` rejects `exclude`/`restore`/`untombstone`/`undelete`/`edge_update` | S-LC-041 |
| M2 | Core `closed` takes precedence over `props.status`. A direct `Set status=closed` leaves core open and fires no Close | S-LC-019, S-LC-020 |
| M3 | Tombstoning an **unfinished** blocker releases its dependents (dependency and children roles) | S-LC-003, S-LC-042 |
| M4 | A missing or tenant-foreign target is unsatisfied. Tenant views leak nothing | S-LC-004, S-LC-026, S-LC-027 |
| M5 | `edge rm` removes the edge from both live indexes. Only the journal keeps it; there is no history API | S-LC-014 |
| M6 | Guidance `recall` is already an app view over domain state | S-LC-012 |
| M7 | Accepted and retracted claims both satisfy readiness. Mixed-app readiness uses the source spec | S-LC-023, S-LC-025 |
| M8 | Node facade `query` filters **core** status. Shared `--status` filters effective status | S-LC-024 |
| M9 | Triggers fire on local apply only. Replay is total | S-LC-029, S-LC-044, S-CM-013 |

Modelled (§4.2 D1, verbatim): "A2 meets every S-LC scenario in all four swept AppSpec
configurations | By construction: the A2 model ignores `default_excluded`". D2: "LC-13 holds for
A2 and A3 | Definitional consequence of P-SAT (R5.1-C2)". plan-008 treats these as model
results, not measurements, and does not re-use them as candidate evidence.

Follow-up defects F1–F9 (§7, verbatim "Defect (measured)" column; used as **controls** only):

| ID | Defect (measured) | Reproducer |
| :-- | :-- | :-- |
| F1 | A same-ID `EdgeAdd` with a changed `to` leaves a stale `edges_in(old_to)` entry. Readiness still blocks the old target, and the fold is order-dependent | baseline `ei004` (S-EI-004) |
| F2 | Merged parent cycle: `cycles` lists 1 node per cycle, and a child can be reported ready depending on id order | baseline `lc045` (S-LC-045) |
| F3 | A merged `blocks` cycle is not reported in `cycles` | baseline `ei017` (S-EI-017) |
| F4 | SQLite open runs a pragma and DDL in a newer DB before refusing it (variants b and c) | compatibility `cm002_sqlite_version` |
| F5 | An unversioned DB is silently adopted as v1 | `cm002_sqlite_version` (d) |
| F6 | No fail-closed: a stale handle appends after poison; Git sync imports undecodable chunks | `cm003_sqlite_unknown_op`, `cm005_git_sync` |
| F7 | Unknown fields are dropped silently; decoded creates may not re-hash to their id | `cm003_sqlite_unknown_field`, `cm003_git_unknown` |
| F8 | An undecodable v1 snapshot is fatal, while a meta-mismatched one is skipped | `cm004_git_versions` (d) |
| F9 | A newer WAL meta passes a fast-forward pull but is refused on a diverged pull, after staging refs are written | `cm005_git_sync` |

## 6. pim source excerpts (baseline `a2c2679`)

Line numbers are of the pinned files; sha256 is of the whole file (see source manifest).

**`crates/pim-core/src/appspec.rs:561-570`** (sha256 `76de9469b7fe1cbe1c213462a844504b52a1161cd17a80056ca0ed8d98291a66`) — core closed wins over the app status prop:

```rust
    /// The effective status of `node` (see the module docs).
    pub fn effective_status(node: &Node) -> &str {
        if node.status == STATUS_CLOSED {
            return STATUS_CLOSED;
        }
        match node.props.get(STATUS_PROP) {
            Some(Value::String(s)) => s,
            _ => &node.status,
        }
    }
```

Same file, `:545-547` (`transition_allowed`): "Same-status moves are always allowed." —
`if from == to { return true; }`; and `:625-626` (`check_op`): `Op::Close { .. } =>
self.check_status_change(node, STATUS_CLOSED)`, `Op::Reopen =>
self.check_status_change(node, STATUS_OPEN)`.

**`crates/pim-core/src/appspec/commands.rs:246-262`** (sha256 `ca5165a6818aae0b2334ddb3fedd4cde97322078f1fdddbb5f073944771d8af6`) — the whole shipped declarative list-view vocabulary (no edge predicates, no disjunction/negation, one status):

```rust
/// List filter.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ListFilter {
    /// Only this kind.
    pub kind: Option<String>,
    /// Only this effective status.
    pub status: Option<String>,
    /// Labels that must all be present.
    pub labels: Vec<String>,
    /// Only open nodes.
    #[serde(default)]
    pub open: bool,
}
```

(serde `default`/`skip_serializing_if` attributes on the first three fields elided.)

**`crates/pim-app/src/node.rs:363-392`** (sha256 `b54e04a8dd3824f9ed511d7271fc1d2dbbf7f14ab08908cda02f19dbc961e4df`) — `select`: tombstoned always excluded; `status` matches the *effective* status; `open` filters **core** status; `stamp` filters the creation-time app stamp:

```rust
        .filter(|n| !n.tombstoned)
        .filter(|n| args.kind.as_ref().is_none_or(|k| &n.kind == k))
        .filter(|n| args.status.as_ref().is_none_or(|s| status_of(n) == s))
        .filter(|n| args.labels.iter().all(|l| n.labels.contains(l)))
        .filter(|n| { args.stamp.as_ref()
                .is_none_or(|a| n.props.get(STAMP_APP).and_then(Value::as_str) == Some(a)) })
        .filter(|n| !args.open || n.status != STATUS_CLOSED)
        .filter(|n| !args.closed || n.status == STATUS_CLOSED)
```

(re-wrapped; `status_of(n)` is `AppSpec::effective_status(n)`, `node.rs:221-223`.)

**`crates/pim-core/src/appspec/readiness.rs:141-182, 204-216`** (sha256 `7265dac6ede68d1ff368073795208937e91d9ea2ea478ceeddd417d51c659748`) — readiness = eligibility (actionable status, kind not excluded) AND not blocked; satisfaction is separate and has **no participation input**; tombstones satisfy:

```rust
        let ready = !blocked
            && spec.readiness.actionable_statuses.contains(&status)
            && !spec.readiness.exclude_kinds.contains(&node.kind);
...
    fn satisfied(&self, id: &NodeId) -> bool {
        let Some(node) = self.proj.get(id) else {
            return false;
        };
        node.tombstoned
            || self.spec.readiness.done_statuses.iter()
                .any(|s| s == AppSpec::effective_status(node))
            || (self.is_gate(node) && (self.gate_satisfied)(node))
    }
```

`Blocker` (`readiness.rs:55-67`) reports `node`, `edge_type`, `role`, optional `via` — an edge
*type*, not an edge id. Readiness iterates `proj.nodes().filter(|n| &n.ns == ns &&
!n.tombstoned)` with one `spec` (single-AppSpec evaluation).

**`crates/pim-core/src/store.rs:250-264` (`rebuild`) and `:266-327` (`apply`)** (sha256 `cd1e66ea6b33fa2cf34ec18aee490fff2e677991c60930bc32c087b23572b19d`):

```rust
    /// Clear the projection and re-fold every namespace from the journal.
    pub fn rebuild(&mut self) -> Result<()> {
        let mut fresh = Projection::new();
        ...
            for iota in self.journal.replay(&ns)? {
                max_lamport = max_lamport.max(iota.lamport);
                fresh.fold(&iota, &self.policy);
            }
        ...
    }
    /// Apply `muts` atomically in `ns`. ... validated against a scratch copy of the projection
    /// ... only when all pass are the iotas appended to the journal and folded into the live
    /// projection. On error nothing is written and the live projection and clock are untouched.
    pub fn apply(&mut self, ns: &Namespace, muts: Vec<Mutation>) -> Result<ApplyReport> {
        ...
        self.journal.append(ns, &iotas)?;
        for iota in &iotas { self.projection.fold(iota, &self.policy); }
        self.clock = clock;
        ...
        if watch {
            // Synchronous; writes made by triggers are queued, not recursed.
            self.dispatch_events(events);
        }
```

`set_appspec` (`store.rs:199-213`): replaces the attached spec and recomputes blocking edge types
in memory; it appends **no** journal entry and emits no event.

**`crates/pim-core/src/trigger.rs:17-19, 162-183`** (sha256 `e63e9e973cf4b95615140193c3a110bd5dcc0c7af93dfd9fe03451b2a22caddf`):
"Events are derived only from local `apply` calls. Iotas folded by [`Store::rebuild`] (cold
start, or after a git-backend fetch) emit nothing: replaying history must not re-run side
effects." Only two event kinds exist:

```rust
    if matches!(iota.op, Op::Close { .. }) && before.is_open() && !after.is_open() {
        out.push(ev(EventKind::Close));
    }
    if is_gate(after) && !is_resolved(before) && is_resolved(after) {
        out.push(ev(EventKind::GateResolved));
    }
```

**`crates/pim-git/src/sync.rs:94-99`** (sha256 `91b15b8fe87148ff795ce308e130741da5d4fac28aca46ad05c6047c7f9740a9`):
"Callers holding a [`pim_core::Store`] must [`pim_core::Store::rebuild`] afterwards to fold
pulled iotas." (sync itself dispatches nothing.)

**`crates/pim-core/src/model.rs:120-127`** (sha256 `c688f01800f484b87593d40fa34e7d1c4ce11d10a3a6c97734d53bbe9bc0215f`) and **`crates/pim-core/src/merge.rs:311-328`** (sha256 `819ad8bc291dbf0235db0f97c5b6a4f0f9fedff3144e21d91b4be31ec415cd7f`):

```rust
    /// Close the node (status becomes `"closed"`).
    Close { reason: Option<String> },
    /// Reopen a closed node (status becomes `"open"`).
    Reopen,
...
            Op::Close { reason } => {
                let (node, meta) = self.entry(iota);
                if wins(meta.status_stamp.as_ref(), &stamp) {
                    meta.status_stamp = Some(stamp);
                    node.status = STATUS_CLOSED.to_string();
                    node.closed_at = Some(iota.at);
                    node.close_reason = reason.clone();
                }
            }
            Op::Reopen => { /* same register: status = "open", closed_at/close_reason cleared */ }
```

The close register (`status_stamp`) is separate from the LWW `props.status` field register.

**`crates/pim-app/src/node.rs:275-289`** — app status writes translate to core ops:

```rust
/// Ops that move `node` to `status`: `closed` → Close; from closed, a
/// status prop update followed by Reopen; otherwise a status prop update.
pub fn status_ops(node: &Node, status: &str, reason: Option<String>) -> Vec<Op> {
    ...
    if status == STATUS_CLOSED { return vec![Op::Close { reason }]; }
    if node.status == STATUS_CLOSED { return vec![set(status), Op::Reopen]; }
    vec![set(status)]
}
```

Consequence (inferred from the excerpt, to be measured in 1.2): the issue app's `close` verb
writes only `Close`, leaving `props.status` at its previous value (e.g. `in_progress`) beneath a
core `closed`.

**`crates/pim-app/src/config.rs:354-360`** (sha256 `bc7a7d7c2e8e4aedc8f3b6e38039b8295d1ff1f2b4083ed23257d8546983ebfd`):

```rust
/// Stamp create props with the binding's `app` / `app_hash` (no-op in
/// generic mode).
pub fn stamp_props(props: &mut Props, resolved: &Resolved) {
    if let Some(b) = &resolved.binding {
        props.insert(STAMP_APP.into(), json!(b.app));
        props.insert(STAMP_APP_HASH.into(), json!(b.hash));
    }
}
```

**`crates/pim-app/src/appcmd.rs:282-286, 331-337`** (sha256 `7e3dfa35d46d902c0446d6dd974cb86a5506fa7d1b52522e16dcca2816a2d551`):
the bound command is re-checked mid-invocation (`"the namespace binding changed
mid-invocation"`), and `claim`'s `refuse_if.assignee_set_to_other` is a pre-apply read of the
current projection (`"{} is assigned to {who}, not {actor}"`), i.e. a local check, not a merge
rule.

## 7. Shipped AppSpecs (copied verbatim)

`capture/fixtures/appspecs/{issue,guidance,provenance}.toml` are byte-identical copies of
`apps/*.toml` at the baseline (hashes in the source manifest). Facts the oracles rely on:

- issue: kinds task/epic (`open,in_progress,blocked,deferred,closed`), gate (`open,closed`);
  blocking edge types `blocks` (dependency), `parent-child` (parent), `waits-for` (children);
  soft `discovered-from`, `related`; readiness actionable `open`, done `closed`, gate/exclude
  kind `gate`; `claim` sets `status=in_progress, assignee={actor}` with
  `refuse_if.assignee_set_to_other`.
- guidance: kinds rule/guidance (`active,superseded,retired`), edge types `supersedes`,
  `elaborates` (not blocking); `recall` = `[commands.list] filter = { status = "active", kind,
  labels = ["scope:{scope}"] }` — the shipped declarative view (plan-006 M6). No readiness.
- provenance: claim (`proposed,accepted,contested,retracted`), source/evidence (`open,closed`);
  `supports`/`refutes` blocking role `blocker` with required `confidence`; `derived-from`
  dependency; done `closed,accepted,retracted`; P8 acceptance guard **not expressible** in the
  shipped AppSpec.
