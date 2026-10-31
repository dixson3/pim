---
type: Evidence
okf_spec: OKF-PLAN
description: Issue 1.2 (#17/#18) SQLite existing/new admission split and app open modes, including the operator-approved ESC-004 WAL subcase. Red on published code, green after; derived SHM deltas are recorded rather than hidden.
---
# Issue 1.2: production admission split (#17, #18)

## Change (execute branch)

| Commit | Content |
| :-- | :-- |
| `a155f05` | `crates/pim-sqlite/src/{lib.rs,admission.rs}`: exclusive `create_new`, never-creating `open_existing`, and `open` as exclusive create-or-admit. `in_memory` is unchanged |
| `c302fb3` | `crates/pim-app/src/store.rs`: `Existing` → `open_existing` (no exists-check race, no parent directory). `Create` → parent directory, then exclusive create-or-admit. Adds app/CLI/facade tests |
| `66aa5fe`, `c64d9ad` | ESC-004 WAL subcase, the `safe_open` WAL/SHM assertions, and docs |

How admission works (`admission.rs`):

1. A missing path is `NotFound`; nothing is created.
2. A rollback `-journal` is refused as `Unsupported`.
3. A zero-byte file is refused as ambiguous.
4. **No sidecars:** the file is inspected through an `immutable=1`, read-only, non-creating URI connection. Afterwards it must still have no sidecars and the same size, mtime and identity.
5. **`-wal`/`-shm` without `-journal` (ESC-004):** the file is inspected **only** through an ordinary `READ_ONLY` non-creating connection inside one read transaction. That connection sees committed WAL, and immutable is never used here. Afterwards the file identity must be unchanged.
6. Both paths require the minimum `meta`/`iota` structure (affinity, nullability, primary key; harmless extras allowed), exactly one TEXT `schema_version` equal to `"1"`, and every row in **every namespace** passing the shared production decoder (`RawRow::decode`, the same one `replay` uses).
7. Writable handoff: the `-journal` is re-refused, identity is re-checked (plus size/mtime and no sidecars on the stable path), and the version is re-read through the writable handle. Only then are `foreign_keys` and WAL enabled.

Existing admission never runs initialization DDL, stamping or index creation. A failed `create_new` removes only the file it created, and only if that file's identity still matches.

## Operator decisions applied

- **ESC-002:** bounded refusal. `-journal` and unprovable states are refused as `Unsupported`, not as corruption.
- **ESC-004:** the exact answer was "Admit tested WAL subcase (Recommended)". Receipt: `references/esc004-wal-subcase-decision.json`, a byte copy with SHA-256 `ee520d82…941936`. The alternative of making concurrent handles unsupported was rejected. `shapes.rs` is unchanged and passes.

## Results

| Target | Published code (`217a549` / `56675b8`) | At `c64d9ad` |
| :-- | :-- | :-- |
| `pim-sqlite --test safe_open` (SC1) | 8 passed, 19 failed, all semantic | **31/31** (4 sidecar tests replaced and 4 added under ESC-004; see below) |
| `pim-app --test safe_open_app` | 3 passed, 3 failed (zero-byte adopted; bytes changed before refusal) | **6/6** |
| `pim-cli --test safe_open_cli` | 1 passed, 3 failed | **4/4** (bad flag, unknown app verb, failed init writes no `.pim`) |
| `pim-node --test safe_open_facade` | 0 passed, 2 failed (zero-byte adopted) | **2/2** (legacy `Facade` and high-level `Pim`) |
| `pim-sqlite` all, including the unchanged `shapes.rs` | — | 3 + 6 + 31 + 2, all pass |
| `crates/pim-py/tests` | — | **17/17**, including the live-second-handle `test_roundtrip`, with no expectation edits |
| Workspace | — | 382 passed, 14 failed. Only `report_contract` (H0 transition, owned by issue 3.1) and `surface_smoke` (requires the gate script's environment) fail |

The red baseline for the app/CLI/facade tests was measured at `56675b8` (2.1 present, 1.2 absent) in a disposable worktree. The cross-phase unknown-field case there **refused after changing the directory**. This demonstrates the coupling the plan describes: decode refusal alone is not enough without admission.

### WAL subcase: authoritative bytes preserved, derived state recorded

For every refusal, `authoritative_preserved` requires the following after all handles are dropped: identical main DB bytes; any existing WAL byte-identical; no other file (journal) changed. It then classifies and **asserts** the derived deltas per case and prints them:

| Case | SHM | WAL |
| :-- | :-- | :-- |
| Committed WAL v999, no SHM (refused, error names 999, so the WAL was read) | Created | Unchanged |
| Committed WAL v999 + SHM | Modified | Unchanged |
| Backfilled WAL v999 | Modified | Unchanged |
| Committed WAL removes the version row (refused, not restamped) | Created | Unchanged |
| Live writer + unknown typed field in `local` or in `zz-other` (refused `Internal`) | Modified | Unchanged |
| SHM only + v999 in base (refused) | Modified | Created, **empty** (no WAL existed; recorded) |

Positive WAL cases:

- A live writer plus a second handle are both admitted; each sees the other's commits, and the data is intact afterwards.
- Committed WAL-only rows are admitted **and visible**, so this is not a base-only shortcut.
- A leftover SHM-only valid store is admitted.

The hot rollback journal is still refused as `Unsupported`, with whole-directory byte equality.

**Effectiveness controls** (temporary mutants, source byte-restored afterwards):

- M1: immutable used for WAL state. 4 WAL tests fail (`mutant-m1.log`).
- M2: writable inspection. 5 WAL tests fail (`mutant-m2.log`).

The assertions therefore detect both forbidden shortcuts.

## Limits (not claimed)

- No universal cross-process transactional admission. Hostile path replacement or concurrent version/schema mutation between inspection and handoff is not certified.
- No recovery, checkpoint or copy on the refusal path.
- An integer storage class for `schema_version` is not producible under TEXT affinity, so it is covered only through the loose-schema cases.
- Refusals keep existing error categories: `Internal` for unrecognised data, `Unsupported` for sidecar or changed state, `NotFound` for absent stores.
- CLI app-verb pre-resolution on a refused store surfaces `invalid_args: unknown command` rather than the refusal message. It is non-mutating (tested) and is disclosed, not changed.

## Addendum: independent review fix (after issue 1.2 closed)

Implementation review round 1 (`reviews/implementation-review-1.md`, at `4ce6d53`) found a **blocker**. With a symlinked store path, the sidecar checks looked next to the link, while SQLite keeps its sidecars next to the target. Admission then took the immutable path and ignored committed WAL. A later refusal changed the main DB and deleted the WAL, and a hot journal was recovered and admitted. The claims above about preserving bytes on refusal were therefore **false for symlinked paths** until the fix below.

The fix is commit `51b5876` (execute):

- `open_existing` resolves the path once (`canonicalize`) and uses the resolved file for every sidecar check, the inspection connection, the writable connection and the handoff check.
- `create_new` / `open` on an absent path refuse as `Unsupported` when an orphan `-wal`, `-shm` or `-journal` exists. Previously SQLite deleted them when it created the new empty file; that was pre-existing behaviour, reported as MINOR.
- An existing zero-byte file is now `Unsupported` (ambiguous, possibly being created concurrently) rather than `Internal`.
- A virtual table named `iota` is refused explicitly.

Six new `safe_open` tests were added; `safe_open` is now **37/37**. Correction to the commit message: **4 were red before the fix** (three symlink refusals and the orphan sidecars). The other **2 are guards that already passed**: the positive symlinked-store control and the virtual-table refusal, which the affinity check already caught (`assets/validation/review-fix/safe_open-red-before-fix.log`).

Effectiveness mutants on the fixed code (`review-fix/mutant-m*.log`):

| Mutant | Failing tests |
| :-- | :-- |
| M1: immutable used on WAL state | 6 |
| M2: writable inspection | 7 |
| M3: no symlink resolution | 3, exactly the symlink refusals |

Commit `4a10eb9` only runs rustfmt over the new plan-013 test files; the reviewer verified it is byte-identical to rustfmt output. Review round 2 (`reviews/implementation-review-2.md`, at `4a10eb9`) gave **APPROVE_WITH_NITS**, re-running its own counterexamples A, A3, B and C plus new edge-case probes: a dangling symlink, a symlinked parent, a relative path, and a directory given as the store.

Remaining disclosed limits:

- Only unix is verified. On Windows, `canonicalize` returns `\\?\` paths; this is untested.
- A collision with a half-initialised concurrent creator still reports `Internal`.
- A refusal can leave a new empty `-wal` in the SHM-only case; this is recorded.
