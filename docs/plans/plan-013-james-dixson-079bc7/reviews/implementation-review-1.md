---
type: Review
okf_spec: OKF-PLAN
description: Independent read-only implementation review of plan-013 (round 1) at execute 4ce6d53. Verdict CHANGES_REQUIRED, with one blocker for symlinked store paths. The reviewer text is retained verbatim below.
---
# Implementation review, round 1 (execute 4ce6d53)

Reviewer: a fresh `general-purpose` subagent with no outer role, read-only on the repository. It used only owned `/tmp` probes and target directories. The text below is its final message, verbatim.

VERDICT: CHANGES_REQUIRED

One blocker: a symlinked store path gets around the sidecar checks, so the immutable inspection can ignore the WAL. A refused open then changes the main DB and deletes the WAL or rollback journal. The rest of the change mostly checks out.

## Findings

### BLOCKER 1 — Symlinked store path: immutable inspection ignores WAL, refusal changes the store (C3, ESC-004 "no immutable-ignores-WAL shortcut", C5)

`crates/pim-sqlite/src/admission.rs:41-54` (`sidecar`/`exists`/`has_wal_state`/`refuse_rollback_journal`) looks for `-wal`/`-shm`/`-journal` next to the path as given. SQLite's unix VFS follows file symlinks and keeps its sidecars next to the target. With `link.db -> real.db`, `inspect` sees no sidecars and takes the immutable path (`admission.rs:234-252`), which ignores committed WAL. The handle is then handed to a writable connection. If refusal comes after that, dropping the connection checkpoints the WAL and deletes it.

I reproduced this with an owned probe (`/tmp/p013-review.DXDs/probe`, path deps on the worktree, `CARGO_TARGET_DIR=/tmp/p013-review-target`):

```
A  symlink + committed WAL row with unknown field:
   fold refused AFTER writable handle: Internal("deserialize op: unknown field `x_future`...")
   delta=["real.db: modified 24576->24576", "real.db-wal: REMOVED 16512"]
A2 same input via the direct path (control):
   open refused: Internal("... not a recognised pim store ... refused without modification")
   delta=["real.db-shm: created 32768"]
A3 symlink + future schema_version committed only in WAL:
   open refused: Unsupported("... changed during admission; refused without modification")
   delta=["real.db: modified", "real.db-wal: REMOVED 16512"]
C  symlink + hot rollback -journal next to the target:
   ADMITTED+folded
   delta=["real.db: modified 323584->24576", "real.db-journal: REMOVED 9736"]
```

What this breaks:
- A refusal changes authoritative main and WAL bytes.
- A hot journal is recovered (a write) and admitted instead of refused as Unsupported.
- Unknown typed rows reach a writable handle before validation.
- The `"refused without modification"` error text is false in these cases.

The direct-path control shows the sidecar-path logic is otherwise right. Symlinked `.pim/pim.db` or central DBs are an ordinary setup, not a hostile race. Because of this, the new P1.5 row in `docs/regression/current-format-contract.md:66` overclaims: "refused existing input keeps its main database and any WAL / rollback journal byte-identical".

Fix, either of:
- Resolve the path once with `std::fs::canonicalize` and use it for the sidecar checks, the immutable URI and the writable open.
- Refuse symlinked paths as Unsupported (`symlink_metadata(path).file_type().is_symlink()`), optionally adding `SQLITE_OPEN_NOFOLLOW`.

Then add `safe_open` tests for cases A, A3 and C.

### MINOR 2 — Creating at an absent path deletes orphan `-wal` / `-journal` sidecars (C1/C3 spirit)

`lib.rs:123-150`: `create_exclusive` only checks that the main path is absent. When SQLite opens the new empty file, it deletes any existing `-wal` or `-journal`. Probe B:

```
B orphan sidecars, absent main: x=Ok("created") y=Ok("created")
  delta=["x.db: created", "x.db-wal: REMOVED 12392", "y.db: created", "y.db-journal: REMOVED 4096"]
```

The old code did the same, so this is not a regression. But C3 says "Preserve existing DB and sidecars", and a WAL left behind by a moved or deleted main file may hold committed data. Cheap fix: in `create_exclusive`, refuse with Unsupported or Conflict if any sidecar exists before the exclusive create.

