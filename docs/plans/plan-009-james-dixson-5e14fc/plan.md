---
type: Plan
okf_spec: OKF-PLAN
description: 'Design/probe investigation for #24: compare incident-edge tombstones
  and endpoint-derived liveness under accepted lifecycle constraints; define impact
  preview, survivor policy alternatives and deterministic concurrent/history evidence.'
id: plan-009-james-dixson-5e14fc
author: james-dixson
created: '2026-10-27'
status: executing
deliverable_class: standard
fingerprint: e83809d6a24e704d90b8b0c6fbcca822a700d73039fc03ceb22afdcb5c654519
epic: pim-mol-5br
---
# Plan: Investigate node deletion, incident-edge tombstones and disconnected ready components for #24

**ID:** plan-009-james-dixson-5e14fc
**Author:** james-dixson
**Created:** 2026-10-27
**Status:** executing
**Deliverable-class:** standard
**Epic:** pim-mol-5br
**Fingerprint:** e83809d6a24e704d90b8b0c6fbcca822a700d73039fc03ceb22afdcb5c654519

## Objective
Produce a proposed deletion/topology ADR, an impact-preview contract, and deterministic probes comparing explicit incident-edge tombstones with endpoint-derived effective liveness. Explain what happens to surviving work when a deletion removes constraints or divides a graph. No production implementation, destructive migration, new automatic cancellation policy or automatic gate synthesis is included.

## Motivation
The operator accepted plan-008's RQ-1 and AD-1–AD-8 in commit `30052b3`, establishing shared P-style app-opt-in curation alongside views. Exclusion is not deletion or successful completion. Issue #24 now needs deletion semantics that preserve those distinctions and stable edge-instance identity while handling incoming/outgoing relationships, concurrent replicas, permissions, late additions, history and disconnected survivors. A graph-native memory system must also support non-task provenance/guidance, ontology relations and cycles; a task-only DAG cascade is not sufficient.

## Upstream Issues
| Issue | Title | Disposition | Notes | Resolved By |
| :-- | :-- | :-- | :-- | :-- |
| #24 | Node deletion, incident-edge tombstones and disconnected ready components | include | Proposed ADR, impact-preview contract, concurrency probes and explicit survivor alternatives; no production implementation. | 3.3 |
| #7 | Lifecycle umbrella | partial | Publish #24 design contribution only; keep umbrella open. | 3.3 |
| #23 | Lifecycle alternatives | exclude | Completed investigation; scoped acceptance is binding input, not a request to rerun the comparison. | — |
| #15 | Parent-cycle/order defect | deferred | Current-model regression input; no defect fix or closure here. | — |
| #16 | Missing blocking-cycle reports | deferred | Exercise and distinguish diagnostic limitations; no automatic prerequisite fix. | — |
| #25 | Walk ownership | deferred | Provide surviving-root/component and cross-app interpretation interface, not full run ownership. | — |
| #8 | Gates | deferred | Explain loss of synchronization and authorization boundary; no inferred business ordering. | — |
| #26 | Retention/purge | deferred | Tombstone and history contract only; no physical erasure. | — |
| #27 | Format/migration | deferred | Record required event/format changes and safe fixture implications only. | — |
| #28 | Stable edge-instance implementation | deferred | Accepted identity direction constrains restoration; do not implement new edge APIs. | — |
| #29 | Consumer conformance | deferred | Trace relevant captured requirements; no app mapping/full conformance completion. | — |
| #30 | Beads emulator | deferred | No adapter-owned graph/lifecycle engine or executable replacement. | — |

## Investigation Findings
[EXP-001](findings/exp-001-deletion-seams.md) measured 29 existing tests and 3 disposable probes passing against production baseline `30052b3`. Shipped tombstone releases a prerequisite while retaining incident edges and without persisting completion; this differs from accepted AD-8's release mechanism. Removal-before-tombstone works in a same-namespace batch; a cross-namespace incoming cascade cannot use one current apply call. Restricted projections cannot promise a complete global frontier. Restore/edge payload update are not public shipped APIs. These findings require baseline controls, explicit transaction/authority limits and candidate-only capability labels; passing cycle tests do not settle #15/#16. Investigation wisp: `pim-wisp-jpv`.

Trace R-06/R-08/R-11/R-12/R-14/R-15/R-20/R-22/R-26/R-27/R-33/R-35 and NB-1–NB-6 as identified in EXP-001; Issue 1.1 must also disposition every other captured requirement rather than treating this seed list as exhaustive. In particular, consumer close -r tombstones are not pim Op::Tombstone, and container completion is not graph disconnection.

## Approach

