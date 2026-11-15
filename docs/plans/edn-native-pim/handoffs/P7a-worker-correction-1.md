# P7a correction 1 (controller, after independent review)

The independent reviewer will accept P7a once **finding 1 (major)** is fixed. Please fix findings 1–7 in this same pass. Ownership rules are unchanged: work in the foreground only, make no commits, and touch no bookkeeping.

1. **Major: Node `opts` drops unknown keys** (`binding.rs:304-314, 345-350`).
   - Take `opts` as a JSON value and decode it with `DocOpts` (`deny_unknown_fields`), the same way pyo3 does. A misspelled key must raise `invalid_args`.
   - Add a test on the napi path, or on the shared decode that napi now uses. Also update `index.d.ts`.
2. **Python kwargs silently overwrite `args`** (`__init__.py:117-121`). After the `_`→`-` mapping, a kwarg that collides with a key already in `args` must raise `PimError("invalid_args", …)`. Add a test.
3. **`cwd` makes relative paths come back absolute** (`doc.rs:184-191, 316-332`). Either keep returned paths exactly as the CLI prints them when run from `cwd` (preferred), or document the absolutisation. In both cases, add a parity step that passes a relative path with `cwd` set and runs the CLI inside that directory.
4. **Clap error messages are truncated** (`doc.rs:304-308`). Keep the useful content: the names of missing or unexpected arguments. Document that clap-level wording is not byte-identical to the CLI, while `code` and exit code are.
5. **Python errors lack an exit code.** Add `exit_code` to `PimError`, pass it from Rust, include it in `__reduce__`, and test it.
6. **The parity script would pass if every side failed the same way** (`doc-parity.sh:249-261`). Assert that every step except `claim.conflict` has `data`. Fail when step counts differ.
7. **Nit.** Add a unit test asserting that no `doc` subcommand has a positional id equal to an option long name.

Then re-run and report, with exit statuses and counts:

- `cargo fmt --check` on the changed crates
- `cargo clippy --workspace --all-targets -- -D warnings`
- `cargo test -p pim-node -p pim-py -p pim-app -p pim-cli`
- `npm --prefix crates/pim-node run build`
- `uv run --with maturin --with pydantic --with pytest pytest crates/pim-py/tests`
- `scripts/doc-parity.sh`
- `scripts/binding-parity.sh`
- `cargo build --workspace`

Keep the report concise.
