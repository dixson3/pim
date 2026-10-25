# ADR 0006: Storage backends — git by default for project-local memory, sqlite by default for central multi-tenant memory

**Status:** accepted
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
