---
okf_version: 0.2
---

# plan-013-james-dixson-079bc7

> Production safe opening and identity/decode fixes for #17, #18 and #21

This plan folder is **portable** — a cold reader understands its purpose, environment, reviewer history, and upstream context from the files below alone, without the drafting conversation.

- [plan.md](plan.md) - The plan of record — status, objective, motivation, approach, epics, gates, risks, success criteria. Read first for why this plan exists and how it executes.
- [context.md](context.md) - Project environment snapshot — tool versions, paths, operator, runtime assumptions at authoring time. What environment the plan assumes.
- [log.md](log.md) - Newest-first update history — scoping, review, and intake entries (the OKF-reserved phase log).
- [upstream-triage.md](upstream-triage.md) - Disposition of each candidate upstream issue (include / exclude / partial / supersede / deferred) with the reasoning. The triage record behind plan.md's Upstream Issues table.
- [escalations.md](escalations.md) - Open questions raised to the upstream controller during execution (`## ESC-NNN` entries), each with its alternatives, its recommended default, and what happens if no answer arrives. PRESENCE-OPTIONAL — absent from most bundles, and its absence is never an audit finding of any severity (REQ-PORT-ACT-ESCALATION).
- [assets/](assets/)
- [design/repair-contract.md](design/repair-contract.md) - Bounded safe-open and typed-journal decode acceptance contract; invalid data is refused, identities are preserved, and recovery and broader input validation remain outside scope.
- [diagrams/safeopen-plan.browser-check.json](diagrams/safeopen-plan.browser-check.json)
- [diagrams/safeopen-plan.delivery.json](diagrams/safeopen-plan.delivery.json)
- [diagrams/safeopen-plan.finalize-summary.json](diagrams/safeopen-plan.finalize-summary.json)
- [diagrams/safeopen-plan.finalize.json](diagrams/safeopen-plan.finalize.json)
- [diagrams/safeopen-plan.html](diagrams/safeopen-plan.html)
- [diagrams/safeopen-plan.json](diagrams/safeopen-plan.json)
- [findings/exp-001-sqlite.md](findings/exp-001-sqlite.md) - SQLite adopts ambiguous stores and mutates unsupported ones; moving the version query alone misses absent-schema, duplicate-metadata and WAL sidecar hazards.
- [findings/exp-001b-bundled.md](findings/exp-001b-bundled.md) - Bundled SQLite read-only admission preserves authoritative bytes in measured WAL/hot-journal schedules; writable close/recovery changes them and must not precede refusal.
- [findings/exp-002-wire.md](findings/exp-002-wire.md) - All thirteen operations and Iota envelopes silently drop unknown typed fields; strict shared journal shapes repair
- [findings/exp-003-h0.md](findings/exp-003-h0.md) - H0 reclassification needs live D18, non-no-op repaired-property controls and D22-owned defect controls; whole safety certification must remain refused.
- [references/](references/)
- [scope-answers.md](scope-answers.md) - Repair only
- [evidence/direct-delivery.md](evidence/direct-delivery.md) - Master direct integration/publication at main `ba2d6a0`, exact-commit validation results and disclosed limitations; logs under `assets/fixtures/direct-delivery-ba2d6a0/`.
- [evidence/planning-preservation.json](evidence/planning-preservation.json)
- [reviews/conformance.md](reviews/conformance.md) - Independent conformance PASS after explicitly declaring the automatic Reconcile Gate resolver; no product implementation certification.
- [evidence/planning-checks.md](evidence/planning-checks.md) - Planning checks pass structurally; gate consistency is explicitly INCONCLUSIVE for start/reconcile-only gates and conformance-shape warnings are disclosed.
- [plan-retrospective.md](plan-retrospective.md) - Stops and deviations recorded during execution (`## RE-NNN` entries). PRESENCE-OPTIONAL — absent from most bundles, and its absence is never an audit finding (REQ-PORT-ACT-RETROSPECTIVE).
- [reviews/pass-1.md](reviews/pass-1.md) - Independent reading APPROVE with two nonblocking clarifications for cross-phase decode refusal and conditional generated-schema consistency.
- [reviews/pass-2.md](reviews/pass-2.md) - Independent second reading APPROVE; prior cross-phase and schema-consistency clarifications hold, with no new revision concerns.
- [reviews/pass-3.md](reviews/pass-3.md) - Independent execution-mode APPROVE with zero blocking measured findings, exact contract pin verified, future criteria correctly not yet dischargeable and checker limitations disclosed.
- [evidence/ready-audit.json](evidence/ready-audit.json)
- [evidence/ready-check.json](evidence/ready-check.json)
- [readiness-handoff.md](readiness-handoff.md) - READY_FOR_STANDING_AUTHORIZATION with exact plan/contract hashes and three independent reviews; master scope verification precedes intake and fresh execution.
- [evidence/review-formatting-correction.json](evidence/review-formatting-correction.json)
- [evidence/markdown-lint.json](evidence/markdown-lint.json)
- [evidence/intake-ready-check.json](evidence/intake-ready-check.json)
- [intake-authority.md](intake-authority.md) - Master applied actual standing operator consent to the exact reviewed scope; intake is authorized without planner execution or a fabricated personal plan review.
- [evidence/tracker-mapping.json](evidence/tracker-mapping.json)
- [evidence/tracker-readback.json](evidence/tracker-readback.json)
- [intake-handoff.md](intake-handoff.md) - Authorized intake completed with fresh approved fingerprint and coarse tracker 48; no execution root exists and master owns the fresh Opus launch.
- [reviews/completion-review.md](reviews/completion-review.md) - Parent-owned independent completion review APPROVES execute commit 720ac15 for master integration; every gate rerun independently, D22 still refuses whole-format certification, two low notes recorded.
- [reviews/implementation-review-1.md](reviews/implementation-review-1.md) - Independent read-only implementation review of plan-013 (round 1) at execute 4ce6d53. Verdict CHANGES_REQUIRED, with one blocker for symlinked store paths. The reviewer text is retained verbatim below.
- [reviews/implementation-review-2.md](reviews/implementation-review-2.md) - Independent read-only implementation re-review of plan-013 (round 2) at execute 4a10eb9 after the symlink-blocker fix. Verdict APPROVE_WITH_NITS. The reviewer text is retained verbatim below.
