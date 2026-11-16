# pim-68y worker prompt: bundled EDN AppSpecs as the defaults

You are a fresh **implementation worker**, launched through acpx by the Opus plan-controller `pim-edn-plan-controller`. The controller supervises you synchronously, reviews your diff, runs its own checks and owns all bookkeeping (beads, plan, log, handoffs, evidence).

- Work in `/Users/james/workspace/dixson3/pim` on branch `main`.
- Read `AGENTS.md` first.

## State

- The earlier implementation is committed: PIM `189d39f` and `1088f9c`, Momotron `296cc44` on `pim-edn-p7`.
- **All new changes stay uncommitted.** Do not stage, commit, reset, push or merge.
- Do not touch `.pi/` or Momotron. Do not mutate any real user store; use temporary directories only.
- Use `uv` only for Python.

The parent coordinator has already generated four **untracked** canonical EDN files, which you are to adopt:

- `apps/issue.app.edn`
- `apps/guidance.app.edn`
- `apps/provenance.app.edn`
- `apps/process.app.edn`

They came from `pim doc app-export apps/X.toml --out apps/X.app.edn`. Inspect and validate them, and do not discard them.

There are also four empty `apps/*.app.edn.lock` files, left behind by that export. You may delete them; they are byproducts.

The untracked `.clj-kondo/` and `.lsp/` directories under `apps/`, `crates/pim-document/tests/appdef/` and `docs/pim-edn/examples/` are editor state, not yours. Leave them alone and do not depend on them.

## Operator instruction

The operator asked: "can we use the EDN versions over the TOML versions?" Make EDN the **bundled authoring source and default input** for all five built-in apps:

- the four public apps: `issue`, `guidance`, `provenance`, `process`;
- the internal `_config` app (`crates/pim-app/src/config.rs:56-83`, `CONFIG_SPEC_TOML` / `config_spec()`, with kinds `appspec`, `binding`, `settings`, `namespace`). Its EDN must compile to the **same AppSpec**. Describe it as the metadata storage and binding rules, not as a schema for every AppSpec field.

Keep the runtime and persistence model unchanged:

- An EDN app definition compiles, using the existing code, to canonical AppSpec TOML.
- That TOML is what gets imported and stored, and it is hashed by its exact bytes (ADR 0012).
- **Out of scope:** AppSpec-as-graph, `_schema`, dynamic admission, views and forms, Lisp evaluation, and any new app semantics. Those remain draft proposals and must not be invented or activated.

## Requirements

1. **One authoritative set of bundled EDN files.** These are the four `apps/*.app.edn` files plus a new `_config` EDN.
   - Choose the layout from how embedding actually works today:
     - `crates/pim-app/src/init.rs:22-35` embeds from `crates/pim-cli/apps/*.toml`;
     - `crates/pim-document/src/vocab.rs:31-34` embeds from `apps/*.toml`;
     - `crates/pim-rules-probe/src/lib.rs:35` embeds `apps/provenance.toml`.
   - Prefer embedding from a single location. If packaging genuinely requires a copy, add a test that the copies are byte-equal.
   - Name the files clearly. Add a short `apps/README.md` explaining which files are authoritative and how to regenerate or validate them.
2. **Every shipped loader resolves the EDN defaults.** Update every consumer consistently: `SHIPPED` / `shipped()`, `spec_text`, `init`, `pim app import` / list of shipped apps, the `pim-document` `EMBEDDED_APPS` / `AppCatalog::embedded`, `config_spec()`, the bindings, and anything else you find (search `SHIPPED`, `shipped(`, `EMBEDDED_APPS`, `config_spec`, `include_str!`).
   - Do not just rename files while still embedding TOML.
   - Compile the trusted bundled data once, caching it (for example with `OnceLock`). Report failures as clear invariant panics or errors, and back them with tests.
   - Avoid dependency cycles. `pim-app` already depends on `pim-document`; check `pim-document` → `pim-core` for `_config` before relying on it.
   - Callers that need the TOML text, such as `import_spec` and `stamp`, get the **compiled canonical TOML**.
