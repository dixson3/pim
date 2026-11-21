# pim-owner protocol and ownership model (plan ladybugdb-option-b, step owner-runtime)

Authoritative source: `crates/pim-owner/src/lib.rs` (model), `wire.rs` (messages, framing), `owner.rs` (owner process), `client.rs` (discovery, handshake, `RemoteSession`), `paths.rs` / `lock.rs` / `endpoint.rs` (files, locks, records), `locate.rs` (store routing). This file restates them for review.

## Ownership
- One **owner process per canonical persistent store**. It holds the store's lifetime lock and the store's single writable LadybugDB `Database` object (`pim_ladybug::LadybugStore`). There is no global server and no TCP listener.
- Each accepted client connection gets its own `pim_ladybug::Session`, which is one native connection on that Database. The session carries the client's own writer **replica**, default **actor** (stamped on mutations without `by`) and **app context** (`set_context`: app spec and blocking edge types). Connections are bounded (`--max-connections`, default 64). Above the bound the owner answers `owner_busy`.
- Write admission is serialized **per store** by the store writer lock, with a bounded wait (`--writer-timeout-ms`, default 10 s) that ends in `db_busy`. Readers are never blocked by an open transaction. Independent stores have independent owner processes, Databases, buffer pools and queues.
- Clients never open the database themselves, so there are no independent read handles that could serve stale data. Every current read goes through the owner. Outside a transaction a read is a native READ ONLY transaction on the owner's Database; inside one it reads the transaction's working state. A second process that tries to open the store is refused by the native file lock (shown in `owner_contract` and `recovery_contract`).
- Memory stores are owned by their embedding process. Sessions share the one in-process Database, and no owner is spawned.

## Files and locks (per canonical store)
| path | role |
|---|---|
| `<store>/owner/startup.lock` | `flock`; serializes owner startup and liveness probes |
| `<store>/owner/lifetime.lock` | `flock`; held by the live owner for its whole life |
| `<store>/owner/endpoint.json` | written atomically, only by the lifetime-lock holder: protocol, store_uuid, canonical, generation, pid, socket, native identity |
| `<store>/owner/owner.log` | stderr of auto-started owners |
| `<runtime>/<sha256(canonical)[..32]>.sock` | private Unix socket, mode 0600 |
| `<state>/claims/<store_uuid>.json` | physical identity → canonical location claim |

- `<runtime>` = `$PIM_OWNER_RUNTIME_DIR`, defaulting to `/tmp/pim-owner-<uid>` (kept short for the 104-byte `sun_path`). `<state>` = `$PIM_OWNER_STATE_DIR`, defaulting to `$XDG_STATE_HOME/pim/owner` or `~/.local/state/pim/owner`. Both are created 0700. Each must be a real directory (not a symlink), owned by the euid, with no group or other bits; otherwise the error is `insecure_runtime`. Every accepted peer's uid (`getpeereid` / `SO_PEERCRED`) must equal the owner's euid.
- Lock files live outside the replaceable database files. They are never unlinked. `flock` locks are per open file description, so the kernel releases them on process death: a free lifetime lock **proves** there is no live holder.
- **Lock order** (fixed): `startup.lock` → `lifetime.lock` → in-process maintenance gate → store writer lock. No path holds one store's lock while acquiring another store's lock. `reconcile` only probes the old location (acquire, then release) before it locks the new one.

## Startup, staleness, liveness
1. Owner (`serve`): safe-open admission (read-only) → identity check (copy/move refusal, before the first write) → create `owner/` → `startup.lock` (bounded, default 10 s) → `lifetime.lock` without waiting. If that lock is held, the owner exits with `already_owned` (exit **3**). Holding the lock proves the old endpoint and socket are stale, so they are removed. The owner then opens the store, binds the socket (0600), writes the endpoint with a new random **generation**, writes the claim, releases `startup.lock` and prints a ready line.
2. Client: admission → identity check → read the endpoint → connect → `hello`. The handshake checks protocol, store UUID, canonical location, generation and native engine (library source + storage version), and the client re-verifies the `welcome` itself. A reachable socket or PID is never treated as ownership.
3. When nothing valid answers, the client probes under `startup.lock`:
   - **lifetime free**: the endpoint is stale. The client starts the deliberately located owner executable (an absolute path that must exist, never a PATH lookup; `pim` launches itself as `pim owner serve`, `pim-owner` as `pim-owner serve`) in its own session (`setsid`).
   - **lifetime held**: a live owner that answers wrongly or not in time gets `owner_mismatch` / `protocol_mismatch` / `owner_unresponsive`. It is **never killed, stopped or replaced**.
   - Concurrent startups converge: losers exit 3, and clients keep retrying within `startup_timeout` (default 20 s).

