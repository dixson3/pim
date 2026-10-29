---
type: Evidence
okf_spec: OKF-PLAN
description: 'H0 execution validation: command receipts, code/corpus identity, two-run repeatability, deviations, tracker disposition and follow-ups. Bootstrap is not certification.'
---
# Plan-012 execution validation

**Scope of this evidence.** This page records that the bounded H0 harness was built and run, and what it
measured. It does **not** certify any capability, does not close #27 or #36, does not repair #14–#22, and does not
waive #40's prerequisites. Landing, merge-back, push and upstream reconciliation belong to the planner and master.

## Identity

| Item | Value |
| :-- | :-- |
| Approved base | `5145a63ea3999f41e9c441c55b6227aa1d24d8ec` |
| Execution branch / final commit | `plan-012-james-dixson-d1af33-execute` @ `00187a966318cfef8741cb3b06eacbd654257e34` |
| Commit tree | `3d32045baab75c9375c270736e09fbb66e31b9aa` |
| `crates/pim-regression` tree | `0d39ee8df1a42c9521bf66955236031d52e8b92d` |
| `tests/regression` tree | `f5b20b98567a541f8f371b867d2030aa2a961d57` |
| `scripts/check-h0.sh` blob | `f9150ef0dda20eaf349d2f45a594ed1324e6ae11` |
| Corpus digest (manifest plus every pinned file) | `b376215c69afff5efd2a6b6957d06f78071d30757d15001ad09f3c2b92260626` |
| `manifest.json` SHA-256 | `1b3babc9ca7b71b8ccd2dcf8a4fb0d5a583484f51356b5284a3b27d3bdc9c07c` |
| Captured valid stream SHA-256 (28 iotas) | `34d1562e873ddf822f5fd3cc8b77d9d834b9a785852fa387fea3563da89c032d` |
| `source-index.json` SHA-256 | `b1c3449923d682fed8d9a561cff43436d080756395308aa8b4ab32b77665fbfb` |
| `pim` executable under test (run 1) SHA-256 | `8f82653a4da52fdcbecd8a8ef0536fa3da843c8d32f850feed4fd35f62d277e3` |
| Toolchain | rustc 1.99.1, git 2.54.0, Darwin arm64 |
| Policy authority | `references/policy-acceptance.json` (P1–P3 accepted; proposal SHA-256 values recomputed and matched at execute start) |

Changed paths relative to the base: **additions only** under `crates/pim-regression/`, `tests/regression/`,
`docs/regression/` and `scripts/check-h0.sh`, plus harness registration in `Cargo.toml` and `Cargo.lock`. Running
`git diff --stat` over the base, restricted to every production crate, `apps/`, `docs/adr/`, `docs/overview/` and
`docs/plans/`, is empty. **No production semantics changed.**

## Success-criteria command receipts

Every receipt sits under `receipts/` with its exact command line and an `EXIT_CODE=` line.

| SC | Command | Result | Receipt |
| :-- | :-- | :-- | :-- |
| SC1 | manual: receipt and digests checked against the routed answer | verified at execute start (see "Start" below) | `references/policy-acceptance.json` |
| SC2 | `cargo test --locked -p pim-regression --test manifest_contract` | 10 passed, exit 0 | `receipts/success-criteria/manifest_contract.log` |
| SC3 | `cargo test --locked -p pim-regression --test backend_matrix` | 3 passed, exit 0 | `receipts/success-criteria/backend_matrix.log` |
| SC4 | `cargo test --locked -p pim-regression --test report_contract` | 7 passed, exit 0 | `receipts/success-criteria/report_contract.log` |
| SC5 | `bash scripts/check-h0.sh surfaces` | PASS (it also runs inside `all`) | `receipts/run-*/surface_smoke.log`, `cli.log`, `facade.log` |
| SC6 | `bash scripts/check-h0.sh all` | PASS, twice, from fresh build and store roots | `receipts/run-1/`, `receipts/run-2/` |
| SC7 | manual: preservation, repeatability, coverage and overview | see the sections below | `frozen-preservation.json`, `overview-impact.md` |

### Retained-suite floor (exact selectors from `design/corpus-contract.md`), run 1

