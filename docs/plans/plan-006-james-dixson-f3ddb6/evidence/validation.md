---
type: Evidence
okf_spec: OKF-PLAN
description: Issue 5.2 validation - the four probe targets in fresh-temp mode with S/V/N tallies, negative and mutation controls; workspace fmt/clippy/test and the unchanged binding-parity recipe in a disposable git-archive copy (provenance, lock hashes, cleanup); production-diff boundary; ADR status check; SC1-SC6 summary.
---
# Validation (plan-006, Issue 5.2)

All results below are **measured** unless labelled otherwise. Commands ran from the worktree
root `/Users/james/workspace/dixson3/pim/.worktrees/plan-006-james-dixson-f3ddb6` on branch
`plan-006-james-dixson-f3ddb6-execute`. The execution source was HEAD
`9c6e10d64f13d56cf5f12837c926dd8f1a5c11ff`. Production source is unchanged since `e0d3abc` (§4).
`$B` = `docs/plans/plan-006-james-dixson-f3ddb6`. The runs took place on 2026-10-25, between
23:52 and 23:59 UTC. The driver scripts and raw logs were in `/tmp/p6-val/` outside the
checkout. Status vocabulary: **PASS**, **FAIL** (a real test failure; recorded, not fixed) and
**INCONCLUSIVE** (tool or setup failure; never counted as PASS).

## 0. Environment

| Tool | Version |
| :-- | :-- |
| OS | macOS 27.0.1 (26A434), arm64, 10 CPUs |
| rustc / cargo | 1.99.1 (58cf8f9c3 2026-10-13) / 1.99.1 (5f94df478 2026-08-27); `rust-toolchain.toml` channel `stable`, components rustfmt + clippy |
| node / npm | v24.20.0 / 12.2.0 |
| uv / Python (uv-managed) | 0.13.3 (aarch64-apple-darwin) / 3.14.8 |
| jq | jq-1.7.1-apple |
| git | 2.54.0 (Apple Git-157) |
| Environment overrides | `CARGO_TARGET_DIR` unset (the copy runs in §2–3 also unset it explicitly); `PIM_PROBES_TARGET_DIR` and `PIM_PROBE_NEGATIVE_CONTROL` unset for the fresh-temp runs (`env -u`) |

## 1. Probe targets (fresh-temp mode)

Driver: `/tmp/p6-val/run-probes.sh`. For each target it runs
`env -u PIM_PROBES_TARGET_DIR -u PIM_PROBE_NEGATIVE_CONTROL bash $B/probes/run.sh <t>`. Every
run printed `target-mode: fresh-temp …/pim-probes-target.XXXXXX` and built cold into its own
temporary target dir.

### 1.1 Results with the S/V/N breakdown beside CASES (R5.1-C6)

S = declared and observed *satisfies*. V = declared and observed *expected counterexample*. N =
declared *not applicable* (with reason). A case passes iff observed = declared. "Assertion"
cases assert real behaviour directly and carry no S/V/N declaration.

| Target | Exit | Wall | `CASES` / `CASES-SUMMARY` | S / V / N breakdown of those cases | Other lines |
| :-- | :-: | :-- | :-- | :-- | :-- |
| `baseline` | 0 | 28 s | `CASES baseline=50`; `run=50 passed=50 failed=0` | 50 assertion cases (real pim, SQLite+Git): 49 scenario cases + `NC-001`; no S/V/N (layer real) | `probe-exit: 0` |
| `lifecycle_models` | 0 | 34 s | `CASES lifecycle_models=1070`; `run=1070 passed=1070 failed=0` | 1068 model cases = **919 S / 75 V / 74 N**, + `CAL-001` (spec calibration, asserted) + `NC-001` | `PERMUTATIONS folded=11862`; `CFG-SWEEP i2g1 …=8`, `i1g2 …=8`, `i2g2 …=16`; `probe-exit: 0` |
| `edge_models` | 0 | 27 s | `CASES edge_models=88`; `run=88 passed=88 failed=0` | 87 model cases = **60 S / 22 V / 5 N**, + `NC-001` | `PERMUTATIONS folded=31503`; `DEREFS total=0` (by construction); `probe-exit: 0` |
| `compatibility` | 0 | 31 s | `CASES compatibility=33` (`compatibility-model=13`); `run=33 passed=33 failed=0` | 20 baseline-real assertion cases (16 scenario cases + `FIX-000`, `FIX-999`, `HARNESS-001`, `NC-001`) + 13 model cases (`CAL-001` + 12 declared cases incl. `NC-002`) holding `TALLY-TOTAL declarations=53` = **27 S / 26 V** | `PERMUTATIONS folded=628`; `probe-exit: 0` |

