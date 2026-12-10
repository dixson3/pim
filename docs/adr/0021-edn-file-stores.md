# 0021 — EDN file stores

**Status: proposed (2026-12-10).** Not implemented. Plan `edn-file-journal` implements it after operator acceptance. [Plan](../../.momotron/plans/edn-file-journal/plan.edn)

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
- `:clock` is the Lamport high-water mark, store-wide and per namespace.
- Each form is subject to the existing reader limits (16 MiB, 128 levels). The file as a whole has no size limit.

**Chain.** Commands form a hash chain. The genesis head is the sha256 of the canonical JSON of the header's format, version and store id. `:log` is a setting, not part of the identity, so changing it does not change the chain. A command's `:digest` is the sha256 of the canonical JSON of its parent head, its sequence number and its events including `at`; it becomes the head. `:seq` numbers commands from 1 over the whole life of the store. A snapshot records the head and sequence number of the last command it covers, so the chain and the numbering continue across compression; its `:digest` is the sha256 of the canonical JSON of its records in file order, its clock, its head and its sequence number. A sidecar names its store and the head and sequence number it continues from.

**Loading.** Open reads the store file, then the sidecar when one exists, and folds snapshot records and then commands in order. A sidecar that exists is always loaded, whatever the header's `:log` says.

**Writing.** A command that runs as one application transaction is appended as one `command` form followed by a newline, then synced, before it is acknowledged. A verb that today commits in several steps, such as `pim init` on an existing store, appends one form per step, as it does on other backends. The form goes to the sidecar when one exists, when the header says `:sidecar`, or when the command is given `--sidecar-log`; otherwise to the store file. Before appending, the writer reads back the form it printed and compares it with what it meant to write; a command that the reader would refuse (a form over the reader limits, a value the event form cannot carry) is refused with nothing written.

**Creation.** A store file is created wherever a `ladybug:` store would be: by any open in create mode (`pim init`, `pim app import`, `pim namespace create`, a binding handle opened with create), and never by an open of an existing store, which is `not_found` for a missing file. A new store file holds only its header. It and a new sidecar are each created whole: written to a temporary file in the same directory, synced, renamed into place without replacing an existing file, and the directory synced, before the creating command is acknowledged. A failed creation leaves no file. A file without a complete header is a defect. `pim init` then appends its steps as separate commands, as on other backends, and is safe to rerun after an interruption.

**Failed write.** A write or sync failure is reported as an error whose outcome is unknown; the next open decides it by the torn-tail rule. The handle that saw the failure refuses every further write until it is reopened, because its in-memory state no longer matches the file.

**Torn tail.** Only the final line can be torn, and only when it has no terminating newline. If that line is a complete command that is valid and chains from the head, it is committed and a writer adds the newline. Otherwise it was never acknowledged: a writer holding the lock truncates it and a reader ignores it. Every other defect is refused and nothing is dropped or repaired: a newline-terminated line that is not a valid form, a bad digest, a broken chain, a sequence gap, an unknown form, a sidecar for another store or another head.

**Locking.** A handle takes the exclusive advisory lock on `NAME.edn.lock` when it opens the store and holds it until it closes. The CLI opens and closes per command, so concurrent CLI processes serialize. Waiting is bounded at 10 seconds, overridable with the environment variable `PIM_EDN_LOCK_TIMEOUT_MS` (read where the store is opened), and ends in `db_busy`. Two consequences follow. A long-lived binding handle excludes other clients until it is dropped; the bindings have no close method. A child process started by a command, such as a gate's command condition, cannot open the same store and gets `db_busy`.

**Compress.** `pim compress [PATH]` rewrites the store file as header, records and snapshot, with no commands, and removes the sidecar. `--compress-on-close` does the same after a successful command; if that compression fails, the command's result stands and the failure is a warning on standard error. `pim compress --log inline|sidecar` also changes the header's `:log` setting. Compression acts on the canonical path, so a symlink to a store file is followed and not replaced. The new file is written beside the old one, read back and checked to load to the same state, synced and renamed over it, and the directory is synced before the sidecar is removed. A writer removes temporary files left by an interrupted creation or compression. If a crash leaves a sidecar whose last command equals the snapshot's head, the sidecar was already folded: a writer removes it and a reader ignores it.

**Equivalence.** Compression does not change the effective graph. The reducer state loaded from the compressed file equals the state loaded from the uncompressed files: every record, the incoming-edge index and the clock. Applying the same further commands to both yields equal states and equal new identifiers. Identifiers are carried as recorded and never re-derived.

**What compression discards.** It keeps the result of history and drops the history: individual events and which actor wrote each one, command boundaries, and timestamps other than those a node carries (`created_at`, `updated_at`, `closed_at`, comment times). Compression is never implicit. A consumer that needs an audit trail keeps the uncompressed files or a copy of them.

**What this backend does not offer.** There is no command receipt and no request-identity replay; idempotency recorded in graph state (attempt identity, invocation keys) is unaffected. There is no `graph export` in the `pim-authority-backup` format, because a compressed store has no chain from genesis; the files are their own backup. The files are digest-protected, so a hand edit is refused as a defect. Nothing in the store file records that a sidecar exists, so deleting a sidecar silently discards the commands in it. Every open reads and folds the whole store, so cost grows with file size until it is compressed. Advisory locks are unreliable on network filesystems.

**Entering and leaving.** `pim init --store edn:PATH` creates a store; with `--sidecar-log` the header records `:log :sidecar`. On any later command `--sidecar-log` creates the sidecar if it is absent, which is how an inline store starts using one. `pim --store edn:NEW.edn graph import file:backup.edn` creates a store from a `pim graph export` of a `ladybug:` store, preserving events, command boundaries and identifiers under a new store id. The imported commands are written to the store file, which is created whole or not at all. An export larger than the reader's 16 MiB limit cannot be imported. A graph definition is loaded with `pim graph mount` (ADR 0015); a definition or instance document is not a store file.

**Contract.** The capabilities manifest gains `backends.edn` (`uri: edn:PATH`, writable, no owner, runs). Every backend entry gains two booleans, `receipts` and `graph_export`, stating whether that backend returns command receipts and supports `graph export`; both are false for `edn`. Adding a backend and adding fields keep contract version 2 (ADR 0020). `compress` becomes a reserved verb name, as `batch` did in `7988e2b`: an app that defines a command with a reserved name is refused. No shipped or historical app defines either. `--compress-on-close` and `--sidecar-log` are CLI options in this slice; if the shared locator type makes them settable from a binding, that path is neither documented nor tested here. The locator reaches the Node and Python handles through the shared facade; this slice tests the Node facade only.

**Deprecation of the Git command journal.** `ladybug:` stores keep their Git journal, owner and native graph, and existing stores keep working. No new capability will be built on the Git journal. Its removal is a separate decision with three preconditions: the `ladybug:` authority moves to the command log above through the existing `CommandJournal` trait; the crash and unknown-outcome contract is restated for an append (today the data is durable before the commit point, and an append makes the write itself the commit point); and consumers move to a new contract version, because head identifiers stop being Git commit ids. Until then `ladybug:` remains the backend for concurrent long-lived clients such as Momotron.

[Store selection](0006-store-selection-and-ownership.md) · [Journal and identity](0001-journal-and-identity.md) · [EDN documents](0014-edn-documents.md) · [Consumer contract](0020-consumer-contract.md)
