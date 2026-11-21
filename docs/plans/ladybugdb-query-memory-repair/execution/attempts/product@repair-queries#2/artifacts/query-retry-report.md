# repair-queries retry report (plan ladybugdb-query-memory-repair, attempt product:repair-queries#2)

**Outcome: failed (blocked).** The intermittent `recovery_contract::repeated_kills_at_arbitrary_points_recover_a_committed_prefix` failure, which made attempt #1 unacceptable, comes from a property of the pinned native engine (lbug v0.22.3), not from a defect in the D1/D2/D3/D7 read paths:

- A commit whose WAL record exceeds one 4 KiB buffer page reaches disk in several `pwrite`s.
- A SIGKILL between them leaves a torn, **unacknowledged** tail.
- pim opens with `throw_on_wal_replay_failure(true)` and `enable_checksums(true)`, so strict replay refuses that tail with `Checksum verification failed, the WAL file is corrupted.`

Both builds write byte-identical WAL. The repaired build hits the window more often because its commit loop spends a larger share of its time in commit (7.2 ms/command against 20.7 ms; see 3.1). Returning the test to its pre-change failure rate without slowing reads requires either a native-engine change or a recovery/admission design change for torn unacknowledged tails. Neither is in the approved D1/D2/D3/D7 scope; the D9 recovery design was already accepted in repair-recovery. As the retry decision instructs, I report this as blocked rather than widen scope.

Approved inputs are unchanged: budget `8585d33e…`, design `5e915f2a…`. This attempt made **no change to the repo**: attempt #1's post-change hashes all verify (receipt 00), and `git status` still lists 224 entries. Nothing was committed, no gate was resolved, and no live store was touched.

## 1. Required checks on the current bytes

| receipt | command | result |
|---|---|---|
| 01 | `cargo test --locked -p pim-ladybug --test query_read_contract` | exit 0, 8 passed |
| 02 | `cargo test --locked -p pim-owner --test query_snapshot_contract` | exit 0, 4 passed |
| 03 | `cargo test --locked -p pim-app --test query_app_contract` | exit 0, 2 passed |

These pass, but the node is not successful. The preserved recovery regression stands.

## 2. Method

All experiments ran in disposable copies under this session's scratchpad, never in the repo:

- `base`: pre-change sources. All 10 hashes match attempt #1's `pre-change-sha256.txt`, and `recovery_contract.rs` is identical to the repo's.
- `rep`: the repo's current sources (`diff -rq` against the repo differs only in `node_modules`).

Each copy had its own `CARGO_TARGET_DIR`. An earlier shared-target build had produced the same executable for both copies. I discarded it and rebuilt, and the per-copy binaries have different hashes.

Edits in the copies (`experiments/disposable-*-copy-edits.diff`):

- **Both copies:** `recovery_contract.rs` keeps a copy of any refused store (`PIM_KEEP`). Assertions are unchanged.
- **rep only:**
  - `store.rs` reads `throw_on_wal_replay_failure` from the env var `PIM_DIAG_NONSTRICT`. Unset means strict, as shipped.
  - A `zz_diag_nonstrict` test opens copies of kept stores.
- **Both copies:** probe file `zz_torn_probe.rs`.

Load experiments used `hw.ncpu` = 10 `yes` busy loops that I started and stopped myself. No unrelated process was signalled. pid 97972 was left running.

## 3. Findings

### 3.1 Isolated kill loop (`torn_tail_probe`)

Each probe ran for 90–100 s, killing at random delays of 20–220 ms.

| build | load | kills | refused | mean command time |
|---|---|---|---|---|
| base | idle | 361 | 0 | 20.7 ms |
| rep | idle | 343 | 0 | 7.2 ms |
| rep | 10 busy loops | 327 | **1** | 11.6 ms |
| base | 10 busy loops | 343 | 0 | 48.9 ms |

In the rep refusal, the WAL at kill time was the last acknowledged WAL length plus exactly **4096** bytes: one full buffer page of the in-flight commit.

### 3.2 Real test, full suite, serial runs

`runrc.sh`, 100 s per experiment:

| build | condition | runs | failed |
|---|---|---|---|
| rep | idle | 19 | 0 |
| rep | idle | 17 | **3**, all `WAL file is corrupted` (rounds 1, 3 and 3; delays 400, 900 and 900 ms) |
| base | idle | 9 | 0 |
| base | 10 busy loops | 6 | 0 |

Base runs take about twice as long, so in the same time it gets fewer kills.

### 3.3 Refused stores contain the whole acknowledged prefix (`diag.log`)

I opened copies of the three refused stores. Strict mode refuses each one. Non-strict mode, run only on the copies, recovers:

| store | acknowledged | recovered `loop-N` | max | contiguous | `verify` | WAL bytes discarded |
|---|---|---|---|---|---|---|
| r3 | 126 | 127 | 126 | yes | consistent | 8192 |
| r1 | 38 | 39 | 38 | yes | consistent | 4096 |
| r3 | 149 | 150 | 149 | yes | consistent | 4096 |

