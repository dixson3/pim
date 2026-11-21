The selected design requires a new **command-journal authority boundary**, not merely moving the existing event inserts earlier. Today `Session::commit_with` delegates to `LadybugStore::persist`, which commits original events, graph records, clocks, and optional request receipts together in Ladybug.

I inspected the specified dirty worktree read-only. No files changed, builds, native probes, or agents ran. Existing query changes are implementation observations, not accepted prerequisites.

1. **Stage once, then commit authority**

   In [pim-ladybug/src/store.rs](/Users/james/workspace/dixson3/pim-ladybugdb-option-b/crates/pim-ladybug/src/store.rs:1365), retain `Session::apply`/`stage`, transaction-local `Overlay`, savepoints, admission, and `build_iota`. Extend `Txn` with a command identity, authoritative base head, and captured validation context.

   Under the store writer lock:

   - Reconcile materialized head `M` with authoritative head `J`; require `M = J` before admitting new mutations.
   - Resolve app/config state and validate against that head plus the command’s earlier staged writes.
   - Build each original Iota once, retaining timestamps, stamps, actors, replicas, generated IDs, namespace, and event ordering.
   - Freeze one versioned command envelope after successful validation. Persist its exact encoded bytes; recovery must never rerun mutation generation or application command logic.
   - Commit the envelope to Git with expected-parent compare-and-swap.
   - Materialize that committed envelope, then return its durable result plus materialization status.

   Hold serialization through these transitions. A stale parent is a conflict before authority commit; do not silently rebase an already stamped command.

2. **Introduce a command journal distinct from legacy `Journal`**

   [pim-core/src/journal.rs](/Users/james/workspace/dixson3/pim-ladybugdb-option-b/crates/pim-core/src/journal.rs:16) exposes namespace event transport, without command identities, outcomes, or head comparison. Its default `append_batch` can partially append across namespaces.

   Add a separate command-journal interface covering head capture, conditional append, immutable command lookup, request lookup, and ordered replay through a specified head. Its envelope should contain:

   - Format/version, journal identity, command ID, parent head, command kind.
   - Request key/digest and outcome schema/version.
   - Exact ordered original Iotas across all namespaces.
   - Frozen result, event count, namespace list, and resulting clock.
   - Explicit deterministic metadata for supported no-event commands.

   In [pim-git/src/lib.rs](/Users/james/workspace/dixson3/pim-ladybugdb-option-b/crates/pim-git/src/lib.rs:401), `GitJournal::append` currently writes one namespace WAL ref. Implement a separate store-wide command ref/layout: **one ref advancement commits the whole command**, including `_config`, app pins, lineage, and user namespaces. Specify object/ref durability and uncertain-append resolution; object creation alone is not commitment.

3. **Make Ladybug entirely reconstructible**

   Split `LadybugStore::persist` into authority append and `materialize_committed(envelope)`.

   In [repo.rs](/Users/james/workspace/dixson3/pim-ladybugdb-option-b/crates/pim-ladybug/src/repo.rs:436) and [schema.rs](/Users/james/workspace/dixson3/pim-ladybugdb-option-b/crates/pim-ladybug/src/schema.rs:96), atomically update:

   - Visible and hidden reducer records, tombstones, edge identities and adjacency.
   - Derived original-event cache, namespace clocks, command/request indexes.
   - Applied-head receipt identifying journal, command/head, and materializer/schema version.

   Require the existing receipt to match the envelope’s parent; a matching already-applied head is an idempotent success. Keep incremental `Overlay::fold`/`Repo::upsert_record` for normal writes. No whole Rust `Projection` should enter the normal path.

   `replay`, `export`, `verify`, and `rebuild` currently source events from Ladybug. Change authority-sensitive operations to read original Iotas from the Git command journal. Full folds remain appropriate for verification/rebuild and regression oracles.

4. **Propagate committed-but-pending through every API**

   [pim-core/src/txn.rs](/Users/james/workspace/dixson3/pim-ladybugdb-option-b/crates/pim-core/src/txn.rs:59) currently promises failed commits publish nothing, and `transaction<T>` discards `CommitReport`. Both contracts must change.

   Introduce a typed top-level command result carrying `outcome`, command/head receipt, and `Applied | MaterializationPending`. Reserve ordinary rejection for pre-authority failures. Preserve a distinct authority-outcome-unknown case when Git commitment cannot yet be established. Pending must never become an ordinary retryable error or unqualified success.

   Update `Transactional`, `CommandStore::apply`, `Opened`, `LadybugLocal`, `OwnerSession`, and `RemoteSession`. Distinguish staged batch reports inside a transaction from durable outcomes of implicit top-level `apply`; nested savepoints do not produce independent durable receipts.

   CLI, Node, and Python adapters must preserve these states and expose the retry/status token rather than collapsing them into strings.

