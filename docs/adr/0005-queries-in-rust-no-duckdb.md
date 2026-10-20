# ADR 0005: Queries run in Rust over the in-memory projection; DuckDB is dropped; SPARQL stays a research question

**Status:** accepted
**Date:** 2026-10-20
**Plan:** plan-001-james-dixson-c3af0a (Issue 1.3)

## Context

Once the journal is truth (ADR 0001) the question is what answers reads. The reviewed notes
offered four different engines:

- **git-work**: project the op-log into **DuckDB** and query with SQL recursive CTEs; "no
  separate graph-traversal DSL".
- **ybeads**: a cache (redb default, sqlite opt-in, in-memory) behind a structured Rust `Query`
  struct, with a string DSL deferred; it had earlier considered and **dropped DuckDB** as a
  large C++ dependency.
- **dagmarch**: a petgraph-backed graph with a typed Rust query builder as the canonical API,
  a DSL later; it judged oxigraph the "wrong shape" and SPARQL "overkill".
- **claim-atlas**: hybrid graph + embedding + BM25, store undecided.

pim's stated requirements include SPARQL ("to be evaluated, may be orthogonal", plan
objective 8) and a possible lisp/prolog-style DSL. The plan scopes both as research-only
(S4). Meanwhile the first two backends are sqlite and git objects, so any query engine
that is backend-specific would have to be built twice.

## Decision

Queries execute in Rust over the in-memory `Projection`. No analytical database is embedded.

- **Projection is the query surface.** `Projection` holds nodes by id with `edges_out`,
  an `edges_in` index, labels, props and refs; `Store::get`, `Store::nodes(ns)`,
  `Projection::edges_in/out`, `find_edge` and `would_cycle` are the first query primitives.
  Graph walks (readiness, DAG depth, blocked-by chains) are Rust functions over this
  structure; a structured `Query` value (filters on `ns`, `kind`, `labels`, `status`,
  `props`, edge type, depth) is the API the CLI and bindings call. The 5-deep DAG walk in
  Issue 2.6 is the benchmark for this choice.
- **Backends persist; they do not answer graph queries.** The sqlite backend stores the
  journal and may keep an index for point reads and namespace enumeration; the git backend
  stores chunks and snapshots. Neither is the query engine, so both shapes behave the same
  and the core stays front-end-free and synchronous (exp-001 §4).
- **DuckDB is dropped.** ybeads' measured reason is adopted verbatim: a large C++ dependency
  that fights the all-Rust story, for analytical workloads pim does not have. The pure-Rust
  stack exp-003 found viable (gix + rusqlite bundled + redb) has no analytical column store
  in it and does not need one.
- **SPARQL / oxigraph is a research question, not a rejection.** exp-003 measured that
  oxigraph's in-memory `Store::new()` plus `SparqlEvaluator` works as an in-process query
  layer over an *exported* projection (Turtle / N-Quads). Issue 7.2 must evaluate one concrete
  provenance query over an oxigraph projection of the `provenance.toml` app and return an
  *integral / optional-export / orthogonal* verdict, recorded in ADR 0011. Until then SPARQL
  is neither accepted nor rejected, and nothing in this ADR precludes an export path.
- **dagmarch's "wrong shape" is recorded, not adopted.** It is one project's judgment, made
  without a measurement over pim's data; it goes into the Epic 7 inputs as a hypothesis to
  test, not as a decision.
- **String query DSL deferred.** As in ybeads (SPEC.md:637) and git-work (no DSL), no string
  query language is defined this plan. The lisp / prolog / Datalog DSL question is Issue 7.1
  and is about rules and execution as much as queries; it is out of scope here.

## Consequences

- Query performance is bounded by in-memory graph size; the 10k-node / 20k-edge benchmark in
  Issue 2.6 is the measurement that confirms or revisits this. If a store outgrows memory, the
  fallback is a sqlite index for filtering before loading a subgraph — still Rust, still over
  the projection, and still not DuckDB.
- Build stays pure Rust for every binding target (CLI, napi, pyo3); wasm loses only gix, not
  the query layer.
