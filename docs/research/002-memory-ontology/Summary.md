---
type: Research Report
okf_spec: OKF-RESEARCH
idx: '002'
topic: memory-ontology
created: '2026-10-20'
status: packaged
---
# Memory ontology: OWL / SHACL for AppSpec and formula shapes; SPARQL over an oxigraph projection for provenance

**Research project:** 002-memory-ontology · **Phase:** packaged · **Date:** 2026-10-20

Research 002 — technical report for the follow-on pim build plan. Evidence:
40 sources in five clusters (`sources.md`); findings F1–F14 in
`artifacts/triangulation.md`. Citation trust levels follow the triangulator
rubric; claims resting on one source are marked "Single-source claim".

The pim facts used throughout — a DAG of nodes with open `kind`, labels and
props; first-class edges with props; a journal of operations as truth; the
AppSpec TOML (`kinds`, `label_sets`, `edge_types` with `blocking`,
`transitions`, `required_props`) validated inside `Store::apply`; and
`provenance.toml` (claim/source/evidence; `confidence: f32` required on
`supports`/`refutes`; `cites` to an `ExternalRef`) — are taken from the plan
that defines them [LP8](sources.md#lp8), not from external sources.

## Executive summary

An AppSpec's static rules — allowed kinds, label sets, required props,
closed property lists — are closed-world rejection rules, and SHACL Core
expresses each of them directly (`sh:class`, `sh:in`, `sh:minCount`,
`sh:closed`) [WC2](sources.md#wc2). OWL does not: the OWL 2 Primer states that "there is no
way to enforce that a certain piece of information ... has to be
syntactically present" and that a domain statement "is not a constraint on
the knowledge, but allows a reasoner to infer further knowledge" [WC1](sources.md#wc1). The
two things an AppSpec needs beyond static shape — a status *transition*
relation and derived readiness from blocking edges — fall outside SHACL
Core: transitions need SHACL-SPARQL over a graph that contains both before and
after states, and derivations need SHACL-AF rules, which are a Working Group
Note "inappropriate to cite ... as other than work in progress" [WC8](sources.md#wc8). The
one worked example of a lifecycle state machine found puts transition
enforcement in application code, not in SHACL [CW7](sources.md#cw7).

SPARQL can walk provenance. Transitive reach is native (`pim:supports+`),
edge properties such as `confidence` are expressible in oxigraph 0.5 through
the RDF 1.2 reifier pattern (`rdf:reifies` + triple term, or the `{| |}`
annotation shorthand), and aggregation over the result is standard SPARQL 1.1
[WC3](sources.md#wc3), [WC5](sources.md#wc5), [RT1](sources.md#rt1). The concrete limit is per-hop filtering: in a
`+`/`*` path "variables introduced in the equivalent pattern are not part of
the results" [WC3](sources.md#wc3), so "every hop ≥ 0.7" cannot be stated inside the path
and must be pre-materialised as a derived predicate at projection time. The
query in §2 is written against that convention. oxigraph's in-memory
`Store::new()` is a confirmed in-process SPARQL layer [RT2](sources.md#rt2), [LP2](sources.md#lp2); no
source gives a bytes-per-quad or load-rate figure, so sizing is a code
experiment, not a finding.

**Verdict: optional-export.** pim's AppSpec validator stays the authority at
`apply`; an RDF 1.2 projection rebuilt from the journal, with SHACL shapes
*generated from* the AppSpec and a PROV-O / P-Plan vocabulary mapping, is a
plausible optional surface for interoperability and ad-hoc provenance
queries (no source shows a consumer that needs the export; three show
projects shipping one). It should not be integral — pim's core semantics (transitions,
readiness, edge identity) are not expressible in the Recommendation-track
subset — and it is not orthogonal, because the mapping is clean and three
independent agent-memory projects converge on exactly this native-truth-plus-
RDF-export pattern [LP5](sources.md#lp5), [LP6](sources.md#lp6), [LP7](sources.md#lp7). Reasoning in the Verdict section.

## 1. Can OWL and/or SHACL formalise an AppSpec and formula shapes?

### 1.1 OWL: wrong tool for validation

> "OWL 2 is not a schema language for syntax conformance. Unlike XML, OWL 2
> does not provide elaborate means to prescribe how a document should be
> structured syntactically. In particular, there is no way to enforce that a
> certain piece of information (like the social security number of a person)
> has to be syntactically present." [WC1](sources.md#wc1)

> "If some fact is not present in a database, it is usually considered false
> (the so-called closed-world assumption) whereas in the case of an OWL 2
> document it may simply be missing (but possibly true), following the
> open-world assumption." [WC1](sources.md#wc1)

> "OWL does not make the assumption that different names are names for
> different individuals." [WC1](sources.md#wc1)

The practical consequence, from the SHACL spec's co-editor:

> "assuming there is an owl:maxCardinality 1 restriction stating that a person
> can only have 1 value for ex:hasFather and there is an instance of
> ex:Person that has two ex:hasFather values, then an OWL processor will
> assume that these two values must in fact represent the same real-world
> entity, just with different URIs." [CW1](sources.md#cw1)

> "missing a value for a property with a restriction of owl:minCardinality 1
> is not reported as an error by an OWL processor, because more data may
> appear at any time to satisfy that restriction under the Open-World
> Assumption." [CW1](sources.md#cw1)

So `required_props` modelled as `owl:minCardinality 1` would never reject a
node, and two `cites` targets under `owl:maxCardinality 1` would be inferred
`owl:sameAs` rather than flagged. Every comparison source agrees [CW1](sources.md#cw1),
[CW2](sources.md#cw2), [CW3](sources.md#cw3), [CW5](sources.md#cw5); note all four share a TopQuadrant origin, but the
primer's own text [WC1](sources.md#wc1) is independent and sufficient. OWL remains useful as
*vocabulary* (classes and property declarations for interoperability) — see
PROV-O and P-Plan in §4.

The OWL-first answer to this is the integrity-constraint (IC) line of work,
which keeps OWL syntax but switches the ABox semantics to closed-world
checking:

> "Schema statements in OWL are interpreted quite differently from analogous
> statements in relational databases. If these statements are meant to be
> interpreted as integrity constraints (ICs), OWL's interpretation may seem
> confusing and/or inappropriate. Therefore, we propose an extension of OWL
> with ICs that captures the intuition behind ICs in relational databases."
> [CW9](sources.md#cw9)

> "For data (ABox) reasoning, these axioms do not derive new information;
> instead, they are interpreted as checks." [CW9](sources.md#cw9)

That line was productised as Stardog ICV, whose current documentation now
writes the constraints in SHACL rather than OWL:

> "These constraints are written in SHACL (Shape Constraint Language)."
> [CW10](sources.md#cw10)

So the one credible OWL-first validation approach found confirms the
conclusion rather than contradicting it: OWL-as-constraints required a
non-standard semantics [CW9](sources.md#cw9), and its main implementer moved to SHACL
[CW10](sources.md#cw10). Gap-fill search used: "OWL integrity constraints closed world
validation Stardog ICV Motik Horrocks Sattler OWL IC" (exa, 4 results).

Tooling caveat for a Rust project: the only Rust OWL model crate is LGPL and
has no reasoning; the one reasoner is EL-profile and research-grade.
Single-source claim [LP2](sources.md#lp2) `[uncertain — not re-verified here]`.

### 1.2 SHACL Core: covers the static AppSpec

> "This document defines the SHACL Shapes Constraint Language, a language for
> validating RDF graphs against a set of conditions." [WC2](sources.md#wc2)

| AppSpec field | SHACL Core | Spec text |
|:--|:--|:--|
| `kinds` (allowed node kinds) | `sh:targetClass` + `sh:class` | "each value node is a SHACL instance of a given type" [WC2](sources.md#wc2) |
| `label_sets`, status values | `sh:in` | "each value node is a member of a provided SHACL list" [WC2](sources.md#wc2) |
| `required_props` per kind/label | `sh:minCount 1` (+ `sh:datatype`) | "If the number of value nodes is less than $minCount, there is a validation result." [WC2](sources.md#wc2) |
| no undeclared props | `sh:closed true` + `sh:ignoredProperties` | "each value node has values only for those properties that have been explicitly enumerated" [WC2](sources.md#wc2) |
| `edge_types` with typed endpoints | property shape with `sh:class` on the object | as above [WC2](sources.md#wc2) |
| `cites` → external URL/path | `sh:nodeKind sh:IRI` (not `sh:class`) | "A SHACL shape may limit itself to stating that the values must be URIs, using sh:nodeKind sh:IRI." [CW1](sources.md#cw1) |
| required edge prop (`confidence`) | shape on the reifier node, `sh:minCount 1; sh:datatype xsd:decimal` | reifier "can be the subject or object of other triples" [WC5](sources.md#wc5) |
| pass/fail | `sh:conforms` | "true if and only if the validation did not produce any validation results" [WC2](sources.md#wc2) |

On paper, `provenance.toml` as shapes (RDF 1.2 Turtle; the reifier carries
the edge props):

```turtle
@prefix rdf: <http://www.w3.org/1999/02/22-rdf-syntax-ns#> .
@prefix sh:  <http://www.w3.org/ns/shacl#> .
@prefix xsd: <http://www.w3.org/2001/XMLSchema#> .
@prefix pim: <https://pim.dev/ns#> .

pim:ClaimShape a sh:NodeShape ; sh:targetClass pim:Claim ;
  sh:closed true ; sh:ignoredProperties ( rdf:type pim:label ) ;
  # properties with their own sh:property shape are permitted under sh:closed
  sh:property [ sh:path pim:status ; sh:minCount 1 ; sh:maxCount 1 ;
                sh:in ( "open" "accepted" "rejected" ) ] .

pim:SupportsEdgeShape a sh:NodeShape ; sh:targetClass pim:SupportsEdge ;
  # one reifier per pim edge id; props live here
  sh:property [ sh:path pim:confidence ; sh:minCount 1 ; sh:maxCount 1 ;
                sh:datatype xsd:decimal ;
                # value-range components (SHACL Core §4.3); not quoted in this report
                sh:minInclusive 0 ; sh:maxInclusive 1 ] .

pim:CitesShape a sh:PropertyShape ; sh:targetClass pim:Evidence ;
  sh:path pim:cites ; sh:nodeKind sh:IRI .
```

A worked example applies the same constructs to a work-item lifecycle:

> "Closed-world validation (SHACL) — shapes.ttl requires exactly one
> rfa:currentState from the enumerated state list per Work Item, complete
> transitions (one from-step, to-step, guard, and reason code each)" [CW7](sources.md#cw7)

### 1.3 Limits: state machines, readiness, cardinality over edge props

**Status transitions.** SHACL Core's constraint components (cardinality,
value type, value range, string, property pair, logical, shape-based, other)
contain nothing that relates a current value to a previous one — absence
recorded against the full §4 component list [WC2](sources.md#wc2). The in-family route is
SHACL-SPARQL:

> "SHACL-SPARQL supports a constraint component that can be used to express
> restrictions based on a SPARQL SELECT query." [WC2](sources.md#wc2)

> "SHACL Core processors that do not also support SHACL-SPARQL ignore any
> SHACL-SPARQL constructs such as sh:sparql triples." [WC2](sources.md#wc2)

A SHACL-SPARQL constraint can only check a transition if the data graph holds
the (before, after) pair — i.e. if pim projects journal events, not just
current state. No worked example of that was found; the one lifecycle project
retrieved declares the transition table in OWL/SKOS, validates its
completeness with SHACL, and enforces applied transitions in code:

> "Runtime relation check — checkAppliedLifecycleTransition in
> work-item-lifecycle observes (production) or enforces (tests) that every
> applied transition is declared." [CW7](sources.md#cw7)

Issue-tracker ontologies from the literature model states and
change-activities, never the allowed-transition relation:

> "we consider a bug report to be a task from a work flow. Therefore, Issue
> is a subclass of wf:Task" / "Activity stands for every change made to a bug
> report. This can be, e. g., the change of the status" [LP3](sources.md#lp3)

> "The transformation layer handles data validation and transformation. This
> includes ... validating them based on application restrictions" [LP4](sources.md#lp4)

**Readiness and other derived facts** ("ready iff no open blocking
predecessor") need rules:

> "SHACL rules build on SHACL to form a light-weight RDF vocabulary for the
> exchange of rules that can be used to derive inferred RDF triples from
> existing asserted triples." [WC8](sources.md#wc8)

> "This document was published by the RDF Data Shapes Working Group as a
> First Public Working Group Note." ... "It is inappropriate to cite this
> document as other than work in progress." [WC8](sources.md#wc8)

No Rust implementation of SHACL-AF rules was found. Search scope: the rudof
README, which names a "SHACL core Abstract syntax" only [RT6](sources.md#rt6); the
`shacl_validation` and `shacl` docs.rs crate roots [RT7](sources.md#rt7); and the rudof CLI
reference [RT8](sources.md#rt8). No crates.io-wide search for "SHACL-AF" or "sh:rule" was
run. `[gap — no evidence of SHACL-AF tooling in Rust within that scope]`

**Cardinality over edge props.** Per-edge cardinality is fine once the edge is
a reifier node (the shape above). What collapses is edge *identity*: an
RDF-star mapping "collapses edges with the same label between a given pair of
vertices" [EP4](sources.md#ep4) — Single-source claim. pim's first-class edges have identity
independent of (subject, type, object), so the projection must mint one
reifier IRI per pim edge id; RDF 1.2 expects exactly that:

> "It is expected that the reifiers (rather than the triple terms) will be
> used in further statements." [WC5](sources.md#wc5)

**Closed-world vs open-world.** SHACL is explicit about treating the data
graph as complete; the spec's own terminology section reads "if there is no
rule to make some situation true in this document then the situation is
false" [WC2](sources.md#wc2), and it does not require inference: "full RDFS inferencing is
not required" [WC2](sources.md#wc2). OWL is the opposite by design [WC1](sources.md#wc1). There is no
conflict to resolve — use SHACL for AppSpec, OWL (if at all) for vocabulary.
Converting between them is lossy even in a vendor's own tooling:

> "the mapping to OWL is based on heuristics and is lossy, because not all
> SHACL features have an equivalent construct in OWL." [CW5](sources.md#cw5)

### 1.4 Formula shapes (DAG templates with typed steps)

P-Plan is an existing OWL 2 vocabulary with the formula/pour structure:

> "P-Plan is an OWL2 ontology developed to describe abstract scientific
> workflows as plans and link them to their past executions." [CW8](sources.md#cw8)

> "A p-plan:Plan is a specific type of prov:Plan. It is composed of smaller
> steps (p-plan:Step) that use and produce Variables (p-plan:Variable)."
> [CW8](sources.md#cw8)

> p-plan:isPreceededBy "links a p-plan:Step to the p-plan:Step preceeding
> it." Characteristics: "transitive" [CW8](sources.md#cw8)

> p-plan:correspondsToStep "links a p-plan:Activity to its planned
> p-plan:Step." Characteristics: "functional" [CW8](sources.md#cw8)

Mapping: formula → `p-plan:Plan`; step → `p-plan:Step` with `isPreceededBy`
for `needs`; poured bead → `p-plan:Activity correspondsToStep`. Being OWL, it
inherits §1.1: "a gate step has exactly one approver" is a SHACL shape over
the template graph, not a P-Plan axiom. Single ontology source; the pattern
is corroborated only structurally by the lifecycle example [CW7](sources.md#cw7).

## 2. Can SPARQL walk provenance? One concrete query

### 2.1 Projection convention (from the journal)

For each pim `supports` edge `e` from evidence `ev` to claim `cl` with
`confidence c`, emit three things: the asserted edge, a reifier named by the
pim edge id, and — at projection time, with the threshold as a parameter — a
derived predicate for edges that clear it. The RDF 1.2 reifier form is what
oxigraph 0.5 implements:

> "A reifying triple is a triple where the predicate is rdf:reifies and the
> object is a triple term. The subject of that triple is called a reifier,
> and it can be the subject or object of other triples." [WC5](sources.md#wc5)

> "RDF-star support is now dropped in favor of RDF 1.2. The rdf-star feature
> is not available anymore but triple terms are supported using rdf-12. RDF
> 1.2 does not support triple terms in the subject position anymore." [RT1](sources.md#rt1)

```turtle
pim:ev-17  pim:supports  pim:claim-X .
pim:edge-e1  rdf:reifies  <<( pim:ev-17 pim:supports pim:claim-X )>> ;
             a pim:SupportsEdge ; pim:confidence 0.82 .
pim:ev-17  pim:supportsStrong  pim:claim-X .     # derived: confidence >= 0.7
pim:ev-17  pim:cites  <https://example.org/paper.pdf> .
```

Emit the asserted edge explicitly: vendors disagree on whether annotating an
edge asserts it — Stardog: "they are implicitly added to the graph as soon as
their properties are added" [EP1](sources.md#ep1); GraphDB: "GraphDB will not explicitly
assert the referenced statement by an embedded triple!" [EP3](sources.md#ep3).

### 2.2 The query

"All evidence transitively supporting claim X where every hop has
confidence ≥ 0.7, with the confidence of the evidence's on-chain hop and
its cited sources." Written in SPARQL 1.2 Working Draft syntax [WC6](sources.md#wc6);
oxigraph 0.5 supports triple terms and the `{| |}` annotation form behind
`rdf-12`/`sparql-12` [RT1](sources.md#rt1) — whether its parser accepts the exact
`<<( ... )>>` nested-pattern spelling below is `[uncertain — not shown in any
oxigraph source; verify in the code experiment]`:

```sparql
PREFIX pim: <https://pim.dev/ns#>
PREFIX rdf: <http://www.w3.org/1999/02/22-rdf-syntax-ns#>
PREFIX xsd: <http://www.w3.org/2001/XMLSchema#>

SELECT ?evidence ?next ?conf
       (COUNT(DISTINCT ?ref) AS ?nRefs)
       (GROUP_CONCAT(DISTINCT STR(?ref); separator=" ") AS ?refs)
WHERE {
  BIND(pim:claim-X AS ?claim)

  # (a) transitive reach; every hop already cleared the threshold at
  #     projection time (pim:supportsStrong is derived from pim:confidence)
  ?evidence pim:supportsStrong+ ?claim .
  ?evidence a pim:Evidence .

  # (b) the on-chain hop leaving ?evidence, with its edge property via the
  #     RDF 1.2 reifier; ?next is constrained to lie on a strong chain to X
  ?evidence pim:supports ?next .
  ?next pim:supportsStrong* ?claim .
  ?edge rdf:reifies <<( ?evidence pim:supports ?next )>> ;
        pim:confidence ?conf .
  FILTER(?conf >= 0.7)

  # (c) exclude evidence that directly refutes X (direct hop only — see §2.3)
  FILTER NOT EXISTS { ?evidence pim:refutes ?claim }

  # (d) cited external references (URL or path IRIs)
  OPTIONAL { ?evidence pim:cites ?ref }
}
GROUP BY ?evidence ?next ?conf
ORDER BY DESC(?conf)
```

The same hop could be written with the annotation shorthand
`?evidence pim:supports ?next {| pim:confidence ?conf |}`, which oxigraph
evaluates since 0.5.2: "SPARQL: fixes evaluation of RDF 1.2 annotation syntax
(e.g. SELECT * WHERE { ?s ?p ?o {| ?p2 ?o |})" [RT1](sources.md#rt1).

### 2.3 Expressibility assessment

| Need | Expressible? | Basis |
|:--|:-:|:--|
| Transitive reach to claim X | yes, native | `elt+`: "connects the subject and object of the path by one or more matches of elt" [WC3](sources.md#wc3); cycle-safe: "matching cycles does not lead to undefined or infinite results" [WC3](sources.md#wc3) |
| Per-hop `confidence ≥ 0.7` *inside* `+` | **no** | "Variables can not be used as part of the path itself, only the ends." / hidden intermediates "are not part of the results" [WC3](sources.md#wc3); no vendor doc shows per-hop filtering in a path (absence, cluster edge-props) |
| Workaround: derived `supportsStrong` predicate | yes, at projection time or via SHACL-AF `sh:construct` rule | "SPARQL rules must have exactly one value for the property sh:construct." [WC8](sources.md#wc8) |
| Edge property on a single hop | yes (oxigraph ≥ 0.5, `rdf-12`/`sparql-12`) | reifier + triple term [WC5](sources.md#wc5); "<<( ... )>>" nested pattern [WC6](sources.md#wc6); oxigraph changelog [RT1](sources.md#rt1) |
| One reifier per pim edge id (edge identity) | yes | "reifiers ... used in further statements" [WC5](sources.md#wc5); bare quoted triples collapse parallel edges [EP4](sources.md#ep4) — single-source |
| Aggregation (count/concat/min of confidence) | yes | "COUNT, SUM, MIN, MAX, AVG, GROUP_CONCAT, and SAMPLE" [WC3](sources.md#wc3) |
| "Net support" (sum/min of confidence along each path) | **no** in SPARQL; needs application code or iterative CONSTRUCT | path arithmetic has no construct; counts are explicitly not path-counts: "does not incorporate any count of the number of ways the connection can be made" [WC3](sources.md#wc3) |
| `refutes` as negative evidence | partial: `FILTER NOT EXISTS` on direct refutation of X only | SPARQL 1.1 negation [WC3](sources.md#wc3); excluding refutation of intermediate nodes on the chain hits the same per-hop limit |
| Stability of syntax | **caveat**: SPARQL 1.2 is a Working Draft | "inappropriate to cite this document as other than a work in progress" [WC6](sources.md#wc6); RDF 1.2 CR "not expected to advance to Recommendation any earlier than 05 May 2026" [WC5](sources.md#wc5) |

Net: the query is expressible once the projection pre-computes the
threshold predicate. Confidence-weighted path scoring is not a SPARQL
problem; it belongs in pim's Rust query layer. The prior "SPARQL is the wrong
shape" [LP1](sources.md#lp1) is therefore half right (edge props and per-hop filters) and
half wrong (transitive walks and aggregation are native) — see §4.3.

## 3. oxigraph 0.5 and rudof shacl_validation; Protégé

### 3.1 oxigraph as an in-memory projection rebuilt from the journal

> `Store::new()`: "New in-memory Store without RocksDB." / `Store::open`:
> "Opens a read-write Store and creates it if it does not exist yet." [RT2](sources.md#rt2)

> "Oxigraph implements the following specifications: SPARQL Query, SPARQL
> Update, and SPARQL Federated Query. Turtle, TriG, N-Triples, N-Quads,
> RDF/XML and JSON-LD ..." / "nearly fully conformant with the latest
> recommendations (1.1 for RDF, SPARQL and JSON-LD) with preliminary support
> for 1.2 RDF and SPARQL drafts." [RT3](sources.md#rt3)

> "measured: oxigraph README shows Store::new() + SparqlEvaluator::new() —
> yes, it works as an in-process query layer over an exported projection
> loaded from Turtle/N-Quads." [LP2](sources.md#lp2)

Facts for the build plan:

- Version/licence: "oxigraph max 0.5.12 updated 2026-10-18 ... license MIT OR
  Apache-2.0 msrv 1.87" [RT5](sources.md#rt5); agrees with [LP2](sources.md#lp2). The CHANGELOG copy
  fetched ends at 0.5.7 [RT1](sources.md#rt1); 0.5.8–0.5.12 are unreviewed `[gap]`.
- RDF 1.2 / SPARQL 1.2 are feature-gated: "hidden behind the rdf-12 or
  sparql-12 features" [RT1](sources.md#rt1).
- In-memory engine: "stores all quads in a hash set ... each quad is also
  annotated with 4 pointers" [RT4](sources.md#rt4); "concurrent writes are not supported
  yet, only a single write transaction is allowed at any time" [RT4](sources.md#rt4);
  MVCC reads [RT4](sources.md#rt4). Caveat: the wiki states "The current answers target the
  upcoming v0.4 version" [RT4](sources.md#rt4); the 0.5 engine may differ in detail. A
  0.3-era changelog entry records a build for "wasm32-wasi with the basic
  in-memory backend but without RocksDB" [RT1](sources.md#rt1) — historical; current wasm
  target support not re-verified.
- Loading: `load_from_reader` is "atomic, quite slow and memory hungry. To
  get much better performances, you might want to use the bulk_loader"
  [RT2](sources.md#rt2); transactions keep "the complete set of changes into memory, do not
  use them to load tens of millions of triples" [RT2](sources.md#rt2).
- Maturity: "Oxigraph is in heavy development and SPARQL query evaluation
  has not been optimized yet." [RT3](sources.md#rt3)
- **No footprint or load-rate number exists in any oxigraph source**
  (README, CHANGELOG, docs.rs, wiki) — the only sizing statement is the term
  encoding, "a type byte ... and a value composed of at most 32 bytes"
  [RT4](sources.md#rt4). `[gap — memory footprint and bulk-load speed must be measured]`

Projection vs native store: `Store::new()` is a disposable cache rebuilt from
the journal, which matches pim's journal-is-truth stance; `Store::open`
(RocksDB, eleven key-value tables, "nine tables for different quad orders"
[RT4](sources.md#rt4)) would be a second persistent copy with its own write path and "Only
one read-write Store can exist at the same time" [RT2](sources.md#rt2). No source compares
the two for a journal-rebuilt projection; the recommendation to use the
in-memory store over an exported projection is the local finding's [LP2](sources.md#lp2)
and is consistent with every oxigraph fact above.

### 3.2 rudof `shacl_validation`

> "shacl_validation max 0.2.12 updated 2026-04-22 downloads 47626 | license
> MIT OR Apache-2.0" [RT5](sources.md#rt5)

> "The code can be used as a Rust library but it also contains a binary called
> rudof which can be used as an RDF playground." / "as well as Python
> bindings." [RT6](sources.md#rt6)

> "Native — designed for in-memory graphs. Constraints are evaluated with Rust
> logic. When the sparql Cargo feature is enabled, inline sh:sparql
> (SHACL-SPARQL) constraints are routed to the SPARQL execution path so that
> in-memory validation validates them as well." [RT7](sources.md#rt7)

> "Sparql — designed for validating against a remote SPARQL endpoint. Every
> constraint is translated to SPARQL queries (SELECT/ASK)." [RT7](sources.md#rt7)

> CLI: "--backend <BACKEND> RDF data backend selection: memory | qlever |
> endpoint=<URL_OR_NAME>" [RT8](sources.md#rt8); "--recursion-semantics <MODE> ... [possible
> values: none, cautious, brave]" [RT8](sources.md#rt8)

What it offers pim: a MIT/Apache Rust SHACL Core validator with SHACL-SPARQL
behind a feature, so the `sh:sparql` transition check of §1.3 is runnable.
What is missing: no oxigraph backend is documented — backends are `memory`,
`qlever`, and a SPARQL `endpoint` [RT8](sources.md#rt8) — so validating the projection means
serialising it to Turtle for rudof's own graph or exposing oxigraph as an
endpoint; no SHACL Core coverage table in the README or docs.rs [RT6](sources.md#rt6),
[RT7](sources.md#rt7); and the crate layout is in flux — crates.io's `shacl_validation` is
0.2.12 while docs.rs documents a `shacl` crate at 0.3.10 carrying the
validator API [RT7](sources.md#rt7), [RT5](sources.md#rt5), with the README warning "The use of versions
between 0.2.19 and 0.3.0 (inclusive) is discouraged" [RT6](sources.md#rt6). `[uncertain —
which crate name is the supported entry point]`

### 3.3 Protégé for a config-file-driven AppSpec

> "Protégé is available as a desktop application and as a web-based editor.
> Both are free, open source, and support the OWL 2 Web Ontology Language."
> [RT9](sources.md#rt9)

> "Protégé Desktop is a standalone ontology editor with full support for OWL 2
> and direct connections to description logic reasoners like HermiT and
> Pellet." [RT9](sources.md#rt9)

Protégé edits OWL 2; the software page lists no SHACL editing and no
config-file import (absence, [RT9](sources.md#rt9)). Since the AppSpec is SHACL-shaped
(§1.2) and SHACL↔OWL conversion is "lossy" even in a vendor's tooling
[CW5](sources.md#cw5), a TOML→OWL→Protégé→TOML loop would lose exactly the constraints that
matter. Protégé is suitable only for authoring the *vocabulary* layer
(class/property IRIs for the export) if an operator wants a GUI for it. This
rests on two sources.

## 4. Secondary questions

### 4.1 PROV-O as the provenance vocabulary

> "The PROV Ontology (PROV-O) expresses the PROV Data Model [PROV-DM] using
> the OWL2 Web Ontology Language (OWL2)" [WC7](sources.md#wc7)

> prov:Entity: "An entity is a physical, digital, conceptual, or other kind of
> thing with some fixed aspects; entities may be real or imaginary." [WC7](sources.md#wc7)

> prov:wasDerivedFrom: "A derivation is a transformation of an entity into
> another, an update of an entity resulting in a new one, or the construction
> of a new entity based on a pre-existing entity." [WC7](sources.md#wc7)

> "The Qualification Pattern restates an unqualified influence relation by
> using an intermediate class that represents the influence between two
> resources. This new instance, in turn, can be annotated with additional
> descriptions of the influence" [WC7](sources.md#wc7)

PROV-O has no `supports`, `refutes` or `confidence` term (absence; searched
the §4 cross-reference). A mapping that stays inside PROV-O: `claim`,
`evidence`, `source` → `prov:Entity` subclasses; `supports` →
`prov:wasDerivedFrom` with a qualified `prov:Derivation` carrying
`pim:confidence`; `cites` → `prov:hadPrimarySource` `[uncited — term not in
the quoted PROV-O extracts]`. The qualified pattern is
PROV-O's native equivalent of an edge property, and "Consuming applications
should recognize both qualified and unqualified forms" [WC7](sources.md#wc7) — the same
"emit both" rule as §2.1. `refutes` has no PROV-O counterpart; it stays a
`pim:` term. Mapping choices beyond the quoted definitions are design
proposals, not findings.

### 4.2 Existing agent-memory and issue-tracker ontologies

Issue trackers: EvoOnt's bug ontology model (2008) and the ALM iStack
ontology (2014) exist; both model status as state classes and status changes
as activities, and do validation in adapter code [LP3](sources.md#lp3), [LP4](sources.md#lp4) — §1.3. No
transition relation in either.

Agent memory: no ontology with W3C or academic standing was found. Three 2026
projects — OpenOntology [LP5](sources.md#lp5), claimgraph [LP6](sources.md#lp6), GMEOW [LP7](sources.md#lp7) — all tier-4
sources individually, converge on one architecture:

> "Storage engine — Where those objects happen to live — SQLite, Turso/libSQL,
> Postgres, an RDF store. Swappable behind one adapter interface." [LP5](sources.md#lp5)

> "Every fact is a reified edge carrying a metadata bundle: valid time +
> transaction time, confidence, epistemic class ..., source type, scope, and
> provenance (episode)." [LP6](sources.md#lp6)

> "generated outward as lossy projections — OWL, SHACL, JSON-LD, schema.org"
> / "Flat JSON / Pydantic / MCP tools are the front door (no one learns RDF);
> reasoned RDF is the engine room." [LP7](sources.md#lp7)

Each keeps a native model as truth and projects to RDF/PROV-O/OWL/SHACL; two
of three reify every fact with a confidence — pim's `supports` edge shape.
The convergence, not any single project, is the evidence.

### 4.3 The dagmarch prior: "SPARQL is the wrong shape / overkill"

The note, quoted in full at the cited line:

> "oxigraph — RDF/SPARQL store. Wrong shape; SPARQL is overkill for our DAG."
> [LP1](sources.md#lp1)

The note is `status: draft`, marks its neighbouring indradb claim `[verify]`,
and its query-language table does not list SPARQL among the options
evaluated [LP1](sources.md#lp1). It is a prior, not a measurement. The plan's own later
finding reads the opposite way: "yes, it works as an in-process query layer
over an exported projection" [LP2](sources.md#lp2). §2.3 replaces both with specifics:
transitive reach and aggregation are native; per-hop edge-property filtering
and path arithmetic are not; edge properties require the RDF 1.2 reifier
pattern and oxigraph's `rdf-12` feature.

### 4.4 exp-003 §6 (local finding)

> "6 RDF | oxigraph 0.5 in-memory Store over an exported projection;
> shacl_validation 0.2 for shapes | sophia for trait-level RDF; avoid
> horned-owl under MIT; whelk if EL reasoning needed | measured" [LP2](sources.md#lp2)

Consistent with every web source above on versions and licences [RT5](sources.md#rt5),
[RT6](sources.md#rt6); this report adds the RDF 1.2 (not RDF-star) requirement, the absence
of an oxigraph backend in rudof, and the SHACL Core limits.

## Verdict

**Role of OWL/SHACL/SPARQL in pim's follow-on build plan: optional-export.**

![pim core stays authoritative; RDF 1.2 projection, generated SHACL shapes and PROV-O/P-Plan mapping form an optional export; transitions, readiness, per-hop path filters and OWL validation stay out](diagrams/projection-architecture.png)

Not **integral**, because the two things pim's `apply` must enforce that go
beyond static shape are not in the Recommendation-track subset: status
transitions (SHACL Core has no before/after component; SHACL-SPARQL would
need the journal projected [WC2](sources.md#wc2)) and derived readiness from blocking edges
(SHACL-AF rules are a WG Note "inappropriate to cite ... as other than work
in progress" [WC8](sources.md#wc8), with no Rust implementation found in the scope stated in
§1.3). The edge-property substrate the projection depends on is itself not
yet settled: the RDF 1.2 reifier is a CR "not expected to advance to
Recommendation any earlier than 05 May 2026" [WC5](sources.md#wc5) and is feature-gated in
oxigraph [RT1](sources.md#rt1). Making the `apply`-time validator depend on a SHACL engine
would add a second, in-flux dependency (crate naming [RT5](sources.md#rt5), [RT7](sources.md#rt7)) and a
serialisation hop (no oxigraph backend in rudof [RT8](sources.md#rt8)) on the hot path, while
OWL adds nothing to validation at all [WC1](sources.md#wc1), [CW1](sources.md#cw1), [CW9](sources.md#cw9). The single
lifecycle example found keeps enforcement in code [CW7](sources.md#cw7), and Stardog's own
OWL-IC line ended in SHACL [CW10](sources.md#cw10). (Edge identity is *not* a reason: the
reifier-per-edge convention in §2.1 resolves the collapse noted in [EP4](sources.md#ep4).)

Not **orthogonal**, because the mapping is clean and the value is concrete:
AppSpec's static rules translate one-to-one to SHACL Core [WC2](sources.md#wc2) — §1.2, so
shapes can be *generated* from the TOML and validated with a MIT/Apache Rust
crate [RT7](sources.md#rt7); the provenance query of §2 is expressible on oxigraph 0.5 with
one projection-time derived predicate [WC3](sources.md#wc3), [RT1](sources.md#rt1); PROV-O and P-Plan give
standard vocabulary for `provenance.toml` and formulas [WC7](sources.md#wc7), [CW8](sources.md#cw8); and
three independent agent-memory projects already ship native-truth plus
RDF/PROV-O export as the interoperability surface [LP5](sources.md#lp5), [LP6](sources.md#lp6), [LP7](sources.md#lp7).

What the build plan should therefore include, defer, or drop:

- **Include (optional feature flag):** an RDF 1.2 projection rebuilt from the
  journal into `Store::new()` (one reifier IRI per pim edge; asserted edge
  emitted explicitly; threshold-derived predicates as projection parameters);
  a SHACL-shapes generator from AppSpec TOML (static rules only); a PROV-O /
  P-Plan vocabulary mapping document. Code experiment required before
  commitment: in-memory footprint and rebuild time per 10⁵ journal events
  `[gap — no published figures]`.
- **Defer:** SHACL-SPARQL transition checks over a journal-event projection
  (feasible on paper, zero worked examples [CW6](sources.md#cw6), [CW7](sources.md#cw7)); SHACL-AF rules
  (no Rust tooling found).
- **Drop:** OWL as a validation layer; Protégé as an AppSpec authoring
  workflow [RT9](sources.md#rt9), [CW5](sources.md#cw5); the unqualified "SPARQL is the wrong shape" prior
  [LP1](sources.md#lp1).

## Evidence gaps and unanswered items

- oxigraph in-memory bytes-per-quad and bulk-load rate: no source
  `[gap — measure]`.
- oxigraph 0.5.8–0.5.12 changelog entries: not in the fetched copy `[gap]`.
- rudof SHACL Core conformance coverage: no table published `[gap]`.
- An OWL-first rebuttal to the SHACL-vs-OWL comparison: not retrieved; the
  comparison sources share a TopQuadrant origin, mitigated by anchoring F1 on
  the W3C primer [WC1](sources.md#wc1).
- Horned-owl/whelk licence and maturity: single local source [LP2](sources.md#lp2).
- Query-syntax items for the code experiment: whether oxigraph 0.5.x parses
  the `<<( ... )>>` nested triple pattern as written in §2.2, and whether
  `?next pim:supportsStrong* ?claim` with a zero-length match behaves as
  intended on oxigraph's path evaluator (§2.2 (b)).
- Scope of the two absence claims relied on in the Verdict (no Rust SHACL-AF; no
  oxigraph backend in rudof): one README, two docs.rs roots, one CLI page —
  not a crates.io-wide search.

## Sources

Credibility scores from `credibility_scorer.py` (evergreen mode); the
scorer's domain heuristic rates github.com and vendor docs at 30/100
authority regardless of officialness, which depresses RT1..RT8 and project
READMEs. It is also status-blind on w3.org: WC4 (CG report, "not a W3C
Standard"), WC5 (CR snapshot), WC6 (Working Draft) and WC8 (WG Note)
score 90 like the four Recommendations; the body text treats them as
unsettled, the numbers below do not. CW9, CW10 and LP8 were added at
refine and scored by hand on the same rubric. Full entries in `sources.md`.

- [90/100] W3C OWL Working Group, "OWL 2 Web Ontology Language Primer", 2012 [WC1](sources.md#wc1)
- [90/100] W3C RDF Data Shapes WG, "Shapes Constraint Language (SHACL)", 2017 [WC2](sources.md#wc2)
- [90/100] W3C SPARQL WG, "SPARQL 1.1 Query Language", 2013 [WC3](sources.md#wc3)
- [90/100] W3C RDF-DEV CG, "RDF-star and SPARQL-star" Final Report, 2021 [WC4](sources.md#wc4)
- [90/100] W3C RDF & SPARQL WG, "RDF 1.2 Concepts" CR Snapshot, 2026 [WC5](sources.md#wc5)
- [90/100] W3C RDF & SPARQL WG, "SPARQL 1.2 Query Language" WD, 2026-10-08 [WC6](sources.md#wc6)
- [90/100] W3C Provenance WG, "PROV-O", 2013 [WC7](sources.md#wc7)
- [90/100] W3C RDF Data Shapes WG, "SHACL Advanced Features" WG Note, 2017 [WC8](sources.md#wc8)
- [60/100] H. Knublauch, "SHACL and OWL Compared", spinrdf.org, 2017 [CW1](sources.md#cw1)
- [56/100] TopQuadrant, "What Is SHACL?", 2025 [CW2](sources.md#cw2) — questionable — corroborated by WC1, CW1
- [52/100] I. Polikoff, "Why I Don't Use OWL Anymore", 2020 [CW3](sources.md#cw3) — questionable — corroborated
- [52/100] I. Polikoff, "Why I Use SHACL For Defining Ontology Models", 2020 [CW4](sources.md#cw4) — questionable — corroborated
- [77/100] TopQuadrant, "Export Ontology as OWL File", TQ docs [CW5](sources.md#cw5)
- [68/100] W3C Data Shapes WG, "SHACL 1.2 SPARQL-Related Features" ED [CW6](sources.md#cw6)
- [60/100] B. de Boer, ready-for-agent `ontology/README.md`, 2026 [CW7](sources.md#cw7)
- [68/100] D. Garijo, Y. Gil, "The P-Plan Ontology", 2013 [CW8](sources.md#cw8)
- [85/100] B. Motik, I. Horrocks, U. Sattler, "Adding Integrity Constraints to OWL", 2007 [CW9](sources.md#cw9)
- [77/100] Stardog docs, "Data Quality Constraints (ICV)" [CW10](sources.md#cw10)
- [60/100] oxigraph CHANGELOG.md (to 0.5.7) [RT1](sources.md#rt1)
- [77/100] docs.rs, `oxigraph::store::Store` 0.5 [RT2](sources.md#rt2)
- [60/100] oxigraph README.md [RT3](sources.md#rt3)
- [60/100] oxigraph wiki, "Architecture" [RT4](sources.md#rt4)
- [55/100] crates.io API metadata, oxigraph / shacl_validation, 2026-10-20 [RT5](sources.md#rt5) — questionable — machine-read registry data; corroborated by LP2
- [60/100] rudof README.md [RT6](sources.md#rt6)
- [77/100] docs.rs, `shacl` crate (rudof), `ShaclValidationMode` [RT7](sources.md#rt7)
- [60/100] rudof CLI docs, `validate` / `shacl` [RT8](sources.md#rt8)
- [82/100] Stanford CBMR, "Protégé — Software" [RT9](sources.md#rt9)
- [77/100] Stardog docs, "Edge Properties" [EP1](sources.md#ep1)
- [56/100] Stardog blog, "Property Graphs meet Stardog", 2020 [EP2](sources.md#ep2) — questionable — corroborated by EP1
- [60/100] Ontotext, GraphDB 11.x "RDF-star and SPARQL-star" [EP3](sources.md#ep3)
- [68/100] S. Khayatbashi, S. Ferrada, O. Hartig, "Converting Property Graphs to RDF: A Preliminary Study of the Practical Impact of Different Mappings", GRADES-NDA 2022 [EP4](sources.md#ep4)
- [60/100] Ontotext, GraphDB 11.5 "W3C specifications" [EP5](sources.md#ep5)
- [56/100] J. Dixson, dagmarch research.md §2.4 (local, draft), 2026-04-30 [LP1](sources.md#lp1) — questionable — cited as a prior, not as evidence
- [60/100] J. Dixson, exp-003 crate landscape §6 (local, measured), 2026-10-20 [LP2](sources.md#lp2)
- [60/100] J. Dixson, plan-001 `plan.md` Issues 1.2 / 3.1 / 3.2 (local, definitional), 2026-10-20 [LP8](sources.md#lp8)
- [68/100] J. Tappolet, EvoOnt / UZH thesis, 2012 [LP3](sources.md#lp3)
- [64/100] N. Mihindukulasooriya et al., "LDP adapter for Bugzilla", ISWC 2014 demo [LP4](sources.md#lp4)
- [51/100] LogicSRC, "OpenOntology" 0.1 Draft [LP5](sources.md#lp5) — questionable — pattern evidence only
- [56/100] K. Howe, claimgraph README [LP6](sources.md#lp6) — questionable — pattern evidence only
- [52/100] Blackcat Informatics, GMEOW README [LP7](sources.md#lp7) — questionable — pattern evidence only
