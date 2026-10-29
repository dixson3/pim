---
type: Evidence
okf_spec: OKF-PLAN
description: 'Round-2 validation after the round-1 REQUEST CHANGES (H1–H6): harness-only corrections, adversarial counterexamples refused, two fresh full runs. Round-1 evidence is preserved unchanged one level up.'
---
# Plan-012 execution validation — round 2

This round answers `../planner-review/completion-review.md` (H1–H6). The round-1 evidence (`../validation.md`,
`../bootstrap-report*.json`, `../receipts/`) is **preserved unchanged** as the historical record of the first
submission, and this page supersedes it for the current commit.

Scope is unchanged. This is not capability certification. #27 and #36 are partial only; #14–#22 are not repaired;
the prerequisites of #40 are not waived. The **pour-fidelity gate (G1) remains a separate blocker owned by the master**:
no gate types or dependencies were changed.

## Identity

| Item | Round 1 | Round 2 |
| :-- | :-- | :-- |
| Execution commit | `00187a966318cfef8741cb3b06eacbd654257e34` | `6066e4dd6431fa6bc2f0b2b022daf9f314491ed7` |
| Commit tree | `3d32045b…` | `d98da9310bb486cdddf71b438166125baea67479` |
| `crates/pim-regression` tree | `0d39ee8d…` | `61050f7bd0b7a440cc5e7d9e0fa36e113024cfdf` |
| `tests/regression` tree | `f5b20b98…` | `754ef6ae9581a15c20d967707ac74dd5e3bc8089` |
| `scripts/check-h0.sh` blob | `f9150ef0…` | `c7a578640576083a8adbe7a4f98bda45832563f5` |
| Corpus digest | `b376215c…0626` | `5f27b579697b0fe8759c9b7d17efc249d0687a14979bc91c0f1df6d936d529d1` |
| `manifest.json` SHA-256 | `1b3babc9…c07c` | `2da31fd974002a3bdba7ab9a997b37287832f920e8c873c8daf3dba2d2d2f949` |

The round-2 commits on the execute branch are `ac3a059` (the H1–H6 corrections) and `6066e4d` (coverage
regenerated). Relative to the base, the protected paths are still unchanged: every production crate, `apps/`,
`docs/adr`, `docs/overview` and `docs/plans`.

**Corpus change, mapped exactly** (`oracle-mapping.json`). No cell, fixture or captured stream changed, and no
assertion was removed. Only **CLI-surface** assertions changed:

| Family | Added | Strengthened |
| :-- | :-- | :-- |
| I1 | `cli-envelopes`, `cli-identity`, `cli-effective-spec` | `cli-load`, `cli-retained`, `cli-invalid-refused` |
| G1 | `cli-envelopes`, `cli-identity`, `cli-effective-spec` | `cli-load`, `cli-lineage` |
| P1 | `cli-envelopes`, `cli-identity`, `cli-effective-spec` | `cli-load`, `cli-evidence` |

Every library, defect and guard oracle is byte-unchanged, and no expected accepted behavior was rebased. One
additional check was scoped down: the round-1 draft required `data.app` on the `ref add` envelope, which the real
CLI does not emit for that generic verb. The success envelope and the `added`/`node` payload are now required for
it; F-6 records the shape difference as an observation, not a defect.

## Corrections

