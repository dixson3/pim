---
type: Finding
okf_spec: OKF-PLAN
description: "gix 0.89 + rusqlite 0.40 (bundled SQLite 3.53.2) link and load cleanly as a napi-rs 3.14 cdylib (node 24) and a pyo3 0.30.1 cdylib built by maturin 1.15 (CPython 3.14) on macOS arm64; both exit 0, cold builds ~22-24 s, incremental <1 s, no extra linker flags or native deps."
plan: plan-001-james-dixson-c3af0a
experiment: EXP-010 (cdylib link spike)
date: 2026-10-20
---
## Finding: EXP-010 — gix + rusqlite(bundled) link into napi-rs 3 and pyo3 0.30 cdylibs without intervention

Both uncorroborated link inferences from exp-003 section 7 are now measured: a cdylib that
depends on `gix` (default features) and `rusqlite` (`bundled`) builds, loads, and runs under
Node 24 via napi-rs 3 and under CPython 3.14 via pyo3 0.30 + maturin, on this macOS arm64 host,
with no linker flags, no feature tweaks, and no system libraries beyond `libSystem` and
`libiconv`.

### Approach Tested

Throwaway standalone package `crates/pim-linkprobe` (own `Cargo.toml` with an empty
`[workspace]` table, own `Cargo.lock`, `CARGO_TARGET_DIR` pinned inside the crate; nothing
committed to the parent workspace). `crate-type = ["cdylib", "rlib"]`. One shared
`probe_impl()` that:

1. opens an in-memory SQLite connection and runs `SELECT sqlite_version()`;
2. calls `gix::init_bare` in a `tempfile` tempdir and verifies `repo.git_dir()/HEAD` exists;
3. returns `"sqlite=<ver>;gix=ok"`.

Two cargo features gate the binding layers so each build is independent:

- `napi`: `napi = "3"`, `napi-derive = "3"`, `napi-build = "2"` (build.rs calls
  `napi_build::setup()`), `#[napi] pub fn probe() -> napi::Result<String>`.
  Build: `cargo build --release --features napi`. Load: copy
  `target/release/libpim_linkprobe.dylib` to `probe.node`, then
  `node -e 'console.log(require("./probe.node").probe())'`. No `@napi-rs/cli` step was needed.
- `python`: `pyo3 = { version = "0.30", features = ["extension-module"] }`,
  `#[pymodule] fn pim_linkprobe` exposing `probe()`; `pyproject.toml` with
  `[tool.maturin] features = ["python"]`. Build:
  `uv tool run maturin build --release --features python --out wheels`. Load:
  `uv run --python 3.14 --no-project --with <wheel> python -c 'import pim_linkprobe; print(pim_linkprobe.probe())'`.

Timing: `date +%s.%N` around each build. Cold = after `cargo clean`; incremental = after
appending a comment line to `src/lib.rs`. A native `cargo test --release` (no binding feature)
was run first as a control and passed.

Tooling (measured): cargo 1.99.1, rustc 1.99.1 (2026-10-13), node v24.20.0, uv 0.13.3,
maturin 1.15.0, CPython 3.14.8 (uv-managed). Resolved crate versions from `Cargo.lock`:
gix 0.89.0, rusqlite 0.40.2, libsqlite3-sys 0.38.2 (bundled SQLite 3.53.2), napi 3.14.2,
napi-derive 3.6.12, napi-build 2.6.0, pyo3 0.30.1, zlib-rs (gix's compression backend, pure
Rust), cc (compiles the bundled sqlite3.c).

### Result

| target | build command | exit code | cold build time | incremental time | load/import exit code | output string |
| :-- | :-- | :-- | :-- | :-- | :-- | :-- |
| napi-rs 3 cdylib (Node 24.20.0) | `cargo build --release --features napi` | exit 0 | 22.1 s | 0.39-0.44 s | exit 0 (`node -e 'require("./probe.node").probe()'`) | `sqlite=3.53.2;gix=ok` |
| pyo3 0.30 cdylib via maturin (CPython 3.14.8) | `uv tool run maturin build --release --features python` | exit 0 | 24.1 s (cargo portion 22.0 s) | 0.75 s (cargo portion 0.33 s) | exit 0 (`uv run --python 3.14 --with <wheel> python -c 'import pim_linkprobe; ...'`) | `sqlite=3.53.2;gix=ok` |
| control: native rlib + `cargo test --release` | `cargo test --release` | exit 0 | (shared cache) | n/a | n/a (1 test passed) | `sqlite=3.53.2;gix=ok` |
| both features at once | `cargo build --release --features napi,python` | exit 0 | 22.9 s | n/a | not loaded | n/a |

