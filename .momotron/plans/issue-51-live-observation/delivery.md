# Delivery record for PIM #51

Momotron run `20261212-01` executes reviewed revision `f0acc0cb744c75e6a6f6bf8b58eea548d1adecaf02be70fbac58f3d5ff720227`. The dependency check found `0e6410313a64b1bc44b6aedc12251e05dad3efb0` on `origin/main` before execution. The feature checkout started at that revision.

## Measurements

The controller accepted and closed `measure`. Commit `fa4d8c6e0026d6c26978a57ef233ed213902ea93` records the benchmark, its raw traces and the report. An independent check of all 46 rows counted 800 eligible commit/viewer pairs, 800 observed at or beyond the probe sequence and 763 observed at the exact sequence. The raw data contains six zero-observer writer baselines across three storage paths and two sizes. [Measurements](../../../docs/observation/measurements.md)

## Prototype

The controller accepted and closed `prototype`. Commit `f0d81acd9bdd6f0642fd1b02c5bf1fe613a640d7` records the viewer and deterministic exercise. An independent `uv run scripts/test_observe_issue.py` run observed `db_busy` during the paused append, preserved the old cursor, and confirmed that the reconnected viewer matched a fresh authoritative read. The writer paused 472 bytes into a 1,021-byte validated command in a temporary store. [Prototype and trace](../../../docs/observation/prototype.md)

## Decision and published execution

Commit `c66fe6791e3fa8cc25cfe66c4f1e580911dec6bf` records the capability matrix, notification and lease tradeoffs, and the decision for PIM to provide an identifiable committed EDN read session in #73. The offline reader includes the decision. [Architecture](../../../docs/architecture.md#observe-a-running-plan)

The controller closed all three leaf tasks and the epic. `graph publish` reported `completed`, 99 artifacts and zero redactions. Offline `graph inspect` found 50 commands from genesis through head `2e13c7c45c812aaac7fb6d3af48d6a4168cd22e1db8f57ab74254c60089ffa24`. `graph verify` returned zero problems. The local publication is under `.momotron/plans/issue-51-live-observation/runs/20261212-01/` in the primary checkout.

## Independent review

The review reproduced the 46 benchmark summaries and both percentile bounds from the poll traces. It identified a missing second invocation on the same hook and an opportunity to validate the reconnect cursor independently. Commit `80159fdce4903e618cba263024c92d64f7c95e3f` addresses both findings after graph publication. The updated fixture records `design` invocation 1 cancelled and invocation 2 deciding and satisfied. It checks the final cursor against a separately framed digest of the expected bytes. The reader at `bc290d10fe9e4b88112fb1edf4e5eb17586faf79` pins that evidence. The original publication still verifies with zero problems.

## Maintainer checks

Clean feature head `bc290d10fe9e4b88112fb1edf4e5eb17586faf79` passed `cargo fmt --all --check`, `cargo clippy --workspace --all-targets -- -D warnings`, and `RUST_TEST_THREADS=2 cargo test --workspace` (898 passed, zero failed or ignored, 112 suites). The host was macOS arm64 with Rust 1.100.1, rustfmt 1.11.0-stable and Clippy 0.1.100. An earlier default-parallel run reached ten owner startup/response timeouts. The isolated serial owner run passed all 17 tests. The full bounded-concurrency workspace run passed twice, including the clean reviewed head.

Both offline and live `build-overview.py --check` checks passed, with live issue verification at 22:30:39 UTC on 2026-12-12. Playwright and axe-core verified 135 offline library pages at 1280px and 375px. The prototype test passed again against the final head and the published graph verified offline.

The merge `fd261b58b8860e9d50ae6ce1169a4a485dca9465` was pushed to `origin/main`. GitHub closed #51 at 22:47:58 UTC on 2026-12-12. Refreshing the reader changed only the state of #51 in the issue snapshot. The live check passed at 22:48:26 UTC.
