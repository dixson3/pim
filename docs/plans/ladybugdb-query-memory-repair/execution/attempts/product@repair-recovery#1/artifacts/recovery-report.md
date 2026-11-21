# repair-recovery: recovery-pending admission and unknown commit outcomes

Node `repair-recovery`, attempt `product:repair-recovery#1`. Approved inputs: budget
`8585d33e…`, design `5e915f2a…` (verify-budget succeeded). This node implements only design D9
and the unknown-outcome reconciliation. It changes no query, write, pool or checkpoint
defaults.

## Implemented (D9)

`crates/pim-ladybug/src/recovery.rs` (new), wired into `LadybugStore::open_with_policy` and
`LadybugStore::read_export`:

- **Detection by file presence only.** A store is recovery-pending when
  `graph.lbug.wal.checkpoint` or `graph.lbug.shadow` exists (pinned v0.22.3
  `StorageConstants`). Error text is never parsed.
- **Exclusive ownership.** The in-process open registry, plus a POSIX `fcntl` whole-file
  write lock on `graph.lbug` (the same lock family the native engine uses). Another owning
  process yields `OwnedElsewhere` (`db_busy`) and nothing changes. While the lock is held,
  the original is read only through the locked descriptor, because closing any other
  descriptor on it would release a POSIX lock.
- **Isolated recovery.** The database and its WAL, frozen-WAL and shadow files are copied to
  `<store>/.pim-recovery-<rand>/`. Only that copy is opened read-write, where native replay
  runs.
- **Validation before publication.** The copy's `PimStoreMeta` must equal the envelope
  (format, schema, store_uuid, native source and storage version). `verify()` must report no
  mismatch between graph and journal fold. The copy must checkpoint and close with no
  WAL/shadow left, and its header must carry the pinned storage version and the envelope
  database id. Any failure removes staging and returns `RecoveryRefused`, with store bytes
  unchanged.
- **Crash-safe roll-forward publication.** The steps, in order:
  1. Write the intent `pim-recovery.json` (staging name, SHA-256 of the recovered database,
     store_uuid) via temp + fsync + rename.
  2. Move the original artifacts into `<staging>/originals/` and hard-link the original
     database there.
  3. Atomically rename the recovered database over `graph.lbug`.
  4. Remove the intent, then the staging directory.

  While an intent exists, `envelope::inspect` refuses with `RecoveryInterrupted`
  (`recovery_pending`). Only a writable open completes it (`finish_publication`). A
  completion with the database already renamed must match the intent's SHA-256 or it is
  refused as `Corrupt`. An intent naming another store is refused. A staging directory with
  no intent is discarded.
- **Read-only export** of a pending store recovers a private copy in the temp dir under a
  shared lock, validates its metadata, exports, and removes the copy. Store bytes are never
  modified and nothing is published.
- **Admission.** Native recovery artifacts must be regular files (symlink or directory is
  refused with `BadComponent`).
- Never erases the WAL without replay, never restamps events, never bypasses the read-only
  metadata precheck. After recovery the store is re-inspected and goes through the ordinary
  read-only precheck.

## Unknown commit outcomes

- `Error::CommitOutcomeUnknown` Display and `Error::reconciliation()` carry an explicit
  method. Keyed: request status or exact retry with the same id and payload (exactly-once).
  Unkeyed: "NOT retried automatically; export or verify the journal". The owner wire message
  (`pim-owner/src/wire.rs`) appends the same method. The code `commit_unknown` and the
  detail (request id) are unchanged.
- No behavioural change to commit/retry. The existing keyed re-check under the writer lock
  already provides exactly-once, and the tests now prove it under concurrency and reopen.

## Tests added

