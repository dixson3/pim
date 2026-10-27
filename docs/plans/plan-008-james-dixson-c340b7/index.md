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
