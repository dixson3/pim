---
type: Evidence
okf_spec: OKF-PLAN
description: 'REQUEST CHANGES: independent real run passes, but certification, isolation, admission and CLI evidence have bounded harness gaps; pour fidelity also blocks landing.'
---
# Independent completion review — round 1

## Verdict

**REQUEST CHANGES. No READY_TO_LAND.** Reviewed code `00187a966318cfef8741cb3b06eacbd654257e34`, base `5145a63ea3999f41e9c441c55b6227aa1d24d8ec`. Two read-only reviewers examined complementary oracle/coverage and classifier/isolation concerns. They did not approve a new plan or modify code. Their full returned reports are retained alongside this consolidation.

The planner independently ran `bash scripts/check-h0.sh all` from a fresh build/store root: exit 0, 103 cells, 92/92 mandatory evaluated, 11 controls detected, semantic totals 87 shipped-pass / 3 measured-defect / 3 accepted-unimplemented / 2 unsupported / 8 not-run. Current-format certification refused exit 1 on the original report. These passing normal-path results do not discharge the adversarial counterexamples below.

Preservation independently verified in BOTH primary and execution checkout: all 363 frozen source files match; protected production crates/apps/ADR/overview/plans diff is empty. No real beads DB or operator store was used for any regression probe. Task-tracker reads for fidelity are ordinary planning bookkeeping, not test stores.

## H1 — Report certification can be forged by deleting required assertions (blocking)

Locations: `crates/pim-regression/src/result.rs`, especially classify, certify and rejudge. `classify([])` yields shipped-pass; rejudge iterates only supplied assertions, skips unknown assertion IDs and treats missing observation as no error. It also trusts recorded bootstrap success rather than deriving coverage from the manifest.

**Independently reproduced by planner:** using the freshly compiled committed binary and the planner's complete real 103-cell report, original certification exits 1. Change ONLY the selected D17/D21/D22 cell fields to `assertions=[]`, `semantic_status=shipped-pass`, `expectation_match=true`; keep real defect observations, all code/corpus/spec hashes and the original bootstrap verdict unchanged. Certification then exits **0**.

`certifier-repro.json` preserves exact commands, exits, stdout and hashes. Original report SHA-256: `24de1cee8efb561fdc2825eff2cd69ef3b6c3cfc78dd1fbe3ad2936c9bb8b292`; transformed report SHA-256: `7c259bb2e3026c100ff668b50cc4fdf88ae98423b6301485eeab9cc489755dd4`. Complete original/transformed inputs are retained. Corpus digest: `b376215c69afff5efd2a6b6957d06f78071d30757d15001ad09f3c2b92260626`.

Correction: derive required cell identity and applicable assertion sets from manifest/current oracle; validate required presence, uniqueness and allowed synthetic assertions, metadata, observation and digest; recompute classification and bootstrap prerequisites rather than trusting summaries. Re-evaluate synthesized stage/exact/sync checks from required evidence or fail explicitly if evidence is absent. Reject empty/omitted/duplicate/invented assertion sets, missing observation, changed metadata and stale evidence. Keep valid positive controls, including the explicitly synthetic test-only positive path, so rejecting everything cannot satisfy tests. Actual D17/D21/D22 remain production defects.

## H2 — Ambient Git object-directory writes escape owned stores (blocking)

Locations: harness Git subprocess helpers (`runner.rs`, `defects.rs` including mktree), backend sync invocation boundary, and `scripts/check-h0.sh`.

**Independently reproduced by planner:** bootstrap with `GIT_OBJECT_DIRECTORY` set to an empty reviewer-owned directory outside the harness scratch root created **68 external object files / 6,939 bytes**. The run returned setup errors, but its external writes persisted. Source and system/global config suppression alone do not constrain environment-selected object/repository destinations. All repro targets were disposable `/tmp` reviewer directories, never operator stores.

`isolation-admission-repro.json` records command, env override, outputs and counts. Correction is in the harness boundary, not a production Git storage repair: scrub/reject ambient repository/object/alternate/config-injection variables for every supported harness entrypoint, including inherited subprocesses used by actual backend sync. Add an external sentinel-directory negative test and prove it remains unchanged. Do not rely only on the shell wrapper when the harness binary/library can independently execute these paths.

