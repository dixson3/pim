# diagnose-design report (plan ladybugdb-query-memory-repair, attempt product:diagnose-design#1)

No shipping code changed. Probes were added only to the non-published diagnostic harness `crates/pim-regression/src/bin/pim-repair-repro.rs`, with modes `refhist`, `writeprobe`, `readprobe` and `repoproto`, plus `scripts/repair/build-diagnostics.py`. Every number below comes from `.repair-evidence/experiments/<name>.stdout`, whose sha256 is in the ledger. `diagnostics.json` holds 64 measurements derived mechanically from those files.

Host: macOS arm64, Apple M5, 10 cores, 24 GiB, release build. The host is shared and interactive; load average was 0.7–2.6 during the runs. These are characterisation numbers, not acceptance numbers.

## Experiment budget (repair contract limits)

| | used | limit |
|---|---|---|
| write/memory experiments | 16 (12 capture + d02, d03, d04, d08) | 16 |
| full failing-history reproductions | 1 (x11, capture) | 1 |
| aggregate wall time | 833 s | 5400 s |
| max sampled process-tree RSS | 471,296 KiB (d03, 256 MiB pool) | 2 GiB |
| per small experiment | max 101.1 s | 120 s |
| point-read samples per variant | 100 | 100 |

The write/memory cap is **exhausted**. No further pool, command-size or checkpoint experiments are possible in this successor's diagnosis phase.

Diagnosis experiments:

- d01: 10k/20k reference history through the edges phase, built on the in-memory reference store with the same plan (`901dc6b5…`): 300 commands, 30,000 events, 0 conflicts, 1.4 s.
- d02: one-transaction import of d01 at a 64 MiB pool. **Failed.**
- d03: the same import at a 256 MiB pool, then 25 real commands.
- d04: in-memory `Repo` prototype on N=2000.
- d05: direct read probe on a copy of d03 at 64 MiB.
- d06: owner read probe. Failed by design: byte copies share a store UUID, so the owner refused them with `DuplicateIdentity`.
- d07: owner read probe on three distinct stores.
- d08: the d03 command workload at the default 64 MiB pool, starting from a copy of d03 after its checkpoint.

## Observed facts

### F1. A point read prepares statements again on every call

`Session::repo()` (store.rs) builds a new `Repo`, and so a new statement cache, for every call to `native()`. `Repo::record` runs 7 statements, plus BEGIN and COMMIT for the read transaction. So each `Session::node`/`merge_record` prepares 7 statements and executes 9.

Measured in d04, the in-memory prototype at N=2000, with p95 over n=100 samples:

| variant | p95 ms |
|---|---|
| `record` (7 queries), fresh Repo, autocommit | 4.405 |
| `record`, fresh Repo, read txn | 2.337 |
| `record`, reused Repo, autocommit | 0.565 |
| `record`, reused Repo, read txn | 0.604 |
| `outgoing`, fresh vs reused, read txn | 0.492 vs 0.157 |
| narrow node row by PK equality, fresh prepare vs reused | 0.131 vs **0.005** |

On disk at 10k/20k (d05, 64 MiB pool): `node` has p95 3.74 ms and p50 3.30 ms. `merge_record` has p95 3.83 ms. A fresh session per read has p95 3.50 ms. `outgoing` has p95 0.355 ms and `incoming` p95 0.561 ms. The first (cold) read takes 3.44 ms.

### F2. A singleton `IN $ids` lookup scans the whole node table

PROFILE output (d04):

- `WHERE n.id IN [id] AND n.has_record` gives SCAN_NODE_TABLE with **2000 tuples**, then FILTER, then FILTER.
- The `HasProp` join with `IN` gives SCAN_NODE_TABLE with 2000 tuples, then FILTER, then SCAN_REL_TABLE.
- `{id: $id}` primary-key equality gives PRIMARY_KEY_SCAN_NODE_TABLE with **1 tuple**, and the same applies to the join form.
- `incoming` through `EdgeTo` already uses PRIMARY_KEY_SCAN with 1 tuple.