## Identity, copies and moves
- The physical `store_uuid` lives in the envelope and is independent of journal/replica identity. Claims bind each UUID to one canonical location.
- **Alias** (symlink, `..`): canonicalized to the same store, socket and owner.
- **Copy** (the claimed location still holds the same UUID; also a copy carrying the original's endpoint): `duplicate_identity`. The copy is refused unchanged by client, serve and reconcile. A copy needs a new identity through explicit export and import into a newly created store.
- **Move** (the claimed location no longer holds that UUID): `store_relocated`, refused unchanged until the explicit `pim owner reconcile`. Reconcile proves no live owner, removes the stale endpoint and rebinds the claim. The identity and envelope bytes are not changed.
- Limit: claims live in the per-user state directory. If that directory is lost, a move or copy is detectable only through an endpoint record carried inside the store.

## Wire protocol (version 1)
- Frames: a u32 big-endian length followed by UTF-8 JSON. The request bound is `--max-message-bytes` (default 16 MiB); a larger frame gets `message_too_large` and the connection closes. Responses are bounded client-side (default 256 MiB). The first request must be `hello`.
- Requests (`op`): `hello`, `status`, `set_context`, `begin {request?}`, `apply {ns, mutations}`, `predict_create_ids`, `savepoint`, `rollback_to`, `release`, `commit {request?, outcome?}`, `rollback`, `run {id, batches}`, `request_status {id}`, `node`, `merge_record`, `scan {ns?, after?, limit≤10000}`, `outgoing`, `incoming`, `clock`, `committed_clock`, `namespaces`, `export`, `maintenance {action: verify|rebuild|hold}`, `shutdown`.
- Replies: `{"ok":true,"result":…}` or `{"ok":false,"error":{"code","message","rule","detail"}}`. PIM errors keep their core code, inner message and appspec rule. Owner codes: `owner_unavailable`, `owner_unresponsive`, `owner_mismatch`, `protocol_mismatch`, `already_owned`, `store_relocated`, `duplicate_identity`, `owner_busy`, `message_too_large`, `owner_stopping`, `maintenance`, `insecure_runtime`, `timeout`, `commit_unknown`, `disconnected`.
- **Idempotent outcomes**: `run` executes every batch as one transaction, recorded under the request id. The digest is computed by the owner as the sha256 of `{actor, batches}`. An exact retry returns `replayed` with the stored receipt; the same id with different content returns `conflict`. Explicit transactions can be keyed: `begin {request}` reports `replayed` for an already committed identical request, and `commit {request, outcome}` stores the receipt in the same native transaction as the events and graph.
- **Unknown outcome**: if the connection is lost or a reply times out while a `commit`/`run` is outstanding, the client returns `commit_unknown`, which is distinct from a rejection. Resolve it with `request_status` or by retrying the same id. Caller loss or timeout is never cancellation: an admitted request completes (tested by closing the socket right after sending).
- Through the `pim_core::Error` mapping (`RemoteSession` trait impls), `maintenance` / `owner_stopping` / `owner_busy` become `db_busy` and transport failures become `internal_error`, never `not_found` or empty. `RemoteSession::try_apply` and the `Client` APIs keep the owner codes.

## Lifecycle
- Bounded timeouts: handshake and started-frame completion (5 s), transaction idle (`--txn-idle-timeout-ms`, 30 s; an abandoned transaction is rolled back and its writer lock and gate slot released), non-transaction client idle (10 min), maintenance admission (10 s), shutdown drain (10 s), startup lock (10 s), client startup (20 s), rpc (60 s).
- **Idle exit** (`--idle-timeout-ms`, default 5 min; 0 = never) happens only when there are no connections, no active transactions and no in-flight requests.
- **Orderly shutdown** (`shutdown` request, `pim owner stop`, SIGTERM/SIGINT): new hellos and standalone requests get `owner_stopping`, so clients retry and a new owner may start once the lock is released. Active transactions may finish within the drain bound. Then the owner checkpoints, removes its endpoint (only if the generation is still its own) and socket, and releases its locks.
- **Maintenance**: online `verify` / `rebuild` / `hold` takes an exclusive in-process gate. New work waits up to the bound and then gets `maintenance`; maintenance itself waits (bounded) for active transactions and requests and never interrupts them. **Offline** exclusive maintenance (`pim owner maintenance --offline-hold-ms`, and `owner::exclusive_maintenance` for restore/replacement) holds the startup and lifetime locks, so no owner can start. It is refused while an owner lives.

## CLI entrypoints
`pim owner <init|start|status|stop|reconcile|locate|maintenance|serve|client>` (also the `pim-owner` binary with the same subcommands). Locator flags: `--store-dir PATH` (explicit), `--isolated`, `--cwd DIR`. Output uses pim's stable JSON envelope (`schema_version`, `ok`, `data` | `error{code,message,details}`). `owner` is a CLI-only generic verb: it is added to `GENERIC_VERBS` (so apps cannot shadow it) and excluded from the JSON-args binding-surface test, like `doc`.
