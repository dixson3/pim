---
type: Reference
okf_spec: OKF-PLAN
description: 'Issue 3.1 candidate event, merge, history, spec-binding and legacy-status contracts for #23, each clause tagged implemented (current-library), candidate-model or proposed, with cited result ids, missing current APIs and downstream interface obligations.'
---
# Candidate contracts: event, merge, history, spec binding, legacy status

Plan-008 Issue 3.1. Inputs: `evidence/merge-history.json` (this issue, result ids `R-H-*`) and
the earlier suites `evidence/{baseline,views-only,participation,classes}.json` (`R-B-*`,
`R-V-*`, `R-PD-*`, `R-C-*`). pim source pinned at `a2c2679` (production tree unchanged; HEAD:crates
tree `2793bf2e`). This document is a **design input for the ADR (Issue 3.2)**; nothing here is
accepted, implemented or scheduled.

## Tags (every clause carries exactly one)

| Tag | Meaning |
| :-- | :-- |
| **[implemented]** | Shipped pim behaviour measured through real crate APIs (layer `current-library`); cited result ids pass. Says nothing about a candidate. |
| **[candidate-model]** | Executed by a bounded model written in this bundle (layer `candidate-model`) on real scratch stores; cited ids pass. Not shipped support. |
| **[proposed]** | Written clause only. No executable pass exists or is claimed; cited ids, if any, show the gap it addresses. |

`R-H-*-S27-a` means the result for every candidate prefix (B, V, P, D, CD, CR) that ran it.
"unsupported" ids are cited only as evidence of a gap, never as support.

## Version dimensions (kept distinct in every contract)

| Dimension | What changes | Current carrier | Evidence |
| :-- | :-- | :-- | :-- |
| object revision | content of one record, identity unchanged (r2 text typo fix) | `Op::Set` on a content field | [implemented] `R-B-S36-a` |
| supersession | one record replaced by another | `supersedes` edge + status | [implemented] `R-B-S36-b` |
| assessment | a claim's standing (proposed/accepted/contested/retracted) | app status transition | [implemented] `R-B-S36-c`, `R-H-B-S35-a..d` |
| AppSpec version | the interpretation of app state | `props.app_hash` creation stamp + `_config` binding | [implemented] `R-B-S36-d`, `R-H-*-S32-b` |
| storage-format version | journal / WAL encoding | `SqliteJournal::schema_version`, git WAL `meta.json` version | [implemented] `R-B-S36-d` |

None of these is progress, participation or exclusion (`R-B-S36-d`).

## 1. Event contract

- **EV-1 [implemented]** Host effects exist only for `Close` and `GateResolve`; they are
  dispatched synchronously, post-commit, by the local `Store::apply` that committed them. Fold,
  rebuild, journal-union merge, git sync and replay dispatch none. `R-H-B-S56-a`, `R-H-B-S56-b`,
  `R-H-B-S56-c`, `R-H-B-S58-a`, `R-H-B-S58-b`, `R-H-B-S28-d`, `R-H-B-S19-b`, `R-H-B-S26-c`.
- **EV-2 [proposed]** Durable operation identity: every committed batch carries an operation id
  (e.g. replica + first stamp + count) and an optional intent key; a retry is a new operation
  that may reference the intent it retries; a duplicate is the same operation id. Gap:
  `R-H-*-S27-a-opid` (unsupported, library-limitation; also `R-B-S10-b`, `R-PD-P-S10-b`).
- **EV-3 [implemented]** Duplicate delivery is recognised by iota stamp identity
  `(lamport, replica)`: the SQLite journal key refuses a re-append (`conflict`) and git sync
  transfers nothing new; a raw `GitJournal::append` of present iotas is accepted and replayed
  twice, and the fold is idempotent. `R-H-B-S26-a`, `R-H-B-S26-b`, `R-H-B-S26-a-git`,
  `R-H-B-S26-b-git`, `R-H-B-S26-a-cp01`. The git asymmetry is an obligation for #27 (below).
- **EV-4 [candidate-model]** Candidate events (P register changes, D effective-participation
  changes, C-derived class-boundary crossings, C-register writes) and ordinary transitions are
  **read-time derivations** over the replay-ordered journal; each is identified by its causing
  iota stamp; duplicates, distinct same-intent retries, same-class moves and participation /
  view changes add no boundary event. `R-H-*-S26-c`, `R-H-*-S27-c`, `R-H-*-S28-d`,
  `R-H-{P,D,CD,CR}-S56-d`.
