# ladybug-store — authoritative journal + rebuildable graph in one native transaction

Repo: `/Users/james/workspace/dixson3/pim-ladybugdb-option-b` (HEAD 1dcdd08 + captured baseline + baseline-native scaffold + core-boundary; nothing committed). Isolated diff of this task: `ladybug-store.patch` (14 files; reverse-applies cleanly to the working tree; regenerate with `make-patch.sh`).
Toolchain: rustc/cargo 1.100.0, Darwin arm64 (aarch64-apple-darwin). Native: LadybugDB `release:LadybugDB/ladybug/v0.22.3`, storage version 49, lbug =0.22.3 (verified by every constructor; native_artifact 11/11).

## What was implemented (`crates/pim-ladybug`)
- `schema.rs` — generic physical schema v1 (12 node tables, 7 rel tables) + documentation of keys, indexes, tombstones, status, provenance, incoming adjacency, cross-namespace rules. See `physical-schema.md`.
- `codec.rs` — lossless encoding: canonical JSON text for values (float_roundtrip), UINT64 lamports, hex ids, unambiguous JSON-array composite keys, exact original event payloads.
- `repo.rs` — the only Cypher: semantic operations (complete record load in 7 bulk queries, diff-based record upsert incl. hidden state and EdgeTo adjacency, events with identity re-check on read, namespace clocks, commits, request receipts, bounded scans, outgoing/incoming).
- `envelope.rs` — PIM-owned envelope, byte-level safe-open admission (`inspect`), DB header parsing, crash-safe no-clobber publication (`publish_new`).
- `store.rs` — `LadybugStore` (memory/persistent create/open, per-process one-object-per-canonical-store registry, import without re-stamping, verify, verified rebuild, consistent export) and `Session` (per-client connection/replica/app spec; `Transactional` with overlay savepoints; `GraphRead`; `run_request` idempotent request outcomes; `CommitOutcomeUnknown`; bounded writer-lock wait → `db_busy`). Feature `fault-injection` (test-only; enabled via self dev-dependency) injects a genuine native statement failure mid-commit, a lost commit acknowledgement, or genuine native read failures.
- `error.rs` — refusal taxonomy + stable codes + mapping to `pim_core::Error` (native failures never become `not_found`/empty).
- pim-core (minimal): `pim_core::build_iota` extracted from `Store::build_iota` (single event-construction rule, behaviour unchanged) and public `SavepointId::{new,index}`.
- No permanent Rust Projection on this path; transient fold only inside verify/rebuild.

## Checks (receipts/)
| check | command | result |
|---|---|---|
| journal-graph-atomicity | `cargo test --locked -p pim-ladybug --test atomic_store` | **pass 14/14** `check-journal-graph-atomicity.log` |
| current-format-refusals | `cargo test --locked -p pim-ladybug --test format_admission` | **pass 12/12** `check-current-format-refusals.log` |
| pim-ladybug all | `cargo test --locked -p pim-ladybug` | pass (14 + 12 + native_artifact 11) `pim-ladybug-all.log` |
| pim-core | `cargo test --locked -p pim-core` | pass `pim-core-all.log` |
| workspace | `cargo test --locked --workspace --no-fail-fast` | 735 passed; 4 failures = `surface_smoke` `PIM_REGRESSION_*` harness precondition only (same as baseline/core-boundary triage) `workspace-tests.log` |
| check-h0 all (supplies surface_smoke env) | `scripts/check-h0.sh all` | **PASS** `check-h0-all.log` |
| lint | `cargo clippy --locked -p pim-ladybug -p pim-core --all-targets -- -D warnings`; `cargo fmt --all --check` | clean `clippy.log`, `fmt-check.log` |

Mutation checks (run during development, code restored): disabling label-tombstone persistence fails `incremental_import_rebuild_and_reference_agree_on_hidden_state`; removing native BEGIN/COMMIT fails `genuine_native_failure_mid_commit_rolls_back_journal_and_graph`; removing the pre-open header check fails `truncated_corrupt_and_swapped_databases_are_refused_unchanged` (the native library then treats a truncated file as a new/checkpointing database).

## atomic_store coverage
memory + persistent command publishes events/graph/clocks/commit together and nothing before commit (observer session); rejected batches (inside/outside txn), wrong-namespace writes, rollback and failing bodies publish nothing; genuine native failure after writes inside the commit (duplicate PK) → original error, nothing visible, also after reopen, store reusable; request ids: commit, exact retry replay (no execution), cross-client replay, id reuse conflict, rejected request stays unknown, lost ack → `CommitOutcomeUnknown` then status committed and retry replays; savepoints; two threads/two replicas on one store serialize with clock catch-up and keep their replica, an independent store commits concurrently; bounded writer admission (db_busy, readers unblocked); lossless typed values (0.1, 5e-324, f64::MAX, -0.0, u64::MAX, i64::MIN, unicode/NUL strings, nested) through persistent reopen incl. edge props and custom ref kinds; two-replica merged history (concurrent LWW/union/max, label/edge/ref remove+re-add, comments, gates, close/reopen, tombstone, parallel identical edges, merged blocking cycle) imported shuffled (3 seeds) in chunks with duplicates — native records == Rust reference (visible + hidden, skeletons) after every chunk, export == original events (no re-stamping), clean rebuild == incremental, cycle preserved but new cycle-closing write refused; conflicting event at occupied stamp refused unchanged (also within one batch), exact re-import idempotent; export excludes uncommitted work and re-imports into a fresh identity; injected native read failures surface as internal_error (incl. admission), never empty/not_found; graph tampered directly in the DB file → verify detects, verified rebuild repairs from journal only (journal unchanged, incoming adjacency rebuilt).

## format_admission coverage
See `safe-open-evidence.json` (24 refusal cases + positive controls; every refusal checked twice against a recursive byte snapshot).

## Overview disposition
No change to `docs/overview/`: pim-ladybug is not wired into CLI/app/bindings and SQLite remains the shipped default; existing overview statements remain true. Command-level Ladybug behaviour will be described when routing/defaults change (app-documents / defaults-retirement).

## Residual risks / limits
- Not yet routed: pim-app/CLI/documents/bindings still use the reference/SQLite paths (later steps). Triggers are not dispatched by Ladybug sessions.
- Request outcome is supplied by the caller's closure; digest computation is the caller's (owner protocol) responsibility.
- `CommitOutcomeUnknown` from a real failing native COMMIT is mapped but only exercised via the injected lost-ack (a genuine COMMIT failure was not reproducible).
- Cross-process exclusion relies on the native file lock; in-process duplicate opens are refused by a process registry; owner lifetime/maintenance locks, replacement/restore under maintenance lock, and crash-during-commit recovery (`recovery_contract`) belong to owner-runtime.
- Power-loss durability is the pinned engine's WAL/checkpoint contract; fsync of envelope/staging/parent is done, not power-cut tested. No-clobber rename uses `renamex_np`/`renameat2`; Linux x86_64 not built/run here.
- Performance: record loads are 7 bulk queries; commits write only changed rows; no 10k-node measurement yet (scheduled with semantic-parity/defaults). Rebuild/verify hold a transient full fold in memory.
- Reads outside a transaction open a READ ONLY native transaction per call (consistent but not cross-call snapshots).
