---
type: Plan
okf_spec: OKF-PLAN
description: Capture actual yoshiko-flow beads consumer requirements and a bounded
  real-bd baseline for the lifecycle investigation, without implementing compatibility.
id: plan-007-james-dixson-fe4b4c
author: james-dixson
created: '2026-10-25'
status: executing
deliverable_class: standard
fingerprint: e7513af54baee920a676089f609e552125bfc82baf36818dc85916bc92583dd2
epic: pim-mol-72i
---
# Plan: Capture yoshiko-flow beads consumer requirements and representative behavior for #29 stage 1

**ID:** plan-007-james-dixson-fe4b4c
**Author:** james-dixson
**Created:** 2026-10-25
**Status:** executing
**Deliverable-class:** standard
**Epic:** pim-mol-72i
**Fingerprint:** e7513af54baee920a676089f609e552125bfc82baf36818dc85916bc92583dd2

## Objective

Deliver the first stage of #29: a version-pinned inventory of actual yoshiko-flow beads consumers, their CLI/JSON/exit/state requirements, representative real-bd observations, explicit uncertainties and a portable handoff that permits #23 to proceed. Beads compatibility is one pim application, not the specification of pim core.

## Motivation

The operator wants to replace beads in yoshiko-flow using a pim-backed emulator, but pim must also support broader graph/memory uses such as ontology, validation and provenance. Requirements capture must precede lifecycle decisions so concrete consumer needs inform them without universalizing issue-workflow assumptions. Completing all of #29 first would be circular: final app mapping and full conformance depend on those lifecycle decisions. There are no active pim stores to migrate; existing real beads stores are not disposable.

Scope and authority are recorded in [scope-answers.md](scope-answers.md), [context.md](context.md), and [references/operator-direction.md](references/operator-direction.md). This plan is not execution approval.

## Upstream Issues

| Issue | Title | Disposition | Notes | Resolved By |
| :-- | :-- | :-- | :-- | :-- |
| #31 | plan-007-james-dixson-fe4b4c execution tracking | tracker | https://github.com/dixson3/pim/issues/31; intake bead pim-acj; stamp this URL on the execution epic after pour. | — |
| #29 | Beads consumer contracts, apps and conformance | partial | Deliver inventory, representative baseline and requirements handoff only; keep OPEN for app definitions and full conformance. | 3.2 |
| #23 | Participation, views-only and optional classes | exclude | Receives this plan's handoff; no lifecycle selection or implementation here. | — |
| #30 | Beads emulator | exclude | No adapter or app implementation; no bd executable replacement. | — |
| #27 | Migration-forward policy | exclude | Test-only pim stores; no active-store inventory or migration project. | — |
| #7 | Lifecycle umbrella | exclude | Context and sequencing only; remains OPEN. | — |

## Investigation Findings

[EXP-001](findings/exp-001-consumer-scope.md) found that inventory must include canonical `_shared/` helpers, Rust `yf/src/` consumers, dynamically supplemented formulas, tests/mocks and installed-copy differences, not just skill-script command strings. Source was clean at `8c97581e85fd48ebdfac45866b03fd213b9a783a`; bd reported 1.3.1. Sampled installed files matched after explicit deployment normalization, not a full equivalence audit. Help and existing scratch scaffolding make isolated captures plausible but do not prove confinement: `--sandbox` only disables auto-push, and the existing smoke bootstrap is not a safe recipe. This evidence motivates Issues 1.1–1.3 and the explicit safety predecessor 2.1. No baseline behavioral experiment was run during planning.

## Approach

### Scope and evidence model

Capture a complete disposition inventory within an explicitly declared source boundary, then deeply observe a bounded representative scenario set. Do not claim an exhaustive behavioral suite. Every consumer entry distinguishes required behavior from incidental observed bd behavior and records whether the evidence is source, measured, inferred or unresolved.

Canonical source is a pinned yoshiko-flow revision. Relevant installed skills are a second, separately hashed operational surface; record divergence rather than silently merging versions. Tests, wrappers, generated/embedded copies, formulas, documentation/protocol instructions, dynamic command assembly and indirect callers must be classified. Explicitly include canonical `_shared/` sources, Rust `yf/src/` and relevant `yf/tests/`, rather than treating retired skill shims as active engines. Historical/obsolete calls and missing routine-skill provenance are recorded separately. Archived material is historical evidence, not automatically current demand. Record every excluded root/copy with rationale and every unresolved dynamic site; do not use a literal `bd` grep as proof of complete coverage.

