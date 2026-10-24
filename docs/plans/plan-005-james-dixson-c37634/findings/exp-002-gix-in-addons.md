---
type: Finding
okf_spec: OKF-PLAN
description: "Yes — pim-git (gix 0.89, default features) links and round-trips in both the napi-rs 3 cdylib and the abi3 pyo3 module on macOS arm64 with zero link errors; cost is ~2.1x release artifact size (3.3→7.0 MB dylib, 1.6→3.0 MB wheel), +1-2 s cold build, and no new system-library dependencies (otool: libiconv + libSystem only, same as baseline)."
experiment: EXP-002
date: '2026-10-24'
---
## Finding: EXP-002 — does pim-git link and run inside pim-node (napi-rs 3 cdylib) and pim-py (abi3 pyo3)?

### Approach Tested

Disposable worktree, `CARGO_TARGET_DIR=/tmp/exp002-target` (never the main `target/`). Host: macOS arm64, rustc 1.99.1, cargo 1.99.1, gix 0.89 with workspace-default features.

1. Baseline (clean tree): cold `cargo build -p pim-node` dev + release, `cargo test -p pim-node`, `uv run crates/pim-py/scripts/build_native.py` (dev + `--release`), `uv run --with maturin --with pydantic --with pytest pytest crates/pim-py/tests`. Saved the baseline wheel for `otool` comparison.
2. Probe: added `pim-git = { path = "../pim-git" }` to `crates/pim-node/Cargo.toml`; replaced `Facade.store: Store<SqliteJournal>` with a private `enum Backend { Sqlite(Store<SqliteJournal>), Git(Store<GitJournal>) }` plus a `with_store!` macro (same shape as `Opened`/`with_store!` in `crates/pim-cli/src/store.rs:250-270`); `Facade::open` routes a `git:<path>` prefix to `GitJournal::open` / `GitJournal::init_bare` (same constructors `store.rs:349-357` uses). This makes gix *reachable* from the cdylib so the linker cannot dead-strip it. Added `crates/pim-node/tests/git_roundtrip.rs` (create → `label_add` → reopen → `get` + `query`, asserts the bare repo's `HEAD` exists).
3. Rebuilt dev/release/test; rebuilt wheel via the documented script; ran pytest; then ran an ad-hoc Python git round-trip against the unpacked wheel (`Store("git:<tmp>/pim.git")`) since `tests/test_roundtrip.py` only exercises SQLite.
4. `otool -L` on both artifacts (before/after), `cargo tree -p pim-git` for native/TLS/ssh/`-sys` crates and build deps.
5. Release wheel before/after via `git stash -u` / `stash pop`.

### Result

Measurements (all `exit=0`; times are `real` from `time`; sizes in bytes):

| build | command | time | artifact size | result |
|---|---|---|---|---|
| baseline, cold | `cargo build -p pim-node` (dev) | 15.2 s | libpim_node.dylib 7,028,720; .rlib 7,546,016 | ok |
| baseline | `cargo build -p pim-node --release` | 25.4 s | libpim_node.dylib 3,343,296 | ok |
| baseline | `cargo test -p pim-node` | 3.8 s | — | 2 passed |
| baseline | `uv run …/build_native.py` (dev wheel) | 9.5 s (cargo 8.3 s) | wheel 2,150,756; _native.abi3.so 7,814,784 | ok |
| baseline | `uv run … pytest crates/pim-py/tests` | 1.6 s | — | 4 passed |
| baseline | `build_native.py --release` | 7.6 s (warm) | wheel 1,620,603; .so 3,551,360 | ok |
| +pim-git, cold | `cargo build -p pim-node` (dev) | **16.4 s** | — | ok |
| +pim-git, warm | `cargo build -p pim-node` (dev) | 12.7 s | libpim_node.dylib **21,072,656**; .rlib 9,862,200 | ok, no warnings |
| +pim-git | `cargo build -p pim-node --release` | 27.3 s (user 3m54 vs 1m24) | libpim_node.dylib **6,989,664** | ok |
| +pim-git | `cargo test -p pim-node` | 0.8 s | — | **3 passed** (git_roundtrip ok, 0.03 s) |
| +pim-git | `build_native.py` (dev wheel) | 16.2 s (cargo 14.8 s) | wheel **5,720,618**; .so **21,803,600** | ok, abi3 wheel `cp310-abi3-macosx_11_0_arm64` |
| +pim-git | `pytest crates/pim-py/tests` | 1.8 s | — | 4 passed |
| +pim-git | ad-hoc Python `Store("git:…")` round-trip | <1 s | — | `iotas 1`, `reopen kind issue labels ['mem']`, `refs: ['heads','pim','tags']` |
| +pim-git | `build_native.py --release` | 43.1 s (cold for gix release) | wheel **2,984,737**; .so **7,187,520** | ok |

- **measured:** no link errors anywhere. `cargo test -p pim-node` with `#[napi]` glue + gix still links under napi's default `dyn-symbols` (output: `test git_roundtrip ... ok`). maturin output: `📦 Built wheel for abi3 Python ≥ 3.10`.
- **measured:** `otool -L` after, release `libpim_node.dylib`:
  ```
  /usr/lib/libiconv.2.dylib (compatibility version 7.0.0, current version 7.0.0)
  /usr/lib/libSystem.B.dylib (compatibility version 1.0.0, current version 1359.0.0)
  ```
  `_native.abi3.so` after: identical two lines (plus its own `@rpath/pim._native.abi3.so` id). Baseline wheel `.so`: identical. **No new dynamic deps.**
- **measured:** `cargo tree -p pim-git` filtered for `openssl|native-tls|rustls|ssh|libgit2|curl|reqwest|-sys|ring|zlib|flate` → only `gix-zlib 0.3.0` and `zlib-rs 0.6.8` (pure Rust). Build-dep filter for `cc|-sys|cmake` → empty. gix resolves to its `default` set (`basic`, `extras`, `comfort`, `max-performance-safe`, `sha1`, `credentials`, `command`, `blob-diff`, `merge`, `status`, `worktree-*`, …) — **no** `blocking-network-client`/`blocking-http-transport-*` features; `gix-transport 0.61` / `gix-protocol 0.67` are present as crates but without http/ssh backends. Crate count under pim-git: 235 unique (103 `gix-*`), vs 48 under pim-sqlite.
- **measured:** `crates/pim-git/src/sync.rs:33` — "gix 0.89 has no push, so both fetch and push shell out to the `git` binary". Sync in the bindings would therefore need `git` on PATH, same as the CLI today.
- **inferred:** size cost is 2.1x on release artifacts (dylib 3.34→6.99 MB; wheel 1.62→2.98 MB; `.so` 3.55→7.19 MB) and 3x on dev artifacts (debuginfo for 103 gix crates). Corroborated by: both the cdylib and the pyo3 `.so` show the same delta independently (+3.6 MB release each).
- **inferred:** wall-clock build cost is small on this host (cold dev +1.2 s, release +1.9 s) because gix compiles in parallel; CPU cost is ~2.8x for release (user 1m24→3m54). Corroborated by: the release wheel took 43 s cold vs 7.6 s warm baseline. **Uncorroborated** on CI-class machines with fewer cores — expect the CPU number to dominate there.
- **inferred:** the `pim-py` path (`default-features = false` on pim-node, so no napi) is unaffected by the napi/gix interaction; gix is pure Rust and needs nothing from libpython. Corroborated by: maturin produced the same abi3 tag and `otool -L` is unchanged.

Edge cases checked: reopen-after-close on both bindings (journal, not projection); bare-repo init through `init_bare` when path absent; non-existing dir parent not tested (the CLI path also does not create parents for git).

### Implications for Plan

- plan-005's "bindings open both `sqlite:` and `git:`" is feasible with no linker or ABI work on macOS arm64. The risk moved from "does it link" to "artifact size and CPU build cost" — both acceptable for a local addon/wheel, both roughly doubling.
- `docs/adr/0010-embedding-architecture.md:79` ("thin binding … with no gix") becomes false and must be amended. ADR 0010 also records that pim-git fails on wasm targets (lines 47-64) — not relevant to pim-node/pim-py today but it is the one argument for keeping gix feature-gated.
- The facade needs the `Backend` enum + `with_store!` (or a generic `Facade<J>` boxed behind the napi class) — a ~30-line change; the CLI already has the same pattern, which could be hoisted into pim-core or a tiny shared crate to avoid two copies.
- Sync from the bindings will shell out to `git` (sync.rs:33); the bindings' docs must state that requirement or sync must be left out of the binding surface for now.
- Linux/Windows and the `uv`-driven CI wheel were not measured; nothing in `cargo tree` suggests a platform-specific link (no `-sys`, no cc), so the main unknown there is build time only.

### Recommendations

1. **Make pim-git unconditional in `pim-node`** (and therefore in `pim-py`, which inherits it). A `git` cargo feature buys nothing today: there is no link problem to gate, the artifact-size difference (~3.6 MB release) is not worth a second feature matrix for the napi `dyn-symbols` test path and maturin, and a feature would still require the `Backend` enum to compile in the off state. Revisit only if a wasm/`wasm32-wasip1` binding is planned (ADR 0010 shows pim-git cannot build there).
2. Reuse the CLI's `Opened`/`with_store!` shape in the facade; route `git:` by URI prefix the same way `pim-cli/src/store.rs` resolves `StoreUri`, so one resolver serves CLI and bindings.
3. Add `tests/git_roundtrip.rs` to pim-node and a git case to `crates/pim-py/tests/test_roundtrip.py` (the current pytest only covers SQLite — the ad-hoc probe above is the template).
4. Record the measured numbers in ADR 0010 when amending it: release dylib 3.3→7.0 MB, release wheel 1.6→3.0 MB, dev dylib 7.0→21.1 MB, cold dev build +1.2 s, release CPU ~2.8x; `otool -L` unchanged (libiconv, libSystem).
5. Document that `Store.sync()` (if exposed) needs a `git` binary on PATH, since gix 0.89 has no push.

Worktree state left for inspection (nothing lands): `crates/pim-node/Cargo.toml`, `crates/pim-node/src/facade.rs`, `crates/pim-node/tests/git_roundtrip.rs`, `Cargo.lock`. Scratch target: `/tmp/exp002-target` (safe to delete).
