---
type: Evidence
okf_spec: OKF-PLAN
description: Issue 1.1 pre-fix baseline. The new safe-open matrix fails 19 of 27 tests for semantic reasons on published production code; H0 records D17/D21/D22 as measured defects; frozen integrity is 363/16 with no mismatches.
---
# Issue 1.1 baseline (pre-fix)

## Revision and sources

- Execute branch `plan-013-james-dixson-079bc7-execute` is cut from published `60c1e5dacb1eb1971dd438306edd25eb89db540f`. Baseline commit `217a5491b8ab0ff7ad12d3174792f0c14ccfb337` adds only `crates/pim-sqlite/tests/safe_open.rs`.
- Production source is byte-identical to the published base. SHA-256 values:

| File | SHA-256 |
| :-- | :-- |
| `crates/pim-sqlite/src/lib.rs` | `7a99ca8b93294734f90cd64324def89cc3c5b186783d331be3a8a2df5235e991` |
| `crates/pim-sqlite/src/shape.rs` | `2e72f4e4448f72cb6cb01a89ed3a1b7583a7d36cb21659ef5af3fffc83cca962` |
| `crates/pim-app/src/store.rs` | `3c45a1014a2ffd03537ffe2030ec65b6df484272dda7917e8fc6ee6301e93730` |
| `crates/pim-core/src/model.rs` | `c688f01800f484b87593d40fa34e7d1c4ce11d10a3a6c97734d53bbe9bc0215f` |
| `crates/pim-git/src/lib.rs` | `cc58c1347c1f0931944f0a85a122f46f01b76db42164993e1add39e9bfebbacd` |
| `crates/pim-sqlite/tests/safe_open.rs` (new test) | `bd1df31ac79992b4faf9609d8db7d978a729744eae7dbff1b9b7c8c28b4fab46` |

- Every store was an owned temporary directory. Build roots: `/tmp/pim-p013-target` for the matrix and `/tmp/pim-p013-h0base` for H0. No operator data or beads were used as input.

## Production matrix: `cargo test --locked -p pim-sqlite --test safe_open`

Receipt: `assets/validation/baseline/safe_open-red.log`. Result: exit 101, **27 run, 8 passed, 19 failed**, 0 filtered.

The matrix compiles on published code because it uses only the long-standing public API. Each refusal case compares the **whole directory** (main DB and every sidecar) byte-for-byte, before the open and after all handles are dropped. All 19 failure messages are semantic; none is a setup, compile or selection error.

| Test | Observed published behaviour (the defect) |
| :-- | :-- |
| zero_byte_existing_file_is_refused_not_adopted | 0-byte file **adopted**, grew to 24576 B (#18 / C1) |
| schema_empty_sqlite_file_is_refused | schema-empty DB adopted, 8192→24576 B |
| foreign_populated_database_is_refused | foreign DB adopted, 8192→28672 B |
| metadata_only_store_without_journal_is_refused | journal table created, 12288→24576 B |
| d18_valid_writer_then_metadata_removal_is_refused_without_restamp | **D18 repro:** valid-writer store with its version row removed is admitted and restamped |
| missing_meta_table_is_refused | meta table recreated and stamped |
| duplicate_version_rows_are_refused | equal and conflicting duplicates admitted (first row read) |
| malformed_and_unsupported_version_values_are_refused_unchanged | e.g. NULL refused only **after** protected bytes changed (#17) |
| malformed_required_structures_are_refused_unchanged | e.g. renamed journal admitted, journal and index recreated |
| missing_performance_index_is_admitted_and_not_recreated | index recreated on existing admission (C2) |
| live_writer_sidecars_are_refused_as_unsupported | second writable handle admitted on live WAL state |
| committed_wal_without_shm / with_shm / backfilled_wal | refused for version 999 **after** WAL/SHM membership changed |
| leftover_shm_only_is_unsupported_and_preserved | SHM deleted by the open/close |
| hot_rollback_journal_is_unsupported_and_preserved | hot journal **recovered and deleted**; DB shrank from 331776 to 32768 B |
| unknown_op_variant_is_refused_before_any_mutation | refused at decode only after the DELETE→WAL conversion changed bytes |
| unknown_typed_op_field_is_refused_through_real_open_without_mutation | unknown field **admitted** and dropped (combined 1.2 + 2.1 case) |
| unknown_field_in_second_namespace_is_refused | admitted; the second namespace was not validated |

Expected-green controls passing on published code (8): absent-path creation and reopen; an absent parent not created; memory; clean WAL reopen with no main change and no leftover sidecars; clean DELETE store admitted with its projection intact; multi-namespace reopen in both modes; harmless extra table and column; non-SQLite bytes refused unchanged.

Known limits: integer storage class for `schema_version` cannot be produced under the required TEXT-affinity column, so it is covered only through the loose-schema cases. Hostile pathname replacement is not exercised; C3 says it is not certified.

## H0 pre-fix: `bash scripts/check-h0.sh all`

Receipts: `assets/validation/baseline/check-h0-all.log`, `h0-receipts/` and `bootstrap-report.json` (SHA-256 `59b213680e0259c63fbf3fd74cc81b2b04c4680e0daf378a66b2d5e22e3ece8d`).

- Exit 0: `check-h0 all: PASS`. Selectors: 260 tests passed, 0 failed.
- Run: code revision `217a549`, corpus digest `7a0ec1f8…8e43`, manifest `0856bb97…2a31`.
- Totals: 103 cells, 92 mandatory, 92 evaluated, 0 setup errors, 0 expectation mismatches. Semantic counts: 87 shipped-pass, 3 measured-defect, 3 accepted-unimplemented, 2 unsupported, 8 not-run.
- `D17.main/sqlite/library/admission` is a measured defect, with expectation match. The open refused version 999, but `target_unchanged=false`: the header went from rollback to WAL.
- `D21.main/sqlite/library/decode` is a measured defect: `refused=false`, `identity_preserved=false`. Stored target `8c0e0eb7…9ca751`, derived after decode `ba510de6…dc3e6`; `x_future` was dropped.
- `D22.main/git/library/recovery` is a measured defect: the WAL is intact with 3 iotas, but replay failed.
- `D18.main/none/library/record` is still the current not-run record. Its live companion is the production test above until issue 3.1 adds the H0 cell.
- `certify --profile current-format-safety` exit 1 lists D17, D21 and D22. Adversarial run: PASS, every forgery exit 2. Negative controls: 21 recorded.

## Frozen integrity

`uv run assets/validation/integrity.py <root>` exit 0 for both the primary root and the execute worktree. Frozen files: **363 checked, 0 mismatches**. Plan-012 direct-delivery receipts: **16 checked, 0 mismatches**. Outputs: `integrity-primary.json` and `integrity-worktree.json`.
