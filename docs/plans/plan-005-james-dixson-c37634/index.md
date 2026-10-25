---
okf_version: 0.2
---

# plan-005-james-dixson-c37634

> Bindings parity: expose store/namespace/app resolution, generic verbs, the AppSpec `[[commands]]` runner and registry builtins (readiness, gate.resolve, gate.show) through pim-node (napi) and pim-py (pyo3), mirroring pim-cli semantics

This plan folder is **portable** — a cold reader understands its purpose, environment, reviewer history, and upstream context from the files below alone, without the drafting conversation.

- [plan.md](plan.md) - The plan of record — status, objective, motivation, approach, epics, gates, risks, success criteria. Read first for why this plan exists and how it executes.
- [context.md](context.md) - Project environment snapshot — tool versions, paths, operator, runtime assumptions at authoring time. What environment the plan assumes.
- [log.md](log.md) - Newest-first update history — scoping, review, and intake entries (the OKF-reserved phase log).
- [upstream-triage.md](upstream-triage.md) - Disposition of each candidate upstream issue (include / exclude / partial / supersede / deferred) with the reasoning. The triage record behind plan.md's Upstream Issues table.
- [diagrams/layers.d2](diagrams/layers.d2)
- [diagrams/layers.png](diagrams/layers.png)
- [findings/exp-001-clap-coupling.md](findings/exp-001-clap-coupling.md) - Coupling is shallow — every verb already returns `Result<(Value, String)>`; only 4 `ArgMatches` signatures (builtins) and 1 crate-root symbol (`generic_verb_names`) block a lib split; `cargo check --lib` on the moved modules needs a 1-function stub; all 124 tests spawn the binary and stay unchanged.
- [findings/exp-002-gix-in-addons.md](findings/exp-002-gix-in-addons.md) - Yes — pim-git (gix 0.89, default features) links and round-trips in both the napi-rs 3 cdylib and the abi3 pyo3 module on macOS arm64 with zero link errors; cost is ~2.1x release artifact size (3.3→7.0 MB dylib, 1.6→3.0 MB wheel), +1-2 s cold build, and no new system-library dependencies (otool: libiconv + libSystem only, same as baseline).
- [references/upstream-1.md](references/upstream-1.md) - Upstream issue #1 - plan-001-james-dixson-c3af0a execution tracking
- [references/upstream-2.md](references/upstream-2.md) - Upstream issue #2 - plan-002-james-dixson-610e9b execution tracking
- [references/upstream-3.md](references/upstream-3.md) - Upstream issue #3 - plan-004-james-dixson-cd0d76 execution tracking
- [references/upstream-4.md](references/upstream-4.md) - Upstream issue #4 - pim-node/pim-py: expose builtins by registry id (readiness, gate.resolve, gate.show)
- [references/upstream-5.md](references/upstream-5.md) - Upstream issue #5 - pim app lint `<ns>`: D17 projection lint diffing app/app_hash stamps against the active spec
- [reviews/pass-1.md](reviews/pass-1.md) - [red-team] Pass 1 (reading): REVISE
- [reviews/pass-2.md](reviews/pass-2.md) - [red-team] Pass 2 (reading): REVISE
- [reviews/pass-3.md](reviews/pass-3.md) - [red-team] Pass 3 (execution): REVISE — one measured finding (OKF index drift)
- [reviews/pass-4.md](reviews/pass-4.md) - [red-team] Pass 4 (execution): APPROVE — zero measured findings; converged
- [plan-retrospective.md](plan-retrospective.md) - Stops and deviations recorded during execution (`## RE-NNN` entries). PRESENCE-OPTIONAL — absent from most bundles, and its absence is never an audit finding (REQ-PORT-ACT-RETROSPECTIVE).
- [assets/residual-drafts/binding-distribution.md](assets/residual-drafts/binding-distribution.md)
- [assets/residual-drafts/binding-surface-follow-ons.md](assets/residual-drafts/binding-surface-follow-ons.md)
- [assets/upstream-drafts/4.md](assets/upstream-drafts/4.md)
- [assets/upstream-drafts/6.md](assets/upstream-drafts/6.md)
