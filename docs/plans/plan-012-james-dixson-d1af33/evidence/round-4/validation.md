---
type: Evidence
okf_spec: OKF-PLAN
description: 'Round-4 validation: the bounded H4 per-element payload retry under the operator max-attempts=10 policy (ESC-002). Earlier rounds preserved; tooling blocker remains.'
---
# Plan-012 execution validation — round 4 (bounded H4 retry)

This round answers the planner's round-3 recheck (`../planner-review-round-3/completion-review.md`, hold
`RETRY_LIMIT_ESCALATED`) and runs under the operator's new direction (ESC-002,
`references/h4-retry-limit-10-authorization.json`). Earlier evidence is preserved unchanged: round 1
(`../validation.md`), `../round-2/`, `../round-3/` and every planner review.

The scope is the **H4 per-element/nested payload validation only**. There is no production fix, and no change to
policy, the task graph, gates, dependencies or global tools. The **pour-fidelity tooling blocker remains
master-owned and unwaived.** The target status is H0_REPAIRS_VERIFIED_TOOLING_BLOCKER_REMAINS, not
READY_TO_LAND.

## Retry bookkeeping

- **Effective limit.** `config-resolve`, run from the primary checkout at `6c92caf`, reports `max-attempts`
  value **10**, source `config.json` (`.yf/plan/config.json`). The package default of 3 is untouched.
- **Counts before this round.** `yf_attempts=2` on 2.2, 3.1, 3.2, 4.1 and 4.2.
- **The detected third failure.** The H4 `[{}]` false green was recorded as `yf_attempts=3` with per-key
  `--set-metadata` on 2.2, 4.1 and 4.2, the beads it affects. The `plan_issue`, `upstream` and `disposition`
  siblings were preserved. Those beads and epics 2 and 4 were reopened under N=10. 3.1 and 3.2 are untouched at 2.
  No count was reset or set to the limit.

## Identity

| Item | Value |
| :-- | :-- |
| Execution commit | `b1c6096de6411b254a6da10e35eb512f98bb9120` (one commit on `424d0bb`) |
| Commit tree | `b2851d1ee1a0181ec88f5d42ec801375d32713d6` |
| `crates/pim-regression` tree | `7ea9d09a1691c42610dabfbd179ac32e8a062ad1` |
| `tests/regression` tree | `38727e640bb3f6fa1d469ff87bd853d661773829` |
| `scripts/check-h0.sh` blob | `c7a578640576083a8adbe7a4f98bda45832563f5` (unchanged) |
| Corpus digest | `7a0ec1f80b09af4d5ad5692897f653d3f5cb067e1087fa70df2c862fefad8e43` (round 3: `0b156f78…5828`) |
| `manifest.json` SHA-256 | `0856bb971e84cfe665d25f4ccfa1c0440731b03ecde94b4e942018cf8ff52a31` |

Every protected path is unchanged relative to the base: the production crates, `apps/`, `docs/adr`,
`docs/overview` and `docs/plans`.

## The correction

- **Validation before normalization.** `surface.rs` validates every payload member that has a schema:
  - `node` must be an object with a 64-hex `id` and string `kind`, `status` and `ns`, or a 64-hex id reference
    (the queried node in `edge list`). Where an object is required, the oracle additionally requires
    `data_types.node == "object"`.
  - `ready`, `nodes`, `edges` and `namespaces` must be arrays in which **every** element is an object carrying
    its required fields with the right types. A `count` member, when present, must equal the list length.
- **What is invalid.** All of these make the payload invalid:
  - `[{}]` and `[null]`;
  - a missing, null, numeric or short id;
  - an element that is not an object;
  - a mixed array of valid and invalid elements.

  An invalid payload normalizes to `null`, never to `[]` and never to a partial list. The `filter_map` silent
  discard is gone.
- **Recording.** Envelopes record `payload_valid` and `payload_errors`. `evidence.rs` requires both to cover
  exactly the payload members with schemas, to be consistent with each other, and to never accompany a normalized
  value derived from an invalid payload.
- **Oracles.** Expected-success envelopes now also require `payload_valid.<member> == true`.
  `tests/regression/check-oracle-mapping.py` now also compares against round 2 (`424d0bb`). The change is purely
  additive: no assertion removed and every old leaf preserved. The G1 `props: null`, schema 1, id and spec checks
  are all retained (`oracle-mapping.json`, `every_old_predicate_accounted_for: true`).
