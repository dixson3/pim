# P7a worker prompt: expose the PIM EDN document API through the Node and Python bindings (pim-pan.10)

You are the **P7a implementation worker**, launched through acpx by the Opus plan-controller `pim-edn-plan-controller`. The controller supervises you synchronously, reviews your diff, runs its own checks and owns all bookkeeping. Work in `/Users/james/workspace/dixson3/pim` (branch `main`), and read `AGENTS.md` first.

**Why this bead exists.** The controller split this bead out of the P7/P8 scope. Momotron integration (P7) depends on an accepted process profile (B-5/B-6), which needs an operator decision. Exposing the document API through the bindings is needed for any outcome of that decision:

- **P7:** B-7's recommended path is the native Python binding.
- **P8:** binding examples.

So this bead proceeds independently.

**Inherited working tree.** It is uncommitted by design; do not reset, stage or commit. It holds the P1–P5 source; see `evidence/P1.md` … `evidence/P5.md`, especially the P3/P4/P5 API summaries. `.pi/` is unrelated; leave it alone. Build on the tree. Fix earlier defects only minimally, and only if they block you, then report them separately.

## Required reading

- `contracts.md`: §D surface mapping (the "Amendments" table), C3.8 (nothing executes on load), C10 and C11.
- `evidence/P3.md` (P8 binding gap: "JSON-args table plus regenerated `.d.ts`/pydantic models"), `evidence/P4.md` and `evidence/P5.md`.
- The binding architecture:
  - `crates/pim-node/src/facade.rs` and `facade/verbs.rs`: the binding-neutral JSON facade `Pim`, shared by napi and pyo3;
  - `crates/pim-node/src/binding.rs`, `index.d.ts` and `package.json`;
  - `crates/pim-py/src/lib.rs`, `python/pim/__init__.py`, `models.py` and `scripts/`;
  - the tests in both crates;
  - `scripts/binding-parity.sh`;
  - ADR 0010 and ADR 0012.
- The issue **#47 / `pim-mmz`** low-level facade drops unknown keys. Do **not** route document operations through the lossy low-level `Facade`. Use the `Pim` envelope mirror or a new document entry point with strict argument decoding. Unknown argument keys must be refused (`invalid_args`), never dropped.

## Deliverable

1. **A binding-neutral JSON entry point** for the document operations. It lives in the shared facade layer, so that napi and pyo3 stay thin, and it calls the existing `pim_app::document` functions. Do not reimplement any semantics.
   - Each operation is `doc(op, args_json) -> data JSON`, mirroring `pim --json doc …` exactly.
   - The `data` shapes must equal the CLI `--json` `data` shapes.
   - Errors must use the same envelope code, `document_code`, `rule` and `diagnostics` mapping as the CLI (`document::surface`).
   - Operations: `validate`, `instantiate`, `show`, `ready`, `claim`, `close`, `reopen`, `set`, `update`, `edit`, `export`, `freeze`, `restore`, the `--frozen` variants, `app-compile` and `app-export`.
   - Arguments are a strict JSON-args table per operation; unknown keys are refused. Paths are given explicitly. Document content may be passed as a path or as bytes/string where the CLI reads a file; choose one consistent rule and document it.
   - Nothing launches a subprocess (C3.8).
2. **napi:** a `doc(op, argsJson)` method, or typed wrappers, plus an updated `index.d.ts`. Rebuild the native module with the crate's existing build script.
3. **pyo3:** a `doc(op, args_json)` method, plus Python-level convenience wrappers in `python/pim/__init__.py`. Regenerate models only if the existing generator covers the new shapes; otherwise use plain dict returns and record that.
4. **Parity:** extend `scripts/binding-parity.sh`, or add a sibling doc-parity script with the same masking approach, so that this sequence produces identical `data`/`error` streams across CLI, Node and Python:
   1. instantiate F-01
   2. ready
   3. claim
   4. a second claim, which conflicts
   5. close
   6. ready
   7. update with an unchanged definition (a no-op)
   8. export
   9. freeze
   10. `--frozen` ready
   11. restore twice (`already_restored`)
   12. app-compile

## Tests and validation (report exit statuses and counts)

- New Rust tests on the shared entry point: strict args, error mapping, and equality with the CLI data.
- Node tests and Python tests (`uv run` only), each run with the crate's existing test commands.
- Run the parity script and report its result.
- `cargo fmt --check` on the changed crates.
- `cargo clippy --workspace --all-targets -- -D warnings`
- `cargo test -p pim-node -p pim-py -p pim-app -p pim-cli` (or the crates' documented equivalents)
- `cargo build --workspace`

## Ownership and prohibitions

- **You may edit:** `crates/pim-node/**` (including the `index.d.ts` and the built `.node` the build script produces), `crates/pim-py/**`, `scripts/binding-parity.sh` or a new sibling script, and `crates/pim-app/**` (only for small shared plumbing).
- **Do not:**
  - change document semantics, `pim-core`, the persistence formats or `apps/*.toml`;
  - fix #47's low-level `Facade` (out of scope; just avoid it);
  - publish packages, push, or run `npm publish` / `pip upload`;
  - run `git add` or commit;
  - touch bookkeeping files;
  - launch agents;
  - start any long-running background command and then end your turn. Run everything in the foreground.
- **Not in this bead:** process semantics (P6), and Momotron changes (P7).

## Return format

1. Files changed.
2. The binding API: operation names, the args table and the path/bytes rule.
3. Commands, exit statuses and counts, including the parity result.
4. Interpretations, gaps, and notes for P7/P8.
