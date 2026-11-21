**PIM needs a sufficient native memory budget, but operators should not have to calculate it from node count.** With the inspected `lbug = "=0.22.3"` implementation, the pool limit is chosen at database construction. Memory usage changes within that limit; I found no public runtime pool-resize API. A configurable fixed budget, changed through owner restart, is the practical near-term approach.

This investigation was read-only. The reported 64 MiB failures on the 10k/20k fixture are inputs to this assessment, not independently reproduced results.

**Configuration and resizing**

[EngineConfig, lines 15–58](/Users/james/workspace/dixson3/pim-ladybugdb-option-b/crates/pim-ladybug/src/engine.rs:15) defaults to:

- 64 MiB buffer pool;
- two execution threads;
- 256 GiB maximum database size;
- 8 MiB automatic-checkpoint threshold.

The 256 GiB setting is a database/virtual-address bound, not allocated resident memory. The buffer budget is per `Database`, not a total process-memory limit.

There is already an operator control: `owner serve --buffer-pool-bytes`, wired into `EngineConfig` in [owner CLI lines 92 and 352](/Users/james/workspace/dixson3/pim-ladybugdb-option-b/crates/pim-owner/src/cli.rs:92). However, ordinary auto-start flags do not expose it, and create/restore paths still use defaults. Programmatic auto-start can forward arguments through `ClientOptions.serve_args` ([client.rs:268](/Users/james/workspace/dixson3/pim-ladybugdb-option-b/crates/pim-owner/src/client.rs:268)). Configuration therefore needs consistent propagation across startup, restoration and rebuilding.

In the pinned native source:

- Rust’s `buffer_pool_size()` modifies `SystemConfig`, supplied to database construction ([database.rs:86](/Users/james/.cargo/registry/src/index.crates.io-1949cf8c6b5b557f/lbug-0.22.3/src/database.rs:86)).
- Native construction sizes the eviction queue from the budget and, outside `BM_MALLOC`, creates a temporary-page virtual-memory region with that size ([buffer_manager.cpp:78](/Users/james/.cargo/registry/src/index.crates.io-1949cf8c6b5b557f/lbug-0.22.3/lbug-src/src/storage/buffer_manager/buffer_manager.cpp:78)).
- The buffer manager exposes memory-limit/usage getters but no resize setter ([buffer_manager.h:199](/Users/james/.cargo/registry/src/index.crates.io-1949cf8c6b5b557f/lbug-0.22.3/lbug-src/src/include/storage/buffer_manager/buffer_manager.h:199)). An atomic limit field does not establish resize support.

Passing zero selects native startup sizing based on available system memory ([database.cpp:116](/Users/james/.cargo/registry/src/index.crates.io-1949cf8c6b5b557f/lbug-0.22.3/lbug-src/src/main/database.cpp:116)). That is startup automation, not dynamic adaptation or a dataset-sizing algorithm.

**What actually scales**

The persistent database does not require every stored page to remain resident. Reservation attempts evict pages or reclaim through the spiller; when reclamation cannot satisfy the request, they fail ([buffer_manager.cpp:437](/Users/james/.cargo/registry/src/index.crates.io-1949cf8c6b5b557f/lbug-0.22.3/lbug-src/src/storage/buffer_manager/buffer_manager.cpp:437)). In-memory database pages cannot be flushed through the same eviction path.

Therefore, sufficient memory depends on the operation’s concurrent working set, including non-evictable allocations, rather than simply the total graph size. Neither a universally constant budget nor a fixed bytes-per-node formula is established.

A PIM node count omits considerable storage. [Schema lines 89–137](/Users/james/workspace/dixson3/pim-ladybugdb-option-b/crates/pim-ladybug/src/schema.rs:89) define:

- separate node tables for properties, labels, edges, references, comments and gates;
- seven relationship tables connecting these records;
- events, commits, request outcomes, namespace clocks and applied-command receipts;
- primary keys on every node table.

A logical edge is a `PimEdge` node plus `HasEdge`/`EdgeTo` relationships. Property strings, comments, tombstoned state and mutation history can grow independently of visible node count. Journal envelopes also occupy Rust memory outside the native pool.

