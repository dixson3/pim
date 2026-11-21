# pim-py

Python binding for pim: pyo3 0.30 + maturin, with pydantic v2 models generated from pim-core's
`schemars` JSON schema. Plan-001 Issue 6.3 (`Store`); plan-005 Epic 3 (`Pim`, over `pim-app`);
plan `ladybugdb-option-b` (LadybugDB memory and owner-served persistent stores, bundled owner,
installable wheel).

## Stores and the bundled owner (plan `ladybugdb-option-b`)

| locator | mode |
|---|---|
| `ladybug:DIR` (high-level `Pim`), or a directory path / `ladybug:DIR` (low-level store) | persistent LadybugDB store, always reached through its **per-store owner** process (private Unix socket, protocol v1). Several handles, processes and the CLI share one owner per store; each handle has its own writer replica and actor; reads are current (owner-coherent). |
| `ladybug-memory:` (`Pim`), `":memory:"` (low-level) | memory-only LadybugDB store owned by the handle; no owner, no durability. |
| `git:PATH` | the Git journal (reference backend; run writes refused). |
| `sqlite:PATH` | **retired**: refused `[unsupported]` unchanged, as is a SQLite file given as a LadybugDB path; nothing is created. |

**Owner distribution (one strategy for Node and Python).** The installed package carries the
owner executable `pim-owner` and `pim-owner.manifest.json` (SHA-256 + reported identity) next to
its native library. Before opening a persistent store the binding locates that directory from
its own loaded library (never `PATH`, the environment or a caller argument) and verifies: the
platform is a supported owner target; the manifest identity equals the binding's (pim version,
owner protocol, pinned engine `release:LadybugDB/ladybug/v0.22.3` / storage 49, target); the
executable's SHA-256 equals the manifest's; and the executable's own `pim-owner identity` report
matches. Only then is it auto-started (when no live owner serves the store). A missing owner or
manifest fails with `owner_unavailable`; a different checksum, version, protocol or engine with
`owner_mismatch` (currently surfaced as `[internal_error] … pim owner [<code>] …`). Nothing is
created at the store path in either case. `pim.native_identity()` / Node `nativeIdentity()` report the
linked engine, the library path + SHA-256 and the bundled owner's verification.

**Packages.** `uv run --no-project scripts/ladybug-packages/package.py` builds the local npm
tarball, abi3 wheel and CLI tarball plus `platform-native-manifest.json` (nothing is published);
`bash scripts/check-ladybug-packages.sh` installs them into isolated environments and runs the
multi-client / multi-store / failure / lifecycle check. Supported: macOS arm64 (>= 14.0; OpenSSL
bundled and relinked to `@loader_path`) and Linux x86_64 glibc (system OpenSSL 3); other targets
are refused (`package.py` exit 3; npm `EBADPLATFORM`; wheel platform tag).


