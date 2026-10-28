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
- [reviews/conformance.md](reviews/conformance.md) - PASS: eight issues across three epics, ten acyclic dependencies, six verifiable criteria, upstream resolution links and two gates; audit and gate consistency pass.
- [reviews/pass-1.md](reviews/pass-1.md) - APPROVE: deletion investigation is feasible and correctly constrained; nonblocking input-hash, schedule-budget and authority-race refinements recorded.
- [evidence/parent-review-reproductions.json](evidence/parent-review-reproductions.json)
- [evidence/parent-review.md](evidence/parent-review.md) - Parent review requests changes at 0c97c17: retry authority blocker and five model/report fidelity gaps; frozen accounting verified, landing withheld.
- [evidence/parent-review-confirmation-reproductions.json](evidence/parent-review-confirmation-reproductions.json)
- [evidence/parent-review-confirmation.md](evidence/parent-review-confirmation.md) - Parent confirmation: PR-1 corrected or honestly narrowed; proposed investigation may land with concerns. Full regeneration passes at e9b278b; INT-01/INT-02/AD-8a and production implementation remain unaccepted.
- [assets/upstream-final/24.txt](assets/upstream-final/24.txt)
- [assets/upstream-final/7.txt](assets/upstream-final/7.txt)
- [evidence/landing.md](evidence/landing.md) - Authorized landing preparation: review assets safely restored/ignored; identity-only gate-wrapper repair restores fidelity; manual reconcile gate condition verified; publication bodies preserve proposed status and residual limitations.
