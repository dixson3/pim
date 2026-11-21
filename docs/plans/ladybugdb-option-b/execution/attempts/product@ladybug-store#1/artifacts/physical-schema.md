# pim-ladybug physical schema, publication boundary and supported-format policy

Authoritative source: `crates/pim-ladybug/src/schema.rs` (tables/keys/indexes), `src/store.rs` (publication boundary), `src/envelope.rs` (layout, admission policy, publication protocol). This file restates them for review. Store schema version **1**; native engine LadybugDB v0.22.3 (`release:LadybugDB/ladybug/v0.22.3`), storage version 49.

## Persistent layout

```
<store>/                 canonical directory (a symlinked root resolves to it)
  pim-store.json         envelope: admission metadata, NOT event authority
  graph.lbug             LadybugDB database: journal + graph
  graph.lbug.wal         LadybugDB WAL (between checkpoints)
```
Other entries are ignored by admission (room for owner lock/endpoint files; locks never live in the replaceable database files). Memory stores have no envelope, a fresh `store_uuid`, and no cross-process durability.

Envelope fields (strict decode): `format="pim-ladybug-store"`, `envelope_version=1`, `schema_version=1`, `store_uuid` (random physical identity, independent of journal/replica identity), `native_library_source`, `native_storage_version`, `native_database_id` (from the database header), `database_file="graph.lbug"`, `created_at_ms`.

## Tables (generic: kinds, edge types, labels, property names and values are data)

Composite keys are compact JSON arrays (unambiguous for any string). Native internal ids are never exported or used for identity.

| table | PK | contents |
|---|---|---|
| PimStoreMeta | key | format, schema_version, store_uuid, native library source / crate / storage version |
| PimNamespace | name | per-namespace clock: max committed lamport (UINT64), event count |
| PimEvent | `[ns,lamport,replica]` | ORIGINAL iota: `payload` = exact canonical JSON of all fields incl. `at`; indexed copies `ns, lamport UINT64, replica, at, target, op`; `commit_seq`, `ord` |
| PimCommit | seq | kind (command/import/rebuild), request_id, events, published lamport, namespaces (first-write order), committed_at |
| PimRequest | id | client mutation-batch receipt: digest, commit_seq, committed outcome JSON |
| PimNode | id (hex) | has_record (false = adjacency anchor), ns, kind, status, created stamp (NULL = skeleton/not visible), created_at, closed_at, close_reason, tombstoned, status stamp |
| PimProp | `[node,field]` | value = canonical JSON text of the exact serde_json value (float_roundtrip; u64/i64 preserved); per-field winning stamp |
| PimLabel | `[node,label]` | winning stamp, live (false = membership tombstone) |
| PimEdge | `[owner,edge id]` | explicit PIM edge id, from/to/type/props JSON (NULL when not live), winning stamp, live (false = edge tombstone). Parallel assertions with identical endpoints/type are distinct rows |
| PimRef | `[node,ref id]` | kind JSON, target, role (NULL when not live), winning stamp, live |
| PimComment | `[node,lamport,replica]` | stamp, at, by (provenance), body |
| PimGate | `[node,lamport,replica]` | stamp, resolver |

Relationships (derived native adjacency): `HasProp`, `HasLabel`, `HasEdge`, `HasRef`, `HasComment`, `HasGate` (PimNode → child), `EdgeTo` (PimEdge → target PimNode, live edges only). Targets without a record get an anchor PimNode (`has_record=false`).

Rows together persist the complete `pim_core::NodeRecord` (visible `Node` + hidden `NodeMergeState`): created/field/status stamps, label/edge/ref (stamp, liveness) incl. tombstones, comment stamps, gate resolutions. Graph rows are never deleted by commits (tombstones are merge state); only a verified rebuild clears and rewrites them.

