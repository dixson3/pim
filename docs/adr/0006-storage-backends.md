# ADR 0006: Storage backends — git by default for project-local memory, sqlite by default for central multi-tenant memory

**Status:** accepted; defaults and the SQLite backend superseded by
[Amendment 1](#amendment-1-2026-11-17-ladybugdb-is-the-default-store-sqlite-is-retired)
(2026-11-17). The Git journal decision and its measurements stand as dated history.
**Date:** 2026-10-22
**Plan:** plan-001-james-dixson-c3af0a (Issue 2.6; builds on Issues 2.1-2.5)

## Context

Under [ADR 0001](0001-journal-is-truth.md) the journal is the only durable state, so a storage
backend is a `Journal` implementation and nothing more. Epic 2 built two:

- `pim-sqlite` (`SqliteJournal`): one `iota` table keyed `(ns, lamport, replica)`, WAL mode,
  one transaction per append (Issue 2.1).
- `pim-git` (`GitJournal`): grite's WAL layout under `refs/pim/<ns>/wal`, with one commit per
  append, a `GRITECNK` CBOR chunk named by its BLAKE2b-256 event id, and optional snapshot refs.
  It writes no working-tree files (Issue 2.2).

There are two deployment shapes (Issue 2.3):

- **Project-local:** memory lives with one project. For git that is the project's own `.git`,
  found by discovery from any subdirectory (`GitJournal::project_local`). For sqlite it is
  `<project>/.pim/pim.db` (`SqliteJournal::project_local`), which matched the CLI's original
  default `--db` (replaced by plan-002; see the audit clarification below).
- **Central multi-tenant:** one store serves many tenants. For git that is one bare repository
  with one ref namespace per tenant (`GitJournal::central`, `TenantJournal`). For sqlite it is
  one database file with `ns` as the partition key (`SqliteJournal::central`,
  `SqliteTenant`).

Sync between git clones (Issue 2.4) and external refs carried through rebuild and sync
(Issue 2.5) are implemented and tested. Two risks were open going in:

- [plan R1](../plans/plan-001-james-dixson-c3af0a/plan.md) (line 248): gix write ergonomics
  might be bad enough to force a fall back to git2.
- [plan R3](../plans/plan-001-james-dixson-c3af0a/plan.md) (line 250): multi-tenant
  namespaces in a bare git repository have no prior art.

The question this ADR answers is which backend to use by default in each shape.

### Benchmark

Source: `crates/pim-git/tests/bench.rs`. Run it with
`cargo test -p pim-git --release --test bench -- --ignored --nocapture`.

**Workload:**

- 10,000 `issue` nodes and 20,000 edges, all created through `Store::apply` in batches of 500
  mutations. That is 60 appends: 60 sqlite transactions, or 60 WAL commits on git. The edges
  are a 9,999-edge binary `child` tree, 10,000 `relates` edges and 1 `see_also` edge.
- 200 single-iota appends made directly on the journal, to measure per-append backend latency.
- A cold rebuild (`Store::open` on a fresh handle), checked to equal the live projection.
- A point read (`Store::get`) of all 10,000 nodes.
- A 5-deep breadth-first walk over `child` edges (63 nodes) from each of 1,000 roots.

**Environment:** Apple M5, 24 GiB RAM, macOS 27.0.1, rustc 1.99.1, release profile, tempfile
directories on the internal SSD. The "memory" row is `MemoryJournal`: core cost with no
backend at all.

The table shows two consecutive runs, as run 1 / run 2:

| backend | create 10k nodes (ms) | create 20k edges (ms) | single append (ms/op) | cold rebuild (ms) | rebuild after +200 singles (ms) | point read (ns/op) | 5-deep walk (µs/walk) | on disk (MB) |
| :-- | --: | --: | --: | --: | --: | --: | --: | --: |
| memory | 105.0 / 119.5 | 557.1 / 565.2 | – | 31.8 / 34.1 | – | 217 / 220 | 3.7 / 4.1 | – |
| sqlite | 189.7 / 153.9 | 895.9 / 901.9 | 0.096 / 0.116 | 97.9 / 94.2 | 97.2 / 97.1 | 229 / 230 | 4.0 / 4.1 | 12.6 |
| git (bare) | 201.3 / 194.1 | 794.9 / 792.9 | 2.307 / 2.193 | 126.8 / 138.8 | 216.5 / 197.3 | 224 / 243 | 3.8 / 4.9 | 4.4 |

Git extras, same runs:

- The WAL had 260 commits after the singles.
- Writing a snapshot at the head took 293.4 / 293.0 ms.
- A cold rebuild from that snapshot took 104.4 / 107.5 ms, down from 216.5 / 197.3 ms without
  it.

**What the numbers say:**

- **Bulk writes are dominated by core, not storage.** On edges, the memory baseline alone takes
  557-565 ms of the 793-902 ms the backends take. `Store::apply` clones the projection once per
  batch to validate it, and that cost does not depend on the backend. At batch granularity,
  git and sqlite are within about 15% of each other.
- **Per-append latency is where they differ.** One git WAL commit costs about 2.2 ms. It
  writes a blob, four nested trees, `meta.json`, a root tree, a commit and a ref update, all
  as loose objects. One sqlite transaction costs about 0.1 ms, roughly 20× less. Both are well
  below a human-scale or agent-step-scale command. Only the central shape, with many writers
  funnelled into one store, would feel the difference.
- **Cold rebuild grows with commit count on git.** About 130 ms at 60 commits and about 205 ms
  at 260 commits works out to roughly 0.4 ms per WAL commit. Sqlite stays flat at about 96 ms
  because the cost there is per row, not per append. A snapshot brings git back to sqlite's
  level. Snapshot cadence is therefore the knob for long-lived git WALs.
- **Point reads and DAG walks are backend-independent:** about 220-240 ns per read and about
  4-5 µs per 63-node walk. Both are served from the in-memory projection after rebuild, as
  ADR 0001 and [ADR 0005](0005-queries-in-rust-no-duckdb.md) intend.
- **Git is about 3× smaller on disk** (4.4 MB vs 12.6 MB including `-wal`/`-shm`), because
  chunks are zlib-compressed CBOR.

### Risk outcomes

- **R1, gix ergonomics: did not materialise for storage; transport is the gap.** gix 0.89
  covered everything the journal needs:
  - `write_blob`/`write_object` for chunks and trees;
  - `commit_as` for appends;
  - `new_commit_as` for ref-less rebase commits;
  - `reference(.., PreviousValue::MustExistAndMatch)` for compare-and-swap ref moves;
  - `references().prefixed()` for namespace listing.

  No git2 fallback was needed. gix 0.89 has **no push**, however, so `GitJournal::sync` shells
  out to the `git` binary for both fetch and push (`git --git-dir <repo> fetch|push`). That is
  the "fall back behind the same trait" escape hatch R1 anticipated, applied to transport only.
  The sync layer therefore needs `git` on `PATH`, and the journal itself does not.
- **R3, multi-tenant git namespaces: resolved.** The isolation tests pass in both shapes on
  both backends: `namespace_isolation_central_bare_repo`, `namespace_isolation_project_local_repo`,
  `namespace_isolation_central_db` and `namespace_isolation_project_local_db`. A tenant handle
  (`TenantJournal` / `SqliteTenant`) rejects any read or append of another namespace, including
  forged iotas, before it touches storage. A `Store` over the handle cannot see or mutate
  another tenant's nodes, and the other tenant's ref or rows are byte-identical afterwards.
  Per-tenant refs `refs/pim/<tenant>/wal` in one bare repository work and reuse the
  single-tenant code unchanged. That confirms the inference in exp-002 line 103. The isolation
  is **handle-level**: git has no per-ref read ACL, so a raw `git fetch` of `refs/pim/*` from a
  central repository returns every tenant. Sqlite has the same property at file level.

## Decision

pim uses a **git journal by default for project-local memory** and a **sqlite journal by
default for central multi-tenant memory**. Both backends remain supported in both shapes
behind the `Journal` trait.

- **Project-local default: `GitJournal::project_local`.** It works in the project's own
  repository, under `refs/pim/<ns>/`, and never touches branches, the index or the working
  tree. Memory then travels with the project over the remotes it already has (`sync`
  push-rebase), the WAL is 3× smaller, and the 2.2 ms append is invisible at CLI cadence. Use
  `SqliteJournal::project_local` (`.pim/pim.db`) when the directory is not a git repository or
  memory must not leave the machine.
- **Central default: `SqliteJournal::central`, with one `SqliteTenant` per tenant.** Appends are
  about 20× cheaper (0.1 ms), cold rebuild stays flat as history grows, there is no snapshot
  cadence to manage, and no external `git` process is involved. A central bare git repository
  with `TenantJournal` is the supported alternative where tenants must replicate over git.
  In that case, restrict which `refs/pim/<tenant>/*` each client may fetch at the git server.
- Every multi-tenant entry point hands callers a tenant handle, never the raw journal.
- Git sync never rewrites remote history. Divergence is resolved by event-id diff and
  re-append on the remote head, and convergence is by `(lamport, replica)` replay order.
  Snapshots are local and are not pushed.
- Long-lived git WALs take a snapshot periodically. A rebuild costs about 0.4 ms per WAL
  commit past the newest snapshot.

## Consequences

- **The original CLI-default mismatch is resolved by plan-002.** The old
  `--db .pim/pim.db` / `--git <path>` convention has been replaced CLI-wide by `--store`,
  local config, then enclosing-repository discovery with a `.pim/pim.db` fallback
  ([ADR 0012](0012-cli-surface-and-journal-bindings.md), Store resolution).
- **Bulk-write cost is a core problem, not a backend one.** `Store::apply` clones the
  projection per batch. At 10k nodes, single-mutation applies pay that clone every time. A
  copy-on-write or delta scratch projection is the next performance lever. That is *inferred*
  from the memory baseline and not measured per apply.
- **Sync needs the `git` binary** until gix gains push. Fetch could move to gix earlier; this
  was not attempted.
- **Two tenants sharing one central git repository share an object database.** Identical
  content dedupes across tenants, and an object id alone reveals nothing. Both are acceptable
  under handle-level isolation, but a hostile-tenant threat model needs one repository per
  tenant.
- **Deferred:** a measured multi-writer central benchmark (concurrent tenants on one sqlite
  file vs one bare repository), and snapshot GC.

## Audit clarification (2026-10-25)

Plan-002 implemented the front-end work originally owed here; current resolution lives in
`crates/pim-app/src/store.rs` after plan-005's library extraction. This update changes no
backend default or isolation boundary and does not remeasure or rewrite the 2026-10-22
benchmark above.

## Evidence

| Claim | Source | Quote |
| :-- | :-- | :-- |
| grite's layout and rebase are the design ported | [exp-002](../plans/plan-001-james-dixson-c3af0a/findings/exp-002-beads-grite-source.md) line 25 | "On non-fast-forward push, `push_with_rebase` (`sync.rs:205-270`) reads local events, pulls (ref now = remote head), diffs by `event_id`, re-appends the unique events on top, pushes again. History is never rewritten" |
| Rebase port judged small and correct | [exp-002](../plans/plan-001-james-dixson-c3af0a/findings/exp-002-beads-grite-source.md) line 84 | "Push-rebase by event-id diff, never rewrite \| borrow verbatim \| `sync.rs:205` is ~60 lines and correct for append-only" |
| grite used git2, gix was preferred | [exp-002](../plans/plan-001-james-dixson-c3af0a/findings/exp-002-beads-grite-source.md) lines 22, 86 | "git crate is `git2 = \"0.20\"` with `vendored-libgit2`/`vendored-openssl` … Not gix." / "prefer gix for pure-Rust builds; API surface used is small (treebuilder, commit, refs, fetch/push)" |
| Multi-tenant git was unproven (R3) | [exp-002](../plans/plan-001-james-dixson-c3af0a/findings/exp-002-beads-grite-source.md) line 103 | "Multi-tenant central storage is **not** solved by either codebase … (inferred: a per-project ref namespace `refs/pim/<project>/wal` in a central bare repo would reuse the same code; uncorroborated)" |
| gix covers object writes and ref transactions | [exp-003](../plans/plan-001-james-dixson-c3af0a/findings/exp-003-crate-landscape.md) line 21 | "`gix-odb`/`gix-ref`/`gix-object` (all 2026-10-08) give direct blob write + ref transactions without a worktree" |
| rusqlite fits project-local and single-process central | [exp-003](../plans/plan-001-james-dixson-c3af0a/findings/exp-003-crate-landscape.md) line 31 | "`bundled` feature; sync; best for project-local DB and a single-process central DB" |
| Both backends link into the binding targets | [exp-010](../plans/plan-001-james-dixson-c3af0a/findings/exp-010-cdylib-link.md) line 4 | "gix 0.89 + rusqlite 0.40 (bundled SQLite 3.53.2) link and load cleanly as a napi-rs 3.14 cdylib (node 24) and a pyo3 0.30.1 cdylib" |
| gix 0.89 has no push (R1 transport outcome) | **measured** in this issue: `gix-0.89.0/src` exposes `new_commit_as` and `reference(.., PreviousValue)` but no push API; `pim-git/src/sync.rs` shells out for fetch/push | — |
| Benchmark numbers | **measured**: `crates/pim-git/tests/bench.rs`, two release runs on 2026-10-22 (table above) | — |
| Isolation, sync convergence and refs survival | **measured**: SC3 (`namespace_isolation`, 4 tests), SC4 (`sync_converges`, 2 tests), SC3b (`external_ref`, 3 tests), all exit 0 | — |

## Amendment 1 (2026-11-17): LadybugDB is the default store; SQLite is retired

**Plan:** `ladybugdb-option-b` (Momotron bundle `docs/plans/ladybugdb-option-b`, implementation
contract §1–§8; step `defaults-retirement`). This amendment supersedes the two defaults above
and the SQLite backend. It keeps [ADR 0001](0001-journal-is-truth.md): the original iotas are
still the only authority, and every indexed graph row is rebuildable from them. The Git journal,
its sync and its unsupported Git write operations are unchanged. The 2026-10-22 benchmark above
is dated history and was not re-run.

### Decision (implemented in this working tree)

- **Default engine.** Both in-memory and persistent stores use LadybugDB, an embedded graph
  database. It is pinned to the immutable release `LadybugDB/ladybug v0.22.3`
  (`6a3e04a8f28474a258f68fe5030dfd88df26eff6`, crate `lbug =0.22.3`, storage version 49),
  with per-target archive checksums in
  `crates/pim-ladybug/native/ladybug-native.lock.json`. The build is forced through
  `.cargo/config.toml` and refuses any override that would select a different library. The
  identity and storage version are checked again at runtime.
- **One store holds the journal and the graph** (`crates/pim-ladybug`, schema v1):
  - the original iotas, keyed by `(ns, lamport, replica)`; a different event at an occupied
    stamp is refused, never silently deduplicated;
  - the complete reducer records: the visible node and its hidden merge state, tombstones,
    explicit edge ids and incoming adjacency;
  - commit records, namespace clocks and request receipts.

  One application command commits all of these in **one** native transaction. A PIM-owned
  envelope is checked before any writable open, so a foreign, newer, truncated or symlinked
  path is refused unchanged. `verify` and the verified `rebuild` recompute the graph from the
  original events.
- **Per-store owner** (`crates/pim-owner`, protocol v1). Each persistent store is served by one
  owner process, which holds the only writable database object. Clients reach it over a
  private `0600` Unix socket and handshake on store UUID, canonical location, generation and
  native identity. Writes are serialized per store, with bounded waits (writer 10 s,
  transaction idle 30 s, 64 connections, 5 min idle exit). Request ids make retries
  idempotent; an unknown commit outcome is resolved with a status query. Current reads go
  through the owner only. Independent stores get independent owners. The `pim` CLI starts an
  owner from its own executable (`pim owner serve`). Node and Python packages start a bundled
  `pim-owner` after checking its manifest, platform, SHA-256 and identity. Neither looks on
  `PATH`.
- **Implicit discovery** (`crates/pim-app/src/store.rs`, `resolve_uri`). A store is resolved
  from `--store`, else the `store` key of the nearest `.pim/pim.toml`, else implicitly:
  - inside a Git repository, `ladybug:<git-common-dir>/pim/store`, one store shared by every
    linked worktree;
  - outside Git, `ladybug:<cwd>/.pim/store`.

  This replaces both Git-first project discovery and the `.pim/pim.db` SQLite fallback. An
  explicit or configured `git:` store stays Git. A store not tied to one project (formerly
  the sqlite "central" default) is an explicit `ladybug:DIR` shared through its owner.
  `ladybug-memory:` is a store private to its process.
- **SQLite is retired.** The `pim-sqlite` crate is removed, and no shipped crate depends on
  `rusqlite` or `libsqlite3-sys` (checked by `cargo metadata` in `defaults_retirement`). The
  CLI, `pim-app` and both bindings refuse every SQLite store with `unsupported` and a message
  saying what to do. pim does not open, convert, truncate or replace the store, and does not
  create a new empty store in its place. That covers:
  - an explicit `sqlite:` locator, a configured one, an implicit `.pim/pim.db`, and a SQLite
    file named as a LadybugDB path;
  - a pre-LadybugDB SQLite frozen document store.

  An implicit Git journal that already holds `refs/pim/*` history, with no LadybugDB store yet,
  is also refused, with the `--store git:` alternative named. SQLite code survives only as
  the non-published regression harness's historical reference reader
  (`crates/pim-regression/src/legacy_sqlite`). It keeps the recorded H0 SQLite library
  evidence runnable. Four historical H0 cells that observed SQLite through a product surface
  (CLI ×3, rust-facade ×1) cannot be satisfied without forging evidence. They are reported
  `not-run` under a closed registry (`crates/pim-regression/src/retired.rs`).

### Limits (measured or known; not hidden)

- **Platforms.** The owner and packages are built for macOS arm64 (macOS 14 or later) and
  Linux x86_64 (glibc 2.39 or later, OpenSSL 3, GLIBCXX 3.4.31). Linux was cross-built and
  run only in an emulated amd64 container, never on real x86_64 hardware. Other targets are
  refused. IPC is Unix-only; Windows is not addressed. The macOS packages bundle a relinked
  Homebrew OpenSSL 4 and are ad-hoc signed, not notarized.
- **Durability.** Power-loss behaviour is the pinned engine's WAL/checkpoint contract plus the
  envelope publication protocol. It is not inferred from the SIGKILL recovery tests.
- **Frozen document stores.** Operations and restores into existing stores need exclusive
  ownership: a live owner yields `lock_unavailable` until `pim owner stop`.
- **Tenants.** There is no LadybugDB tenant handle equivalent to the retired `SqliteTenant`.
  Namespaces partition a store, but handle-level tenant isolation exists only on the Git
  `TenantJournal`.
- **Performance.** On the identical 10k-node / 20k-edge history, the LadybugDB paths are much
  slower than the captured SQLite + in-memory projection baseline, for writes and for
  per-node reads (table below). Correctness parity held: the same iotas, nodes, live edges and
  ready/blocked counts. This is a measured regression of the native read/write path. No
  speedup is claimed.

### Measurements

Harness: `scripts/bench-ladybug.sh` driving `pim-ladybug-bench`
(`crates/pim-regression/src/bin/pim-ladybug-bench.rs`). It replays the identical deterministic
history the captured baseline used: seed `0x5EED0B2026`, 10,000 issue-app nodes in 100 batches,
20,000 edges in 200 batches (8,000 `blocks`, 2,000 `parent-child`, 1,000 `waits-for`, 9,000
soft), 10,000 priority labels in 20 batches of 500, and 2,000 closes. The baseline numbers are
copied verbatim into `scripts/bench-ladybug/baseline-sqlite.json` from the captured artifact;
SQLite no longer exists in the tree and was not re-measured. Host: Apple M5, 24 GiB, macOS 27,
rustc 1.100.0, release build, 2026-11-17.

**With the product defaults the history fails (blocking).** The default engine buffer pool is
64 MiB. With it, the first 500-label command (after 10k nodes and 20k edges) failed. On the
default checkpoint policy it failed after commit: `commit outcome unknown` — "Transaction
committed successfully, but the post-commit checkpoint failed … The buffer pool is full and
no memory could be freed". `scripts/bench-ladybug.sh` therefore exits 1 (receipt
`bench-ladybug/`, 1,322 s). An experiment with a 1 GiB auto-checkpoint threshold removed the
superlinear growth of the edge phase, but the same command then failed inside the transaction
for the same reason. So the defect is the buffer-pool bound against one command's working set,
not only checkpoint cadence. Before the failure, the default policy's edge batches slowed
superlinearly: about 2.7 s per batch at first, 16 s per batch by batch 180.

