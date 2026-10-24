---
okf_version: 0.2
---

# plan-002-james-dixson-610e9b

> Store-backed pim CLI: node/edge CRUD, AppSpec-validated writes, unified store open (D1/D2), issue-loop and guidance conveniences

This plan folder is **portable** — a cold reader understands its purpose, environment, reviewer history, and upstream context from the files below alone, without the drafting conversation.

- [plan.md](plan.md) - The plan of record — status, objective, motivation, approach, epics, gates, risks, success criteria. Read first for why this plan exists and how it executes.
- [context.md](context.md) - Project environment snapshot — tool versions, paths, operator, runtime assumptions at authoring time. What environment the plan assumes.
- [log.md](log.md) - Newest-first update history — scoping, review, and intake entries (the OKF-reserved phase log).
- [reviews/pass-1.md](reviews/pass-1.md) - [red-team pass 1, reading] REVISE — 12 concerns: AppSpec rejections are appspec_violation/exit 2 not conflict; S2 default silently AppSpec-validates formula pour and contradicts R2; SC13/SC10 green before work; chdir-based discovery tests race; no .pim/app.toml bootstrap; OpenedStore dispatch mechanism unstated; tracker issue unfiled; duplicate Objective heading; future-dated lines; SC4/SC5 weak.
- [reviews/pass-2.md](reviews/pass-2.md) - [red-team pass 2, reading] APPROVE — all 12 pass-1 resolutions verified landed; SC10/SC13 now RED before work; two low inferred concerns (3.2 should depend on 2.2; include_str! path ties pim-cli to workspace layout) taken as hardening.
- [reviews/pass-3.md](reviews/pass-3.md) - [red-team pass 3, execution] APPROVE — all checkers exit 0, ready-check green, every clause-form criterion RED-before-work with no false pass, all 14 prior resolutions re-verified; one low-medium measured hardening (CLI exit_code_for lacks appspec_violation=>2) folded into 1.1.
- [reviews/pass-4.md](reviews/pass-4.md) - [red-team pass 4, execution; first pass over v2] REVISE — 12 concerns, none high: Store holds one AppSpec so the CLI must swap specs between _config and user writes (spike-measured); 'no core changes' contradicts 3.1; first-pass clap parse loses trailing globals (spike-measured, argv pre-scan works); SC3b green by an existing test; readiness derived from a pass over the superseded draft; concurrent-replica binding merge undefined; 3.2→2.2 dep lost; tabled dep; named-check set; stamp overwrite; --help outside a store.
- [reviews/pass-5.md](reviews/pass-5.md) - [red-team pass 5, execution] APPROVE — all checkers exit 0, every pass-4 resolution re-verified, every clause-form criterion RED-before-work except the declared SC1 guard; two low inferred hardenings (SC4b distinguished test name; clock-skew caveat for binding resolution in ADR 0012) applied.
- [plan-retrospective.md](plan-retrospective.md) - Stops and deviations recorded during execution (`## RE-NNN` entries). PRESENCE-OPTIONAL — absent from most bundles, and its absence is never an audit finding (REQ-PORT-ACT-RETROSPECTIVE).
