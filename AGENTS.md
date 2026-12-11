# PIM repository guide

PIM is a Rust workspace with CLI, Node and Python clients. Read `README.md` for the build commands and `docs/adr/` for current design decisions.

- Put shared app behavior in `crates/pim-app`. Exercise it through the supported clients when changing the public contract.
- Preserve graph identity, provenance, journal replay and safe opening of current-format stores. Use temporary stores for tests.
- Keep the shipped app definitions, command help, tutorials and architecture records aligned with observable behavior. Use Archify for new explanatory diagrams.
- At each ADR acceptance, amendment or code-hydration milestone, review the [PIM overview maintenance contract](docs/overview/README.md). Record the affected claims and diagrams or the reason the reader needs no change.
- Run Python checks and helpers with `uv run`.
- Attribute new modules to James Dixson (`dixson3`), MIT.
