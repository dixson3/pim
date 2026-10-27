---
type: Plan
okf_spec: OKF-PLAN
description: Design-only, eight-task investigation of views, participation and optional
  classes, with executable comparisons and an independently reviewed lifecycle ADR.
id: plan-008-james-dixson-c340b7
author: james-dixson
created: '2026-10-26'
status: executing
deliverable_class: standard
fingerprint: a81acdccc881fda811dc869039d36cbe386d7080e4c67685c3bd84127c910f1a
epic: pim-mol-z4n
---
# Plan: Investigate participation, views-only selection and optional workflow state classes for #23

**ID:** plan-008-james-dixson-c340b7
**Author:** james-dixson
**Created:** 2026-10-26
**Status:** executing
**Deliverable-class:** standard
**Epic:** pim-mol-z4n
**Fingerprint:** a81acdccc881fda811dc869039d36cbe386d7080e4c67685c3bd84127c910f1a

## Objective
Deliver an evidence-backed lifecycle ADR for #23 comparing (V) authoritative app state plus declarative views with no stored participation, (P) independent reversible Included/Excluded nodes and edges, (D) AppSpec-derived participation with explicit override policy, and (C) optional progress classes. C compares derived classification to an independent register and tests whether Active belongs to progress rather than participation. An actual executable views-only candidate is mandatory. Produce a recommendation, not production implementation or automatic operator acceptance.

## Motivation
Plan-006 did not separately exercise app-only views: its A1 hide operation changed domain state. Plan-007 now supplies adoption requirements and non-beads counterexamples. Pim must remain a graph/memory superset; task progress, readiness and scheduling DAGs are not universal memory semantics. The operator favors Included/Excluded but requires a fair comparison before selecting it. #29 app mapping and emulator completion are not prerequisites.

## Upstream Issues
| Issue | Title | Disposition | Notes | Resolved By |
| :-- | :-- | :-- | :-- | :-- |
| #23 | Investigate participation, views-only selection, and optional workflow state classes | include | Deliver the requested design investigation; closure does not accept the recommendation or authorize implementation. | 3.3 |
| #7 | Lifecycle investigation umbrella | exclude | Context only; keep OPEN. | — |
| #29 | Consumer contracts and conformance | exclude | Stage-1 input only; app mapping/full conformance remain OPEN. | — |
| #32 | plan-008-james-dixson-c340b7 execution tracking | tracker | Intake chore pim-ba9 maps here; fresh execution must also stamp its epic. Close only after authorized landing and all mapped work is complete. | — |

## Investigation Findings
[EXP-001](findings/exp-001-probe-feasibility.md) found shipped declarative node views, atomic mutation validation and replay facilities, but no general edge/default-view composition, shared participation, generic class events or historical-query API. Core closed overrides the app status property. Readiness uses one AppSpec and separately computes eligibility/satisfaction. The investigator measured 25 current-library AppSpec/readiness tests and 8 trigger tests passing; these are not candidate results. Parent source checks confirmed the core-status precedence and bounded list-filter shape.

Use existing probe infrastructure without reusing plan-006 A1 as views-only. New richer predicates, participation registers, class mappings and history policies must be labeled candidate models. Known defects F1–F9 are controls/limitations, not evidence against a candidate. Planning investigation wisp: `pim-wisp-iq7`.

## Approach

### Evidence and scope contract

Follow [scope](scope-answers.md) and [operator direction](references/operator-direction.md). Pin source/AppSpecs and required plan-006/007 excerpts in the bundle; do not require an unrecorded sibling checkout. Each result records scenario, candidate, layer (`current-library`, `candidate-model`, `proposed-contract`), actual command/exit, observed output, declared expectation, verdict and evidence hash. Proposed contracts are never executable passes. Unsupported, not-run and conflicting cells remain visible; distinguish an unmet adoption requirement from an existing library limitation.

Production files, root manifests/lockfiles, shipped AppSpecs, previous bundles and real stores are immutable. All new code/evidence stays in this plan bundle; build outputs and scratch stores live outside the checkout. Use existing Rust workspace dependencies through a standalone probe crate, with its own committed Cargo manifest/lockfile, and `uv run --no-project` for Python validation. Never access a real beads DB. No new bd baseline is required.

