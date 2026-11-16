# Scoped review of C8.6 canonical definition export (`pim doc format`), pim-pan.9

You are an **independent, read-only reviewer** launched through acpx by the plan controller. The worker is idle.

**Scope.** Review only the C8.6 change in `/Users/james/workspace/dixson3/pim`:

- `crates/pim-document/src/format.rs` (new) and its `lib.rs` export
- `crates/pim-document/tests/format.rs` and `tests/format/*` (fixtures and goldens)
- the `doccmd.rs` `Format` subcommand and `document/file.rs` `write_new_atomic`
- the `persist.rs` helper reuse
- the `pim-cli` help text and `doc_cli` tests
- the `pim-node` facade, binding, `index.d.ts` and test
- the `pim-py` `doc_format` and its test
- `scripts/doc-parity.sh` format steps

Requirements and brief: `docs/plans/edn-native-pim/contracts.md` C8.6 / §L.3 / §L.5 / C1.8a-b / §G / C12, and `handoffs/P8-canonical-worker.md`.

**Rules.**

- Read-only.
- Put scratch files only under `/tmp/pim-edn-controller-3137c65e/P8-canonical/review/`, and set `CARGO_TARGET_DIR` there.
- You may run the tests and the built `pim` binary on scratch copies.
- Use only `uv run` for Python.
- Do not launch agents.

**Challenge.**

1. **Semantic fidelity.** Does `format` ever change meaning? Check namespace, app and pin, aliases and qualified references inside and outside a scope, labels, refs (all kinds and roles), edge direction, props, nested values, awkward keys, string escapes and multiline strings, integer versus float, `-0.0`, i64 bounds, large floats. The round-trip check refuses on hash mismatch; can a mismatch slip past the semantic hash (anything the hash does not cover)?
2. **Canonical form.** Is the output §L.3 ordered with the C8.6 layout (two-space indentation, one declaration per line)? Is it idempotent? Do semantically equal inputs with different order, comments, shorthand and generic forms give identical bytes? Is the "always generic forms, except the process scope" rule sound for every app, including the process app and edge cases such as an edge declared inside a scope that references outside nodes?
3. **Safety.**
   - No instance, store, journal or lock is created.
   - The source is never modified.
   - `--out` never overwrites and is atomic (temp file plus hard link). Check symlinks, the source path used as `--out`, a missing parent directory, and a crash or interrupt.
   - Wrong roles and malformed input give the existing exact diagnostics, with no partial output.
4. **No regressions.**
   - No-op read/write stays byte-preserving.
   - Localised `edit` is unchanged.
   - The `export --definition` output is unchanged after the helper refactor.
5. **Parity.** CLI, facade, Node and Python agree, including on invalid role and invalid option. Is the `<clap>` masking in doc-parity too broad?

**Output.** List findings, most severe first. For each give severity (blocker, major, minor or nit), file:line, a repro, and a fix. Then list what you confirmed, and end with a one-line verdict.
