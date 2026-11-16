# pim-68y: wording fix (documentation only)

The reviewer approved the change. One wording nit is left to fix.

"A refused init writes nothing" overstates what happens. In a fresh directory that falls back to the default SQLite store, opening the store creates an empty `.pim/pim.db` before the refusal. HEAD behaves the same way. What a refused `init` does guarantee is that it writes no journal entries, imports no spec and does not change `.pim/pim.toml` or any binding.

Correct the wording wherever this claim appears. Search `skills/pim/SKILL.md`, `docs/pim-edn/*` (including the template `examples/operations.md.in`, then regenerate `operations.md`), `apps/README.md`, `README.md`, and the docs and doc comments in `crates/pim-app/src/init.rs`.

- Do not change behaviour.
- If `docs/overview` content says the same thing, fix it there too and report it. Do not re-pin; the controller handles that.

Then:
- run `render_operations.py` twice and confirm the output is identical;
- run a link check;
- run `cargo test -p pim-app --lib` if you touched a doc comment;
- run `node Incubator/authoring-tools/prototype/render.mjs --check` and report the result.

Report concisely. Do not commit.
