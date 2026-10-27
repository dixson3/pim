---
okf_version: 0.2
---

# plan-008-james-dixson-c340b7

> Investigate participation, views-only selection and optional workflow state classes for #23

This plan folder is **portable** — a cold reader understands its purpose, environment, reviewer history, and upstream context from the files below alone, without the drafting conversation.

- [plan.md](plan.md) - The plan of record — status, objective, motivation, approach, epics, gates, risks, success criteria. Read first for why this plan exists and how it executes.
- [context.md](context.md) - Project environment snapshot — tool versions, paths, operator, runtime assumptions at authoring time. What environment the plan assumes.
- [log.md](log.md) - Newest-first update history — scoping, review, and intake entries (the OKF-reserved phase log).
- [upstream-triage.md](upstream-triage.md) - Disposition of each candidate upstream issue (include / exclude / partial / supersede / deferred) with the reasoning. The triage record behind plan.md's Upstream Issues table.
- [diagrams/lifecycle-comparison.d2](diagrams/lifecycle-comparison.d2)
- [diagrams/lifecycle-comparison.png](diagrams/lifecycle-comparison.png)
- [findings/exp-001-probe-feasibility.md](findings/exp-001-probe-feasibility.md) - Existing views and replay interfaces support calibration, but every lifecycle alternative needs explicitly bounded model extensions; plan-006 A1 is not views-only.
- [references/operator-direction.md](references/operator-direction.md) - #23 carries design-only authority; plan-007 provides adoption evidence, while the operator requires a genuine views-only comparison and preserves non-beads scope.
- [references/upstream-23.md](references/upstream-23.md) - Upstream issue #23 - Investigate participation, views-only selection, and optional workflow state classes
- [references/upstream-29.md](references/upstream-29.md) - Upstream issue #29 - Define yoshiko-flow beads compatibility contracts, pim apps, and conformance tests
- [references/upstream-7.md](references/upstream-7.md) - Upstream issue #7 - Separate memory participation and persistence lifecycle from app workflow states
- [scope-answers.md](scope-answers.md) - #23 is a design-and-probes investigation comparing four lifecycle alternatives, with no production implementation or automatic design acceptance.
- [reviews/conformance.md](reviews/conformance.md) - PASS: eight issues form an acyclic DAG, criteria and upstream wiring are complete, and portability and gate consistency pass.
- [reviews/pass-1.md](reviews/pass-1.md) - APPROVE: lifecycle investigation covers issue 23; one nonblocking consumer-traceability clarification.
- [references/upstream-32.md](references/upstream-32.md) - Issue 32 tracks approved plan-008 execution; intake chore pim-ba9 and the future execution epic map here.
- [assets/upstream-drafts/23.md](assets/upstream-drafts/23.md) - Unpublished delivery comment draft for dixson3/pim#23 (plan-008): proposed lifecycle ADR, evidence counts by layer, rejected universal classes, handoffs; #7/#29 stay open; publication only under separately authorized landing.
- [capture/](capture/)
- [design/decision-package.md](design/decision-package.md) - Plan-008 decision package for #23: family x candidate matrix, representational costs, explained unsupported cells, counterexamples, deferred items and interface-only handoffs supporting the proposed lifecycle ADR.
- [design/lifecycle-adr.md](design/lifecycle-adr.md) - Proposed lifecycle ADR for #23: views over authoritative app state as the visibility mechanism, no universal participation register or progress classes, optional derived classes, and removal of core open/closed as workflow authority - a qualified recommendation awaiting operator acceptance.
- [evidence/baseline.json](evidence/baseline.json)
- [evidence/classes.json](evidence/classes.json)
- [evidence/comparison.json](evidence/comparison.json)
- [evidence/independent-review.md](evidence/independent-review.md) - Independent read-only semantic review of plan-008 at d03c799 - verdict APPROVE-WITH-CONCERNS (no high findings; five medium fairness/overclaim findings in the ADR and decision package to resolve before acceptance).
- [evidence/isolation.md](evidence/isolation.md) - Issue 1.2 isolation record for the plan-008 probe crate: build/scratch locations, checkout and root-manifest invariance, no real stores, dependency record, cold-host notes, interface mismatches and confounders.
- [evidence/landing.md](evidence/landing.md) - Authorized plain-terminal landing: merged validation and publication passed; close-chain criteria passed with an explicit 600-second bound after the default 60-second timeout.
- [evidence/merge-history.json](evidence/merge-history.json)
- [evidence/parent-review.md](evidence/parent-review.md) - Parent delivery review of plan-008 at adf8f76 (2026-10-26) - finding PR-1 (V-rich did not demonstrate frozen S-12; the deferred-state run counted as frozen evidence) and its resolution: S-12 verdicts corrected, deferred run kept as supplemental, mechanical supplemental guard plus tests; then the focused confirmation (CONFIRMED-WITH-NOTES) and the resolution of its findings PF-1 (frozen S-53 exclusion not demonstrated by V-rich), PF-2 and PF-3.
- [evidence/participation.json](evidence/participation.json)
- [evidence/views-only.json](evidence/views-only.json)
- [probes/](probes/)
- [references/execution-brief.md](references/execution-brief.md) - Coordinator execution brief shared by every plan-008 issue agent: address spaces, evidence layers, result schema and run.sh contract.
- [references/input-evidence.md](references/input-evidence.md) - Portable, provenance-pinned excerpts of plan-007 requirements/handoff/NB scenarios, plan-006 measured-vs-model distinctions, and pim source on which plan-008 oracles depend.
- [design/operator-decisions.md](design/operator-decisions.md) - Operator accepted RQ-1 and AD-1–AD-8: shared per-object curation is required, activating P-style app-opt-in participation alongside views; implementation remains unauthorized.
- [references/operator-reconciliation.json](references/operator-reconciliation.json)
- [references/operator-review-catalog.json](references/operator-review-catalog.json)
- [references/operator-review-record.json](references/operator-review-record.json)
