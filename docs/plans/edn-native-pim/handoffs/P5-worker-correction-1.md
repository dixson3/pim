# P5 correction 1 (controller, after independent review)

The independent reviewer accepted P5 with no blockers or majors. I verified 489 passing tests, plus clean clippy and fmt. Please make the following fixes. Ownership rules are unchanged, and nothing should run in the background past the end of your turn.

1. **`app-compile` human output (`doccmd.rs:456`).** Human stdout must be exactly the canonical TOML bytes, so that `pim doc app-compile X.edn > out.toml` hashes to the reported `app_hash`. Send the hash line to stderr. Add a CLI test that hashes stdout and compares it with the reported `app_hash`.
2. **`import_app` provenance (`appdef.rs:97,128`).** `ImportedApp.source_sha256` must report the value actually **stored** on the `appspec` node, as `Option<String>` (and/or a `source_recorded: bool`). Document the first-source-wins rule on `import_spec_with` and `AppCatalog::add_app_definition`. Add tests for the dedup case.
3. **Layering of `validate`.** Document in `pim_document::validate` and `AppCatalog::add_app_definition` that they check AppSpec structure only, and that front-end builtin checks belong to `pim_app::document::validate`. Make sure the CLI and the `pim_app` entry points always use the full check.
4. **Locate compile-time spec errors where cheaply possible (`appdef.rs:727,1013`).** Map section+index → declaration span while reading. When a `from_toml`/`check_spec` error names a kind, label-set, edge-type or command, anchor the diagnostic on that declaration; otherwise fall back to the `app` form. Export-side `nonrepresentable_value` may remain unlocated.
5. **`nonrepresentable_value` field path (`appdef.rs:1019`).** Move the field path out of `alias` and into `message`/`form` (keep `alias` for source aliases, per §D). Update the test.
6. **Pinning test.** Add a CLI check showing that `pim doc --app-file v2.edn ready inst.edn`, which passes a catalog, still uses the pinned v1 app.

Then re-run and report, with exit statuses and counts:

- `cargo fmt` on the changed crates with `--check`
- `cargo clippy --workspace --all-targets -- -D warnings`
- `cargo test -p pim-document -p pim-app -p pim-cli -p pim-core`
- `cargo build --workspace`

Keep the report concise.