### Authority and isolation
Use [decision authority](references/decision-authority.md) and [scope](scope-answers.md). Accepted lifecycle text and review, upstream snapshots and plan-007 consumer inputs are copied under `references/`; `references/input-hashes.json` pins copies. Earlier proposal text in upstream snapshots is historical where superseded by accepted decisions. All execution edits stay inside this plan bundle, including its standalone probe workspace; production crates, previous plan evidence, real stores and installed bd remain unchanged. Baseline paths and exact commits must be recorded; if production changes before execution, disclose drift and isolate the pinned baseline rather than silently testing a different implementation.

### Fair comparison with binding constraints
Compare C (explicit incident-edge tombstones with a declared transaction/authority boundary) and L (endpoint-derived effective liveness). L is not rejected merely because it is derived: test its exact semantics and journal meaning. However, accepted AD-8 requires explicit, named, journaled edge removal or completion to release a prerequisite. Any alternative that cannot meet this is incompatible or requires a clearly proposed amendment; green convergence tests do not waive the accepted constraint. A justified hybrid must have a separate identity, scenario coverage and costs, not quietly replace either candidate.

Freeze setup, expected obligations and assertion IDs before candidate execution. Cover deletion of unfinished/completed/excluded nodes; both incident directions; edge-type exceptions; parallel assertions; irrelevant nonblocking edges; self-loops, cycles and diamond joins; edge payload changes/removal/restoration; cross-namespace incoming ownership and scoped handles; opaque external refs; guidance lineage, provenance evidence and cyclic ontology relations. Preserve identity and historical followability without claiming current restore/history APIs exist.

### Concurrency, authority and observability
For each candidate, distinguish local validation from merged journal replay. Exercise deletion before/after/concurrent with edge creation; a late edge unseen by the deleting replica; remove/update/restore conflicts; operation retries, interrupted multi-step writes, replica union order and cold rebuild. Never claim a cross-namespace atomic cascade from a single-namespace `Store::apply` measurement. State permission/refusal outcomes and represent partial authorization, stale discovery and unresolved conflicts explicitly. Replay/fold/rebuild must have no synthesized external effects or reference resolution.

Report the impact at a named snapshot: affected nodes and edge identities, both incident directions, blocked/ready deltas and reasons, component membership, frontier, retained lineage, excluded/hidden unfinished prerequisites, unknown authority, and lost synchronization. A preview cannot promise unseen remote edges; define freshness/version checks, stale-preview rejection/recomputation, and deterministic ordering. Cancellation and replacement synchronization require explicit app/operator authorization, not automatic deletion policy. Empty constraints mean no such blocker, never a fabricated work-success observation.

### Bounded scope and handoff
Compare retaining all surviving components, operator-selected component cancellation, app-specific cascade and explicit replacement synchronization. Define minimal ready-walk root/scope behavior after root deletion, but leave complete run ownership to #25 and gate taxonomy to #8. Restoration may be unsupported/irreversible; probe that decision honestly rather than forcing an undelete API. No physical purge (#26), encryption/ACL implementation (plan-003), active-store migration project, exhaustive full Cartesian state space, or defect backlog repair is included. Use a documented bounded schedule basis with representative pairwise interactions and explicit uncovered cases, not a claim of universal convergence proof.

![Deletion investigation structure](diagrams/deletion-investigation.png)

## Epics
### Epic 1: Freeze obligations and calibrate shipped behavior
- Issue 1.1: Freeze the deletion obligation/scenario matrix and evidence schema. Create capture/contracts.md, capture/scenarios.json and capture/coverage.json with stable requirement/assertion IDs; trace every #24 question, accepted RQ-1/AD clause and relevant plan-007 requirement/handoff/non-beads input with explicit included/not-applicable/deferred rationale. Resolve semantics of edge direction, blocking versus lineage relation and snapshot boundary before candidate runs. Name expected invariant/measurement pairs and negative controls; label policy alternatives separately from binding requirements. Record source hashes and frozen setup fingerprints, including all normative upstream snapshots and the archived scratch probe; record capture provenance without treating local hashes as independently authenticated upstream content. Freeze deterministic schedule-generation/selection rules, seed or fixed order, numeric maximum schedules and timeout budgets before candidate execution. Require at least one actually executed case per mandatory scenario family for each C/L candidate (including measured refusals or incompatibilities, not falsely reported as requirement passes); a mandatory family cannot be discharged by only unsupported/not-run cells. Distinguish unavailable shipped APIs from untested candidate behavior; disclose every budget-excluded combination and limit conclusions accordingly. Every family x C/L cell needs a measured or explicit unsupported/not-run/proposed disposition. Amendments must be separately identified and never counted as satisfying the original oracle. Discharges SC1.
- Issue 1.2: Build the isolated shipped baseline probe harness, probes/run.sh, and evidence/isolation.md. Produce evidence/baseline.json against pinned production code using disposable SQLite/git stores where applicable, record exact commands/backend coverage and calibrate known incoming-index, tombstone-satisfaction and cycle-reporting limitations without fixing them. Demonstrate detection with negative controls and trace no-write/no-network/no-effect invariants. Create probes/run.sh with a bounded verification mode `--verify-recorded` that validates captured evidence and reruns a small warmed smoke subset without a full cold compile; default mode runs the full bounded suite. Neither mode may pass on missing evidence. Record full-run results separately, timeouts as inconclusive, and missing capabilities explicitly. Discharges SC2/SC6.
  - depends-on: 1.1

