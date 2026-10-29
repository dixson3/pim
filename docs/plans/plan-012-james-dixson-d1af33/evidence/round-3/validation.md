---
type: Evidence
okf_spec: OKF-PLAN
description: 'Round-3 validation after ROUND2_REQUEST_CHANGES (residual H1/H2/H4 and oracle preservation): harness-only corrections, the reviewer counterexamples rerun, two fresh full runs (one in a hostile environment). Earlier rounds preserved.'
---
# Plan-012 execution validation — round 3

This round answers `../planner-review-round-2/completion-review.md`. Earlier evidence is **preserved unchanged**:
`../validation.md` (round 1), `../round-2/` and both planner reviews. This page supersedes them for the current
commit.

Scope is unchanged. There is no capability certification, no production fix, and no change to the task graph,
gate types or dependencies. The **pour-fidelity tooling blocker remains master-owned and unwaived.**

**Attempt limits** (`max-attempts=3`). The re-queued beads 2.2, 3.1, 3.2, 4.1 and 4.2 carry `yf_attempts=2`, one
for each review that detected a failure (rounds 1 and 2). The round-1 reopen did not increment that counter; the
undercount was corrected rather than reset, and is recorded in `plan-retrospective.md`. A third detected failure
escalates (stop class 4).

## Identity

| Item | Value |
| :-- | :-- |
| Execution commit | `424d0bbd280c4517df3ebf768a700a5635f5cd03` (single round-3 commit, on top of `6066e4d`) |
| Commit tree | `7bae65cbfa87f9ab19c7274cbfb886647a5d5292` |
| `crates/pim-regression` tree | `329595e8a17316766b8ecd943a6b56f492c0592c` |
| `tests/regression` tree | `f845d81301c8dbc08e3fd5778b7e8312fb7738d6` |
| `scripts/check-h0.sh` blob | `c7a578640576083a8adbe7a4f98bda45832563f5` (unchanged since round 2) |
| Corpus digest | `0b156f783aa9495116af24ff87fc51cb559f63aed0c1f07a3cfe6a19a3bb5828` (round 2: `5f27b579…29d1`; round 1: `b376215c…0626`) |
| `manifest.json` SHA-256 | `13f54fdd845e59307894d8383a34d3633edcd51f13c1dedd7ce4a26f70442503` |

Every protected path is unchanged relative to the base: the production crates, `apps/`, `docs/adr`,
`docs/overview` and `docs/plans`.

## Residual corrections and their proof

| Review item | Correction (harness only) | Proof (files under `counterexamples/` and `receipts/`) |
| :-- | :-- | :-- |
| **H1** derived from report fields | New `evidence.rs`. Required evidence is derived from **trusted** data only: the cell, its fixture, the admitted pinned stream and the CLI program. — **Steps:** every fixture step and probe scope must be present and type-correct, and `expectation_met` is **recomputed** from the declared expectation and the observed ok/error/delta. A missing step or a contradiction makes the record unusable. — **Sync:** the schedule comes from the **cell**, and the canonical operation trace is required (`derived.rs`/`sync::checks` take the schedule from the cell). — **Exact stream:** digests and counts must match the pinned stream. — **Label maps:** exactly the declared labels, each a 64-hex id. — **CLI:** invocation sets and payload types must match the program. The producer applies the same rules, so incomplete evidence is a setup error there too. | The reviewer's own `residual-h1-transforms.py`, rerun on this round's real report (`h1-planner-transforms.jsonl`): the baseline gives **1**, and all 7 variants give **2**. `adversarial` on the real report: the original certifies to **1**, and **28 forgeries** (the 14 earlier ones plus 14 re-digested round-2 forgeries) all give **2** (`receipts/run-*/adversarial-current-format-safety.log`). |
| **H1** three-valued exits | `certify`: unusable evidence gives 2. Usable evidence whose recomputed bootstrap measured a mismatch, or whose selected cell is not a pass, gives 1. Otherwise 0. | `report_contract`: the positive control (a complete genuine report) gives **0**. The **complete-negative** control is a real run whose test-only oracle copy is deliberately false; it gives bootstrap 1 and certify **1** (not 2), and malformed variants of it give **2**. A consistent non-semantic edit keeps the genuine **1**. The live H4 proxy report below is also a complete genuine nonconformance, and certifies to **1**. |
| **H2** ambient `~/.gitconfig` | The library entry points now refuse unless system/global Git config is suppressed. Integration tests re-execute themselves as a hermetic child, with a cleared environment, an owned empty `HOME` and hermetic config. Nothing calls `set_var` from a test thread. The binary and script behave as in round 2. | `h2-gitconfig-hooks/`: the reviewer's exact probe (the `backend_matrix` binary, armed `HOME`, Git config variables unset) passes 3/3 with **0** outside writes, where round 2 had 34. `manifest_contract` proves four things: the **live control** fires when unconfined; the unconfined library entry is **refused**; the hermetic library entry and the binary each run real pushes with the sentinel left **empty**. Fresh full run 1 used `GIT_OBJECT_DIRECTORY` aimed at an external sentinel **and** an armed `HOME`: it **passed**, with **0** objects and **0** hook writes (`receipts/run-env.txt`). |
| **H4** payload types normalized away | Before any normalization, the harness records the JSON type of every `data` member and the node identity fields. A non-array payload normalizes to null, never to `[]`. The oracles require exact payload types (object or array) plus the node's string `id`, `kind` and `status`. | `h4-null-payload-proxy/`: the reviewer's exact Node proxy, re-pointed at this build's `pim`, now gives bootstrap **1**. Both I1 CLI cells mismatch on `cli-load`, `cli-envelopes` and `cli-not-ready`, with no setup errors, and certify gives **1**. Controls for a null mutation payload, a null list, a wrong type and a missing payload are all detected. The positive control, a genuinely empty `ready` array, remains `shipped-pass` (`surface_smoke`). |
| **Oracle preservation** | Restored `G1.cli-lineage` `props == null`. The new mechanical checker also found a second dropped predicate, `I1.cli-retained` `show_t1.schema_version == 1`, which is restored too. `tests/regression/check-oracle-mapping.py` exits 0 only when every old leaf predicate is preserved verbatim or explicitly re-expressed with its covering predicates present. | `oracle-mapping.json` (v2). Compared against round 0 and round 1: no assertion removed, no cell, fixture or stream changed, and `every_old_predicate_accounted_for: true`. The 5 re-expressed predicates are listed with their exact covering predicates. |

