# P7a independent review: document API through the Node and Python bindings (pim-pan.10)

You are an **independent, read-only reviewer**, launched through acpx by the plan controller. The implementation worker is idle.

## What to review

The P7a changes in `/Users/james/workspace/dixson3/pim`:

- `crates/pim-node/src/facade/doc.rs`, plus the `facade.rs`, `lib.rs`, `binding.rs`, `Cargo.toml`, `index.d.ts` and `README.md` changes;
- `crates/pim-node/tests/doc_facade.rs`;
- `crates/pim-py/src/lib.rs`, `python/pim/__init__.py`, `tests/test_doc.py` and `README.md`;
- `scripts/doc-parity.sh`.

The brief the worker followed is `docs/plans/edn-native-pim/handoffs/P7a-bindings-worker.md`. Accepted earlier work is in `evidence/P3.md` (the §D mapping), `evidence/P4.md` and `evidence/P5.md`.

## Rules

- Read-only. Put scratch files only under `/tmp/pim-edn-controller-3137c65e/P7a/review/`.
- You may run the repository tests, `scripts/doc-parity.sh` and `scripts/binding-parity.sh`.
- Use `uv run` for any Python.
- Do not launch agents.

## Challenge

1. **Strict arguments.** Can any unknown, mistyped or ambiguous key be silently dropped or reinterpreted? Look especially at:
   - building an argv for clap from JSON (injection of extra flags, values beginning with `-`, embedded `=`);
   - positional ordering;
   - repeated options;
   - `null` handling.
2. **Same semantics as the CLI.** Are `data` and errors (`code`, `document_code`, `rule`, `diagnostics`, exit code) identical to the CLI's? Is anything reimplemented? Does anything route through the lossy #47 `Facade`?
3. **Safety.**
   - No subprocess is ever spawned.
   - The `cwd` and path resolution cannot escape intent.
   - The GIL release is sound.
   - Node and Python error objects carry the details.
4. **Parity script.** Does the masking hide real differences? Is it meaningful (13 steps)? Does `binding-parity.sh` still pass?
5. **Boundaries.** No semantic change to `pim-app`/`pim-document`, no publishing, and the new `clap` dependency in `pim-node` is acceptable.

## Output

List findings, most severe first. For each finding give:

- severity: blocker, major, minor or nit;
- file:line;
- a reproduction;
- a suggested fix.

Then state what you confirmed, and end with a one-line verdict. Do not pad.
