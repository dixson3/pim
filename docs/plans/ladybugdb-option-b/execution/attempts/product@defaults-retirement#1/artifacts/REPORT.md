# defaults-retirement #1 — report

Checkout: `/Users/james/workspace/dixson3/pim-ladybugdb-option-b`. Nothing was committed or staged. No real store was touched.
Native engine: `release:LadybugDB/ladybug/v0.22.3`, storage 49, `lbug =0.22.3`, aarch64-apple-darwin, rustc 1.100.0.

## Outcome: FAILED

The `measured-final-workloads` check (`bash scripts/bench-ladybug.sh`) fails, exit 1. This is a
real product defect, not a harness problem. The other two packet checks pass.

The benchmark replays the identical 10k-node / 20k-edge history from the captured baseline.
With the product's default engine configuration (64 MiB buffer pool), the store cannot finish
it. The first 500-label command fails with:

> commit outcome unknown … Transaction committed successfully, but the post-commit checkpoint
> failed … The buffer pool is full and no memory could be freed!

Under the contract, an inability to bound memory blocks acceptance, so this result must not be
reported as a pass.

## What was delivered (all in the working tree)

### Defaults switched
`crates/pim-app/src/store.rs` (`resolve_uri`): store resolution is `--store`, then
`.pim/pim.toml`, then an implicit LadybugDB store:
- inside Git, `<git-common-dir>/pim/store`, shared by all linked worktrees;
- outside Git, `<cwd>/.pim/store`.

Explicit and configured `git:` stays Git. Git-first discovery, the `.pim/pim.db` fallback and
the `Discovery::Legacy` policy are removed.

Refusals return `unsupported` with guidance and leave the store unchanged. They cover:
- explicit, configured and implicit SQLite stores, whether absent, zero-byte or legacy;
- an implicit Git journal that already holds history.

In the CLI, an app verb whose store resolution is refused now reports that refusal instead of
`invalid_args` "no such verb".

### SQLite retired
- `crates/pim-sqlite` is deleted and dropped from the workspace and `Cargo.lock`.
- `rusqlite` is gone from every shipped crate.
- `pim-app` replaces `Opened::Sqlite` with `Opened::Reference(Store<Box<dyn Journal + Send>>)`
  and adds `Context::with_reference`, for oracle use only; `pim-core` gains
  `impl Journal for Box<J>`.
- The SQLite `process run` write path is removed.
- `frozen::sqlite` is removed; a legacy SQLite frozen file is now refused unchanged.
- `pim-node` and `pim-py` refuse `sqlite:` locators.

### Historical evidence kept
- The SQLite journal source moved verbatim into the non-published harness as
  `pim_regression::legacy_sqlite`. Its tests moved to `pim-regression/tests/legacy_sqlite_*.rs`;
  all pass, and check-h0's backends selector now runs them.
- The H0 SQLite library cells still run, via `Context::with_reference`.
- Four product-surface SQLite cells (`I1|G1|P1.main/sqlite/cli/reopen`,
  `RF.main/sqlite/rust-facade/suite`) cannot be evaluated without forging evidence. A closed
  registry (`pim-regression/src/retired.rs`) reports them `not-run` with a fixed reason. Only
  that exact record validates, and a profile that selects one still cannot certify.
- The CLI negative controls and one adversarial probe were retargeted to the identical Git CLI
  cells.
- The corpus (`tests/regression`) is unchanged.

### Tests ported, none weakened
- pim-cli tests use a sandbox (`tests/support`) with private owner runtime/state directories
  and a short idle timeout. Seeding uses native sessions.
- pim-app, pim-node and pim-py tests moved to LadybugDB or explicit Git, plus refusal tests.
- `document_p4.rs` was deleted: SQLite frozen-store oracle; its 24 scenarios were already ported
  to `ladybug_documents`.
- pim-owner: serve `--idle-timeout-ms` now also reads `PIM_OWNER_IDLE_TIMEOUT_MS` (clap `env`).

### New check target
`pim-regression/tests/defaults_retirement.rs` passes 6/6. It covers:
- `cargo metadata --locked` dependency closure: no shipped crate links rusqlite,
  libsqlite3-sys or pim-sqlite; only pim-regression (never published) uses rusqlite;
- a source scan for SQLite crate names;
- the real, freshly built `pim`: default routing outside and inside Git (linked worktree shared
  store), explicit Git, every SQLite refusal with byte-unchanged trees, a SQLite frozen file,
  and Git-history non-abandonment.

Mutation check: removing the SQLite refusals makes the target fail.

### Measurement harness
- `scripts/bench-ladybug.sh` and `pim-regression` bin `pim-ladybug-bench`. They use the
  identical seed and generator, and continue the RNG so the appended history is identical.
- Fixture parity is checked against the baseline: iotas, nodes, live edges, ready/blocked
  counts and appended iotas.
- Stores b and c are built by importing a's events in one transaction.
- Measured: owner RPC, three independent owners, and in-process idle RSS.
- `scripts/bench-ladybug/compare.py` compares against a verbatim copy of the captured
  baseline, `baseline-sqlite.json` (source sha256 recorded).

### Documentation
- ADRs:
  - ADR 0006: Amendment 1, covering the decision, limits and measurements, including the
    blocking finding.
  - ADR 0005: Amendment 1, the GraphRead query surface.
  - ADR 0001: Amendment 1, journal and graph in one transaction.
  - ADR 0012: note on store resolution.
  - ADR index updated.
- README: storage, store resolution and owner, layout, and a new platforms/install section.
- PIM EDN docs (operations via the template plus a regenerated walkthrough, roles and
  persistence, limits, process profile, README, reference, format transition), the skill, and
  the pim-node/pim-py READMEs and `.d.ts`.
