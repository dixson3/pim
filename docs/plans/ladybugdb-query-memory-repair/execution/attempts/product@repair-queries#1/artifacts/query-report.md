# repair-queries report (plan ladybugdb-query-memory-repair, attempt product:repair-queries#1)

**Outcome: failed.** The three required query contracts pass on the final bytes. A preserved regression, `recovery_contract::repeated_kills_at_arbitrary_points_recover_a_committed_prefix`, now fails intermittently: after SIGKILL the reopen is refused with `Checksum verification failed, the WAL file is corrupted`. It failed 0/30 on the pre-change sources and 4/30 on the repaired sources, measured serially under the same conditions (section 4). This node does not claim success while a preserved recovery check regresses.

Approved inputs were unchanged throughout: budget `8585d33e…`, design `5e915f2a…`.

## 1. What changed (designs D1, D2, D3, D7)

Pre-change copies are in `artifacts/pre/`, hashes in `pre-change-sha256.txt` and `post-change-sha256.txt`, and the full diff in `repair-queries.patch`.

| design | change | files |
|---|---|---|
| D1 | `StatementCache`: a bounded LRU of prepared statements with `STATEMENT_CACHE_ENTRIES = 64` (budget `session_statement_cache_entries`). A `Session` owns one for its connection lifetime, and `Repo::shared` borrows it for reads, staging and commit. A statement whose execution fails is dropped from the cache. `OpCounts` (prepares, executions, read txns, cached) is instrumentation only. `unsafe impl Send for StatementCache`, with the safety argument in the code: the cache moves only together with its connection, which lbug already marks `Send + Sync`; the cache is not `Sync`. | `pim-ladybug/src/repo.rs`, `store.rs` |
| D2 | Point reads anchor on `(n:PimNode {id: $id})`, a primary-key scan. Multi-id `records(Some)` reads one PK lookup per id, because PROFILE showed `UNWIND … MATCH {id: i}` joins doing a 2000-tuple `SCAN_NODE_TABLE`. Range, namespace and scan statements use parameters (`$every_ns`, `$ns`, `$lo`, `$hi`, `$lim`), so their texts are fixed and the cache stays small. | `repo.rs` |
| D3 | `Repo::visible_node` / `GraphRead::node` is a narrow visible read: it is PK-anchored and assembles no merge state for the caller. `merge_record` / `record` keeps the full 7-part reconstruction, which still feeds merge, admission replay and `verify`. The Rust reducer and hidden state are unchanged. | `repo.rs`, `store.rs` |
| D7 | `GraphRead` gains `live_node_ids`, `namespace_adjacency` (bulk, 2 statements), `read_snapshot` and `readiness_view(ReadinessQuery) -> ReadinessView` (report, titles, live ids per namespace). The defaults keep the old behaviour. Readiness reads the namespace once, uses bulk adjacency for in-namespace nodes, memoises `satisfied()` per pass, and falls back to point reads for nodes outside the namespace. The `Session` snapshot is one native `READ ONLY` transaction; nested calls join it. Inside a write transaction the writer lock holds state stable and the overlay is merged by the point reads (bulk forms are disabled). Owner: a coarse `Request::Readiness`, with `PROTOCOL_VERSION` bumped from 1 to 2 so mismatched peers are refused at handshake. `RemoteSession::readiness_view` is one round trip. App: the `readiness` verb makes one `readiness_view` call; `NodeIds::from_groups` builds display prefixes from the view's live ids instead of scanning every namespace and re-fetching titles. | `pim-core/src/read.rs`, `appspec/readiness.rs`, `pim-owner/src/{wire,owner,client}.rs`, `pim-app/src/{builtins/readiness,store,ladybug}.rs` |

No other shipping defaults changed: pool, checkpoint and write paths are untouched (D4/D5/D6 belong to `repair-writes`).

Test-only change to inherited code: `pim-core/tests/storage_contract.rs::read_errors_propagate_through_readiness_never_empty`. The `(Fault::Node, 0)` case expected a `node()` call that D7 no longer makes, because in-namespace nodes now come from `nodes_in`. The case moved to a fixture with a cross-namespace blocker, which `node()` still reads, and it still asserts the injected error propagates. All other cases are unchanged. The file was untracked and I edited it without snapshotting it first, so its pre-change bytes are reconstructed by inverting the exact edit (`pre/crates/pim-core/tests/storage_contract.rs.reconstructed`).

## 2. New contracts (required checks)

- `pim-ladybug/tests/query_read_contract.rs`, 8 tests:
  - PROFILE of the exact `point_read_statements()` texts at 2000 nodes shows a PK scan with ≤ 10 tuples per operator; the negative control (the old `IN` form) scans ≥ 2000.
  - A warm session prepares 0 statements per point read (7 executions, 1 read txn); a cache bound of 3 still returns correct results.
  - Parity with the Rust reference projection: node, merge_record (hidden state), adjacency, scans with every cursor, all_nodes, live ids, bulk adjacency and `readiness_view` under both gate rules and both display modes. The fixture includes a skeleton, tombstone, closed and gate nodes, a cross-namespace blocker, label/edge removal and comments.
  - A readiness pass is 1 read transaction and 9 statements whether the namespace has 20 or 200 nodes; the point-primitive shape it replaces ran 408 statements at 200 nodes.
  - A snapshot stays stable while another session commits and checkpoints.
  - A concurrent writer's commands are never half-observed.
  - Injected read faults, including faults part-way through a snapshot, are errors, and the session recovers afterwards.
  - A write transaction sees its own pending writes; other sessions don't.
  - Statement reuse never serves stale data.