The low-level API (kept for compatibility). It is an unvalidated raw path (as with #47): it bypasses
the app layer, so process run state (runs, occurrences, attempts and their links) written through it
is not guarded.

```python
from pim import Store
store = Store("/tmp/pim-store")                    # Store() = in-memory
nid = store.create("issue", {"title": "hello"})
store.apply([{"target": nid, "op": {"op": "label_add", "label": "mem"}}])   # atomic batch
node = store.get(nid)                              # pim.models.Node (pydantic v2) | None
store.query(kind="issue", label="mem")             # list[Node]
```

## `Pim`: the envelope mirror (plan-005)

```python
from pim import Pim, PimError
pim = Pim("ladybug:/tmp/pim-store", "work", actor="me", create=True)  # or "ladybug-memory:"; "" = discover
pim.init("/tmp", "issue")                                          # force=, by=; writes /tmp/.pim/pim.toml
node = pim.node_create({"kind": "task", "prop-str": ["title=hi"]})["node"]
pim.run("claim", {"id": node["id"]}, by="alice")                    # app verb: a [[commands]] row
pim.builtin("readiness", {"explain": True})                         # registry builtin
pim.node_list(open=True, limit=10)                                  # kwargs: prop_str= -> "prop-str"
```

`Pim(store, namespace=None, *, actor=None, raw=False, cwd=None, replica=None, create=False)`
opens a store over pim-app. Every method returns the `data` dict `pim --json` prints for the same
call; errors raise `pim.PimError(code, message)`.

- **Generic verbs**, one snake_case method each (`pim.VERBS`): `node_create`, `node_show`,
  `node_update`, `node_close`, `node_reopen`, `node_rm`, `node_list`, `edge_add`, `edge_rm`,
  `edge_list`, `label_add`, `label_rm`, `comment`, `ref_add`, `ref_list`, `app_bind`, `app_show`,
  `namespace_list`, plus `init(dir, app, *, force=False, by=None)` and `verb(name, args)`. Args are
  one dict whose keys are the CLI long names (`prop-str`, `to-namespace`) or the positional's id
  (`id`, `from`, `node`); repeatable flags are lists, switches are Python **bools**, unknown keys
  raise `PimError("invalid_args", ...)`.
- **`run(command, args=None, by=None)`** runs the bound app's `[[commands]]` row `command`.
  **`builtin(id, args=None)`** runs `readiness`, `gate.resolve` or `gate.show` honouring the bound
  spec's enablement and row `defaults`; disabled or unbound raises `invalid_args`, as the CLI
  does. Their `args` map is `str -> str | bool`: bools are coerced to `"true"` / `"false"`,
  absent = false (unless a row default pins it).
- The handle re-resolves namespace and app per call, so `init` / `app_bind` on an open handle take
  effect on the next call.
- CLI-only, no method: `sync`, `formula pour`, `prime`, `status`, `app import` / `export` /
  `list` / `unbind`, `namespace create` / `default`, `ref rm`.

Full method/flag table: `skills/pim/SKILL.md`, "Bindings".

## `doc`: PIM EDN documents (plan edn-native-pim P7a)

```python
import pim
o = {"actor": "me", "replica": "r1"}                   # also cwd=; all optional
pim.doc_instantiate("plan.edn", "run.edn", instance_id="i1", **o)
pim.doc_ready("run.edn")                               # {"ready": [...], "frontier": ...}
pim.doc_claim("run.edn", "research", **o)
pim.doc_set("run.edn", "decide", set_str=["owner=me"], **o)
pim.doc_freeze("run.edn", "run.db")
pim.doc_ready("run.db", frozen=True)                   # a frozen store
pim.doc("show", {"file": "run.edn", "alias": "decide"})  # the generic form
```

`pim.doc(op, args=None, /, *, actor=None, replica=None, cwd=None, **kwargs)` is a module function
(no store handle), with one wrapper per operation: `doc_validate`, `doc_instantiate`,
`doc_show`, `doc_ready`, `doc_claim`, `doc_close`, `doc_reopen`, `doc_set`, `doc_update`,
`doc_edit`, `doc_export`, `doc_format`, `doc_freeze`, `doc_restore`, `doc_app_compile`, `doc_app_export`, and
the process-run wrappers `doc_run_start`, `doc_run_ready`, `doc_run_show`, `doc_run_claim`,
`doc_run_complete` (`outputs=` mapping, `result=` any JSON value) and `doc_run_fail`.
Each returns the `data` dict that `pim --json doc <op>` prints, as a plain dict; no pydantic
model is generated for document shapes. Keyword arguments are merged into the arguments with `_` changed to `-` (a key given both ways is
`invalid_args`),
and `os.PathLike` values become strings. A failure raises `PimError(code, message, details, exit_code)`,
where `details` is the CLI envelope's `details` (`document_code`, `rule`, `diagnostics`). For
other errors `details` is `{}`.

| Operation | Positionals (keys) | Options (keys) |
| :-- | :-- | :-- |
| `validate` | `file` | |
| `instantiate` | `definition`, `out` | `instance-id`, `by` |
| `show` | `file`, `alias`? | `frozen` |
| `ready` | `file` | `frozen` |
| `claim`, `reopen` | `file`, `alias` | `by`, `expected-frontier`, `lock-timeout-ms`, `frozen` |
| `close` | `file`, `alias` | `reason`, `by`, `expected-frontier`, `lock-timeout-ms`, `frozen` |
| `set` | `file`, `alias` | `set[]`, `set-str[]`, `unset[]`, `add-label[]`, `rm-label[]`, `by`, `expected-frontier`, `lock-timeout-ms`, `frozen` |
| `update` | `file`, `definition` | `by`, `expected-frontier`, `lock-timeout-ms`, `frozen` |
| `edit` | `file`, `alias` | `set[]`, `set-str[]`, `unset[]`, `expected-sha256`, `lock-timeout-ms` |
| `export` | `file` | `definition` (bool), `out`, `frozen` |
| `format` | `file` | `out` |
| `freeze` | `file`, `db` | `lock-timeout-ms` |
| `restore` | `file`, `db` | |
| `app-compile` | `file` | |
| `app-export` | `file` | `out` |
| `run-start` | `file`, `process` | `by`, `expected-frontier`, `lock-timeout-ms`, `frozen` |
| `run-ready`, `run-show` | `file`, `run` | `frozen` |
| `run-claim` | `file`, `occurrence` | `by`, `expected-frontier`, `lock-timeout-ms`, `frozen` |
| `run-complete` | `file`, `occurrence` | `outputs`, `result`, `attempt`, `by`, `expected-frontier`, `lock-timeout-ms`, `frozen` |
| `run-fail` | `file`, `occurrence` | `reason`, `attempt`, `by`, `expected-frontier`, `lock-timeout-ms`, `frozen` |

Every operation also takes `app-file[]` (the CLI's global `--app-file`). `[]` marks a repeatable
option (a list); `frozen` and `definition` on `export` are bools; `lock-timeout-ms` is
a non-negative integer (or its string); everything else is a string; `null` = absent. Unknown keys
are `invalid_args` (never dropped), and so is `frozen` on an operation without a frozen form, as in
the CLI. **Paths, not bytes:** every document argument is a filesystem path, exactly where the CLI
reads or writes a file; a relative path resolves against the `cwd` option, else the process's
working directory, and returned paths come back as written (relative stays relative, as the CLI run
from `cwd` prints them). Options: `actor` (the CLI's `$PIM_ACTOR`), `replica` (`--replica`), `cwd`;
unknown option keys are `invalid_args`. Errors raised by clap itself (e.g. a non-numeric
`lock-timeout-ms`) keep clap's message, naming the argument, minus the usage lines. Their code and
exit code match the CLI, but the wording is not byte-identical.
The JSON args are parsed by the CLI's own clap definition and run through `doccmd::run`
(`src/facade/doc.rs`), so `data` and errors are the CLI's by construction; nothing launches a
process. Parity: `scripts/doc-parity.sh`.

**Process runs** (P6; an instance of a definition under the shipped `process` app): `run-start`
takes a process alias; `run-ready` / `run-show` a run id (or unique prefix); `run-claim`,
`run-complete` and `run-fail` an occurrence id or `RUN:ELEMENT-ALIAS`. `outputs` (a JSON object;
`route` drives a downstream exclusive gateway) and `result` take JSON text as a string, or any
other JSON value, which is serialized. `run-ready` is process activation, never dependency
readiness (`ready`, which the `process` app does not enable). PIM records what the caller
reports; nothing runs an agent, command or check.

## Errors

Errors: `pim.PimError` has `.code` / `.message` / `.details` (document errors; else `{}`) / `.exit_code` (the CLI's exit code) and `str()` = `[<code>] message` (codes =
pim-core `Error::code`); the low-level `Store` raises `ValueError("[invalid_args] ...")` for bad
input / app-spec violations, `pim.PimError` otherwise.

## Layout

| path | what |
| :-- | :-- |
| `src/lib.rs` | native module `pim._native` (cdylib): `Pim`, `Store` (JSON text in/out), `model_json_schema()`, `VERBS` |
| `python/pim/__init__.py` | typed wrapper: JSON <-> pydantic models |
| `python/pim/models.py` | **generated** pydantic v2 models (`Node`, `Edge`, `ExternalRef`, ...) |
| `schema/pim-model.schema.json` | **generated** JSON schema (schemars, draft 2020-12) the models are built from |
| `scripts/build_native.py` | `maturin build` + unpack the wheel into `<target>/pim-py/site` |
| `scripts/gen_models.py` | regenerate schema + models (datamodel-code-generator 0.86.0) |
| `tests/` | pytest; `conftest.py` builds the extension when `pim` is not importable |
| `docs/pydantic-ai-tool-interface.md` | one-page note on the pydantic-ai tool / memory interface (fetched) |

## Design decisions

- **JSON across the FFI boundary, models in Python.** The native layer reuses the binding-neutral
  JSON facade from `pim-node` (`pim_node::Facade`, depended on with `default-features = false`,
  so no napi). pydantic-core pins its own pyo3, so no pyo3 type is shared with pydantic (plan R6);
  the models are generated from the same Rust types that produce the JSON, and
  `tests/test_roundtrip.py::test_schema_is_current` fails if the committed schema drifts from
  the Rust types (re-run `uv run crates/pim-py/scripts/gen_models.py`).
- **abi3-py310**: one wheel (`cp310-abi3`) for every CPython >= 3.10 (pydantic-ai's floor). The
  same release wheel imported and round-tripped a node on CPython 3.10.19 and 3.14.8 (measured).
- **`extension-module` + `test = false`**: the cdylib does not link libpython, so it builds under
  plain `cargo build --workspace` (pyo3 adds `-undefined dynamic_lookup` on macOS), and no Rust test
  harness is built for it (it could not link). The binding is tested from pytest only.

## Running the tests (SC9)

From the workspace root, exactly as SC9 states:

```sh
uv run --with maturin --with pydantic --with pytest pytest crates/pim-py/tests
```

`uv run` gives an ephemeral env with maturin, pydantic and pytest but not `pim`. `tests/conftest.py`
therefore runs that env's `maturin build` (incremental cargo, ~1-2 s warm) and puts the unpacked
wheel (`target/pim-py/site`) first on `sys.path`. No venv or `maturin develop` step is needed.
Alternatives: `maturin develop` into your own venv (conftest then uses the installed `pim`), or
`PIM_PY_NO_BUILD=1` to forbid the build and require an installed `pim`. Like an installed wheel,
the unpacked one gets the bundled `pim/pim-owner` + manifest (built from this workspace), and the
tests run owners in a private runtime directory and stop them at session end. On macOS the build
uses `MACOSX_DEPLOYMENT_TARGET=14.0` (the engine's C++ bridge needs >= 13.3).

## Build times and wheel (measured 2026-10-22, macOS arm64, maturin 1.15.0, rustc 1.99.1, fresh `CARGO_TARGET_DIR`)

| build | command | time |
| :-- | :-- | :-- |
| cold, dev | `uv tool run maturin build` | 9.0 s |
| incremental, dev (touch `src/lib.rs`) | same | 1.13 s |
| cold, release | `uv tool run maturin build --release` | 26.4 s |
| incremental, release (touch `src/lib.rs`) | same | 1.52 s |
| SC9 pytest run, warm cache | `uv run --with maturin --with pydantic --with pytest pytest crates/pim-py/tests` | ~2.1 s (4 passed) |

Release wheel `pim-0.1.0-cp310-abi3-macosx_11_0_arm64.whl`: 1.6 MB (dev 2.1 MB); contents
`pim/_native.abi3.so` (3.5 MB unpacked), `pim/__init__.py`, `pim/models.py`, plus a CycloneDX SBOM
maturin adds. pydantic resolved at test time: 2.14.1 (pydantic-core 2.50.1). Not published to PyPI;
no manylinux build here (EXP-010 recommendation 2).
