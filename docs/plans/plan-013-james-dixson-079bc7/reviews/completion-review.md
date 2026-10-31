---
type: Review
okf_spec: OKF-PLAN
description: Parent-owned independent completion review APPROVES execute commit 720ac15 for master integration; every gate rerun independently, D22 still refuses whole-format certification, two low notes recorded.
---
# Completion review: plan-013-james-dixson-079bc7

## Verdict: APPROVE (for master-owned direct integration)

Reviewed execute commit `720ac15d198ddb49db21ee8c1ef477b6a48af009` on branch `plan-013-james-dixson-079bc7-execute` (base `60c1e5d`, 31 files, worktree clean, not merged or pushed). This review was performed by the top-level planner (`pim-plan-safeopen`) through a fresh, read-only completion reviewer (`8841a235-fa23-42c`) that re-ran every gate in an owned temporary Cargo target directory. It is independent of the executor's own two implementation reviews (`implementation-review-1.md`, `implementation-review-2.md`). Nothing below is copied from executor claims without re-measurement unless labelled.

Approval scope: the bounded #17/#18/#21 repair as specified by `plan.md` and the hash-pinned `design/repair-contract.md`. It is not whole current-format safety certification, not closure of #19/#20/#22/#47 or the partial #27/#36, and not an integration/publication act — those remain master-owned (issue 3.2, epic 3, reconcile gate/step and root `pim-mol-5u3` are deliberately still open).

## Measurements (reviewer, from the execute checkout)

| Check | Result |
| :-- | :-- |
| Checkout | clean; HEAD matches; `60c1e5d` is the merge base; diff touches only plan surfaces (sqlite/core/git/app/cli/node/py/regression crates, `docs/regression/*`, `scripts/check-h0.sh`, `tests/regression/*`) |
| SC1 `cargo test --locked -p pim-sqlite --test safe_open` | exit 0, 37 passed |
| SC2 `cargo test --locked -p pim-core --test strict_decode` | exit 0, 8 passed |
| SC3 `cargo test --locked -p pim-git --test strict_decode` | exit 0, 7 passed |
| SC4 `cargo test --locked -p pim-regression --test safeopen_contract --test manifest_contract --test backend_matrix --test report_contract` | exit 0, 6+16+3+10 passed |
| app / CLI / facade safe-open tests; `pim-py` strict-model tests | 6 / 4 / 2 / 4 passed |
| `bash scripts/check-h0.sh all` | exit 0; 331 selector tests, 0 failed; bootstrap 103 cells, 93/93 mandatory, 0 mismatches, 0 setup errors; 90 shipped-pass, 1 measured-defect (D22), 3 accepted-unimplemented, 2 unsupported, 7 not-run |
| `certify --profile current-format-safety` | **exit 1**, sole reason `D22.main/git/library/recovery: measured-defect` |
| `certify --profile safe-opening-identity` (standalone rerun on retained report) | exit 0 |
| adversarial, both profiles | exit 0; 36 probes each; one legacy variant correctly labelled no-op on the narrow profile |
| 27 negative controls | all `detected=true`, including the two retargeted to D22 and six new D17/D18/D21 regression controls |
| Frozen integrity | 363/363 plan-006/007/008/009 files and 16/16 H0 delivery receipts unchanged |
| Accepted policy | `docs/regression/current-format-contract.md` receipt/inventory/P1/P2/P3 byte-identical to base; only the gap table rows and a bounded update paragraph changed |
| Independent out-of-repo CLI probes | D18 missing version: refused, bytes identical, rows kept, no restamp. D17 version 999 committed only in WAL: refused naming 999, main+WAL identical, derived SHM created. D21 unknown field in another namespace: refused before writable setup, main+WAL identical. Hot `-journal`: unsupported, all files identical. Existing on absent path: not_found, no directory created. Valid store still opens. |
| Red-on-base (reviewer) | core strict_decode 3/8 and git strict_decode 6/7 fail semantically on `60c1e5d`; final `safe_open.rs` does not compile on base (see N1) |

## Contract conformance (read + probed)

- C1–C3: `open_existing` = inspect → writable → handoff confirm → only then `foreign_keys`/WAL. Initialization DDL and version insert are reachable only from exclusive `create_new(true)` creation or in-memory. Existing mode canonicalizes and creates nothing. `-journal` refused first; WAL/SHM validated through ordinary `READ_ONLY` non-creating connection in one deferred transaction (immutable never used for sidecar states); sidecar-free files use immutable with post-checks for no new sidecars and unchanged size/mtime/dev/ino. Orphan sidecars at an absent path refuse before creation. Round-1 symlink finding is fixed with resolved-path checks and tests.
- C4–C5: `deny_unknown_fields` on `Iota`, `Edge`, `ExternalRef`; `Op` decodes through a closed `OpWire` mirror including unit variants; `Props`, `Set.value`, `RefKind::Custom`, `Create.props`/`Close.reason` defaults retained; golden create identity and patch-target tests pass; hashing code untouched. Shared decoder validates every persisted row across all namespaces before writable setup. The master-authorized generated-artifact delta is exactly the four reviewed lines.
- C6–C7: D17/D21 predicate leaves JSON-identical to base with only `expect`/signature changed; D22 oracle unchanged; live mandatory D18 built by a valid writer then explicit metadata removal; no-op tampers are reported, never counted as detection.
- C8: full gate green on 720ac15; docs/regression gap/coverage/inventory updated; overview no-change rationale recorded with sourced reasons.

## Notes for the record (non-blocking)

| # | Note | Basis | Severity |
| :-- | :-- | :-- | :-- |
| N1 | The final 37-test `safe_open.rs` uses the new `create_new` API, so it cannot compile on base. The red-on-base evidence for SC1 is the retained earlier 27-test receipt (`assets/validation/baseline/safe_open-red.log`, 8 passed / 19 semantic failures at `217a549`). C8 is satisfied by that receipt; this is a documentation nuance, not a defect. | measured | low |
| N2 | `adversarial.rs` skips round-2/repaired probes whose tamper leaves the report unchanged without labelling them, while legacy variants are labelled no-op. Not triggered in these runs (36 probes emitted per profile). A future tightening could surface the skip. | inferred from code | low |
| N3 | Competing creation relies on OS-atomic `create_new(true)` plus a deterministic winner-not-initialised test; no multi-process race stress test exists, consistent with the contract's explicit no-universal-race claim. Unix-only verification; hostile path replacement between inspection and handoff remains out of scope. | measured/declared | info |
| N4 | WAL/SHM admission creates or updates derived SHM, as approved in ESC-004 and documented; it is recorded, not hidden. | measured | info |

Executor disclosures carried forward unchanged: early pour-script abort/resume (no duplicates, fidelity verified), `*.log` receipts initially excluded by a global gitignore and later force-tracked, half-initialised concurrent create reports `Internal`, 15 report-only audit warnings from verbatim implementation-review formatting.

## Handoff to master

Integrate `720ac15d198ddb49db21ee8c1ef477b6a48af009` directly under existing operator authority, rerun the relevant tests and `scripts/check-h0.sh all` on the exact integration commit, publish, then reconcile only #17/#18/#21 through the installed upstream skill. Keep `current-format-safety` expecting refusal while D22 remains. Apply the standing cleanup policy only after verified publication and only to positively owned idle tabs, clean worktrees and branches preserved in published history.
