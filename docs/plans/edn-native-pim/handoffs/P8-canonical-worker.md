# P8 correction: implement C8.6 canonical definition export (`pim doc format`), pim-pan.9

You are a fresh **implementation worker**, launched through acpx by the Opus plan-controller `pim-edn-plan-controller`. The controller supervises you synchronously, reviews your diff, runs its own checks and owns all bookkeeping. Work in `/Users/james/workspace/dixson3/pim` (branch `main`), and read `AGENTS.md` first.

## Inherited tree

The P1–P8 source is uncommitted by design. Do not reset, stage or commit it. Leave `.pi/` and the Momotron worktree alone. Build on what is there.

## Requirement (accepted contract, currently unimplemented)

`docs/plans/edn-native-pim/contracts.md` C8.6:

> canonical export is explicit only (`format`/`export --canonical`), using C1.8 value printing, §L.3 declaration order, two-space indentation and one declaration per line, never applied implicitly. A no-op read/write keeps bytes exactly (C2.2).

Also relevant: §G (grammar), §L.3 (canonical order), §L.5 (semantic form/hash), C1.8a/b (exact number text), C3 (generic, app-derived and alias forms), and C12 (the `process` scope form).

Today, a caller who has only a definition file cannot canonicalize it. `DocCommand::Export` in `crates/pim-app/src/doccmd.rs` accepts instances only, and `document::export_definition` takes a snapshot of a runtime instance.

## Deliverable

1. **Library (`pim-document`).** Add a function such as `format_definition(bytes, &AppCatalog) -> Result<Vec<u8>, Vec<Diagnostic>>`.
   - Compile and resolve the definition using the existing path and diagnostics.
   - Emit canonical **Lispy EDN declarations** from the resolved `Definition`. Do **not** serialize the semantic JSON object as the authoring format.
   - Reuse the existing EDN value printer (C1.8a) and the export code wherever possible.
   - Output layout:
     - the `(pim {…header…}` envelope, keeping `:id` and `:doc` if present;
     - a `(namespace NS {:app NAME[ :app_hash H if pinned]}` form;
     - declarations in §L.3 order, one per line, indented two spaces per nesting level.
   - Preserve:
     - namespace, app binding and pin;
     - aliases and references;
     - labels and refs;
     - every property value, including integer versus float, `-0.0`, nested maps and vectors, and awkward string keys;
     - process scope (`(process ALIAS PROPS? …)` with its elements and flows).
   - Choose deterministically between shorthand forms (the issue alias table, app-derived forms) and generic `node`/`edge` forms. Document the rule.
   - Never route floats through `serde_json` text parsing.
   - Comments and layout are dropped **only** by this operation.
   - It must not instantiate anything, create a store or journal, or have side effects.
   - Wrong roles and malformed input produce the existing exact diagnostics: `role_mismatch` for `:instance` and `:app-definition`, plus the syntax, profile and resolution codes.
2. **CLI.** `pim doc format DEF [--out F]`.
   - Writes to stdout by default.
   - With `--out`, writes a **new** file only; an existing path is refused with `conflict`/`destination_not_empty` or similar, using an existing code. Write atomically (temp then rename, no clobber).
   - The source file is never modified.
   - Accepts `--app-file` like the other `doc` verbs.
   - Update `pim doc --help` so its summary lists every subcommand. It is currently stale and is missing `freeze`, `restore`, `app-*` and `run-*`.
3. **Bindings.**
   - Add `format` to the shared `doc()` facade (`crates/pim-node/src/facade/doc.rs`, with strict args).
   - Add napi typings (rebuild `index.d.ts`).
   - Add a Python wrapper `doc_format`.
   - Extend `scripts/doc-parity.sh` with format steps, including an invalid-role case and an invalid-option case.

## Tests (deterministic)

- **Semantic preservation.** `semantic_hash(input) == semantic_hash(format(input))` for:
  - F-01, F-02 and F-03, which must all format to **byte-identical** output since they are semantically equal;
  - F-04, the process definition;
  - the Momotron-style EDN fixtures if they are in reach under PIM tests;
  - a fixture with labels, refs, awkward keys, nested values and exact numbers (`1.0`, `-0.0`, `5e-324`, `i64::MIN`, large ints).
- **Idempotence.** `format(format(x)) == format(x)`.
- **Layout.** A golden file checks indentation, one declaration per line, and §L.3 order.
- **Refusals.** Instance role, app-definition role, malformed input and unresolved app each give their exact code, with no output file created.
- **CLI file handling.** Stdout output; `--out` creates a new file; `--out` refuses an existing file and leaves it unchanged; the source bytes are unchanged; no store, lock or temp file is left behind.
- **Regressions.** Existing no-op read/write and the localized `edit` behaviour stay byte-preserving.
- **Facade, Node and Python.** Tests for the new operation.

## Validation (report exit statuses and counts)

- `cargo fmt --check` on the changed crates. `--all` fails only on the existing `pim-regression` drift; do not touch `pim-regression`.
- `cargo clippy --workspace --all-targets -- -D warnings`
- `cargo test -p pim-document -p pim-app -p pim-cli -p pim-node -p pim-py`
- The Python tests (`uv run --with maturin --with pydantic --with pytest pytest crates/pim-py/tests`).
- `npm --prefix crates/pim-node run build`
- `scripts/doc-parity.sh` and `scripts/binding-parity.sh`
- `cargo build --workspace`

Run everything in the foreground, and never end your turn while a command is still running.

## Ownership and prohibitions

- **You may edit:** `crates/pim-document/**`, `crates/pim-app/**`, `crates/pim-cli/**`, `crates/pim-node/**`, `crates/pim-py/**` and `scripts/doc-parity.sh`.
- **Do not edit:**
  - `docs/` — the controller handles documentation afterwards, or will ask you to.
  - `pim-core`, persistence formats or `pim-regression`.
- **Do not:**
  - commit;
  - edit bookkeeping;
  - launch agents.

## Return format

1. Files changed.
2. API, CLI and binding spelling.
3. The canonical layout rules, including the choice between shorthand and generic forms.
4. Commands, with exit statuses and counts.
5. A coverage table against the acceptance list above.
6. Interpretations and residual gaps.
