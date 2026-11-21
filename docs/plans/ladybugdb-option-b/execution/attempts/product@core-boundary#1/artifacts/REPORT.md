# core-boundary — fallible graph access and complete-command transactions

Repo: `/Users/james/workspace/dixson3/pim-ladybugdb-option-b` (HEAD 1dcdd08 + captured baseline + pim-ladybug scaffold; nothing committed).
Isolated diff of this task: `core-boundary.patch` (36 files; reverse-applies cleanly on the working tree). Per-file baseline origin and hashes: `changed-files.json`.
The reference memory/SQLite/Git implementation is the only backend here; no Ladybug wiring, defaults, locators or public CLI spelling changed.

## transaction-interface (`crates/pim-core/src/txn.rs`, `store.rs`)

- `Transactional` trait: `begin / commit -> CommitReport / rollback / in_transaction / savepoint / rollback_to / release`, plus default `transaction(|s| ..)` (begin→commit, or a savepoint when already inside one). The error from the body or commit is returned unchanged; rollback never replaces it.
- `Store<J>` implements it. Inside a transaction every `apply` is still admitted as a whole batch against a scratch copy (a rejected batch changes nothing: working graph, hidden metadata, clock, pending iotas). Nothing is journaled before commit; commit hands the whole command to `Journal::append_batch` once. Working graph state and lamport clock are published only after that succeeds; on commit failure the committed state and clock are restored and the transaction is closed. Trigger events are deferred to after commit and dropped on rollback. `rebuild()` inside a transaction is a catch-up allowed only before any write (otherwise `conflict`). `committed_clock()` / `pending()` expose publication state.
- `apply` outside a transaction = implicit single-batch transaction (unchanged semantics).
- `Journal::append_batch(&[(Namespace, Vec<Iota>)])`: atomic overrides for `MemoryJournal`, `SqliteJournal` (one SQL transaction), SQLite `WriteTx` (savepoint), both tenant journals (refuse stray namespace before writing). The Git journal keeps the documented default (per-namespace sections; each atomic, an error always returned) — Git semantics unchanged. `Journal` remains the original-event transport (Git/export/replay).
- App layer: `Opened::{begin,commit,rollback,savepoint,rollback_to,release,in_transaction}` and `Context::transact(|cx| ..)`. Every public command entry point runs as one complete command: `node::run_in`, `dag::run_{edge,label,comment}_in`, `ref_cmd::run_in`, `app::run_in`, `app::run_namespace_in`, `init::run_in`, `appcmd::run_command`, `builtins::run_builtin` (CLI `run(..)` wrappers go through these), document `Instance::dispatch_as`, and formula pour (`Store::transaction`). Nested commands use savepoints. After a rollback the cached `_config` view is re-folded from committed state. Writer replica / actor / spec / namespace stay per-request context (the spec is not transactional state).

## reducer-interface (`crates/pim-core/src/merge.rs`)

- `NodeMergeState` (public): created stamp, per-field stamps, status stamp, per-label/edge/ref (stamp, liveness) incl. removed-edge tombstones, comment stamps, gate resolutions — the reducer's complete hidden state.
- `NodeRecord { node, state }` (skeletons included), `reduce(&mut NodeRecord, &Iota, &MergeTable) -> Reduction { adjacency: Option<AdjacencyChange> }` — deterministic, stamp-keyed, total.
- `Projection` is now records + derived incoming index built on `reduce`; `Projection::from_records`, `record`, `records`, `merge_state`, `nodes_after`. Records are proven complete: `from_records(records) == projection`.
- `admit(read, blocking, spec, ns, iota)`: new-mutation admission extracted from `Store`, over `GraphRead`. Replay/import never calls it (merged history with a blocking cycle folds unchanged).

## Fallible reads (`crates/pim-core/src/read.rs`)

`GraphRead`: `node`, `merge_record`, `scan_nodes(ns, after, limit)` (bounded, id order), `outgoing`, `incoming`, `edge`, `nodes_in`/`all_nodes` (paged), `closes_cycle`. Owned results; storage errors propagate. Implemented by `Projection`, `Store` (transaction-owned working view), `&R`, `&mut R`.
Converted consumers: core admission, `readiness`/`readiness_with` (now `Result`), pim-app `find_node`, `NodeIds` (now `Result`), `config::fold`, `config::foreign_stamps`, dag edge list/JSON, node/dag output helpers, prime summary, readiness builtin, the whole `process` module (storage errors are no longer folded into "definition changed"/"no process"), document alias derivation (`AliasMap::derive -> Result`, `Instance::try_aliases`), doc `set`/`show`, pim-node facade `get`/`query`, pim-regression readiness labels.

## Tests

- `crates/pim-core/tests/storage_contract.rs` (15): read faults through admission (node/to-node/cycle walk incl. mid-walk/edge lookup/create existence) and readiness (scan/out/in/node) surface as `internal_error`, with positive controls; bounded scans/point/adjacency; rejected batch inside/outside a transaction; clock publication only after commit; injected commit failure (original `db_busy` preserved, nothing published, store reusable); multi-stage multi-namespace command commits as one `append_batch` in first-write order; multi-stage failure (store and non-store errors) rolls back every stage; nested savepoint; control errors/rebuild guard; trigger deferral; record-backend metadata equality over shuffled + duplicated two-replica history; incremental == clean rebuild incl. hidden state; replay folds an inadmissible merged cycle; journal carries original events.
- `crates/pim-app/tests/command_transaction.rs` (4, real SQLite store, reopened from disk): real `init` commits all `_config` stages; init + user write + later refusal leaves zero journal rows, no binding, restored view; non-store error rollback; nested failing verb keeps outer writes, nothing durable before commit.
- Existing tests only gained `.unwrap()` for the now-fallible `readiness`, `NodeIds`, `AliasMap::derive`; no expectations changed.

## Checks (receipts/)

See receipts/*.log (EXIT_CODE lines) and the summary in result.json.

## Behaviour notes / residual risks

- Behaviour change (intended by contract §2): a command that fails after earlier writes now leaves none of them (previously each internal apply was journaled immediately). Document dispatch likewise rolls back on error. No existing test depended on partial writes.
- Filesystem side effects outside the store (`init` writing `.pim/pim.toml`) are not covered by the store transaction.
- Git multi-namespace commits are not atomic across namespaces (format limitation, unchanged semantics; error always returned).
- Reference transaction snapshots clone the in-memory projection at begin/savepoint/apply; acceptable for the reference, not the Ladybug path (no permanent Projection there per contract).
- Not yet converted (owned by later tasks): document-instance internals still reading the memory reference directly (`document/persist.rs`, `document/update.rs`, `Instance::summary`, `aliases()` which `expect`s infallible memory reads), `pim-rules-probe`/regression oracles comparing `Projection`s (oracle use). `Store::get/nodes/projection` remain as documented reference-oracle accessors.
- `surface_smoke` needs `PIM_REGRESSION_*` env from `check-h0.sh`; it fails under plain `cargo test` exactly as in the baseline triage.

## Overview disposition

No change to `docs/overview/`: backend, defaults and user-facing behaviour descriptions are unchanged; existing statements ("pour writes one transactional batch", transactional `Store`) remain true. Command-level atomicity will be described with the Ladybug store milestone.
