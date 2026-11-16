# P8 docs update: C8.6 `pim doc format` is now implemented

C8.6 canonical definition export is now implemented and has been independently reviewed. Reviewer verdict: "accept C8.6; every finding is resolved".

Implementation summary (see the source for details):
- **Library:** `pim_document::format_definition(bytes, &AppCatalog)` and `print_definition(&Definition)`.
- **CLI:** `pim doc format DEFINITION [--out FILE]`.
  - Writes to stdout by default.
  - `--out` creates a new file only. It is written atomically (temp file plus hard link), and an existing path is refused with `destination_not_empty` (exit 4). A missing parent directory gives `not_found` (exit 3).
  - The source file is never modified.
  - Accepts `--app-file`. `--frozen` is refused.
- **Bindings:** `doc("format", {file, out?})` on the shared facade, Node, and Python `doc_format`.
- **Layout:**
  - Header key order is `:format :version :role :id :doc`. Then `(namespace NS {:app N[ :app_hash H]})`.
  - Declarations are in §L.3 order within each scope: nodes, then labels, then edges, then refs.
  - One declaration per line, two spaces of indentation per level.
  - Values use C1.8 printing, with keys sorted; simple keys print as keywords and others as strings.
  - Forms are always generic (`node`/`edge`/`label`/`ref`). The one exception is the bound app's scope form (`process`).
  - Inside a scope, references to members of that scope use local aliases; everything else uses qualified aliases.
  - The file ends with exactly one newline.
- **Guards:**
  - The output is compiled again before it is returned. The semantic hash, `:id` and `:doc` must match the input, otherwise the result is `nonrepresentable_value` and nothing is output.
  - Wrong roles and malformed input give the existing exact diagnostics.
  - No instance, store, journal or lock is created.
  - A crash during `--out` can leave a `.<name>.fmt-tmp-*` file behind.

## Update the docs (documentation only, no code)

1. **`docs/pim-edn/reference.md`:** describe canonical formatting (C8.6) and its layout rules. Make clear that no-op read/write and localized `edit` remain byte-preserving, and that comments and layout are discarded only by `format`.
2. **`docs/pim-edn/operations.md`:**
   - Edit the template `examples/operations.md.in`.
   - Add a `format` row to the command table.
   - Add a real `pim doc format` example to `examples/walkthrough.sh`: stdout, `--out`, and refusal of an existing `--out`.
   - Regenerate the walkthrough and `operations.md` with real output.
   - Add a `doc_format` example to `bindings.sh`, if that script is how the binding examples are produced, and re-run it.
3. **`docs/pim-edn/limits.md`:**
   - Move "No canonical reformatting of a definition file" into the "Resolved during the plan" table, dated 2026-11-15, noting that it was resolved by the C8.6 correction.
   - Add the residual: a crash during `format --out` can leave a `.fmt-tmp-` leftover.
4. **`skills/pim/SKILL.md` and `README.md`:** mention `pim doc format` wherever they list the `doc` subcommands.

## Do not edit

- `docs/plans/**`
- `docs/overview/**`
- `contracts.md`
- the evidence files

The controller handles all of those and re-pins the overview itself.

## Validation

Re-run and report:
- the walkthrough and bindings scripts;
- `render_operations.py`, checking that it is byte-identical on a second run;
- a link check over `docs/pim-edn`.

No commits, no agents. Report concisely.