The S/V/N breakdown was counted from the `CASE … MODEL satisfies|expected-violation|not-applicable`
lines of each log. Per-candidate tallies were printed by the targets:

- **lifecycle_models, i1g1** (un-suffixed):
  - A1-shared 25/11/2, A1-local 28/5/5;
  - A2-shared 37/0/1, A2-local 34/0/4;
  - A3-shared 38/0/0, A3-local 35/0/3;
  - A3lw-shared 35/3/0.
- **lifecycle_models, sweep:**

  | Candidate | i2g1 | i1g2 | i2g2 |
  | :-- | :-- | :-- | :-- |
  | A1-shared | 27/9/2 | 25/10/3 | 27/8/3 |
  | A1-local | 29/4/5 | 27/5/6 | 28/4/6 |
  | A2-shared | 37/0/1 | 36/0/2 | 36/0/2 |
  | A2-local | 34/0/4 | 33/0/5 | 33/0/5 |
  | A3-shared | 36/2/0 | 37/0/1 | 35/2/1 |
  | A3-local | 34/1/3 | 34/0/4 | 33/1/4 |
  | A3lw-shared | 35/3/0 | 35/2/1 | 35/2/1 |

  These match evidence/lifecycle.md §11.3.
- **edge_models:**
  - I1-fresh 8/4/1;
  - I2-imm-key 11/1/1, I2-imm-map 10/2/1, I2-mut-key 11/2/0;
  - I3-key 9/3/1, I3-map 8/4/1.

  These match edge-identity.md §5.
- **compatibility (S/V per case):**

  | Case | S/V |
  | :-- | :-- |
  | `S-CM-007` | 1/3 |
  | `S-CM-001+CM-07` | 1/0 |
  | `S-CM-008` | 1/6 |
  | `S-CM-014` | 1/2 |
  | `S-CM-009` | 5/3 |
  | `CM-09[gate]` | 6/5 |
  | `CM-10` | 2/1 |
  | `CM-CF-001` | 3/1 |
  | `CM-CF-002` | 4/1 |
  | `CM-CF-003` | 1/2 |
  | `S-CM-010` | 2/1 |
  | `NC-002` | 0/1 |

Every count equals the counts recorded by Issues 1.2–5.1 after the 5.1 resolution (commit
`106c679`).

### 1.2 Negative controls

Run with `PIM_PROBE_NEGATIVE_CONTROL=1 PIM_PROBES_TARGET_DIR=/tmp/p6-probes-target` (an override
target dir outside the checkout). NC-001 proves only that the exit code propagates (R5.1-C6);
the non-vacuity evidence is in §1.3.

| Control | Exit | Output |
| :-- | :-: | :-- |
| `baseline` NC | 101 | `CASE NC-001 FAIL`; `CASES baseline=49`; `run=50 passed=49 failed=1`; `probe-exit: 101` |
| `lifecycle_models` NC | 101 | `CASE NC-001 FAIL`; `CASES lifecycle_models=1069`; `failed=1`; `probe-exit: 101` |
| `edge_models` NC | 101 | `CASE NC-001 FAIL`; `CASES edge_models=87`; `failed=1`; `probe-exit: 101` |
| `compatibility` NC | 101 | `CASE NC-001 baseline-real FAIL` and `CASE NC-002 model FAIL … M1 Close->Excluded … declared S but observed V`; `CASES compatibility=31` (`-model=12`); `failed=2`; `probe-exit: 101` |
| `run.sh nosuch` | 2 | `error: unknown target 'nosuch'` + usage listing `baseline compatibility lifecycle_models edge_models` |
| `PIM_PROBES_TARGET_DIR=<worktree>/tgt-nc run.sh baseline` | 3 | `… is inside the git checkout …`; directory **not created** |

### 1.3 Expectation-flip / assertion mutation controls (at least one per target)

**Own controls (Issue 5.2).** Driver: `/tmp/p6-val/run-mutations.sh`. Setup:

- `$B/probes` was copied to `$M=/tmp/p6-mut.oPMZQf/docs/plans/x/probes`;
- `crates/` and `apps/` were symlinked so the `../../../../` path deps and `include_str!` paths
  resolve;
- root `Cargo.toml` and `Cargo.lock` were **copied**, not linked.

For each mutation:

1. restore the copy from a pristine snapshot;
2. apply exactly one textual replacement, asserting exactly 1 match;
3. run `cargo test --locked --manifest-path $M/…/Cargo.toml --test <t> -- --nocapture` with
   `CARGO_TARGET_DIR=/tmp/p6-probes-target-mut` and a fresh `PIM_PROBE_TMP`.