- `pim-owner/tests/query_snapshot_contract.rs`, 4 tests against the real `pim-owner` binary:
  - One owner request per readiness view, with parity against the reference of the owner's own export and against the per-primitive RPC shape.
  - Namespace boundaries hold.
  - Concurrent commits are never half-observed.
  - Transaction isolation holds.
  - A stopped owner is an error.
- `pim-app/tests/query_app_contract.rs`, 2 tests, with history built only through real app commands (init/bind, create, edge add including cross-namespace, close, `gate.resolve`):
  - The verb's JSON and human output match the reference projection and the pre-repair rendering on `ladybug-memory:` and on `ladybug:` served by an in-process owner.
  - The report costs 1 owner request against more than 3 per node for the old shape.
  - Later commits are seen.
  - Concurrent app commands are never half-observed.
  - A shut-down owner is an error.
  - Display prefixes equal the all-namespace index.

## 3. Final receipts (final bytes; `receipts/ledger.jsonl`)

| receipt | command | result |
|---|---|---|
| 32 | `cargo test --locked -p pim-ladybug --test query_read_contract` | exit 0, 8 passed |
| 33 | `cargo test --locked -p pim-owner --test query_snapshot_contract` | exit 0, 4 passed |
| 34 | `cargo test --locked -p pim-app --test query_app_contract` | exit 0, 2 passed |
| 30 | `cargo clippy --locked --workspace --all-targets -- -D warnings` | exit 0 |
| 28/31 | `rustfmt --edition 2024 --check` on all changed files | exit 0 (the pre-change copies were already rustfmt-clean) |
| 35 | `cargo test --locked -p pim-core` | exit 0 (8 binaries) |
| 36 | `atomic_store` | exit 0, 14 passed |
| 37 | `pim-regression --test ladybug_parity` | exit 0, 5 passed |
| 13–17, 19 | `query_write_memory_contract` 3, `format_admission` 17, `owner_contract` 15, `pim-app` all | exit 0 (run before the final rustfmt/clippy-only edits) |
| 15, 22, 25 | `recovery_contract` | **intermittent failure**, see section 4 |

Not run in this node: the full workspace entrypoint, installed-package/Node/Python binding rebuilds (the protocol bump to 2 means previously built packaged owners and clients refuse each other until they are rebuilt, and `integrate-measure` owns that), and release-build latency measurement against the budget (owned by `integrate-measure` / `verify-final`).

## 4. The recovery regression (blocker)

`recovery_contract::repeated_kills_at_arbitrary_points_recover_a_committed_prefix` SIGKILLs a child that is committing in a loop, then reopens. Failure: `LadybugStore::open` → `Native(Storage exception: Checksum verification failed, the WAL file is corrupted.)`.

| build (serial, same host, full suite) | failures | receipt |
|---|---|---|
| pre-change sources in a disposable copy (10/10 hashes verified) | **0/30** | 23 |
| predecessor attempt repair-recovery#2 | 0/20 | (dependency output) |
| repaired, full suite | 1/1 + 1/20 + **4/30** = 6/61 (repeated-kills alone filtered: 0/10) | 15, 21, 22, 25 |
| repaired **without** the session statement cache (disposable copy, `Repo::new` per call) | **6/30** | 26 |

One-sided Fisher exact test: repaired 4/30 vs baseline 0/30 gives p = 0.056; repaired 6/61 vs pre-change 0/50 gives p = 0.025; all repaired-read builds 12/91 vs 0/30 gives p = 0.027.

Interpretation, kept separate from fact:
- Fact: the error comes from the native engine refusing to open a WAL whose checksum fails after process death.
- Fact: removing the D1 statement cache does not remove it.
- Hypothesis (not verified): faster read paths (D2/D3) change commit timing so more kills land inside a WAL record write, and the engine then refuses the torn tail instead of truncating it. If so, the defect is an engine/recovery property the timing now exposes, not a wrong read.
- Not established: whether this is reachable without SIGKILL, and whether it amounts to data loss or only refusal (the test fails at open, before any content comparison).

No product code was changed to hide it. Fixing it belongs in recovery/engine admission (repair-recovery's D9 scope) or needs an operator decision; it should not be masked in this node.

## 5. docs/overview

Not updated, which leaves a concrete open item. `docs/overview/source-map.json` pins `crates/pim-core/src/appspec/readiness.rs` (sha `85ee653f…`, ranges 1–24 and 204–216). This attempt changed that file to sha `a3f7c4ee…`, so the pin drifts and range 204–216 now excerpts the new `readiness()` wrapper instead of `satisfied()`. The readiness rules described in `overview.md` are unchanged. Implemented behaviour that the overview should eventually describe: single-snapshot readiness, the coarse owner readiness request and protocol 2. Regenerating it needs the authoring-tools renderer plus new prose; deferred to the rework of this node or to `integrate-measure`.

## 6. Process notes

- Diagnostic probe `crates/pim-ladybug/tests/zz_probe_profile.rs` was used and deleted. Its PROFILE and snapshot results are what D2 and D7 rely on: an open read snapshot stays stable while another connection commits (4 ms) and checkpoints (24 ms), with no blocking.
- Disposable copies under the session scratchpad (`…/edf32214-…/scratchpad/{baseline→nocache}`) held the baseline and no-cache experiments; nothing from them entered the repo.
- Running `cargo test --no-fail-fast` processes under this session's own `pi` process are the harness's deferred test runner (own execution chain). The unrelated pid 97972 was not touched.
- Nothing committed, no gate resolved, no live store touched.