### MINOR 3 — Losing a concurrent `open` reports corruption-style Internal instead of Conflict/Unsupported (reasoning only, not probed)

When two processes call `open` on a fresh path at once, the loser gets `AlreadyExists`, goes to `open_existing`, and hits either the zero-byte check or a half-initialised schema. Both return `Error::Internal("not a recognised pim store")` (`admission.rs:201-206`). This is safe; nothing is adopted. But it labels a transient collision as an unrecognised store, which C3 asks you not to call corruption. The old code tolerated concurrent cold starts. Map the zero-byte and missing-version cases to Unsupported/Conflict, or document it. Settle it with a probe: two threads calling `SqliteJournal::open` on one absent path, then check the error variant.

### NIT 4 — Virtual tables are refused by accident, not by check

`admission.rs:286-302` only tells `table` from `view`. A virtual table also shows as `type='table'`. Today it fails only because FTS/rtree columns carry no TEXT/INTEGER affinity or primary key. An explicit `sql NOT LIKE 'CREATE VIRTUAL%'` check would make C2's "virtual tables do not substitute" deliberate.

### NIT 5 — Refusal can leave a new empty `-wal` behind

In the SHM-only refusal case (`safe_open.rs:743-751`), a new empty `-wal` stays after refusal. It is recorded, and C3 allows it, but nothing removes it.

## Verified true
- **Tests I re-ran:**
  - `pim-sqlite`: 3 + 6 + `safe_open` 31 + `shapes` 2 pass.
  - `pim-core`: `strict_decode` 8 pass. `pim-git`: `strict_decode` 7, `journal`, `sync` and `shapes` pass.
  - `pim-app`: `safe_open_app` 6 pass.
  - `pim-regression`: `safeopen_contract` 6 pass.
  - These match the counts in `evidence/admission-1.2.md`.
- **`shapes.rs` is unchanged** against 60c1e5d, and passes.
- **Generated delta is exactly 4 lines:** two `additionalProperties:false` lines in `pim-model.schema.json` and two `extra='forbid'` lines in `models.py`, on Edge and ExternalRef only.
- **Strict decode works as claimed** (my probe):
  - JSON: `reopen`/`tombstone` with an extra field are refused.
  - JSON: `edge_add`/`ref_add` with an unknown field are refused.
  - JSON: nested free `props`, a custom ref kind and `close` with `reason:null` are accepted.
  - CBOR (`serde_cbor_2`): `Vec<Iota>` with an extra field on a unit variant is refused; a clean round-trip gives an equal value.
  - `OpWire` matches `Op` for valid input (same `rename_all`, defaults, field names). Serialization still comes from `Op`, so the wire form and hash input are unchanged.
- **Existing admission does not create** (directory or file). `create_new` is exclusive; zero-byte and schema-empty files are refused unchanged. `schema_version` must be exactly one row, stored as TEXT, equal to `"1"`. Every row in every namespace is checked with the shared `RawRow::decode`, the same decoder replay uses.
- **H0 oracles:** the D17/D21 checks are byte-identical; only `expect`/`signature` changed. D18 is a new live cell; D21 refused-without-mutation was added; D22 is unchanged.
- **Evidence and controls:** the evidence validator cross-checks the new fields. Controls retargeted to D22 actually change observations, and no-op tampers are now rejected. `report_contract` coverage was extended, not dropped: `safety` still exits 1 on D22 only, and the narrow profile exits 0.
- **Rewritten WAL tests:** the main DB and an existing WAL must stay byte-identical, SHM changes are classified and recorded, and the hot-journal test still requires Unsupported with the whole directory unchanged.
- **Historical docs:** no frozen plan-006/007/008/009/012 file changed in either checkout. The `current-format-contract.md` edits sit only in the "Desired safety versus known implementation gaps" table plus an added note; the P1–P3 sections are untouched.

## Not verified
- The 363 frozen hashes and 16 H0 receipt hashes. I did not run `integrity.py` or `check-h0.sh`, as instructed.
- The pim-py tests and the CLI/facade test targets.
- Behaviour on Windows, or other non-unix `FileState` paths.

Probe scratch is in `/tmp/p013-review.DXDs` and build output in `/tmp/p013-review-target`. Nothing was written in the repo.