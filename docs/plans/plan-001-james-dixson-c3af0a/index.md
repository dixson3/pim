---
okf_version: 0.2
---

# plan-001-james-dixson-c3af0a

> Experiment plan for pim: Rust agent-memory core with pluggable sqlite/git backends, beads-style CLI, formulas, memory-app rulesets, SPARQL/ontology and DSL exploration

This plan folder is **portable** — a cold reader understands its purpose, environment, reviewer history, and upstream context from the files below alone, without the drafting conversation.

- [plan.md](plan.md) - The plan of record — status, objective, motivation, approach, epics, gates, risks, success criteria. Read first for why this plan exists and how it executes.
- [context.md](context.md) - Project environment snapshot — tool versions, paths, operator, runtime assumptions at authoring time. What environment the plan assumes.
- [log.md](log.md) - Newest-first update history — scoping, review, and intake entries (the OKF-reserved phase log).
- [diagrams/architecture.d2](diagrams/architecture.d2)
- [diagrams/architecture.png](diagrams/architecture.png)
- [findings/exp-001-prior-art-synthesis.md](findings/exp-001-prior-art-synthesis.md) - Prior art converges on journal-as-truth + disposable cache; adopt content-hash IDs (git-work), first-class edges with props, open node kind + config-driven AppSpec (new), namespace on every iota (new). Conflicts resolved: both sqlite and git-object journals behind one trait; DuckDB dropped; SPARQL/DSL left open. Research 060 never produced a verdict.
- [findings/exp-002-beads-grite-source.md](findings/exp-002-beads-grite-source.md) - Borrow grite's git layout verbatim (refs/grite/wal commit-per-append, CBOR chunks, BLAKE2b event ids, push-rebase by id diff, no working tree) but prefer gix over git2 and add a tenant ref namespace; borrow beads' formula TOML subset (vars/steps/needs/gate/condition/children) and id_mapping pour contract, defer extends/advice/compose; beads formulas DO have loops/expand — premise corrected. Dolt replacement spec = history + branch/merge resolver + remote sync + unsynced class.
- [findings/exp-003-crate-landscape.md](findings/exp-003-crate-landscape.md) - Pure-Rust stack is viable: gix + rusqlite(bundled) + redb; rules via ascent (compile-time) or rhai/steel/scryer (interpreted); oxigraph in-memory Store works as SPARQL layer over an exported projection; sled/cozo/datafrog stale; horned-owl LGPL, uniffi/cozo MPL flagged; wasm is a sidecar target (gix not wasm-portable).
- [findings/exp-007-embedding-targets.md](findings/exp-007-embedding-targets.md) - pi-durable (@earendil-works/pi-durable 1.3.0, ~/workspace/3rdparty/pi/packages/durable) is Node>=22.19 primary with a Cloudflare Durable Object secondary; napi-rs viable on Node, DO path needs wasm or out-of-process; ExecutionEnv.exec() makes a `pim --json` subprocess CLI a first-class tool strategy. CLI-as-skill convention confirmed (binary on PATH + --json + SKILL.md). pydantic path inferred only.
- [reviews/pass-1.md](reviews/pass-1.md) - [red-team pass 1, reading] REVISE — 9 concerns, none high: index.md drift (measured), 6.1 not an ancestor of 8.1 so the harness gate is unenforced in the DAG, SC9 dischargeable by empty dirs, SC7 test placed in the wrong crate, cdylib link check should be frontloaded to Epic 1, S6 tracking issue has no owner, /yf-research close condition undefined, two hash schemes unexplained, tests must not use the dev repo's .git.
- [reviews/pass-2.md](reviews/pass-2.md) - [red-team pass 2, reading] REVISE — all 9 pass-1 resolutions verified landed; 5 new mechanical concerns from ready-check: SC7b green on a missing dir (#384 class), eight issue titles start with a code span so plan_extract drops the path (SC12 no-such-file; yf-plan extractor defect), SC2/3/3b/4 lack the empty-filter guard, SC11 and SC8b dischargeable by empty dirs/files.
- [reviews/pass-3.md](reviews/pass-3.md) - [red-team pass 3, execution] APPROVE — all checkers exit 0, every clause-form criterion RED-before-work with no false-pass, all 14 prior resolutions re-verified by running their evidence; one low inferred concern (SC10 counts ADR files, not content) taken as optional hardening.
- [plan-retrospective.md](plan-retrospective.md) - Stops and deviations recorded during execution (`## RE-NNN` entries). PRESENCE-OPTIONAL — absent from most bundles, and its absence is never an audit finding (REQ-PORT-ACT-RETROSPECTIVE).
- [findings/exp-010-cdylib-link.md](findings/exp-010-cdylib-link.md) - gix 0.89 + rusqlite 0.40 (bundled SQLite 3.53.2) link and load cleanly as a napi-rs 3.14 cdylib (node 24) and a pyo3 0.30.1 cdylib built by maturin 1.15 (CPython 3.14) on macOS arm64; both exit 0, cold builds ~22-24 s, incremental <1 s, no extra linker flags or native deps.
