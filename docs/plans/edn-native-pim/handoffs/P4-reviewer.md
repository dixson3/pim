# P4 independent review: freeze, restore and resume through durable journals (pim-pan.5)

You are an **independent, read-only reviewer**, launched through acpx by the plan controller. The implementation worker is idle.

## What to review

The P4 changes in `/Users/james/workspace/dixson3/pim`:

- `crates/pim-sqlite/src/restore.rs`
- `crates/pim-sqlite/src/lib.rs` and `src/admission.rs` (diff)
- `crates/pim-sqlite/tests/{restore_tx,b10_float_roundtrip}.rs`
- `crates/pim-app/src/document/frozen.rs`
- `crates/pim-app/tests/document_p4.rs`
- the `doccmd.rs` `freeze`, `restore` and `--frozen` additions, and the `doc_cli` P4 tests
- the root `Cargo.toml` change: `serde_json` `float_roundtrip` (B-10)

P1–P3 are already accepted (`evidence/P1.md` through `evidence/P3.md`).

## Rules

- **Read-only.** Scratch work goes only under `/tmp/pim-edn-controller-3137c65e/P4/review/`, using `CARGO_TARGET_DIR` there.
- Running the repository tests and the built `pim` binary against scratch files there is allowed.
- Never point anything at a real store.
- Do not launch agents.
- The worker's H0 output is at `/tmp/pim-edn-controller-3137c65e/P4/h0-all.txt`.

## Normative references

- `contracts.md`: C7.5, C9.6, C10.5, C11.2–C11.5, the "Amendments recorded during execution" section, and K-10/K-11/K-15.
- `fixture-matrix.md`: the `ready-P4` rows, F-01 P4 and O-10..O-18.
- `plan.md`: the P4 acceptance.
- `handoffs/P4-worker.md`.

## Challenge

1. **Safe-open and current-format safety.**
   - Do `restore`, `create_new` and `open_existing_waiting` weaken any existing admission rule (D17/D18/D21)?
   - Can the retry loop mask a real refusal, or cause a mutation?
   - Is the `Journal` refactor behaviour-preserving?
2. **Atomicity.**
   - Is a restore truly one transaction?
   - Is the destination byte-unchanged on every error path?
   - Does the C11.5 comparison happen inside the same transaction?
   - Does an interrupted restore into a new path leave junk? The worker reports that an empty, valid store can remain. Is that acceptable?
3. **Write transaction (C10.5).**
   - Is catch-up replay → validate → append under `BEGIN IMMEDIATE` correct?
   - Is the savepoint-in-append design sound?
   - Can two writers both succeed?
   - Is the `DbBusy` mapping right?
   - Does anything bypass it?
4. **Exactness.**
   - Are the restored iotas verbatim, with no re-stamping?
   - Do F-01 SQLite exports match the memory export byte for byte?
   - Does the header lineage survive?
   - Is the Git parity check meaningful?
5. **B-10.**
   - Is enabling `float_roundtrip` workspace-wide a pure decode-accuracy change?
   - Could it alter any canonical output, id or existing regression expectation?
   - Does the H0 output support "no regression"? Check that the expected-defect controls still behave as before.
6. **Acceptance.** Is any `ready-P4` row missing or weakly asserted?
7. **Boundaries.**
   - No storage-format or schema change.
   - No `config_spec` change.
   - No `pim-core` change.

## Output

Report findings, most severe first. For each finding give:

- severity: blocker, major, minor or nit;
- file:line;
- a reproduction;
- the clause it breaks;
- a suggested fix.

Then list what you confirmed, and give a one-line verdict. Do not pad.
