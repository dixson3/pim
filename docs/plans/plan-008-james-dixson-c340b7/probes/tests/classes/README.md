---
type: Reference
okf_spec: OKF-PLAN
description: 'Issue 2.3 classes suite: optional progress classes C-derived vs C-register layered on V/P/D bases, declared policies, verdict accounting, representational cost, torn states, Active-axis and universality findings.'
---
# classes suite (Issue 2.3)

Evidence: `evidence/classes.json` (372 results: C-derived 184, C-register 188; 16/16 negative
controls). Run: `bash probes/run.sh --only classes`.

pim ships **no** progress class and **no** class event (the library emits only Close /
GateResolved, `evidence/isolation.md` mismatch 9). Every mapping table, register, guard,
coupled verb, event derivation and class-satisfaction overlay below is a **candidate model**
written in this bundle (layer `candidate-model`). C-register writes go through real
`Store::apply` calls in scratch stores so atomicity, merging and replay are measured against
the library. A green result is a statement about the model, not about shipped pim.

| File | Content |
| :-- | :-- |
| `../classes.rs` | Driver: two `Suite`s kept separate (`R-C-D-*` = C-derived, `R-C-R-*` = C-register); case list follows the coverage dispositions (F-04 C-register only, F-15 C-derived only). |
| `c_derived.rs` | Candidate `C-derived` (no code shared with C-register). |
| `c_register.rs` | Candidate `C-register`. |
| `layer.rs` | Dispatch (`CC`), the scenario wrapper `X`, BASE helpers, a neutral journal-step fold, the single-axis analysis. Computes no class. |
| `scen_a.rs`, `scen_b.rs` | Scenario drivers S-01..S-24 and S-25..S-58. |