### Fair comparison and decision rules

Freeze scenario intentions and observable oracles before candidate implementation. Same fixtures/report format across candidates, but no shared hidden selection/satisfaction implementation that assumes participation exists. Distinguish V's shipped predicate subset from its explicitly proposed richer predicates. V must not write a lifecycle or workflow field merely to hide a record; persistable view definitions/preferences, if proposed, must be explicit configuration rather than per-object participation disguised as a view. Identical required user outcomes may be represented differently; report representational cost and missing capability rather than forcing identical storage layouts.

C is a cross-cutting optional dimension, not a mutually exclusive fourth visibility implementation. Compare derived versus independent progress classification on representative V/P/D scenarios, not an unbounded Cartesian product. Do not assume Included/Active/Excluded forms one legitimate axis. State authority, event history, override precedence and invalid combinations need explicit contracts.

The baseline matrix covers all #23 question groups and plan-007 NB-1 through NB-6. Minimum families: completed-but-included records; unfinished-but-excluded blockers; independent edge selection; coupled changes and atomic refusal; override set/clear/reinclude/local narrowing; unmapped/unbound kinds; mixed-app refs/edges; same-class and boundary transitions; retry/replay/concurrent arrival; AppSpec change; correction/retraction/history; legacy Close/Reopen interpretation. Each candidate receives a reasoned coverage disposition for every family. Each semantic family has at least one expectation-flip negative control. Bound concurrency to declared minimal conflicts with both arrival orders and duplicate-delivery cases; explicitly disclose non-exhaustiveness.

### Contract boundaries

Keep visibility, participation, progress/completion, existence and retention separate. Selection must not remove data or satisfy unfinished prerequisites. Excluding an edge from a view must not silently disable a dependency; if P proposes operational edge participation, compare and label its separate policy. Record node and edge IDs and blocker reasons, not just counts. Cyclic ontology relations are not invalid scheduling dependencies.

Specify ordinary-transition versus class-boundary events, same-class moves, crossing/re-crossing, no-op retry versus distinct operation, losing concurrent transitions, and mapping-induced reclassification. Fold/rebuild/sync dispatch no host effects. Compare durable event intent/identity and effect-delivery guarantees without claiming exactly-once effects. Event ordering and merge convergence must be tested independently.

Define historical cutoffs (logical causality/stamp or observed prefix, not an unsupported wall-clock promise), spec identity at each query, rebinding rules and current-versus-historical interpretation. Retain original assertions, correction/retraction, evidence and attribution. Distinguish object revision, assessment, AppSpec version and storage-format version. Work through removal of core open/closed authority using preserved disposable fixtures; never map Close to exclusion implicitly. No active-store migration or universal legacy-fixture upgrade chain.

