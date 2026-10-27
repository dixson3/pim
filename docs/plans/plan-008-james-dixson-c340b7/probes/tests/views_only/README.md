---
type: Reference
okf_spec: OKF-PLAN
description: 'Issue 2.1 views_only suite: V-shipped vs V-rich, the proposed predicate model, persistence of view definitions, verdict accounting and findings.'
---
# views_only suite (Issue 2.1)

Evidence: `evidence/views-only.json` (393 results, 5 of them supplemental; 20/20 negative
controls; one V-rich variant, `R-V-R-S29-a-vdef-conflict`, added in Issue 3.3 for independent
review RV-2; S-12 re-run for parent review PR-1 and S-53 re-run for its focused confirmation
finding PF-1, see below). Run:
`bash probes/run.sh --only views_only`.

| File | Content |
| :-- | :-- |
| `../views_only.rs` | Driver: two `Suite`s, kept separate (`R-V-S-*` = V-shipped, `R-V-R-*` = V-rich). |
| `fixture.rs` | Shared fixtures FX-ISSUE-A/GUIDE-A/PROV-A/ONTO-A, copied from `tests/baseline.rs` (commit 29c3f67) plus `vdef_*` (shared view-definition config nodes). No selection logic. |
| `shipped.rs` | Candidate `V-shipped`, layer `current-library`. |
| `model.rs` | Candidate `V-rich` MODEL (pure functions of a projection snapshot). |
| `rich.rs` | Candidate `V-rich` scenarios, layer `candidate-model`. |

## V-shipped (current-library)

Only shipped selection: `node list` select args (`ListArgs`: kind, status, labels-all,
open/closed core register, app stamp; the same shape `[commands.list]` templates expand into),
the AppSpec-declared guidance `recall` view, `AppSpec::from_toml` validation of a probe-authored
`[commands.list]` declaration (S-42: a positive filter parses; a negated key is rejected by
`deny_unknown_fields`), and the `ready`/`pending` builtins (`readiness_with`).

## V-rich (candidate-model): what is PROPOSED

- View definition = JSON configuration `{name, scope, nodes, edges}`; `scope` may be a list of
  namespaces or `"all"` (mixed-app).
- Node predicates: `kind`, `kind_in`, `status`, `status_in`, `label`, `label_prefix`, `app`,
  `ns`, `id_in`, `undeclared_kind`, `undeclared_status`, `has_edge{dir,type,other}`,
  `children_all{type,other}`, `not`/`and`/`or`.
- Edge predicates: `type`, `type_in`, `blocking` (spec-declared), `from`/`to` endpoint
  predicates, `cross_ns`, `endpoints_visible` (opt-in coupling), `not`/`and`/`or`.
- Local narrowing: `narrow(base, local)` composes an agent-local fragment with a default.
- Persistence: agent-local views = a JSON file in the agent's scratch config dir (never
  journaled; S-13.e, S-41.c); shared view definitions = a `view-def` config node in the generic
  namespace `vdefs` holding one `def` prop (S-24, S-29, S-31, S-34). Neither is a field of a
  domain record. Redefining a shared view IS a journaled config write (one `Set def`), measured
  as such - it is not a workflow transition and dispatches no effect.
- Readiness: always the shipped `readiness_with`. The model adds an explanation shape only
  (real edge ids resolved from state, reason text, eligibility reasons, undeclared-kind
  diagnostics, the interpretation used, `hidden_in_view` on blockers). Views never feed
  readiness; blockers are never filtered.
- A derived progress-class column under CM-1/CM-2 used for F-08/F-10/F-16 answers (a view over
  app status, not a register; C itself is Issue 2.3).
- `Interp::AppStatus` (props.status only) for the legacy reading (S-38/S-39).

## Accounting

| Candidate | Layer | pass | unsupported (kind) |
| :-- | :-- | --: | :-- |
| V-shipped | current-library | 101 | 75 (64 library-limitation, 11 by-design) |
| V-rich | candidate-model | 190 (185 frozen + 5 supplemental) | 26 (15 by-design, 7 library-limitation, 3 not-a-view-capability, 1 unmet-adoption-requirement) + 1 not-run (by-design: S-12.c) |

V-shipped `unsupported` cells are statements about the shipped API surface, never a rejection
of views-only semantics; in almost every one V-rich expresses the same oracle as a pure function
of the same state.

## Candidate-declared expectations (not oracle amendments)

Where the oracle's literal observable presupposes a mechanism V does not have, the expectation
is the candidate's declared reading of the same required outcome (allowed by the evidence
schema) and the note says so: S-05.b / S-15.a (V's "exclusion" = a view over domain state;
S-05.b's note discloses that it relies on a prior domain deferral of t2, which S-05's "its
exclusion operation" plus S-04's representation_freedom grant - confirmation finding PF-2),
S-21.b / S-22.b /
S-50.a (boundary crossings derived by diffing the class column, not an event stream).
Self-describing / by-construction cells are labelled in their notes: S-07.d, S-30.b/c, S-35.e,
S-39.d, S-51.b. Also by construction (review RV-6): the `app_declared_filters: 3` field of
S-42.f counts the probe's own clauses in `pol_default1`; only its
`entries_written_by_filter_choices: 0` is measured. Independent switchability of the three
clauses is measured by S-42.b..e.

**S-12 (parent review PR-1, superseding the RV-1 disclosure).** Frozen S-12 uses unmodified
FX-ISSUE-A (no deferral delta; S-04, S-34 and S-48 grant one, S-12 does not) and its
representation_freedom says "without per-object writes". On that fixture t2 is open and listed
by every declared default view, and V-rich has no operation that excludes exactly t2:

- a per-object hide state is excluded from views-only;
- a shared view whose predicate names t2's id is per-object participation in disguise (AD-2,
  brief rule 4);
