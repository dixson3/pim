# capture-reproduce report (plan ladybugdb-query-memory-repair, attempt product:capture-reproduce#2)

No shipping behavior was changed. Every receipt is under `.repair-evidence/receipts/` and `.repair-evidence/experiments/`.

## Inherited implementation baseline

- `baseline.json` (sha256 `e74ff206…` before sections were attached) holds the pre-change capture with its own digest. It covers HEAD `1dcdd08d`, branch `impl/ladybugdb-option-b`, and 278 dirty paths (157 modified, 20 deleted, 101 untracked), each with a sha256.
- Snapshot comparison: all 393 entries in `references/implementation-snapshot.json` match byte for byte. Nothing is missing and the HEAD is the same. Another 72 dirty paths fall outside the snapshot: 20 deleted (retired `pim-sqlite`, legacy `apps/*.toml`, CLI files), 20 modified (docs/pim-edn, tests/regression, skills) and 32 untracked (apps/*.app.edn, apps/compat, docs/research, .cargo/config.toml). The snapshot covered only part of the dirty paths. None of the paths it lists has changed.
- Rollback: `rollback/tracked.patch` (1,241,403 B, binary, against HEAD) and `rollback/untracked.tar` (101 files), with `RESTORE.md`. Nothing was committed or staged.
- Bindings: repo and source are distinct worktrees that share one object database.
- Predecessor: 7 accepted stages, `defaults-retirement` blocked, every product attempt decided or interrupted. The capture's conservative `paused=false` comes only from the existence of `.lock` and `.publish.lock`. `predecessor-pause.json` shows both files are 0 bytes and that `lsof` finds no holder, so the predecessor is paused in effect.
- Accepted-stage evidence: `preserved/accepted-stage-evidence.tar.gz` holds 340 files with per-file sha256s. Its tree digests match the baseline with no drift. It also includes the predecessor `state.json` and the successor's `references/retirement` and `references/predecessor`.
- Shipping drift since capture (`receipts/12-shipping-drift.log`): the only inventory path that changed is `crates/pim-regression/Cargo.toml`, where one `[[bin]]` entry was added for the diagnostic harness. That crate is `publish = false` and not shipped. The new files are `crates/pim-regression/src/bin/pim-repair-repro.rs` and `scripts/check-query-memory-repair.py`. HEAD is unchanged and `Cargo.lock` is unchanged.

## Reproduction (bounded)

`scripts/repair/run-bounded.py` enforces 120 s per small experiment, 1800 s for the full run, 90 min in aggregate, a 2 GiB process-tree RSS cap and at most 16 write/memory experiments. It signals only its own process group. Usage: 12 experiments, all write/memory, 1 of them full, 463 s aggregate, peak sampled RSS 228,256 KiB.

Observed:

- **x11, full 10k/20k plan at the default 64 MiB pool:** at edge command 164 PIM returned `commit outcome unknown (request None)`. The native error was "Transaction committed successfully, but the post-commit checkpoint failed … buffer pool is full", after 142 s with the WAL at 16.9 MB. The reopen succeeded with 16,500 iotas, so the faulted batch was durable. This is the checkpoint failure the retirement run reported, reproduced on the default configuration.
- **x07, N=2000 at 36 MiB:** the same post-commit-checkpoint fault occurred at a 500-mutation label command, and the store reopened.
- **x04, N=2000 at 32 MiB:** the pool was exhausted inside the label transaction, before any commit. The reopen was **refused**: "Cannot open database in read-only mode while checkpoint recovery is pending". This shows directly that safe-open admission blocks a valid store that is pending recovery.
- x02, x05 and x06 complete (N=1000/2000 at 64/48/40 MiB). x03 at 16 MiB fails at the second create because the pool is below the engine's working set, so it is not representative.
- x01 was a harness defect: a semantic edge Conflict was treated as a fault. It is recorded in the ledger and counts against the experiment budget.

Not reproduced: the historical run failed in the labels phase after about 1322 s at 3.13 GB max RSS. Re-running it would exceed the 2 GiB RSS cap, and the one permitted full run stopped earlier, at the first checkpoint fault. A hypothesis, not verified: the original `pim-ladybug-bench` retries a failed edge batch one edge at a time on *any* error and ignores per-edge errors, so it may have absorbed commit-unknown faults during the edge phase. `pim-repair-repro` falls back to per-edge retries only on `Conflict`.

## Fixtures

`fixtures/MANIFEST.json` lists the generator sha256, the plan hashes for N=1000, 2000 and 10000 (10000/L500 = `901dc6b5…`, 370 commands, the same constants and seed as the original generator) and the file checksums.

- The command plan is byte-deterministic.
- Command-built content is **not** deterministic: the same plan gave content `4ad0e7b4…` in one build and `05e974eb…` in another, because events carry generated ids and clocks. The deterministic fixtures are therefore the frozen JSONL histories `history-n1000-l500.jsonl` (4,199 events) and `history-n2000-l500.jsonl` (8,399 events).
- An import of a frozen history reproduces its content sha256 exactly.
- **Imported and command-built layouts differ.** The imported `graph.lbug` is 19,038,208 B against 19,906,560 B command-built (N=1000), about 4.4% smaller. Imports have the same size every time but are not byte-identical. Write and checkpoint measurements must use command-built stores.
- No frozen 10k history exists, because no complete 10k build is possible at the default pool. Diagnosis needs either a larger characterisation pool, recorded as such, or the 10k plan.

## Verifier skeleton

`scripts/check-query-memory-repair.py` has these modes:

- `capture` passes: baseline digest, rollback, sections, fixtures and ledger limits.
- `negative-controls` passes: 15 bad inputs are rejected, including missing, NaN/Inf, zero and null metrics, a bad unit, missing metadata, a modified budget hash, a NaN token in JSON, a fixture mismatch, exceeded latency and RSS, a missing measurement, a missing sample count, and more than 100 point-read samples.
- `diagnosis` and `budget` currently exit 1 because `diagnostics.json` and `repair-budget.json` belong to diagnose-design.
- `acceptance` exits 2 because it is not implemented yet.

## docs/overview

No change. This node adds only diagnostic tooling and evidence. Implemented, accepted and proposed behavior are all unchanged, so the overview's description of Option B remains accurate. The working-tree warnings stay in place until repair evidence justifies removing them.

## Not done / limits

- The historical labels-phase/3.13 GB failure was not re-run (RSS cap).
- No 10k frozen history.
- An unrelated `recovery_contract` debug test process (pid 97972, running since Nov 17, 0% CPU) was left alone. It may affect later measurements on this host.