| Selector | Targets that ran tests | Passed | Exit |
| :-- | --: | --: | --: |
| `cargo test --locked -p pim-sqlite -p pim-git --test journal --test sync` | 3 | 13 | 0 |
| `cargo test --locked -p pim-cli --test convenience_cli --test app_cli` | 2 | 10 | 0 |
| `cargo test --locked -p pim-node --test roundtrip --test verbs_roundtrip --test app_verbs` | 3 | 11 | 0 |
| `cargo test --locked -p pim-core -p pim-app -p pim-formula` | 15 result lines (doc-test lines with 0 tests excluded from the ≥6 non-zero floor) | 192 | 0 |
| harness: `manifest_contract`, `backend_matrix`, `report_contract` | 3 | 20 | 0 |
| `surface_smoke` | 1 | 4 | 0 |

The pim-node selector is **rust-facade** evidence. It is not Node or Python runtime import evidence.

## Bootstrap result (both runs identical in verdicts)

`pim-regression bootstrap` exited **0** in both runs: 103 enumerated cells, **92/92** mandatory cells evaluated,
**0** expectation mismatches, and **11/11** runtime negative controls detected.

| Semantic status | Cells | | Execution outcome | Cells |
| :-- | --: | :-- | :-- | --: |
| shipped-pass | 87 | | evaluated | 92 |
| measured-defect | 3 (D17, D21, D22) | | setup-error | 0 |
| accepted-unimplemented | 3 (A9 target × 2, A8 target record) | | not-run | 11 |
| unsupported | 2 (G2, X2 targets) | | | |
| not-run | 8 (D14–D16, D18–D20; Node/Python runtime) | | | |

The exit codes and the status counts are separate dimensions. A successful bootstrap includes three measured
defects and three accepted-unimplemented cells, and none of them is counted as a pass.

**Fresh defect companions.** These were reproduced on hand-injected scratch copies, with provenance recorded:

| Defect | Observed |
| :-- | :-- |
| D17 / #17 | `SqliteJournal::open` refused `schema_version 999` with `internal_error`, but the file's bytes changed: the header moved from rollback journal to WAL before the refusal. |
| D21 / #21 | A create whose op carries an unknown field replayed without refusal. The decoded iota derives a different id from the stored one, so identity was lost. |
| D22 / #22 | A newer, current-version snapshot with an undecodable payload made `replay` fail with `wal error: unexpected code at offset 1`, while a WAL-only copy replayed all 3 iotas. |

**Certification refuses, as required.** `certify --profile current-format-safety` exited **1** in both runs, and
listed D17, D21 and D22 as measured-defect. No profile in the manifest certifies a capability.

## Repeatability (run 1 compared with run 2)

The two runs used separate fresh `CARGO_TARGET_DIR` roots and separate scratch stores, and the reports are kept
separately (`bootstrap-report.json`, `bootstrap-report.run-2.json`).

- Assertion verdicts, semantic statuses and expectation matches are identical for **103/103** cells.
- Label→id maps are identical for every cell. Logical loads use a fixed replica, and ids exclude wall-clock `at`.
  These are generated ids for this corpus. They are **not** claimed to equal any historical id.