### Epic 2: Compare deletion policy and observable impact
- Issue 2.1: Implement bundle-local C candidate probes and evidence/cascade.json for explicit node/incident-edge tombstones. Define a named operation and snapshot/edge manifest, incoming/outgoing discovery, edge-type-specific handling, cross-namespace permission checks, refusal/partial outcomes and exact atomicity boundary. Exercise local interruption/retry and independently removed/payload-updated edges. Preserve stable assertion identity and explain historical removals; never turn removal into a completion observation. Document unsupported atomicity/authorization APIs separately from candidate behavior. Discharges SC2.
  - depends-on: 1.2
- Issue 2.2: Implement bundle-local L candidate probes and evidence/liveness.json for endpoint-derived effective liveness. Specify stored presence versus effective traversal/readiness and source journal explanation. Test the same frozen obligations as C, including later node restoration and independent edge removal. Explicitly classify compatibility with AD-8's named journaled-removal requirement; if it fails, preserve that failure and state any amendment needed. Any hybrid gets distinct coverage and evidence, never replaces L's failures. Include hidden/excluded unfinished blockers and non-task counterexamples. Discharges SC2.
  - depends-on: 1.2
- Issue 2.3: Produce design/impact-preview.md, evidence/preview.json and evidence/survivors.json. Specify snapshot identity/freshness and stale-preview outcomes, deterministic impact output with node/edge identity, ready/blocked reasons, affected frontier, surviving components and unknown/unauthorized effects. Execute diamond/cycle/self-loop/cross-app/root-deletion examples, testing empty and multiple-ready sets without manufacturing success. Include permission revocation or incoming-owner authorization change between preview and apply even when the graph snapshot is unchanged. Specify mutation-time authority revalidation and whether a preview token binds authority context; denial/partial outcomes must not disclose inaccessible identities. This is a candidate-contract test, not an ACL implementation. Compare all four survivor alternatives; represent canceled versus completed work explicitly. Define only the minimal walk-scope and synchronization handoff; no automatic cancellation or invented gate order. Discharges SC3/SC5.
  - depends-on: 2.1, 2.2

### Epic 3: Stress replicas and deliver a reviewed decision package
- Issue 3.1: Execute the bounded deterministic concurrent/late-edge/restore/replay matrix across C/L and any separately named hybrid; produce evidence/merge-history.json. Cover offline late additions, duplicate/retried operations, interrupted multi-namespace effects, denied/partial authority, conflicting restore versus independent removal/payload change, replica-order convergence and cold rebuild. Include snapshot-history explanations and immutable edge IDs/parallel assertions. Specify event ownership and ensure fold/replay emits no fresh effects. Report bounded schedule coverage and remaining untested combinations, as-of limitations and unsupported restoration instead of claiming exhaustive proof. Discharges SC2/SC4.
  - depends-on: 2.1, 2.2
- Issue 3.2: Write design/deletion-adr.md and design/decision-package.md, evidence/comparison.json, probes/validate_package.py and probes/test_validate_package.py. Keep ADR status proposed; map every recommendation to evidence, accepted constraints or an explicit amendment. Compare journal/write/read/preview costs with declared measurement limits. Account for every result and unsupported cell, distinguish absence of a constraint from successful completion, identify authority/atomicity limitations, and provide explicit interfaces to #25/#8/#26/#27/#28/#29. Validator sections coverage/evidence/report/all must reject missing/duplicate IDs, changed scenario setup, tampered source hashes, supplemental-as-frozen evidence, model-as-shipped claims, omitted alternatives and false success totals. Mutation tests demonstrate rejection. Discharges SC1/SC3/SC4/SC5.
  - depends-on: 2.3, 3.1
- Issue 3.3: Independently review design/deletion-adr.md, design/impact-preview.md, design/decision-package.md and underlying probes against frozen inputs; write evidence/independent-review.md with verbatim concerns/resolutions and exact reviewed commit range, and prepare assets/upstream-drafts/24.md and assets/upstream-drafts/7.md. Re-run evidence validation and bounded smoke; inspect full-run logs and repeat any challenged measurement. No unresolved high finding; disposition medium/low concerns explicitly. Verify bundle-only change scope, no prior-evidence mutation or real-store access, and preserve proposed-versus-accepted authority. Reconcile #24 design delivery only after authorized landing/publication; #7 and #29 remain open. Discharges SC4/SC5/SC6.
  - depends-on: 3.2
  - resolves-upstream: #24 (include), #7 (partial)