A contract row carries a stable ID; caller role/path/revision/line or excerpt hash; command family and options; input assumptions; consumed output fields/shapes and exit handling; expected graph/state effects; required/optional/excluded/unresolved classification; evidence IDs; and a tentative boundary (adapter syntax, app policy, general library capability, unresolved). Boundary labels are hypotheses, not accepted architecture. A contract cannot become required solely because bd happens to support it.

### Representative baseline, not compatibility implementation

The scenario registry covers these ten families: node/task/epic create-show-list and JSON; claim/close/reopen/error behavior; typed dependencies and multi-ready frontier; cycles and graph diagnostics; gates and enumeration; formula instantiation; loop growth; wisps/ephemeral lifecycle; local refs/linkage; batch/retry/resume/partial success. For each family, select actual consumer-backed cases including relevant negative paths, or explicitly record no consumer evidence/unsupported/inconclusive with an explanation. No silent omission and no minimum green-test count masquerading as coverage. Branching workflows may be expressed as a sequence of native bd calls rather than running a complete consumer helper.

All probes run in unique disposable stores outside repositories, with isolated HOME/config, explicit store selection and a sanitized environment allowlist. No inherited DB/server/remote routing, global stores, real user formulas, upstream helpers, arbitrary shell gates or network side effects. Use inert gate results/fixtures. Pin binary path, version and digest. Fail closed before mutations if isolation cannot be established. Version help alone does not prove isolation. Capture command argv, exit, stdout/stderr and before/after graph state without credentials. Keep raw synthetic evidence plus documented normalization; never normalize away a consumer-sensitive distinction. Re-run selected fixtures to distinguish deterministic results from generated IDs/times. No unsafe fallback to a real database if the sandbox fails.

### Deliverables and boundaries

All new artifacts stay in this plan bundle: `capture/source-manifest.json`, `capture/source-scope.md`, `capture/call-sites.json`, `capture/consumer-contracts.json`, `capture/scenarios.json`, `capture/requirements.json`, `capture/requirements.md`, `capture/non-beads-scenarios.md`, `capture/handoff.md`, `evidence/baseline/`, `evidence/independent-review.md`, and small `probes/` helpers. Raw snapshots are synthetic; source evidence is minimal pinned excerpts/permalinks with hashes, not a full vendor tree. No external local path is required merely to understand the completed package. Evidence reproducibility separately documents how to obtain the pinned inputs.

Non-beads cases include durable guidance/supersession, claims/evidence/retraction and ontology relationships that need not form a DAG. Their role is to expose overfitting, not to approve a reasoner, ontology standard or a new universal state model.

No production pim/yoshiko-flow changes, finalized apps, emulator, complete differential harness, consumer cutover, real data migration, defect fixes or lifecycle acceptance. Missing capabilities become questions for future plans, not side implementations here. #14–#22 remain known pim defects, not explanations for real-bd measurements. Reconcile #29 as partial and retain its later stages.

![Consumer evidence and non-beads constraints feed a reviewed handoff](diagrams/requirements-handoff.png)

## Epics

### Epic 1: Pin and enumerate the consumer evidence

- Issue 1.1: Freeze source scope and provenance in `capture/source-manifest.json` and `capture/source-scope.md`.
  - Record canonical commit, resolved source roots, clean/dirty handling, installed manifests/hashes, binary identity and explicit included/excluded surfaces. Read committed source or a recorded immutable snapshot; never silently include uncommitted changes. Capture necessary portable excerpts and source acquisition instructions. Distinguish excluded source roots from unresolved candidates inside the boundary; record every boundary change and reason in source-scope.md, and retain difficult current consumers as unresolved in coverage counts rather than silently narrowing scope. Verify external repositories remain unchanged.
- Issue 1.2: Enumerate direct, wrapped and declarative consumers in `capture/call-sites.json`.
  - depends-on: 1.1
  - Include scripts, wrappers, tests, skills/protocol instructions, formulas, aliases/dynamic invocation and embedded/generated duplicates within the scoped roots. Each candidate gets a unique identity and current/historical/duplicate/excluded/unresolved disposition with evidence. Report counts by source stratum and command family, and explicit gaps; do not silently sample the inventory.