**Characterisation with a 512 MiB buffer pool (not the product default).** `generate` and the
owner were given `--buffer-pool-bytes 536870912`. The identical history then completed, and
fixture parity held exactly:
- 42,000 iotas, 10,000 nodes, 20,000 live edges;
- readiness 3,919 ready / 5,118 blocked, natively and through the owner;
- 42,250 iotas after the identical 250 appends.

The run shared the machine with another benchmark, so absolute times are pessimistic.

| metric | unit | SQLite + Rust projection (baseline) | LadybugDB in-process | LadybugDB via owner | in-process / SQLite |
| :-- | :-- | --: | --: | --: | --: |
| history: create 10k nodes (100 batches) | ms | 339.7 | 90,978.7 | – | 267.9 |
| history: create batch p50 | ms | 3.034 | 907.8 | – | 299.2 |
| history: add 20k edges (200 batches) | ms | 1,858.3 | 564,543.3 | – | 303.8 |
| history: edge batch p95 | ms | 13.7 | 3,337.1 | – | 244.0 |
| history: labels | ms | 342.8 | 170,962.4 | – | 498.8 |
| history: closes | ms | 578.9 | 35,754.7 | – | 61.8 |
| cold open (SQLite: open+replay; Ladybug: open+first read; owner: start+connect) | ms | 118.0 | 203.6 | 819.2 | 1.730 |
| rebuild from journal (mean of 3; Ladybug: verified native rebuild) | ms | 74.0 | 6,812.4 | – | 92.0 |
| verify (fold journal, compare stored graph) | ms | – | 405.6 | – | – |
| import 42k original events into a new store (one native transaction) | ms | – | 12,697.2 | – | – |
| point lookup per op | us | 0.110 | 5,952.7 | 7,541.5 | 54,109.4 |
| adjacency (out+in) per op | us | 0.348 | 1,221.3 | 1,280.0 | 3,513.7 |
| readiness, full namespace p50 | ms | 10.6 | 73,827.2 | 90,614.2 | 6,974.4 |
| incremental append (set) p50 | ms | 9.789 | 28.2 | 28.0 | 2.880 |
| incremental append (set) p95 | ms | 10.3 | 32.1 | 30.1 | 3.100 |
| incremental append (edge) p50 | ms | 9.919 | 45.1 | 45.9 | 4.540 |
| owner RPC round trip p50 (absent point read) | ms | – | – | 7.362 | – |
| owner warm connect (second client) | ms | – | – | 3.716 | – |
| process max RSS: measure | MB | 193.3 | 826.7 | – | 4.280 |
| process max RSS: history build | MB | 127.6 | 334.6 | – | 2.620 |
| owner RSS idle / active (one store) | MB | – | – | 91.0 / 161.5 | – |
| three stores: in-process idle RSS aggregate | MB | 241.5 | 373.2 | – | 1.550 |
| three stores: owner RSS aggregate idle | MB | – | – | 255.3 | – |
| three stores: owner RSS aggregate active | MB | – | – | 407.4 | – |
| store on disk (a) | MB | 16.7 | 92.6 | – | 5.540 |