- **EV-5 [proposed]** Effect delivery is declared per event type as at-most-once (current) or
  at-least-once-with-durable-intent; the latter requires a journaled intent record and a named
  "undelivered intents" query discoverable after restart. **No candidate claims exactly-once.**
  Current measured guarantee: at-most-once in-process dispatch, failures only in memory
  (`R-H-B-S58-c` [implemented], `R-H-{P,D,CD,CR}-S58-c`); gap `R-H-{B,P,D,CD,CR}-S58-d` (unsupported).
- **EV-6 [proposed]** A class-boundary crossing does not by itself imply a host effect; an
  effect on a crossing exists only where an app contract declares it, and folds of derived
  events dispatch nothing (model evidence for the second half: `R-H-{CD,CR}-S56-d`, `R-C-D-S22-c`, `R-C-R-S22-c`).
- **EV-7 [candidate-model]** Event ordering is reported separately from convergence: arrival
  traces may differ by delivery order (declared), journal-derived traces are identical at all
  endpoints once converged, convergence is judged on projections only. `R-H-*-S28-d`,
  `R-H-*-S28-a`.
- **EV-8 [implemented]** Losing concurrent writes are retained in the journal with actor and
  replica; the journal-derived ordinary trace attributes a transition to the first stamp that
  caused it, which may be the merge loser. `R-H-*-S25-b`, `R-H-*-S28-b`.

## 2. Merge contract

- **MG-1 [implemented]** Merge = journal union by stamp + rebuild; properties merge per field
  LWW on `(lamport, replica)`, equal lamport -> greater replica id; all endpoints converge in
  both orders on SQLite and git. `R-H-B-S25-a`, `R-H-B-S25-a-git`, `R-H-B-S28-a`,
  `R-H-B-S28-a-git`.
- **MG-2 [implemented]** The core close register outranks `props.status` regardless of stamp
  order (concurrent close vs in_progress converges to closed). `R-H-B-S28-a`, `R-H-B-S28-c`.
- **MG-3 [implemented]** Local refusals (`refuse_if`, e.g. claim "assigned to other") run only
  before a local apply; merge never invokes them. `R-H-*-S25-d`.
- **MG-4 [candidate-model]** Participation registers, overrides and shared view definitions
  merge as ordinary journaled values independent of state: exclusion never changes status and
  closing never changes an explicit decision, in both orders and over git.
  `R-H-{V,P,D,CD,CR}-S29-a`, `-S29-a-git`, `-S29-b`, `-S29-c`. Two concurrent writes of the
  SAME decision (P register, D override) or the SAME shared view definition (V-rich `def`)
  converge by per-field LWW and silently override the loser, which survives only in history
  (`R-PD-P-S29-a-decision-conflict`, `R-PD-D-S29-a-decision-conflict`,
  `R-V-R-S29-a-vdef-conflict`; the V-rich case was added in Issue 3.3 for review RV-2).
- **MG-5 [candidate-model]** A stored class register converges identically but can be torn
  against status after a merge (merges run no guard); the torn pair is detected (INVALID) by
  the class query, not prevented. A derived class cannot tear. `R-H-CR-S28-a`, `R-H-CR-S30-a`,
  `R-H-CR-S30-b`; `R-H-CD-S30-a..c`. The S-28 tear (two locally consistent coupled
  transitions) is conditional on MG-2: status converges by core-close precedence while the
  register converges by LWW. If status were app state only (LS-3 / AD-6), each status+register
  batch would pick the same LWW winner and that pair would probably not tear (not measured).
  The register-vs-state tear (`R-H-CR-S30-b`) does not depend on MG-2.
- **MG-6 [candidate-model]** Edge removal and edge exclusion: removal wins (edge gone in both
  orders), the exclusion record stays in history, and only the named removal releases the
  dependent - exclusion alone never does. `R-H-{V,P,D,CD,CR}-S31-a..c`, `-S31-a-git`.
