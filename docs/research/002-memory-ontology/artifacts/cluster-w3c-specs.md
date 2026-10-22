---
type: Research Artifact
okf_spec: OKF-RESEARCH
---
# Cluster: w3c-specs (W3)

Method: direct fetch of the known W3C documents. Retrieved 2026-10-20.
Eight sources: WC1 … WC8 (see `sources-w3c-specs.json`).

## WC1 — OWL 2 Primer (W3C Recommendation, 11 Dec 2012)

Open-world assumption; OWL is not a schema/constraint language:

> "OWL 2 is not a database framework. ... If some fact is not present in a
> database, it is usually considered false (the so-called closed-world
> assumption) whereas in the case of an OWL 2 document it may simply be missing
> (but possibly true), following the open-world assumption." [WC1] (§2)

> "OWL 2 is not a schema language for syntax conformance. Unlike XML, OWL 2
> does not provide elaborate means to prescribe how a document should be
> structured syntactically. In particular, there is no way to enforce that a
> certain piece of information (like the social security number of a person)
> has to be syntactically present. This should be kept in mind as OWL has some
> features that a user might misinterpret this way." [WC1] (§2)

Domain/range infer rather than constrain:

> "note that a domain (or range) statement is not a constraint on the
> knowledge, but allows a reasoner to infer further knowledge. If we state –
> as in our example – that an age is only given for persons, then everything
> we give an age for automatically becomes a person." [WC1] (§4.8)

No unique-name assumption:

> "OWL does not make the assumption that different names are names for
> different individuals." [WC1] (§4.7)

Cardinality restrictions describe, they do not reject:

> "Note that this statement does not require every individual to have a
> husband, it just states that there can be no more than one." [WC1] (§6.1)

> "Note that this statement allows John to have arbitrarily many further
> children who are not parents." [WC1] (§5.3)

Purpose statement:

> "OWL is a computational logic-based language such that knowledge expressed
> in OWL can be reasoned with by computer programs either to verify the
> consistency of that knowledge or to make implicit knowledge explicit."
> [WC1] (§1)

## WC2 — SHACL (W3C Recommendation, 20 Jul 2017)

Purpose:

> "This document defines the SHACL Shapes Constraint Language, a language for
> validating RDF graphs against a set of conditions. These conditions are
> provided as shapes and other constructs expressed in the form of an RDF
> graph." [WC2] (Abstract)

Closed shapes (the closed-world knob):

> "The SHACL Core language includes a property called sh:closed that can be
> used to specify the condition that each value node has values only for
> those properties that have been explicitly enumerated via the property
> shapes specified for the shape via sh:property." [WC2] (§4.8.1)

Cardinality:

> "sh:minCount specifies the minimum number of value nodes that satisfy the
> condition." / "If the number of value nodes is less than $minCount, there is
> a validation result." [WC2] (§4.2.1)

> "Node shapes cannot have any value for sh:minCount. A property shape has at
> most one value for sh:minCount." [WC2] (§4.2.1)

Enumerations (label sets / status values):

> "sh:in specifies the condition that each value node is a member of a
> provided SHACL list." [WC2] (§4.8.3)

Type/datatype:

> "The condition specified by sh:class is that each value node is a SHACL
> instance of a given type." [WC2] (§4.1.1)

Inference is optional, not part of SHACL:

> "SHACL uses the RDF and RDFS vocabularies, but full RDFS inferencing is not
> required. However, SHACL processors MAY operate on RDF graphs that include
> entailments ... either pre-computed before being submitted to a SHACL
> processor or performed on the fly as part of SHACL processing" [WC2] (§1.5)

SHACL Core vs SHACL-SPARQL:

> "This document defines the SHACL Core language, also referred to as just
> SHACL, as described in Part A, and the SHACL-SPARQL language that extends
> SHACL Core with constructs described in Part B." [WC2] (§1.3)

> "SHACL Core processors that do not also support SHACL-SPARQL ignore any
> SHACL-SPARQL constructs such as sh:sparql triples." [WC2] (§1.3)

> "SHACL-SPARQL supports a constraint component that can be used to express
> restrictions based on a SPARQL SELECT query." [WC2] (§5)

> "Using the prefix handling rules, the value of sh:select is a valid SPARQL
> 1.1 SELECT query. The SPARQL query derived from the value of sh:select
> projects the variable this in the SELECT clause." [WC2] (§5.2)

Validation report:

