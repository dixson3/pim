---
type: Evidence
okf_spec: OKF-PLAN
description: 'Round-2 REQUEST CHANGES: H3/H5/H6 corrected, but canonical derived evidence, library Git-config isolation and CLI payload shape still have measured gaps.'
---
# Independent completion recheck — round 2

Reviewed code: `6066e4dd6431fa6bc2f0b2b022daf9f314491ed7`; corpus digest `5f27b579697b0fe8759c9b7d17efc249d0687a14979bc91c0f1df6d936d529d1`. **REQUEST CHANGES remains.** No READY_TO_LAND and not yet H0_REPAIRS_VERIFIED_TOOLING_BLOCKER_REMAINS.

## Verified normal path

Planner personally ran `check-h0.sh all` from fresh build/store roots with an ambient GIT_OBJECT_DIRECTORY pointing at an owned external sentinel. Exit 0; sentinel stayed empty. 103 cells / 92 mandatory evaluated / 0 mismatches / 15 controls; all 14 shipped forged-report cases refused exit 2 and the original current-format profile refused exit 1. Full command receipts and the independently produced report are retained here. Genuine positive controls passed in report_contract. This does not discharge the additional counterexamples below.

## H1 — partially corrected; canonical derived evidence still under-validated

The original empty-assertion/missing-observation/invented-ID counterexamples now refuse correctly. However `derived.rs` still derives some required evidence from report fields rather than the manifest/fixture/stream contract:

- `sync::checks` uses `observation.sync.schedule` to decide whether rejection evidence is required. Changing the recorded schedule of a canonical `sync:rejected-push-retry` cell to `a-then-b`, setting rejected_push=false and removing its rejection assertion is accepted as usable.
- Deleting the sync operations trace is accepted.
- `derived::unmet` considers only present scopes and trusts `expectation_met`. Deleting a fixture step scope, or changing its ok/error/journal_delta to failure while retaining expectation_met=true, is accepted.
- Missing or all-zero exact-stream hash fields are accepted even though the stream is pinned.
- Removing the logical label map from both observation and record is accepted because absence compares equal; its required presence/shape is not derived from the fixture.

**Planner independently reproduced every case** against its complete real report using a freshly built binary. Baseline certify exits 1 for genuine D17/D21/D22; each malformed variant also exits **1 with only those same defect reasons**, rather than rejecting unusable evidence with exit 2. This is not a new claim of exit-0 certification: it demonstrates remaining evidence-validation holes. `residual-h1-repro.json` records each exact command, input SHA-256 and output.

Correction: derive required steps, fields, schedule and assertion IDs from canonical fixture/cell/stream data. Preserve three-valued semantics: missing or contradictory provenance/required evidence is unusable (exit 2), whereas a complete internally consistent observation that genuinely violates the oracle is measured nonconformance (exit 1), not automatically a setup error. Add positive, complete-negative and malformed-evidence controls to prove that distinction. Validate schedule identity and operation trace before evaluating its results; reject altered/missing required rejection evidence. Recompute step expectations from declared expectation plus observed ok/error/delta instead of the recorded met flag, requiring every relevant step. Validate exact-stream digests/counts against admitted canonical stream data; require meaningful label-map schemas/keys against the fixture or captured stream. Do not simply add these sample strings to a denylist. Keep valid positive and post-reopen controls.

## H2 — environment-variable bypass corrected; ambient Git config remains an actual escape

Direct binary GIT_OBJECT_DIRECTORY is now refused before report/store creation; shell wrapper scrubbing works. But library/ordinary cargo-test entrypoints allow absent GIT_CONFIG_GLOBAL/GIT_CONFIG_NOSYSTEM, and backend Git subprocesses then consume HOME/.gitconfig.

**Planner independently reproduced:** built the backend_matrix integration binary, created a fresh reviewer-owned HOME with `[core] hooksPath` pointing to a reviewer-owned pre-push hook. The hook writes only to a reviewer-owned sentinel outside harness scratch. Running the exact mandatory backend test with the two config variables absent returns **exit 0**, while the hook makes **34 outside-root writes**. No operator config or store was read or altered. `gitconfig-hook-repro.json` preserves command, hook/config bytes, hashes and output.

