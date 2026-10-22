---
type: Research Artifact
okf_spec: OKF-RESEARCH
---
# Triangulation

Inputs: `artifacts/cluster-*.md` (five clusters, 37 sources), `sources.json`.
Scores computed with `credibility_scorer.py batch --evergreen` (standards and
foundational ontologies are not currency-penalised); expertise/bias inputs
assigned per source as recorded in `sources.json` → `credibility_rationale`.

Scorer caveat: the domain-authority heuristic gives `github.com` and vendor
blogs 30/100 regardless of whether the page is an official project changelog
or a personal post. RT1/RT3/RT4/RT6 (oxigraph and rudof primary docs) and
CW7/LP6/LP7 (project READMEs) therefore score 52–60 ("verify" /
"questionable") although RT1..RT6 are the *authoritative* source for the
facts they are cited for. Where a claim rests on an official project doc
alone, it is cited as single-source rather than discounted.

Confidence scale used below: **high** = 3+ independent sources agree, or a
W3C Recommendation states it; **medium** = 2 sources or 1 Recommendation plus
a corroborating secondary; **low / [insufficient evidence]** = single source.

## F1. OWL restrictions describe inferences; they do not reject data — high

Independent agreement: W3C primer [WC1](sources.md#wc1), SHACL co-editor essay [CW1](sources.md#cw1),
TopQuadrant [CW2](sources.md#cw2), [CW3](sources.md#cw3), [CW5](sources.md#cw5). (CW1..CW5 share a vendor origin; WC1
is independent.)

> "OWL 2 is not a schema language for syntax conformance. ... there is no
> way to enforce that a certain piece of information (like the social
> security number of a person) has to be syntactically present." [WC1](sources.md#wc1)

> "note that a domain (or range) statement is not a constraint on the
> knowledge, but allows a reasoner to infer further knowledge." [WC1](sources.md#wc1)

> "OWL restrictions are not actually data constraints, but rather describe
> inferences to be applied based on them." [CW1](sources.md#cw1)

> "missing a value for a property with a restriction of owl:minCardinality 1
> is not reported as an error by an OWL processor" [CW1](sources.md#cw1)

> "OWL does not make the assumption that different names are names for
> different individuals." [WC1](sources.md#wc1)

Consequence for AppSpec: `required_props`, `kinds`, `label_sets` are
rejection rules (closed-world). They are mis-modelled as OWL restrictions.

## F2. SHACL Core covers AppSpec's static constraints — high

W3C Recommendation [WC2](sources.md#wc2) states each construct; CW1/CW2/CW4 corroborate
the closed-world reading; CW7 is a worked example applying exactly these.

| AppSpec field | SHACL construct | Quote |
|:--|:--|:--|
| allowed kinds | `sh:class` / `sh:targetClass` | "each value node is a SHACL instance of a given type" [WC2](sources.md#wc2) §4.1.1 |
| label sets / status values | `sh:in` | "each value node is a member of a provided SHACL list" [WC2](sources.md#wc2) §4.8.3 |
| required props | `sh:minCount 1` | "If the number of value nodes is less than $minCount, there is a validation result." [WC2](sources.md#wc2) §4.2.1 |
| no undeclared props | `sh:closed true` | "each value node has values only for those properties that have been explicitly enumerated" [WC2](sources.md#wc2) §4.8.1 |
| `cites` → external ref | `sh:nodeKind sh:IRI` (not `sh:class`) | "A SHACL shape may limit itself to stating that the values must be URIs, using sh:nodeKind sh:IRI." [CW1](sources.md#cw1) |
| conformance | `sh:conforms` | "true if and only if the validation did not produce any validation results" [WC2](sources.md#wc2) §3.6.1.1 |

CW7's shapes "require exactly one rfa:currentState from the enumerated
state list per Work Item" [CW7](sources.md#cw7) — the same `sh:minCount 1; sh:maxCount 1;
sh:in (...)` pattern.

## F3. Status *transitions* are outside SHACL Core; SHACL-SPARQL or code — medium

Evidence: absence in [WC2](sources.md#wc2) §4 (no before/after component; recorded in
cluster-w3c-specs), SHACL-SPARQL mechanism [WC2](sources.md#wc2) §5 / [CW6](sources.md#cw6), and two
projects that put transition enforcement in code [CW7](sources.md#cw7), [LP4](sources.md#lp4); issue-tracker
ontologies model states and change-activities, not allowed transitions
[LP3](sources.md#lp3), [LP4](sources.md#lp4).

> "SHACL-SPARQL supports a constraint component that can be used to express
> restrictions based on a SPARQL SELECT query." [WC2](sources.md#wc2) §5

> "SHACL Core processors that do not also support SHACL-SPARQL ignore any
> SHACL-SPARQL constructs such as sh:sparql triples." [WC2](sources.md#wc2) §1.3

> "Runtime relation check — checkAppliedLifecycleTransition in
> work-item-lifecycle observes (production) or enforces (tests) that every
> applied transition is declared." [CW7](sources.md#cw7)

> "Activity stands for every change made to a bug report. This can be, e. g.,
> the change of the status or resolution of a bug report" [LP3](sources.md#lp3)

Nuance: the *declaration* of a transition table is representable (CW7 does
it in OWL/SKOS and validates its completeness with SHACL). What SHACL cannot
do over a single data graph is check that *this* status change is a declared
edge, because the graph holds one state, not a (before, after) pair. A
SHACL-SPARQL constraint could do it if the projection contains both the
journal event (with before/after values) and the transition table — i.e. only
if pim projects its journal, not just its current state. No source
demonstrates that; [insufficient evidence] for feasibility in practice (0
worked examples found).

## F4. Derived facts (readiness from blocking edges) need SHACL-AF rules or SPARQL, both non-Core — medium

> "SHACL rules build on SHACL to form a light-weight RDF vocabulary for the
> exchange of rules that can be used to derive inferred RDF triples from
> existing asserted triples." [WC8](sources.md#wc8)

> "It is inappropriate to cite this document as other than work in
> progress." [WC8] (WG Note status)

> "SHACL can be used to infer arbitrary triples ... or it may even compute the
> sum of the calories of a pizza" [CW1](sources.md#cw1)

Two sources (one W3C Note, one essay by its editor) — medium. The readiness
rule ("ready iff no open blocking predecessor") is a negation-as-failure
rule; SHACL-AF SPARQL rules (`sh:construct` with `FILTER NOT EXISTS`) can
express it; no Rust implementation of SHACL-AF rules was found (rudof docs
mention SHACL Core AST only [RT6](sources.md#rt6)) — [insufficient evidence] on tooling.

## F5. Formula shapes map to P-Plan vocabulary; constraints still need SHACL — medium

> "P-Plan is an OWL2 ontology developed to describe abstract scientific
> workflows as plans and link them to their past executions." [CW8](sources.md#cw8)

> "A p-plan:Plan is a specific type of prov:Plan. It is composed of smaller
> steps (p-plan:Step) that use and produce Variables (p-plan:Variable)."
> [CW8](sources.md#cw8)

> p-plan:correspondsToStep "links a p-plan:Activity to its planned
> p-plan:Step." Characteristics: "functional". [CW8](sources.md#cw8)

Plan/Step/isPreceededBy/correspondsToStep is structurally the
formula/step/needs/poured-bead quadruple. Being OWL it inherits F1: "every
step of kind X has exactly one `needs`" is a SHACL shape on the template
graph, not an OWL axiom. Single ontology source + F1 — medium.

## F6. SPARQL property paths give transitive reach but hide per-hop edges — high

W3C Recommendation [WC3](sources.md#wc3) plus the RDF-star report [WC4](sources.md#wc4) and vendor docs
[EP1](sources.md#ep1), [EP3](sources.md#ep3), [EP4](sources.md#ep4) agree on the mechanics.

> "Variables can not be used as part of the path itself, only the ends."
> [WC3](sources.md#wc3) §9

> "any variables introduced in the equivalent pattern are not part of the
> results ... They are hidden by implicit projection of the results to just
> the variables given in the query." [WC3](sources.md#wc3) §9.3

> "Such connectivity matching does not introduce duplicates (it does not
> incorporate any count of the number of ways the connection can be made)"
> [WC3](sources.md#wc3) §9.4

Consequence: `?e :supports+ :claimX` finds all transitive supporters but
cannot apply `confidence >= 0.7` to *each hop*; a confidence-gated
transitive walk requires either (a) a pre-materialised `:supportsStrong`
predicate for edges meeting the threshold, then `:supportsStrong+`, or (b)
bounded-depth explicit joins. No vendor doc shows per-hop filtering inside
`+`/`*` (absence recorded in cluster-edge-props).

## F7. Edge properties: RDF 1.2 reifiers, not CG quoted triples; oxigraph 0.5 follows RDF 1.2 — high

Agreement: W3C CR [WC5](sources.md#wc5), SPARQL 1.2 WD [WC6](sources.md#wc6), oxigraph changelog [RT1](sources.md#rt1),
Stardog's deprecation notice [EP1](sources.md#ep1), GraphDB's note that CG RDF-star "is not a
Recommendation" [EP5](sources.md#ep5).

> "Compared to RDF 1.1, RDF 1.2 introduces the ability to use an RDF triple as
> a triple term, in the object position of another triple." [WC5](sources.md#wc5)

> "A reifying triple is a triple where the predicate is rdf:reifies and the
> object is a triple term. The subject of that triple is called a reifier"
> [WC5](sources.md#wc5)

> "RDF-star support is now dropped in favor of RDF 1.2. The rdf-star feature
> is not available anymore but triple terms are supported using rdf-12. RDF
> 1.2 does not support triple terms in the subject position anymore." [RT1](sources.md#rt1)

> "SPARQL: fixes evaluation of RDF 1.2 annotation syntax (e.g. SELECT * WHERE
> { ?s ?p ?o {| ?p2 ?o |})." [RT1] (0.5.2)

> "This feature is based on early RDF/SPARQL research proposals and does not
> implement the later RDF 1.2 and SPARQL 1.2 working drafts. It also has
> several known performance problems and is not recommended for new Knowledge
> Graph projects." [EP1](sources.md#ep1)

Contradiction (vendor behaviour): Stardog asserts the annotated edge [EP1](sources.md#ep1);
GraphDB does not [EP3](sources.md#ep3); RDF 1.2 makes assertion explicit via the reifier
[WC5](sources.md#wc5). Resolution for pim: emit the asserted edge and the reifying triple
explicitly — never rely on store defaults.

Edge identity: RDF-star "collapses edges with the same label between a given
pair of vertices" [EP4](sources.md#ep4); pim's first-class edges carry their own identity, so
the projection should mint one reifier IRI per pim edge id (RDF 1.2 permits
"the reifiers (rather than the triple terms) ... used in further statements"
[WC5](sources.md#wc5)). Single-source on the collapse point [EP4](sources.md#ep4) — flagged in the
synthesis.

## F8. PROV-O qualified pattern is the Recommendation-track way to annotate a relation; no `supports`/`confidence` terms — high (for the vocabulary), absence (for the terms)

> "The Qualification Pattern restates an unqualified influence relation by
> using an intermediate class that represents the influence between two
> resources. This new instance, in turn, can be annotated with additional
> descriptions" [WC7](sources.md#wc7) §3.3

> "Consuming applications should recognize both qualified and unqualified
> forms, and treat the qualified form as implying the unqualified form."
> [WC7](sources.md#wc7) §3.3

Absence: no `supports`, `refutes`, or `confidence` term in PROV-O (searched
§4 cross-reference). Mapping: `claim`→`prov:Entity`,
`evidence`→`prov:Entity`, `supports`→`prov:wasDerivedFrom` qualified by a
`prov:Derivation` carrying `pim:confidence`; `cites`→`prov:wasAttributedTo`
or `prov:hadPrimarySource` is *not* confirmed by a source — [uncited] mapping
choice, to be marked as design proposal not finding.

## F9. oxigraph 0.5 as in-memory projection: feasible, API confirmed; no footprint numbers — medium

> `Store::new()`: "New in-memory Store without RocksDB." [RT2](sources.md#rt2)

> "Oxigraph implements the following specifications: SPARQL Query, SPARQL
> Update, and SPARQL Federated Query." / "nearly fully conformant with the
> latest recommendations (1.1 ...) with preliminary support for 1.2 RDF and
> SPARQL drafts." [RT3](sources.md#rt3)

> "measured: oxigraph README shows Store::new() + SparqlEvaluator::new() —
> yes, it works as an in-process query layer over an exported projection
> loaded from Turtle/N-Quads." [LP2](sources.md#lp2)

> "Oxigraph is in heavy development and SPARQL query evaluation has not been
> optimized yet." [RT3](sources.md#rt3)

> "This function is atomic, quite slow and memory hungry. To get much better
> performances, you might want to use the bulk_loader." [RT2](sources.md#rt2)
> (`load_from_reader`)

> "In the in-memory storage, read isolation is implemented using the MVCC
> approach. However, concurrent writes are not supported yet" [RT4](sources.md#rt4)

Absence: no bytes-per-quad or load-rate figure for the in-memory store in
any oxigraph source (README, CHANGELOG, docs.rs, wiki) — [insufficient
evidence] for sizing; must be measured in a code experiment.

Rebuild-from-journal vs native store: pim's journal-is-truth makes the
in-memory store a disposable cache; `Store::open` (RocksDB) would be a second
persistent copy. Sources establish the API split [RT2](sources.md#rt2) and the exp-003
recommendation [LP2](sources.md#lp2); no source compares the two for a journal-rebuilt
projection — the trade-off is reasoning, not finding.

## F10. rudof `shacl_validation`: Rust, MIT/Apache, native in-memory engine, SHACL-SPARQL via feature; no oxigraph backend; coverage table absent — medium

> "shacl_validation max 0.2.12 updated 2026-04-22 downloads 47626 | license
> MIT OR Apache-2.0" [RT5](sources.md#rt5)

> "Native — designed for in-memory graphs. Constraints are evaluated with Rust
> logic. When the sparql Cargo feature is enabled, inline sh:sparql
> (SHACL-SPARQL) constraints are routed to the SPARQL execution path" [RT7](sources.md#rt7)

> "--backend <BACKEND> RDF data backend selection: memory | qlever |
> endpoint=<URL_OR_NAME>" [RT8](sources.md#rt8)

> "shacl_validation / shacl_ast (rudof) ... SHACL core validator, Rust lib +
> Python bindings" [LP2](sources.md#lp2)

Absences: no oxigraph backend documented [RT7](sources.md#rt7), [RT8](sources.md#rt8); no SHACL Core
coverage/conformance table in README or docs.rs [RT6](sources.md#rt6), [RT7](sources.md#rt7); crate naming
in flux (`shacl` 0.3.10 vs `shacl_validation` 0.2.12) [RT7](sources.md#rt7), [RT5](sources.md#rt5).
Integration path: serialize the projection to Turtle and validate with rudof's
own in-memory graph, or expose oxigraph as an endpoint.

## F11. Protégé is an OWL 2 editor, not a config-file workflow — medium

> "Protégé Desktop is a standalone ontology editor with full support for OWL 2
> and direct connections to description logic reasoners like HermiT and
> Pellet." [RT9](sources.md#rt9)

> "the mapping to OWL is based on heuristics and is lossy, because not all
> SHACL features have an equivalent construct in OWL." [CW5](sources.md#cw5)

Absence: no SHACL editing or TOML import on the Protégé software page [RT9](sources.md#rt9).
Given F1/F2 (AppSpec is SHACL-shaped), Protégé edits the *less* suitable
formalism, and the round-trip TOML→OWL→TOML is lossy by CW5's own statement
about the SHACL→OWL direction. Two sources — medium.

## F12. No MIT-compatible Rust OWL reasoning stack — low (single local source)

> "horned-owl | 4.0.0 | ... | LGPL-3.0 | ... | OWL parsing/model;
> dynamic-link constraint under MIT; no reasoning" / "whelk ... OWL EL
> reasoner; 16 downloads; research-grade" [LP2](sources.md#lp2)

Single-source [LP2] (measured locally, not re-verified here) —
[insufficient evidence]; treat as a flag for the build plan.

## F13. Prior "SPARQL is the wrong shape / overkill" claim — unsupported prior

> "oxigraph — RDF/SPARQL store. Wrong shape; SPARQL is overkill for our DAG."
> [LP1](sources.md#lp1)

The note gives no query, test, or criterion; it is `status: draft` and marks
its neighbouring claim `[verify]` [LP1](sources.md#lp1). F6 and F7 show the shape question
is specific: transitive reach is native (`+`), per-hop edge-property
filtering is not, and edge properties need RDF 1.2 reification. "Overkill" is
not evaluable from sources; "wrong shape" is partly right (edge props) and
partly wrong (transitive walks). Replace the prior with F6/F7.

## F14. Agent-memory projects keep a native model and project to RDF/OWL/SHACL as export — medium (pattern across three low-tier sources)

> "Storage engine — ... SQLite, Turso/libSQL, Postgres, an RDF store.
> Swappable behind one adapter interface." [LP5](sources.md#lp5)

> "Every fact is a reified edge carrying a metadata bundle: ... confidence ...
> each ... with ... a maps-to anchor to an established standard (PROV-O /
> SPDX / DOAP / Dublin Core)." [LP6](sources.md#lp6)

> "generated outward as lossy projections — OWL, SHACL, JSON-LD, schema.org"
> [LP7](sources.md#lp7)

Three independent projects (all `questionable` tier individually) converge
on "native truth + RDF export". Each is single-author/vendor; the convergence
is the finding, and it matches pim's journal-is-truth stance.

## Contradictions log

| # | Claim A | Claim B | Status |
|:-:|:--|:--|:--|
| 1 | Stardog: annotated edges are asserted [EP1](sources.md#ep1) | GraphDB: embedded triples are references only [EP3](sources.md#ep3) | Resolved by RDF 1.2 explicit reifier [WC5](sources.md#wc5); pim emits both triples |
| 2 | CHANGELOG latest 0.5.7 (2026-04-19) [RT1](sources.md#rt1) | crates.io latest 0.5.12 (2026-10-18) [RT5](sources.md#rt5), [LP2](sources.md#lp2) | Fetched CHANGELOG copy was stale/truncated; 0.5.8–0.5.12 unreviewed |
| 3 | dagmarch: SPARQL "wrong shape" [LP1](sources.md#lp1) | exp-003: oxigraph projection "works" [LP2](sources.md#lp2) | Prior vs measurement; see F13 |
| 4 | rudof crate is `shacl_validation` 0.2.12 [RT5](sources.md#rt5), [LP2](sources.md#lp2) | docs.rs documents `shacl` 0.3.10 with the validator API [RT7](sources.md#rt7) | Unresolved naming; flag for build plan |

## Bias in source selection

All five SHACL-vs-OWL comparison sources are TopQuadrant or Knublauch
(SHACL co-editor). No OWL-first rebuttal was retrieved. F1 is nevertheless
anchored on the W3C primer's own words [WC1](sources.md#wc1), which is independent.