Query samples are smaller than the baseline's 10,000 ids (in-process 1,000, owner 300,
three-store 100) to fit the check budget; per-operation values are comparable, totals are not.
Stores b and c were built by importing store a's original events in one native transaction
each (12.7 s) and verified.

Reading the table:
- **Write path.** The batched history build is about 270–500× slower; it took 862 s against
  3.1 s. One single-mutation command costs about 28–45 ms, against about 10 ms.
- **Read path.** A point read costs about 6 ms against 0.11 µs; an adjacency read about
  1.2 ms. Full-namespace readiness takes 74 s in-process and 91 s through the owner, against
  about 10 ms. Every read is a native statement, plus one RPC when it goes through the owner
  (round trip 7.4 ms p50).
- **Resources.** Rebuild takes 6.8 s against 74 ms, and the store on disk is 92.6 MB against
  16.7 MB. One owner uses 91 MB of RSS idle and 162 MB active. Three owners together use 255 MB
  idle and 407 MB active; three in-process holders use 373 MB, against 242 MB for the
  baseline. Memory is bounded per store by the engine configuration, but the default bound is
  too small for this workload.
- **Correctness.** Parity with the reference held, natively and through the owner.

Acceptance is blocked on the failed default-configuration run and on the size of the
regression. Sizing the buffer pool, or the command and batch working set, is an operator
decision recorded in the step report. This amendment does not change it.