This cannot be cleared merely by recording hermetic_git_config=false: the approved owned-root boundary and direct SC3 cargo-test entrypoint remain affected. Correct within the harness/test process boundary, not production pim-git: isolate inherited backend calls in hermetic child processes, or refuse unconfined entrypoints and arrange the advertised tests to execute in hermetic child environments. Do not use unsound multithreaded process-environment mutation. Add this config/hook sentinel probe alongside variable probes.

## H3 — corrected

Whole captured-stream validation now occurs inside Corpus::load before Scratch creation. Planner read the admission path and reran the original correctly re-pinned malformed stream: exit 2, explicit lossless-decode refusal, no report created. manifest_contract independently passed all 12 tests including seven malformed variants and scratch-parent absence. Partial survivor replay is removed.

## H4 — envelope status/schema corrected, payload types still normalized away

New envelope exit/ok/schema checks work, but data_keys records only key presence. It does not establish the required object/array payload types; normalization can erase the violation.

**Planner independently reproduced with actual CLI calls:** a disposable Node proxy forwards every call to the freshly built real pim binary and preserves all exits/envelope metadata. It changes only successful `claim` data.node to null and successful `ready` data.ready to null. Bootstrap still exits **0**, with both I1 CLI cells shipped-pass. The ready null is normalized to an empty list, matching the intended no-ready result. `cli-payload-repro.json` contains proxy source/hash, report hash and observations; complete malformed-payload report is retained.

Correction: validate required payload types and required nested fields before normalization, including expected-success mutation payloads and list results; keep intentional refusals separate. Add null/wrong-type/missing-payload controls, preserving valid empty arrays as valid. Do not equate an absent/null list with an empty list.

## H5 — corrected for real CLI records; retain existing expected fields

Source and independent run confirm all six CLI records now retain node/edge/ref IDs, label mappings and effective app/spec evidence; new wrong-object/spec-digest controls are detected. Existing library post-reopen binding and invalid-write/zero-mutation checks remain unchanged.

One small oracle-preservation correction is still required in the associated mapping: old G1.cli-lineage asserted the supersedes edge's `props: null`; the refactoring to per-field checks drops that predicate. Restore that pre-existing expectation (in addition to IDs), or explicitly propose its removal with evidence rather than calling it unconditionally strengthened. No need to invent new lineage semantics.

## H6 — corrected

Planner read the new controls logic: omitted/duplicate controls require a usable evaluated subject and the exact newly introduced missing/duplicate reason, absent from baseline. The unrelated-setup-error negative test and the full report_contract suite pass. Arbitrary exit 2 alone no longer establishes detection.

## Routing and remaining gate

Reopen only affected approved work/containers as needed for H1/H2/H4 and the small G1 expectation restoration; redo final evidence Issue 4.2 afterward. H3/H5/H6 fixes must not regress. Preserve previous rounds, exact counterexamples and old/new oracle mapping. No production fixes, new ADR or scope, graph edits, global installs or fabricated assertion outcomes.

The operator selected **separate planning of the yf compatibility blocker**. After harness corrections are genuinely verified, report **H0_REPAIRS_VERIFIED_TOOLING_BLOCKER_REMAINS** and hold before landing. Do not start that tooling plan here. Installed pour-fidelity's 3-versus-4 gate count remains blocked and unwaived.

## Reviewer-role limitation

One delegated source reviewer performed no code review due an inherited-role conflict and is not counted as evidence. The other reviewer produced useful H1 probe leads but also sent unwanted direct master pushes; it was stopped. Planner independently reproduced the residual H1 cases and all findings reported above. Both checkouts stayed clean, no new beads appeared, and only owned temporary probes plus Herdr messages/metadata were observed. A separate minimal routing note preserves the symptoms; no unverified harness root cause is asserted. Further review is personal, not delegated under this ambiguous role context.