## Indexes and access paths
- Primary-key hash index on every node table: point lookups (node, event identity, request, commit, child rows).
- CSR adjacency on every relationship table: outgoing edges / labels / props / refs / comments / gates from a node PK; **incoming** = `EdgeTo` reversed from the target PK.
- Bounded scans: `PimNode` filtered by `has_record`, created, optional `ns`, `id > after`, ordered by id, `LIMIT n`.
- Status, tombstones and provenance (`by`, comments, refs, gate resolvers) are columns reached from the node.
- Cross-namespace: node ids are global; namespace is a column. Write-time admission (Rust `pim_core::admit`) refuses mutating a node through another namespace; edges may cross namespaces (as in the reference). Imported/replayed history is never re-admitted (a merged blocking cycle is stored and reported, not rejected/repaired).

## Publication boundary (one native transaction per complete command)
- `Session` = per-client connection + writer replica + app spec/blocking types + transaction. `begin` takes the per-store writer lock (bounded wait → `db_busy`; readers never blocked; other stores unaffected) and catches the clock up to the committed lamport.
- `apply` builds iotas (`pim_core::build_iota`), admits (`pim_core::admit`) and reduces (`pim_core::reduce`) into a transaction-owned overlay of touched records only; a rejected batch restores it; savepoints snapshot it.
- `commit` writes in ONE native write transaction: events (identity-checked; a different event at an occupied key is refused), namespace clocks, changed graph rows (visible + hidden state + EdgeTo), commit record, request receipt. Nothing is published before native COMMIT; a native statement error (which aborts the native transaction and returns the connection to auto-commit) stops the write immediately and the ORIGINAL error is returned; a failing COMMIT is `CommitOutcomeUnknown` (distinct from rejection) and resolved via request status / same-id retry.
- Reads outside a transaction run in a native READ ONLY transaction (consistent multi-statement snapshot).
- No permanent full Rust Projection: a transient one exists only inside `verify`/`rebuild`.
- Import: original events unchanged (no re-stamping, no admission), duplicates idempotent, conflicts refuse the batch; one native transaction.
- Verified rebuild: under the writer lock; candidate = journal fold; clear + write + re-read + compare inside one native transaction; commits only if equal; journal untouched.
- Export: every original event in one READ ONLY transaction.

## Supported-format policy (decided from bytes before any writable native open; refusals leave bytes unchanged)
1. absent → `Absent` (open never creates).
2. regular file: SQLite magic → `SqliteStore` (actionable; never reinterpreted/migrated/modified); bare LadybugDB / other → `NotAStore`.
3. directory without envelope → `NotAStore` (empty / foreign).
4. envelope/database/WAL must be regular files, not symlinks → `BadComponent`; envelope ≤ 64 KiB, valid JSON (`Corrupt`), `format` match (`NotAStore`), newer envelope/schema/unknown fields → `NewerFormat`, older schema incl. scaffold v0 → `UnsupportedFormat`, other native source / storage version → `IncompatibleEngine` / `NewerFormat`.
5. database ≥ 1 page, page-aligned, magic `LBUG`, storage version 49, database id == envelope → else `Corrupt` (the native library would otherwise initialise a headerless/short file as a NEW database).
6. read-only native open: `PimStoreMeta` must equal the envelope (format, schema, store_uuid, native) → else `Corrupt`, without any writable open.
7. writable open; one Database object per canonical store per process (`AlreadyOpen`); other processes are excluded by the native file lock (owner runtime adds lifetime locks later).
No automatic forward/backward migration.

## Publication protocol for new stores
Destination must be absent (file/dir/empty dir/symlink refused). Build in `.<name>.pim-staging-<random>` beside it (schema + metadata in one native transaction, CHECKPOINT, close, assert no WAL) → envelope temp file + fsync + rename + fsync staging dir → atomic no-clobber rename onto the destination (`renamex_np(RENAME_EXCL)` macOS / `renameat2(RENAME_NOREPLACE)` Linux) → fsync parent → open through admission. Crash before the rename leaves only the staging dir. Replacement/restore of existing stores needs the owner maintenance lock (later step) and is not offered.
