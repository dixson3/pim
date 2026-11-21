# bindings-packages (attempt 1)

Plan `ladybugdb-option-b`, node `bindings-packages`: deliver and test compatible Rust, Node and
Python clients on LadybugDB with a verified owner-executable distribution. Work happened in
`/Users/james/workspace/dixson3/pim-ladybugdb-option-b`. Nothing was committed, pushed or
published, and no real store was touched.

## Owner distribution strategy (contract section 5)

The strategy is **bundled + verified**, and it is the same for Node and Python. Each binding
package ships `pim-owner` and `pim-owner.manifest.json` in the directory of its native library:
the npm package root next to `pim.<platform>.node`, or `pim/` next to `_native.abi3.so` in the
wheel. The manifest records the SHA-256 and the reported identity.

Before opening a persistent `ladybug:` store, the binding finds that directory from its own
loaded library (`dladdr`). It never uses PATH, the environment or a caller argument. Rust
embedders and tests can pass `OpenOpts::owner_dir`; that field is `#[serde(skip)]`, so JS and
Python cannot set it. The binding then calls `pim_owner::identity::verify_bundled`, which checks
in order:

1. The target is a supported owner platform per the native lock. If not: `unsupported`.
2. The executable and manifest are present. If not: `owner_unavailable`. There is no fallback
   lookup.
3. The manifest identity equals the binding's compiled identity: pim version, owner protocol,
   engine `release:LadybugDB/ladybug/v0.22.3`, storage 49, and target. If not: `owner_mismatch`.
4. The executable's SHA-256 equals the manifest's. If not: `owner_mismatch`.
5. The executable's own `pim-owner identity` report (bounded 10 s probe) matches. If not:
   `owner_mismatch` ("owner version mismatch …").

Only then is the executable used as the `OwnerCommand` for auto-start. The per-connection
handshake still checks protocol, store UUID, canonical path, generation and native engine. So
an owner that is already live (started by the CLI or another binding) is accepted only if it
matches.

## Product changes

- **`pim-owner`**: new `identity` module (`OwnerIdentity`, `OwnerManifest`, `verify_bundled`,
  `manifest_for`, `owner_platform_for`, `supported_owner_targets`, `probe`); new subcommands
  `pim-owner identity|manifest` (and `pim owner identity|manifest`); errors
  `OwnerExecutableMissing` (`owner_unavailable`) and `OwnerExecutableMismatch`
  (`owner_mismatch`); `cli::main_entry()` is shared by the binary.
- **`pim-node` facade** (shared by Node and Python):
  - `facade::bundle`: library location, owner verification and `native_identity()`.
  - `Pim::open`: `ladybug:DIR` always uses the verified bundled owner. Discovery (`""`) uses
    it when it verifies.
  - Low-level `Facade`/`PimStore`/`Store` now runs on LadybugDB:
    - `":memory:"` gives a memory store owned by the handle;
    - a directory path or `ladybug:DIR` gives a persistent owner-served store;
    - an explicit `sqlite:`/`git:` path keeps the legacy backend;
    - a SQLite file given as a LadybugDB path is refused unchanged (`unsupported`).
  - New `backend` getter. `pim-sqlite` was removed as a direct dependency.
  - napi additions: `nativeIdentity()` and `PimStore.backend`. Loader and typings regenerated.
  - Test-support bin `pim-node-test-owner`: the same `main_entry`, so cargo tests can assemble
    a real bundle.
- **`pim-py`**: `native_identity()`, `Store.backend`, docs. `scripts/build_native.py` now places
  the bundled owner and manifest in the unpacked wheel. It also sets
  `MACOSX_DEPLOYMENT_TARGET=14.0`, which fixes a pre-existing break: the in-tree pytest build
  failed under maturin's macOS 11.0 default because the engine's C++ bridge needs macOS ≥ 13.3.
  `tests/conftest.py` gives owners a private runtime directory and stops them at session end.
- **Packaging** (`scripts/ladybug-packages/package.py`) builds release, `--locked` artifacts:
  - npm tarball (`os`/`cpu` restricted), abi3 wheel, CLI tarball, and
    `platform-native-manifest.json` (per-artifact SHA-256, size, linkage, engine lock entry,
    owner identity);
  - macOS: Homebrew `openssl@4` is copied in and rewritten to `@loader_path` with
    `install_name_tool`, then ad-hoc re-signed, so packages don't depend on the build machine's
    Homebrew;
  - Linux: wheel tagged `linux_x86_64`; system OpenSSL 3 is required;
  - unsupported and cross targets are refused with exit 3 before building. Linux→Linux cross
    builds need explicit `--cross`.