> "The value of sh:conforms is true if and only if the validation did not
> produce any validation results, and false otherwise." [WC2] (§3.6.1.1)

Property-pair comparison (useful for intra-node invariants, not for
transitions):

> "sh:lessThan specifies the condition that each value node is smaller than
> all the objects of the triples that have the focus node as subject and the
> value of sh:lessThan as predicate." [WC2] (§4.5.3)

Observation (absence finding): the SHACL Core spec contains no constraint
component that relates a node's *current* value to a *previous* value — i.e.
nothing that expresses a status transition. Transitions must be expressed
either in SHACL-SPARQL (`sh:sparql`) over a graph that contains both states,
or outside SHACL. [WC2] (search of §4 constraint components: cardinality,
value type, value range, string, property pair, logical, shape-based, other —
none is temporal or stateful).

## WC3 — SPARQL 1.1 Query (W3C Recommendation, 21 Mar 2013)

Property paths:

> "A property path is a possible route through a graph between two graph
> nodes. ... The ends of the path may be RDF terms or variables. Variables can
> not be used as part of the path itself, only the ends." [WC3] (§9)

> "Property paths allow for more concise expressions for some SPARQL basic
> graph patterns and they also add the ability to match connectivity of two
> resources by an arbitrary length path." [WC3] (§9)

> `elt+` — OneOrMorePath — "A path that connects the subject and object of the
> path by one or more matches of elt." [WC3] (§9.1)

> "Such connectivity matching does not introduce duplicates (it does not
> incorporate any count of the number of ways the connection can be made) even
> if the repeated path itself would otherwise result in duplicates." [WC3](sources.md#wc3)
> (§9.4)

> "The graph matched may include cycles. Connectivity matching is defined so
> that matching cycles does not lead to undefined or infinite results." [WC3](sources.md#wc3)
> (§9.4)

Key limit for the provenance query: intermediate nodes of an arbitrary-length
path are hidden —

> "Evaluation of a property path expression can lead to duplicates because any
> variables introduced in the equivalent pattern are not part of the results
> and are not already used elsewhere. They are hidden by implicit projection
> of the results to just the variables given in the query." [WC3] (§9.3)

So a `+`/`*` path cannot apply a FILTER on a per-hop edge property (such as
`confidence >= 0.7`) because the per-hop edges are not bound to variables.
[WC3] (§9, §9.3 — inferred from the quoted definitions; no sentence states
the limit in those words.)

Aggregates:

> "Aggregates defined in version 1.1 of SPARQL are COUNT, SUM, MIN, MAX, AVG,
> GROUP_CONCAT, and SAMPLE." [WC3] (§11)

> "HAVING operates over grouped solution sets, in the same way that FILTER
> operates over un-grouped ones." [WC3] (§11.3)

## WC4 — RDF-star and SPARQL-star CG Final Report (17 Dec 2021)

Status:

> "This specification was published by the RDF-DEV Community Group. It is not
> a W3C Standard nor is it on the W3C Standards Track." [WC4] (SotD)

Quoted triples:

> "An RDF-star triple used as the subject or object of another RDF-star triple
> is called a quoted triple. An RDF-star triple that is an element of an
> RDF-star graph is called an asserted triple. Note that, in a given RDF-star
> graph, the same triple MAY be both quoted and asserted." [WC4] (§2)

Annotation syntax:

> "It uses delimiters {| and |} following an asserted triple to make that
> triple, as a quoted triple, the subject of the RDF-star triples formed by
> combining it with the enclosed RDF predicate(s) and object(s)." [WC4] (§3.1)

Versus standard reification:

> "The concept of reification has always been part of RDF, but expressing it
> in most RDF concrete syntaxes such as Turtle and N-Triples, as well as
> processing or querying it with SPARQL, has been verbose and cumbersome"
> [WC4] (§1.1)

> "RDF-star is not syntactic sugar for standard reification. While the latter
> is a vocabulary that fits into the standard RDF model (abstract syntax),
> RDF-star extends that model" [WC4] (§1.3)

SPARQL-star in patterns and expressions:

> "These quoted triple patterns are allowed in both the subject position
> ([75], [81]) and the object position ([80], [87]) of SPARQL-star triple
> patterns" [WC4] (§4.2)

> "the set of available built-in functions is extended with the five
> functions TRIPLE, SUBJECT, PREDICATE, OBJECT, and isTRIPLE" [WC4] (§4.2)

## WC5 — RDF 1.2 Concepts (W3C Candidate Recommendation Snapshot, 2026)