3. **What becomes of the TOML files.**
   - Explicit external TOML input stays supported: `pim app import X.toml`, `--app-file X.toml`, `AppSpec::from_toml`.
   - Retained TOML files must be clearly labelled as compatibility or regression fixtures, never a second authoritative definition. One option is to move or rename them, for example `apps/compat/*.toml` or a `tests` fixture location.
   - Keep any TOML that a historical regression oracle, the formula code or `pim-rules-probe` legitimately needs, and label it accordingly.
4. **Identity and store safety.**
   - New shipped hashes are `blake2b-256(canonical compiled TOML)`. These differ from the historical raw-TOML hashes; the issue app, for example, was `6756aa8d…`.
   - Existing stores, instances and journals carry their own stored AppSpec bytes and hashes. Those remain authoritative when reopening:
     - never rewrite them, weaken hash checks, or silently rebind;
     - existing current-format instance files and stores, including those pinned to the old raw hash, must still reload and operate.
   - Pay particular attention to the regression corpus (`tests/regression/oracles/I1.json`, `tests/regression/streams/pxx-valid.jsonl`, `tests/regression/gen-corpus.py`) and to `crates/pim-regression/src/{loader,adapter,result}.rs`.
     - Preserve the meaning of the oracles. If an oracle encodes a stored historical hash, it stays.
     - If a harness compares against `shipped()`, decide deliberately whether it should compare against the historical bytes it stored. Report every change to a regression fixture and give the reason.
     - Do not erase or weaken failing oracles.
   - Test these cases:
     - repeated `init` on an existing store;
     - an explicit hash mismatch is refused (`--app NAME@oldhash` against the new default, and the reverse);
     - an old-hash instance or store still reloads.
   - Update test pins of the shipped hash deliberately, and list them. Prefer computing the expected hash from the compiled EDN over hardcoding a new constant.
5. **Equivalence tests.** `crates/pim-document/tests/appdef.rs` currently covers three apps.
   - Extend it so that **all five** bundled EDN files are checked: typed `AppSpec` equality against the previous TOML input (`AppSpec::from_toml` of the retained or compat TOML, or for `_config` the old `CONFIG_SPEC_TOML` text kept as a test fixture), plus canonical fixpoints and hashes.
   - When checking exact canonical bytes, use library output or file-to-file export. CLI stdout adds one trailing newline compared with `--out`.
   - Verify `_config` produces exactly the same AppSpec as before.
6. **Surfaces to verify.**
   - Fresh `pim init --app X` for each of the four public apps.
   - Internal `_config` bootstrap.
   - Document `instantiate` and its operations (F-01; process runs on F-04).
   - Explicit EDN `--app-file` input and retained TOML `--app-file` input.
   - `pim app import`.
   - The affected binding paths, through the parity scripts.

## Validation (report exit statuses and counts)

Run all of these in the foreground:

- `cargo fmt --check` on the changed crates. `--all` already fails on pre-existing `pim-regression` drift; do not "fix" unrelated formatting. If you edit a `pim-regression` file, keep your own lines formatted and report it.
- `cargo clippy --workspace --all-targets -- -D warnings`
- `cargo test --no-fail-fast --workspace --exclude pim-regression`
- The Python tests: `uv run --with maturin --with pydantic --with pytest pytest crates/pim-py/tests`
- `npm --prefix crates/pim-node run build`
- `scripts/doc-parity.sh` and `scripts/binding-parity.sh`
- `scripts/check-h0.sh all`, because shipped hashes change. Report the bootstrap summary, any mismatch, and whether the expected-defect controls hold.
- `cargo build --workspace`

## Ownership

- **You may edit:** `apps/**`, `crates/**` (including `pim-regression` and its fixtures only where the shipped-source switch requires it, with justification), `tests/regression/**` (only with explicit justification), and `scripts/*.sh`.
- **Do not edit:** `docs/**`. The controller will hand the documentation to you, or to a separate turn, afterwards.
- **No agents.**

## Return format

1. Files changed, plus any files moved or deleted.
2. The chosen layout and the authority model.
3. Every loader updated.
4. Hash behaviour: old versus new hash for each app, the regression fixtures touched and why, and the store-safety tests.
5. Commands, with exit statuses and counts, including H0.
6. Interpretations and residual gaps.