- **Three-valued semantics, kept.** Running the proxies surfaced a misclassification, which is now fixed. A CLI
  that returns malformed binding data (`app list` `namespaces=[{}]`) is **observed output**, judged by the
  `cli-effective-spec` oracle, so it is nonconformance (exit 1), not unusable provenance (exit 2). Library
  bindings, which the harness resolves itself, must still equal the shipped specs.

## Proof

| Check | Result |
| :-- | :-- |
| The reviewer's **exact** `[{}]` Node proxy (`counterexamples/h4-array-element-proxies/`), re-pointed at this build | bootstrap **1**. Both I1 CLI cells are measured-defect on `cli-envelopes` and `cli-not-ready`; certify gives **1**; no setup errors. (Round 3 gave bootstrap 0 and shipped-pass.) |
| Further proxy variants: `ready=[null]`; recall `nodes` mixing a valid element and `{}`; an `edge list` element with a null id; `app list` `namespaces=[{}]` | bootstrap **1** and certify **1** for each, with the affected cells listed in `summary.json` |
| `surface_payload_validation_matrix` (26 cases) | only genuinely valid payloads pass, **including a genuine empty list and a populated list** |
| Runtime controls `NC-cli-id-less-elements` and `NC-cli-mixed-array`, plus the 8 earlier CLI controls | all detected, **21/21** runtime controls in each full run |
| Positive control | the genuine empty I1 `ready` (`[]`, an array) remains `shipped-pass` |
| H1 regression: the reviewer's round-2 transforms on this round's report | baseline **1**, all 7 variants **2** (`counterexamples/h1-regression-planner-transforms.jsonl`) |
| H2 regression: the reviewer's armed-`HOME` `backend_matrix` probe | 3/3 pass, **0** outside writes |

## Results (two fresh full runs on `b1c6096`)

`bash scripts/check-h0.sh all` **PASS ×2**. Each run used a fresh build directory and fresh stores. Run 1 ran with
`GIT_OBJECT_DIRECTORY` aimed at an external sentinel and an armed `HOME`; it left **0** objects and **0** hook
writes, and no scratch root remained after either run. In each run:

- bootstrap exited **0**: 103 cells, **92/92** mandatory evaluated, 0 mismatches, **21/21** controls, 367 assertions;
- certify `current-format-safety` gave **1**;
- `adversarial` **PASS**, with all **28** forgeries refused.

| Semantic status | Cells | Execution outcome | Cells |
| :-- | --: | :-- | --: |
| shipped-pass | 87 | evaluated | 92 |
| measured-defect | 3 | setup-error | 0 |
| accepted-unimplemented | 3 | not-run | 11 |
| unsupported | 2 | | |
| not-run | 8 | | |

**Repeatability.** Verdicts and label maps are identical for **103/103** cells, and totals and controls are equal.
Observation digests match for 99/103; the other four are the same explained wall-clock differences as before.

| SC | Command | Round-4 result |
| :-- | :-- | :-- |
| SC2 | `cargo test --locked -p pim-regression --test manifest_contract` | 16 passed, exit 0 |
| SC3 | `cargo test --locked -p pim-regression --test backend_matrix` | 3 passed, exit 0 |
| SC4 | `cargo test --locked -p pim-regression --test report_contract` | 10 passed, exit 0 |
| SC5 | `bash scripts/check-h0.sh surfaces` (also within `all`) | PASS; `surface_smoke` 5/5 |
| SC6 | `bash scripts/check-h0.sh all` | PASS ×2 |
| SC7 | preservation, repeatability, coverage, overview | 363/363 frozen files preserved, protected diff empty; `coverage.md` regenerated (21 controls); overview no-change rationale unchanged |

Retained suites, from the run-1 receipts: backends 13, CLI 10, facade 11, core/app/formula 192, harness 29,
`surface_smoke` 5. All exited 0.

## Status

The bounded H4 retry is complete and ready for the planner's personal recheck. After verification, the expected
status is **H0_REPAIRS_VERIFIED_TOOLING_BLOCKER_REMAINS**.