- **MG-7 [proposed]** Edge-level decisions are keyed by edge id with a lifecycle bound to the
  edge (an edge-level Set op), so they cannot dangle. Gap: the P/D/C edge decision hosted on the
  from-node survives EdgeRemove as an orphan property (`R-H-{P,D,CD,CR}-S31-a` detail
  `orphan_decision_left_in_state: true`; V-rich leaves none).
- **MG-8 [proposed]** Retry semantics under merge are declared: a locally idempotent retry must
  not outrank a concurrent intent merely by fresher stamps unless the app declares
  "last retry wins". Needs EV-2. Finding: `R-H-*-S25-a-retry` (the retry flips the converged
  winner bob -> alice, identically in both orders).
- **MG-9 [proposed]** Coupled decisions spanning namespaces (an edge decision hosted in another
  namespace, a gate resolution plus a register write) need an atomic multi-namespace batch or
  are declared non-atomic. Gap: `Store::apply` is single-namespace (`R-PD-P-S12-b-atomic`),
  `gate.resolve` cannot be coupled (`R-C-R-S52-d`).

## 3. History contract

- **HC-1 [candidate-model]** Historical cutoffs are **causal**: an "as of" answer is defined by
  the exact set of stamps a replica had applied (observed prefix), never by wall clock and not
  by a bare lamport bound. A replica-local lamport prefix changes its answer after merging a
  concurrent equal-lamport write (accepted -> contested); the observed prefix does not.
  `R-H-*-S35-e-merge`.
- **HC-2 [implemented]** (probe technique, not an API) Original assertions, corrections,
  retractions, evidence edges with confidence and attribution (actor, stamp) are retained in the
  journal and reconstructible by prefix fold. `R-H-B-S35-a..d`, `R-H-B-S37-a`, `R-H-B-S37-b`.
- **HC-3 [candidate-model]** Every historical answer names the AppSpec interpretation it used,
  read from the binding in force at the cutoff (SB-PIN), with the cutoff kind stated.
  `R-H-{V,P,D,CD,CR}-S35-e`; baseline gap `R-H-B-S35-e`.
- **HC-4 [candidate-model]** H-RET: a retraction is an EdgeRemove plus a reason record in one
  atomic batch on the from-node, attributed to its actor; as-of before the retraction still
  shows the edge, current assessment inputs exclude it. Retraction is never expressed as
  exclusion. `R-H-{V,P,D,CD,CR}-S37-a..c`; baseline gap `R-H-B-S37-c` (EdgeRemove has no reason).
- **HC-5 [proposed]** A history API `as_of(frontier, interpretation)` returns state, the
  interpretation name and the frontier; current-library has none (`R-H-B-S35-e`).
- **HC-6 [proposed]** The version dimensions table above is normative: object revision,
  supersession, assessment, AppSpec version and storage-format version are reported as separate
  fields and none is mapped to progress, participation or exclusion.

## 4. Spec-binding contract

- **SB-1 [implemented]** `app bind` is journaled in `_config` with actor and order (new binding
  create; old binding `Set active=false` + `Close 'rebound'`); creation stamps (`app_hash`) are
  never rewritten by a rebind and a rebind writes nothing into the bound namespace;
  `Store::set_appspec` is not journaled. `R-H-*-S32-a`, `R-H-*-S32-b`, `R-H-*-S33-c`, `R-B-S32-a`.
- **SB-2 [candidate-model]** SB-PIN: the spec in force at journal position k is the active
  binding of the `_config` prefix up to k. Historical and derived-event queries use the pinned
  spec per position; a current-spec re-interpretation is a separate, named answer. Re-deriving
  under the current spec invents a crossing that never happened under the pinned spec.
  `R-H-CD-S32-c-pinned-trace`, `R-H-{V,CD}-S32-d`, `R-H-{V,P,D,CD,CR}-S20-a`.
- **SB-3 [candidate-model]** Concurrent rebinds: the ambiguity (two active bindings) is
  reported; until repaired the winner is the greatest binding-create stamp, so replicas agree
  without wall clock. `R-H-{V,P,D,CD,CR}-S32-a-concurrent`. Current-library resolves by
  wall-clock `created_at` (ADR 0012): `R-H-B-S32-a-concurrent` (unsupported).
