---
type: Research Artifact
okf_spec: OKF-RESEARCH
---
# Cluster: local-prior (LP)

Method: direct read of two local files (operator's prior notes and findings)
plus two exa searches (issue-tracker ontologies; agent-memory ontologies with
claims/evidence/confidence). Retrieved 2026-10-20. Seven sources: LP1 …
LP7 (see `sources-local-prior.json`).

## LP1 — dagmarch research note (local, 2026-04-30, status: draft)

The prior "wrong shape" claim, quoted in full as it appears (§2.4, line 98):

> "oxigraph — RDF/SPARQL store. Wrong shape; SPARQL is overkill for our DAG."
> [LP1](sources.md#lp1)

Its surrounding context (§2.4, lines 95–99):

> "indradb — graph DB in Rust, pluggable storage. Less actively developed
> [verify]." / "terminusdb-store — versioned triple store. Interesting for
> the Dolt-equivalent 'merge' story but probably too heavy." [LP1](sources.md#lp1)

The note's query-language table (§3) does not list SPARQL as an option at
all; the options considered are programmatic walks, GraphQL, Cypher,
Datalog (CozoScript), a custom DSL, and GraphQL over a fixed schema. Its
tentative split:

> "ship a typed Rust query builder API as the canonical interface (covers 90%
> of cases: ready(), blocked_by(id), downstream_of(id),
> nodes_matching(predicate)). Layer an optional text DSL later — and if we go
> cozo, that DSL is CozoScript for free." [LP1](sources.md#lp1)

Observation: the "wrong shape / overkill" line is a one-sentence judgement
with no evaluation behind it in the note — no query was written, no feature
was tested; the note itself is tagged `status: draft` and marks a neighbouring
claim `[verify]`. It is a prior, not evidence. [LP1](sources.md#lp1)

## LP2 — exp-003 crate landscape §6 (local, 2026-10-20, measured)

> "oxigraph (+oxrdf, spargebra, oxrdfio) | 0.5.12 | 2026-10-18 | 2.0k /
> 2026-10-18 | MIT OR Apache-2.0 | 1.87 | SPARQL 1.1 Query/Update/Federated;
> Store::new() is in-memory, Store::open RocksDB; RDF 1.2 behind feature"
> [LP2](sources.md#lp2)

> "shacl_validation / shacl_ast (rudof) | 0.2.12 / 0.2.9 | 2026-04-22 | 131 /
> 2026-10-20 | MIT OR Apache-2.0 | – | SHACL core validator, Rust lib +
> Python bindings; the rudof crate name (0.1.12, 2024) is the old umbrella"
> [LP2](sources.md#lp2)

> "horned-owl | 4.0.0 | 2026-09-17 | 109 / 2026-10-19 | LGPL-3.0 | 1.88 | OWL
> parsing/model; dynamic-link constraint under MIT; no reasoning" [LP2](sources.md#lp2)

> "whelk (INCATools/whelk-rs) | 0.2.0 | 2026-08-24 | 23 / 2026-06-29 | MIT OR
> Apache-2.0 | 1.85 | OWL EL reasoner; 16 downloads; research-grade" [LP2](sources.md#lp2)

> "measured: oxigraph README shows Store::new() + SparqlEvaluator::new() —
> yes, it works as an in-process query layer over an exported projection
> loaded from Turtle/N-Quads." [LP2](sources.md#lp2)

> Recommendation row: "6 RDF | oxigraph 0.5 in-memory Store over an exported
> projection; shacl_validation 0.2 for shapes | sophia for trait-level RDF;
> avoid horned-owl under MIT; whelk if EL reasoning needed | measured" [LP2](sources.md#lp2)

Note: LP2's oxigraph version (0.5.12) agrees with the crates.io read in
cluster-rust-tooling [RT5](sources.md#rt5); its "SHACL core validator" description of
shacl_validation is consistent with the rudof README [RT6](sources.md#rt6). The horned-owl
LGPL flag is relevant to question 1: there is no MIT-compatible Rust OWL
library with reasoning; the only reasoner (whelk) is EL-profile and
research-grade. [LP2](sources.md#lp2)

## Issue-tracker ontologies

> "EvoOnt is a set of software ontologies and data exchange format based on
> OWL. It provides the means to store all elements necessary for software
> analyses including the software design itself as well as its release and
> bug-tracking information." [LP3] (EvoOnt project page, same authors)

> "Our bug ontology model (bom) ... is inspired by the bug-tracking system
> Bugzilla. Issue is the main class for specifying bug reports. As stated
> above, we consider a bug report to be a task from a work flow. Therefore,
> Issue is a subclass of wf:Task defined in the workflow ontology." [LP3](sources.md#lp3)

> "an issue (bug report) is a wf:Task which can have a wf:NonTerminalState
> (still processing) or a wf:Terminal-State (fixed / closed bug). This idea
> is adopted from the baetle project." [LP3](sources.md#lp3)

> "Activity stands for every change made to a bug report. This can be, e. g.,
> the change of the status or resolution of a bug report or the current state
> of the bug." [LP3](sources.md#lp3)

> BOM vocabulary: "a blocker denotes an issue which needs to be fixed in
> order to fix dependant defects." [LP3] (bom/ vocabulary page)

> "The ALM iStack ontology is generic so that it can be used with other issue
> trackers (e.g., JIRA, Redmine); thus there is an impedance mismatch between
> the ontology and the Bugzilla native model which is managed by the
> adapter." [LP4](sources.md#lp4)

> "The transformation layer handles data validation and transformation. This
> includes extracting information from RDF data, validating them based on
> application restrictions, and mapping them to the Bugzilla model." [LP4](sources.md#lp4)

Reading: both issue-tracker ontologies (EvoOnt BOM 2008, ALM iStack 2014)
model status as a *class* of state (terminal / non-terminal) and the status
change as an *Activity* — neither encodes the allowed-transition relation in
OWL, and LP4 does validation "based on application restrictions" in the
adapter code. [LP3](sources.md#lp3), [LP4](sources.md#lp4)

## Agent-memory ontologies with claims / evidence / confidence

> "Define the things in a domain, connect them with typed claims, preserve
> where each fact came from, and let agents query or propose changes through
> governed interfaces." [LP5](sources.md#lp5)

> "Status: 0.1 Draft. ... it maps to JSON-LD and PROV-O rather than replacing
> them." [LP5](sources.md#lp5)

> "confidence: 0.94 # metadata, never permission" / "status: asserted #
> asserted | proposed | disputed # retracted | superseded | derived" [LP5](sources.md#lp5)

> "Storage engine — Where those objects happen to live — SQLite, Turso/libSQL,
> Postgres, an RDF store. Swappable behind one adapter interface." [LP5](sources.md#lp5)

> "Every fact is a reified edge carrying a metadata bundle: valid time +
> transaction time, confidence, epistemic class (observation / commitment /
> preference), source type, scope, and provenance (episode)." [LP6](sources.md#lp6)

> "23 curated core/* predicates across four categories (structural,
> procedural, decision, provenance), each a first-class queryable row in the
> same store with object-kind, cardinality, default epistemic class, and a
> maps-to anchor to an established standard (PROV-O / SPDX / DOAP / Dublin
> Core)." [LP6](sources.md#lp6)

> "GMEOW is RDF 1.2 / RDF*-first (Principles 2-3): statement-level metadata —
> provenance, confidence, temporal scope — is authored once as native RDF 1.2
> / RDF* content" [LP7](sources.md#lp7)

> "the OWL 2 axiom-annotation form (owl:Axiom + owl:annotatedSource/Property/
> Target) — the generated, reasoning-lossless downcast that the OWL 2 DL
> reasoners GMEOW gates on actually consume. The OWL form is the downgrade for
> legacy tooling" [LP7](sources.md#lp7)

> "Authored once, then projected and linked widely. Every fact is stated once
> across GMEOW's self-contained slices and generated outward as lossy
> projections — OWL, SHACL, JSON-LD, schema.org" [LP7](sources.md#lp7)

> "Friendly front, rigorous engine. Flat JSON / Pydantic / MCP tools are the
> front door (no one learns RDF); reasoned RDF is the engine room." [LP7](sources.md#lp7)

Pattern across LP5, LP6, LP7 (three independent 2026 projects): each
keeps a non-RDF native model (JSON Schema / SQLite rows / DSL slices) as the
source of truth and *projects* to RDF, PROV-O, OWL or SHACL as an export —
none makes OWL/SHACL the authoritative schema. LP6 and LP7 both reify every
fact with a confidence — the same shape as pim's `supports`/`refutes` edge
with `confidence`. [LP5](sources.md#lp5), [LP6](sources.md#lp6), [LP7] (all tier-4 sources; the pattern,
not any single claim, is the finding.)

## Absence findings

- No published ontology for *agent memory* with W3C or academic standing was
  found; the three hits are 2026 open-source projects or a vendor draft.
- No issue-tracker ontology found that encodes a status *transition
  relation* (allowed from→to pairs) in OWL or SHACL; EvoOnt and ALM iStack
  model state classes and change activities only. [LP3](sources.md#lp3), [LP4](sources.md#lp4)