`max == acked` in each case, and the discarded bytes are whole 4 KiB pages: the unacknowledged commit's flushed buffer pages. Every acknowledged commit is present. The failure is a refusal (lost availability), not lost acknowledged data. Kept WAL files are in `experiments/refused-stores/`, with SHA-256 of each `graph.lbug`.

### 3.4 Deterministic reproduction, identical in both builds (`synth-*.log`)

The test commits 5 commands, then a 12-node command whose WAL record is 30 333 bytes. It copies the synced store while the store is still open (the on-disk state at a kill point) and opens three copies strictly:

| copy | base | rep |
|---|---|---|
| intact (`L_k1` = 60792) | Ok, 6 commits | Ok, 6 commits |
| WAL truncated to the commit boundary (`L_k` = 30459) | Ok, 5 commits | Ok, 5 commits |
| torn: WAL truncated to `L_k` + 4096 | **refused**, checksum error | **refused**, checksum error |

WAL lengths are byte-identical between the builds. The refusal does not depend on the read path. The native code confirms the mechanism:

- `BufferedFileWriter` pwrites every full `LBUG_PAGE_SIZE` (4096) buffer.
- `WAL::logCommittedWAL` flushes the local WAL through it and then calls `waitForDurabilityNoLock`.
- `ChecksumReader` turns a short read inside an object into the checksum-mismatch exception.
- `WALReplayer` rethrows when `throwOnWalReplayFailure` is set.

### 3.5 Why the repaired build fails more often

Hypothesis, consistent with the data but not proven: each loop iteration is staging reads plus one commit. The commit's WAL write is unchanged. D1–D3 cut the read time (20.7 → 7.2 ms/command), so a larger fraction of wall time sits inside the multi-page write window. Under CPU contention (the full suite runs 15 tests in parallel) the child can be descheduled between page writes, which widens the window. That would explain the observed pattern:

- the filtered single test: 0/10 (attempt #1);
- the isolated probe at idle: 0/343;
- the full suite: about 13%;
- the probe under load: 1/327.

I could not show a base refusal by random kills in the budget: 0/704 probe kills and 0/45 suite runs counting attempt #1's 30. A precise kill at the moment of tearing could not be scheduled from user space: `torn_window_probe` caught 0 of about 170 attempts per build, because the commit finished before the signal landed. 3.4 is the evidence that base has the same property.

## 4. Why this is blocked, not fixed

The retry decision requires restoring the pre-change rate without masking the refusal or weakening the test, and reporting blocked if the cause needs a design change beyond D1/D2/D3/D7. None of the available fixes are in scope:

- **Slowing reads back down**: defeats the node's purpose and the approved budget.
- **Native change** (single atomic append per commit, or tolerating a torn tail after the last COMMIT record in strict mode): a native-engine change, excluded.
- **pim-level recovery of torn unacknowledged tails**: for example, the D9 isolated-copy path with non-strict replay, `verify`, and publish. This discards WAL bytes, and the contract says "never … erase WAL". It also changes D9's accepted design and the ADR 0001 "refused unchanged" rule, so it needs operator/design approval.
- **Changing the test** to accept refusal as a valid outcome, as `damaged_wal_tail_recovers_a_prefix_or_is_refused_unchanged` already does: weakens a preserved contract, so it needs operator approval.

Implication for later nodes: repair-writes D5 cuts staging reads (about 3 reads per mutation), so it will speed up the commit loop the same way and is expected to raise this exposure too, even with the D1–D3 query changes removed.

## 5. docs/overview

No change. This attempt made no repo change. Attempt #1's open item still stands: `docs/overview/source-map.json` pins `crates/pim-core/src/appspec/readiness.rs` at `85ee653f`, and the current file is `a3f7c4ee`. I did not regenerate it, because the node is blocked and whether attempt #1's readiness changes ship depends on the operator's decision. Updating the overview now could describe behaviour that is not accepted. The readiness rules described in `overview.md` are unchanged.

## 6. Experiment budget used (this attempt)

| measure | value |
|---|---|
| experiments | 13 (each ≤ 100 s) |
| aggregate time | about 875 s |
| max measured RSS | 591 MB for a full-suite loop; 139 MB for the probe (2 GiB cap) |
| write/memory experiments | none (pool, checkpoint and command-size parameters were not varied) |

## 7. Limitations

- Base has not been shown to refuse under random kills, only by the deterministic torn-state construction (3.4). The relative rate rests on 0/45 base suite runs against 7/47 repaired (attempt #1's 4/30 plus this attempt's 3/17).
- The native source read is the crate's bundled `lbug-src`, while the build links the pinned prebuilt v0.22.3 release. Behaviour matches the source reading, but I did not compare binaries.
- Process kill is not power loss.
- Full-store copies of the refused stores remain only in this session's scratchpad (temporary). The artifacts keep the WAL, `ACKED`, `pim-store.json` and the `graph.lbug` hashes.
- Not re-run in this attempt: clippy, rustfmt, pim-core, atomic_store or parity. The repo bytes are hash-identical to attempt #1's final bytes, where those passed.