- Observation digests are identical for **99/103** cells. Each of the 4 that differ has an explained wall-clock
  source, and the verdict-relevant fields are equal:
  - D17: the file digests in `pre`/`post` (the SQLite bytes embed the valid writer's `at`);
  - D22: the commit and ref ids (git commit timestamps);
  - RF sqlite and git: the receipt digest (cargo prints timings).
- Both runs carry the same corpus digest and the same code revision.

## Preservation

`frozen-preservation.json`: all **363** frozen plan-007/008/009 files match the baseline hashes on both the
execution worktree and primary `main`. No retained historical fixture path (plan-006 probes, backend test
fixtures, formula fixtures) changed. Real `.beads/` and operator stores were never opened: every store lives in a
marked temporary root created and removed by the harness, and no scratch root was left behind after either run.

## Start and bookkeeping (deviation record)

- **Pour-once.** `resume-scan` showed `epic_state: none` with a fresh fingerprint, so the molecule was poured
  exactly once as epic `pim-mol-vp2`. The bundle and epic are linked through `**Epic:**` and the `plan_dir`
  metadata. `stamp-tracker` stamped #46 (`external_ref`) onto `pim-mol-vp2`.
- **Mapping.** The child epics are `pim-mol-vp2.1`–`.4`. Issues 1.1–4.2 map to `pim-mol-vp2.{1.1,1.2,2.1,2.2,3.1,3.2,4.1,4.2}`.
  The capability gate is `.5`, the reconcile gate `.6` and the reconcile step `.7` (`references/execution-epic-mapping.json`).
- **Non-standard start gate.** bd 1.3.1 poured the `Begin:` wrapper `pim-mol-3pg` as `issue_type=gate`, not as a
  task, and `bd children` omits gates. The installed `resolve-start-gate` therefore returned **INCONCLUSIVE**
  (`wrapper: null`, "no start-gate wrapper task"). Its own remediation reads "resolve the start gate by hand if the
  pour is non-standard". `pim-mol-0u3` and `pim-mol-3pg` were resolved by hand, with the operator-approval and
  fresh-fingerprint reason. The raw verdict is recorded in `plan-retrospective.md`. The planner verified the
  linkage (START_LINKAGE_VERIFIED). No gate type or dependency was changed to silence a check. Later landing and
  pour-fidelity checks are not waived.
- **Consent gate.** `pim-mol-vp2.5` was resolved from verified receipt evidence: the exact answers, the accepted
  set, and both proposal SHA-256 values recomputed. It was never resolved from file existence.
- **Tracker disposition (master).** The master verified the linkage of `pim-mol-vp2` (exact `plan_dir`, #46) and
  closed **only** the standalone intake mirror `pim-w3p`, with a handoff-only reason. `pim-mol-vp2` remains open,
  and GitHub #46 remains OPEN. The receipts are primary-side, in
  `.yf/plan-walk/h0-verified-tracker-handoff.json` and `.yf/plan-walk/h0-tracker-after-mirror-close.json`.
  This is bookkeeping, not execution completion.
- Investigation wisp `pim-wisp-bsm` was burned at pour.

## Harness defects found and fixed during execution

Each of these was found by the harness's own tests or runs, and each is a harness fix only:

1. An unsupported verb was recorded as a semantic `invalid_args` step error. It is now refused at admission, and a
   real adapter failure is a setup error.
2. Step and checkpoint-scoped assertions were evaluated at reopen, where those scopes do not exist. They now
   default to `live`, and reach reopen only when listed explicitly. A test proves that a required reopen cell
   cannot pass with zero assertions.
3. F1's first draft carried a literal journal count (3) taken from a guess. It was replaced with a before/after
   comparison: the measured count was 2, which is exactly why literal implementation counts are avoided.

## Discovered follow-ups (not acted on; routed to the planner)

| # | Observation | Basis | Suggested owner |
| :-- | :-- | :-- | :-- |
| F-1 | `pim-app` `edge_add` builds its envelope's `edge` from `edges_out.rev().find(to, type)`. With parallel same-endpoint edges, that can name a different edge than the one just appended. The harness therefore takes ids from the journal tail. | inferred from source (`crates/pim-app/src/dag.rs` edge Add); not measured | #28 / H1 stable edges |
| F-2 | The issue app's `close` command leaves `props.status` at its previous value ("open" after a reopen) while the lifecycle `status` and `effective_status` are "closed". | measured in the I1 CLI cells | issue app / #39 triage |
| F-3 | `SqliteJournal::open` has no existing-only mode, so "initialize new" and "admit existing" (P1.1) cannot be distinguished. | source inventory | safe-open lane #17/#18 |
| F-4 | `pim-git` sync runs `git` with the ambient system/global config. Only the harness's own git calls are hermetic. | source (`pim-git/src/sync.rs::git_cli`) | #19/#20 lane |
| F-5 | yf-plan `resolve-start-gate` cannot find a gate-typed `Begin:` wrapper poured by bd 1.3.1. | measured at execute start | dixson3/yoshiko-flow (tooling, separate) |

## Proposed next safe lane (not an authorization)

Safe opening and decoding (#17, #18, #21) is the next lane: refuse unsupported or ambiguous SQLite input before any
mutation, add an existing-only open, and refuse or preserve unknown fields. The D17 and D21 companions and the
`current-format-safety` profile are ready to act as its regression and certification gate. That lane needs its own
approved plan.