Deletion (#24), walk ownership (#25), gate redesign (#8), retention/purge (#26), format engineering (#27) and edge implementation (#28) remain separate; record interface obligations without solving their algorithms. Finalized beads apps, conformance suite and emulator remain #29/#30 work. Protégé is a domain reference only.

![Evidence and comparison flow](diagrams/lifecycle-comparison.png)

## Epics

### Epic 1: Freeze oracles and calibrate existing behavior
- Issue 1.1: Create `capture/source-manifest.json`, `capture/scenarios.json`, `capture/coverage.json` and `references/input-evidence.md`, pinning source/AppSpecs, selected plan-006/007 evidence and all #23 question groups. Define independent observable oracles, candidate coverage dispositions, bounded conflict pairs and known-defect controls before models are written. The coverage manifest must enumerate plan-007 handoff questions and their relevant requirement IDs, with tested, proposed-contract or deferred dispositions and rationales. Explicitly preserve independent default filters (R-04/R-05/R-21), claim/resume eligibility (R-09/R-27), readiness versus satisfaction (R-11/R-12), completion/gates/tombstones (R-07/R-15/R-16), and explicit container completion (R-35). Keep consumer requirements distinct from version-specific bd divergences; this traceability does not expand into the full #29 conformance suite. Copy the necessary source excerpts/fixtures into this bundle with provenance; record later oracle amendments and reasons rather than silently changing expected outcomes.
- Issue 1.2: Build isolated `probes/Cargo.toml`, `probes/Cargo.lock`, `probes/src/lib.rs`, `probes/tests/baseline.rs` and `probes/run.sh`; capture `evidence/baseline.json` and `evidence/isolation.md`. Exercise actual AppSpec/list/readiness/status/trigger/rebuild interfaces through scratch SQLite and Git stores. Baseline query calls must preserve journal state; failed writes preserve journal/projection; rebuild produces zero effect calls. Record interface mismatches and confounders without fixing production. The runner must fail on unexpected failures, missing mandatory measurements and accidentally empty suites.
  - depends-on: 1.1

### Epic 2: Implement bounded competing models
- Issue 2.1: Implement `probes/tests/views_only.rs` and retain `evidence/views-only.json`. Separately exercise shipped declarative recall/list behavior and a richer V model over authoritative app state, including edge predicates and local narrowing. Prove selection is read-only and independent view choices do not manufacture workflow transitions. Compare domain completion versus default visibility, unfinished blockers and non-beads records. Retain unexpressible shipped cases as such, not as a rejection of V's semantics.
  - depends-on: 1.2
- Issue 2.2: Implement `probes/tests/participation.rs` and retain `evidence/participation.json` for P and D. Compare independent node/edge registers, opt-in coupling, derived mappings, overrides/clear and precedence, re-inclusion, local narrowing, unmapped kinds and AppSpec rebinding. Assert atomicity and blocker behavior separately from view membership; disclose new operations/schema as models rather than shipped support.
  - depends-on: 1.2
- Issue 2.3: Implement `probes/tests/classes.rs` and retain `evidence/classes.json`. Compare optional derived classes versus independently mutable registers using representative V/P/D fixtures. Include Active-as-progress versus participation, guidance supersession and claim re-assessment counterexamples, invalid/torn state-class combinations and no-class/unmapped queries. A measured rejection of universal classes is a valid output.
  - depends-on: 2.1, 2.2

### Epic 3: Stress contracts and deliver a reviewed decision package
- Issue 3.1: Implement `probes/tests/merge_history.rs` and retain `evidence/merge-history.json` for bounded two-replica permutations, duplicate delivery/new retry distinctions, state/override/class conflicts, event traces, no replay/rebuild/sync effects, AppSpec reclassification, mixed-app refs/edges and before/after correction/retraction queries. Add `capture/contracts.md` defining candidate event, merge, history, spec-binding and legacy-status contracts, with exact implemented versus proposed distinctions. Use pinned cutoff/spec interpretations and preserve legacy fixtures; report missing current APIs explicitly.
  - depends-on: 2.1, 2.2, 2.3
- Issue 3.2: Write `design/lifecycle-adr.md`, `design/decision-package.md` and `evidence/comparison.json`. Compare candidates against frozen outcomes and representational costs, reject unsupported universality, explain every unmatched/unsupported cell and recommend with uncertainty. ADR status stays proposed until operator acceptance. Add `probes/validate_package.py` and `probes/test_validate_package.py` to enforce IDs, complete declared matrix accounting, evidence hashes, measured/model labels and report consistency; negative tests reject omitted cells, fake passes, stale evidence and unsupported claims presented as measurements. Summarize handoffs to #24/#25/#8/#26/#27 and later #29/#30 without implementing them.
  - depends-on: 3.1
- Issue 3.3: Obtain fresh independent read-only semantic review in `evidence/independent-review.md`, examining actual probes and source-backed claims, not merely validator output. Resolve material gaps, rerun affected probes and validation, and record the exact reviewed revision/range and bundle-only diff. Package a #23 delivery draft in `assets/upstream-drafts/23.md`; remain explicit that #7/#29 stay open and the recommendation is not accepted by plan completion. Reconciliation/publication occurs only under separately authorized landing.
  - depends-on: 3.2
  - resolves-upstream: #23 (include)

## Gates

### Start Gate (mandatory)
- Type: human
- Approvers: operator
- Condition: Operator approves the reviewed plan and begins execution in a fresh session.
- Blocks: 1.1
- Test-class: consent
- Cwd: repo-root

### Reconcile Gate
- Type: auto (all execution beads closed)
- Blocks: reconcile step
- Test-class: manual
- Cwd: repo-root
- Instructions: Verify #23 required output and publish only after landing authorization; leave #7 and #29 OPEN. Closing the investigation does not accept the proposed ADR or authorize implementation.

No capability gate is needed: the scout successfully exercised Rust dependencies and current tests; d2 is present. Missing or changed tooling at execution is a reported blocker, not permission to weaken measurements.

## Risks & Mitigations
| # | Risk | Severity | Mitigation |
| :-- | :-- | :-- | :-- |
| R1 | Preferred participation model biases V or its oracles. | high | Freeze shared outcomes first, forbid hidden per-object participation in V, separately report richer predicate extensions, review independently. |
| R2 | Green model tests are treated as production proof. | high | Mandatory evidence layer and hash per result; current-library baseline separate; unsupported cells explicit; semantic review. |
| R3 | Beads or optional classes become universal core semantics. | high | NB-1–NB-6 and no-class/unmapped cases; distinguish app policy from graph capability. |
| R4 | Core close precedence or known storage/index defects distort results. | high | Named baseline controls, immutable comparison endpoints, preserved fixtures; no backlog repair or unsafe format claims. |
| R5 | History uses current AppSpec or wall time without justification. | high | Pin spec and cutoff interpretation; compare rebind policy and document missing APIs. |
| R6 | Event replay causes effects or claims exactly-once without durable proof. | high | Counter-based effect sink, explicit traces, duplicate/retry distinction and zero fold/rebuild/sync effects; delivery contract separate. |
| R7 | Comparison grows into unbounded product or downstream designs. | med | Explicit minimal conflict cases and family coverage; C cross-cuts representative V/P/D cases; retain exclusions and interface-only handoffs. |

## Success Criteria
| # | Criterion | Verification | Discharged-by |
| :-- | :-- | :-- | :-- |
| SC1 | Pinned inputs, all #23 question groups, plan-007 handoff questions/relevant requirement IDs and NB-1–NB-6 map to explicit oracles and coverage dispositions. | `test -s docs/plans/plan-008-james-dixson-c340b7/probes/validate_package.py && uv run --no-project docs/plans/plan-008-james-dixson-c340b7/probes/validate_package.py --section coverage` → exit 0 | 1.1, 3.2 |
| SC2 | Actual shipped views and candidate V/P/D/C suites run with bounded merge/history tests, negative controls and preserved evidence layers. | `test -s docs/plans/plan-008-james-dixson-c340b7/probes/run.sh && bash docs/plans/plan-008-james-dixson-c340b7/probes/run.sh` → exit 0 | 1.2, 2.1, 2.2, 2.3, 3.1 |
| SC3 | Package validation rejects missing/tampered evidence, empty coverage and model claims represented as library measurements. | `test -s docs/plans/plan-008-james-dixson-c340b7/probes/test_validate_package.py && uv run --no-project python -m unittest discover -s docs/plans/plan-008-james-dixson-c340b7/probes -p 'test_*.py'` → exit 0 | 3.2 |
| SC4 | Final evidence accounting and contract/ADR references are consistent, including explicit unsupported and not-run cells. | `test -s docs/plans/plan-008-james-dixson-c340b7/probes/validate_package.py && uv run --no-project docs/plans/plan-008-james-dixson-c340b7/probes/validate_package.py --section all` → exit 0 | 3.1, 3.2, 3.3 |
| SC5 | ADR answers #23 with fair views-only treatment, optional-class counterexamples, merge/history/event contracts, explicit removal of core workflow authority, and a qualified recommendation. | manual: fresh reviewer checks design/lifecycle-adr.md and design/decision-package.md against actual probes and frozen oracles; evidence/independent-review.md records each concern and resolution with no unresolved high findings. | 3.2, 3.3 |
| SC6 | Delivery stays bundle-only, preserves real stores and prior evidence, and does not imply production implementation or model acceptance. | manual: final reviewer records exact reviewed commit/range and git diff paths, examines evidence/isolation.md and downstream exclusions; authorized reconciliation verifies #23 delivery and OPEN states of #7/#29 by read-back. | 1.2, 3.3 |