H3, H5 and H6, which the planner verified in round 2, are unchanged and still covered:
- the malformed-stream, CLI identity and spec tests pass;
- the wrong-object and spec-digest controls are detected;
- the specific-diagnostic record-set controls are detected.

The post-reopen binding check, the invalid-write rejection and the zero-mutation checks are unchanged.

## Results (two fresh full runs on `424d0bb`)

`bash scripts/check-h0.sh all` **PASS ×2**. Each run used a fresh `CARGO_TARGET_DIR` and fresh stores. Run 1 ran in
the hostile environment described above, and no scratch root was left behind after either run. In each run:

- bootstrap exited **0**: 103 cells, **92/92** mandatory cells evaluated, 0 mismatches, **19/19** runtime
  controls detected, 367 assertions;
- certify `current-format-safety` gave **1**;
- `adversarial` **PASS**.

| Semantic status | Cells | Execution outcome | Cells |
| :-- | --: | :-- | --: |
| shipped-pass | 87 | evaluated | 92 |
| measured-defect | 3 | setup-error | 0 |
| accepted-unimplemented | 3 | not-run | 11 |
| unsupported | 2 | | |
| not-run | 8 | | |

**Repeatability.** Verdicts and label maps are identical for **103/103** cells, and totals and controls are equal.
Observation digests match for 99/103; the other four are the same wall-clock-explained differences as before
(the D17 file bytes, the D22 commit ids and the two RF receipt timings).

| SC | Command | Round-3 result |
| :-- | :-- | :-- |
| SC2 | `cargo test --locked -p pim-regression --test manifest_contract` | 16 passed, exit 0 |
| SC3 | `cargo test --locked -p pim-regression --test backend_matrix` | 3 passed, exit 0 (runs hermetically via self re-exec) |
| SC4 | `cargo test --locked -p pim-regression --test report_contract` | 10 passed, exit 0 |
| SC5 | `bash scripts/check-h0.sh surfaces` (also runs within `all`) | PASS; `surface_smoke` 4/4 |
| SC6 | `bash scripts/check-h0.sh all` | PASS ×2 |
| SC7 | preservation, repeatability, coverage, overview | `frozen-preservation.json`: 363/363 preserved on both checkouts, protected diff empty. `coverage.md` regenerated (only the control count changed). Overview: no-change rationale unchanged. |

Retained-suite floor in round 3 (run-1 receipts): backends 13, CLI 10, facade 11, core/app/formula 192,
harness 29, `surface_smoke` 4. All exited 0.

## Status

The harness corrections are complete and the evidence is ready for the planner's personal recheck. Once verified,
the expected status is **H0_REPAIRS_VERIFIED_TOOLING_BLOCKER_REMAINS**, not READY_TO_LAND.
