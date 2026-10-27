---
type: Reference
okf_spec: OKF-PLAN
description: 'Issue 2.1 views_only suite: V-shipped vs V-rich, the proposed predicate model, persistence of view definitions, verdict accounting and findings.'
---
# views_only suite (Issue 2.1)

Evidence: `evidence/views-only.json` (388 results; 20/20 negative controls; one V-rich
variant, `R-V-R-S29-a-vdef-conflict`, added in Issue 3.3 for independent review RV-2). Run:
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
| V-shipped | current-library | 101 | 75 (66 library-limitation, 9 by-design) |
| V-rich | candidate-model | 190 | 22 (11 by-design, 7 library-limitation, 3 not-a-view-capability, 1 unmet-adoption-requirement) |

V-shipped `unsupported` cells are statements about the shipped API surface, never a rejection
of views-only semantics; in almost every one V-rich expresses the same oracle as a pure function
of the same state.

## Candidate-declared expectations (not oracle amendments)

Where the oracle's literal observable presupposes a mechanism V does not have, the expectation
is the candidate's declared reading of the same required outcome (allowed by the evidence
schema) and the note says so: S-05.b / S-15.a / S-53.b (V's "exclusion" = a view over domain
state or an agent-local narrowing), S-12.b (coupling = one view definition with
`endpoints_visible`, zero writes, instead of "one operation identity"), S-21.b / S-22.b /
S-50.a (boundary crossings derived by diffing the class column, not an event stream).
Self-describing / by-construction cells are labelled in their notes: S-07.d, S-30.b/c, S-35.e,
S-39.d, S-51.b. Also by construction (review RV-6): the `app_declared_filters: 3` field of
S-42.f counts the probe's own clauses in `pol_default1`; only its
`entries_written_by_filter_choices: 0` is measured. Independent switchability of the three
clauses is measured by S-42.b..e.

**S-12 disclosure (review RV-1).** `s12` writes a domain deferral of t2 (`update t2 deferred`,
by planner) BEFORE it takes the journal fingerprint, so S-12.b's `writes: 0` counts only the
edge coupling. S-12's frozen fixture has no deferral delta and its representation_freedom says
"without per-object writes"; S-04, S-34 and S-48 grant the deferral, S-12 does not. Read
S-12.b as "coupling = one view definition, 0 writes; hiding the unfinished t2 = 1 domain
transition (not hide-only)". Hiding a specific record with no domain change is not offered by
V (S-13.a, by design) except through agent-local `id_in` narrowing. The oracle is not amended:
the disclosure corrects the reading of the cost, not a verdict.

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
  S-43, S-44.e), no edge predicate (F-03), no persisted local view (S-13.d/e, S-48.a, S-53.b),
  no history cutoff (F-11), no diagnostics (S-16, S-33).
- Genuine V costs: per-object overrides/precedence are unsupported by design (S-13.a-c/f, S-14,
  S-34.a/c); hiding a single record needs an `id_in` clause in an agent-local view, which is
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
