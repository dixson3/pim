# Repository evidence and change map

> Historical predecessor-era map, retained as evidence. The successor starts from the existing failed implementation, where several components below already exist. Its repair contract and worker role override this map's initial capture/import sequence: preserve the dirty implementation; never re-import the primary checkout over it. Use `references/code-investigation.md` for the current repair paths.

This map is planning evidence, not an assertion that future paths already exist. The spike report and receipts are copied under `references/spike/` for review portability. Product-source paths below resolve against the logical `repo` binding; no absolute developer path is part of the executable plan.

| Current source | Why it changes |
| --- | --- |
| `Cargo.toml`, `Cargo.lock`, `crates/pim-sqlite/` | Native artifact integration; final workspace/runtime dependency retirement |
| `crates/pim-core/src/journal.rs` | Existing append/replay boundary retained for transport; insufficient alone for atomic graph commit |
| `crates/pim-core/src/store.rs` | Concrete Projection and scratch cloning; replace transaction and graph-read boundary |
| `crates/pim-core/src/merge.rs` | Deterministic Rust fold and private metadata; extract backend-independent reducer without weakening semantics |
| `crates/pim-core/src/appspec/readiness.rs` | Graph queries, cycle reporting and fallible read propagation |
| `crates/pim-app/src/store.rs` | Backend dispatch and current Git-first/SQLite fallback discovery |
| `crates/pim-app/src/context.rs`, `crates/pim-app/src/config.rs` | Complete-command transaction scope, `_config`, app pins and request session context |
| `crates/pim-app/src/document/frozen.rs`, `crates/pim-app/src/document/persist.rs` | Freeze/resume/write serialization and original-event preservation |
| `crates/pim-sqlite/src/restore.rs` | Existing refusal/idempotency/publication behavior to port before crate removal |
| `crates/pim-cli/`, `crates/pim-node/`, `crates/pim-py/` | One owner/client path and real package distribution/compatibility |
| `crates/pim-regression/`, `scripts/check-h0.sh`, `docs/regression/` | Reloadable multi-app/current-format baseline and parity |
| `docs/adr/0001-journal-is-truth.md`, `0005-queries-in-rust-no-duckdb.md`, `0006-storage-backends.md` | Accepted authority retained; engine/default changes explicitly amended after approval |
| `docs/pim-edn/`, `docs/overview/` | Document lifecycle, defaults and implemented versus proposed explanations |

New planned components: `crates/pim-ladybug/` (transactional engine/schema/reducer adapter), `crates/pim-owner/` (local owner/client lifecycle/protocol), named integration-test targets listed by plan task, `scripts/check-ladybug-packages.sh`, and `scripts/bench-ladybug.sh`. Naming may be consolidated into an existing crate only by recording an equivalent interface and updating checks before the affected task is considered complete; it must not erase a required test or capability.

The checkout contains substantial unrelated and in-flight changes, including document/AppSpec work. Execution must capture a file/hash manifest and selected initial diff/untracked inputs, stage the source state into an isolated checkout, and prove baseline tests operate on that state. A clean HEAD worktree alone can omit required current inputs. No source-state capture or product execution has occurred during this planning turn.

Planning evidence supports feasibility: shared-owner transactions, sampled consistent projected snapshots, independent stores, stale direct readers, identity-aware startup and original-event transport. It does not prove native reducer equivalence, final package deployment, actual Git discovery or full application query parity. Those are explicit implementation/acceptance tasks.
