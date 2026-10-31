---
okf_version: 0.2
---

# plan-012-james-dixson-d1af33

> Establish reloadable multi-app regression foundation (#36) and bounded current-format admission/reload contract (#27)

This plan folder is **portable** — a cold reader understands its purpose, environment, reviewer history, and upstream context from the files below alone, without the drafting conversation.

**Latest delivery:** the operator approved direct integration/validation/publication of H0 and continuation through the agreed PIM ordering. See [direct delivery evidence](evidence/direct-delivery.md). The merged implementation gate passed; known production defects remain explicit. Formal YF process checks are separately deferred, not reported passed or allowed to block unrelated PIM progress.

Current raw-capture lookup: [authorized relocation and reproduction guidance](evidence/packaging-relocation/relocation.md), [exact old/new hash-and-mode mapping](evidence/packaging-relocation/mapping.json). The captured [Git config](assets/fixtures/round-3-raw-captures/h2-gitconfig-hooks/gitconfig), [pre-push hook](assets/fixtures/round-3-raw-captures/h2-gitconfig-hooks/pre-push) and [CLI proxy](assets/fixtures/round-3-raw-captures/h4-null-payload-proxy/pim-proxy) retain their original bytes; earlier command evidence and red audit records remain historical, not rewritten. H1–H6 code verification is separate from packaging and the still-blocked fidelity check.

- [plan.md](plan.md) - The plan of record — status, objective, motivation, approach, epics, gates, risks, success criteria. Read first for why this plan exists and how it executes.
- [context.md](context.md) - Project environment snapshot — tool versions, paths, operator, runtime assumptions at authoring time. What environment the plan assumes.
- [log.md](log.md) - Newest-first update history — scoping, review, and intake entries (the OKF-reserved phase log).
- [upstream-triage.md](upstream-triage.md) - Disposition of each candidate upstream issue (include / exclude / partial / supersede / deferred) with the reasoning. The triage record behind plan.md's Upstream Issues table.
- [plan-retrospective.md](plan-retrospective.md) - Stops and deviations recorded during execution (`## RE-NNN` entries). PRESENCE-OPTIONAL — absent from most bundles, and its absence is never an audit finding (REQ-PORT-ACT-RETROSPECTIVE).
- [design/corpus-contract.md](design/corpus-contract.md) - Finite bootstrap floor: ten executable/calibration families, nine defect records and two accepted-unimplemented guards, with explicit backend and surface coverage.
- [design/current-format-contract.md](design/current-format-contract.md) - Proposed bounded admission/reload policy; implementation gaps remain defects, not certified safety.
- [diagrams/foundation.browser-check.json](diagrams/foundation.browser-check.json)
- [diagrams/foundation.delivery.json](diagrams/foundation.delivery.json)
- [diagrams/foundation.finalize-summary.json](diagrams/foundation.finalize-summary.json)
- [diagrams/foundation.finalize.json](diagrams/foundation.finalize.json)
- [diagrams/foundation.html](diagrams/foundation.html)
- [diagrams/foundation.json](diagrams/foundation.json)
- [findings/exp-001-real-backend-seams.md](findings/exp-001-real-backend-seams.md) - Existing real SQLite/Git and CLI tests pass; a test-support crate can reuse their journal/application seams without implementing new semantics.
- [findings/exp-002-semantic-oracles.md](findings/exp-002-semantic-oracles.md) - Ten finite multi-app cases can reuse frozen oracles; model passes and reproduced defects cannot certify shipped behavior.
- [references/](references/)
- [scope-answers.md](scope-answers.md) - Bounded H0 bootstrap, not universal certification, migrations or defect remediation.
- [reviews/conformance.md](reviews/conformance.md) - PASS: eight deliverables form an acyclic chain, both partial upstream rows are wired, and policy acceptance is frontloaded without self-dependency.
- [reviews/pass-1.md](reviews/pass-1.md) - APPROVE reading pass; three nonblocking clarifications on app-binding reload, replay modes and retained-suite selectors.
- [reviews/pass-2.md](reviews/pass-2.md) - APPROVE reading pass 2: prior clarifications are incorporated; bounded feasibility and operator-only policy gates remain intact.
- [reviews/pass-3.md](reviews/pass-3.md) - APPROVE execution pass 3: bundle checks pass with disclosed conformance-shape warnings; all five executable criteria remain correctly undischarged; C1–C3 resolutions hold.
- [reviews/audit.json](reviews/audit.json)
- [reviews/ready-check.json](reviews/ready-check.json)
- [approval-handoff.md](approval-handoff.md) - Ready for master/operator approval: bounded H0 bootstrap with explicit P1–P3 acceptance, no execution authorization or stored approved fingerprint.
- [reviews/content-fingerprint.json](reviews/content-fingerprint.json)
- [intake-handoff.md](intake-handoff.md) - Approved intake: explicit plan/P1–P3 consent verified, fingerprint fresh, tracker #46 mirrored through the upstream skill; execution has not started.
- [reviews/intake-fingerprint.json](reviews/intake-fingerprint.json)
- [reviews/intake-ready-check.json](reviews/intake-ready-check.json)
- [reviews/intake-resume-scan.json](reviews/intake-resume-scan.json)
- [evidence/](evidence/)
- [escalations.md](escalations.md) - Open questions raised to the upstream controller during execution (`## ESC-NNN` entries), each with its alternatives, its recommended default, and what happens if no answer arrives. PRESENCE-OPTIONAL — absent from most bundles, and its absence is never an audit finding of any severity (REQ-PORT-ACT-ESCALATION).
