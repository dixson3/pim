# Repair decision (proposed; awaiting the resource-decision gate)

Plan `ladybugdb-query-memory-repair`, node `diagnose-design`. Evidence: `diagnostic-report.md` (facts F1–F9, hypotheses H1–H4), `diagnostics.json`, `experiments/ledger.jsonl`. Budget: `repair-budget.json`; measurement procedure: `measurement-contract.json` (hash pinned in the budget). The gate approves the exact SHA-256 of this file and of `repair-budget.json`. Nothing here is implemented; no shipping path was edited.

Each change cites the fact it rests on. Changes without measured support are not proposed.

## D1. Session/connection-owned statement cache (F1)

`Session` owns one `Repo` (statement cache) for its connection lifetime instead of `Repo::new` per `native()` call. Store-level reads (`LadybugStore::read`) use a pooled connection with its own cache. Bound: at most 64 prepared statements per connection (`session_statement_cache_entries`); query texts are fixed strings, so the set is finite. Evidence: reused vs fresh `record` 0.60 vs 2.34 ms p95; narrow PK row 0.005 vs 0.131 ms (d04).

## D2. Primary-key equality for point reads; bulk `IN` only for real batches (F2)

`Repo::record(id)` and the per-id child queries use `MATCH (n:PimNode {id: $id})` (PRIMARY_KEY_SCAN, 1 tuple) instead of `WHERE n.id IN $ids` (SCAN_NODE_TABLE, N tuples). `records(Some(ids))` for multi-id pages is re-expressed as `UNWIND $ids AS i MATCH (n:PimNode {id: i})` only if its PROFILE shows a PK scan; otherwise per-id PK lookups within one read transaction. Acceptance must include PROFILE assertions in `query_read_contract`.

## D3. Narrow visible-state read distinct from merge reconstruction (F1, F5)

`GraphRead::node` reads only the visible node (node row, live props/labels/edges/refs/comments/gate resolvers), not hidden merge stamps. `merge_record` keeps the full 7-part reconstruction and remains the only input to merge, admission replay and `verify`. The Rust semantic reducer and full hidden state are unchanged for merge/admission/replay. Typed parity with the reference projection is tested through real app commands.

## D4. Checkpoint scheduling: bounded WAL with explicit, sized checkpoints (F6, H3)

Set the native auto-checkpoint threshold to 8 MiB (`auto_checkpoint_threshold_mib`), i.e. checkpoint before the WAL reaches the size (16.9 MB) observed to exhaust the 64 MiB pool. Default pool stays 64 MiB. Checkpoints are never disabled; max WAL is budgeted (`wal_growth_mib` 16) and every checkpoint is inside the measured command latency or reported separately with `checkpoint_completion_ms` ≤ 1000.

**Risk stated for the gate:** only an 8.7 MB label/close WAL was shown to checkpoint at 64 MiB on the 10k store. An edges-phase checkpoint at ≤ 8 MiB was not measured (write/memory experiment cap exhausted). If acceptance shows a checkpoint failure at 64 MiB, the budget fails; it must return to the operator for re-gating, not be raised by a worker.

## D5. Per-command bounded read cache for staging and admission (F5, H2)

Within one command, records loaded for admission and overlay fold are kept in an operation-scoped map (the overlay already holds touched records; admission `node()` reads consult it first). Bound: `operation_cache_mib` 16 and the command working set ≤ 32 MiB. Dropped at commit/rollback; never shared across commands or sessions; never a second authoritative projection. Overlay cloning per `apply` is retained for nested apply/savepoint rollback (measured 0.5 ms per 500 records, not worth changing).

## D6. Command size bound with a defined error (repair contract; F5)

Supported: commands up to 500 mutations (the original label command). Above 500, the command is rejected before staging and publication with error code `command_too_large`; journal, graph, clocks and receipts are unchanged. One command is never split into multiple commits. A larger supported size requires a new measurement and gate.

## D7. Readiness: single snapshot, memoised satisfaction, bulk edges (F3, F4)

- Run the whole readiness pass inside one native read-only transaction (one snapshot) on both in-process and owner paths.
- Memoise `satisfied()` per node within the pass.
- Load the namespace's live edges in bounded bulk pages once (bounded by the fixture size × page limit), instead of 2 RPC/queries per node.
- Owner: one coarse `Readiness` request executed owner-side in one snapshot, not one RPC per primitive.
- App: reuse the loaded nodes for titles and `NodeIds` instead of re-scanning all namespaces and re-fetching titles.

Errors propagate as errors; tests cover concurrent commits during readiness, namespace boundaries and typed parity.

## D8. Import/rebuild bound (F7)

`create_from_events` / rebuild already write into an unpublished staging store published atomically (`envelope::publish_new`). Persist the import in bounded native transactions inside the staging store (each ≤ the command working-set bound), checkpointing between them, and publish only after the full import and `verify`. A failure leaves the destination absent. Live-store `import_events` into an existing published store rejects batches above the bound with `command_too_large`. This keeps "no partial publication" while fitting the default pool.

## D9. Recovery-pending admission (F8)

Replace "read-only open first" for a store whose WAL indicates pending recovery with isolated recovery of a protected copy under the existing exclusive maintenance lock: copy store + WAL to a private staging directory, open read-write there (native replay), validate identity, envelope, native version and recovered contents (`verify`), then publish the recovered files atomically; refusal leaves original bytes identical. Never erase the WAL, bypass the precheck, restamp events or infer commit state from error text. Receipt resolution and keyed exact retry are tested against an actually recovery-pending store (reproducible as in x04). The no-request-ID path returns `CommitOutcomeUnknown` with an explicit reconciliation method (`export`/`verify` of the journal), never a silent replay.

## Budget summary (values in `repair-budget.json`)

| metric | value | basis |
|---|---|---|
| default_pool_mib | 64 | unchanged default; D4 risk stated |
| three_owner_rss_mib | 576 | 253 MiB measured idle-reading + 179 MB single-store peak at 64 MiB during writes |
| history_build_ms | 300000 | current ≈ 470 s projected; D1–D5 remove ≈ 2/3 of per-mutation read cost (H1, H2) |
| native_point_p95_ms | 1.0 | reused/PK prototype 0.005–0.6 ms; on-disk unmeasured after repair |
| owner_point_p95_ms | 2.0 | RPC adds < 0.5 ms (F4) |
| core_readiness_p95_ms | 5000 | currently ≥ 39 s projected; D7 |
| app_owner_readiness_p95_ms | 8000 | D7 plus serialization |
| write_command_p95_ms | 2000 | 500-label now 5.1 s, 99% staging reads (F5) |
| startup_p95_ms | 500 | open 146 ms, owner cold start 203 ms p95 |
| wal_growth_mib | 16 | D4 |
| disk_growth_mib | 128 | 50 MB import + measured per-command growth |
| checkpoint_completion_ms | 1000 | 140–161 ms measured |
| connection_limit / queue_limit | 64 / 64 | owner defaults |
| cache_limit_mib / command_working_set_mib | 16 / 32 | D5, D6 |

Targets H1–H3 are projections, not measurements on a repaired build. Final acceptance measures them on the full 10k/20k command-built history per `measurement-contract.json`; any miss fails and is returned to the operator.

## Not chosen

- Larger default pool (256 MiB): does not reduce write latency (F5) and raises the three-owner floor; rejected as default.
- Optimising IPC alone: disproved (F4).
- Disabling or deferring checkpoints: not allowed by the contract.
- Native engine switch or format change: out of scope.