5. **Close request identity and result gaps**

   [owner.rs](/Users/james/workspace/dixson3/pim-ladybugdb-option-b/crates/pim-owner/src/owner.rs:1046) checks an optional key at `begin`, but `commit` accepts another optional key. Bind identity to transaction state; reject key substitution. Define a canonical digest covering command arguments and relevant actor/app/context semantics.

   For calls without caller-supplied request IDs, allocate an internal command token **before sending the first mutating request**, retain it through reconnect/status resolution, and return it. A server-only token lost with the reply cannot prevent client retry duplication. A separately issued call without the retained token remains a new command.

   Extend [wire.rs](/Users/james/workspace/dixson3/pim-ladybugdb-option-b/crates/pim-owner/src/wire.rs:503) `WireCommit`, `WireReceipt`, `RunResult`, `BeginResult`, and `StatusResult`, plus corresponding store/client types. Store the versioned result in the authority envelope; derive current materialization status from the applied receipt. Same key/digest returns the saved result without executing the body; different digest conflicts.

6. **Handle no-event commands explicitly**

   `commit_with` currently drops empty commands without request receipts. Every durable command requiring retry semantics needs an envelope even with zero Iotas.

   Existing persistent config changes through `config::write` remain original-event commands. Session-only `SetContext` stays ephemeral. Idempotent config no-ops can record their frozen result without inventing graph events.

   Maintenance needs a separate deterministic descriptor: for example, rebuild a captured target head under a specified materializer version. Record acceptance separately from execution completion; never claim maintenance finished before it did. Diagnostic `Hold` and read-only verification need not become durable commands. External effects require their own recovery contract.

7. **Recovery, freshness, and backpressure**

   On native commit uncertainty, the command is already durable in Git. Quarantine uncertain native connections, reopen under ownership, and inspect the applied receipt. If already applied, return the saved outcome; otherwise replay the authoritative envelope. Never regenerate events. Rebuild a damaged cache into a verified replacement from authoritative history, using the publication machinery in [recovery.rs](/Users/james/workspace/dixson3/pim-ladybugdb-option-b/crates/pim-ladybug/src/recovery.rs:287).

   After pending materialization, block new mutation admission until catch-up succeeds; permit status, authoritative export, and recovery. Bound waits and report both heads and the blocking command.

   Extend [GraphRead::read_snapshot](/Users/james/workspace/dixson3/pim-ladybugdb-option-b/crates/pim-core/src/read.rs:121) and owner query replies with freshness metadata. Capture authoritative head and establish the native snapshot under coordinated serialization; read its applied receipt within that snapshot. Otherwise a concurrent commit can make separately sampled heads falsely imply freshness. Default reads require freshness at that capture point; explicitly requested stale reads disclose both heads. Compound remote reads require one owner-side snapshot or a snapshot token.

8. **Documents and format compatibility**

   Update [document/frozen.rs](/Users/james/workspace/dixson3/pim-ladybugdb-option-b/crates/pim-app/src/document/frozen.rs:441) restore/freeze/export/`with_frozen`, and [document/persist.rs](/Users/james/workspace/dixson3/pim-ladybugdb-option-b/crates/pim-app/src/document/persist.rs:97) instance persistence.

   Capture exports at one authority head. Preserve original Iotas, closure, `_config`, lineage, duplicate detection, and conflicting-stamp rejection. Imports become atomic import envelopes without restamping or applying local mutation admission to historical events. Frozen command execution must propagate pending status.

   Existing EDN instance documents carry events, not complete command receipts. Explicitly distinguish portable event export from full authority backup: restoring an event document cannot promise preservation of source request deduplication unless the format is extended.

   Version [envelope.rs](/Users/james/workspace/dixson3/pim-ladybugdb-option-b/crates/pim-ladybug/src/envelope.rs:114) for journal identity/location and derived-cache identity. Update `StoreUri`, `resolve_uri`, creation and admission in `pim-app/src/store.rs`: the default becomes Git command journal plus Ladybug materialization, while explicit `git:` retains its existing reference-backend semantics. Do not reinterpret old Ladybug directories or legacy namespace WALs automatically. Define the memory-only equivalent separately.

9. **Required ADR amendments and acceptance tests**

   Amend ADRs **0001 and 0006** explicitly: supersede “one native transaction commits authoritative journal and graph,” native-only event authority, native durability as command durability, and blanket rollback guarantees after commit failure. Preserve original-event authority, owner serialization, provenance, and incremental graph operation. Reconcile ADRs **0005/0012**, EDN documentation, and `docs/overview/`; preserve historical measurements and distinguish selected behavior from implementation.

   Essential acceptance cases:

   - Rejection/savepoint rollback changes neither authority nor graph.
   - Cross-namespace command commits all sections through one head.
   - Crash before append, after append, during native writes, and after native commit yields zero or one authoritative command.
   - Lost acknowledgements and implicit-call retries preserve exact event bytes, IDs, actors, timestamps, and result.
   - Reused key with different content conflicts; begin/commit identity substitution fails.
   - Native unknown resolves from authority plus applied receipt without duplicate folding.
   - Pending blocks subsequent writes and default fresh reads.
   - Concurrent snapshot/head capture never falsely reports freshness.
   - Rebuild matches visible **and hidden** reference records from authoritative Iotas.
   - No-event commands replay deterministically; maintenance acceptance never masquerades as completion.
   - EDN round trips/import conflicts preserve closure and provenance.
   - New-format admission and explicit `git:` compatibility preserve existing data unchanged.
