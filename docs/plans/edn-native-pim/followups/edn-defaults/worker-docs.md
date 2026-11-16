# pim-68y docs turn: document the EDN bundled defaults

You may now edit documentation. The code is done and was reviewed; do not change code in this turn unless a doc example exposes a real bug, and if so, report it and stop.

## 1. `README.md` (root)

- Fix `README.md:87` and `:91`, which still cite or import the deleted `apps/*.toml`.
- State that the shipped apps are authored in `apps/*.app.edn` and compiled to canonical AppSpec TOML, which is what gets stored and hashed.
- Mention that explicit TOML input still works, for example via `apps/compat/`.

## 2. `docs/pim-edn/`

In `reference.md`, `operations.md` (edit the template `examples/operations.md.in` and regenerate), `format-transition.md`, `process-profile.md`, `limits.md`, and the example scripts and their outputs:

- **Bundled source.** Describe each bundled file, `apps/{issue,guidance,provenance,process,_config}.app.edn`, and its role. `_config` covers metadata storage and binding rules; it is not a schema for every AppSpec field.
- **Default source switch.** EDN is now the bundled default source. Stored and runtime identity is unchanged: canonical compiled TOML, hashed by exact bytes. The EDN source hash is recorded as `edn_source_sha256`.
- **Hash change.** Give the old and new hash for each app:

  | App | Old (raw TOML) | New (canonical compiled TOML) |
  | :-- | :-- | :-- |
  | issue | `6756aa8d…` | `bc4ad215…` |
  | guidance | `5a9e4a8c…` | `dadb6903…` |
  | provenance | `0ea5031f…` | `b8117069…` |
  | process | `35123b87…` | `c306a45c…` |

  Use full hashes taken from actual output. Then state:
  - existing stores and instances keep their stored bytes and are never rebound;
  - definitions pinned to an old hash need `--app-file apps/compat/X.toml`;
  - a refused `init` writes nothing.
- **Regeneration and validation.** Document `pim doc app-export apps/compat/X.toml --out apps/X.app.edn` and `pim doc app-compile apps/X.app.edn`, plus the tests that enforce typed equality and fixpoints.
- **Format transition.** In `format-transition.md`, update the C13 row: TOML is retained as an explicit and compatibility input, and EDN is the bundled default.
- **Examples.** Re-run the walkthrough and bindings examples so that outputs and hashes are real. Regenerate `operations.md`, and check that a second regeneration is byte-identical.

## 3. `skills/pim/SKILL.md`

Make a minimal, accurate update if it mentions shipped app files or hashes.

## 4. `docs/overview/`

The source map (`docs/overview/source-map.json`) pins:

- `apps/issue.toml` and `apps/provenance.toml` as baseline (git revision) sources;
- `apps/process.toml` as a working-tree source.

All three have moved to `apps/compat/`, so `render.mjs --check` will fail when it reads the working tree.

- Update the source map honestly and minimally:
  - the baseline excerpts can stay as baseline text, with the working-tree path drift acknowledged as a move to `apps/compat/`, if the renderer supports that;
  - otherwise point at the moved path, with a clear note;
  - point the process working-tree source at `apps/process.app.edn` (or `apps/compat/process.toml`), and choose ranges that end on clean boundaries.
- If the renderer needs a small extension (for example a `moved_to` field), make it, with a test in `test_overview.py`. Document it in the prototype README.
- Add or adjust **one** overview block in the PIM EDN tab saying that bundled apps are authored in EDN and stored as canonical TOML, using the working-tree status label.
- Keep the draft-status boundaries: AppSpec-as-graph and `_schema` remain proposals.
- You may run `--pin`, `--render` and `--check` yourself. Report **exactly** which pinned sources changed and why; the controller will inspect the `sources.json` diff.

## Validation

- Link check across the changed docs.
- `render_operations.py`, run twice, identical.
- Overview: `render.mjs --check` passes, and `uv run Incubator/authoring-tools/prototype/test_overview.py` passes.
- Report the walkthrough and bindings exit statuses.

Do not commit, and do not edit plan bookkeeping (`docs/plans/**`).

Reply with:
- the files changed;
- the pinned sources that changed;
- the command results.
