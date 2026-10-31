---
type: Review
okf_spec: OKF-PLAN
description: Independent read-only implementation re-review of plan-013 (round 2) at execute 4a10eb9 after the symlink-blocker fix. Verdict APPROVE_WITH_NITS. The reviewer text is retained verbatim below.
---
# Implementation review, round 2 (execute 4a10eb9)

The same reviewer as round 1 was resumed with its context and probes, read-only on the repository. The text below is its final message, verbatim.

VERDICT: APPROVE_WITH_NITS

The blocker is fixed. All five of my probes now refuse and leave the authoritative bytes untouched, and no tests fail in the crates I re-ran. Two small nits remain; neither blocks delivery.

## 1. My probes against HEAD 4a10eb9
I ran them from `/tmp/p013-review.DXDs/probe` with `CARGO_TARGET_DIR=/tmp/p013-review-target`, using a fresh scratch directory.

| Probe | Before (4ce6d53) | Now |
| :-- | :-- | :-- |
| A: symlink + unknown field in WAL | refused after the writable handle; main changed, WAL deleted | refused at `open` (Internal, decoder); delta `real.db-shm: created` only |
| A2: same, direct path (control) | refused; SHM created | same as before |
| A3: symlink + v999 only in WAL | main changed, WAL deleted | refused, error names `"999"`; delta: SHM created only |
| B: orphan `-wal` / `-journal`, main absent | main created, sidecars deleted | both refused as `Unsupported("... does not exist but SQLite sidecar files do ...")`; delta empty |
| C: symlink + hot rollback `-journal` | admitted; journal rolled back and removed | refused as `Unsupported(rollback journal)`; delta empty |

I added a probe E for edge cases; all behave sensibly:
- **Dangling symlink:** `open` returns NotFound, `create_new` returns Conflict, and the link target is not created.
- **Symlinked parent directory:** create, reopen through the link and reopen through the real path all work.
- **Relative path:** create and reopen work.
- **Directory given as the store:** refused as "not a regular file".
- **Empty file:** refused as Unsupported. The directory holds only the expected files afterwards.

## 2. Code review of the fix
- `open_existing` resolves the path once with `canonicalize` and uses it for every sidecar check, the immutable URI, the read-only connection, the writable connection and the handoff check. If the symlink is retargeted after resolution, the old target is still used consistently and never re-read through the link. Replacing the resolved file itself is the hostile-replacement case already disclosed as uncertified.
- `create_exclusive` works like this:
  1. Any existing entry, including a dangling symlink, goes to admission.
  2. The parent directory is resolved, then orphan sidecars are refused.
  3. Only then is the file created exclusively.
  - If a sidecar appears after that check, it is the same SQLite behaviour as before. That is a narrow window and within the disclosed non-universal boundary.
- Changing the zero-byte error to Unsupported breaks nothing I could find. The CLI test already accepts either category, the app maps NotFound unchanged, and no H0 cell uses a zero-byte store.
- The virtual-table check reads `sqlite_schema.sql` with a `CREATE VIRTUAL` prefix. It is correct.
- Test runs:
  - `pim-sqlite`, `pim-app`, `pim-core`, `pim-git`: everything passes, including `safe_open` 37/37 and the unchanged `shapes`.
  - `pim-cli safe_open_cli` 4/4 and `pim-node safe_open_facade` 2/2.
  - `pim-regression`: `safeopen_contract` 6/6 and `report_contract` 10/10.

## 3. New tests and receipts
- All six tests are meaningful.
  - The symlink tests check the TARGET's main DB and WAL bytes, with SHM recorded separately. The hot-journal test needs Unsupported with the whole directory unchanged.
  - The orphan test covers all three suffixes through both `open` and `create_new`.
- The red-before-fix receipt shows 37 run, 4 failed: the orphan test and the three symlink-refusal tests. Mutants: M1 6 failed, M2 7 failed, M3 3 failed (the three symlink-refusal tests). Each mutant is caught.

## 4. 4a10eb9 is formatting only
For each of the 7 files I ran `rustfmt --edition 2024` on the 51b5876 version. The output is byte-identical to the 4a10eb9 version (`cmp`); `pim-git` needed a stub `common.rs` for rustfmt to resolve the module. No production source is touched.

## Remaining findings
- **NIT a — "red before fix" overclaim.** Commit 51b5876 says "6 new safe_open tests (red before fix)", but the receipt shows 4 red. `symlinked_valid_store_is_admitted_and_writes_reach_the_target` and `virtual_table_named_iota_is_refused` passed before the fix. That is expected: the first is a positive control, and the second was already refused by the affinity check. Correct the evidence wording to "4 red; 2 are guards".
- **NIT b — Windows path form unverified.** On Windows `canonicalize` returns `\\?\` verbatim paths, which then go into the immutable `file:` URI and the `-wal`/`-shm` name checks. I did not test this; the change targets unix only.

## Status of the original findings
1. BLOCKER (symlink: immutable ignores WAL, refusal changes the store): **fixed** (probes A, A3, C and three new tests; M3 shows the new tests catch the bug).
2. MINOR (orphan sidecars deleted on creation): **fixed** (probe B, new test).
3. MINOR (zero-byte collision reported as Internal): **fixed**, now Unsupported. Half-initialised-schema collisions still report Internal; acceptable as disclosed.
4. NIT (virtual tables refused only by accident): **fixed** with an explicit check.
5. NIT (stray empty `-wal` left after refusal in the SHM-only case): **accepted as disclosed**; C3 allows it and it is recorded.

Nothing was written to the repo. Probes, scratch and the build directory are under `/tmp/p013-review.DXDs` and `/tmp/p013-review-target`.