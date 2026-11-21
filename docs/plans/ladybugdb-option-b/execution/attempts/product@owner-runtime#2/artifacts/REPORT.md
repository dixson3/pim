# owner-runtime — attempt 2 report

## What this attempt did
Attempt 1 implemented the whole step and ran its receipts. Its session then ended while it was still waiting on a background
`check-h0 all` (that receipt was truncated) and before it wrote result.json. Attempt 2 inspected that attempt's artifacts and the
current checkout and preserved the work. It made **no product code changes**. It regenerated the step patch from the current
tree and reran every check in the foreground.

The checkout differs from attempt 1's recorded patch in one test-only way. After its patch was generated, attempt 1 raised
the owner idle timeout of the shared fixture in `crates/pim-owner/tests/owner_contract.rs` from 4000 to 60000 ms, so owners
cannot idle-exit mid-assertion under workspace load. Tests stop their owners explicitly. The idle-exit test still uses 300 ms
and asserts the exit.

## Implementation (unchanged from attempt 1; see owner-protocol.md, worktree-routing.md, lifecycle-evidence.json)
- New crate `crates/pim-owner` (lib + `pim-owner` binary): `locate.rs` (explicit / Git common dir / `--isolated`, via gix),
  `paths.rs`/`lock.rs`/`endpoint.rs` (private 0700 runtime/state dirs, startup/lifetime flocks, atomic endpoint, identity
  claims), `wire.rs` (framed JSON protocol v1), `owner.rs` (one LadybugStore Database per store, a Session per connection with
  its own replica/actor/app context, bounded connections/messages/timeouts, serialized writes, idempotent `run`/keyed commit,
  idle exit, orderly shutdown, online/offline maintenance), `client.rs` (handshake verification, auto-start of an absolutely
  located executable under the startup lock, never killing a live holder, `commit_unknown` + `request_status`, `RemoteSession`
  implementing the pim-core traits), `cli.rs`.
- `pim owner <init|start|status|stop|reconcile|locate|maintenance|serve|client>` in pim-cli. `owner` is added to GENERIC_VERBS and
  excluded from the JSON-args binding surface (CLI-only).
- `pim-ladybug`: `LadybugStore::checkpoint`, plus the test-only faults `HangBeforeCommit`/`HangAfterCommit` (feature fault-injection).
- New tests: `pim-owner/tests/owner_contract.rs` (15), `pim-ladybug/tests/recovery_contract.rs` (6), `pim-cli/tests/owner_cli.rs`.
- Patch: `owner-runtime.patch` (7 modified + 15 new files; reverse-applies cleanly; `make_patch.py` regenerates it).

## Checks (attempt 2, foreground; receipts/)
| check | command | outcome |
|---|---|---|
| owner-clients-and-worktrees | `cargo test --locked -p pim-owner --test owner_contract` | pass 15/15 |
| engine-crash-recovery | `cargo test --locked -p pim-ladybug --test recovery_contract` | pass 6/6 |
| stability | 3 more runs of each | 15/15 ×3, 6/6 ×3; no leftover owner processes |
| pim-owner / pim-ladybug / pim-cli / pim-app | `cargo test --locked -p <crate>` | 15 / 43 / 95 / 169 passed, 0 failed |
| workspace | `cargo test --locked --workspace --no-fail-fast` | 762 passed; 4 failed = surface_smoke `PIM_REGRESSION_*` env precondition only (baseline-triaged; covered by check-h0) |
| check-h0 all | `bash scripts/check-h0.sh all` | PASS |
| lint | `cargo clippy --locked --workspace --all-targets -- -D warnings`; `cargo fmt --all --check` | clean |

Native build: release:LadybugDB/ladybug/v0.22.3, storage 49, lbug =0.22.3, aarch64-apple-darwin.

## Overview disposition
No change. The owner runtime and the `pim owner` admin verb are added, but the pim CLI/app/document/binding default locators
still use the existing SQLite/Git routing (switching is staged for app-documents / defaults-retirement). The overview
statements ("SQLite and Git are storage options") remain true.

## Residual risks
- The pim CLI/app default store routing is not yet switched to owner/Git-common-dir Ladybug routing (later steps).
- Unix-only IPC (Unix sockets, flock, getpeereid/SO_PEERCRED). Linux x86_64 was neither built nor run here. Windows is not addressed.
- Copy/move detection depends on the per-user claims directory. If that directory is lost, only an endpoint record carried
  inside the store detects a copy.
- Crash recovery relies on the pinned engine's WAL contract. Power loss is not simulated (only process kill and damaged WAL tail).
- Mid-commit death is exercised through test-only hang hooks, not through a real native fault.
- macOS binaries dynamically link Homebrew OpenSSL (baseline finding).
