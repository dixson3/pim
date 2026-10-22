---
type: Research Artifact
okf_spec: OKF-RESEARCH
---
# Cluster: edge-props (EP)

Method: exa web search (Stardog edge properties; GraphDB RDF-star; RDF-star
vs reification comparison). Retrieved 2026-10-20. Five sources: EP1 … EP5
(see `sources-edge-props.json`).

## Stardog: edge properties are an RDF-star-era feature, now discouraged

> "Stardog 7.1+ supports extensions to the RDF data model and SPARQL query
> engine to store and query properties of RDF statements (edges in the RDF
> graph, thus the name 'edge properties'). Edge properties allow the user to
> attach specific information to RDF statements by using them as subjects in
> other RDF statements." [EP1](sources.md#ep1)

> "This feature is based on early RDF/SPARQL research proposals and does not
> implement the later RDF 1.2 and SPARQL 1.2 working drafts. It also has
> several known performance problems and is not recommended for new Knowledge
> Graph projects. The decision for a long-term RDF 1.2 and SPARQL 1.2 support
> will be made once the standardization process has finished." [EP1](sources.md#ep1)

> "Only subjects of RDF triples can be triples (not also predicates or
> objects as in the original RDF* proposal). Nested edge properties are not
> allowed." [EP1](sources.md#ep1)

> "Asserting Edges: ... In Stardog, similarly to the Property Graph Model,
> they are implicitly added to the graph as soon as their properties are
> added." [EP1](sources.md#ep1)

> "Cascading Deletes: The consequence of asserting edges is that edge
> properties are deleted in a cascading fashion when edges themselves are
> deleted." [EP1](sources.md#ep1)

> "Edge properties require the use of the abort on conflict write strategy"
> [EP1](sources.md#ep1)

Query shape (the form a confidence filter takes in Stardog):

> `SELECT ?emp ?year { BIND(<< ?emp a :Engineer >> as ?edge) ?edge :since
> ?year . }` [EP1](sources.md#ep1)

> "This syntax works well most of the time but various Turtle shortcuts such
> as implicit bnodes ([]), predicate lists (;), and object lists (,) cannot be
> used inside the << >> patterns. This makes the syntax more verbose" [EP2](sources.md#ep2)

Stardog's example annotates an edge with a probability — the same shape as
pim's `confidence`:

> `:Alice :worksFor {:role :CEO ; :since 2010 ; :probability 0.8 ; :source
> <http://example.com/news>} :ACME` [EP2](sources.md#ep2)

## GraphDB: embedded triples are references, not assertions

> "RDF-star (formerly RDF*) is an extension of the RDF 1.1 standard that
> proposes a more efficient reification serialization syntax. The main
> advantages of this representation include reduced document size that
> increases the efficiency of data exchange, as well as shorter SPARQL queries
> for improved comprehensibility." [EP3](sources.md#ep3)

> "The embedded triples, like the blank nodes, may take a subject and object
> position only, and their meaning is aligned to the semantics of the standard
> reification" [EP3](sources.md#ep3)

> "GraphDB will not explicitly assert the referenced statement by an embedded
> triple! Every embedded triple acts as a new RDF type, which means only a
> reference to a statement." [EP3](sources.md#ep3)

> "To avoid any parsing of the embedded triple, GraphDB introduces multiple
> new SPARQL functions: ... rdf:isTriple ... rdf:subject ... rdf:predicate ...
> rdf:object ... rdf:Statement" [EP3](sources.md#ep3)

> "While this Community Group Report is currently the most official W3C
> document about RDF-star and SPARQL-star, it is not a Recommendation, or
> official W3C standard. Its contents will be incorporated into the eventual
> 1.2 updates to the RDF and SPARQL Recommendations." [EP5](sources.md#ep5)

Contradiction across vendors: Stardog asserts the edge when a property is
attached [EP1](sources.md#ep1); GraphDB does not [EP3](sources.md#ep3); the CG report allows either ("the
same triple MAY be both quoted and asserted" — cluster-w3c-specs WC4). A pim
projection must therefore emit the asserted edge *and* its annotation
explicitly rather than rely on store behaviour. [EP1](sources.md#ep1), [EP3](sources.md#ep3)

## Measured: RDF-star vs reification size and query cost

> "In terms of size, the original LPG version of this dataset consists of
> 559,600 vertices and 674,102 edges. When converting it using any of the two
> RDF-based approaches, we obtain an RDF graph consisting of 9,678,501
> triples. In contrast, applying the RDF-star-based mapping results in an
> RDF-star graph with 8,261,110 triples." [EP4](sources.md#ep4)

> "Q7 obtains vertex and edge properties, such that the source vertex has name
> 'THE BEARER', the edge has property end-date with value '11-APR-2014' and
> the target vertex has property status with value 'active' ... The aim of
> this query is to measure the impact of filtering by edge property values."
> [EP4](sources.md#ep4)

> "In general, it can be seen that GraphDB outperforms both Stardog and Neo4j
> for the majority of the queries. Neo4j performs better than GraphDB and
> Stardog in some specific cases." [EP4](sources.md#ep4)

> "For the RDF-star-based approach we can use the following SPARQL-star
> query: SELECT ?w WHERE { OPTIONAL { ..." / "The built-in function IsTriple
> in this query is a SPARQL-star-specific feature that we use here in the
> FILTER to keep only the bindings for variable ?n that are not quoted
> triples" [EP4](sources.md#ep4)

> "Given that the RDF-star-based approach collapses edges with the same label
> between a given pair of vertices, we chose queries that do not traverse such
> multi-edges" [EP4](sources.md#ep4)

Relevance of the last quote: RDF-star identifies an edge by its (s,p,o)
triple, so two distinct `supports` edges between the same claim and evidence
(e.g. recorded at different times with different confidence) collapse into
one quoted triple. pim's first-class edges have identity independent of
(s,p,o); a faithful projection needs a per-edge reifier node (RDF 1.2 style)
or standard reification, not a bare quoted triple. [EP4] (single-source
inference from the quoted sentence) [uncertain]

## Absence findings

- No vendor documentation found for filtering edge properties *inside* a
  transitive property path (`+`/`*`); Stardog's examples bind single edges
  with `BIND(<< >> AS ?edge)` [EP1](sources.md#ep1), and the paper's Q7 filters a single
  edge [EP4](sources.md#ep4). Searched: the three queries above; no result addressed
  per-hop filtering along arbitrary-length paths.
- No oxigraph-specific RDF-star/edge-property documentation surfaced in this
  cluster (covered from the CHANGELOG in cluster-rust-tooling).