Shared fixture `tests/common/pending.rs` produces a **genuine** recovery-pending store. A
child commits 4 acknowledged keyed commands and a keyed `victim` (200 nodes each), then
starts a checkpoint. The parent SIGKILLs it once the native frozen WAL appears. No file is
fabricated. The test asserts that the pinned engine refuses a read-only open ("recovery is
pending"). Both final runs caught the state on attempt 1 in about 5.2 s, leaving
`graph.lbug.wal.checkpoint`.

- `recovery_contract` (6 tests before, 15 now, including 2 inert child entries):
  - recovered-in-isolation-and-published: the receipt resolves, an exact retry replays,
    mismatched payload gives `conflict`, and identity is preserved across restart;
  - read_export from a private copy leaves bytes unchanged;
  - refused recovery for (a) a damaged frozen WAL and (b) an envelope/metadata store_uuid
    mismatch, with bytes unchanged;
  - recovery is excluded by another process's lock, with bytes unchanged;
  - publication killed at each of staged, intent, originals-moved and renamed: read-only
    admission refuses with bytes unchanged, originals are retained, and a writable open
    completes it;
  - before-commit native failure is a rejected write that publishes nothing; an unkeyed lost
    ack is an honest unknown with reconciliation and is never replayed (exactly one copy
    after reopen);
  - keyed retry after unknown outcomes (lost ack, which committed; before-commit failure,
    which did not) with 4 concurrent clients across reopen gives 0 and 1 executions
    respectively, mismatched payload gives a conflict, and the journal, receipts and clocks
    stay consistent.
- `format_admission` (12 tests before, 17 now): a pending store passes byte admission and is
  recovered rather than refused; symlinked or irregular recovery artifacts are refused
  unchanged; malformed, escaping, foreign and fabricated own-store intents are refused
  unchanged (a fabricated intent cannot make open adopt the current file); a stale staging
  directory without an intent does not block open.
- `query_write_memory_contract` (new target, recovery cases only; `repair-writes` adds the
  rest): a durable commit with an interrupted checkpoint resolves exactly once with 4
  concurrent retries; recovery leaves only the envelope and database, and the recovered
  database is within 10% of a clean import (measured 10,792,960 B vs 10,543,104 B); an
  unkeyed unknown is never replayed across recovery.

## Receipts (attempt artifacts/receipts)

| receipt | result |
|---|---|
| 00/01 baseline recovery_contract / format_admission | 6 / 12 passed |
| 10 atomic_store, 11 native_artifact | 14 / 11 passed |
| 12 owner_contract lost-ack test | 1 passed |
| 13 cargo check pim-ladybug/owner/app/regression all-targets | exit 0 |
| 24, 25 clippy | exit 101 (doc indentation; `.err().expect()`), fixed |
| 30 clippy -D warnings pim-ladybug, pim-owner | exit 0 |
| 31 recovery_contract (required) | 15 passed, 9.5 s, max RSS 547 MB |
| 32 format_admission (required) | 17 passed, 6.7 s, max RSS 526 MB |
| 33 query_write_memory_contract | 3 passed |
| 34 build without fault-injection | exit 0 |
| 20–23, 26–28 | earlier passing runs (23 = repeat run for fixture stability) |

Receipts 10–13 ran before the last two edits (a doc-comment indentation and a test-only
`match`), neither of which affects those targets.

## Limitations

- Pool-exhaustion checkpoint failure (x07/x11) is not reproduced in tests. The recovery
  state is produced by process death during the checkpoint. The diagnosis write/memory
  experiment cap (16) is exhausted, and the native artifacts are the same files.
- The damaged-frozen-WAL refusal surfaces as a native assertion ("UNREACHABLE_CODE")
  returned as an error, not a checksum message. It is refused and byte-identical either way.
- The fixture relies on a kill race (retried up to 8 times). Observed on the first attempt
  in every run.
- Process kill is not power loss. Owner-level end-to-end (pim-owner start over a pending
  store) is covered only through `LadybugStore::open`, which the owner calls under its
  lifetime lock. No owner test exercises a pending store.
- Unrelated hung pid 97972 left untouched.

## docs/overview disposition

No change. `overview.md` "Storage now" makes no claim about recovery or unknown outcomes and
already states that acceptance is blocked. This node is one unaccepted repair slice. The
recovery behaviour should be described for users at `integrate-measure` /
`independent-acceptance`, together with defaults and limits.