- **SB-4 [candidate-model]** Mapping-induced reclassification is a re-derivation, not a
  transition: no node write, no transition event (C-derived, V-rich class column). A stored
  register needs migration writes and is stale until then. `R-H-{CD,V}-S32-c`;
  `R-H-CR-S32-c` (unsupported, by-design), `R-C-R-S32-c`.
- **SB-5 [proposed]** A rebind is effect-free or declares its event explicitly. Gap: every
  rebind dispatches a `Close` effect through the `_config` binding retirement (`R-H-*-S32-e`,
  unsupported, library-limitation).
- **SB-6 [candidate-model]** A status removed by the new spec is reported with an explicit
  "not declared by current spec" diagnostic, is never rewritten or re-mapped, and stays
  unsatisfied for readiness. `R-H-{V,D,CD,CR}-S33-a`, `R-H-{V,P,D,CD,CR}-S33-b`, `R-H-*-S33-c`;
  baseline gap `R-H-B-S33-a/b`.
- **SB-7 [candidate-model]** Cross-app interpretation: readiness of a cross-app blocker uses
  the source spec (measured library behaviour, `R-H-*-S20-b`) and names that interpretation with
  both endpoints' pinned specs; a class interpretation (CS-1) is a separately named overlay.
  `R-H-{V,P,D,CD,CR}-S20-a`, `R-H-{CD,CR}-S20-c`; baseline gap `R-H-B-S20-a`.

## 5. Legacy-status contract (removal of core open/closed workflow authority)

- **LS-1 [implemented]** Current interpretation: effective status = core close register over
  `props.status`; a legacy Close never hides, deletes or excludes a record and its reason is
  retained. `R-H-*-S38-d`, `R-H-B-S38-a`, `R-H-*-S38-b`.
- **LS-2 [candidate-model]** LEGACY-CLOSE-1 (read side): a legacy core `Close`/`Reopen` is read
  for completion only ("closed (legacy core register)"); a core/props disagreement is reported
  as a legacy divergence, including a historical one (le as of its close verb); it never
  derives participation, visibility or exclusion. `R-H-{V,CD}-S38-c`, `R-H-*-S38-a`,
  `R-H-{V,P,D,CD,CR}-S39-d`. Gap: `R-H-B-S38-c`, `R-H-B-S39-d`.
- **LS-3 [candidate-model]** LS-W (write side): app verbs express completion, reopen and close
  reason as app state only - `close` = one batch `Set status=closed` + `Set close_reason`,
  `reopen` = the declared transition `closed -> open` - and write no core `Close`; readiness,
  default views and classes are then computable without the core register.
  `R-H-{V,P,D,CD,CR}-S39-a`, `R-H-{V,P,D,CD,CR}-S39-b`. Gap it closes: the shipped issue
  `close` verb writes only the core Close and leaves `props.status=open` (`R-H-B-S39-a`).
- **LS-4 [implemented]** Guidance and provenance never use a core Close for completion.
  `R-H-*-S39-c`.
- **LS-5 [candidate-model]** Legacy fixtures are preserved: interpretation is read-time only;
  disposable fixtures are regenerated per run and their bytes/journal hash are unchanged by
  every candidate's interpretation; plan-006 binary fixtures are verified against their pins
  and never opened or copied. `R-H-*-S38-e`, `R-H-B-S38-e-plan006`.
- **LS-6 [proposed]** Close is never mapped to exclusion, implicitly or by default, in any
  candidate or app mapping (enforced as an oracle by NC-12-1 / `R-H-*-S38-a`).
- **LS-7 [proposed]** Migration posture: no active-store migration and no universal
  legacy-fixture upgrade chain; legacy Close/Reopen stays readable under LS-2 indefinitely; new
  writes follow LS-3; a store mixing both reports divergences rather than resolving them.

## 6. Interface obligations to separate issues (obligations only, not designs)

- **#24 deletion** - tombstone, exclusion and retraction stay distinct operations; the contract
  must state the effect of deleting an unfinished blocker on dependents (`R-B-S05-a` calibration)
  and that opaque refs to a deleted target are retained verbatim (`R-H-*-S19-c`).
- **#25 walk ownership** - a walk through a cross-app edge names the governing interpretation
  (SB-7); opaque refs are never traversed or resolved by fold/rebuild (`R-H-*-S19-a/b`).