- an agent-local `id_in` narrowing is not exclusion from *default* participation;
- a domain deferral is a write S-12 does not grant.

So `s12` now emits `R-V-R-S12-a` and `R-V-R-S12-b` as `unsupported` (by-design; the observed
detail records t2's visibility under POL-ISSUE-DEFAULT-1/2 on the unmodified fixture and an
unchanged journal/projection) and `R-V-R-S12-c` as `not-run` (its precondition, the exclusion
in (a)/(b), cannot be performed). The previous run, which wrote `update t2 deferred` (by
planner) BEFORE its journal fingerprint, is kept as **supplemental** evidence under
`R-V-R-S12-{a,b,c}-supp-deferred` with notes starting `supplemental:`. It shows edge-view
coupling (`endpoints_visible`) on already-deferred state with 0 writes inside its window, and is
not evidence for frozen S-12. The validator never counts a supplemental result toward coverage,
a mandatory measurement, the matrix or a `[model:]` citation. The oracle is not amended.

**S-53 (focused confirmation finding PF-1, same remedy as PR-1).** Frozen S-53's operation
"exclude t7" is scoped to candidates with exclusion, and S-13's representation_freedom forbids
emulating exclusion with per-object view configuration. V-rich had counted an agent-local
`{"not":{"id_in":[t7]}}` narrowing as V's exclusion of t7, which is exactly the encoding PR-1
rejected. `s53` now emits `R-V-R-S53-b` as `unsupported` (by-design; detail: t7 open and listed
by POL-ISSUE-DEFAULT-1/2) and `R-V-R-S53-d` as `unsupported` (by-design: the three-way
distinction has no excluded-but-open member; the close-vs-tombstone half and "Close not mapped
to Tombstone" are recorded in its detail). S-53.a and S-53.c still pass. The narrowing run is
kept as **supplemental** evidence under `R-V-R-S53-{b,d}-supp-local-narrowing`. V-shipped's
`R-V-S-S53-b`/`-d` are relabelled by-design (formerly library-limitation "needs a persisted
agent-local view"): a persisted local narrowing would not be exclusion either. Agent-local
narrowing remains the correct reading where the frozen oracle asks for it (S-13.d/e, S-41, and
S-48's delta "t6 hidden from the default view by user choice").

**Same-view concurrent redefinition (review RV-2).** S-29.a variant `vdef-conflict`: two
curators on two replicas concurrently redefine the same shared view `work` (one `Set def`
each). Both arrival orders converge on the same winner (bob, replica b, by per-field LWW), both
redefinitions stay in history, the losing definition appears nowhere in the converged
projection and no conflict is surfaced. This is the same silent-LWW hazard as P/D's
`decision-conflict` variant, at view granularity.

## Findings

- Views-only semantics hold for completion vs default visibility, hidden unfinished blockers
  (with node+edge ids and reasons), independent edge selection, ontology cycles, three
  independent default filters, eligibility vs satisfaction, unmapped kinds, mixed-app edges,
  as-of views, legacy interpretation and NB-1..NB-6 records - all with zero journal entries and
  zero effect calls per selection (S-40 on SQLite and Git, both evaluation orders; S-41).
- V-shipped's gap is mostly expressive, not semantic: no negation (S-01.a, S-04.a, S-42,
  S-43, S-44.e), no edge predicate (F-03), no persisted local view (S-13.d/e, S-48.a),
  no history cutoff (F-11), no diagnostics (S-16, S-33).
- Genuine V costs: per-object overrides/precedence and per-object exclusion of an
  otherwise-visible open record are unsupported by design (S-12.a/b, S-13.a-c/f, S-14,
  S-34.a/c, S-53.b/d; S-12.c not-run); hiding a single record needs an `id_in` clause in an agent-local view, which is
  per-object in all but storage location (kept local, never shared); redefining a shared default
  needs a journaled config object; V has no event stream (S-21..S-23.a) and no satisfaction
  engine (S-20.c).
- Exceeds this issue: the shipped issue `close` verb writes only core `Op::Close` (props.status
  stays `open`), so an app-status-only reading cannot see completion (S-39.a/b). Removing core
  open/closed authority needs a write-side contract (Issue 3.1), not a view.
- S-18.d: the cross-app predicate exists in the model but no shipped AppSpec declares
  `cites-work` (unmet adoption requirement).
- Non-exhaustive: two-replica, both-order merges only (S-25..S-31); fixtures are the frozen
  logical fixtures, not production-scale stores.
