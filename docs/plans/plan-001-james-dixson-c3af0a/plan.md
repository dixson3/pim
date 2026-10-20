---
type: Plan
okf_spec: OKF-PLAN
description: 'Experiment plan for pim: Rust agent-memory core with pluggable sqlite/git
  backends, beads-style CLI, formulas, memory-app rulesets, SPARQL/ontology and DSL
  exploration'
id: plan-001-james-dixson-c3af0a
author: james-dixson
created: '2026-10-20'
status: investigating
---
# Plan: Experiment plan for pim: Rust agent-memory core with pluggable sqlite/git backends, beads-style CLI, formulas, memory-app rulesets, SPARQL/ontology and DSL exploration

**ID:** plan-001-james-dixson-c3af0a
**Author:** james-dixson
**Created:** 2026-10-20
**Status:** investigating

## Objective
Run a bounded set of experiments that settle the technology choices for **pim**, a Rust
agent-memory system, and leave behind a **thin core crate** (model trait, backend trait,
CLI stub) that the experiments were run against. Each experiment ends in a decision record
(ADR) under `findings/`. The DSL / lisp / symbolic-logic layer and the SPARQL / OWL / SHACL
ontology angle are **research-only** in this plan: they produce a survey and a
go / no-go / orthogonal verdict, not code.

Requirements the experiments must cover:

1. Rust implementation exposing a library API; CLI wrapper inspired by beads
   (`~/workspace/3rdparty/beads`) and grite (`~/workspace/3rdparty/grite`).
2. Pluggable storage backends: **sqlite** and **git** (grite-style — git object store as
   the database, no working-tree files). Two deployment shapes: a central multi-tenant
   store spanning projects, and a project-local store that travels with the repo.
3. Model supports **attaching external references** (URL, file location, …) to memories.
4. Consumed as a CLI from claude, codex and pi; **embeddable** in pi-durable (TS) and
   pydantic (Python).
5. **Memory apps** as pluggable, config-driven label sets + operational rules over the DAG:
   issue/epic/worklog (beads), rules/guidance (`bd remember`, grite memory labels),
   provenance facts with confidence scores traceable to origin, ontology structures.
6. **Formulas**: DAG templates hydrated and poured into the store (beads `bd mol pour`).
7. **Gates** as a first-class use case; loops possibly expressible as a formula partial that
   the store can re-trigger.
8. Query via **SPARQL** (graph query language) — to be evaluated, may be orthogonal.

## Motivation
The operator runs yf-plan / yoshiko-flow on top of beads (Go + Dolt) today. Beads has
proven the DAG-of-issues + formulas + gates model, but its storage (Dolt), its single
"issue" memory app, and its lack of provenance / rules / ontology structure limit it as a
general agent memory. Three prior vault incubators (`ystack/ybeads`, `git-work`, `dagmarch`)
reached **conflicting** storage/query conclusions (redb journal vs git-object-DB + DuckDB;
SPARQL dismissed) and `beads-vs-replacement` was poured to adjudicate but never ran. This
plan replaces unresolved "feelings" with measured experiments against a real core, so a
follow-on build plan starts from decisions rather than open questions.

## Upstream Issues
| Issue | Title | Disposition | Notes | Resolved By |
|-------|-------|-------------|-------|-------------|

## Investigation Findings
_No investigations yet._

### Experiments (pre-investigation checkpoint)

| Exp | Question | Type |
| :-- | :-- | :-- |
| EXP-001 | Prior-art synthesis: what do beads, grite, ybeads (ystack), git-work and dagmarch each say about node/edge/label/attachment model, storage, formulas, gates? Where do they conflict, and which conclusions survive? Produce one reconciled candidate core model (node, edge, label, attachment/external-ref, namespace/tenant). | reading |
| EXP-002 | Storage abstraction: define a `Backend` trait over the EXP-001 model; spike a **sqlite** backend (rusqlite) and a **grite-style git-object** backend (gix); measure create/read/DAG-walk at ~10k nodes; show the same trait serving a central multi-tenant store (namespaces) and a project-local store. | code spike |
| EXP-003 | grite internals: how grite lays memories into git objects/refs, how it merges and syncs, what its CLI surface looks like. What to borrow verbatim vs avoid. | reading |
| EXP-004 | Formulas: port beads' formula semantics (TOML template → vars → hydrate → pour) onto the core; identify what beads' model lacks for pim (partials, re-pour, typed labels). | code spike |
| EXP-005 | Memory apps as config: express issue/epic, rules/guidance and provenance-with-confidence as declarative label sets + operational rules (allowed edges, state transitions, required attributes); validate graph mutations against one such app definition. Decide config format (TOML/KDL/…) vs rule engine (Datalog/crepe/ascent) for the rule layer. | code spike |
| EXP-006 | Gates and loops: model a gate as a node with a resolver (human/auto/test); determine whether a loop is expressible as a formula partial re-poured on a trigger, and what minimal event/trigger hook the store needs. | design + spike |
| EXP-007 | Embedding: napi-rs vs wasm vs CLI-subprocess for pi-durable; pyo3/maturin + pydantic for Python; CLI invocation as a skill from claude/codex/pi. Measure build complexity and API ergonomics. | code spike |
| EXP-008 | DSL survey (research-only): lisp / prolog / datalog / miniKanren-style traversal languages over a memory DAG; could a formula be a "function" and a plan step a "subroutine"; what existing Rust crates (steel, rhai, scryer-prolog, crepe, ascent, cozo) fit. Verdict: go / no-go / defer. | research |
| EXP-009 | Ontology / SPARQL survey (research-only): can OWL/SHACL formalize memory-app label sets and formulas, and SPARQL walk provenance? Evaluate oxigraph (Rust SPARQL) as an export/query layer over the core vs native. Verdict: integral / optional export / orthogonal. | research |

## Approach
_To be determined after scoping and investigation._

### Scoping decisions

| # | Decision | Choice |
| :-- | :-- | :-- |
| S1 | Deliverable | Findings (ADRs) **plus** a thin core crate kept in-repo |
| S2 | Integration targets in scope | CLI from claude/codex/pi; pi-durable embedding; pydantic embedding |
| S3 | Git backend shape | grite-style only (git object store as DB) — beads-style files-in-tree not compared |
| S4 | DSL / ontology / SPARQL | Research-only this plan (survey + verdict); code experiments deferred |
| S5 | Language / tooling | Rust workspace (cargo); Python helpers via `uv` |
| S6 | Task tracking | beads, local-only; one coarse GitHub tracking issue |

### Approach hypothesis

A small core (`pim-core`): typed nodes with label sets, typed edges, attachments as
first-class external references, namespaced by tenant/project; a `Backend` trait with
sqlite and git-object implementations; memory apps as declarative rule bundles validated
at mutation time; formulas as a hydrate-and-pour layer above the backend. SPARQL/ontology
is most likely an **export/query adapter** (RDF projection → oxigraph) rather than the
native store; the DSL question is deferred until the core's traversal API exists.

Prior-vault inputs: `~/Documents/Obsidian/Primary/Incubator/{ystack/ybeads,git-work,
dagmarch,beads-vs-replacement,claim-atlas,context-engineering}`.

## Epics
_To be determined._

## Gates
### Start Gate (mandatory)
- Type: human
- Approvers: operator

## Risks & Mitigations
| # | Risk | Severity | Mitigation |
| :-- | :-- | :-- | :-- |

## Success Criteria
| # | Criterion | Verification | Discharged-by |
| :-- | :-- | :-- | :-- |