Supporting observations:

- Zero compiler or linker warnings in either cold build log.
- `otool -L` on the napi dylib: only `/usr/lib/libiconv.2.dylib` and `/usr/lib/libSystem.B.dylib`.
  `nm` shows `_napi_register_module_v1` exported, which is why a bare rename to `.node` loads.
- maturin auto-detected CPython 3.14, set `MACOSX_DEPLOYMENT_TARGET=11.0`, and produced
  `pim_linkprobe-0.1.0-cp314-cp314-macosx_11_0_arm64.whl` (3.0 MB). No abi3 fallback and no
  3.13 retry were needed; pyo3 0.30.1 supports 3.14 out of the box.
- Release dylib size: 5.1 MB unstripped (napi). Target dir after all builds: 636 MB.
- No system `zlib`, `openssl`, or `libgit2` is involved: gix 0.89 default features resolve to
  `zlib-rs` (pure Rust); the only C compilation is `libsqlite3-sys`'s bundled `sqlite3.c` via `cc`.

### Implications for Plan

- **exp-003 section 7, both link inferences: corroborated.** "rusqlite `bundled` + gix link
  cleanly under napi and pyo3" is now a measurement on macOS arm64, not an inference. The
  rationale given there (plain cdylib builds; bundled SQLite is one C file via `cc`; gix is
  pure Rust) matches what was observed.
- **Linker flags / feature flags / ABI constraints Epics 6.2 and 6.3 must carry:**
  - Node (6.2): `crate-type = ["cdylib"]` (plus `rlib` if the core is shared), `napi-build`
    in `[build-dependencies]` with `napi_build::setup()` in `build.rs`. Nothing else. The
    `@napi-rs/cli` is only needed for the packaging workflow (platform-triple `.node` naming,
    `index.js` loader, npm publishing), not for linking. No `-undefined dynamic_lookup`
    flags were required on macOS; napi-build handles it.
  - Python (6.3): `pyo3` with `extension-module`, `pyproject.toml` with
    `[tool.maturin] features = [...]`. The wheel is CPython-version-specific (`cp314`)
    unless `pyo3/abi3-py39` (or similar) is enabled; that choice is a packaging decision for
    6.3, not a link constraint. If a single wheel across 3.9-3.14 is wanted, add the abi3
    feature and re-verify.
  - Shared: keep the binding layers behind cargo features on one crate so a single core
    compiles once per target; the `napi,python` combined build also links, so a single
    "all bindings" crate is viable if preferred over two thin wrapper crates.
- **Native deps: no trouble.** gix pulled no system libraries. The only C code is bundled
  SQLite. This is a favourable baseline for Linux/Windows CI (not tested here), since
  `zlib-rs` removes the usual zlib-vendoring question.
- **Build cost:** cold ~22 s for the dependency graph (gix dominates), incremental sub-second.
  Per-binding cold cost is additive only in the thin wrapper crate; the gix/rusqlite artifacts
  are shared when both features build in one target dir.

### Recommendations

1. Mark exp-003 section 7's two link inferences as measured (this finding) and proceed with the
   napi + pyo3 embedding story in Epics 6.2/6.3 without a further link gate on macOS arm64.
2. Carry a Linux x86_64 / aarch64 (manylinux via maturin, `napi` cross or CI matrix) repeat of
   this probe as a CI smoke test when 6.2/6.3 land; the macOS result does not cover glibc/musl.
3. Decide abi3 vs per-version wheels early in 6.3; this probe shows per-version works with 3.14
   and the abi3 path is a one-feature change.
4. Delete `crates/pim-linkprobe` (or keep it as a CI link-smoke crate) once 6.2/6.3 have their
   own crates; it must not be added to the parent workspace as-is because it pins its own lock.