- **#8 gates** - GateResolved stays under EV-1/EV-5; a gate resolution plus a coupled write
  needs MG-9 or a declared non-atomic sequence (`R-C-R-S52-d`).
- **#26 retention/purge** - must keep what HC-1..HC-4 rely on (assertions, retractions and
  reasons, attribution, the stamps an observed-prefix cutoff references) or declare which as-of
  answers a purge invalidates.
- **#27 format engineering** - storage-format version stays a separate dimension; EV-2
  (operation id), MG-7 (edge-level op) and HC-4 (retraction reason) imply format additions; the
  git journal's acceptance of duplicate raw appends (EV-3) must be resolved or declared.
- **#28 edge implementation** - edge-level Set / decision lifecycle bound to edge existence
  (MG-7) and an EdgeRemove reason (HC-4).

Finalized apps, the conformance suite and the emulator remain #29/#30 work.

## 7. Missing current APIs (explicit)

| # | Missing in shipped pim (a2c2679) | Evidence | Kind |
| :-- | :-- | :-- | :-- |
| A1 | Operation / batch / intent identity on iotas | `R-H-*-S27-a-opid`, `R-B-S10-b` | library-limitation |
| A2 | History / as-of query API (any cutoff) and a causal frontier type | `R-H-B-S35-e`, `R-H-*-S35-e-merge` | library-limitation |
| A3 | Spec-binding identity per journal position; logical (non-wall-clock) winner for concurrent binds | `R-H-B-S32-a-concurrent` | library-limitation |
| A4 | Effect-free rebind | `R-H-*-S32-e` | library-limitation |
| A5 | Generic transition / class-boundary event types (only Close, GateResolved) | `R-H-B-S56-d`, `R-B-S21-a`, `R-B-S22-a` | library-limitation |
| A6 | Durable effect intent and an undelivered-intent query | `R-H-{B,P,D,CD,CR}-S58-d` | library-limitation |
| A7 | EdgeRemove reason | `R-H-B-S37-c` | library-limitation |
| A8 | Edge-level Set op (edge decisions keyed by edge) | `R-H-{P,D,CD,CR}-S31-a` detail | library-limitation |
| A9 | Multi-namespace atomic batch | `R-PD-P-S12-b-atomic` | library-limitation |
| A10 | Undeclared-status diagnostic after rebind | `R-H-B-S33-a`, `R-H-B-S33-b` | library-limitation |
| A11 | Readiness interpretation report | `R-H-B-S20-a`, `R-H-B-S20-d` | library-limitation |
| A12 | Cross-namespace query; any app declaring `cites-work` | `R-H-*-S18-d` | library-limitation (baseline) / unmet-adoption-requirement (models) |
| A13 | Participation / view-definition / class register primitives | `R-H-B-S29-*`, `R-H-B-S30-*`, `R-H-B-S31-*` | library-limitation |
| A14 | App-status close/reopen in the shipped issue verbs (close writes only the core Close) | `R-H-B-S39-a`, `R-H-B-S39-b` | library-limitation |
| A15 | Duplicate refusal in `GitJournal::append` (dedup only at sync) | `R-H-B-S26-a-git` | library behaviour (not a defect claim; fold idempotent) |

## 8. Non-exhaustiveness

Two replicas forked from one prefix; each conflict pair in both orders plus the listed
duplicate / retry deliveries; one git fork per order; no >2-replica interleavings, partial
batches, crashes between batches, clock skew beyond Lamport ordering or long partitions;
cutoff stability shown for one equal-lamport concurrent pair. See
`probes/tests/merge_history/README.md` and `capture/scenarios.json`
`conflict_pairs_non_exhaustiveness`.

## Clause accounting

| Section | implemented | candidate-model | proposed |
| :-- | --: | --: | --: |
| Event (EV-1..EV-8) | 3 | 2 | 3 |
| Merge (MG-1..MG-9) | 3 | 3 | 3 |
| History (HC-1..HC-6) | 1 | 3 | 2 |
| Spec binding (SB-1..SB-7) | 1 | 5 | 1 |
| Legacy status (LS-1..LS-7) | 2 | 3 | 2 |
| **Total (37)** | **10** | **16** | **11** |

Interface obligations (6) and the version-dimension table are not counted as clauses; the
table rows cite [implemented] measurements, HC-6 makes them normative [proposed].