### Evidence

| Claim | Source |
| :-- | :-- |
| Engine pin, checksums, build-time refusal | `crates/pim-ladybug/native/ladybug-native.lock.json`, `crates/pim-ladybug/build.rs`, `.cargo/config.toml`; test `native_artifact` (11/11) |
| One native transaction per command; format admission | `crates/pim-ladybug/src/store.rs`, `src/envelope.rs`; tests `atomic_store` (14/14), `format_admission` (12/12) |
| Native graph equals the Rust reference, visible and hidden state | `crates/pim-regression/tests/ladybug_parity.rs` (5/5; 12 historical fixture families, multi-replica and process histories) |
| Owner lifecycle, worktree routing, crash recovery | `crates/pim-owner/tests/owner_contract.rs` (15/15), `recovery_contract.rs` (6/6) |
| Default routing, refusals, no shipped SQLite dependency | `crates/pim-regression/tests/defaults_retirement.rs` (real `pim` executable; `cargo metadata --locked`) |
| Installed packages and platform refusals | `scripts/check-ladybug-packages.sh` (macOS arm64 65/65; Linux x86_64 emulated 60/60) |
| Measurements | `scripts/bench-ladybug.sh`, `crates/pim-regression/src/bin/pim-ladybug-bench.rs`; baseline copy `scripts/bench-ladybug/baseline-sqlite.json` |


