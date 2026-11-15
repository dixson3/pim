# P4 worker prompt: freeze and resume PIM EDN instances through durable journals (pim-pan.5)

You are the **P4 implementation worker**, launched through acpx by the Opus plan-controller `pim-edn-plan-controller`. The controller supervises you synchronously, reviews your diff, runs its own checks and owns all bookkeeping. Work in `/Users/james/workspace/dixson3/pim` (branch `main`). Read `AGENTS.md` first.

**Inherited working tree (uncommitted by design; do not reset, stage or commit):**

- P1–P3 source: `crates/pim-document/**`, the `pim-app` document modules and `doccmd`, `pim-cli` `doc` wiring, and the tests and fixtures.
- See `evidence/P1.md`, `evidence/P2.md` and `evidence/P3.md` for the exact files and APIs.
- `.pi/` is unrelated; leave it alone.

Build on this tree and do not rewrite earlier phases. Fix a defect from P1–P3 minimally, and only if it blocks P4. Report any such fix separately.

## Required reading

- `docs/plans/edn-native-pim/plan.md` (P4), `evidence/P3.md` (the P4 handoff), and `contracts.md`. These parts are normative:
  - **C7.5**: after freeze, SQLite is the authority and the source file is byte-unchanged.
  - **C9.6**: all namespaces of one instance are restored in one SQLite transaction.
  - **C10.5**: a SQLite write transaction spans catch-up replay → validate → append, through a new `pim-sqlite` API. Git is a parity consumer only.
  - **C11.2**: restore is a separate operation that appends verbatim iotas through a backend API and never uses `Store::apply`.
  - **C11.3**: the full check order, including **step 10** destination comparison.
  - **C11.4** and **C11.5**:
    - empty destination → restore;
    - identical set → `already_restored` (no write);
    - shared stamp with different content → `restore_conflict`;
    - otherwise non-empty → `destination_not_empty`;
    - on any error, the destination is unchanged.
  - **K-10**, **K-11**, **K-15**, and **B-1** / **B-10**, as decided below.
- `fixture-matrix.md`: every `ready-P4` row. That is F-01 P4, O-10 to O-18, and G-18 for its P4 part.
- `crates/pim-sqlite/src/lib.rs`: schema, `Journal` impl, `open_existing` / `create_new` safe-open rules, and the strict decode at `:371`. `crates/pim-git/` sync/replay. `docs/regression/current-format-contract.md` and `coverage.md`. `scripts/check-h0.sh`, which owns a disposable temp root and accepts no store destination.

## Controller decisions for P4 (ordinary choices within accepted architecture; recorded in the plan log)

- **B-1, durable instance metadata.**
  - **Do not** add a new `_config` kind, change the built-in config spec, or add SQLite tables or columns.
  - Store the instance metadata as **optional props on the existing `_config` `binding` node** written at instantiate time:
    - `document_instance_id`
    - `document_definition_id`
    - `document_semantic_sha256`
    - `document_source_sha256`
    - `document_source`
  - The built-in `binding` kind already admits extra props, and existing folds ignore them.
  - Instance export reads the header metadata from these props, so a SQLite-frozen instance re-exports the same header without a sidecar.
  - This changes the `_config` binding iota content of new instances. Update the P2/P3 tests and the S-02 golden file **deliberately**, and explain each change.
  - If you find that existing code rejects or misreads extra binding props, **stop and report**. Do not change `config_spec`.
- **B-10, float decode drift.** First **measure**:
  - Write a test that freezes an instance containing hard floats (the K-15 examples, e.g. `1.0715660391465826e-75`, plus G-18-style seeded values) to SQLite, reopens it, and compares canonical bytes, digests and ids.
  - If drift reproduces through `SqliteJournal` decode (`serde_json::from_str`, `lib.rs:371`), fix it by enabling serde_json's `float_roundtrip` feature in the workspace dependency. This is a decode-accuracy defect fix: no stored bytes change.
  - Then run the regression evidence below.
  - Do not change any wire or storage format.

## Deliverable