**No repository file was edited:**

- `diff -r` of the pristine snapshot against `$B/probes` was identical;
- `git status --short -- $B/probes` was empty;
- the root lock sha256 was unchanged in the copy and in the worktree.

The copy and its target dir were removed afterwards (`copy-exists=no`).

| ID | Target | Mutation | Exit | Result |
| :-- | :-- | :-- | :-: | :-- |
| MUT-B | baseline | `ei004`: `assert_eq!(into_k1.len(), 1, …)` → `0` (assertion flip on the F1 reproducer) | 101 | `CASE S-EI-004 FAIL \| assertion … failed: stale incoming entry on old destination MUTATED`; `CASES baseline=49` |
| MUT-L | lifecycle_models | S-LC-010 declared row `VSSSSS` → `SSSSSS` (expectation flip) | 101 | `CASE S-LC-010[A1-shared] FAIL \| UNEXPECTED disposition: declared satisfies observed expected-violation: LC-13 VIOLATED: hiding closed A re-blocked B …`; `CASES lifecycle_models=1069` |
| MUT-E | edge_models | S-EI-005 declared row `SSSSVV` → `SSSSSS` (expectation flip) | 101 | `S-EI-005[I3-key]` and `[I3-map]` FAIL `… EI-09 VIOLATED: parallel assertions collapsed`; `CASES edge_models=86` |
| MUT-C | compatibility | `cm002_sqlite_version` (a): `assert_eq!(ver.as_deref(), Some(v))` → `Some("1")` (assertion flip in a baseline-real case) | 101 | `CASE S-CM-002[sqlite-version] baseline-real FAIL \| assertion … failed`; `CASES compatibility=32` |
| PRISTINE | baseline | none (harness control: an unmutated copy passes in the same setup) | 0 | `CASES baseline=50` |

**Cited controls from earlier evidence** (not re-run here):

