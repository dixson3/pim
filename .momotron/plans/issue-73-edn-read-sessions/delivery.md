# Delivery record for PIM #73

Momotron run `20261212-01` executes reviewed revision `df3af43176c808da5406a25c80b9d209f3d8d16919f93e389f12eabe32f0a3a1`. The feature worktree was created from pushed `origin/main` commit `242a0eb3ffa1a184a8326b474cc86c674b2d0f7c` after #51 closed.

The #51 merge `fd261b58b8860e9d50ae6ce1169a4a485dca9465` includes the [observation decision](../../../docs/architecture.md#observe-a-running-plan), [measurement report](../../../docs/observation/measurements.md) and [raw measurements](../../../docs/observation/measurements.json). The decision calls for one identifiable writer-synchronized EDN capture, releasing the lock before subsequent reads. Momotron retains responsibility for refresh timing and projection. This agrees with the reviewed #73 capture and binding requirements. Head notifications and lease proposals remain separate work.

## Capture

The controller accepted and closed `capture`. Commit `9bb9dae87a3d686e2a1c22b651aa4cdd4c6ca362` adds the detached graph and its store ID, chain head and sequence. It copies the main file and sidecar under a shared lock, then parses and replays the owned bytes after releasing the lock. An independent `cargo test -p pim-app --lib session_` passed both the compressed-base/sidecar case and the failed-capture lock-release case.

## Clients and controller recovery

The initial controller process stopped at its 30-minute prompt deadline. The client worker had produced a successful result naming 17 actual files. `graph execute --run 20261212-01` relaunched the existing controller and worker sessions with a two-hour timeout. The second controller prompt accepted and closed `clients` and dispatched `verify`.

Commit `d80185b6b874f99dd419247173f6cc6bd3d581ec` exposes the scoped read methods in Python and Node, sharing query dispatch, namespace overrides and the store identity, head and sequence. Independent package checks passed three Node cases and two Python cases covering read stability, refresh, mutation exclusion and live query parity.

## Verification and published run

Verification commit `d3c9c5f` records correlated writes and compaction, untouched-path queries against the old and fresh views, error and file preservation in each binding, and physical-load instrumentation. Commit `4ee38a2` rebuilds the reader. An independent paired run on both the 10-command and 1,024-command fixtures matched all ten query replies and confirmed one session capture with zero physical loads during queries. Opening the parent handle incurs a separate load. Across five recorded pairs, median total times went from 84.67 ms to 16.48 ms on the small fixture and from 351.16 ms to 56.47 ms on the large fixture. [Measurements](../../../docs/observation/read-session-measurements.md)

The controller closed all tasks and the delivery epic. `graph publish` reported `completed`, 121 artifacts and zero redactions. Offline `graph inspect` replayed 50 commands through `e4dbb6360ca3f68ab8fc6598f68822d39086b08cbcaae66ff57ce7b64e9f3b3d`. `graph verify` reported zero problems. The local publication is under `.momotron/plans/issue-73-edn-read-sessions/runs/20261212-01/` in the primary checkout.

## Independent review

The review found that a session could select an earlier process alias with different defaults, a failed session open could leave a previous write receipt visible, and removal of the store while capture waited for a lock could change the error code. Commit `d8b919d` resolves the named `run` command, checks its builtin and fixed operation, and clears the stale receipt. Commit `7bb802d` maps a missing main file under the lock to `not_found`. Targeted regressions passed for each case. Commit `3a03ec7` documents in-memory transaction copies separately from physical store loads. The corrections were integrated after graph publication in `39b301b`, with the reader pinned to that revision in `36236fc`.

## Maintainer checks

Clean feature head `36236fcd866f88a637e9ac78a46f68721ec4ad2c` passed `cargo fmt --all --check`, `cargo clippy --workspace --all-targets -- -D warnings`, and `RUST_TEST_THREADS=2 cargo test --workspace` (904 passed, zero failed or ignored, 112 suites). The host was macOS arm64 with Rust 1.100.1, rustfmt 1.11.0-stable and Clippy 0.1.100. Both release bindings were rebuilt. All 60 Python package tests and all 12 Node package tests passed. An independent benchmark rerun on the corrected bindings reproduced identical results for the ten queries at both sizes and one capture per session with zero loads during queries.

`build-overview.py --check` reproduced the reader and source baseline. The live `--check --check-issues` passed at 23:42:47 UTC on 2026-12-12. Offline Chromium and axe-core passed at 1280px and 375px with 136 library pages.

The merge `ea03e1f0e1d6e8920c4ccd4e45377d9b6e8f5d59` was pushed to `origin/main`. GitHub closed #73 at 23:58:45 UTC on 2026-12-12. Refreshing the reader changed only the state of #73 in the issue snapshot. The live issue check passed at 23:59:05 UTC, and the rebuilt guide passed offline Chromium and axe-core again at both widths.