- **Check** (`scripts/check-ladybug-packages.sh` → `scripts/ladybug-packages/check.py`, with
  `client.js` and `client.py` drivers) installs into an isolated npm project, a uv venv and an
  extracted CLI, then runs real processes. See the check list in `check.py`.
- **Linux recipe** (`scripts/ladybug-packages/linux-container.sh`) runs in two phases: a native
  arm64 cross-build, then an emulated amd64 install-and-test.
- **Tests**:
  - new `crates/pim-node/tests/ladybug_bindings.rs` (6 tests) and `tests/support`;
  - `roundtrip.rs` and `safe_open_facade.rs` updated for the new low-level path semantics, with
    SQLite refusals kept on the explicit `sqlite:` locator;
  - new pytest tests: persistent shared handles, native identity, and legacy SQLite refusal;
  - unit tests in `pim_owner::identity` (platform refusal, identity comparison).

See `changed-files.txt` and `bindings-packages.patch` (tracked files are diffed against HEAD, so
a file's diff can include earlier uncommitted steps' edits; regenerate with `make_patch.py`).

## Checks and results

## Results

| check | command | outcome | receipt |
|---|---|---|---|
| installed-binding-concurrency (macOS arm64) | `bash scripts/check-ladybug-packages.sh` | **65/65 pass**, exit 0 | `receipts/check-installed-binding-concurrency.log`, `macos-arm64/` |
| binding-crate-tests | `cargo test --locked -p pim-node -p pim-py` | **37 pass**, 0 fail (pim-py has `test = false`) | `receipts/check-binding-crate-tests.log` |
| installed-binding check (Linux x86_64) | `bash scripts/ladybug-packages/linux-container.sh OUT build` then `… test` | **60/60 pass**, exit 0 | `linux-x86_64/` |
| Python tests | `uv run … pytest -q crates/pim-py/tests` | 36 pass | `receipts/pytest-pim-py.log` |
| workspace | `cargo test --locked --workspace --no-fail-fast` | 809 pass, 5 fail (see below) | `receipts/workspace-tests.log` |
| lint | `cargo clippy --locked --workspace --all-targets -D warnings`; `cargo fmt --all --check` | clean | `receipts/clippy.log`, `receipts/fmt-check.log` |

The installed-package check covers these areas (each item is a named check in
`installed-package-evidence.json`):

- **Refusals before build**: unsupported targets (Windows, aarch64 Linux) and cross targets
  exit with code 3.
- **Artifact identity**: installed files, packaged files and the manifest SHA-256 all agree.
  Node `nativeIdentity()` and Python `native_identity()` from the installed packages report:
  - the pinned engine and storage 49;
  - the installed library path and its SHA-256;
  - a verified bundled owner.

  `pim owner identity` from the CLI reports the same owner identity.
- **Native linkage**: on macOS, only `/usr/lib`, `/System` and `@loader_path` (OpenSSL 4
  bundled). On Linux, NEEDED is limited to `libstdc++`, `libgcc_s`, `libm`, `libc`, `ld-linux`,
  `libssl.so.3` and `libcrypto.so.3`. Minimum symbol versions: GLIBC 2.39, GLIBCXX 3.4.31,
  CXXABI 1.3.15, OPENSSL 3.0.0.
- **Platform refusal**: the package declares its platform; npm refuses the same package
  declared for another platform (`EBADPLATFORM`); uv/pip refuse the wheel for another platform.
- **One store, many clients**:
  - the owner is auto-started from the installed Node package's `pim-owner`, never from PATH;
  - Node, Python and CLI each read the others' writes immediately;
  - 2 Node, 2 Python and 1 CLI writer ran concurrently: 52 unique ids, all visible to a fresh
    reader;
  - per-session `(actor, replica)` pairs were preserved on every comment;
  - low-level `PimStore`/`Store` handles join the same owner;
  - error envelopes are `not_found` and `invalid_args`;
  - one owner PID served every client.
- **Independent stores**: three stores got three owners and share no state.
- **Legacy SQLite file**: refused as `unsupported` by Node, Python and the CLI; its bytes are
  unchanged.