## Gates
### Start Gate (mandatory)
- Type: human
- Approvers: operator
- Blocks: 1.1
- gate_type: human
- test_class: consent
- cwd: repository root
- test: operator approves this reviewed plan and explicitly starts execution

### Reconcile Gate
- Type: auto (all execution beads closed)
- gate_type: auto
- test_class: manual
- cwd: repository root
- test: all execution beads closed and final evidence review complete
- Blocks: reconcile step

## Risks & Mitigations
| # | Risk | Severity | Mitigation |
| :-- | :-- | :-- | :-- |
| R1 | A candidate silently relaxes accepted AD-8 or equates removal with success. | high | Frozen constraints, explicit incompatibility/amendment classification, negative controls and independent semantic review. |
| R2 | Atomicity or permission is overstated across namespace/replica boundaries. | high | Named boundary, scoped-handle refusals, interruption/retry probes, partial outcomes and unobserved-edge disclosure. |
| R3 | Restore or late edges resurrect separately removed assertions. | high | Stable identity, independent edge presence, explicit restore/irreversible alternatives and concurrency traces. |
| R4 | Current index/cycle defects contaminate policy comparisons. | high | Calibrate shipped limitations separately, compare raw identities/canonical outputs, no silent defect fix or oracle change. |
| R5 | Scope expands into ownership, gate invention, purge or encryption. | med | Interface-only handoffs; no production changes, real-store migration or automatic downstream cancellation. |
| R6 | Model passes are reported as shipped support or universal convergence. | high | Evidence layers, bounded schedule basis, unsupported/not-run cells, mutation-tested accounting and reviewed quotations. |
| R7 | Cold compilation exceeds lifecycle check time bounds. | med | Full suite logs captured explicitly; bounded verify-recorded smoke for criteria, never success on missing inputs; report timeout as inconclusive. |
| R8 | Preview output leaks inaccessible records or asserts a complete global frontier. | high | Declared authorization and snapshot scope; redact/mark unknown effects; stale-preview and late-replica probes. |

## Success Criteria
| # | Criterion | Verification | Discharged-by |
| :-- | :-- | :-- | :-- |
| SC1 | Every #24 question and relevant accepted/consumer/non-beads obligation has a pinned source, frozen oracle and explicit candidate disposition. | `test -s docs/plans/plan-009-james-dixson-5e14fc/probes/validate_package.py && uv run --no-project docs/plans/plan-009-james-dixson-5e14fc/probes/validate_package.py --section coverage` → exit 0 | 1.1, 3.2 |
| SC2 | Shipped/C/L probes, negative controls and bounded concurrency cases have full-run evidence; recorded-evidence verification and a bounded smoke run pass without treating missing evidence as success. | `test -s docs/plans/plan-009-james-dixson-5e14fc/probes/run.sh && bash docs/plans/plan-009-james-dixson-5e14fc/probes/run.sh --verify-recorded` → exit 0 | 1.2, 2.1, 2.2, 3.1 |
| SC3 | Preview/survivor outputs and package accounting reject malformed, missing, changed-oracle and misclassified evidence through negative/mutation tests. | `test -s docs/plans/plan-009-james-dixson-5e14fc/probes/test_validate_package.py && uv run --no-project python -m unittest discover -s docs/plans/plan-009-james-dixson-5e14fc/probes -p 'test_*.py'` → exit 0 | 2.3, 3.2 |
| SC4 | Final package has complete frozen coverage, distinct evidence layers, reproducible identities/snapshots and no unsupported cell counted as a pass. | `test -s docs/plans/plan-009-james-dixson-5e14fc/probes/validate_package.py && uv run --no-project docs/plans/plan-009-james-dixson-5e14fc/probes/validate_package.py --section all` → exit 0 | 3.1, 3.2, 3.3 |
| SC5 | Proposed ADR and impact contract answer #24, preserve accepted AD-8 and lifecycle distinctions or name explicit amendments, compare four survivor policies, and state cross-namespace/restore/late-edge limitations without inventing success or ordering. | manual: fresh semantic reviewer inspects design/deletion-adr.md, design/impact-preview.md and design/decision-package.md against frozen oracles and actual outputs; evidence/independent-review.md records exact reviewed commit/range, concerns/resolutions and no unresolved high finding. | 2.3, 3.2, 3.3 |
| SC6 | Delivery is bundle-only, protects real stores/prior evidence and supplies interfaces without implying production implementation or automatic ADR acceptance. | manual: reviewer records git diff paths and evidence/isolation.md; authorized landing verifies #24 delivery and #7/#29 remain open, with proposed decision status explicit. | 1.2, 3.3 |