All 7 queries in `Repo::records(Some(ids))` use the `IN` form. A point record read therefore makes 7 full scans of `PimNode`, and the cost grows with N. This is why `node` costs about 3.3 ms at 10k while `outgoing`, a single PK-anchored query, costs about 0.32 ms.

### F3. Readiness does not finish at 10k within 25 s, on any path

`readiness_with` calls `nodes_in` (20 scan pages) and then, for each node, `outgoing`, `incoming` and `node` through `satisfied()`. `satisfied()` results are not memoised.

| path (10k/20k, 64 MiB) | primitives done in 25 s | outcome |
|---|---|---|
| native core, in process (d05) | 19,955 (node 6427, out 6440, in 7068) | deadline |
| app `readiness` builtin, local (d05) | 19,625 | deadline |
| core over owner RPC (d07) | 19,095 | deadline |
| app builtin over owner (d07) | 19,135 | deadline |

About 6.4k of 10k nodes were evaluated in 25 s, which projects to roughly 39 s or more for core readiness. The app path also runs `NodeIds::new`, which scans all nodes across all namespaces, plus one `node()` lookup per ready node for its title.

Each primitive is its own read transaction, so a whole readiness pass does **not** observe one snapshot. This comes from the code; the probe did not test it with a concurrent writer.

### F4. RPC is not the dominant cost

Owner point `node` p95 is 3.31 ms against 3.74 ms direct, and owner `outgoing` p95 is 0.351 ms against 0.355 ms. Owner readiness throughput is within 5% of direct throughput. The cost is native per-call cost (F1, F2), present before IPC, so coarse owner operations alone cannot close the gap.

### F5. Write latency is Rust-side staging made of reads, not native commit

500-mutation label command at 10k/20k (d08, 64 MiB, n=20):

- total p95: 5,116 ms
- **stage p95: 5,093 ms**
- commit p95: 27.6 ms

d03 at 256 MiB is similar: total 4,790, stage 4,766, commit 25.8. A larger pool does not help.

Per mutation, staging costs about 9.9 ms. Admitting a `LabelAdd` makes 2 `node()` reads (d04 counts 1,000 reads per 500 label adds), and folding the overlay makes 1 `record()` read on first touch. That is about 3 × 3.3 ms of F1/F2 reads, which matches the 9.9 ms. An edge add with `blocks` makes 5 reads (4 `node` + 1 `outgoing`).

The in-memory attribution for the same 500 records (d04) is small: admission over the projection 0.52 ms, load+reduce 0.81 ms, overlay clone 0.52 ms, native upsert statements 7.4 ms, commit 0.36 ms.

`apply` clones the overlay once per call, and savepoints once each. That cost is measurable but minor (0.5 ms per 500 records).

### F6. Checkpoint memory: what passes and what fails at the 64 MiB default

- An explicit checkpoint of an **8.70 MB** label/close WAL on the 10k store at 64 MiB **succeeded in 161 ms** (d08). Peak self RSS was 179 MB, and no auto-checkpoint occurred.
- At 256 MiB, an explicit checkpoint of a 10.85 MB WAL took 140 ms (d03).
- The post-commit checkpoint fault at 64 MiB happened with a WAL of **16.9 MB** in the edges phase at 10k (x11, command 164) and in the labels phase at N=2000 with 36 MiB (x07).
- No experiment covered an edges-phase checkpoint at 10k with a WAL of 8 MiB or less. **This is the main open risk of the proposed design (D4).**

### F7. Import as one transaction does not fit the default pool

A 30,000-event import, `create_from_events`, in one native transaction failed at 64 MiB after 4.2 s with "buffer pool is full" (d02). At 256 MiB it succeeded in 6.5 s with RSS 375 MB.

Import (`import_events` / `create_from_events` / rebuild) is not the fixed command workload. It is still a product path and currently has no defined bound.

### F8. Recovery-pending admission and request IDs (code and capture evidence; no new experiment)

