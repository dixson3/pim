# ADR 0010: Embedding order is CLI `--json` → napi-rs → pyo3; the fourth slot is a sidecar, not wasm

**Status:** accepted
**Date:** 2026-10-22
**Plan:** plan-001-james-dixson-c3af0a (Issue 6.4)

## Context

pim is a Rust library. It has to reach four kinds of host:

- agent harnesses (claude-code, codex, pi) that call tools as subprocesses;
- pi-durable extensions on Node ≥ 22.19;
- Python agents (pydantic / pydantic-ai);
- pi-durable's secondary host, a Cloudflare Durable Object, which cannot load a native addon.

exp-007 proposed an order: CLI, then napi-rs, then pyo3, then wasm "only if the Cloudflare DO
host is a real requirement; otherwise serve DO via MCP/HTTP sidecar". Epic 6 built and measured
the first three:

- Issue 6.1: `skills/pim/` + `skills/install.sh`, `pim prime`, `scripts/harness-smoke.sh`.
- Issue 6.2: `crates/pim-node` and `examples/pi-durable-ext`.
- Issue 6.3: `crates/pim-py`.

This record measures the fourth slot. It tries wasm builds of the three storage-facing crates
and then fixes the order.

### Wasm probe (measured 2026-10-22, macOS arm64, rustc 1.99.1 stable)

Setup: `rustup target add wasm32-wasip1 wasm32-unknown-unknown`. No WASI SDK or sysroot is
installed on this host; `clang` is Apple clang 21. Each build ran from the worktree root with
the shared `target/` dir:

```
cargo build -p <crate> --target <target>
```

Host build scripts were already compiled, so the times are warm-cache wall-clock times. Full
logs were written to `/tmp/wasmprobe/<crate>.<target>.log` and are not committed. No workspace
file changed: `Cargo.toml`, `Cargo.lock` and the default build are untouched.

| crate | target | exit | time | first error |
| :-- | :-- | :-- | :-- | :-- |
| pim-core | wasm32-wasip1 | 0 | 7 s | none |
| pim-core | wasm32-unknown-unknown | 0 | 6 s | none |
| pim-sqlite | wasm32-wasip1 | 101 | 2 s | `error: failed to run custom build command for libsqlite3-sys v0.38.2`. Cause: `sqlite3/sqlite3.c:15667:10: fatal error: 'stdio.h' file not found`. cc-rs ran `clang --target=wasm32-wasip1` with `WASI_SDK_PATH = None` and `WASI_SYSROOT` unset. |
| pim-sqlite | wasm32-unknown-unknown | 0 | 15 s | none. rusqlite 0.40.2 selects `sqlite-wasm-rs` 0.5.5 on its own for `cfg(all(target_family = "wasm", target_os = "unknown"))` (rusqlite `Cargo.toml` lines 325–329), so no pim feature or branch was needed. |
| pim-git | wasm32-wasip1 | 101 | 5 s | `error[E0432]: unresolved imports libc::sigaction, libc::siginfo_t` in `signal-hook-registry` 1.4.8. Path: gix 0.89 default features → `gix-tempfile` → `signal-hook-registry`. |
| pim-git | wasm32-unknown-unknown | 101 | 4 s | `error: The target OS is "unknown" or "none", so it's unsupported by the errno crate.` (errno 0.3.14, reached through the same `signal-hook-registry` path) |

Supplementary probe: a throwaway crate in `/tmp/wasmprobe/gixprobe` that depends only on
`gix = "=0.89.0"` and calls `gix::open`.

| gix features | target | exit | first error |
| :-- | :-- | :-- | :-- |
| `default-features = false` | both | 101 | wasip1: `Please set either the sha1 or the sha256 feature flag` (gix-hash 0.28.1); unknown-unknown: `cannot find unix in os` (gix-sec 0.16.0 `identity.rs:36`) |
| `default-features = false, features = ["sha1"]` | wasm32-wasip1 | 0 | none |
| `default-features = false, features = ["sha1"]` | wasm32-unknown-unknown | 101 | `cannot find unix in os` (gix-sec 0.16.0 `identity.rs:36`) |

Two limits apply to every result above:

- These are compile checks. Nothing was run under a wasm runtime; no `wasmtime` or
  `wasm-bindgen` runner is installed.
- pim-git's sync shells out to `git` (`Command::new("git")` in `crates/pim-git/src/sync.rs`;
  ADR 0006 records that gix 0.89 has no push). No wasm host can do that, even if a trimmed gix
  compiled.

## Decision

pim is embedded in this order: **CLI `pim --json` → napi-rs (`pim-node`) → pyo3/maturin
(`pim-py`) → an out-of-process sidecar**. Wasm is not a supported target. The only part kept
open is a future core-plus-SQLite build for `wasm32-unknown-unknown`, and only if a Durable
Object host becomes a real requirement.

- **CLI first.** The CLI is the contract every other surface is checked against. CLI `--json`
  emits `{schema_version, ok, data|error}`; native bindings return its `data` on success and
  raise exceptions on failure, rather than returning the envelope (ADR 0012 Amendment 2).
  `scripts/harness-smoke.sh` stays the CLI envelope regression check. Harness integration
  means a `SKILL.md` plus the binary on
  PATH. There is no MCP server.
