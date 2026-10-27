---
type: ADR
okf_spec: OKF-PLAN
description: 'Historical proposed lifecycle ADR and evidence; current scoped operator acceptance is in operator-decisions.md, including required P-style shared curation alongside views.'
status: proposed
---
# ADR (proposed): participation, views-only selection and optional progress classes (#23)

> **Operator decision recorded, 2026-10-27:** [Accepted decisions](operator-decisions.md) are now the current authority for RQ-1 and AD-1–AD-8. Shared, state-independent per-object curation is required; AD-3's conditional P-style app-opt-in direction is activated. Views-only is not the complete accepted requirement set. No implementation is authorized. The `proposed` metadata, status and recommendations below describe the original investigation artifact, preserved as historical evidence—not the current acceptance state. Read the accepted record before carrying any open-question or “no shared register now” conclusion forward.

**Historical status at delivery:**

**Status: proposed** - not accepted until operator acceptance; plan completion does not accept it;
no production implementation authorized. Plan-008 Issue 3.2; inputs pinned at pim `a2c2679`
(production tree unchanged, `HEAD:crates` = `2793bf2e`). Companion documents:
[decision package](decision-package.md), comparison (`evidence/comparison.json`),
contracts (`capture/contracts.md`).

## 1. Context

Issue #23 (follow-up to umbrella #7 and plan-006) asks for a design investigation comparing four
lifecycle alternatives before any participation model is accepted
(issue snapshot (`references/upstream-23.md`), scope (`scope-answers.md`)). Plan-006 never
exercised a genuine views-only candidate: its A1 "hide" wrote domain state
(input evidence §5 (`references/input-evidence.md`)). Plan-007 supplied the adoption inputs:
36 consumer requirements, the #23 handoff questions and six non-beads counterexamples NB-1..NB-6
(input evidence §1-§3 (`references/input-evidence.md`)). The operator favours Included/Excluded
but required a fair comparison first (operator direction (`references/operator-direction.md`)).

Shipped pim (current-library) has declarative node list filters, an AppSpec-declared guidance
recall view, atomic single-namespace `Store::apply`, journal-union merge and replay, readiness that
separates eligibility from satisfaction, and a **core close register that outranks the app's
`props.status`** [measured: R-B-S38-d]. It has no participation, no progress class, no edge view,
no history API and no class events (isolation record (`evidence/isolation.md`),
contracts §7 (`capture/contracts.md`)).

Throughout, five concerns stay separate: **visibility** (what a view lists), **participation**
(a shared per-object Included/Excluded decision), **progress/completion** (app workflow state),
**existence** (tombstone) and **retention** (ephemerality/purge).

## 2. Decision questions

- **DQ-1** Can app state plus declarative views (no stored participation) meet the frozen
  outcomes, including the three independent beads default filters?
- **DQ-2** Is a shared reversible Included/Excluded register for nodes and edges (P) needed, and
  at what cost?
- **DQ-3** Should participation be derived from AppSpec mappings with overrides (D)?
- **DQ-4** Are progress classes useful, universal, derived or stored, and is Active a
  participation value or a progress value?
- **DQ-5** What event, merge, history and spec-binding contracts does each need?
- **DQ-6** How is core open/closed removed as workflow authority without mapping Close to
  exclusion?
- **DQ-7** What would change the answer?

## 3. Evidence rules and citation convention

Three evidence layers are never conflated: `current-library` (shipped pim through real crate
APIs: candidates `baseline`, `V-shipped`), `candidate-model` (a bounded model written in this
bundle and executed against real scratch stores: `V-rich`, `P`, `D`, `C-derived`, `C-register`)
and `proposed-contract` (a written clause; never a pass). A green candidate-model result says
nothing about shipped pim. Oracles were frozen by Issue 1.1 before any candidate was written; no
amendment has been recorded (oracle amendments (`capture/oracle-amendments.md`)).

Machine-checkable citations, enforced by `probes/validate_package.py --section report`:

| Tag | Must refer to |
| :-- | :-- |
| `[measured: id]` | a current-library result with verdict pass (shipped behaviour) |
| `[model: id]` | a candidate-model result with verdict pass (bundle model, not shipped) |
| `[gap: id]` | a result with verdict unsupported / not-run / conflict / fail |
| `[control: id]` | an F-00 known-defect control (never evidence for or against a candidate) |
| `[supplemental: id]` | a supplemental result (setup not granted by its frozen scenario; never support for a frozen outcome) |
| `[implemented: X]` / `[candidate-model: X]` / `[proposed: X]` | a contract clause carrying that tag |
| `[contract: X]` | any defined clause |

Clauses are defined in contracts (`capture/contracts.md`) (EV, MG, HC, SB, LS) and in §8 below
(AD). Result ids never appear untagged. Example: the shipped recall view keeps a superseded rule
recallable [measured: R-B-S02-a]; the V-rich model expresses the beads default work view
[model: R-V-R-S42-a] which the shipped filters cannot [gap: R-V-S-S42-a]; a known-defect control
reproduces but is not candidate evidence [control: R-B-S91-a].

## 4. Considered options

**V - app state plus declarative views, no stored participation.** Evaluated twice and kept
apart. *V-shipped* is exactly the shipped surface (list filters, guidance recall, readiness
builtins). *V-rich* adds explicitly **proposed** predicates over the same authoritative state:
negation, edge and endpoint predicates, undeclared-kind/status, mixed-app scope, history cutoff,
a shared view definition stored as an explicit configuration node, and agent-local narrowing that
is never journaled (views_only README (`probes/tests/views_only/README.md`)). Evaluating or
switching a view never writes a lifecycle or per-object field [measured: R-V-S-S41-c]
[model: R-V-R-S41-c]. V hides a specific unfinished record only through authoritative domain
state that a declared view hides for domain reasons (the deferral S-04's representation_freedom
grants) or through agent-local `id_in` narrowing; it has no hide-only write. V-rich therefore does
**not** express per-object exclusion of an otherwise-visible open record, which frozen S-12 asks
for on unmodified FX-ISSUE-A: S-12.a/b are unsupported by design and S-12.c is not-run because
its precondition cannot be performed [gap: R-V-R-S12-a, R-V-R-S12-b, R-V-R-S12-c]. A shared view
naming t2's id would be participation in disguise (AD-2) and agent-local narrowing is not
exclusion from default participation. The earlier run that first deferred t2 (a domain write
S-12 does not grant) is kept only as supplemental evidence that the coupled edge view itself
writes nothing [supplemental: R-V-R-S12-b-supp-deferred] (parent review
(`evidence/parent-review.md`) PR-1, superseding the RV-1 reading;
[decision package cost table](decision-package.md#representational-cost)). For the same reason
V-rich does not express the exclusion half of frozen S-53 ("exclude t7", scoped to candidates
with exclusion): S-53.b and the three-way S-53.d are unsupported by design
[gap: R-V-R-S53-b, R-V-R-S53-d], and the agent-local narrowing run that was first counted as V's
exclusion is supplemental only [supplemental: R-V-R-S53-b-supp-local-narrowing] (focused
confirmation finding PF-1, same parent review record).
V-shipped's 64 library-limitation cells are limitations of the shipped API surface, **not**
failures of views-only semantics; V-rich answers almost every one of them from the same state.

**P - independent reversible Included/Excluded registers** for nodes and edges, opt-in
coupling, local narrowing (participation README (`probes/tests/participation/README.md`)).

**D - participation derived from AppSpec mappings** with explicit override precedence and
`unmapped` / `unbound` diagnostics (same README).

**C - optional progress classes**, cross-cutting V/P/D: *C-derived* (a pure function of
authoritative state through a table declared with the spec) versus *C-register* (an independently
mutable stored class) (classes README (`probes/tests/classes/README.md`)).

## 5. Evidence summary

Cell accounting (19 families x 7 candidates, 1,999 results of which 5 are supplemental and
uncounted, every unsupported/not-run cell explained) is in the [decision package](decision-package.md#matrix-summary) and
comparison (`evidence/comparison.json`). Raw pass counts are not comparable across candidates
(variant counts differ); the discriminating evidence is below.

### 5.1 Shared ground: every candidate keeps the five concerns apart

- Completion does not hide: the shipped recall view keeps closed/superseded records
  [measured: R-B-S02-a]; V-rich lists the closed postmortem in the record view while the work
  view omits it [model: R-V-R-S01-a, R-V-R-S01-b].
- Absence from a view never satisfies a prerequisite. Shipped readiness blocks t4 on the
  unfinished t2 [measured: R-B-S04-b]; it still blocks when t2 is hidden by a V view, an explicit
  P register or a D override, and the blocker is reported with node, edge id and reason
  [model: R-V-R-S04-b, R-PD-P-S04-b, R-PD-D-S04-b]. D's *derived* gate exclusion still blocks t8
  [model: R-PD-D-S52-a]; hidden evidence still holds a pending claim
  [model: R-V-R-S06-a, R-PD-P-S06-a].
- Existence is distinct: a tombstone releases dependents, which is why tombstoning is never an
  admissible exclusion substitute [measured: R-B-S05-a].
- Selection is read-only: journal and projection are hash-identical after every shipped query
  [measured: R-B-S40-a, R-V-S-S40-a] and every V-rich evaluation in both orders
  [model: R-V-R-S40-a].
- Close is never mapped to exclusion by any candidate, including on legacy fixtures
  [measured: R-H-B-S38-a] [model: R-H-V-S38-a, R-H-P-S38-a, R-PD-D-S38-a].

### 5.2 DQ-1: views over app state meet the frozen outcomes except per-object exclusion and override

- The three independent beads default filters (closed, gates, ephemeral) are three negated
  clauses of one declared view, each independently switchable
  [model: R-V-R-S42-a, R-V-R-S42-b, R-V-R-S42-c, R-V-R-S42-d, R-V-R-S42-e] with no journal entry
  for any filter choice [model: R-V-R-S42-f] (that result's clause count is by construction);
  shipped filters cannot negate [gap: R-V-S-S42-a].
- Edge selection is independent of node selection, hiding a blocking edge does not disable the
  dependency, and ontology cycles are data [model: R-V-R-S07-a, R-V-R-S08-b, R-V-R-S09-c].
- Eligibility versus satisfaction is explained with real edge ids and reasons
  [model: R-V-R-S44-b]; unmapped kinds get an explicit diagnostic [model: R-V-R-S16-d].
- Switching the shared default is one configuration write, not a workflow transition
  [model: R-V-R-S24-a, R-V-R-S34-b]; agent-local narrowing never enters a shared record
  [model: R-V-R-S13-d, R-V-R-S13-e]; ephemeral promotion is a retention change, not participation
  [model: R-V-R-S43-a].
- **The real limit of V:** it offers no shared per-object override and no per-object exclusion
  of an otherwise-visible open record, by design [gap: R-V-R-S13-a, R-V-R-S12-a, R-V-R-S12-b];
  S-12.c, readiness under that exclusion, is therefore not-run for V-rich [gap: R-V-R-S12-c].
  The same holds for the exclusion half of S-53 [gap: R-V-R-S53-b, R-V-R-S53-d]. Hiding one
  specific record for everyone needs a domain change; an agent-local `id_in` narrowing hides it
  for one agent only and is not exclusion from default participation. In the frozen traceability the override assertions (S-13, S-14) trace to #23 question
  groups Q-05/Q-06/Q-12, not to a plan-007 consumer requirement; R-04's closed-hidden default,
  which S-14 also cites, is met without overrides [model: R-V-R-S42-a]. S-12 traces to Q-05/Q-12
  and to the consumer requirement R-12 (typed dependency edges; only blocking types gate
  readiness). R-12's content is that exclusion never satisfies a blocker. V-rich meets it where a
  hiding mechanism is granted or no exclusion is needed
  [model: R-V-R-S04-b, R-V-R-S07-a, R-V-R-S08-b, R-V-R-S09-c], but not inside S-12 itself. The
  per-object exclusion that S-12.a/b require is the Q-05/Q-12 Included/Excluded question itself,
  not R-12. S-53 traces to R-07 and R-15; their content (close with a reason stays a listed
  completed record; R-15's bd "tombstone" is close-with-reason, i.e. S-53.a) is met by V-rich
  [model: R-V-R-S53-a]; pim existence removal by `Op::Tombstone` (S-53.c) is a distinct concern,
  also met [model: R-V-R-S53-c]; S-53.b/d's excluded-but-open member traces to Q-08/Q-17.
- V has no event stream (events are the library's or C's) and no satisfaction engine of its own;
  those cells are classified not-a-capability / by-design, not semantic failures.

### 5.3 DQ-2: P is semantically sound but carries decision-level costs

P meets every participation oracle: hide for everyone is one register write
[model: R-PD-P-S13-a], re-inclusion never reopens or undeletes [model: R-PD-P-S15-b], an
excluded prerequisite still blocks [model: R-PD-P-S04-b], and decisions dispatch no effects on
write/fold/rebuild/sync [model: R-PD-P-S56-a]. The measured costs are specific:

- an edge decision has no edge-level home and survives `EdgeRemove` as an orphan property
  [model: R-H-P-S31-a] (proposed fix [proposed: MG-7]);
- concurrent explicit decisions converge by per-field LWW and silently override the loser
  [model: R-PD-P-S29-a-decision-conflict]. This hazard is **not P-specific**: two concurrent
  redefinitions of one V-rich shared view definition (AD-2) converge the same way, with the
  losing definition visible only in history [model: R-V-R-S29-a-vdef-conflict] (added for
  review RV-2). P exposes it per object, V per shared view;
- a coupled node+edge exclusion spanning namespaces is refused because the only atomic unit is
  single-namespace [model: R-PD-P-S12-b-atomic] ([proposed: MG-9]). This is partly a cost of
  the model's representation: with no edge-level Set, the edge decision is hosted on the
  from-node ([proposed: MG-7]) (review RV-8);
- P cannot distinguish an unmapped kind from a mapped one [model: R-PD-P-S16-d];
- the separate *operational-edge* policy releases an unfinished prerequisite in the model only
  [model: R-PD-P-S08-b-op-edge] - it changes readiness semantics and is not recommended;
- four new schema elements and 1-3 journal writes per curation intent (decision package §3).

### 5.4 DQ-3: D adds a mapping layer that restates view policy as participation

D's derived defaults, `unmapped` diagnostics and zero-write rebind (explicit overrides persist)
are measured in the model [model: R-PD-D-S16-d, R-PD-D-S34-b, R-PD-D-S34-a], but V-rich achieves
the same diagnostics, default switching and rebind reclassification without a participation
concept [model: R-V-R-S16-d, R-V-R-S34-b, R-V-R-S32-c]. D inherits P's
override hazards [model: R-PD-D-S29-a-decision-conflict, R-H-D-S31-a], needs a complete mapping
per app. This D model also derives from the library effective status and so reads the core
close register [gap: R-PD-D-S39-b]. That is an implementation choice of the model, not a property
of D: V-rich was given an app-status-only reading, and under the LS-3 write contract D works with
zero core Close ops [model: R-H-D-S39-b]. It is not counted against D (review RV-3). Scope also
forbids treating a view predicate as a shared participation contract.

### 5.5 DQ-4: progress classes are not universal; Active is progress, not participation

- **Counterexamples on the frozen fixtures show universality does not fit.** The rejection is
  a semantic argument (NB-1/NB-2/NB-3: superseded is not completed, re-assessment re-crosses),
  illustrated on the fixtures, not a discriminating measurement (review RV-5). The census
  reproduces the frozen class table CM-1 by construction: on the frozen mixed fixture six
  records (guidance gd1/r1/r2/r3, unbound concepts dog/canine) have no class under CM-1
  [model: R-C-D-S49-b-universal-census]. The forced variant applies a probe-authored table
  (CM-U). A universal taxonomy with a "not-applicable" member reduces to optional classes. Forcing one makes superseded r1 `done` though nothing
  completed and leaves active rules `in-progress` forever [model: R-C-D-S49-b-forced]; the
  register's guard accepts a forced `done` on guidance and on an ontology concept because no table
  exists to check it [model: R-C-R-S49-b-forced, R-C-R-S17-b-forced].
- Claim re-assessment re-crosses done -> in-progress as an ordinary path [model: R-C-D-S50-a];
  `retracted` maps to `done` though nothing was completed [model: R-C-D-S35-c]; a to-do class is
  not eligibility [model: R-C-D-S44-c-class-as-eligibility].
- **Included/Active/Excluded is not one axis.** On V, P and D bases, a hidden in-progress record
  needs Excluded *and* Active, and hidden to-do/done records lose their class
  [model: R-C-D-S48-f, R-C-D-S48-f-base-P, R-C-D-S48-f-base-D]; a single I/A/E register accepts
  both torn writes and then answers "active" with a closed record
  [model: R-C-R-S48-f-single-axis-register].
- **Derived beats stored.** A derived class cannot contradict status [model: R-C-D-S30-c]. The
  register tears on register-vs-state conflicts [model: R-C-R-S30-b], drifts when shipped verbs
  bypass it [gap: R-C-R-S22-b-drift], needs migration writes on rebind
  [model: R-C-R-S32-c-migration] and is checkable only by restating the derived table; the
  rejection rests on these. It also tears under concurrent locally-consistent transitions
  [model: R-C-R-S28-a-torn], but only because status converges by core-close precedence
  ([implemented: MG-2]) while the register converges by LWW. With status as app state only
  (LS-3/AD-6) that pair would probably not tear (review RV-4).
- Apps without a table get first-class no-class answers and no class events
  [model: R-C-D-S17-b, R-C-D-S23-b]. Derived boundary traces are interpretation-dependent and
  must be pinned per journal position [model: R-C-D-S32-c, R-H-CD-S32-c-pinned-trace].

### 5.6 DQ-5: merge, history and events

Convergence holds in both arrival orders on SQLite and git [measured: R-H-B-S25-a, R-H-B-S25-a-git] while
arrival traces may differ [measured: R-H-B-S28-d]. A locally idempotent re-claim is not
merge-neutral [measured: R-H-B-S25-a-retry]; duplicates are recognised by stamp identity
[measured: R-H-B-S26-a, R-H-B-S26-a-git] but no operation identity exists
[gap: R-H-B-S27-a-opid]. A replica-local lamport prefix is not a stable cutoff; the observed
prefix is [model: R-H-V-S35-e-merge]; shipped pim has no history API [gap: R-H-B-S35-e].
Concurrent rebinds resolve by wall clock in the library [gap: R-H-B-S32-a-concurrent] and by
stamp under SB-PIN [model: R-H-V-S32-a-concurrent]; every rebind dispatches a Close effect
[gap: R-H-B-S32-e]. Replay/rebuild/sync dispatch no effects [measured: R-H-B-S56-a]; delivery is
at-most-once in process [measured: R-H-B-S58-a, R-H-B-S58-b, R-H-B-S58-c] (its
`claims_exactly_once` field is by construction; the counts are measured) with no durable
intent [gap: R-H-B-S58-d].
Contracts are summarised in §10.

### 5.7 Worked examples

- **Issue (beads app).** t4 depends on t2 (edge d1). A planner hides t2 from the default work
  view. Under V the view omits t2 and readiness still reports t4 blocked by t2 via d1
  [model: R-V-R-S04-b]; under P the same with one register write [model: R-PD-P-S04-b]. Completing
  t1 with a reason is app state only under the proposed write contract, after which readiness
  releases its dependents with no core Close [model: R-H-V-S39-a, R-H-V-S39-b]; today's close verb
  writes only the core Close [gap: R-B-S39-a].
- **Guidance (NB-1).** r1 is superseded by r2 and was never "completed"; recall keeps both
  addressable [measured: R-B-S02-a]. No progress class fits r1/r2/gd1 without forcing
  [model: R-C-D-S49-b-forced]; guidance transitions emit no class events and no errors
  [model: R-C-D-S23-b].
- **Provenance (NB-2).** Claim c1 is accepted, contested and re-accepted; as-of answers at an
  observed-prefix cutoff are stable across a concurrent equal-lamport merge
  [model: R-H-V-S35-e-merge]; a retraction is an edge removal plus a reason record, never
  exclusion: the pre-retraction as-of still shows the evidence edge, the retracted edge leaves
  the current assessment inputs and its reason and actor stay retrievable
  [model: R-H-V-S37-a, R-H-V-S37-b, R-H-V-S37-c]; the shipped EdgeRemove has no reason field
  [gap: R-H-B-S37-c].

## 6. Decision (qualified recommendation)

Following from the evidence above - not from the stated Included/Excluded preference:

1. **Visibility: V.** Default visibility, recall and work listings should be declarative node
   and edge views over authoritative app state [proposed: AD-1], with shared view definitions as
   explicit journaled configuration and agent-local narrowing never journaled [proposed: AD-2].
   This is V-rich, i.e. it requires building the proposed predicate language; V-shipped alone is
   insufficient [gap: R-V-S-S42-a].
2. **Participation: no shared register now; P is the conditional extension.** No universal
   Included/Excluded register enters core at this stage. If a consumer requirement for shared,
   state-independent per-object curation is established, adopt P - not D - as an app opt-in
   register under explicit preconditions [proposed: AD-3]. Readiness and satisfaction stay
   independent of visibility and participation [proposed: AD-8].
3. **Classes: reject universal progress classes and the Included/Active/Excluded axis**
   [proposed: AD-4]. An app may declare an optional *derived* classification; no independently
   mutable class register [proposed: AD-5].
4. **Legacy status: remove core open/closed as workflow authority** [proposed: AD-6] (§9).
5. **Close ordering** stays consumer logic unless an app declares an ordering guard
   [proposed: AD-7].

**Confidence and uncertainty.** High (within the bounded fixtures) for rejecting universal
classes, the single I/A/E axis and C-register. For universal classes this rests on
counterexamples and a semantic argument, not a discriminating measurement; for C-register it
rests on register-vs-state tears, drift, migration and redundancy rather than on the
MG-2-conditional S-28 tear. Moderate for V as the visibility mechanism and for not recommending
D. Low-to-moderate for "no shared participation register now": the evidence shows P is safe and
V lacks shared per-object curation by design, and what is uncertain is whether consumers need
that capability.

The independent semantic review (independent review (`evidence/independent-review.md`),
verdict APPROVE-WITH-CONCERNS; resolutions appended there) found that V's advantage over P was
overstated. Shared view definitions carry the same silent-LWW hazard on concurrent redefinition
as P/D decisions [model: R-V-R-S29-a-vdef-conflict], and one argument against D (core-close
dependence) was a model choice. The parent delivery review (parent review
(`evidence/parent-review.md`), PR-1) went further on S-12. V-rich does not demonstrate frozen
S-12 at all, because it cannot exclude an otherwise-visible open record
[gap: R-V-R-S12-a, R-V-R-S12-b, R-V-R-S12-c]; the earlier deferred-state run is supplemental
only. Its focused confirmation (finding PF-1) found the same pattern in frozen S-53: V-rich's
S-53.b/d are now unsupported by design [gap: R-V-R-S53-b, R-V-R-S53-d] and the agent-local
narrowing run is supplemental only. These corrections narrow the V-over-P margin on cost,
conflict exposure and assertion coverage: P demonstrates S-12 and S-53.b
[model: R-PD-P-S12-a, R-PD-P-S12-b, R-PD-P-S53-b] and V-rich does not. They
reverse no recommendation, and the uncertainty level is unchanged but more precisely located.
V's case does **not** rest on expressing every frozen outcome. It rests on expressing, without
a per-object store, the frozen outcomes traced to plan-007 consumer requirements; R-12's
readiness content is met outside S-12, and R-07/R-15's content inside S-53. The frozen
assertions V cannot express (S-12.a/b, S-53.b/d, S-13, S-14 overrides) are the per-object
Included/Excluded question of Q-05/Q-12 (and, for S-53, Q-08/Q-17) itself. P's case
rests on a requirement that is not yet established. Whether shared per-object curation
(including S-12/S-53-style exclusion) is a consumer requirement is the AD-3 trigger. It remains an
operator / #29 decision and is **not** accepted or rejected by this ADR, by plan completion or
by landing. All V-rich/P/D/C passes are
candidate-model; none of the proposed predicates, registers or contracts ships today. Fixtures
are small and logical; concurrency covers two replicas, both arrival orders and listed
duplicate/retry deliveries only; implementation cost and performance of the predicate language
were not measured.

## 7. What would change the recommendation

- A #29 consumer workflow requires hiding or re-including a specific record or edge for everyone
  independently of its app state -> adopt P under AD-3 (this is the operator's Included/Excluded
  preference becoming evidenced).
- The richer predicate language proves infeasible or too costly relative to registers -> P.
- Several apps share a useful class mapping for cross-app queries -> standardise an optional
  C-derived overlay (still not universal, never a register).
- Durable class-boundary effects become a requirement -> derived, pinned events under
  [proposed: EV-2], [proposed: EV-5] and [candidate-model: SB-2]; still no register.

## 8. Proposed clauses (AD)

- **AD-1 [proposed]** Default visibility, recall and work listings are declarative views (node
  and edge predicates, including negation, endpoint, mixed-app and history-cutoff predicates) over
  authoritative app state. Evaluating a view is read-only and never writes a per-object,
  lifecycle or workflow field. Views never feed readiness or satisfaction.
- **AD-2 [proposed]** A shared view definition is an explicit, journaled configuration object
  (one write to redefine; not a workflow transition, no effect). Agent-local narrowing is local
  configuration, never journaled or replicated. A shared view must not enumerate record ids as a
  substitute for participation. Concurrent redefinitions of one shared view must be surfaced
  rather than silently overridden, as AD-3 requires for decisions: today they converge by
  per-field LWW with the loser visible only in history [model: R-V-R-S29-a-vdef-conflict].
- **AD-3 [proposed]** No universal participation register in core now. If adopted, participation
  is P-style: opt-in per app, independent node and edge Included/Excluded decisions keyed by the
  object (edge decisions bound to edge identity, MG-7), batched with operation identity (EV-2),
  concurrent conflicting decisions surfaced rather than silently overridden, never derived from or
  coupled to Close, never a tombstone, and never feeding readiness.
- **AD-4 [proposed]** No universal progress classes. Included/Active/Excluded is not adopted as a
  single axis: Active is progress, participation is a separate optional decision.
- **AD-5 [proposed]** An app may declare an optional progress classification derived from its
  authoritative state through a table versioned with its AppSpec; queries return explicit
  no-class / unbound / undeclared answers; derived boundary events are read-time derivations
  pinned to the spec in force at each journal position (SB-2). No independently mutable class
  register.
- **AD-6 [proposed]** Core open/closed is removed as workflow authority: completion, reopen and
  close reason are app state (LS-3); legacy core Close/Reopen is read for completion only with
  divergences reported (LS-2); Close is never mapped to exclusion (LS-6); no active-store
  migration and no universal legacy upgrade chain (LS-7).
- **AD-7 [proposed]** Close ordering (plan-007 HQ-04 / R-08) is an optional AppSpec-declared
  transition guard over edges evaluated only on local apply (as `refuse_if` is, MG-3), never during
  merge; without a declaration it remains consumer logic, and there is no hidden core backstop.
- **AD-8 [proposed]** Readiness and satisfaction are independent of visibility and participation:
  hidden or excluded unfinished prerequisites keep blocking, and only completion (or an explicit,
  named, journaled edge removal) releases a dependent. A P "operational-edge" release is not a
  default policy.

## 9. Removal of core open/closed as workflow authority

Today effective status is the core close register over `props.status`, Close never hides or
excludes a record and its reason is retained [implemented: LS-1] [measured: R-B-S38-d,
R-H-B-S38-a]; the shipped issue close verb writes only the core Close [gap: R-B-S39-a]. Proposed:
new writes follow the app-state-only contract [candidate-model: LS-3], executed in the model with
the shipped issue AppSpec validating the transitions and readiness releasing dependents with zero
core Close ops [model: R-H-V-S39-a, R-H-V-S39-b]. Legacy Close/Reopen remain readable for
completion only, with current and historical divergences reported [candidate-model: LS-2]
[model: R-H-V-S38-c]. Close never becomes exclusion [proposed: LS-6]; legacy fixtures are
preserved byte-for-byte and plan-006 binaries are checked against their pins without being opened
[candidate-model: LS-5] [measured: R-H-B-S38-e-plan006]; migration posture is [proposed: LS-7].
Guidance and provenance never used core Close for completion [implemented: LS-4].

## 10. Merge, history, event and spec-binding contracts (summary)

Full text with every cited result: contracts (`capture/contracts.md`) (10 implemented, 16
candidate-model, 11 proposed clauses).

| Area | Implemented (shipped) | Candidate-model (bundle model) | Proposed (no executable pass) |
| :-- | :-- | :-- | :-- |
| Events | [implemented: EV-1] effects only on local commit of Close/GateResolve; [implemented: EV-3] duplicates by stamp; [implemented: EV-8] losers retained | [candidate-model: EV-4] read-time derived events; [candidate-model: EV-7] order reported separately from convergence | [proposed: EV-2] operation identity; [proposed: EV-5] declared delivery, no exactly-once; [proposed: EV-6] crossings imply no effect |
| Merge | [implemented: MG-1] journal union + per-field LWW; [implemented: MG-2] core close precedence; [implemented: MG-3] guards only on local apply | [candidate-model: MG-4] decisions merge independent of state; [candidate-model: MG-5] registers tear, derived cannot; [candidate-model: MG-6] removal wins, exclusion never releases | [proposed: MG-7] edge-keyed decisions; [proposed: MG-8] declared retry precedence; [proposed: MG-9] multi-namespace atomicity |
| History | [implemented: HC-2] assertions, corrections, retractions retained | [candidate-model: HC-1] observed-prefix cutoffs; [candidate-model: HC-3] named interpretation; [candidate-model: HC-4] retraction = removal + reason | [proposed: HC-5] `as_of` API; [proposed: HC-6] version dimensions kept distinct |
| Spec binding | [implemented: SB-1] journaled `app bind`, creation stamps never rewritten | [candidate-model: SB-2] spec pinned per position; [candidate-model: SB-3] stamp winner for concurrent binds; [candidate-model: SB-4] reclassification is re-derivation; [candidate-model: SB-6] undeclared-status diagnostic; [candidate-model: SB-7] named cross-app interpretation | [proposed: SB-5] effect-free rebind |
| Legacy status | [implemented: LS-1], [implemented: LS-4] | [candidate-model: LS-2], [candidate-model: LS-3], [candidate-model: LS-5] | [proposed: LS-6], [proposed: LS-7] |

Version dimensions stay distinct: object revision, supersession, assessment, AppSpec version and
storage-format version [measured: R-B-S36-a, R-B-S36-b, R-B-S36-c, R-B-S36-d] (the creation-stamp
`app_hash` and the journal schema version are measured; the `separate_apis` field of the last
result is by construction); none is progress, participation or exclusion.

## 11. Consequences

- Positive: no second authority for domain state; nothing per-object to tear, migrate or dangle
  for visibility; apps without workflows (guidance, provenance, ontology) need no lifecycle
  surface; history and merge stay journal-level.
- Costs: the predicate language, view-definition config node (with conflict surfacing for
  concurrent redefinitions, AD-2), readiness explanation shape and history API (HC-5) must be
  designed and built; shared per-object curation is unavailable until
  AD-3 is triggered; app verbs must move completion to app state (LS-3) before the core register
  can lose authority.
- Library gaps independent of the choice remain and are listed with kinds in
  comparison (`evidence/comparison.json`): operation identity (EV-2), effect-free rebind
  (SB-5), EdgeRemove reason (HC-4), durable effect intent (EV-5), multi-namespace batches (MG-9).
- Known-defect controls F1-F9 remain controls only and were not repaired.

## 12. Open questions

- Does any yoshiko-flow workflow need shared per-object curation (the AD-3 trigger)? Owner: #29
  stage 2 / operator.
- Exact predicate grammar, view-definition schema and their versioning relative to AppSpec
  versions.
- Whether an app-declared ordering guard (AD-7) is worth adding before #29 conformance.
- Interface obligations to #24, #25, #8, #26, #27 and #28 are listed in the
  [decision package](decision-package.md); they are not designed here.

**Status: proposed** - not accepted until operator acceptance; plan completion does not accept it;
no production implementation authorized. #7 and #29 remain OPEN.
