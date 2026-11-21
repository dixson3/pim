# app-documents — route app commands and EDN freeze/restore through LadybugDB

Repo: `/Users/james/workspace/dixson3/pim-ladybugdb-option-b` (uncommitted; nothing committed/pushed).
Native: release:LadybugDB/ladybug/v0.22.3, storage 49, lbug =0.22.3, aarch64-apple-darwin.

## What changed

* **pim-core** `command.rs`: `CommandStore` trait (GraphRead + Transactional + apply,
  predict_create_ids, per-session appspec, writer_replica, journal_namespaces), implemented
  for the reference `Store<J>`. `gate.rs` and `pim-formula` pour/plan_pour are generic over it.
* **pim-ladybug**: `CommandStore` for `Session`; writer lock is now a Send-able condvar token
  (bindings require `Send`); `LadybugStore::create_from_events` (build+import in staging, crash-safe
  no-clobber publication) and `LadybugStore::read_export` (admission + read-only native open, never
  writable); `EngineConfig::max_db_bytes` (default 256 GiB) — finding: the engine's default
  reserves 8 TiB of address space per Database and failed (`Mmap ... failed`) with a handful of
  concurrent databases in one process.
* **pim-app**
  * `ladybug.rs`: `LadybugLocal` (session on an in-process store: `ladybug-memory:`; extra sessions
    via `Context::new_session`) and `OwnerSession` (owner-served session over `RemoteSession`,
    spec cached and sent before writes/predictions).
  * `store.rs`: `ladybug:DIR` (owner path, auto-starts the injected owner executable, `Existing`
    never creates) and `ladybug-memory:` locators; `Opened::{Ladybug, Owner}`; `with_store!` covers
    them; `with_journal_store!` for reference-oracle/test code. Every verb/app command/builtin/
    process/formula fn is generic over `CommandStore` (no concrete `Store<J>` in verbs).
    Infallible `Store::get`/`nodes` reads replaced by fallible `GraphRead`.
  * **Bug found and fixed**: the CLI's app-command path (`appcmd::run`) ran outside any
    transaction, so a command's id prediction/checks and its write were separate owner commands;
    under concurrent clients this produced `created id differs from prediction`. `appcmd::run` is
    now one complete command (`cx.transact`).
  * Process builtin: on Ladybug runs directly inside the command's owner/native transaction
    (writer lock held from begin, current reads) — no scratch copy.
  * **Staged default locator change**: `Discovery::{Legacy, Ladybug}`, `DEFAULT_DISCOVERY = Legacy`
    (flip in defaults-retirement). Ladybug policy: `<git-common-dir>/pim/store` (shared by linked
    worktrees) else `<cwd>/.pim/store`; explicit Git stays Git; flag/config/implicit SQLite refused
    unchanged; an implicit Git journal with history refused (no silent empty replacement).
    Unit-tested incl. a real `git worktree add`.
  * **Frozen documents** (`document/frozen.rs`) now target LadybugDB: absent destination →
    `create_from_events` (one native import, no-clobber publish; lost race compares against the
    winner); existing destination → owner-protocol `exclusive_maintenance` (live owner/holder =
    `lock_unavailable`), compared through a read-only open (conflict / not-empty / already-restored
    never open writable → bytes unchanged), empty store imported in one native txn; `with_frozen`
    = exclusive lock + consistent export + Instance dispatch + import of exactly the new original
    events (no re-stamping; writes nothing → never opens writable). Existing SQLite frozen files
    dispatch to the legacy module `frozen::sqlite` (unchanged code; `document_p4.rs` keeps it as the
    SQLite oracle until retirement). Document file transport and Git semantics unchanged.
  * `pim doc` help/docs updated (LadybugDB store directories).
* **pim-cli**: injects `pim owner serve` (current_exe, no PATH lookup) as the owner command.

## Checks (receipts/)

| check | result |
|---|---|
| `cargo test --locked -p pim-app --test ladybug_documents` | pass 29/29 (`check-document-lifecycle-and-safety.log`) |
| `cargo test --locked -p pim-cli --test ladybug_cli` | pass 7/7 (`check-actual-cli-owner-path.log`) |
| workspace `cargo test --locked --workspace --no-fail-fast` | 801 passed; 4 failures = surface_smoke `PIM_REGRESSION_PIM_BIN` precondition only (baseline-triaged) (`workspace-tests.log`) |
| `scripts/check-h0.sh all` | PASS (`check-h0-all.log`) |
| clippy `--workspace --all-targets -D warnings`, fmt --check | clean |
| mutation: drop restore conflict detection | 2 tests fail (o12b, concurrent restores) |
| mutation: bypass exclusive lock in frozen ops | 3 tests fail (concurrent claimers, concurrent restores, held lock) |
| mutation (observed during development): `appcmd::run` outside a transaction | `concurrent_clients_one_store` failed (`created id differs from prediction`) |

ladybug_documents: all 24 P4 scenarios ported (F-01 exact events/actors/replicas, O-10..O-18,
B-10 hard floats, C10.5 concurrency, interrupted/aborted restores into empty and absent paths,
safe-open, Git parity, definition export) + native graph == reference fold (visible+hidden),
held lock = lock_unavailable unchanged, no dual authority, destination kinds (foreign/empty dir,
symlink alias, legacy SQLite), app commands on two sessions of one store (rollback of composite
command, concurrent claim exactly one winner with its own replica/actor).
ladybug_cli: generic+app verbs via owner, process runs via owner, 8 concurrent client processes +
contested claim, app errors roll back (committed lamport unchanged), independent stores/owners,
explicit locators (memory, git, missing, SQLite refused unchanged), full freeze/restore lifecycle
incl. owner-running exclusion. No owner processes leaked.

## Residual risks / limits

* Frozen ops/restore into existing stores require that no owner serves the store (exclusive
  maintenance); a store last used via `--store ladybug:` keeps an idle owner up to 300 s →
  `lock_unavailable` until `pim owner stop`. Frozen ops fold the instance through the Rust
  reference `Instance` per command (document-scale), then import new original events natively.
* Restore fault hook for an existing empty store fires before the writable open; native
  mid-commit crash atomicity relies on the pinned engine WAL (pim-ladybug recovery tests).
* Owner errors surface through pim-core codes (e.g. owner transport errors become
  `internal_error`; commit_unknown is not a distinct pim-core code).
* Gate-resolve shell conditions now run inside the command transaction (writer lock held;
  owner txn idle timeout 30 s).
* Bindings (pim-node/pim-py) compile and pass; they pass `owner: None` (no auto-start) —
  distribution strategy is bindings-packages' task.
* Default discovery still Legacy (SQLite/Git) by design; staged for defaults-retirement.
* Patch `app-documents-vs-HEAD.patch` is a diff vs HEAD of the files touched in this step, so it
  also contains earlier uncommitted steps' edits to those files; `changed-files.txt` lists them.
* Tests create small per-user dirs `/tmp/pim-lbdoc-$USER`, `/tmp/pim-doc-cli-$USER` (owner
  runtime/state); Linux x86_64 not run.

## Overview disposition

No change now: `docs/overview` is pinned to source baseline 7fc06d3/189d39f, where "Freeze into
SQLite and continue" is accurate. This checkout makes freeze/restore target LadybugDB, so that
section (and the edn-frozen source excerpt) must be rewritten when the overview is re-baselined
in defaults-retirement.