1. **`pim-sqlite` APIs**, additive. Existing open, append and replay behaviour stays unchanged.
   - **(a) Verbatim restore.** Append a validated, ordered iota set for one or more namespaces in **one transaction**. Apply the C11.5 destination comparison inside the same transaction:
     - `already_restored` → no write;
     - `restore_conflict` / `destination_not_empty` → rollback, destination byte-unchanged.
   - **(b) Write transaction.** `BEGIN IMMEDIATE` spanning catch-up replay → validate → append, so separate handles over one file serialize correctly (C10.5).
   - Respect the existing safe-open rules: restore only into a file created through the existing creation path or an existing valid store, never an arbitrary path.
2. **`pim-app` glue.**
   - `freeze(instance or instance file, sqlite_path)`: restores verbatim into a new or empty SQLite store.
   - `restore(instance_doc, sqlite_path)`: the C11 check order with destination states.
   - Open a frozen store and operate on it through existing app dispatch (`claim`/`close`/`ready`), using the write transaction. A new writer uses a new replica, and lamport stays above the restored maximum.
   - Re-export a frozen instance to `.edn` (`export_instance` from a SQLite-backed instance), with exact iota equality.
   - A reusable `export_definition` stays distinct from an instance export.
   - CLI: extend `pim doc` minimally (for example `pim doc freeze <inst.edn> <db>`, `pim doc restore`, `pim doc export --from-sqlite <db>`), consistent with P3 conventions. Record the exact spelling.
3. **Git parity consumer.** Where shared serialization is touched, show that the restored iotas replay identically through the existing Git journal (for example by appending them to a temporary Git journal through its existing public path and comparing the projection and ids). Do not build a Git document-store feature.

## Tests (deterministic; exact codes and bytes)

- **F-01 P4 row.** Run memory → SQLite freeze → reopen → export `.edn` → reload, and check:
  - exact iota equality (canonical bytes and `at`);
  - the same ids, actors, app binding, metadata header and ready set;
  - after a subsequent claim on the frozen store, lamport is above the maximum and the writer has a new replica.
- **O-10 to O-18**, each asserting its single expected code. Assert byte-unchanged destinations where the row requires it.
- **The B-10 drift test**: before and after, if the fix is applied.
- **Concurrent SQLite writers.** Two handles or processes claiming the same task: exactly one succeeds.
- **Crash or interrupt.** Interrupt during restore (for example an injected error before commit). The destination must be unchanged.

## Validation you must run and report

- `cargo fmt` on the changed crates with `--check`. The `pim-regression` drift is a known baseline.
- `cargo clippy --workspace --all-targets -- -D warnings`
- `cargo test -p pim-document -p pim-app -p pim-cli -p pim-sqlite -p pim-git -p pim-core`
- If you enable `float_roundtrip`: `scripts/check-h0.sh all`. It uses only its own temp root. Report pass/fail and any pre-existing expected-defect controls verbatim.
- `cargo build --workspace`

## Ownership and prohibitions

- **You may edit:**
  - `crates/pim-sqlite/**`, additive APIs only;
  - `crates/pim-app/**`, `crates/pim-document/**`, `crates/pim-cli/**`;
  - the root `Cargo.toml` (only for the serde_json feature, if justified by measurement), and the resulting `Cargo.lock`;
  - tests.
- **You may not edit:**
  - `pim-core`, the `pim-git` storage format, or persistence formats;
  - the built-in `_config` spec;
  - any real store. Use only temp dirs.
- **Do not** `git add`, commit, stash, reset or push. Do not update beads, plan, log, handoffs or evidence. Do not launch agents.
- **Out of scope:**
  - `:app-definition` (P5);
  - process execution, or shipping a process app (P6);
  - Momotron (P7).

## Return format

1. Files changed.
2. API and CLI summary for P5.
3. Commands, exit statuses and counts, including `check-h0.sh` if run.
4. Coverage table of the `ready-P4` rows.
5. B-1 and B-10 outcomes (measured drift before and after; golden changes).
6. Interpretations, residual gaps and P5 notes.