- Issue 1.3: Extract consumer contracts into `capture/consumer-contracts.json` and select `capture/scenarios.json`.
  - depends-on: 1.2
  - Deep-read actual consumers/parsers and their tests. Distinguish requirements from implementation quirks, local refs from excluded upstream integration, required JSON/exit behavior from unused fields. Link every contract to source sites; select representative positive/negative workflows for all ten declared families or explain each unsupported/unresolved family. Do not decide final pim APIs/apps.

### Epic 2: Capture a safe, representative real-bd baseline

- Issue 2.1: Build and verify minimal isolated capture tooling in `probes/capture.py` with `probes/test_capture.py` and `evidence/isolation.md`.
  - depends-on: 1.1
  - Use uv-managed Python and only required dependencies. Prove fail-closed routing with negative controls for unsafe DB/path/server inheritance, failed initialization and pre-existing destination; do not target a real DB even for a negative test. Prove fixture writes remain within the disposable sandbox. Side-effect authorization is restricted to inert local fixture operations. In evidence/isolation.md, separate harness-enforced controls, actual bd routing checks, observed filesystem/process/network effects and residual limits. Successful fixture creation or mocked argument rejection alone is not confinement proof. Describe tool/backend limits and halt if safe real-bd execution is unavailable. No reusable emulator or full conformance framework.
- Issue 2.2: Execute selected scenarios and retain raw evidence plus `evidence/baseline/results.json`.
  - depends-on: 1.3, 2.1
  - Record exact pinned inputs, commands, outputs/exits, before/after state, repeat evidence and per-family disposition. Check substantive graph outcomes, not just JSON shapes. Excluded/unavailable cases remain explicit unknowns, never passes. No live consumer helper invocation that can mutate upstream or project stores. Remove only generated sandboxes after retained evidence is complete.

### Epic 3: Synthesize and independently review the #23 handoff

- Issue 3.1: Write `capture/requirements.json`, `capture/requirements.md`, `capture/non-beads-scenarios.md`, `capture/handoff.md` and consistency checks `probes/validate_capture.py` with `probes/test_validate_capture.py`.
  - depends-on: 1.3, 2.2
  - Join source sites, contracts, scenario IDs and evidence without orphan links or fabricated measurements. Validate schema, non-empty sections, hashes of packaged evidence, family dispositions and consistent measured/unknown status. Negative controls must reject missing evidence and invalid links/classifications. Independent semantic judgment remains mandatory. Handoff distinguishes requirements for #23, version-specific quirks, unresolved questions and later #29/#30 work; include non-beads counterexamples and tentative—not ratified—abstraction boundaries.
- Issue 3.2: Obtain fresh independent read-only review, resolve material evidence gaps, and publish partial-delivery handoff.
  - depends-on: 3.1
  - resolves-upstream: #29 (partial)
  - Reviewer reads source scope/contract extraction and challenges source coverage, scenario selection, normalization, sandbox isolation evidence, provenance and overfitting. Reproduce selected retained baseline cases safely when feasible; label unperformed checks. Record findings/resolutions in `evidence/independent-review.md`; no unresolved high findings at delivery. Re-run mechanical checks after fixes. Preserve operator-approved scope; unexpected required capabilities become explicit follow-ups rather than hidden implementation. #29 stays OPEN and no new plan executes automatically.

## Gates

### Start Gate (mandatory)
- Type: human
- Approvers: operator
- gate_type: human
- test_class: consent
- cwd: primary checkout
- Instructions: Approve the reviewed requirements-capture plan; execution begins in a new session, not during drafting.

### Capability Gate: external consumer source and baseline tools
- Type: auto
- Approvers: coordinator
- gate_type: auto
- test_class: probe
- cwd: repository root
- Condition: A readable yoshiko-flow Git source and bd/uv tools are available before source capture; source pinning itself is Issue 1.1.
- Test: test -d "${YF_SOURCE_ROOT:-$(dirname "$(dirname "$(git rev-parse --path-format=absolute --git-common-dir)")")/yoshiko-flow}/.git" && bd --version >/dev/null && command -v uv >/dev/null
- Blocks: 1.1
- Instructions: Supply a local yoshiko-flow checkout via YF_SOURCE_ROOT if not adjacent to primary pim; install required tools separately with operator consent. This gate does not establish sandbox safety; Issue 2.1 does that before 2.2.

