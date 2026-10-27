---
type: Decision
okf_spec: OKF-PLAN
description: 'Plan-008 decision package for #23: family x candidate matrix, representational costs, explained unsupported cells, counterexamples, deferred items and interface-only handoffs supporting the proposed lifecycle ADR.'
status: proposed
---
# Decision package (#23, plan-008 Issue 3.2)

> **Subsequent operator acceptance, 2026-10-27:** [Accepted decisions](operator-decisions.md) record acceptance of RQ-1 and AD-1–AD-8. Shared per-object curation is now a requirement, activating AD-3's P-style app-opt-in direction. References below to that requirement being unsettled, the ADR being unaccepted, or deferring participation are historical conclusions at delivery. Matrices, costs, corrections and evidence classifications remain unchanged; no implementation is authorized.

Supports the [proposed lifecycle ADR](lifecycle-adr.md). Every number below is regenerated from
`evidence/*.json` into comparison.json (`evidence/comparison.json`) and checked by
`uv run --no-project probes/validate_package.py --section all`, which also enforces the citation
convention of [ADR §3](lifecycle-adr.md#3-evidence-rules-and-citation-convention)
(`[measured: ...]` current-library pass, `[model: ...]` candidate-model pass, `[gap: ...]`
unsupported/not-run, `[control: ...]` F-00 control, `[implemented|candidate-model|proposed: clause]`).
At delivery, nothing here was accepted design or shipped capability. The subsequent scoped acceptance is recorded separately above; it does not turn model results into shipped behavior.

## Matrix summary

Cell = results for that family and candidate as `pass/unsupported/not-run` (a trailing `U` marks a
cell whose frozen coverage disposition is `unsupported`; `n/a` = not-applicable with a coverage
rationale). There are no `fail` or `conflict` results. Counts include suite variants (git,
retry, duplicate deliveries), so they are **not** comparable across candidates; the
assertion-level table below is. A trailing `+Ns` marks N **supplemental** results (setup not
granted by the frozen scenario; parent review (`evidence/parent-review.md`) PR-1 and PF-1): they are
listed in comparison.json but never counted in the cell, the oracle outcome, coverage or a
mandatory measurement. baseline and V-shipped are current-library; all others are
candidate-model.

<!-- matrix:begin -->
| Family | Title | baseline | V-shipped | V-rich | P | D | C-derived | C-register |
| :-- | :-- | :-- | :-- | :-- | :-- | :-- | :-- | :-- |
| F-00 | known-defect controls (non-semantic) | 3/0/15 | n/a | n/a | n/a | n/a | n/a | n/a |
| F-01 | completed-but-included records | 13/1/0 | 13/1/0 | 14/0/0 | 14/0/0 | 14/0/0 | 14/0/0 | 14/0/0 |
| F-02 | unfinished-but-excluded blockers | 9/3/0 | 11/1/0 | 12/0/0 | 12/0/0 | 12/0/0 | n/a | n/a |
| F-03 | independent edge selection | 7/4/0 | 6/5/0 U | 11/0/0 | 13/0/0 | 11/0/0 | n/a | n/a |
| F-04 | coupled changes and atomic refusal | 12/3/0 | 8/3/0 | 8/2/1 +3s | 11/1/0 | 10/1/0 | n/a | 10/1/0 |
| F-05 | override set/clear/re-include/local narrowing | 0/12/0 U | 2/10/0 U | 5/7/0 | 12/0/0 | 12/0/0 | n/a | n/a |
| F-06 | unmapped/unbound kinds and no-class queries | 4/4/0 | 4/4/0 | 8/0/0 | 8/0/0 | 8/0/0 | 9/0/0 | 10/0/0 |
| F-07 | mixed-app refs and edges | 14/8/0 | 7/4/0 | 18/4/0 | 18/4/0 | 18/4/0 | 20/2/0 | 20/2/0 |
| F-08 | same-class and boundary transitions | 3/9/0 | n/a | 9/3/0 | 8/4/0 | 8/4/0 | 12/0/0 | 12/1/0 |
| F-09 | retry, replay and concurrent arrival | 40/19/0 | n/a | 68/3/0 | 61/7/0 | 61/7/0 | 70/1/0 | 70/3/0 |
| F-10 | AppSpec change | 6/14/0 | 3/8/0 | 16/4/0 | 12/8/0 | 14/6/0 | 19/2/0 | 15/6/0 |
| F-11 | correction, retraction and history | 17/5/0 | 0/13/0 U | 21/1/0 | 21/1/0 | 21/1/0 | 21/1/0 | 21/1/0 |
| F-12 | legacy Close/Reopen interpretation | 11/8/0 | 5/4/0 | 16/2/0 | 14/4/0 | 14/4/0 | 16/2/0 | 14/4/0 |
| F-13 | read-only selection and journal invariance | 10/0/1 | 11/0/0 | 11/0/0 | 11/0/0 | 11/0/0 | 11/0/0 | 11/0/0 |
| F-14 | independent default filters and ephemerality | 2/7/0 | 2/7/0 | 9/0/0 | 9/0/0 | 9/0/0 | n/a | n/a |
| F-15 | readiness eligibility vs satisfaction; claim and resume | 16/4/0 | 12/2/0 | 14/0/0 | 14/0/0 | 14/0/0 | 15/0/0 | n/a |
| F-16 | Active-as-progress vs participation; class counterexamples | 0/15/0 U | 6/9/0 | 14/1/0 | 12/3/0 | 12/3/0 | 29/0/0 | 30/2/0 |
| F-17 | completion, gates, tombstones, explicit container completion | 11/4/0 | 11/4/0 | 11/4/0 +2s | 13/2/0 | 13/2/0 | 13/2/0 | 13/2/0 |
| F-18 | host effects on apply/fold/rebuild/sync | 15/4/0 | n/a | n/a | 17/2/0 | 17/2/0 | 17/2/0 | 17/2/0 |
<!-- matrix:end -->

F-00 rows are known-defect controls and are excluded from every candidate total
([control: R-B-S91-a]).

### Frozen-oracle outcome by assertion (semantic families F-01..F-18, 218 frozen assertions)

| Candidate | Layer | Assertions with a result | All-pass | With an unsupported result |
| :-- | :-- | --: | --: | --: |
| baseline | current-library | 218 | 121 | 96 (1 not-run: S-41.c, measured for V) |
| V-shipped | current-library | 172 | 97 | 75 |
| V-rich | candidate-model | 207 | 179 | 27 (1 not-run: S-12.c, precondition not performable) |
| P | candidate-model | 218 | 193 | 25 |
| D | candidate-model | 218 | 194 | 24 |
| C-derived | candidate-model | 163 | 154 | 9 |
| C-register | candidate-model | 160 | 143 | 17 |

Assertions without a result belong to cells the frozen coverage marks not-applicable (e.g. F-18
for V, F-02/F-03/F-05/F-14 for C). What separates the candidates is the **kind** of their
unsupported assertions (next section), not the totals: V-rich's own shortfall is shared
per-object overrides and per-object exclusion of an otherwise-visible open record (S-13, S-14,
S-12, S-53.b/d; by design); V-rich's S-12 and S-53 supplemental results are excluded from these
counts. P/D's 13 not-a-participation-capability cells are class
questions owned by C; the rest are library limitations shared by every candidate.

## Representational cost

Writes are journal entries measured in the model runs (observed) unless marked declared; schema
elements are the new concepts each candidate introduces
(comparison.json (`evidence/comparison.json`) `declared_costs`, `observed_costs`).

| Intent | V-rich | P | D | C-derived | C-register |
| :-- | :-- | :-- | :-- | :-- | :-- |
| hide one record for everyone | not offered (by design) [gap: R-V-R-S13-a] | 1 [model: R-PD-P-S13-a] | 1 [model: R-PD-D-S13-a] | - | - |
| exclude a record with its incident edges | not offered for the frozen intent (by design) [gap: R-V-R-S12-a, R-V-R-S12-b, R-V-R-S12-c]; supplemental only: 0 writes for the coupled view evaluation on already-deferred state [supplemental: R-V-R-S12-b-supp-deferred] | 3, refused across namespaces (partly a representation cost: MG-7/MG-9) [model: R-PD-P-S12-b, R-PD-P-S12-b-atomic] | 1 [model: R-PD-D-S12-b] | - | - |
| switch the shared default policy | 1 config write [model: R-V-R-S24-a] | 0 (no shared policy object) [model: R-PD-P-S34-b] | 0 (rebind) [model: R-PD-D-S34-b] | - | - |
| resolve a gate, class follows | - | - | - | 3, one batch [model: R-C-D-S52-d] | 4, two non-atomic batches [model: R-C-R-S52-d] |
| mapping change (rebind) | 0, re-derived on read [model: R-V-R-S32-c] | n/a (registers are spec-independent) | 0 [model: R-PD-D-S34-b] | 0 [model: R-C-D-S32-c] | 1 per node [model: R-C-R-S32-c-migration] |
| new schema elements | 4 | 4 | 5 | 3 | 5 |
| torn / dangling exposure | nothing per object; silent LWW loser on concurrent redefinition of one shared view [model: R-V-R-S29-a-vdef-conflict] | orphan edge decision [model: R-H-P-S31-a]; silent LWW loser [model: R-PD-P-S29-a-decision-conflict] | same [model: R-H-D-S31-a, R-PD-D-S29-a-decision-conflict] | none [model: R-C-D-S30-c] | register-vs-state tear [model: R-C-R-S30-b]; drift [gap: R-C-R-S22-b-drift]; concurrent-transition tear only under MG-2 core-close precedence [model: R-C-R-S28-a-torn] |

Notes on the cost rows (corrections from the independent review (`evidence/independent-review.md`)):

- **RV-1, superseded in part by parent review PR-1** (parent review
  (`evidence/parent-review.md`)). V-rich's former S-12 result hid t2 through a domain deferral
  written before its measurement window; S-12's frozen fixture has no such delta (S-04, S-34 and
  S-48 do) and its representation_freedom says "without per-object writes". RV-1 corrected only
  the cost; PR-1 corrects the verdicts. On unmodified FX-ISSUE-A V-rich cannot exclude t2 (no
  per-object exclusion; a shared view naming t2's id would be participation in disguise, and an
  agent-local `id_in` narrowing is not exclusion from default participation), so S-12.a/b are
  unsupported by design [gap: R-V-R-S12-a, R-V-R-S12-b] and S-12.c is not-run because its
  precondition cannot be performed [gap: R-V-R-S12-c]. The deferred-state run is kept as
  supplemental evidence of edge-view coupling with zero writes inside its window
  [supplemental: R-V-R-S12-a-supp-deferred, R-V-R-S12-b-supp-deferred, R-V-R-S12-c-supp-deferred];
  it is not evidence for frozen S-12. Hiding one record for everyone with no domain change is
  not offered either [gap: R-V-R-S13-a].