Re-used **unchanged by `#[path]`** (not copied, so they are byte-identical to the evaluated
Issue 2.1/2.2 code): `../participation/fixture.rs` (fixtures), `../participation/common.rs`
(snapshot, POL view clauses, readiness explanation over the shipped `readiness_with`),
`../participation/{p_model,d_model,cand}.rs` (bases P and D) and `../views_only/model.rs`
(base V-rich). `common::cm_lookup` (2.2's CM-1 fixture lookup) is NOT used.

## C as an optional cross-cutting dimension (bases)

Visibility / participation answers always come from a named base, recorded in
`observed.detail.base`; classes never select, hide or satisfy. Representative cases, not a
cartesian product: base **V-rich** by default (listings, recall, eligibility views), base
**P** where the oracle needs a per-object exclusion (S-12, S-24, S-29, S-31, S-53), base **D**
where it needs a mapping-driven default (S-34), and **all three** for the Active-axis question
(S-48 main = V, variants `base-P`, `base-D`). Non-exhaustive: other base/scenario pairs were
not run.

## C-derived (declared)

- Class = pure function of the library **effective status** through a table declared with the
  spec: `CM-1@H1`, `CM-1@H3`, `CM-2@H2`, `CM-1@P1`; guidance (G1) declares **no** table.
- Undeclared kind/status -> no class + explicit diagnostic; unbound namespace -> `no class /
  unbound`; tombstoned -> no class. `LEGACY-CLASS-1`: a core/props divergence is reported, not
  resolved.
- No class write exists (`write_attempt` is refused by construction, 0 journal writes).
- `CD-EVENTS`: boundary events are derived on read by folding the journal and diffing the class
  before/after each iota, each linked to the causing iota; ordinary transitions likewise
  (identity = iota stamp `lamport@replica`). Rebind = reclassification by re-derivation, no write,
  no event.

## C-register (declared)

- Register `p8.c.class` (`to-do|in-progress|done|none`; absent = no register) on the node,
  `Op::Set` through `Store::apply`; merges by library per-field LWW.
- `CR-AUTH`: register authoritative for the class; status stays authoritative for workflow (and
  the shipped readiness still reads status - reported, not hidden).
- `CR-CONS`: a consistency table equal to CM-1/CM-2, re-declared (not imported). **Without it a
  register cannot be checked at all.**
- `CR-GUARD` (S-51.a declaration): local writes contradicting CR-CONS are refused atomically
  (`class_state_mismatch`); merged / unguarded writes are accepted and reported `INVALID` by
  every class query. Without a table (guidance, unbound) the guard accepts anything
  (`unchecked`).
- `CR-COUPLE`: transition verbs = the shipped verb's state ops + a register Set in ONE batch,
  only when the class changes. Shipped verbs used directly write no register (drift).
- `CR-SEED`: fixture nodes get registers in one batch per namespace (FX-ISSUE-A: 12 writes;
  FX-PROV-A: 5; mixed census store: 17); legacy fixtures are not seeded. Event traces
  (`X::events`) report only the scenario window after seeding.

## Candidate-declared expectations (not oracle amendments)

S-01.c/d, S-03.b/d, S-29.b, S-35.a-c, S-44.f etc. add a `class` field next to the oracle's
observable. S-12 and S-53 read "exclusion" as base P's register. S-20.a/c: the class
interpretation is a labelled **model overlay CS-1** (a blocker is satisfied iff its class is done
under its own app) over the shipped blockers; shipped readiness is unchanged (S-20.b). S-22.b /
S-50.a: "boundary trace" = the candidate's event stream (derived diff vs register writes). S-30.b
and S-33.a carry per-candidate expectations (prevented vs detected; class null vs retained and
flagged), both allowed by the oracle text. S-48.f: the single-axis encoding rule is declared in
`layer::single_axis`; the pairs it encodes are measured. Self-describing fields are labelled in
notes (S-28.d `trace_order`, S-35.e, S-51.c `authoritative_sources`). No row was added to
`capture/oracle-amendments.md`.

## Accounting

| Candidate | pass | unsupported (kind) |
| :-- | --: | :-- |
| C-derived | 176 | 8 (7 library-limitation: S-32.e, S-37.c, S-39.a/b, S-55.b/c, S-58.d; 1 unmet-adoption-requirement: S-18.d) |
| C-register | 172 | 16 (8 library-limitation: S-10.b + the seven above; 4 by-design stored value: S-30.c, S-32.c, S-32.d, S-51.b; 1 by-design no status interpretation: S-38.c; 2 torn-state-exposure: S-22.b-drift, S-50.a-drift; 1 unmet-adoption-requirement: S-18.d) |

No `fail`, `conflict` or `not-run` cells.

## Representational cost (per user intent)

| Intent | C-derived | C-register |
| :-- | :-- | :-- |
| give existing records a class | 0 writes (table with the spec) | 1 Set per node (12 for FX-ISSUE-A) |
| transition that crosses a class boundary | shipped verb only | +1 Set in the same batch (close t1: 2 entries, S-10.b) |
| same-class transition / retry | 0 extra | 0 extra (CR-COUPLE skips; S-21, S-27) |
| gate resolution | 0 extra (S-52.d: 3 entries, 1 batch) | +1 Set in a **second, non-atomic** batch (4 entries, 2 batches): `gate.resolve` cannot be coupled |
| mapping change (rebind H1->H2) | 0 writes, reclassified on read (S-32.c) | 1 migration write per reclassified node (S-32.c-migration) |
| explicit "no class" | answered by absence of a table | 1 Set `none` (S-16.d-explicit-none) |
| schema elements | 3 (`c_derived::SCHEMA`) | 5 (`c_register::SCHEMA`) incl. the CR-CONS table C-derived already needs |

## Findings

- **Universality - rejected by counterexamples on the frozen fixtures** (wording corrected for
  review RV-5: the census counts records the frozen class table CM-1 leaves unmapped, so it
  reproduces CM-1 by construction, and CM-U is a probe-authored table; the rejection rests on
  the semantic argument of NB-1/NB-2/NB-3 illustrated on these fixtures, not on a
  discriminating measurement. A universal taxonomy with a "not-applicable" member reduces to
  optional classes). On the frozen mixed fixture 6 records have no meaningful
  progress class (guidance gd1/r1/r2/r3, unbound concepts dog/canine;
  `R-C-{D,R}-S49-b-universal-census`). Forcing one (`R-C-D-S49-b-forced`, table CM-U) makes the
  superseded r1 `done` though nothing completed, keeps active r2/gd1 `in-progress` forever (no
  transition is ever needed, S-02.e) and makes retired r3 `done`; C-register's guard accepts a
  forced `done` on r1 and on the ontology concept dog because no table exists to check it
  (`R-C-R-S49-b-forced`, `R-C-R-S17-b-forced`). Claim re-assessment re-crosses done ->
  in-progress as an ordinary path (`R-C-{D,R}-S50-a`), and `retracted` maps to `done` though
  nothing was completed (`R-C-{D,R}-S35-c`). A to-do class is not eligibility
  (`R-C-D-S44-c-class-as-eligibility`: deferred is to-do yet not actionable) and a class-based
  frontier would keep the container e1 (`R-C-D-S44-e` detail). Classes can be useful
  **per app** but must stay optional with first-class no-class answers
  (`R-C-{D,R}-S17-b`, `S23-b`, `S49-a`).
- **Active is not one axis with Included/Excluded.** On all three bases (`R-C-{D,R}-S48-f`,
  `-base-P`, `-base-D`): reading Active as progress, the user-hidden in-progress t6 needs
  Excluded AND Active, and hidden t2 (to-do, still blocking t4) / t3 (done) lose their class;
  reading Active as participation, every class is lost and t3 is "Active" while done. r2 (active
  guidance) is visible with no progress class. A hypothetical single I/A/E register accepts both
  torn writes and then answers "active" with t3 (closed) and misses t6 (in_progress)
  (`R-C-R-S48-f-single-axis-register`). Two independent axes (participation from V/P/D, an
  optional class) represent all five combinations.
- **Torn states are C-register's structural cost.** Unrepresentable by construction for
  C-derived (`R-C-D-S30-c`, `R-C-D-S51-b`); for C-register: a local guard refuses
  (`R-C-R-S51-a`), but torn pairs still arise from unguarded writers (`-unguarded`), from concurrent
  locally-consistent coupled transitions (`R-C-R-S28-a-torn`: status converges by core-close
  precedence, register by LWW -> register in-progress vs status closed; conditional on MG-2 -
  if status were app state only, as LS-3/AD-6 propose, each status+register batch would pick the
  same LWW winner, so this pair would probably not tear), from register-vs-state
  conflicts (`R-C-R-S30-b`, also with the guard: `-guarded`), from shipped verbs that bypass the
  register (`-drift` cells) and from rebinding (`R-C-R-S32-c`). All are detected and reported
  `INVALID` - but only because CR-CONS restates the derived mapping, so the register adds a
  second source of truth without adding information; whether a torn pair resolves consistently
  can depend on LWW stamps alone (`R-C-R-S30-b-coupled-b`).
- **By-construction fields (review RV-6).** In `R-C-D-S28-a-torn` the `invalid_ab` /
  `invalid_ba: false` fields are literals (a derived class has no second value to check); only
  its `class` field is measured.
- **Events.** Both candidates separate ordinary transitions from class-boundary events and emit
  none for same-class moves, retries, duplicates, participation/view changes or no-class apps
  (S-21, S-23, S-24, S-26, S-27); crossings/re-crossings are linked to their causes (S-22.b).
  Fold/rebuild/sync dispatch zero effects (S-56); no class event binds an effect or claims a
  delivery guarantee (S-58.c). Derived traces are **interpretation-dependent**: re-deriving after
  a rebind makes the earlier open->blocked move read as a to-do->in-progress crossing
  (`R-C-D-S32-c` detail) - a stable event history needs the spec pinned per journal position
  (Issue 3.1).
- Same limits as V/P/D, not class findings: no operation identity (S-10.b), `app bind`
  dispatches a Close (S-32.e), EdgeRemove has no reason (S-37.c), core close is the only issue
  completion (S-39.a/b - C-derived over issue depends on the core register), no ordering guard
  (S-55.b/c), no durable intent (S-58.d), no app declares `cites-work` (S-18.d).
- Non-exhaustive: two replicas, both arrival orders, one duplicate/retry case per pair; bases
  chosen per scenario as listed above.
