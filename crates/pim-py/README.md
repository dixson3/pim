# pim-py

Python binding for pim: pyo3 0.30 + maturin over `pim-core` + `pim-sqlite`, with pydantic v2
models generated from pim-core's `schemars` JSON schema. Plan-001 Issue 6.3.

```python
from pim import Store
store = Store("/tmp/pim.db")                       # Store() = in-memory
nid = store.create("issue", {"title": "hello"})
store.apply([{"target": nid, "op": {"op": "label_add", "label": "mem"}}])   # atomic batch
node = store.get(nid)                              # pim.models.Node (pydantic v2) | None
store.query(kind="issue", label="mem")             # list[Node]
```

`pim.Pim(store, namespace=None, *, actor=None, raw=False, cwd=None, replica=None, create=False)`
(plan-005) mirrors the CLI over pim-app: snake_case generic verbs (`node_create(dict)` ...
`namespace_list()`), `init(dir, app)`, `run(command, args, by=None)` and `builtin(id, args)`, each
returning the `--json` envelope `data` as a `dict`; errors raise `pim.PimError(code, message)`.

Errors: `pim.PimError` has `.code` / `.message` and `str()` = `[<code>] message` (codes =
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
`PIM_PY_NO_BUILD=1` to forbid the build and require an installed `pim`.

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