- **PF-1 (focused confirmation of PR-1).** The same reading applies to frozen S-53, whose
  operation "exclude t7" is scoped to candidates with exclusion. V-rich had counted an
  agent-local `{"not":{"id_in":[t7]}}` narrowing as V's exclusion. That narrowing is local
  configuration, not exclusion from default participation, so S-53.b and the three-way S-53.d
  are unsupported by design [gap: R-V-R-S53-b, R-V-R-S53-d]. S-53.d's close-vs-tombstone half
  is recorded in its result detail. The narrowing run is supplemental only
  [supplemental: R-V-R-S53-b-supp-local-narrowing, R-V-R-S53-d-supp-local-narrowing].
  V-shipped's S-53.b/d are relabelled by-design (formerly library-limitation)
  [gap: R-V-S-S53-b]. S-53.a/c, the R-07/R-15 content, still pass for V-rich
  [model: R-V-R-S53-a, R-V-R-S53-c].
- **RV-2.** The silent-LWW hazard is shared. V-rich's same-view concurrent redefinition was
  added and measured in Issue 3.3 [model: R-V-R-S29-a-vdef-conflict].
- **RV-3.** D's core-close dependence [gap: R-PD-D-S39-b] is a choice of this D model (it
  derives from the library effective status), not a property of D. Under the LS-3 write contract
  D needs no core Close [model: R-H-D-S39-b]. It is no longer listed as a D cost.