## Amendment 2 (2026-11-20): Git command-journal authority with LadybugDB materialization

**Plan:** `ladybugdb-journal-authority`. Supersedes Amendment 1's native-only transaction
authority and the failed witnessed-WAL protocol (repair successor 3). Amendment 1's
measurements and evidence stay as historical record. The selected default is **Git command
journal (authority) + LadybugDB graph (derived, disposable only for the new format with an
intact journal)**. Existing native-authoritative stores are never reinterpreted, migrated or
deleted.

### Implemented (node `command-journal`)

- **Publication protocol** (`crates/pim-git/src/authority.rs`), under a cross-process
  `flock` writer/maintenance lease: write blob/tree/commit; barrier every loose object file,
  its fan-out directory and, for new fan-outs, `objects/`; strictly re-read the ref (regular
  file, 40-hex, not symbolic, not packed) and compare with the expected parent; create
  `authority.lock` exclusively, write and barrier it; rename it over the ref; barrier
  `refs/pim`. Only then is a commit acknowledged. Errors before the rename are certain
  rejections; at or after it they are `Unknown` and block the handle until `resolve` decides
  against the validated chain, re-running barriers before confirming.
- **Barriers:** macOS `fcntl(F_FULLFSYNC)` on files and directories; Linux `fsync`. Errors are
  never ignored or downgraded. `gix`'s tempfile rename is not treated as a barrier.
