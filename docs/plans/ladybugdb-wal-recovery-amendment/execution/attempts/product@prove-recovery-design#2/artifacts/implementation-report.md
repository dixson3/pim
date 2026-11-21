# prove-recovery-design #2: evidence reconciliation report

Outcome: **failed**. No proof was established. The proof bounds were exceeded or could not be verified. This attempt ran no scenario or campaign, did not reset accounting, deleted no fixtures and made no changes to shipping code.

## What this attempt did

1. Read `wal-recovery-amendment.md` in full. Inspected attempt #1's ledger, receipts, partial C01 logs, the runner (`run-bounded.py`), `scenarios.py`, `walscan.py` and `proto/src/main.rs` without running them, along with the parent monitor's `orphan-campaign-stop.json` and `pmset -g log`.
2. Wrote `repo/.repair-evidence/wal-amendment/c01-reconciliation.json` (sha256 `64a686e8…e7a50c`).
3. Wrote `repo/.repair-evidence/wal-amendment/protocol-state-table.md` (sha256 `85eed17b…4d5008`).
4. Wrote `repo/.repair-evidence/wal-amendment/wal-amendment-proof.json` with `status: blocked` (sha256 `843b2ea0…e7a50c`).
5. Added a fail-closed `wal-proof` mode to `repo/scripts/check-query-memory-repair.py` (sha256 `853d44e2…f4ecf4d3`). It reports every failed check, not only the first.
6. Ran the packet check and the existing negative controls (receipts are in this directory).

## C01 reconciliation

- Started 2026-11-20T16:18:43-08:00. The parent monitor stopped it at 02:41:29Z, giving **8566 s wall clock** against a 1800 s cap. It has no ledger entry, produced empty stdout and stderr, and printed no checks. **It has not passed.**
- Cause: the runner and the scenario measure time with `time.monotonic()`, which does not advance while macOS sleeps. The host went into clamshell sleep 9 s after launch, so the runner's clock reached only 326.2 s. Neither the 480 s runner limit nor the 420 s deadline fired. The process tree kept running during maintenance dark wakes and after the 18:40:18 wake (it103 was created at 18:41:29), and it outlived the ACP session.
- Aggregate wall clock is 44.041 s (12 scenarios) + 8566 s = **8610 s**, against a 3600 s cap: **exceeded**. Awake time was roughly 370 s, but the amendment does not define its limits in sleep-excluded time, so this figure is not used to claim compliance.
- RSS: the highest recorded sample is 216848 KiB (S12), and C01's timeline peaks at 173296 KiB. C01's 0.1 s peak was lost and the tail of the run was never sampled, so RSS compliance is **unverified**.
- Runner defect: it has no wall-clock backstop and does not stop when its controlling session goes away.
- Preserved: the partial logs, `ledger.jsonl` unchanged (sha256 `dc1a336e…74c1`), and the scratch fixture `it103`, which sits in a temporary directory that a reboot can clear.

## Static assessment: do the claimed successes preserve complete unwitnessed native history?

**No.** All 12 scenarios exited 0, but two of them pass by asserting the loss that the amendment forbids:

- **S01, copy X**: the base store has 6 complete native commits, and the witness floor is 5 because the process was killed after native commit 6 returned. The test truncates the WAL inside commit 6. The prototype discards the remaining 1300 bytes and publishes a store with 5 commits as `recovered-published`. The check labels this an "unacknowledged interrupted append" and passes it.
- **S03**: 11 truncating cuts inside a complete commit 5, made after a kill following native commit return, all produce `recovered-published` with max_seq 4 and all count as passes.
- `walproof audit` reports `ok` when verify is clean, no acknowledged history was lost and the witness is consistent. A completed native commit that later disappears is classed as `absent` and does not fail the audit. Nothing durable is written between native commit return and witness publication, so no independent fixture records complete unwitnessed commits.
- Identical surviving bytes can come from an uncommitted interrupted append or from storage truncation of a complete unwitnessed commit. The amendment requires refusal in that case. If that rule is applied, every torn tail beyond the floor must be refused, which removes the salvage the witness was meant to provide. Keeping salvage would require a narrower fault model (process death only), which the amendment says cannot be adopted implicitly.

Other gaps:

- The prototype calls `LadybugStore` directly, so the shipping direct API, owner responses and language bindings have not been traced.
- `CommitOutcomeUnknown` is only a simulated prototype injection.
- The durability semantics of lbug's WAL sync have not been established.
- The WAL classifier is ad hoc and was tested only against fixtures the prototype generated itself.
- S05 accepts either refusal or recovery for two of its variants.
- There is no storage-fault or power-loss evidence, and no such claim is made.

Rows that the receipts do establish for the prototype: ack ≤ witness ≤ native ordering at all 8 fault points; witness admission refusals; clean-boundary loss refusal; refusal on damage, unknown or malformed input and on checkpoint/shadow artifacts; legacy refusal with the 3 archived fixtures unchanged; keyed retry, payload collision and unkeyed reconciliation; recovery after publication interruption with the source image retained. See `protocol-state-table.md`.

## Preservation

- The tracked diff sha256 is `5b76a847…99fc2`, identical to the rollback snapshot, at HEAD `1dcdd08d`.
- All 201 untracked files outside `scripts/repair/` are byte-identical to `rollback/untracked.tar`.
- The prior approved `repair-budget.json`, `repair-decision.md` and `measurement-contract.json` are identical to the copies under `prior-approved/`.
- The prototype binary sha256 `f21e8d49…57a` matches every scenario receipt.

## Deliberately not produced

The proposed `repair-decision.md` and `repair-budget.json` were withheld. They would bind an unproven protocol and its hashes. The recovery metric fields measured by S12 are recorded only as observations.

## Checks

| Command | Exit | Result |
|---|---|---|
| `uv run --no-project scripts/check-query-memory-repair.py wal-proof` | 1 | fails on: status blocked (B1–B3); required_cases missing; unledgered interrupted campaign; aggregate 8610 s > 3600 s; proposal artifacts missing. Passed: ledger of 12 entries, scenario receipts intact, prototype hashes current |
| `uv run --no-project scripts/check-query-memory-repair.py negative-controls` | 0 | 20 controls rejected (existing mode is unaffected by the edit) |

The new `wal-proof` mode has no negative-control self-tests of its own. Its rejection paths were exercised only by the real blocked record above.

## Required operator decision (not selected here)

(a) Accept refusal of every torn tail beyond the witness floor and re-plan; (b) explicitly approve a narrower process-death fault model with a fresh proof budget and corrected tooling (wall-clock limits or sleep inhibition, and an audit that fails when a complete commit is removed); or (c) stop for a different design, for example a durable pre-visibility commit record or durable LSNs supplied by the engine.

## docs/overview

No change. No ADR decision, amendment or implementation milestone occurred, and the witness remains proposed and unimplemented.