- **baseline:** M-B (`ei004` → 0) by the 5.1 reviewer (independent-review.md, "Mutation
  controls").
- **lifecycle_models:**
  - M-L1 (S-LC-010 row flip) and M-L2 (participation-reading `sat()`, `failed=84`) by the
    reviewer;
  - the S-LC-010 row flip in lifecycle.md §2;
  - the sweep control (i2g1 S-LC-039 `VVSSVV` → `VVSSSV` → `S-LC-039[A3-shared@i2g1] FAIL`) in
    the 5.1 resolution table and lifecycle.md §2.
- **edge_models:** M-E by the reviewer; the declared-row control (REPL-2/CIT-TY added before
  their rows, `failed=2`) in edge-identity.md §2.
- **compatibility:** M-C (one flipped byte of `legacy.db` → `FIX-000`/`FIX-999` FAIL) by the
  reviewer; the participation-reading `sat` mutation (`S-CM-009` and `CM-CF-001` FAIL) in
  compatibility.md §2.

### 1.4 Cleanup

After all runs, `ls -d $TMPDIR/pim-probes-target.* $TMPDIR/pim-probe-store.*` found
**none** (`No such file or directory` for both patterns). The `/tmp/p6-probes-target` override
dir is retained on purpose, outside the checkout.

## 2. Workspace validation in a disposable copy

**Provenance (measured):**

| Item | Value |
| :-- | :-- |
| Source | worktree HEAD `9c6e10d64f13d56cf5f12837c926dd8f1a5c11ff` (committed tree; no uncommitted change was part of it) |
| Method | `D=$(mktemp -d)`; `git -C <worktree> archive 9c6e10d… \| tar -x -C "$D"` (archive exit 0). `D=/var/folders/xc/…/T/tmp.zk5wjYRV70`. The copy is not a git repository |
| Driver | `/tmp/p6-val/run-validation.sh` (each step's exit code, duration and log are recorded) |
| Target dir | `CARGO_TARGET_DIR` **unset** in the copy (recorded `CARGO_TARGET_DIR=unset`), so the recipe's `target/debug/pim` and `crates/pim-node/pim.node` paths hold. Both existed after the run |
| Root `Cargo.lock` sha256 | worktree before `1dafbd410543093dddcd47596849c9701724cb22429da06501c1febd7e9e8145`; copy before = copy after = worktree after = same value |
| Cleanup | `rm -rf "$D"` exit 0; `exists_after=no` |

**Invocations.** The repository documents `cargo fmt --all --check`,
`cargo clippy --workspace --all-targets -- -D warnings` and `cargo test --workspace`
(`README.md:46-48`; `.github/workflows/ci.yml:20-24`).

- **clippy:** the documented clippy invocation was used, as the brief requires (it has no
  `--locked`).
- **fmt:** `cargo fmt --all -- --check` is the brief's spelling of the documented check.
- **test:** `--locked` was added, as the brief requires. It is stricter than the documented
  command.

No `CHANGE-VALIDATION.md` exists in the repository.

| Step | Command (in `$D`) | Exit | Duration | Result |
| :-- | :-- | :-: | :-- | :-- |
| fmt | `cargo fmt --all -- --check` | 0 | 1 s | no diff — **PASS** |
| clippy | `cargo clippy --workspace --all-targets -- -D warnings` | 0 | 13 s (`Finished … in 12.87s`) | 0 warnings — **PASS** |
| test | `cargo test --workspace --locked` | 0 | 25 s (`Finished … in 19.83s` for the build) | 44 test binaries (unit, integration, doc), all `ok`: **297 passed, 0 failed, 1 ignored** (the `pim-git` `bench` test, ignored by design, README:61), 0 filtered — **PASS** |

The test totals match the 297 passed / 1 ignored recorded in the #7 handoff
([upstream-7.md](https://github.com/dixson3/pim/blob/main/docs/plans/plan-006-james-dixson-f3ddb6/references/upstream-7.md), "Verified in this handoff").

## 3. Binding parity (unchanged recipe, same disposable copy)

| Step | Command (in `$D`) | Exit | Duration | Result |
| :-- | :-- | :-: | :-- | :-- |
| parity | `bash scripts/binding-parity.sh` (unchanged; it builds `pim-cli`, runs `npm ci` + `npm run build` in `crates/pim-node`, and `uv run crates/pim-py/scripts/build_native.py`) | 0 | 110 s | `parity: PASS (15 steps identical across CLI, Node and Python)` — **PASS** |

Log lines:

- `building pim-cli`, `building pim-node (npm ci)`, `building pim-node`, `building pim-py`;
- `running the fixture: cli | node | python`;
- `PASS (15 steps …)`.

`npm ci` and the uv wheel build both succeeded, so no network failure occurred. Whether they
fetched from the network or used local caches was **not monitored** (an npm cache is present on
the host).

**What this discharges.** This run is the S-CM-012 evidence that compatibility.md deferred to
this issue. It covers:

- the CLI, the Node `Pim` addon and the Python `pim.Pim` wheel over the 15-step fixture
  (create, claim, ready, show, close, gate create/show/resolve, plus 2 negative steps);
- every native surface built by the repository's own recipe (U7: not bare pytest).

It does **not** exercise:

- legacy `PimStore` / `pim.Store`;
- the Node facade `query` (measured separately as S-LC-024);
- the Python `tests/` suite (e.g. `test_roundtrip.py::test_schema_is_current`).

These remain follow-up obligation T10.

## 4. Production-diff boundary

Measured at HEAD `9c6e10d` plus this issue's uncommitted files. Re-checked after the commit (see
the report).

```text
$ git diff --stat e0d3abc -- crates apps Cargo.toml Cargo.lock rust-toolchain.toml scripts examples skills
(no output; rc=0)
$ git diff --stat e0d3abc -- docs/adr
(no output; rc=0)
$ git diff --stat e0d3abc -- crates/pim-py/schema
(no output)
$ git diff --name-only e0d3abc | grep -v '^docs/plans/plan-006-james-dixson-f3ddb6/'
(no output)
$ shasum -a 256 Cargo.lock ; git show e0d3abc:Cargo.lock | shasum -a 256
1dafbd410543093dddcd47596849c9701724cb22429da06501c1febd7e9e8145  Cargo.lock
1dafbd410543093dddcd47596849c9701724cb22429da06501c1febd7e9e8145  -
```

Root lock unchanged. The probe lock `df9e1379…01ea84` is untouched by this issue (no probe file
was edited).

## 5. ADR status check

```text
$ grep -n '^\*\*Status:\*\*' $B/design/*.md
design/compatibility.md:8:**Status:** proposed (NOT accepted; not implemented)
design/decision-package.md:8:**Status:** proposed (NOT accepted). Nothing in this package is an accepted decision.
design/edge-identity-adr.md:8:**Status:** proposed (NOT accepted; see "Approval provenance")
design/lifecycle-adr.md:8:**Status:** proposed (NOT accepted; see "Approval provenance")
design/traceability.md:8:**Status:** proposed design artefact. The ADRs and contracts it maps are all `Status: proposed`
$ grep -rniE 'status: *accepted|\*\*status:\*\* *accepted' $B/design/
(no output; rc=1)
```

`policy-matrix.md` has no own status line. It declares itself the companion of the lifecycle
ADR "(**Status: proposed**, not accepted)" (line 8). `docs/adr/` is unchanged (§4), so no ADR
was added to the accepted index.

## 6. Validation table

| # | Command | Result |
| :-- | :-- | :-- |
| V1 | `bash $B/probes/run.sh baseline` (fresh-temp) | **PASS** (exit 0, `CASES baseline=50`) |
| V2 | `bash $B/probes/run.sh lifecycle_models` (fresh-temp) | **PASS** (exit 0, `CASES lifecycle_models=1070`, 919 S / 75 V / 74 N) |
| V3 | `bash $B/probes/run.sh edge_models` (fresh-temp) | **PASS** (exit 0, `CASES edge_models=88`, 60 S / 22 V / 5 N) |
| V4 | `bash $B/probes/run.sh compatibility` (fresh-temp) | **PASS** (exit 0, `CASES compatibility=33`, 27 S / 26 V over 53 declarations) |
| V5 | Negative controls ×4 + unknown target + in-checkout target dir | **PASS** (each fails as specified: 101 ×4, 2, 3) |
| V6 | Mutation controls MUT-B/L/E/C (temporary copy) + pristine control | **PASS** (each mutation exit 101; pristine exit 0) |
| V7 | `cargo fmt --all -- --check` (disposable copy) | **PASS** |
| V8 | `cargo clippy --workspace --all-targets -- -D warnings` (disposable copy) | **PASS** |
| V9 | `cargo test --workspace --locked` (disposable copy) | **PASS** (297 passed, 0 failed, 1 ignored) |
| V10 | `bash scripts/binding-parity.sh` (disposable copy, unchanged recipe) | **PASS** (15 steps identical) |
| V11 | Production-diff boundary, `docs/adr` diff, root lock sha256 | **PASS** (empty, empty, unchanged) |
| V12 | ADR status grep | **PASS** (all proposed; no "accepted") |
| V13 | `uv run --no-project python $B/design/traceability_check.py check --logs /tmp/p6-val/probes` | **PASS** (exit 0; 69/69 requirements, 78/78 scenarios, 0 errors; [traceability.md](https://github.com/dixson3/pim/blob/main/docs/plans/plan-006-james-dixson-f3ddb6/design/traceability.md) §1) |

No FAIL and no INCONCLUSIVE result occurred. No test was fixed or modified.

## 7. Success criteria summary

| SC | Evidence | Status |
| :-- | :-- | :-- |
| SC1 | [grounding.md](https://github.com/dixson3/pim/blob/main/docs/plans/plan-006-james-dixson-f3ddb6/design/grounding.md); proposed ADRs ([lifecycle-adr.md](https://github.com/dixson3/pim/blob/main/docs/plans/plan-006-james-dixson-f3ddb6/design/lifecycle-adr.md), [edge-identity-adr.md](https://github.com/dixson3/pim/blob/main/docs/plans/plan-006-james-dixson-f3ddb6/design/edge-identity-adr.md), [compatibility.md](https://github.com/dixson3/pim/blob/main/docs/plans/plan-006-james-dixson-f3ddb6/design/compatibility.md)); [traceability.md](https://github.com/dixson3/pim/blob/main/docs/plans/plan-006-james-dixson-f3ddb6/design/traceability.md): every requirement maps to evidence or a defined decision (69/69, 0 errors); accepted-ADR precedence preserved (traceability §3; `docs/adr` unchanged) | Evidence complete. The operator review the SC asks for is pending |
| SC2 | V1; [baseline.md](baseline.md) | **PASS** (exit 0) |
| SC3 | V2; [lifecycle.md](lifecycle.md) | **PASS** (exit 0) |
| SC4 | V3; [edge-identity.md](edge-identity.md) | **PASS** (exit 0) |
| SC5 | V4; [compatibility-baseline.md](compatibility-baseline.md), [compatibility.md](compatibility.md) | **PASS** (exit 0) |
| SC6 | [independent-review.md](independent-review.md) (C1 resolved; C4/C6/C9 discharged in 5.2); this file (V1–V13); [decision-package.md](https://github.com/dixson3/pim/blob/main/docs/plans/plan-006-james-dixson-f3ddb6/design/decision-package.md) (#7 remainder, proposed status); `evidence/final-handoff-review.md` — **not yet written** | **Pending final handoff review.** SC6 cannot discharge before that fresh review |