- **Admission:** `qualify_filesystem` accepts APFS on macOS arm64 and ext4/XFS/btrfs on Linux
  x86_64, and requires a file+directory barrier probe to succeed. Other filesystems (tmpfs,
  network, FUSE, overlay, device) and other platforms are refused. There is no weaker mode.
- **Initialization:** durable marker `initializing` → genesis with `MustNotExist` → marker
  `initialized`. Initialized-without-ref, ref-without-marker, foreign identity, legacy
  namespace journals and non-empty unmarked directories are refused unchanged.
- **Retention:** `gc.auto=0`, `maintenance.auto=false`, `gc.pruneExpire=never`, no reflogs;
  checked at open. No pruning is implemented.
- **Experiment supervision:** `scripts/authority/supervise.py` (sleep-inclusive deadlines,
  leash-owned process groups, hash-chained durable ledger, pre-launch limit refusal).

### Evidence classes and limits

| Class | Evidence |
| :-- | :-- |
| Documented OS guarantee | `F_FULLFSYNC` (Apple `fcntl(2)`), `fsync(2)` on ext4/XFS/btrfs |
| Observed step ordering | `command_authority_contract::observed_barrier_order_precedes_acknowledgement` |
| Deterministic persistence model | crash at every publication step, unsynchronized rename kept and reverted; negative control without object barriers fails |
| Process death | child `abort()` at object/lock/rename/ref-dir steps; parent reopens |
| Platforms | macOS arm64 APFS (native); Linux x86_64 binaries on XFS in a podman VM (x86_64 userspace emulated on an aarch64 Linux kernel) |