> "Compared to RDF 1.1, RDF 1.2 introduces the ability to use an RDF triple as
> a triple term, in the object position of another triple." [WC5] (Abstract)

> "A reifying triple is a triple where the predicate is rdf:reifies and the
> object is a triple term. The subject of that triple is called a reifier, and
> it can be the subject or object of other triples." [WC5] (§1.5)

> "It is expected that the reifiers (rather than the triple terms) will be
> used in further statements." [WC5] (§1.5)

> "This Candidate Recommendation is not expected to advance to Recommendation
> any earlier than 05 May 2026." [WC5] (SotD)

Note the divergence from the CG report: RDF 1.2 restricts triple terms to the
object position and routes annotations through a *reifier* node, whereas the
CG report allowed quoted triples in subject or object position [WC4] (§2),
[WC5] (Abstract, §3.1).

## WC6 — SPARQL 1.2 Query (W3C Working Draft, 8 Oct 2026)

> "This is a draft document and may be updated, replaced, or obsoleted by
> other documents at any time. It is inappropriate to cite this document as
> other than a work in progress." [WC6] (SotD)

> "Triple patterns can be nested; that is, their subject or object can be
> another triple pattern. Such nested triple patterns are meant to match
> triples that contain triple terms." [WC6] (§4.3)

> "SPARQL also defines the so-called annotation syntax, which is a shorthand
> notation for matching the combination of a reifying triple together with
> both an asserted triple that corresponds to the triple term of the reifying
> triple and further triples that have the reifier of the reifying triple as
> their subject." [WC6] (§4.3.2)

> "Add functions related to triple terms to 17.4.6 Functions on Triple Terms:
> TRIPLE, isTRIPLE, SUBJECT, PREDICATE, OBJECT." [WC6] (Appendix A)

## WC7 — PROV-O (W3C Recommendation, 30 Apr 2013)

> "The PROV Ontology (PROV-O) expresses the PROV Data Model [PROV-DM] using
> the OWL2 Web Ontology Language (OWL2)" [WC7] (Abstract)

> prov:Entity: "An entity is a physical, digital, conceptual, or other kind of
> thing with some fixed aspects; entities may be real or imaginary." [WC7](sources.md#wc7)
> (§4.1)

> prov:wasDerivedFrom: "A derivation is a transformation of an entity into
> another, an update of an entity resulting in a new one, or the construction
> of a new entity based on a pre-existing entity." [WC7] (§4.1)

> prov:wasAttributedTo: "Attribution is the ascribing of an entity to an
> agent." [WC7] (§4.1)

Qualified pattern — PROV-O's own answer to "edge properties":

> "The Qualification Pattern restates an unqualified influence relation by
> using an intermediate class that represents the influence between two
> resources. This new instance, in turn, can be annotated with additional
> descriptions of the influence that one resource had upon another." [WC7](sources.md#wc7)
> (§3.3)

> "Consuming applications should recognize both qualified and unqualified
> forms, and treat the qualified form as implying the unqualified form."
> [WC7] (§3.3)

Absence finding: PROV-O defines no `supports`/`refutes` relation and no
`confidence` property; the nearest fit is `prov:wasDerivedFrom` with a
qualified `prov:Derivation` carrying an app-specific confidence datatype
property. [WC7] (§4.1 cross-reference, searched for "support", "refute",
"confidence" — none present in the extracted class/property list.)

## WC8 — SHACL Advanced Features (W3C WG Note, 2017)

> "This document describes advanced features of the Shapes Constraint
> Language (SHACL) [shacl] including features to define custom targets,
> annotation properties, user-defined functions, node expressions and rules."
> [WC8] (Abstract)

> "This document was published by the RDF Data Shapes Working Group as a
> First Public Working Group Note." ... "It is inappropriate to cite this
> document as other than work in progress." [WC8] (SotD)

> "SHACL rules build on SHACL to form a light-weight RDF vocabulary for the
> exchange of rules that can be used to derive inferred RDF triples from
> existing asserted triples." [WC8] (§8)

> "SPARQL rules must have exactly one value for the property sh:construct."
> [WC8] (§8.6)

> "Custom targets that are SHACL instances of sh:SPARQLTarget are called
> SPARQL-based targets." [WC8] (§3.1)

Relevance: SHACL-AF is the only W3C-published mechanism in the SHACL family
that could express "derive readiness from blocking edges" or "compute allowed
next status" — and it is a non-normative Note. [WC8] (SotD, §8)
