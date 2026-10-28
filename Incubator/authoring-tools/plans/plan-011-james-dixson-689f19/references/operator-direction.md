---
type: Reference
okf_spec: OKF-PLAN
description: Authoring-tool direction — 2026-10-28 UTC
---
# Authoring-tool direction — 2026-10-28 UTC

The operator requested reusable authoring tooling, explicitly separate from PIM ADRs and other PIM product documentation. The intended later destination is `dixson3/yoshiko-flow` after the tools work satisfactorily.

The operator selected **PIM-local incubator**: plans, tests and artifacts under `Incubator/authoring-tools/`, future project skills under `.agents/skills/`. PIM-specific explanatory content remains under `docs/overview/`. The first delivery is **issues plus initial overview**, not immediate detailed BPMN research or execution of all new issues.

## Requested capabilities

- An Archify-based diagram path instead of d2 for new work; if needed, a project-local `yf-diagrams-archify` adapter/override. Do not mutate global installed skills or erase historical d2 evidence.
- A maintained layman document rendered as multi-section/tabbed HTML with diagrams, grounded in accepted ADRs and real code. A reusable `yf-overview-document` skill should manage source/layout/update contracts if needed.
- A `yf-review-portal` skill supporting structured/bulk review of plans, ADRs, architecture diagrams and other artifacts. Capture approvals, comments and exceptions, using the full-statement, source-pinned, repository-save/reconcile distinction established in recent PIM reviews.

These are authoring tools, not PIM core or app capabilities. Their implementation history, tests, templates and skill plans stay in this incubator/skill scope; only PIM knowledge and appropriate rendered content belong in product docs.

Initial prototypes may support the first overview before the reusable skills exist. Prototype rendering does not establish working skill discovery, trigger routing, source-update hooks or conditional-review semantics. Those require their own implementation and validation. Project-local naming alone does not prove an override works.

No global package installation, hoist, Git push, automatic review acceptance or implementation execution is implied by this intake. Use open-source dependencies and preserve new-code James Dixson/MIT attribution plus upstream attribution.