- `write_txn` maps any COMMIT error to `CommitOutcomeUnknown { request_id: None }`, and `persist` attaches the request ID when one exists. The direct bench path (`Session::apply` with an implicit command) never carries a request ID. The historical failing run therefore had no receipt to look up, and that holds by construction.
- x04 (capture): after a pool exhaustion inside a transaction, `LadybugStore::open` was refused: "Cannot open database in read-only mode while checkpoint recovery is pending". Safe-open performs a read-only open before admission, so a valid store with pending recovery cannot be opened, and its receipts cannot be resolved.
- x07 and x11 (capture): after a post-commit checkpoint failure the store reopened and the batch was durable. A reopen does not always hit the pending-recovery refusal.

### F9. Memory and startup

- Owner RSS on a 10k store: idle 74 MB, 115 MB after point reads and readiness.
- Three owners on three distinct stores (10k, 10k, 2k nodes) after 100 reads each: **253 MiB total** (63, 98, 94 MB). No store was building during this measurement.
- Client process: 31 MB.
- Startup: direct open p95 146 ms (p50 11 ms, n=5). Owner cold start to connect p95 203 ms (p50 75 ms, n=3).
- Disk: 50.1 MB after the 10k import. Command workload growth: +21.3 MB over 25 commands (d03) and +14.8 MB over 22 commands (d08).

## Hypotheses (not verified)

- H1: Session-owned prepared statements plus PK equality bring `node` p95 at 10k below 1 ms. The basis is F1/F2: the reused Repo `record` at N=2000 is 0.6 ms with 7 scans, and PK equality removes the scans. This is not measured on a repaired build.
- H2: With F1/F2 fixed and a per-command read cache, the 500-label command falls below 2 s. The command makes about 1,500 point reads, so fewer than about 1 ms per read plus the measured 30 ms commit lands there.
- H3: A WAL checkpoint threshold of 8 MiB keeps every automatic checkpoint at 10k within 64 MiB, including the edges phase. Supported only by F6: 8.7 MB passes and 16.9 MB fails. The edges phase and the auto-checkpoint path at 8 MiB are **untested**.
- H4: The historical 3.13 GB, 22-minute run absorbed commit-unknown faults through `pim-ladybug-bench`'s per-edge retry on any error. This is carried over from capture, still unverified, and outside the RSS cap.

## Disproved or unsupported hypotheses

- "IPC is the bottleneck": disproved (F4).
- "Native commit or row rewrite dominates writes": disproved (F5). Commit is about 0.5% of the command time, and persist already diffs records.
- "A larger pool fixes write latency": disproved. Write latency at 256 MiB is about the same as at 64 MiB.
- "The checkpoint fault is a fixed working set that always exceeds 64 MiB at 10k": disproved. An 8.7 MB WAL checkpointed at 64 MiB (F6).

## Gaps (honestly not covered)

- The planned variety commands in the probe (tombstone, gate resolve, cross-namespace edge, cycle rejection, 100-edge commands) did **not** run in d03/d08 because of the 100 s internal deadline. Tombstones, gates, cross-namespace links and cycles therefore have **no diagnosis measurements**. The fixture covers labels, gate-kind nodes and closes only.
- Concurrent commits during readiness were not measured. The single-snapshot claim comes from the code.
- Completed readiness wall time was not measured (lower bound only).
- No complete command-built 10k history was run in this node (the full run and the write cap are exhausted). History-build time is projected from per-phase timings: about 470 s on the current implementation (create 100 × 0.47 s, edges 200 × 1.5 s, labels 20 × 5 s, closes 50 × 0.39 s).
- The three-owner RSS figure was taken while no owner was building.
- An observation without diagnosis: in d06 an auto-started owner with `--idle-timeout-ms 60000` had not exited after 101 s idle. It was stopped through `pim-owner stop`, its orderly path. The cause is unknown and the case is reported, not fixed.
- The unrelated `recovery_contract` process (pid 97972) was left untouched.

## docs/overview

No change. Diagnosis adds only non-shipping probes and evidence. Implemented, accepted and proposed behaviour are all unchanged, and the proposed design is not yet approved. The overview is to be updated by the repair tasks after the resource-decision gate.