### Reconcile Gate
- Type: auto (all execution beads closed)
- Approvers: coordinator
- gate_type: auto
- test_class: manual
- cwd: repository root
- Blocks: reconcile step
- Instructions: Verify partial #29 delivery and remaining OPEN state; never close broader #29 or #7 as a result of this plan.

## Risks & Mitigations

| # | Risk | Severity | Mitigation |
| :-- | :-- | :-- | :-- |
| R1 | Literal command search misses wrappers/dynamic consumers or counts embedded copies as independent demand. | high | Pin scope; traverse invocation construction and parsers; disposition every source stratum and unresolved site; independent coverage review. |
| R2 | bd probes inherit live storage/server routing or perform external side effects. | high | Explicit disposable routing, isolated config/home, allowlisted environment, negative controls and fail-closed tooling before baseline execution; no live helpers. |
| R3 | Installed skills and checkout describe different behavior. | med | Keep separate hashes/versions and source-versus-observed classifications; do not blend their contracts. |
| R4 | Representative cases are presented as full compatibility or incidental bd quirks as requirements. | high | Full scoped inventory but bounded behavioral sampling; explicit per-family unknowns, source-backed requirement strength and later-stage exclusions. |
| R5 | Beads workflow assumptions overfit pim core. | high | Non-beads counterexamples, tentative boundary labels, independent review; no core/app design acceptance here. |
| R6 | Evidence is nonportable, sensitive, or cannot be reproduced. | med | Synthetic fixtures only; minimal pinned source excerpts, hashes and acquisition instructions; no credentials, real store payloads or environment dumps. |
| R7 | Test-only migration context expands into unnecessary compatibility engineering. | med | No active-store migration, old-client compatibility or exhaustive historical fixture upgrade requirements. |
| R8 | A missing capability causes scope expansion or a fake passing result. | high | Record explicit unsupported/inconclusive result; halt unsafe execution; return to operator if required evidence cannot be obtained. |

## Success Criteria

| # | Criterion | Verification | Discharged-by |
| :-- | :-- | :-- | :-- |
| SC1 | Source scope, pins, installed divergence and call-site dispositions are explicit and mechanically consistent. | `test -s docs/plans/plan-007-james-dixson-fe4b4c/probes/validate_capture.py && uv run --no-project docs/plans/plan-007-james-dixson-fe4b4c/probes/validate_capture.py --section sources` → exit 0 | 1.1, 1.2, 3.1 |
| SC2 | Consumer contracts link to source evidence and all ten scenario families have explicit coverage/disposition. | `test -s docs/plans/plan-007-james-dixson-fe4b4c/probes/validate_capture.py && uv run --no-project docs/plans/plan-007-james-dixson-fe4b4c/probes/validate_capture.py --section contracts` → exit 0 | 1.3, 3.1 |
| SC3 | Capture isolation negative controls and capture-validator negative controls pass, without real-store access. | `test -s docs/plans/plan-007-james-dixson-fe4b4c/probes/test_capture.py && test -s docs/plans/plan-007-james-dixson-fe4b4c/probes/test_validate_capture.py && uv run --no-project python -m unittest discover -s docs/plans/plan-007-james-dixson-fe4b4c/probes -p 'test_*.py'` → exit 0 | 2.1, 3.1 |
| SC4 | Retained baseline results include pinned command/output/state evidence and explicit unknowns, not merely expected JSON. | `test -s docs/plans/plan-007-james-dixson-fe4b4c/probes/validate_capture.py && uv run --no-project docs/plans/plan-007-james-dixson-fe4b4c/probes/validate_capture.py --section baseline` → exit 0 | 2.2, 3.1 |
| SC5 | The requirements handoff separates consumer needs, bd observations, non-beads constraints and deferred implementation. | manual: independent reviewer verifies capture/requirements.md, capture/non-beads-scenarios.md and capture/handoff.md against source contracts and baseline, recording gaps/resolutions in evidence/independent-review.md. | 3.1, 3.2 |
| SC6 | Partial delivery is independently reviewed with no unresolved high findings, no production modifications, and #29 remains OPEN. | manual: final review records exact reviewed commit/range, git diff path audit, substantive evidence checks and resolved findings; reconciliation reads upstream #29 state/body back. | 3.2 |