- **napi-rs second.** Use it for in-process Node hosts: pi-durable extensions and pi packages.
  It is a thin binding over `pim-core` + `pim-sqlite`, with no gix. Packaging uses the
  `@napi-rs/cli` platform-package shape. Nothing is published yet.
- **pyo3 third.** One abi3 wheel. The pydantic models are generated from `schemars` JSON
  schema; there are no shared pyo3 types (pyo3 0.30 vs pydantic-core's 0.26).
- **Sidecar fourth, for hosts that cannot load native code** (Cloudflare DO, codemode
  sandboxes). They reach pim through a process that can run it:
  - pi-durable's `ExecutionEnv.exec(["pim","--json",...])` on the tool machine; or
  - an HTTP/MCP wrapper over the same envelope, to be built when a host needs it.
- **Default build stays native.** `pim-core` must keep compiling for both wasm targets. It
  does today with no feature flags; a later change that breaks this needs an ADR. `pim-git`
  stays native-only. No wasm feature, branch or target is added to the workspace.
- **Revisit trigger.** If a Durable Object (or browser) host becomes a requirement, the
  candidate is `pim-core` + `pim-sqlite` on `wasm32-unknown-unknown` via the `sqlite-wasm-rs`
  path that rusqlite already selects. The spike must first:
  - run a round-trip under a runtime;
  - choose a VFS, since file paths do not exist there (*inferred*: in-memory or OPFS);
  - leave git storage to the sidecar.

## Consequences

- **Easier.** One CLI envelope contract covers three harnesses and a remote tool machine.
  Native binding data and exception codes/messages can be compared with the corresponding
  CLI payloads, subject to ADR 0012 Amendment 2's parity limits. The harness path costs
  about 9 ms per call, which rules out per-call latency as a reason for a binding.
- **Harder.** Hosts without a process (DO, codemode) get pim only across a process or network
  boundary. Each call pays a spawn or round-trip and needs a reachable `pim`. Git-backed memory
  in such hosts must be remote: pim-git cannot move in-process there.
- **Deferred.**
  - The sidecar wrapper (HTTP or MCP) is not built.
  - Wasm runtime behaviour and VFS choice are unmeasured.
  - `wasm32-wasip1` SQLite needs a WASI sysroot (`WASI_SDK_PATH`) that this host lacks, so that
    row is an environment failure, not a code verdict.
  - npm and PyPI publishing are not done.
  - The Harness CLI verification gate (SC8: the skill run inside claude-code, codex and pi) is a
    human gate the operator resolves. This record does not claim it.

## Evidence

The build-cost figures below set what each surface costs. Every row in the table was measured:

| surface | artifact | cold build | incremental | per-call | source |
| :-- | :-- | :-- | :-- | :-- | :-- |
| CLI + skill | `pim` 8.2 MB release | 10.7 s release, deps warm | n/a | 9.2 ms release, 9.7 ms debug (mean of 50 `pim --json status`) | `skills/pim/README.md` "Measurement" |
| napi-rs | `pim.darwin-arm64.node` 3.3 MB | 9.8 s dev, 25.6 s release | 0.39 s / 1.49 s | in-process | `crates/pim-node/README.md` lines 39–48 |
| pyo3 | `cp310-abi3` wheel 1.6 MB | 9.0 s dev, 26.4 s release | 1.13 s / 1.52 s | in-process | `crates/pim-py/README.md` lines 63–69 |
| wasm | none | core 6–7 s; sqlite 15 s (unknown-unknown only) | n/a | not run | this record, probe table |

| Claim | Source | Quote |
| :-- | :-- | :-- |
| The proposed order, and the wasm-or-sidecar choice | [exp-007](../plans/plan-001-james-dixson-c3af0a/findings/exp-007-embedding-targets.md) lines 49–52 | "**CLI `pim --json`** + SKILL.md installed to `.agents/.claude/.codex` like `yf-beads-*` … **napi-rs** … **pyo3/maturin** wheel … **wasm-bindgen** only if the Cloudflare DO host is a real requirement; otherwise serve DO via MCP/HTTP sidecar." |
| The DO host cannot load napi; a subprocess survives the machine split | [exp-007](../plans/plan-001-james-dixson-c3af0a/findings/exp-007-embedding-targets.md) line 29 | "the Cloudflare DO path cannot load napi, so portability across *all* pi-durable hosts requires wasm or out-of-process … The `ExecutionEnv.exec()` abstraction is a sanctioned way for a tool to call a `pim` CLI even when the harness runs remotely" (*inferred* in the finding) |
| All three harnesses take subprocess tools | [exp-007](../plans/plan-001-james-dixson-c3af0a/findings/exp-007-embedding-targets.md) line 42 | "The pi CLI, claude-code, and codex all consume tools as subprocesses; a `--json` CLI covers all three plus pi codemode with zero binding work." |
| The skill convention 6.1 follows | [exp-007](../plans/plan-001-james-dixson-c3af0a/findings/exp-007-embedding-targets.md) line 35 | "convention = binary on PATH + `--json` + SKILL.md; no MCP server in the precedent." |
| Wasm was the expected risk; gix expected to fail | [exp-007](../plans/plan-001-james-dixson-c3af0a/findings/exp-007-embedding-targets.md) line 43 | "sqlite + gix under `wasm32` is the open risk for the DO path; gix is unlikely to compile for Workers" |
| The crate survey predicted the split | [exp-003](../plans/plan-001-james-dixson-c3af0a/findings/exp-003-crate-landscape.md) line 100 | "viable for every binding target except wasm, where gix drops out and SQLite needs `sqlite-wasm-rs`. Treat wasm as a sidecar target, not a primary." |
| Native cdylibs link with no intervention | [exp-010](../plans/plan-001-james-dixson-c3af0a/findings/exp-010-cdylib-link.md) line 4 | "gix 0.89 + rusqlite 0.40 (bundled SQLite 3.53.2) link and load cleanly as a napi-rs 3.14 cdylib (node 24) and a pyo3 0.30.1 cdylib built by maturin 1.15 (CPython 3.14) on macOS arm64; both exit 0, cold builds ~22-24 s, incremental <1 s" |
| Binding cold builds measured with gix included | [exp-010](../plans/plan-001-james-dixson-c3af0a/findings/exp-010-cdylib-link.md) lines 55–56 | "exit 0 \| 22.1 s \| 0.39-0.44 s" (napi); "exit 0 \| 24.1 s (cargo portion 22.0 s) \| 0.75 s" (pyo3) |
| pim-git and pim-sqlite fail on wasip1; only core and sqlite build for unknown-unknown | **measured** in this issue | probe table above (exit codes 0 / 101, first errors verbatim) |
| A trimmed gix compiles for wasip1 but not for unknown-unknown | **measured** in this issue | supplementary probe table above |
| The harness smoke check passes and is cheap | **measured** in Issue 6.1 | `bash scripts/harness-smoke.sh` → exit 0, "smoke: status ok (28 ms)"; 0.27 s end to end |

## Audit clarification (2026-10-25)

The front-end wording above distinguishes transport from payload: see
[ADR 0012 Amendment 2](0012-cli-surface-and-journal-bindings.md#amendment-2-pim-app-library-crate-plan-005-2026-10-25),
`crates/pim-node/src/facade.rs`, and `scripts/binding-parity.sh`. The native `Pim` API returns
data and throws errors; it does not emit the CLI envelope. Original wasm and build-cost
measurements remain unchanged.

## Amendment 1: git backend in the in-process bindings (plan-005, 2026-10-25)

**Plan:** plan-005-james-dixson-c37634 (decision D4).

### Context

The Decision above calls `pim-node` "a thin binding over `pim-core` + `pim-sqlite`, with no
gix". plan-005 makes the bindings open the same `sqlite:` and `git:` stores as the CLI, through
the shared `pim-app` crate (ADR 0012 Amendment 2), which depends on `pim-git`.

### Decision

- `pim-node` and `pim-py` link `pim-git` **unconditionally** (via `pim-app`); there is no `git`
  cargo feature. Both store schemes resolve in-process.
- `sync` is **not** exposed in the bindings: gix 0.89 has no push and `pim-git` shells out to
  the `git` binary, so a binding `sync` would need `git` on PATH. Filed as a follow-on.
- Everything else in this record stands: the order CLI → napi → pyo3 → sidecar, the CLI
  envelope as the comparison contract (native data plus exceptions, not envelope returns),
  `pim-core` compiling for wasm, no publishing yet.

### Consequences

- Release artifacts roughly double (macOS arm64, measured): `libpim_node.dylib` 3.3 → 7.0 MB,
  wheel 1.6 → 3.0 MB, `_native.abi3.so` 3.6 → 7.2 MB; dev dylib 7.0 → 21.1 MB. Cold dev build
  +1.2 s; release CPU ≈2.8×. A `git` feature to drop gix is a documented option if a host
  objects to the size.
- `otool -L` is unchanged (libiconv, libSystem only): gix brings no `-sys`, OpenSSL or SSH
  crates; zlib is pure Rust.
- Linux and Windows artifacts are unmeasured; the publishing follow-on carries the CI matrix.

### Evidence

| Claim | Source |
| :-- | :-- |
| Links and runs in the napi cdylib and the abi3 wheel; sizes and build times | [exp-002](../plans/plan-005-james-dixson-c37634/findings/exp-002-gix-in-addons.md) measurements table |
| No new dynamic dependencies | exp-002, `otool -L` output |
| Sync needs the `git` binary | `crates/pim-git/src/sync.rs:33`; exp-002 |
| sqlite and git stores both work through the bindings | `crates/pim-node/tests/verbs_roundtrip.rs` `verbs_roundtrip_git`; `crates/pim-py/tests/test_verbs.py` `test_verbs_roundtrip_git` |
