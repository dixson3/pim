# 0021 — EDN file stores

**Status: accepted and implemented (2026-12-10).** Plan `edn-file-journal` implemented it. [Plan](../../.momotron/plans/edn-file-journal/plan.edn) · [Store backend](../../crates/pim-app/src/edn.rs) · [File format](../../crates/pim-document/src/store_file.rs) · [Recorded state](../../crates/pim-core/src/record.rs) · [Compress command](../../crates/pim-app/src/compress.rs) · [Import](../../crates/pim-app/src/graph.rs) · [Tutorial](../tutorial/edn-store.md) · [Form reference](../pim-edn/forms.md#store-files-and-sidecar-logs)

## Default store selection (issue #70)

Contract 3 (`compatible: [3]`) selects `edn:<git-common-dir>/pim/store.edn` in Git or `edn:<cwd>/.pim/store.edn` elsewhere. New stores journal inline. The old default Ladybug directory at the same location, named `store`, takes precedence whenever it exists. An explicit `--store` or project `store` setting still takes precedence over discovery. Outside Git, `pim init` records `edn:.pim/store.edn` when it selects the new default. Inside Git, worktrees discover their shared store without a config entry. [Store selection](0006-store-selection-and-ownership.md)

## Amendment for Momotron run stores (issue #71)

**Archive and identity.** An EDN export starts with a version 1 `:pim/store-archive` preamble carrying the SHA-256 of the remaining bytes. The body contains one store header, the snapshot when present and every retained command through the captured head, including commands in the sidecar. An uncompressed export carries all commands from genesis. Compression preserves the head and graph while discarding the event prefix. Export captures the store and sidecar together under a shared lock after any writer finishes syncing. The result reports the store UUID, the genesis hash as `journal_id` and the captured chain head as `head`. These values allow a publisher to check whether the journal moved between attempts.

**Restore and inspection.** Import into a fresh `edn:` destination preserves the archive's store identity. Use `--fork` for a separate writable identity. Ladybug imports require authority backups with command envelopes and Git heads. An offline client reads the archive or captures a live store and its sidecar, then answers queries against the in-memory graph. It never repairs a torn tail or creates a lock file.

**Concurrency.** High-level Python and Node `Pim` handles open EDN stores per call. The low-level Python `Store` and Node `PimStore` release their locks on `close()`. Read-only opens share a lock. A writer normally holds the exclusive lock through commit. Gate commands allow child processes to open the committed store. The parent checks for changes when it reacquires its lock and refuses a stale transaction. An observer can also open `offline:PATH` while a writer is active. The read-session amendment below distinguishes the two capture modes.

**Consumer contract.** Momotron records acpx session and prompt receipts in its run directory. Its PIM operations use graph invocation keys, attempt IDs and frozen result digests for retries. They use archive identity and head for publication. This leaves EDN command receipts optional and `backends.edn.receipts` false. `backends.edn.graph_export` is true. The Python and Node bindings expose batch, compression and both EDN options. A corrupt store reports `wal_error` during generic or app command resolution. [Implementation plan](../../.momotron/plans/issue-71-edn-parity/plan.edn) · [Momotron publish and restore](https://github.com/dixson3/momotron/blob/108364d/skills/momotron/scripts/momotron_lib/graph_record.py)

## Amendment for committed read sessions (issue #73)

A Python or Node client can open a read-only session on a live `edn:` store. Opening the session waits for any active writer, takes a shared lock on `NAME.edn.lock` and copies the main file and any sidecar together. PIM releases the lock as soon as it has those bytes, before it validates the files, replays the snapshot and retained commands, or answers a query. A writer can therefore append or compress during replay and throughout the session’s lifetime. The capture waits as any call does: up to the bound given to `read_session` or `readSession`, else the handle's option, else `PIM_EDN_LOCK_TIMEOUT_MS`, else 10 seconds ([lock-wait amendment](#amendment-for-the-lock-wait-option-issue-74)). [EDN capture](../../crates/pim-app/src/edn.rs) · [Client API and examples](0010-client-interfaces.md#amendment-for-committed-edn-read-sessions-issue-73)

PIM replays the captured graph once. The cursor’s `store_id`, `head` and `seq` identify the graph used for every query, including a first lookup in another namespace after the files have changed. Compression alone preserves all three fields. A subsequent commit advances the head and sequence for the next session.

In five paired Python trials on a store with 1,024 commands, ten queries across two namespaces returned identical results on both paths. The live path loaded the store 12 times, once for each of two handles and once per query. The session path loaded it twice, once to open the parent handle and once to capture the graph. All ten session queries used that graph. Median time from opening the first handle through the last reply was 351.16 ms for live reads and 56.47 ms for the session path. Opening the session on its parent took a median of 26.79 ms, included in the session path’s total. [Read-session measurements and reproduction](../observation/read-session-measurements.md)

`offline:PATH` reads a live EDN file and its sidecar without taking the writer’s lock. It can see a complete command before the writer has synced it to disk. For a durable view of a live store, use a read session or `graph export`. An exported EDN archive can be inspected offline at the head captured by the export. [Store tutorial](../tutorial/edn-store.md#export-inspect-and-restore)

## Amendment for the lock-wait option (issue #74)

An orchestrator that holds a lease on a task can keep a PIM call from waiting past the lease. It gives the call a lock wait in milliseconds. When another process holds the `edn:` store's lock longer than that, the call stops waiting and fails with `db_busy` (exit code 5), and PIM writes nothing for it. The orchestrator then decides: retry while the lease lasts, or give the task back. The budget counts only the time the call spends waiting for the lock, not the time the command takes once it holds the lock. [Budget](../../crates/pim-app/src/edn.rs) · [Issue #74](https://github.com/dixson3/pim/issues/74)

**Where the wait is set.** The client that makes the call sets it. A controller that drives PIM through Python, for example, could pass the time left on its lease to each call.

| Client | For every call of a handle or command | For one call |
| :-- | :-- | :-- |
| CLI | `--lock-timeout-ms N`, before or after the command | the same flag: a command is one call |
| Node | `Pim.open(store, ns, { lockTimeoutMs })`; `'lock-timeout-ms'` in the options of `prime` and the graph functions | `{ lockTimeoutMs }` as the last argument of `run`, `builtin`, `verb` and `readSession` |
| Python | `Pim(store, ns, lock_timeout_ms=N)`; `lock_timeout_ms=` on `prime` and the graph functions | the keyword `lock_timeout_ms=` on `run`, `builtin`, `verb` and `read_session` |
| Rust (`pim-embed`) | `OpenOpts::lock_timeout_ms`; `lock-timeout-ms` in `GlobalOpts` | a `LockBudget::enter(Some(ms))` guard around the call |

The wait in force is the first of these that is set:

1. the bound for one call;
2. the handle's option, or the CLI flag;
3. the `PIM_EDN_LOCK_TIMEOUT_MS` environment variable;
4. 10 seconds.

The variable stays the default for every client. PIM reads it at each call, also on a handle opened before it was set, and only when no option decides. An invalid value of the variable is therefore `invalid_args` only when no option overrides it.

Values are whole milliseconds, and 0 means one attempt. A negative or fractional value is `invalid_args` in the CLI, both bindings and `pim-embed`. A bound for one call leaves the handle's option unchanged for later calls. The convenience verb methods, such as Node `nodeList` and Python `node_list`, and the process helpers take no bound of their own; they use the handle's option. [Precedence test](../../crates/pim-embed/tests/edn_lock_wait_env.rs) · [CLI tests](../../crates/pim-cli/tests/lock_timeout_cli.rs) · [Node tests](../../crates/pim-node/tests/lock-wait.test.cjs) · [Python tests](../../crates/pim-py/tests/test_lock_wait.py)

**One budget per call.** The wait bounds the sum of all the lock waits of one call, not each one. A writing app command takes the lock twice: once read-only to find its command row, once for writing. The CLI also reads the bound app's commands before it parses the arguments. Before this amendment each of those opens could wait the full time, so a writing command could wait about twice the configured value. Now the opens share the wait, and an open that starts with nothing left makes one attempt. The tests show it with a holder that keeps the exclusive lock for a while and then converts it to a shared lock. The reader open waits for the conversion and the writer open fails. Through `pim-embed`, a writing command given 1500 ms failed in under 2200 ms; two full waits take about 2500 ms. Through the CLI, one given 2500 ms failed in under 3500 ms; two full waits take about 4000 ms. The budget does not depend on where the value came from, so a writing command under the environment variable alone now also waits at most that value; the tests set the value with an option. [Rust tests](../../crates/pim-embed/tests/edn_lock_wait.rs)

Two lock acquisitions fall outside the budget, by design:

- After a gate's child command finishes, the parent takes its lock back and may wait the full configured time again. The child's run time is not lock waiting, and giving up there would discard the child's result.
- `--compress-on-close` gets what is left of the budget, and at least one attempt. Its failure stays a warning, and the command's result stands.

No test exercises either case.

**What `db_busy` reports.** The message states how long the call waited. The details are `{"waited_ms": N, "lock_timeout_ms": M}`: N is the time the call actually waited, summed over its opens, and M is the wait in force. They reach the CLI envelope, Python `PimError.details` and Node `lastError().details`. The binding tests hold the exclusive lock on another file descriptor, with a low-level `PimStore` in Node and `fcntl.flock` in Python, and leave the environment variable unset. A call with a 200 ms option then failed after at least 200 ms and in under 2 seconds, with `waited_ms` of at least 200 and `lock_timeout_ms` 200. A later call on the same handle that found the lock free listed no new node, so the failed write had recorded nothing. Every other `db_busy`, such as a busy owner, keeps its message and has no details. The data schema names the details `ErrorDetailsLockWait`, selected by the key `waited_ms`. [Data schema](../contract/data.schema.json)

**`pim doc`.** The mutating `pim doc` subcommands already had `--lock-timeout-ms` for the lock on an instance file. The global flag shares that option's name and type, so before or after the subcommand it bounds the instance-file lock, and the error is still `db_busy` with `details.document_code` `lock_unavailable` and no `waited_ms`. A `pim doc` subcommand without that lock accepts the flag and ignores it.

**Not covered.** The low-level store (Node `PimStore`, Python `Store`) keeps the environment variable as its only setting. On Ladybug stores the option is accepted and has no effect, and this change leaves an owner's waits and messages as they were. A test shows a `ladybug-memory:` handle opened with the option working as before.

## Original decision

A new store backend, `edn:PATH`, keeps a store in EDN files beside the user's work. The files hold the journal. There is no owner process and no native graph: a client folds the files into the in-memory reference store that `offline:` and instance documents already use. The Git command journal inside `ladybug:` stores is deprecated by this decision and is not removed by it.

**Files.** `NAME.edn` is the store file. `NAME-log.edn` is an optional sidecar log. `NAME.edn.lock` is the advisory lock file and is never deleted. A store file may not itself be named `*-log.edn`. The sidecar and lock paths are derived from the canonical path of the store file, so two spellings of one file share one lock.

**Format.** Both files are a sequence of top-level forms. Every form occupies exactly one line and ends with a newline, so a command can be appended without rewriting the file and a damaged line cannot be mistaken for the end of the file. This differs from version 1 documents, which hold exactly one `(pim ...)` form (ADR 0014).

```text
NAME.edn
(pim {:format :pim/store :version 1 :id STORE-ID :log :inline|:sidecar})
(record RECORD) ...                                  ; snapshot records, zero or more
(snapshot {:head HASH :seq N :records COUNT :clock CLOCK :digest HASH})   ; present iff the file was compressed
(command {:seq N :parent HASH :digest HASH} (event PAYLOAD {:digest HASH}) ...) ...

NAME-log.edn
(pim {:format :pim/store-log :version 1 :store STORE-ID :base HASH :seq N})
(command ...) ...
```

- A `command` is one committed application command: every event it wrote, in every namespace, all or nothing. `event` is the existing instance-journal form (exact wire event with string keys, digest excluding `at`).
- A `record` is one node's complete reducer record: the visible node and its merge state (creation stamp, per-field stamps, status stamp, label, edge and reference stamps with liveness, comment stamps, gate stamps). Tombstoned nodes and records that have no create yet are included.
- `:clock` is the Lamport high-water mark, store-wide and per namespace. Both are advanced by replayed events as well as by new commands, so a snapshot of a freshly loaded store records them correctly.
- Each form is subject to the existing reader limits (16 MiB, 128 levels). The file as a whole has no size limit.

**Chain.** Commands form a hash chain. The genesis head is the sha256 of the canonical JSON of the header's format, version and store id. `:log` is a setting, not part of the identity, so changing it does not change the chain. A command's `:digest` is the sha256 of the canonical JSON of its parent head, its sequence number and its events including `at`; it becomes the head. `:seq` numbers commands from 1 over the whole life of the store. A snapshot records the head and sequence number of the last command it covers, so the chain and the numbering continue across compression; its `:digest` is the sha256 of the canonical JSON of its records in file order, its clock, its head and its sequence number. A sidecar names its store and the head and sequence number it continues from.

**Loading.** Open reads the store file, then the sidecar when one exists, and folds snapshot records and then commands in order. A sidecar that exists is always loaded, whatever the header's `:log` says.

**Writing.** A command that runs as one application transaction is appended as one `command` form followed by a newline, then synced, before it is acknowledged. A verb that today commits in several steps, such as `pim init` on an existing store, appends one form per step, as it does on other backends. The form goes to the sidecar when one exists, when the header says `:sidecar`, or when the command is given `--sidecar-log`; otherwise to the store file. Before appending, the writer reads back the form it printed and compares it with what it meant to write; a command that the reader would refuse (a form over the reader limits, a value the event form cannot carry) is refused with nothing written.

**Creation.** A store file is created wherever a `ladybug:` store would be: by any open in create mode (`pim init`, `pim app import`, `pim namespace create`, a binding handle opened with create), and never by an open of an existing store, which is `not_found` for a missing file. A new store file holds only its header. It and a new sidecar are each created whole: written to a temporary file in the same directory, synced, renamed into place without replacing an existing file, and the directory synced, before the creating command is acknowledged. A failed creation leaves no file. A file without a complete header is a defect. `pim init` then appends its steps as separate commands, as on other backends, and is safe to rerun after an interruption.

**Failed write.** A write or sync failure is reported as an error whose outcome is unknown; the next open decides it by the torn-tail rule. The handle that saw the failure refuses every further write until it is reopened, because its in-memory state no longer matches the file.

**Torn tail.** Only the final line can be torn, and only when it has no terminating newline. If that line is a complete command that is valid and chains from the head, it is committed and a writer adds the newline. Otherwise it was never acknowledged: a writer holding the lock truncates it and a reader ignores it. Every other defect is refused and nothing is dropped or repaired: a newline-terminated line that is not a valid form, a bad digest, a broken chain, a sequence gap, an unknown form, a sidecar for another store or another head.

**Locking.** On a local filesystem, read-only opens share the advisory lock on `NAME.edn.lock` and commits take it exclusively. The CLI acquires access per command and the high-level bindings per call. A call waits up to 10 seconds in total for the lock before `db_busy`. The `PIM_EDN_LOCK_TIMEOUT_MS` environment variable, the CLI flag `--lock-timeout-ms`, the bindings' handle options and a bound on one call change that wait; the [lock-wait amendment](#amendment-for-the-lock-wait-option-issue-74) gives the precedence and the budget. See the concurrency amendment above for gate child commands.

**Compress.** `pim compress [PATH]` rewrites the store file as header, records and snapshot, with no commands, and removes the sidecar. `--compress-on-close` does the same after a successful command; if that compression fails, the command's result stands and the failure is a warning on standard error. `pim compress --log inline|sidecar` also changes the header's `:log` setting. Compression acts on the canonical path, so a symlink to a store file is followed and not replaced. The new file is written beside the old one, read back and checked to load to the same state, synced and renamed over it, and the directory is synced before the sidecar is removed. A writer removes temporary files left by an interrupted creation or compression. If a crash leaves a sidecar whose last command equals the snapshot's head, the sidecar was already folded: a writer removes it and a reader ignores it. `pim compress --redact-value TEXT` and `--redact-values-file FILE` also replace named values while the file is rewritten. [Removing journal values](0022-removing-journal-values.md)

**Equivalence.** Compression does not change the effective graph. The reducer state loaded from the compressed file equals the state loaded from the uncompressed files: every record, the incoming-edge index and the clock. Applying the same further commands to both yields equal states and equal new identifiers. Identifiers are carried as recorded and never re-derived. This holds for a plain compress. A redacting compress differs from it in exactly the replaced values, each of which becomes the marker `[pim:redacted]`. [Compression and redaction](0022-removing-journal-values.md#compression-and-redaction)

**What compression discards.** It keeps the result of history and drops the history: individual events and which actor wrote each one, command boundaries, and timestamps other than those a node carries (`created_at`, `updated_at`, `closed_at`, comment times). Compression is never implicit. A consumer that needs an audit trail keeps the uncompressed files or a copy of them. A redaction is a compression and discards the same history, and those kept copies still hold any value it removed from the store. [Limits of a redaction](0022-removing-journal-values.md#limits)

**What this backend does not offer.** There is no command receipt and no request-identity replay; idempotency recorded in graph state (attempt identity, invocation keys) is unaffected. There is no `graph export` in the `pim-authority-backup` format, because a compressed store has no chain from genesis; `graph export` produces the EDN archive described above. The files are digest-protected, so a hand edit is refused as a defect. Nothing in the store file records that a sidecar exists, so deleting a sidecar silently discards the commands in it. Every open reads and folds the whole store, so cost grows with file size until it is compressed. Advisory locks are unreliable on network filesystems.

**Entering and leaving.** `pim init --store edn:PATH` creates a store; with `--sidecar-log` the header records `:log :sidecar`. On any later command `--sidecar-log` creates the sidecar if it is absent, which is how an inline store starts using one. `pim --store edn:NEW.edn graph import file:backup.edn` creates a store from a `pim graph export` of a `ladybug:` store, preserving events, command boundaries and identifiers under a new store id. The imported commands are written to the store file, which is created whole or not at all. An export larger than the reader's 16 MiB limit cannot be imported. A graph definition is loaded with `pim graph mount` (ADR 0015); a definition or instance document is not a store file.

**Contract.** The capabilities manifest gains `backends.edn` (`uri: edn:PATH`, writable, no owner, runs). The `receipts` and `graph_export` fields report support per backend. EDN reports `false` and `true` respectively. The backend was introduced under contract 2 (ADR 0020). `compress` becomes a reserved verb name, as `batch` did in `7988e2b`: an app that defines a command with a reserved name is refused. No shipped or historical app defines either. `--compress-on-close` and `--sidecar-log` apply to bound app commands as well as generic verbs. The Python and Node bindings expose both options.

**Deprecation of the Git command journal.** `ladybug:` stores keep their Git journal, owner and native graph, and existing stores keep working. No new capability will be built on the Git journal. Its removal is a separate decision with three preconditions: the `ladybug:` authority moves to the command log above through the existing `CommandJournal` trait; the crash and unknown-outcome contract is restated for an append (today the data is durable before the commit point, and an append makes the write itself the commit point); and consumers move to a new contract version, because head identifiers stop being Git commit ids.

## Differences from the proposal

The implementation follows the sections above. It differs from them, or settles something they left open, in these points.

- **Creation links, it does not rename.** A new store file or sidecar is written to a temporary file, synced and then hard-linked to its final name, and the temporary name is removed. A link fails when the name exists, which gives the no-replace guarantee the proposal asked of a rename. Compression does rename, because it replaces the store file on purpose.
- **A failed creation can leave the lock file.** The proposal says a failed creation leaves no file. The lock file `NAME.edn.lock` is taken before the store file is created and is never deleted, so it can remain after a failed `pim init` or `graph import`. No store file and no temporary file remain.
- **Housekeeping happens at a handle's first write.** Removing stale temporary files, truncating a torn tail, ending a committed final line that lacks its newline and removing an already folded sidecar are done when a handle first writes, not when it opens. A handle that only reads changes no file.
- **A write to the sidecar may still repair the store file.** A command that goes to the sidecar leaves the store file byte for byte as it was, except that a torn tail or a missing final newline in the store file is repaired first.
- **`:log :sidecar` is recorded by any creating command.** The proposal names `pim init --sidecar-log`. Any command that creates the store file with `--sidecar-log` records the setting, for example `pim namespace create` or `graph import`.
- **A store set to `:sidecar` whose log is missing starts a new one.** The next write creates the sidecar from the store file's head. This follows from the Writing rule and from the fact that nothing records that a sidecar existed.
- **Compression skips a file that is already compressed.** When the store file is exactly its compressed form and there is no sidecar, `pim compress` writes nothing and reports `rewritten: false`. Compressing twice therefore leaves the same bytes and the same file.
- **`--compress-on-close` follows any successful command.** It also compresses after a read. It does nothing when the command used no store or the store file does not exist. It runs after the command's handle has closed, so `pim init`, which appends several commands on one handle, is compressed once at the end.
- **The compress result carries more than the proposal listed.** `data` holds `store`, `log`, `commands`, `events`, `records`, `bytes_before` (store file plus sidecar), `bytes_after`, `sidecar_removed` and `rewritten`.
- **Import checks a Ladybug export by restoring it.** A Ladybug authority backup carries no digest of its events: the heads of a `ladybug:` journal are Git commit ids. Before it creates the `edn:` store, `graph import` restores the export into a private scratch directory under the system temporary directory, which republishes every command and refuses an export that does not reproduce its recorded heads. The scratch directory is removed. An import therefore costs one `ladybug:` restore. No owner is started.
- **Import from Ladybug skips the genesis command and empty commands.** The store file holds one command form for each exported command that carries events.
- **Error codes.** The proposal names `db_busy`, `not_found` and `unsupported`. A file defect is reported as `wal_error`. A command that has no EDN form, such as an integer above the signed 64-bit range, is `invalid_args`. A failed append is `io_error` and says that the outcome is unknown. A later write on the same handle is `wal_error` and asks for a reopen. An existing import destination is `conflict`.

[Store selection](0006-store-selection-and-ownership.md) · [Journal and identity](0001-journal-and-identity.md) · [EDN documents](0014-edn-documents.md) · [Consumer contract](0020-consumer-contract.md)