## H3 — Correctly pinned malformed captured streams reach stores (blocking)

Locations: `loader.rs` stream admission and `replay.rs` partial decode/replay.

**Independently reproduced by planner:** copy the corpus, add unknown top-level field `unknown_review_field` to its first captured iota, update only its SHA pin to match. Instead of whole-input admission refusal, bootstrap creates stores and produces **82 evaluated cells**; replay retains successfully decoded lines after collecting errors. Exact transformation/command/output and stream digest are in `isolation-admission-repro.json`.

Correction: strict lossless validation of every captured-stream line, identity and label/reference envelope during corpus admission, before Scratch/store creation. No partial survivor replay. Add a correctly re-pinned malformed-stream test that asserts no scratch/store creation, distinct from stale-digest refusal.

## H4 — G1/P1 CLI envelope failures can retain passing assertions (blocking)

Locations: `surface.rs` reopening query observations and G1/P1 CLI oracle sections. Independent oracle reviewer mutated every reopened command's exit to 2, ok to false and schema_version to 999 while retaining payloads; all three assertions still matched for each of four G1/P1 CLI cells. This is attributed reviewer measurement; planner independently inspected the code/oracle selection and confirmed the normal report's assertion inventory.

Correction: validate exit, ok, supported envelope schema and required result shape for every expected-success command, and separately validate intentional refusals. Add envelope-corruption negative controls. Preserve existing payload semantics rather than replacing them with envelope-only checks.

## H5 — CLI identity and effective AppSpec evidence is discarded (blocking)

All six CLI records in the planner's own real report have `label_map=null` and empty `appspec_digests`; source `surface.rs` retains only label keys and strips node/edge/ref identities during normalization. Library evidence cannot substitute for this surface.

Correction: retain applicable exact returned IDs, label-to-ID mapping and effective app/spec identity; assert queried/returned object identities across child processes and preserve node/edge/ref provenance. Add a wrong-object/same-payload negative control. No new product capability or binding expansion is needed.

## H6 — Omission/duplication negative controls accept unrelated setup failure (required correction)

Location: `controls.rs` record-set controls. Unlike assertion controls, these accept any exit 2 on a modified report without establishing a usable baseline or specific introduced reason. Reviewer identified this directly in code/tests. Correction: validate the baseline or match the missing/duplicate-cell diagnostic specifically; unrelated setup error must not count as detection. Preserve a meaningful positive baseline.

## G1 — Required pour-fidelity failure (separate tooling gate)

Installed `pour_fidelity.py` exits **1**: plan gates 3, bd gates 4; `gate_count_match=false`. Eight issue IDs, seven dependency edges and four epics match exactly; no dropped/invented edges. The extra gate is the bd-1.3.1 gate-typed Begin wrapper, in addition to its actual human gate. `pour-fidelity.json` preserves the verdict. The earlier supported start remediation does not waive this gate.

Escalated to master for separately authorized tooling compatibility resolution. Do not alter actual gate types/dependencies merely to silence this check. No landing preparation may be presented as validated while this gate is unresolved.

## Correction routing and evidence rules

H1–H6 fit approved strict loader, semantic evidence, negative control, isolation and fail-closed certification obligations. Executor should reopen affected work and containing epics: 2.1/2.2 (admission and strengthened oracle coverage), 3.1/3.2 (environment isolation/classifier/controls), 4.1/4.2 (CLI evidence and final validation). Preserve the prior evidence round. Do not touch production defects, accepted policy, frozen oracles or task graph shape to make checks green.

Strengthening missing assertion/envelope/identity coverage is a correction, not permission to rebase expected accepted behavior. Retain old/new corpus digests and explicit mapping of added checks. Preserve required post-reopen effective-binding and zero-mutation rejection tests. After fixes: targeted counterexamples, genuine positive controls, all mandatory runtime/retained suites, two fresh bootstrap runs and updated code/corpus-bound evidence. Planner then independently rechecks the changed commit and exact counterexamples.

This document does not authorize a new worklist item, new ADR decision, global tool install, implementation push, merge-back or apply. Master owns any tooling resolution and eventual raw-terminal landing.