- Scripts: `binding-parity.sh` now uses explicit Git on all three sides, `harness-smoke.sh`
  isolates owners, and `check-ladybug-packages.sh` uses a legacy file with no SQLite library.
- `docs/overview`: a new working-tree storage block, the freeze block rewritten, and drift
  acknowledgements for earlier steps' pinned files. Re-pinned and rendered with the source
  repo's newer renderer through a temporary symlink root; no Incubator files changed.
  `--check` PASS; `test_overview.py` 255 checks pass.

## Checks (receipts in `receipts/`)

| check | result |
| :-- | :-- |
| default-routing-and-no-sqlite: `cargo test --locked -p pim-regression --test defaults_retirement` | **pass** 6/6 (`check-default-routing-and-no-sqlite.log`) |
| measured-final-workloads: `bash scripts/bench-ladybug.sh` | **FAIL** exit 1 after 1,322 s; generate-a fails at the labels phase (`check-measured-final-workloads.log`, `bench-ladybug-default/`) |
| complete-workspace: `cargo test --workspace --locked` | 789 passed. Four failures, all `surface_smoke` `PIM_REGRESSION_*` env precondition (the baseline-triaged case); that target passes under check-h0 (`check-complete-workspace.log`) |
| `scripts/check-h0.sh all` | **PASS**. Bootstrap exit 0, 89/93 mandatory evaluated (the 4 retired cells are not-run); certify current-format-safety refuses (1) as required; safe-opening-identity certifies (0); adversarial PASS (`check-h0-all.log`, `h0/`) |
| clippy `-D warnings` (workspace, all targets), fmt `--check` | clean |
| PIM EDN walkthrough | identical results on LadybugDB; only timestamps and locators differ |

Not run in this step: the binding parity script, the installed-package check, pytest (wheels
were not rebuilt) and Linux x86_64. Their scripts and tests were updated, not executed.

## Measurements

The default configuration fails. The bench measured the other configurations below; the
full table is in `bench-ladybug-pool512/summary.md` and ADR 0006.

| configuration | outcome |
| :-- | :-- |
| default (64 MiB pool, default checkpoint) | Failed at labels after about 22 min. Edge batches slowed superlinearly: 2.7 s per batch at first, 16 s per batch by batch 180. Late-stage samples were dominated by auto-checkpoints. |
| 64 MiB pool, 1 GiB checkpoint threshold (experiment) | The edge phase stayed linear, about 2.6 s per batch. The run then failed at labels inside the transaction with the same buffer-pool exhaustion. |
| 512 MiB pool (characterisation; not the default) | Completed in 862 s, against 3.1 s for the baseline. Parity held exactly (42,000 iotas, 10,000 nodes, 20,000 edges, 3,919/5,118 ready/blocked, 42,250 after appends). |

The 512 MiB run shared the machine with the official run. Its results, relative to the
SQLite baseline:

| operation | LadybugDB | SQLite baseline |
| :-- | --: | --: |
| point read | 6.0 ms (in-process), 7.5 ms (owner) | 0.11 µs |
| adjacency read | 1.2 ms | 0.35 µs |
| readiness | 74 s (in-process), 91 s (owner) | 10.6 ms |
| rebuild | 6.8 s | 74 ms |
| verify | 0.41 s | – |
| import of 42k events | 12.7 s | – |
| single-mutation command | 28–45 ms | about 10 ms |

| resource | LadybugDB | SQLite baseline |
| :-- | --: | --: |
| owner RPC round trip (p50) | 7.4 ms | – |
| owner cold start + connect | 0.82 s | – |
| one owner, RSS | 91 MB idle / 162 MB active | – |
| three owners, RSS | 255 MB idle / 407 MB active | – |
| three in-process stores, idle RSS | 373 MB | 242 MB |
| store on disk | 92.6 MB | 16.7 MB |

## Residual risks and operator decisions

1. **Blocking: memory bound versus command size.** The default 64 MiB buffer pool cannot hold
   the working set of a 500-mutation command on a 10k/20k store. With the default policy the
   failure surfaces as `commit_unknown` after a durable commit. The fix needs an operator
   decision, for example one of:
   - a pool size per store;
   - command/batch limits;
   - a checkpoint policy, which the store crate exposes no setting for today;
   - a change to the record-rewrite write path.

   This step did not retune the product silently.
2. **Blocking-scale performance regression.** The native per-statement read cost makes
   full-namespace readiness about 7,000× slower and history writes about 300× slower.
   Correctness parity holds.
3. Platforms: macOS arm64 and Linux x86_64 (emulated only), Unix IPC only, as in earlier steps.
4. The four H0 product-surface SQLite cells are retired, not evaluated, so `h0-bootstrap`
   profile certification cannot pass.
5. Legacy-format guidance points to a pim release that can still read SQLite. No in-tree
   SQLite export path remains.
6. The CLI test sandbox leaves small `/tmp/pimt-<pid>` owner directories per test binary run.
   Those created here were removed.
7. Not updated:
   - `docs/architecture.md` and ADR 0010, which still mention pim-sqlite; they are historical
     records;
   - `docs/pim-edn/examples/bindings.out`, which was not regenerated.

## Overview disposition

Updated. `docs/overview` now describes the LadybugDB default, per-store owners, the SQLite
retirement and the blocking measured limit as working-tree (uncommitted checkout) behaviour.
The freeze block now says frozen stores are LadybugDB stores. The "History is the source of
truth" block now says SQLite and Git were the options at the baseline. Drift acknowledgements
were added for pinned files changed by earlier steps.

## Files

- `defaults-retirement.patch`: diff from the pre-step snapshot of the checkout; sha256 in
  `.sha256`.
- `changed-files.txt`: 129 paths.