- Full-text and embedding search (claim-atlas' hybrid) are not addressed. They would sit next
  to the projection as additional indexes, not replace it; nothing is decided about them.
- Issue 7.2 inherits an obligation: it must produce a measurement (even on paper) before the
  SPARQL requirement is dropped — risk R8 in the plan.
- Two backends share one query implementation, so query behaviour cannot drift between
  deployment shapes.

## Evidence

| Claim | Source | Quote |
| :-- | :-- | :-- |
| ybeads dropped DuckDB | [exp-001 §2 Query cache engine](../plans/plan-001-james-dixson-c3af0a/findings/exp-001-prior-art-synthesis.md) line 36 | "ybeads dropped DuckDB (**measured** SPEC.md:552 'DuckDB is dropped … large C++ dependency that fights the all-Rust story')." |
| Recommendation: queries in Rust over an in-memory view | [exp-001 §2 Query cache engine](../plans/plan-001-james-dixson-c3af0a/findings/exp-001-prior-art-synthesis.md) line 36 | "**Recommend**: queries run in Rust over an in-memory petgraph view (ybeads §7.6); the persistent backend only persists the journal and optionally a snapshot. **Inferred**, corroborated by dagmarch research.md:123 (typed Rust builder canonical) and ybeads SPEC.md:539-541." |
| git-work: DuckDB projection, SQL CTEs, no DSL | [exp-001 §1 Journal and Query rows](../plans/plan-001-james-dixson-c3af0a/findings/exp-001-prior-art-synthesis.md) lines 29, 31 | "**DuckDB** projection, regenerable, no daemon — GUARDRAIL.md:29-36, 65-70"; "SQL recursive CTEs; 'no separate graph-traversal DSL' — GUARDRAIL.md:69" |
| dagmarch: typed builder canonical; oxigraph "wrong shape" | [exp-001 §1 Query row](../plans/plan-001-james-dixson-c3af0a/findings/exp-001-prior-art-synthesis.md) line 31 | "typed Rust builder canonical; DSL later; **oxigraph 'wrong shape; SPARQL is overkill'** — research.md:98, 123" |
| SPARQL / DSL left open, not decided | [exp-001 §2 SPARQL / DSL](../plans/plan-001-james-dixson-c3af0a/findings/exp-001-prior-art-synthesis.md) line 43 | "dagmarch: SPARQL 'wrong shape' (research.md:98) … ybeads deferred string DSL (SPEC.md:637); git-work 'no DSL, SQL CTEs' (GUARDRAIL.md:69) … No note evaluated prolog/lisp as a *query* DSL. Leave open as instructed." |
| Record SPARQL/DSL as deferred, do not decide | [exp-001 Recommendations](../plans/plan-001-james-dixson-c3af0a/findings/exp-001-prior-art-synthesis.md) line 101 | "Record SPARQL/Datalog/lisp-prolog DSL as a deferred question citing dagmarch research.md:98,119 and ybeads SPEC.md:637; do not decide." |
| Core is front-end-free and synchronous | [exp-001 §4](../plans/plan-001-james-dixson-c3af0a/findings/exp-001-prior-art-synthesis.md) line 80 | "Core front-end-free, synchronous API, no `println!`, `Result` everywhere (SPEC.md:55-86; ARCHITECTURE D-7)." |
| oxigraph works in-memory over an exported projection | [exp-003 §6](../plans/plan-001-james-dixson-c3af0a/findings/exp-003-crate-landscape.md) line 80 | "**measured:** oxigraph README shows `Store::new()` + `SparqlEvaluator::new()` — yes, it works as an in-process query layer over an exported projection loaded from Turtle/N-Quads." |
| Pure-Rust stack viable without an analytical DB | [exp-003 Implications](../plans/plan-001-james-dixson-c3af0a/findings/exp-003-crate-landscape.md) line 100 | "Pure-Rust stack (gix + rusqlite bundled + redb) is viable for every binding target except wasm, where gix drops out and SQLite needs `sqlite-wasm-rs`." |
| oxigraph as the RDF default, over an export | [exp-003 Recommendations](../plans/plan-001-james-dixson-c3af0a/findings/exp-003-crate-landscape.md) line 115 | "oxigraph 0.5 in-memory Store over an exported projection; shacl_validation 0.2 for shapes" |
| Plan: dagmarch recorded, not accepted; Epic 7 owns the verdict | [plan Approach table](../plans/plan-001-james-dixson-c3af0a/plan.md) line 104; [Issue 7.2](../plans/plan-001-james-dixson-c3af0a/plan.md) line 187 | "DSL and ontology/SPARQL are research-only (S4); oxigraph projection is the hypothesis to test later … (dagmarch 'wrong shape' is recorded, not accepted)"; "evaluate one concrete provenance query over an oxigraph projection … with an integral / optional-export / orthogonal verdict" |
| Implemented query primitives | `crates/pim-core/src/merge.rs` (`Projection::get/nodes/edges_in/edges_out/find_edge/would_cycle`), `crates/pim-core/src/store.rs` (`Store::get`, `Store::nodes(ns)`) | In-memory `Projection` is the only read path in the core crate. |