| Review | Fix (harness only) | Proof |
| :-- | :-- | :-- |
| **H1** forged certification | `result::validate_record` / `validate_report` check every record against the canonical manifest identity and the CURRENT oracle. The applicable assertion set is derived from them, so an empty, omitted, duplicate or invented set fails. Every oracle verdict is re-judged from the digest-bound observation. Derived checks are recomputed by the shared `derived.rs`; stage equivalence is checked against the LIVE record. Status, owners, identity mode, label map and the effective AppSpec digests (compared against the shipped specs) are all recomputed. Controls, totals and the bootstrap verdict are recomputed rather than trusted. Admission now enforces canonical cell ids and requires a live cell for every stage-equivalence cell. | On the real round-2 report: `adversarial` (`receipts/run-*/adversarial-current-format-safety.log`). The original certifies to its true **exit 1**; **all 14 forgeries** are refused with **exit 2**, including the reviewers' exact three (empty assertions relabelled to pass; verdicts forged with the observation removed; invented ids). `report_contract`: a complete real report on a corpus subset is the genuine real-path positive control (**exit 0**), and the same forgeries are refused there. |
| **H2** ambient Git escape | `isolation.rs`: every entry point refuses any `GIT_*` variable outside a hermetic allowlist, before any scratch exists. The harness's own git children start from a cleared environment. The binary sets hermetic system/global config for the backend git processes it spawns, and `check-h0.sh` scrubs `GIT_*`. | `manifest_contract`: 10 overrides (object dir, `GIT_DIR`, alternates, common dir, index, config parameters/count/global, trace, packet trace) each exit 2, name the variable, write no report, and leave the external sentinel empty. The reviewer's exact probe (`GIT_OBJECT_DIRECTORY` set on the binary) is refused with 0 external files. Run 1 of `check-h0.sh all` was launched with `GIT_OBJECT_DIRECTORY` pointing at an external sentinel: it **passed, and the sentinel stayed at 0 files**. |
| **H3** malformed stream admitted | The loader decodes the WHOLE captured stream strictly (lossless, ids rehashed, unique stamps), and validates labels exactly against the stream's families and its actually-created ids, before `Scratch::new`. Replay consumes only admitted iotas, so no partial survivor can reach it. | `manifest_contract`: 7 correctly re-pinned malformed variants, including the reviewer's unknown top-level field. Each is refused with the specific error kind, and the scratch parent stays empty. |
| **H4** CLI envelopes ignored | Every CLI invocation records its exit, `ok`, `schema_version`, data keys, `data.app` and error code. The oracles assert success envelopes for every load and reopen query, and the refusal envelope for the invalid write. | Control `NC-cli-envelope-corrupted` (the reviewer's exit 2 / `ok` false / schema 999 mutation) and `NC-cli-refusal-not-refused` are both detected (`surface_smoke`). |
| **H5** CLI identity discarded | The exact node, edge and ref ids returned by the load processes are kept as `label_map`. Fresh reopen processes must return the same ids, and the effective binding (`app list`) plus `app_hash` must equal the shipped spec digest. Records carry `label_map` and `appspec_digests`, and validation rechecks both. | Controls `NC-cli-wrong-object` and `NC-cli-spec-digest` are detected. `surface_smoke` validates all 6 CLI records with `validate_record`. |
| **H6** record-set controls | Detection now requires the specific diagnostic the mutation introduces ("missing result for required cell X" / "2 results for cell X"), on a usable evaluated subject, and absent from the baseline. | `report_contract`: on records where every cell is an unrelated setup failure, neither control counts as detected. |

The post-reopen binding check, the invalid-write rejection and the zero-mutation checks are retained unchanged.

## Results (two fresh full runs, both on `6066e4d`)

`bash scripts/check-h0.sh all` **PASS twice**, each from a fresh `CARGO_TARGET_DIR` and fresh scratch stores. In each
run the bootstrap exited **0**: 103 cells, **92/92** mandatory evaluated, 0 mismatches, **15/15** runtime negative
controls detected, and 367 assertions recorded. Certifying `current-format-safety` exits **1** (D17/D21/D22 are
measured defects). `adversarial` **PASS**.

| Semantic status | Cells | Execution outcome | Cells |
| :-- | --: | :-- | --: |
| shipped-pass | 87 | evaluated | 92 |
| measured-defect | 3 | setup-error | 0 |
| accepted-unimplemented | 3 | not-run | 11 |
| unsupported | 2 | | |
| not-run | 8 | | |

**Repeatability** (`repeatability.json`). Verdicts and statuses are identical for **103/103** cells, label maps
for 103/103, and totals and controls are equal. Observation digests match for 99/103 cells. The same 4
wall-clock-explained differences remain: the D17 file bytes, the D22 commit ids and the two RF receipt timings.

| SC | Command | Round-2 result |
| :-- | :-- | :-- |
| SC2 | `cargo test --locked -p pim-regression --test manifest_contract` | 12 passed, exit 0 |
| SC3 | `cargo test --locked -p pim-regression --test backend_matrix` | 3 passed, exit 0 |
| SC4 | `cargo test --locked -p pim-regression --test report_contract` | 8 passed, exit 0 |
| SC5 | `bash scripts/check-h0.sh surfaces` (also runs within `all`) | PASS; `surface_smoke` 4/4 |
| SC6 | `bash scripts/check-h0.sh all` | PASS ×2 |
| SC7 | preservation, repeatability, coverage, overview | `frozen-preservation.json`: 363/363 preserved on both checkouts, protected diff empty. `docs/regression/coverage.md` regenerated (the only change: 15 controls). Overview: the round-1 no-change rationale still holds, since production is unchanged. |

The retained-suite floor in round 2 (run-1 receipts): backends 13 passed, CLI 10, facade 11, core/app/formula
192, harness 23, `surface_smoke` 4. All exited 0, and every selector met its required count of targets that
actually ran tests.

## Limitation stated honestly (H2 residual)

Ambient `GIT_*` overrides are refused everywhere. Hermetic system/global Git config for the backend's own git
subprocesses is guaranteed in two places: the binary, which sets it before any thread exists, and
`check-h0.sh`. Under plain `cargo test`, the library cannot change its own process environment soundly, so
inherited backend git processes may read the operator's `~/.gitconfig`. Each sync cell records
`hermetic_git_config`. Production `pim-git` was not changed (follow-up F-4).

## Follow-ups (unchanged, plus F-6)

F-1 to F-5 are as recorded in `../validation.md`. F-6: the `ref add` CLI envelope omits the `app`/`store` keys
that the other verbs emit (measured; envelope-consistency triage). The proposed next lane is unchanged: safe
opening and decoding (#17/#18/#21), under its own plan.
