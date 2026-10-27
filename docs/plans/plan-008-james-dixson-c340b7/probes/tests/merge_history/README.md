---
type: Reference
okf_spec: OKF-PLAN
description: 'Issue 3.1 merge_history suite: two-replica conflict pairs, duplicate vs retry, event traces vs convergence, zero replay effects, pinned AppSpec interpretation, logical-cutoff history and legacy Close/Reopen for six candidates.'
---
# merge_history suite (Issue 3.1)

Evidence: `evidence/merge-history.json` (535 results; 7/7 negative controls). Run:
`bash probes/run.sh --only merge_history`. Contracts derived from it: `capture/contracts.md`.

| File | Content |
| :-- | :-- |
| `../merge_history.rs` | Driver: six `Suite`s kept separate (`R-H-B-*` baseline = current-library; `R-H-V-*` V-rich, `R-H-P-*` P, `R-H-D-*` D, `R-H-CD-*` C-derived, `R-H-CR-*` C-register = candidate-model); the case list follows coverage.json dispositions; ends with the in-suite coverage self-check. |
| `lab.rs` | Two-replica laboratory (fork, delivery one step at a time, mutual pull, git fork + `sync`, duplicate re-append), per-candidate read `overlay` / decision dispatch, journal-derived event streams, SB-PIN binding index, as-of folds. |
| `conflicts.rs` | F-09: CP-01..CP-07 (S-25..S-31), duplicates (S-26 per pair), distinct retry (S-27). |
| `history.rs` | F-07 S-18..S-20, F-10 S-32/S-33, F-11 S-35/S-37, F-12 S-38/S-39, F-18 S-56/S-58. |

Re-used **unchanged by `#[path]`** (byte-identical to the evaluated code): Issue 2.1
`../views_only/model.rs`; Issue 2.2 `../participation/{fixture,common,cand,p_model,d_model}.rs`;
Issue 2.3 `../classes/{c_derived,c_register,layer}.rs`. `lab.rs` copies the V-rich
view-definition helpers (`vdef_create`, `vdef_set`, `shared_def`) from Issue 2.1 (attributed in
its header). V-shipped is not run here: it has no state of its own; its F-07/F-10/F-11/F-12
cells are in `views_only`.

## What is real and what is a model

- **Merges are real.** SQLite replicas A and B are forked from one journal prefix; their
  journals are delivered to an observer one delivery at a time with the library's
  journal-union (`fixture::ship`) and `Store::rebuild`, in both orders, and A/B pull each other
  (four endpoints). Git replicas run the shipped `pim-git` `GitJournal::sync` through a bare
  remote; one fresh fork per order (A,B,A vs B,A,B). Duplicate delivery re-appends the same
  iotas through the real `Journal::append`.
- **Candidate state is journaled.** P registers, D overrides, V-rich shared view definitions
  and C-register registers are real `Op::Set`s (Issue 2.1-2.3 code), so they merge through the
  same library path; C-derived stores nothing.
- **Models proposed here** (candidate-neutral, each labelled where used): SB-PIN (the spec at a
  journal position = the `_config` prefix folded by the shipped `pim_app::config::fold`; winner
  among concurrently active bindings = greatest create stamp), H-RET (retraction = EdgeRemove + a
  reason Comment in one batch), LS-W (issue completion / reopen / close reason as app state only,
  no core Close), LEGACY-CLOSE-1 (read rule for legacy Close: completion only, divergence
  reported, never participation). Their passes are candidate-model results, never shipped
  support.
- **History** is a probe technique (journal prefix fold); there is no shipped history API.

## Coverage and measurements

- In-suite coverage obligation (`COVERAGE-SELF-CHECK`): 18 scenarios (S-18, S-19, S-20,
  S-25..S-33, S-35, S-37, S-38, S-39, S-56, S-58) x the six candidates whose coverage.json
  disposition is tested/unsupported -> every oracle assertion has a result (0 missing). S-34,
  S-36, S-57 are covered by earlier suites only (not re-run).
- Conflict pairs x deliveries (all six candidates unless noted): CP-01 A,B / B,A (SQLite 4
  endpoints + git) / A,A (`S26-*-cp01`) / A then A' (`S25-a-retry`); CP-02 A,A (SQLite + git);
  CP-03 A then A' (S-27); CP-04 A,B / B,A (+git) / A,A (`cp04`); CP-05 A,B / B,A (+git for the
  five models) / A,A (`cp05`); CP-06 A,B / B,A / A,A for C-register, B,B (`cp06b`) for V-rich and
  C-derived whose A side journals nothing (declared); CP-07 A,B / B,A (+git) / B,B (`cp07`).
  Baseline is `unsupported` (library-limitation) for CP-05..CP-07 (no decision/class/edge
  exclusion write exists); P/D are `unsupported` by design for CP-06 (no class surface).
- Mandatory measurements 9/9 (`suites.json`); negative controls NC-07-1, NC-09-1, NC-09-2,
  NC-10-1, NC-11-1, NC-12-1, NC-18-1, each flipping every covering candidate's primary check.

## Accounting

