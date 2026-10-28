---
okf_version: 0.2
---

# plan-009-james-dixson-5e14fc

> Investigate node deletion, incident-edge tombstones and disconnected ready components for #24

This plan folder is **portable** — a cold reader understands its purpose, environment, reviewer history, and upstream context from the files below alone, without the drafting conversation.

- [plan.md](plan.md) - The plan of record — status, objective, motivation, approach, epics, gates, risks, success criteria. Read first for why this plan exists and how it executes.
- [context.md](context.md) - Project environment snapshot — tool versions, paths, operator, runtime assumptions at authoring time. What environment the plan assumes.
- [log.md](log.md) - Newest-first update history — scoping, review, and intake entries (the OKF-reserved phase log).
- [upstream-triage.md](upstream-triage.md) - Disposition of each candidate upstream issue (include / exclude / partial / supersede / deferred) with the reasoning. The triage record behind plan.md's Upstream Issues table.
- [diagrams/deletion-investigation.d2](diagrams/deletion-investigation.d2)
- [diagrams/deletion-investigation.png](diagrams/deletion-investigation.png)
- [findings/exp-001-deletion-seams.md](findings/exp-001-deletion-seams.md) - 29 existing tests and 3 scratch probes pass: shipped tombstone releases readiness while retaining edges; same-namespace removal order matters, cross-namespace atomic cascade is unavailable, and restore/update are not shipped APIs.
- [findings/exp-001-probe.rs](findings/exp-001-probe.rs)
- [references/](references/)
- [scope-answers.md](scope-answers.md) - #24 is a design/probe investigation, constrained by accepted plan-008 lifecycle decisions and stable edge identity; no production changes, cancellation, gate synthesis or destructive migration authorized.
- [assets/upstream-drafts/24.md](assets/upstream-drafts/24.md) - Draft comment for #24 — design investigation delivered (proposed, not accepted)
- [assets/upstream-drafts/7.md](assets/upstream-drafts/7.md) - Draft comment for #7 (umbrella) — #24 design contribution (partial)
- [capture/build_capture.py](capture/build_capture.py)
- [capture/contracts.md](capture/contracts.md) - Frozen #24 obligation catalog: semantics resolutions, binding obligations (OB-*), policy measurements (PM-*), scenario families, oracle vocabulary, budgets and evidence layers, fixed before any C/L candidate code exists.
- [capture/coverage.json](capture/coverage.json)
- [capture/scenarios.json](capture/scenarios.json)
- [design/decision-package.md](design/decision-package.md) - Operator decision package for #24: what was measured (shipped vs model), C vs L per family, the AD-8 incompatibility of L, survivor-policy comparison, accounting of every cell, limitations and the decisions requested.
- [design/deletion-adr.md](design/deletion-adr.md) - Proposed ADR for #24: node deletion journals named removals of incident blocking edges (candidate C); tombstones never satisfy readiness; dangling edges are reported; deletion is phased per namespace; restore is optional and cause-scoped; L is incompatible with accepted AD-8 without an unaccepted amendment.
- [design/impact-preview.md](design/impact-preview.md) - Proposed impact-preview and survivor-policy contract for node deletion (#24): snapshot identity, authority binding, deterministic impact sets, stale/authority revalidation, non-disclosure, four survivor policies and the minimal walk-scope handoff. Model-tested, not shipped.
- [evidence/](evidence/)
- [probes/](probes/)
- [reviews/conformance.md](reviews/conformance.md) - PASS: eight issues across three epics, ten acyclic dependencies, six verifiable criteria, upstream resolution links and two gates; audit and gate consistency pass.
- [reviews/pass-1.md](reviews/pass-1.md) - APPROVE: deletion investigation is feasible and correctly constrained; nonblocking input-hash, schedule-budget and authority-race refinements recorded.
- [evidence/parent-review-reproductions.json](evidence/parent-review-reproductions.json)
- [evidence/parent-review.md](evidence/parent-review.md) - Parent review requests changes at 0c97c17: retry authority blocker and five model/report fidelity gaps; frozen accounting verified, landing withheld.
- [evidence/parent-review-confirmation-reproductions.json](evidence/parent-review-confirmation-reproductions.json)
- [evidence/parent-review-confirmation.md](evidence/parent-review-confirmation.md) - Parent confirmation: PR-1 corrected or honestly narrowed; proposed investigation may land with concerns. Full regeneration passes at e9b278b; INT-01/INT-02/AD-8a and production implementation remain unaccepted.
- [assets/upstream-final/24.txt](assets/upstream-final/24.txt)
- [assets/upstream-final/7.txt](assets/upstream-final/7.txt)
- [evidence/landing.md](evidence/landing.md) - Authorized landing preparation: review assets safely restored/ignored; identity-only gate-wrapper repair restores fidelity; manual reconcile gate condition verified; publication bodies preserve proposed status and residual limitations.
- [design/operator-decisions.md](design/operator-decisions.md) - Operator accepted INT-01/INT-02 and REC-01–REC-12, rejected AD-8a; explicit-removal deletion direction accepted, safe reversible restore and production preview enforcement tracked separately.
