---
type: Reference
okf_spec: OKF-PLAN
description: 'How the plan-008 probe crate, runner, suite manifest and collector fit together; how later issues add a suite.'
---
# probes/ (Issue 1.2; extended by Issues 2.1-3.1)

| File | Role |
| :-- | :-- |
| `Cargo.toml`, `Cargo.lock` | Standalone crate `pim-plan008-probes` (own `[workspace]`, `autotests = false`), path deps on the unchanged `crates/pim-{core,sqlite,git,app}`. Lock seeded from the root `Cargo.lock` and pruned offline: no version differs from the root workspace. |
| `src/lib.rs` | Harness only: scratch dirs (`PIM_PROBE_TMP`), frozen-oracle reader, `RESULT` emitter with `evidence_hash`, case runner, negative-control selection, label normalisation, journal/projection fingerprints, counting effect sink. No selection/satisfaction/participation logic (brief rule 5). |
| `tests/baseline.rs` | Suite `baseline`: candidate `baseline`, layer `current-library`. |
| `tests/views_only.rs` + `tests/views_only/` | Suite `views_only` (Issue 2.1), two candidates kept separate: `V-shipped` (layer `current-library`, ids `R-V-S-*`; `shipped.rs`) and `V-rich` (layer `candidate-model`, ids `R-V-R-*`; model in `model.rs`, scenarios in `rich.rs`). `fixture.rs` holds the shared fixtures (copied from `baseline.rs`, no selection logic). See `tests/views_only/README.md`. |
| `tests/participation.rs` + `tests/participation/` | Suite `participation` (Issue 2.2), two candidates kept separate, both layer `candidate-model`: `P` (ids `R-PD-P-*`; `p_model.rs`) and `D` (ids `R-PD-D-*`; `d_model.rs`). Neutral helpers in `common.rs`, dispatch in `cand.rs`, scenarios in `scen_a.rs`/`scen_b.rs`, fixtures copied in `fixture.rs`. See `tests/participation/README.md`. |
| `tests/classes.rs` + `tests/classes/` | Suite `classes` (Issue 2.3), two candidates kept separate, both layer `candidate-model`: `C-derived` (ids `R-C-D-*`; `c_derived.rs`) and `C-register` (ids `R-C-R-*`; `c_register.rs`). Dispatch, bases and neutral journal-step fold in `layer.rs`, scenarios in `scen_a.rs`/`scen_b.rs`; Issue 2.1/2.2 fixture, neutral helpers and V-rich/P/D models re-used unchanged by `#[path]`. See `tests/classes/README.md`. |
| `suites.json` | Mandatory suites, their evidence file, negative controls and mandatory measurements. |
| `collect.py` | Stdlib-only collector/validator called by `run.sh` (`uv run --no-project`). |
| `run.sh` | Runner (contract in the script header and in `references/execution-brief.md`). |
| `validate_package.py`, `test_validate_package.py` | Issue 3.2 package validator (stdlib; sections `coverage`, `evidence`, `comparison`, `report`, `all`; `--write-comparison` regenerates the computed keys of `evidence/comparison.json`) and its unittest suite (negative tests run on temporary copies of the bundle). Citation convention in the validator header and `design/lifecycle-adr.md` §3. |

## Commands

```sh
bash probes/run.sh                      # every active suite + negative controls; fails while any suite is pending
bash probes/run.sh --only baseline      # one suite, same checks, compares with committed evidence
bash probes/run.sh --capture baseline   # same checks, then rewrites evidence/baseline.json
PIM_PROBES_TARGET_DIR=/tmp/pim-p8-target bash probes/run.sh --only baseline   # reuse a build dir (must be outside the checkout)
```

## Verdict rules (enforced by `Suite::emit` and `collect.py`)

- `Mode::Measure`: `pass` iff `observed.value == expected.value`, else `fail`. There is no
  expected-fail mechanism: any `fail` fails the run.
- `Mode::Unsupported(kind)`: verdict `unsupported`; the note names the kind
  (`library-limitation` here). If the observation equals the oracle value the declaration is
  wrong and the verdict becomes `fail`.
- `Mode::NotRun(reason)`: `not-run` with the citation as note.
- `expected` always carries the assertion id and the verbatim frozen oracle text; the collector
  rejects any result whose `expected.oracle` differs from `capture/scenarios.json`.
- **Supplemental results** (parent review PR-1): an experiment whose setup the frozen scenario
  does not grant is emitted with a `supp-...` variant (result id segment `-supp-`) AND a note
  starting `supplemental:`. A mismatch between the two markers is an error. `collect.py` and
  `validate_package.py` never count a supplemental result toward coverage, a `tested` cell, a
  mandatory measurement or the matrix/oracle outcome. The same candidate and assertion must
  also carry a non-supplemental result. Design documents may cite one only as
  `[supplemental: ...]`. Example: `R-V-R-S12-b-supp-deferred`.

## Negative controls

`PIM_PROBE_NEGATIVE_CONTROL=<NC-id>` replaces the declared expectation of the targeted check
with the flipped one, and only that scenario's case(s) run. `run.sh` runs every control listed
for the suite and the collector requires: non-zero exit, at least one `fail` RESULT for exactly
the control's assertion tagged with the control id, and no other `fail`. Controls whose target
assertion is `unsupported` in this suite are listed under `negative_controls_elsewhere` with the
suite expected to own them.

**What controls do and do not prove (independent review RV-7).** `Suite::emit` flips only the
declared expectation, so a control proves that the comparison for its assertion is not vacuous
(the check really compares and can fail). It does **not** prove that the observation is
sensitive to behaviour: a field written as a literal would still pass and still fail under its
control. Observation sensitivity is shown separately. The counting effect sink is live: it
records non-zero counts in `R-H-B-S58-a` (`effect_calls: 1`), `R-H-B-S32-e` (`effects: 1`,
unsupported) and `R-H-B-S28-d` (`local_effects.a.close: 1`). So the zero-effect results
elsewhere are not artefacts of a dead sink. No behaviour-mutating control was added.
By-construction literal fields are listed in the suite READMEs (views_only, merge_history,
classes). For the baseline suite: in `R-B-S36-d` the `separate_apis: true` field is a literal;
its `app_hash` and `storage_schema_version` fields are measured.

## Pending / active suites (how the plan cannot end with a suite missing)

`suites.json` lists all five suites named in `capture/coverage.json` `mandatory_measurements`
(the collector refuses a manifest whose suites or measurement ids/scenarios differ from
coverage.json). Suites not yet built are `"status": "pending"`. A no-argument run, and a
`--capture` without a suite list, exit non-zero while any suite is pending, after running the
active ones. `--only <pending suite>` is a usage error. The issue that builds a suite:

1. adds `tests/<test>.rs` and a `[[test]]` entry in `Cargo.toml`;
2. flips its `suites.json` entry to `"active"`, fills each measurement's required `results`
   (and `accept` / `scenario_accept` if not `["pass"]`), its `result_prefix` and its
   `negative_controls`;
3. runs `bash probes/run.sh --capture <suite>` and commits `evidence/<file>.json`.

At plan end `bash probes/run.sh` (SC2) must exit 0, which requires every suite active, every
mandatory measurement satisfied, every coverage cell of the suite's `coverage_candidates`
answered, every negative control verified and every evidence file current.