| Candidate | pass | unsupported (kind) |
| :-- | --: | :-- |
| baseline | 55 | 28 library-limitation |
| V-rich | 80 | 2 library-limitation (S-27.a-opid, S-32.e); 1 unmet-adoption-requirement (S-18.d); 2 by-design (S-20.c source-spec only; S-30.a no class register) |
| P | 78 | 3 library-limitation (S-27.a-opid, S-32.e, S-58.d); 1 unmet-adoption (S-18.d); 8 by-design (S-20.c; S-30.a/b/c, S-32.c/d no class; S-33.a no status mapping; S-38.c) |
| D | 79 | 3 library-limitation; 1 unmet-adoption; 7 by-design (S-20.c; S-30.a/b/c, S-32.c/d; S-38.c) |
| C-derived | 90 | 3 library-limitation (S-27.a-opid, S-32.e, S-58.d); 1 unmet-adoption (S-18.d) |
| C-register | 85 | 3 library-limitation; 1 unmet-adoption; 4 by-design stored value (S-30.c, S-32.c, S-32.d, S-38.c) |

No `fail`, `conflict` or `not-run` cells. Expectations are candidate-declared values for the
frozen oracle text (no row added to `capture/oracle-amendments.md`).

**By-construction fields (review RV-6).** These compared fields are literals written by the
probe, not observations; the other fields of the same results are measured:
`claims_exactly_once: false` in S-58.c (its `guarantee` string is gated on the measured
S-58.a/b counts), `cutoff: "logical"` and `wall_clock_used: false` in S-35.e (the
`interpretation_at` field is measured), and `retry_linked_to_intent: false` in the
`S27-a-opid` variant (the `operation_id_field` scan is measured). The V-rich same-view
concurrent redefinition (RV-2) is measured in the views_only suite
(`R-V-R-S29-a-vdef-conflict`), not here.

## Findings

- **Convergence holds, event order does not need to.** All conflict pairs converge to equal
  projections at every endpoint, both orders, SQLite and git (`S25-a`, `S28-a`, `S29-a`,
  `S31-a` and `-git`). Arrival traces differ by order (`S28-d`: B-first observers see t2
  in_progress before closed); journal-derived traces are replay-ordered and identical
  everywhere; effects fire only at the replica whose local apply committed the Close.
- **Duplicate vs retry.** Duplicates are recognised by iota stamp identity: SQLite refuses the
  re-append (`conflict`), git sync brings nothing new, but a raw `GitJournal::append` of present
  iotas is accepted and replayed twice (fold idempotent, `S26-a-git`/`S26-b-git`). A retry is a
  distinct operation only at the iota level: no batch/operation/intent id exists
  (`S27-a-opid`, all candidates, library-limitation). **A locally idempotent re-claim is not
  merge-neutral**: its fresh stamps outrank the concurrent claim and change the winner from bob
  to alice in both orders (`S25-a-retry`).
- **Losers stay in history.** Losing claims/transitions are retained with actor and replica
  (`S25-b`, `S28-b`); the journal-derived ordinary trace credits open->in_progress to the first
  stamp (alice) although bob is the converged assignee.
- **Class conflicts.** C-register converges identically but tears: register in-progress vs
  status closed (`R-H-CR-S28-a`; conditional on MG-2 core-close precedence - with status as app
  state only, both fields would pick the same LWW winner), register done vs status in_progress (`R-H-CR-S30-b`, detected
  INVALID, not prevented - merges run no guard). C-derived cannot tear (`R-H-CD-S30-*`).
- **Edge decisions dangle.** After EdgeRemove wins, the P/D/C edge decision hosted on the
  from-node survives in state as an orphan property (`R-H-{P,D,CD,CR}-S31-a` detail); V-rich's
  view-definition change leaves nothing dangling. Exclusion alone never releases t4 (`S31-b`).
- **Spec binding.** `app bind` is journaled with actor and order (`S32-a`) but concurrent
  rebinds leave two active bindings resolved by wall-clock `created_at`
  (`R-H-B-S32-a-concurrent`); SB-PIN resolves by stamp and both replicas agree
  (`-concurrent`, models). Every rebind dispatches a Close effect (`S32-e`, all candidates). A
  pinned per-position interpretation keeps t1's open->blocked move same-class, while re-deriving
  under the current spec invents a to-do->in-progress crossing (`R-H-CD-S32-c-pinned-trace`).
- **Cutoffs.** A replica-local lamport prefix is not a stable cutoff: after merging a concurrent
  equal-lamport write the same "as of K" answer flips accepted -> contested; the observed prefix
  (stamp set) is stable (`S35-e-merge`, all candidates).
- **Legacy status.** No candidate hides or excludes any legacy-closed record (`S38-a`); fixture
  bytes are unchanged and the plan-006 binaries match their pins without being opened
  (`S38-e`, `S38-e-plan006`). LEGACY-CLOSE-1 reports ld's current and le's historical (as-of its
  close verb) divergence (`R-H-{V,CD}-S38-c`). LS-W closes and reopens t2 through app state only,
  validated by the shipped issue AppSpec, and readiness releases t4 with zero core Close ops
  (`S39-a/b`, models); the shipped close verb writes only the core Close (`R-H-B-S39-a`).

## Non-exhaustiveness (declared)

Two replicas, one fork prefix, each pair in both orders plus the listed duplicate/retry
deliveries; no >2-replica interleavings, partial-batch delivery, clock skew beyond Lamport
ordering, crash between batches or long partitions. One git fork per order. Base candidate for
C per-object exclusion is P only (classes suite covers V/P/D bases). Cutoff stability is shown
for one equal-lamport concurrent pair.
