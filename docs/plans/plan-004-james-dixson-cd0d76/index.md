---
okf_version: 0.2
---

# plan-004-james-dixson-cd0d76

> Spec-enabled built-in verbs: readiness and gate operations become a Rust builtin registry exposed only through AppSpec [[commands]] with app-idiomatic names; remove generic pim ready/gate

This plan folder is **portable** — a cold reader understands its purpose, environment, reviewer history, and upstream context from the files below alone, without the drafting conversation.

- [plan.md](plan.md) - The plan of record — status, objective, motivation, approach, epics, gates, risks, success criteria. Read first for why this plan exists and how it executes.
- [context.md](context.md) - Project environment snapshot — tool versions, paths, operator, runtime assumptions at authoring time. What environment the plan assumes.
- [log.md](log.md) - Newest-first update history — scoping, review, and intake entries (the OKF-reserved phase log).
- [reviews/pass-1.md](reviews/pass-1.md) - [red-team pass 1, reading] REVISE — 7 concerns: validate_spec(known_builtins) contradicts 'core unchanged' (measured); reserved-name rejection is not current behaviour; existing builtin_names() means generic verbs (term clash); provenance [readiness] block underspecified incl. derived-from; 1.2/2.2 ordering leaves main.rs referencing deleted modules; SC6 lacks embedded-copy diff; SC7 vacuous; defaults value type; prime untested; envelope shape unpinned.
- [reviews/pass-2.md](reviews/pass-2.md) - [red-team pass 2, reading] APPROVE — all 7 pass-1 resolutions and 4 missing items verified landed; Blocker role confirmed real with the right direction for provenance; one low inferred note (done_statuses is cross-kind) folded into 2.3's spec header.
- [reviews/pass-3.md](reviews/pass-3.md) - [red-team pass 3, execution] APPROVE — all checkers exit 0, ready-check green, SC2–SC10 RED-before-work, every prior resolution re-verified; one informational note (invariant sub-clauses inside otherwise-discriminating rows), no change required.
- [landing/residual-pim-1ya.md](landing/residual-pim-1ya.md) - Residual: expose builtins by registry id in pim-node / pim-py