- **Bundled owner failures** (in copies of the installed environments, for both Node and
  Python):
  - missing executable or missing manifest → `owner_unavailable`;
  - tampered checksum, older owner (reports 0.0.9) or old-protocol manifest → `owner_mismatch`;
  - each failure happens before anything is created, and also against a store whose owner is
    live.
- **Lifecycle**: owners outlive their clients; `pim owner stop` is orderly and the PIDs are
  gone; no leftover processes; the decoy `pim` and `pim-owner` placed first on PATH never ran.

**Native build identity.** Every artifact links `release:LadybugDB/ladybug/v0.22.3`, storage
49, `lbug =0.22.3`, owner protocol 1, pim 0.1.0, built with rustc 1.100.0:

- `aarch64-apple-darwin`: built natively; macOS deployment target 14.0.
- `x86_64-unknown-linux-gnu`: cross-built on `aarch64-unknown-linux-gnu` (Debian trixie,
  GCC 14) using the lock-verified `liblbug-static-linux-x86_64-compat.tar.gz` (archive and
  `liblbug.a` SHA-256 checked against the lock). It was tested on emulated x86_64 Debian trixie
  (glibc 2.41) with Node v22.21.1 and CPython 3.13.5.

Package SHA-256s and per-artifact linkage are in each `platform-native-manifest.json`.

**Workspace failures.** 4 are the baseline-triaged `surface_smoke` `PIM_REGRESSION_*`
environment precondition (unchanged). 1 is `pim-ladybug/tests/recovery_contract.rs::
death_after_native_commit_before_ack_keeps_the_whole_commit`: it read an empty marker
(`left: ""`). That is a pre-existing race in the test harness: `wait_for` sees the file before
the child writes it. It happened while a container build loaded the machine, it is in a crate
this step did not change, and 3/3 isolated reruns passed (6/6 each). Not fixed (out of scope).

## Residual risks / limits

- Owner-executable errors reach bindings as `[internal_error] … pim owner [owner_unavailable|
  owner_mismatch] …`, because pim-core has no owner error code. The specific code is stable
  inside the message, but the top-level envelope code is `internal_error`.
- Linux x86_64 ran in an emulated container on an arm64 host, not on real x86_64 hardware.
  qemu-user cannot run `rustc` or `uv` there, so packages were cross-built and the test phase
  used system Python (venv + pip; uv/pip-specific refusal checks differ by mode). Under
  emulation, `ps` shows the qemu interpreter; the check strips it and records `emulated`.
- Linux packages require OpenSSL 3, glibc ≥ 2.39 and GLIBCXX 3.4.31 on the target system,
  because they were built on trixie (the engine header needs GCC ≥ 13 `<format>`). The wheel is
  tagged `linux_x86_64`, not manylinux. macOS packages require macOS ≥ 14.0 and bundle Homebrew
  OpenSSL 4 (relinked and ad-hoc re-signed); nothing is notarized.
- Package sizes are about 20–28 MB each, because the owner and native library are statically
  linked engines duplicated per package.
- Persistent exclusive embedded mode is not exposed to bindings. Persistent mode always goes
  through the owner; memory mode is owned by the handle.
- `Pim.open("")` (discovery) runs the owner verification on each open (subprocess probe plus
  SHA-256 of the owner).
- Unsupported platforms are proven by refusal paths: the packager, npm/pip tags, and unit tests
  of `owner_platform_for`. They were not executed on such a platform.
- Changed semantics: the low-level `PimStore.open(path)` / `Store(path)` now means a LadybugDB
  directory, not a SQLite file. SQLite needs an explicit `sqlite:` until retirement.
- `index.d.ts` was regenerated by napi. `crates/pim-node/index.js` and `pim.*.node` are
  generated and gitignored.
- Test runs leave nothing behind (temporary runtime dirs were removed). The podman volume
  `pim-lbpkg-cache` and `target/pim-packages/` hold build caches and outputs.

## Overview disposition

No change to `docs/overview/`. It is pinned to the baseline, where SQLite/Git storage and
"Freeze into SQLite" are accurate, and its rewrite is scheduled for `defaults-retirement`
(app-documents disposition). The bindings' LadybugDB, owner and package behavior should be
described in that rewrite: bundled verified owner; macOS arm64 and Linux x86_64 only.
