---
okf_version: 0.2
---

# plan-006-james-dixson-f3ddb6

> Issue #7: investigate memory lifecycle and edge identity; deliver ADRs, compatibility contracts and executable probes without changing shipped behavior

This plan folder is **portable** — a cold reader understands its purpose, environment, reviewer history, and upstream context from the files below alone, without the drafting conversation.

- [plan.md](plan.md) - The plan of record — status, objective, motivation, approach, epics, gates, risks, success criteria. Read first for why this plan exists and how it executes.
- [context.md](context.md) - Project environment snapshot — tool versions, paths, operator, runtime assumptions at authoring time. What environment the plan assumes.
- [log.md](log.md) - Newest-first update history — scoping, review, and intake entries (the OKF-reserved phase log).
- [upstream-triage.md](upstream-triage.md) - Disposition of each candidate upstream issue (include / exclude / partial / supersede / deferred) with the reasoning. The triage record behind plan.md's Upstream Issues table.
- [design/grounding.md](design/grounding.md) - Accepted-ADR provisions (reuse/possible supersession/preserve), verified source anchors at e0d3abc, operator decisions vs hypotheses, and stable LC/EI/CM requirement IDs.
- [design/scenario-matrix.md](design/scenario-matrix.md) - Frozen S-LC/S-EI/S-CM scenario IDs crossing policy axes with state, existence, role and scope; invalid combinations and uncovered gaps.
- [evidence/baseline.md](evidence/baseline.md) - Measured baseline characterization (50 cases, SQLite+Git), setup/lock/fixture steps, negative controls, cleanup proof and follow-ups F1-F3.
- [probes/run.sh](probes/run.sh) - Probe wrapper: one named target from Cargo.toml `[[test]]` entries, fresh mktemp store, out-of-checkout target dir, exit propagation and cleanup.
- [probes/Cargo.toml](probes/Cargo.toml) - Standalone probe package (empty [workspace]) with path deps to the unchanged crates.
- [probes/Cargo.lock](probes/Cargo.lock) - Probe lock seeded from the root lock (strict version subset).
- [probes/.gitignore](probes/.gitignore) - Ignores probe build output.
- [probes/src/lib.rs](probes/src/lib.rs) - Shared probe harness: PIM_PROBE_TMP scratch dirs, case runner and CASES count, negative-control switch.
- [probes/tests/baseline.rs](probes/tests/baseline.rs) - Baseline target: assertion-based characterization of current behaviour on real APIs.
- [evidence/lifecycle.md](evidence/lifecycle.md) - MODEL results: lifecycle alternatives A1/A2/A3 x shared/local over 38 common S-LC scenarios (233 cases, 2236 permutations; Issue 2.2 extension to 272 cases / 2974 permutations adds an A3 later-wins variant and an A2 layered placement; Issue 5.1 follow-up adds a declared issue v1/v2 x guidance v1/v2 spec-configuration sweep, 1070 cases / 11862 permutations), configuration-scoped dispositions, counterexample traces and cost analysis; no recommendation.
- [probes/tests/lifecycle_models.rs](probes/tests/lifecycle_models.rs) - lifecycle_models target: isolated reference models of A1/A2/A3 with declared per-candidate dispositions, permutation convergence checks, oracles and spec calibration.
- [design/lifecycle-adr.md](design/lifecycle-adr.md) - PROPOSED (not accepted) lifecycle ADR: orthogonal reversible participation register on nodes/edges (A2) with narrowing personal layer, P-SAT readiness guard, rejected alternatives, partial-supersession proposals, OD-1..OD-14 and all 45 S-LC dispositions; revised after the Issue 5.1 review (configuration-scoped claims, A2 retained).
- [design/policy-matrix.md](design/policy-matrix.md) - Eight policy axes x domain/participation/existence conditions, roles and scopes: current (measured) vs proposed behaviour with scenario traces, invalid combinations and guards, closed-but-blocked explanation.
- [probes/fixtures/baseline-ops.json](probes/fixtures/baseline-ops.json) - Frozen canonical bytes, sha256 and derived ids for eight canonical ops.
- [evidence/compatibility-baseline.md](evidence/compatibility-baseline.md) - Compatibility baseline (20 baseline-real cases): legacy fixture manifest, equivalence, legacy-reader, unknown-op/field and version refusal timing, partial writes, follow-ups F4-F9.
- [probes/tests/compatibility.rs](probes/tests/compatibility.rs) - Compatibility target: legacy generator, freeze, 20 baseline-real cases, and 13 candidate merge/migration MODEL cases (Issue 4.2).
- [design/compatibility.md](design/compatibility.md) - PROPOSED (not accepted) compatibility and migration contract: read-time non-destructive defaults, legacy mapping (Close never archive), ED-12 R-compat replay rule, version gate and fail-closed proposals, reader x writer matrix, unknown-op/additive-field policy, binding/API/schema surfaces, CD-1..CD-9, T1..T14, all 14 CM and 14 S-CM dispositioned.
- [evidence/compatibility.md](evidence/compatibility.md) - MODEL results for Issue 4.2 (13 model cases beside 20 baseline-real; 53 declarations, 628 permutations): calibration, mapping variants, version gate, reader x writer matrix with measured/model/unmeasured labels, reversible conflicts, negative controls, limitations and follow-up test obligations.
- [evidence/edge-identity.md](evidence/edge-identity.md) - MODEL results: edge-identity strategies I1 fresh / I2 stable instance (immutable, mutable) / I3 relation key x whole-map/per-key payload with the proposed A2 participation register, all 19 S-EI dispositions (88 cases, 31503 permutations), counterexample traces, migration and cost analysis; no recommendation.
- [evidence/independent-review.md](evidence/independent-review.md) - Issue 5.1 independent read-only review (APPROVE-WITH-CONCERNS, R5.1-C1..C10) plus the coordinator's resolution table.
- [probes/tests/edge_models.rs](probes/tests/edge_models.rs) - edge_models target: isolated edge-identity reference models with incremental indexes checked after every fold, declared per-strategy dispositions, permutation convergence, oracles (F1 naive index, arrival order, delete-as-null), legacy-fixture migration cases.
- [design/edge-identity-adr.md](design/edge-identity-adr.md) - PROPOSED (not accepted) edge-identity ADR: assertion-instance edges with stable birth-hash ids (I2), immutable endpoints/type as a proposal, per-top-level-key payload, presence/restore and A2 participation keyed by EdgeId, F1 index repair precondition, lifecycle prerequisites, rejected I3, ED-1..ED-13, all 20 EI requirements traced.
- [design/decision-package.md](design/decision-package.md) - Issue 5.2 operator handoff (PROPOSED, not accepted): recommendations, current vs modelled vs unmeasured behaviour, assumptions and limitations, all 44 decision points (PD/OD/ED/CD), follow-ups F1-F9 with bead ids, and the scoped, not-started #7 implementation remainder (T1-T14).
- [design/traceability.md](design/traceability.md) - Issue 5.2 bidirectional traceability: 69 LC/EI/CM requirements to ADR clauses, scenarios, probe cases, results, decisions and SC; 78 scenarios back to requirements; SC to evidence; accepted-ADR provisions reused vs proposed partial supersession.
- [design/traceability_check.py](design/traceability_check.py) - Stdlib Python script that generates and verifies traceability.md against the design docs and saved probe logs.
- [evidence/validation.md](evidence/validation.md) - Issue 5.2 validation: four probe targets (fresh-temp) with S/V/N tallies, negative and mutation controls, workspace fmt/clippy/test and binding parity in a disposable git-archive copy, production-diff boundary, ADR status, SC1-SC6 summary.
- [probes/fixtures/legacy/manifest.json](probes/fixtures/legacy/manifest.json) - sha256 manifest and freeze command for the legacy fixtures.
- [probes/fixtures/legacy/ops.json](probes/fixtures/legacy/ops.json) - 64 frozen legacy iotas: canonical bytes, sha256, birth ids, journal JSON, labels, handles, batches, Git event ids.
- [probes/fixtures/legacy/projection.json](probes/fixtures/legacy/projection.json) - Frozen projection of the legacy fixture (nodes, effective status, bindings, readiness).
- [probes/fixtures/legacy/legacy.db](probes/fixtures/legacy/legacy.db) - Real legacy SQLite journal (copied to temp before use).
- [probes/fixtures/legacy/legacy-git.tar.gz](probes/fixtures/legacy/legacy-git.tar.gz) - Real legacy bare Git store (WAL chunks + snapshots), extracted to temp before use.
- [diagrams/decision-sequence.d2](diagrams/decision-sequence.d2)
- [diagrams/decision-sequence.png](diagrams/decision-sequence.png)
- [findings/exp-001-lifecycle.md](findings/exp-001-lifecycle.md) - Deferred work already blocks, but tombstones release dependencies and removed edges disappear from traversal.
- [findings/exp-002-compatibility.md](findings/exp-002-compatibility.md) - Creation hashing, replay validation gaps and multiple wire surfaces require independent compatibility probes.
- [references/decision-authority.md](references/decision-authority.md) - Operator authorized design and probes, not migration or a new lifecycle API.
- [references/upstream-7.md](references/upstream-7.md) - Upstream issue #7 - Separate memory participation and persistence lifecycle from app workflow states
- [reviews/pass-1.md](reviews/pass-1.md) - First independent reading pass approves the design-only plan with two non-blocking execution and handoff clarifications.
- [reviews/pass-2.md](reviews/pass-2.md) - Second independent reading pass approves again; one measured cold-build cost concern and two low clarifications, none blocking.
- [evidence/final-handoff-review.md](evidence/final-handoff-review.md) - Issue 5.2 final fresh read-only handoff review: APPROVE-WITH-CONCERNS, SC6 may discharge, eight low findings carried as errata.
- [assets/upstream-drafts/7.md](assets/upstream-drafts/7.md) - Local draft of the #7 partial-delivery mention (posted only at an operator-authorized landing; #7 stays open).
- [evidence/landing.md](evidence/landing.md) - Authorized plain-terminal landing passed merged validation; explicit gate-check fallback retained other close checks and published the design-only package.