Checkpointing adds another workload dimension: storage checkpoint walks node and relationship tables ([storage_manager.cpp:430](/Users/james/.cargo/registry/src/index.crates.io-1949cf8c6b5b557f/lbug-0.22.3/lbug-src/src/storage/storage_manager.cpp:430)); primary-key checkpoint writes index headers, disk arrays and overflow storage before publication ([hash_index.cpp:798](/Users/james/.cargo/registry/src/index.crates.io-1949cf8c6b5b557f/lbug-0.22.3/lbug-src/src/storage/index/hash_index.cpp:798)).

**Unproved hypothesis:** transaction or checkpoint peaks, including index work, explain the fixture failures. Source inspection establishes relevant mechanisms, not the failing allocation.

**Startup versus hydration**

Normal journal-store startup **reuses the persistent native graph**. [open_journal_inner:965](/Users/james/workspace/dixson3/pim-ladybugdb-option-b/crates/pim-ladybug/src/store/authority.rs:965) opens the journal, obtains history, checks the applied head and opens the native store. Missing native storage produces “rebuild required”; it is not silently rebuilt.

There is nevertheless a full-history cost:

- An empty journal cache walks and validates the complete chain ([Git reload:829](/Users/james/workspace/dixson3/pim-ladybugdb-option-b/crates/pim-git/src/authority.rs:829)).
- `history()` clones that chain and validates it again ([history:1247](/Users/james/workspace/dixson3/pim-ladybugdb-option-b/crates/pim-git/src/authority.rs:1247)).
- Catch-up returns immediately when applied head equals journal head. Otherwise, it obtains full history and materializes only the unapplied suffix ([catch_up:1324](/Users/james/workspace/dixson3/pim-ladybugdb-option-b/crates/pim-ladybug/src/store/authority.rs:1324)).

Native admission also performs read-only metadata opening before writable opening. Recovery-pending storage follows isolated recovery and validation ([store.rs:621](/Users/james/workspace/dixson3/pim-ladybugdb-option-b/crates/pim-ladybug/src/store.rs:621)).

A full rebuild is substantially heavier: it creates an isolated candidate, materializes every command, collects and sorts events, loads stored records, independently folds all events, compares results, then checkpoints before publication ([authority.rs:1570](/Users/james/workspace/dixson3/pim-ladybugdb-option-b/crates/pim-ladybug/src/store/authority.rs:1570)). Several complete representations coexist. Native pool tuning alone cannot bound that Rust-side memory.

**Recommended scope for Momotron**

First, retain the persistent native materialization and expose one consistent fixed-budget setting across owner startup and maintenance. Choose its default through measurement. Support resizing by draining and closing the owner, then reopening with the new budget. This requires no dependency-pin change or graph-format change.

Adaptive startup sizing could later choose a bounded budget using host resources and recorded workload measurements. Automatic restart/retry needs additional correctness work: an operation may already be journal-committed but awaiting native application. Recovery must resolve that outcome and catch up, preserving request identity; it must not blindly resubmit a mutation. Repeated restarts also repeat history validation.

Live resizing would require native implementation/API work, including queue/region capacity and concurrent allocation handling. It is outside a configuration-only change.

Layout candidates should remain hypotheses until measured:

- Consolidate common small properties into `PimNode` columns to reduce child records and relationships, while preserving per-field merge provenance.
- Reduce duplicated native event/history payloads where the authoritative journal can serve them. This requires redesigning native verification, recovery, export and replay assumptions.
- Reconsider edge-as-node representation only if measured costs justify changing edge identity, provenance, tombstones and traversal semantics.

Adding indexes is not an established memory fix: the current schema already creates primary-key indexes, and additional indexes add write/checkpoint work.

**Prioritized follow-up experiments—not run**

1. Sweep fixed budgets, for example 128/256/512 MiB, on the failing fixture. Separate import, checkpoint, clean reopen, pending catch-up and rebuild; record failure phase, latency and peak RSS.
2. Hold visible graph size constant while varying history length. Measure cold owner startup and full-history validation separately.
3. Hold node count constant while varying edges, properties, payload sizes and command batch sizes.
4. Test restart with a changed budget after journal publication but before native application; verify request identity, catch-up and graph equivalence.
5. Only then compare layout or checkpoint-policy changes against the same correctness oracle.

For the immediate integration, sufficient fixed headroom and reliable persistent reopen/mutation deserve priority. Adaptive resizing and schema optimization can follow measured bottlenecks.