This is durable acknowledged publication **under the documented working filesystem/device
contract**. It is not a physical power-loss certification of arbitrary media. A device that
acknowledges a flush it did not perform, coordinated destruction of all authoritative evidence,
or a malicious rewrite of a valid historical ref is outside the contract. A clean rollback of
the ref is detected only while newer evidence survives (e.g. an open handle's validated head).

### Implemented (nodes `native-materialization`, `owner-client-outcomes`, `documents-bindings`)

- **Native materialization.** One native transaction per committed envelope (graph, hidden
  reducer state, derived events, clocks, request index, applied marker); idempotent on an
  already-applied head, refusal on a gap; isolated `rebuild_native` from the journal with the
  replaced native bytes preserved (finite retention).
- **Outcomes.** `Rejected`, `AuthorityOutcomeUnknown`, `CommittedPending`, `CommittedApplied`
  travel through the owner wire, the CLI envelope (`error.details.command_status` /
  `error.details.command`, exit codes 4/6/7; `not_current` exit 5 with both heads), Node
  (`lastError()` / `lastCommand()`) and Python (`PimError.details`, `Pim.last_command()`). A
  committed command's success envelope carries its durable receipt as `command`. Read-only
  work through the owner under an auto-generated token publishes nothing; keyed requests,
  including zero-event ones, always publish a receipt-only envelope.
- **Default selection.** New `ladybug:PATH` stores (`pim init`, implicit creation,
  `pim owner init`) and new frozen EDN stores are journal-authority stores;
  `ladybug-memory:` is the volatile journal-authority equivalent (in-memory command journal,
  no durable-disk promise). `pim owner init --legacy-native` still creates a legacy
  native-authoritative store for compatibility tests. Existing legacy stores are opened in
  their own format and never converted. Explicit `git:` stays the namespace transport journal
  and never resolves to the private command journal; `sqlite:` stays refused unchanged.
- **Distinct document contracts.** *Event export/import* and frozen EDN documents carry
  original events only: an import is one atomic `Import` envelope, never re-stamped, and does
  not carry request-deduplication history. *Full authority backup*
  (`pim owner backup --out FILE`, under the exclusive maintenance lock) captures the complete
  validated command chain to one head; *restore* (`pim owner restore-backup`) re-creates the
  journal from the backed-up genesis and republishes every command through the durable
  protocol, refusing unless each republished root reproduces its recorded id. Both are
  no-clobber and publish only a complete staged store. A restored store shares its source's
  identity and is refused as a duplicate while the source exists (explicit `reconcile` after
  loss of the original).

### Selected, not yet implemented / not yet evidenced

The inherited performance budget measurement, the fault campaigns, and Linux x86_64
installed-client evidence for the journal-authority surfaces.
