---
okf_version: 0.2
---

# plan-007-james-dixson-fe4b4c

> Capture yoshiko-flow beads consumer requirements and representative behavior for #29 stage 1

This plan folder is **portable** — a cold reader understands its purpose, environment, reviewer history, and upstream context from the files below alone, without the drafting conversation.

- [plan.md](plan.md) - The plan of record — status, objective, motivation, approach, epics, gates, risks, success criteria. Read first for why this plan exists and how it executes.
- [context.md](context.md) - Project environment snapshot — tool versions, paths, operator, runtime assumptions at authoring time. What environment the plan assumes.
- [log.md](log.md) - Newest-first update history — scoping, review, and intake entries (the OKF-reserved phase log).
- [upstream-triage.md](upstream-triage.md) - Disposition of each candidate upstream issue (include / exclude / partial / supersede / deferred) with the reasoning. The triage record behind plan.md's Upstream Issues table.
- [diagrams/requirements-handoff.d2](diagrams/requirements-handoff.d2)
- [diagrams/requirements-handoff.png](diagrams/requirements-handoff.png)
- [findings/exp-001-consumer-scope.md](findings/exp-001-consumer-scope.md) - Consumer capture must include shared helpers and the Rust kernel; bd isolation is plausible but has not been demonstrated.
- [references/operator-direction.md](references/operator-direction.md) - Operator authorized planning for requirements capture only; beads compatibility is one application of a broader pim platform.
- [references/upstream-23.md](references/upstream-23.md) - Upstream issue #23 - Investigate participation, views-only selection, and optional workflow state classes
- [references/upstream-27.md](references/upstream-27.md) - Upstream issue #27 - Define pre-v1 migration-forward policy and safe store upgrades
- [references/upstream-29.md](references/upstream-29.md) - Upstream issue #29 - Define yoshiko-flow beads compatibility contracts, pim apps, and conformance tests
- [references/upstream-30.md](references/upstream-30.md) - Upstream issue #30 - Implement beads-emulator CLI and JSON adapter backed by pim libraries
- [references/upstream-7.md](references/upstream-7.md) - Upstream issue #7 - Separate memory participation and persistence lifecycle from app workflow states
- [scope-answers.md](scope-answers.md) - Stage 1 captures consumer contracts and a representative beads baseline; implementation and app design remain deferred.
- [reviews/conformance.md](reviews/conformance.md) - Mechanical conformance passes for seven issues, explicit prerequisites, partial upstream wiring and verifiable criteria.
- [reviews/pass-1.md](reviews/pass-1.md) - Independent reading review approves requirements capture with two low nonblocking execution-evidence cautions.
- [references/upstream-31.md](references/upstream-31.md) - Upstream issue 31 tracks future execution of the approved requirements-capture plan.
- [capture/call-site-adjudications.json](capture/call-site-adjudications.json)
- [capture/call-sites.json](capture/call-sites.json)
- [capture/consumer-contracts.json](capture/consumer-contracts.json)
- [capture/handoff.md](capture/handoff.md) - Partial
- [capture/non-beads-scenarios.md](capture/non-beads-scenarios.md) - Non-beads graph/memory scenarios that expose where yoshiko-flow's beads requirements must not become universal pim core rules.
- [capture/requirements.json](capture/requirements.json)
- [capture/requirements.md](capture/requirements.md) - What yoshiko-flow requires of bd, joined to verified source contracts and a measured bd 1.3.1 baseline; tentative boundaries only.
- [capture/scenarios.json](capture/scenarios.json)
- [capture/source-manifest.json](capture/source-manifest.json)
- [capture/source-scope.md](capture/source-scope.md) - Pinned yoshiko-flow source boundary, installed-copy divergence and tool identity for plan-007 consumer capture.
- [evidence/](evidence/)
- [probes/](probes/)
