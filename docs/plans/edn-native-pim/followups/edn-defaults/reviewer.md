# pim-68y independent scoped review: bundled EDN AppSpecs as defaults

You are an **independent, read-only reviewer**, launched through acpx by the plan controller. The worker is idle.

## What to review

The uncommitted pim-68y change in `/Users/james/workspace/dixson3/pim`, against HEAD:

- `apps/*.app.edn`, `apps/_config.app.edn`, `apps/README.md`, and `apps/compat/*.toml` (moved there from `apps/*.toml`);
- `crates/pim-cli/apps/*.toml` (deleted);
- `crates/pim-document/src/bundled.rs`, plus changes to `vocab.rs` and `lib.rs`;
- `crates/pim-app/src/{init,config,app,context}.rs`;
- `crates/pim-regression/src/result.rs`;
- `crates/pim-rules-probe`;
- test changes across the crates;
- `tests/regression/{gen-corpus.py, check-oracle-mapping.py, manifest.json, oracles/I1.json, G1.json, P1.json}`.

The worker's brief is `docs/plans/edn-native-pim/followups/edn-defaults/worker.md`.

## Operator intent

EDN becomes the bundled authoring source and default input for issue, guidance, provenance, process and the internal `_config` app. The runtime and persistence model does not change: the EDN compiles to canonical AppSpec TOML, which is stored and hashed by exact bytes. TOML stays supported as an explicit input.

Out of scope, and must not appear: AppSpec-as-graph, `_schema`, and any new semantics.

## Rules

- Read-only.
- Scratch files go only under `/tmp/pim-edn-controller-3137c65e/edn-defaults/review/`, with `CARGO_TARGET_DIR` set there.
- Use temporary stores only. Never touch real stores, `.pi/`, or Momotron.
- Use `uv run` for Python.
- Do not launch agents.

## Challenge

1. **Source-authority switch.** Is EDN really the only authoritative bundled source? Are any TOML files still silently authoritative anywhere: `pim-rules-probe`, `pim-core` tests, formula, the bindings, `crates/pim-cli`? Are the compat TOMLs clearly fixtures? Would deleting `crates/pim-cli/apps` break packaging (for example a `cargo package` include list)?
2. **Every shipped loader.** `SHIPPED`/`shipped()`, `spec_text`, `init`, `pim app import`, `AppCatalog::embedded`, `config_spec()`, document instantiate and resolution, bindings, and the regression harness. Are they all consistent? Can two paths give different TOML or hashes for the same app?
3. **`_config` bootstrap.** Is the AppSpec identical to the old `CONFIG_SPEC_TOML`, with typed equality? Is bootstrap order sound (the `_config` spec is needed to read `_config`)? Are there panic or caching risks? Does any existing store or journal depend on the config spec's text or hash?
4. **App hash and store safety.**
   - Old-hash stores and instances must reload and operate. They must never be rewritten or silently rebound.
   - A pin mismatch is refused in both directions.
   - Repeated `init` behaves correctly. Note the worker's remark that a conflicting `init` leaves an unbound imported appspec as pre-existing behaviour; verify that this is truly unchanged from HEAD.
   - The P1 instance fixtures, the S-02 golden, frozen stores, and the old F-01/F-04 instance documents carrying `6756…` all still load.
5. **Regression oracles.**
   - Is re-pinning I1, G1 and P1 to the new fresh-init hashes legitimate? (They pin hashes produced by a fresh shipped `init`.)
   - Is the `result.rs` replay-exact change correct, comparing expected digests from the stream's stored bytes?
   - Is the new "re-pinned" rule in `check-oracle-mapping.py` sound, or could it mask a real oracle change?
   - Was any failing oracle erased or weakened?
6. **Equivalence.** For all five EDN files, is there typed AppSpec equality against the previous inputs, plus canonical fixpoints? Are the tests meaningful, rather than just updated expected values?
7. **Lost information.** The canonical EDN drops the TOML design comments and MIT attribution, which now survive only in `apps/compat/`. Assess whether this is acceptable and whether it is documented.

## Output

List findings, most severe first. For each finding give:

- severity (blocker, major, minor or nit);
- file:line;
- a reproduction;
- a suggested fix.

Then list what you confirmed, and end with a one-line verdict.