- **RV-4.** The concurrent-transition tear depends on [implemented: MG-2]. The C-register
  rejection rests on [model: R-C-R-S30-b], [gap: R-C-R-S22-b-drift],
  [model: R-C-R-S32-c-migration] and redundancy with the derived table.

baseline completes an issue only through the core close register [gap: R-B-S39-a]; V-shipped
cannot express the default work view [gap: R-V-S-S42-a].

## Unmatched and unsupported cells

Every unsupported or not-run result (no fail or conflict exists) is explained exactly once in
comparison.json (`evidence/comparison.json`) `explanations` (110 groups, keyed by family,
candidate, kind and the suite's own label, with every result id); the validator rejects an
omitted or duplicated id. Totals by kind:

<!-- kinds:begin -->
| Candidate | by-design | library-limitation | not-a-capability | unmet-adoption-requirement | total |
| :-- | --: | --: | --: | --: | --: |
| baseline | 3 | 136 | 1 | 0 | 140 |
| V-shipped | 11 | 64 | 0 | 0 | 75 |
| V-rich | 18 | 9 | 3 | 2 | 32 |
| P | 9 | 12 | 13 | 2 | 36 |
| D | 7 | 12 | 13 | 2 | 34 |
| C-derived | 0 | 10 | 0 | 2 | 12 |
| C-register | 11 | 11 | 0 | 2 | 24 |
<!-- kinds:end -->

Reading the kinds:

- **library-limitation** - the shipped library (a2c2679) lacks the capability; for baseline and
  V-shipped this is the shipped API surface (no negation, edge predicate, history cutoff,
  diagnostics, class), never a rejection of views-only semantics. Shared by all model candidates:
  no operation identity [gap: R-H-V-S27-a-opid], `app bind` dispatches a Close [gap: R-H-B-S32-e],
  no EdgeRemove reason [gap: R-H-B-S37-c], no durable effect intent [gap: R-H-B-S58-d], the
  shipped close verb writes only the core Close [gap: R-B-S39-a]. baseline's 12 storage/sync
  control rows (F4-F9) are not re-run and cite plan-006; the 3 meta-assertions S-91.b..S-93.b
  (by-design) are discharged by the validator's control rules.
- **unmet-adoption-requirement** - S-18.d: the mixed-app predicate exists in every model but no
  shipped AppSpec declares a traversable `cites-work` edge (NB-4) [gap: R-V-R-S18-d].
- **by-design** - a deliberate representational limit: V has no shared per-object override
  [gap: R-V-R-S13-a] and no per-object exclusion of an otherwise-visible open record, so frozen
  S-12 is unsupported or not-run for V-rich [gap: R-V-R-S12-a, R-V-R-S12-c] and the exclusion
  half of S-53 is unsupported [gap: R-V-R-S53-b, R-V-R-S53-d]; P/D carry no class; C-register's
  stored value can tear and needs migration.
- **not-a-capability** - the question belongs to another dimension (event/class questions put to
  V or P/D; S-41.c targets V and is measured in the views_only suite).

The five coverage cells frozen as `unsupported` (F-03 V-shipped, F-05 baseline, F-05 V-shipped,
F-11 V-shipped, F-16 baseline) were still run and are explained in `unsupported_cells`. One
labelling difference is recorded in `reconciliation_notes`: S-20.c (no destination-spec
satisfaction engine) is labelled library-limitation by Issues 2.1/2.2 and by-design by Issue 3.1;
both are accurate and the evidence is not edited.

## Counterexamples

- **NB-1 guidance supersession.** Superseded r1 was never completed and stays recallable
  [measured: R-B-S02-a]; a forced universal class makes it `done` [model: R-C-D-S49-b-forced];
  guidance declares no class table and its transitions emit no class events [model: R-C-D-S23-b].
- **NB-2 claims, evidence and retraction.** Re-assessment re-crosses done -> in-progress as a
  normal path [model: R-C-D-S50-a]; `retracted` maps to `done` [model: R-C-D-S35-c]; hidden
  evidence still holds the claim pending [model: R-V-R-S06-a]; retraction is never exclusion,
  as-of before it still shows the edge and its reason and actor stay retrievable
  [model: R-H-V-S37-a, R-H-V-S37-c].
- **NB-3 ontology relations.** Cycles are data, not scheduling errors [model: R-V-R-S09-c]; an
  unbound namespace has no class and a forced class cannot be validated
  [model: R-C-D-S17-b, R-C-R-S17-b-forced].
- **NB-4 cross-app linkage.** An opaque ref does not affect readiness, even after its target is
  tombstoned [measured: R-H-B-S19-a]; a traversable
  claim-to-issue edge needs an app declaration none ships [gap: R-V-R-S18-d]; cross-app readiness
  names the source-spec interpretation in the model [model: R-H-V-S20-a] but not in the library
  [gap: R-H-B-S20-a].
- **NB-5 durable records.** Completion stays included [model: R-V-R-S01-a, R-V-R-S01-b].
- **NB-6 ephemeral work.** Ephemerality is retention, separately switchable from participation
  [model: R-V-R-S42-f, R-V-R-S43-a].
- **Active is not participation.** [model: R-C-D-S48-f, R-C-R-S48-f-single-axis-register].
- **Universality.** These are counterexamples on the frozen fixtures plus the semantic
  NB-1/NB-2/NB-3 argument. They are not a discriminating measurement: the universality census
  reproduces the frozen class table CM-1 by construction
  [model: R-C-D-S49-b-universal-census]. A universal taxonomy with a "not-applicable" member
  reduces to optional classes.
- **Claim semantics under merge.** A locally idempotent re-claim changes the converged winner
  [measured: R-H-B-S25-a-retry]; merge never runs local refusals [measured: R-H-B-S25-d].

## Deferred and proposed-contract coverage items

| Item | Disposition | Resolution |
| :-- | :-- | :-- |
| Q-20 (#23 outputs feed #24/#25; run views-only before accepting A2) | proposed-contract | every V-shipped and V-rich cell was run first; [proposed: AD-1], [proposed: AD-3]; handoffs below |
| HQ-04 / R-08 close ordering | proposed-contract | [proposed: AD-7] app-declared guard on local apply only ([implemented: MG-3]); no core backstop. S-55 records the gap for every candidate [gap: R-V-R-S55-b] |
| R-33 gate deferral by tombstoning | deferred to #29/#8 | tombstone stays existence removal (#24), never an exclusion substitute [measured: R-B-S05-a] |
| R-06 direct-children queries | deferred to #25 | walk ownership |
| R-18 formula pour | deferred to #29/#30/#8 | not a lifecycle discriminator |
| R-22 local external_ref | deferred to #29 | S-19 only contrasts opaque refs with edges |
| BD-01..BD-08 bd 1.3.1 divergences | deferred to #29/#30/#8 | version-specific observations, never oracles |

## Handoffs to separate issues (interface obligations only)

These are obligations the eventual lifecycle contract places on other issues; none is designed
or implemented here.

- **#24 deletion** - tombstone, exclusion and retraction stay three operations; state what
  deleting an unfinished blocker does to dependents (today it releases them
  [measured: R-B-S05-a]); opaque refs to a deleted target are retained verbatim.
- **#25 walk ownership** - a walk across a cross-app edge names its governing interpretation
  ([candidate-model: SB-7]); opaque refs are never traversed by fold/rebuild; R-06
  direct-children queries.
- **#8 gates** - GateResolved stays under [implemented: EV-1] and [proposed: EV-5]; a gate
  resolution coupled with another write needs [proposed: MG-9] or a declared non-atomic sequence
  [model: R-C-R-S52-d].
- **#26 retention/purge** - ephemerality is retention, not participation; purge must keep what
  observed-prefix history relies on ([candidate-model: HC-1], [candidate-model: HC-4]) or declare
  which as-of answers it invalidates.
- **#27 format/migration** - storage-format version stays a separate dimension
  ([proposed: HC-6]); operation identity ([proposed: EV-2]), edge-level decisions
  ([proposed: MG-7]), the EdgeRemove reason and the git duplicate-append behaviour
  ([implemented: EV-3]) imply format work; no active-store migration ([proposed: LS-7]).
- **#28 edge identity** - edge-level Set and decision lifecycle bound to edge existence
  ([proposed: MG-7]); an EdgeRemove reason ([candidate-model: HC-4]).
- **#29 conformance (later)** - decide the AD-3 trigger (is shared per-object curation a consumer
  requirement?) and whether apps declare AD-7 guards; BD divergences and R-18/R-22/R-33 land here.
  This package is not the conformance suite.
- **#30 emulator (later)** - the emulator translates syntax/JSON only; it may not supply missing
  readiness, view, participation or class behaviour through a shadow engine.

## Status and publication

The ADR is **proposed**; plan completion does not accept it and no production implementation is
authorized. The independent semantic review (Issue 3.3; APPROVE-WITH-CONCERNS) and the
resolution of its findings RV-1..RV-9 are recorded in
independent-review.md (`evidence/independent-review.md`). The parent delivery review's finding
PR-1 (frozen S-12 not demonstrated by V-rich), the focused confirmation's finding PF-1 (same
for the exclusion half of frozen S-53) and their resolutions are recorded in
parent-review.md (`evidence/parent-review.md`). #7 remains OPEN (umbrella) and #29 remains OPEN (app mapping and conformance).
Reconciliation of #23 and any upstream publication happen only under separately authorized
landing.
