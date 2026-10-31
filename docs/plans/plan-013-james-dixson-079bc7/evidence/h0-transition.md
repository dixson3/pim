---
type: Evidence
okf_spec: OKF-PLAN
description: Issue 3.1 honest H0 transition for #17/#18/#21. UnexpectedDefectPass was measured first, then only current expectations were reclassified; D18 is live, controls introduce real faults, D22 stays defective and full current-format safety still refuses with exit 1.
---
# Issue 3.1: H0 current transition (C6 and C7)

## Order of operations

| Step | Execute commit | What changed | Measured |
| :-- | :-- | :-- | :-- |
| 1. Observation-only harness change; corpus and expectations untouched | `9c656bc` | `defects.rs`: D21 records `refusal_phase` (`open` or `replay`), `error_message`, and pre/post file digests with `protected_unchanged`. An open-time refusal is now an observed result, not a `SetupError`. A new D18 companion is added. `evidence.rs` gets consistency rules for D18 and the new D21 fields | `check-h0 all` exit 1, **as required**: bootstrap exit 1 with exactly `D17.refuse-without-mutation=UnexpectedDefectPass` and `D21.identity-preserved-or-refused=UnexpectedDefectPass`. Both old expected-defect controls were ineffective ("baseline already UnexpectedDefectPass"). D22 was still a measured defect. 0 setup errors, 2 mismatches. Receipts: `assets/validation/h0-transition/pre-reclass-*` |
| 2. Reclassify current expectations only | `75e78a7` | See below | `check-h0 all` exit 0. Receipts: `post-reclass-*` |

A control run of `gen-corpus.py` before any edit regenerated the corpus byte-identically. The reclassified corpus therefore differs only by the intended edits.

## Corpus change (`tests/regression`, generator first, emitted files re-pinned)

- **D17 `refuse-without-mutation`:** the predicate `refused && target_unchanged` is byte-unchanged. `expect` moved from defect to pass and the signature was dropped.
- **D21 `identity-preserved-or-refused`:** the predicate `refused || identity_preserved` is byte-unchanged. `expect` moved from defect to pass and the signature was dropped. The new **`D21.refused-without-mutation`** asserts `refused && protected_unchanged` (P1.4, P1.5, #21).
- **D18:** the `D18.main/none/library/record` not-run record is replaced by the mandatory live cell **`D18.main/sqlite/library/admission`**. Its oracle `D18.refuse-unversioned-without-stamp` asserts `refused && target_unchanged && version_row_absent_after && rows_preserved` (P1.1, P1.2, #18). The input is a valid writer's store with its version row explicitly removed. Family historical provenance is retained, and its `historical_status` now reads "fresh companion".
- **D22 is unchanged:** the oracle still expects the defect with its signature.
- **Profiles:** `current-format-safety` = D17, D18, D21, D22, so it must still refuse. The new **narrow** `safe-opening-identity` = D17, D18, D21; it is explicitly not whole current-format safety.
- **Unchanged:** the not-run D14, D15, D16, D19 and D20 records (reason text only), and A8/A9, G2/X2 and the runtime cells.
- **`check-oracle-mapping.py`** (`oracle-mapping.json`) exits 0. Every old D17/D21 predicate leaf is preserved verbatim; the only metadata change is `expect`; two assertions were added; none were removed. Only its obsolete concluding note was corrected.

Frozen history is untouched. No plan-006 or plan-012 bundle file changed on the branch. Integrity at `75e78a7`: **363/363** frozen files and **16/16** receipts, 0 mismatches (`integrity-worktree-75e78a7.json`).

## Controls (C7)

- **`NC-unexpected-defect-pass` → D22.** Forging `replay_ok` and `replay_equals_full_wal` gives `UnexpectedDefectPass`.
- **`NC-defect-signature-changed` → D22.** Setting `wal_intact=false` while replay still fails gives `DefectSignatureChanged`.
- **New repaired-property regressions**, each expected to give `UnexpectedFailure`:
  - `NC-d17-refused-after-mutation`, `NC-d17-admitted`
  - `NC-d18-stamped-and-adopted`, `NC-d18-refused-after-mutation`
  - `NC-d21-accepted-identity-loss`, `NC-d21-refused-after-mutation`
- **Hardening:** a tamper that leaves the observation unchanged is now reported as a no-op and never counts as detection. Each control still requires an evaluated, matching baseline.
- Full report: **27/27 controls detected**.

## Repaired-cell adversarial probes (C7)

- **Contradiction probes (expected exit 2).** These are re-digested edits, so only the evidence rules can catch them:
  - D17 post digest changed while `target_unchanged` stays true;
  - D18 version row counted present while claimed absent;
  - D21 refused yet a decoded identity recorded;
  - D21 post digest changed while `protected_unchanged` stays true.
- **Regression probes (expected exit 1).** These are consistent semantic regressions of D17, D18 and D21. Records, controls, totals and bootstrap are honestly recomputed through the production `evaluate`, `finish`, `controls::run`, `totals` and `bootstrap_verdict`.

Results on the full real report (`post-reclass-receipts/adversarial-*.log`):

| Profile | Original | Real forgeries refused (2) | Consistent regressions (1) | No-ops | Failures |
| :-- | :-- | :-- | :-- | :-- | :-- |
| `current-format-safety` | **1** (D22 only) | 32 | 3 | 0 | 0 |
| `safe-opening-identity` | **0** | 31 | 3 | 1 | 0 |

## Post-reclassification gate at `75e78a7` (`post-reclass-check-h0-all.log`)

`bash scripts/check-h0.sh all` exit **0**.

**New selectors.** `backends` now also runs `safe_open` and `strict_decode`. A new `safeopen` selector runs `safe_open_cli` and `safe_open_facade`; it is kept separate so the RF-parsed `facade.log` is unchanged. `harness` adds `safeopen_contract` (6 tests). Every selector has nonzero selection and zero failures.

**Report** (SHA-256 `1343e971…784b5`, corpus digest `0d31dc3b…861b6`):

- 103 cells, 93 mandatory, 93 evaluated, 0 setup errors, 0 expectation mismatches.
- 90 shipped-pass, **1 measured-defect (D22)**, 3 accepted-unimplemented, 2 unsupported, 7 not-run. This is exactly exp-003's forecast.

| Cell | Result |
| :-- | :-- |
| D17 | Shipped-pass: refused, pre/post files equal |
| D18 | Shipped-pass: refused, file unchanged, no version row, rows preserved |
| D21 | Shipped-pass for both assertions: refused at `open`, protected bytes unchanged |
| D22 | Measured defect, `match=true` |

**Certification:** `certify current-format-safety` exit **1**, listing only `D22.main/git/library/recovery: measured-defect`. `certify safe-opening-identity` exit **0**. Adversarial: PASS for both profiles.

The new `crates/pim-regression/tests/safeopen_contract.rs` (6/6) checks, in code:

- old expectations judge the fresh observations as `UnexpectedDefectPass`, and current ones as `ShippedPass`;
- the predicates are pinned;
- D18 is live and mandatory, with history retained;
- profile membership;
- control retargeting and detection;
- on a real D17/D18/D21/D22 report: repaired = 0, safety = 1 (D22 only), all 4 contradictions = 2, all 3 regressions = 1, with no-ops counted apart.

## Not claimed

D14–D16, D19, D20, A8/A9 and the unsupported or not-run surfaces are not relabelled. D22 (#22) remains a real defect. Whole current-format safety is **not** certified. Accepted P1–P3 text is unchanged; current gap and coverage documentation is updated under issue 3.2.
