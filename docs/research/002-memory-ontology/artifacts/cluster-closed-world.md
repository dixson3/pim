---
type: Research Artifact
okf_spec: OKF-RESEARCH
---
# Cluster: closed-world (CW)

Method: exa web search (three query angles: SHACL-vs-OWL closed world; SHACL
state-machine/transition validation; OWL/SHACL for workflow templates), then
targeted fetch of two results. Retrieved 2026-10-20. Eight sources: CW1 …
CW8 (see `sources-closed-world.json`).

## OWL restrictions infer, SHACL shapes reject

> "OWL restrictions are not actually data constraints, but rather describe
> inferences to be applied based on them. For many first-time users of OWL
> this leads to some very surprising outcomes. For example, assuming there is
> an owl:maxCardinality 1 restriction stating that a person can only have 1
> value for ex:hasFather and there is an instance of ex:Person that has two
> ex:hasFather values, then an OWL processor will assume that these two
> values must in fact represent the same real-world entity, just with
> different URIs." [CW1](sources.md#cw1)

> "If you follow the OWL spec, you cannot send a set of instances to an OWL
> processor and ask whether these instances 'match' or 'conform to' the given
> schema in the same way that you would send an XML file to an XML Schema
> validator. Instead, an OWL processor will actually add to the data in
> attempt to conform to the restrictions rather than report an error." [CW1](sources.md#cw1)

> "Another surprise for newer OWL users is that missing a value for a
> property with a restriction of owl:minCardinality 1 is not reported as an
> error by an OWL processor, because more data may appear at any time to
> satisfy that restriction under the Open-World Assumption." [CW1](sources.md#cw1)

> "SHACL validates. Checks that what was asserted conforms, and treats missing
> data as a violation. OWL infers. Derives what must also be true, and treats
> absence as unknown rather than false." [CW2](sources.md#cw2)

> "This assumption immediately makes cardinalities and, to some extent,
> restrictions on class membership in OWL models practically unusable" [CW3](sources.md#cw3)

> "There are no unexpected impacts of the open world assumption. As expected,
> SHACL gives you results based on the data you have, not based on what may or
> may not in principle exist elsewhere." [CW4](sources.md#cw4)

> "Even if they share many features including cardinality and type
> constraints, OWL and SHACL have some substantial semantic differences. ...
> OWL is best used for certain types of inferences, while SHACL is best for
> closed-world use cases that are typically found in enterprise applications."
> [CW5](sources.md#cw5)

> "Like the RDF Schema conversion, the mapping to OWL is based on heuristics
> and is lossy, because not all SHACL features have an equivalent construct in
> OWL." [CW5](sources.md#cw5)

Consensus across CW1..CW5 (all TopQuadrant-adjacent — note the shared
origin): an AppSpec's "required props", "allowed kinds", and "label sets" are
closed-world constraints and map to SHACL (`sh:minCount`, `sh:class`,
`sh:in`, `sh:closed`), not to OWL restrictions.

## SHACL in an open-world corner: external references

> "In some use cases, SHACL's closed-world assumption does not work well. Your
> data may have links to external RDF resources that are not part of the
> graph that is being validated. ... In such cases, using a closed-world
> sh:class ex:Customer constraint would be a poor choice. ... A SHACL shape
> may limit itself to stating that the values must be URIs, using sh:nodeKind
> sh:IRI." [CW1](sources.md#cw1)

Relevance: pim's `cites` edge to an external reference (URL/path) is exactly
this case — the shape should constrain `sh:nodeKind sh:IRI` on the target,
not `sh:class`. [CW1](sources.md#cw1)

## SHACL can also infer (SHACL-AF rules), OWL cannot express arbitrary triples

> "Although SHACL has been originally designed to focus on data validation, it
> also includes support for rule-based inferencing. Note that the SHACL
> features described in this section are not part of the SHACL W3C
> Recommendation but have been published by the W3C working group in the WG
> Note SHACL Advanced Features." [CW1](sources.md#cw1)

> "OWL is centered around classification problems ... However, this is
> basically all that OWL inferencing is capable of. SHACL can be used to infer
> arbitrary triples, including the above use cases." [CW1](sources.md#cw1)

## State machines / status transitions

SHACL-SPARQL mechanics (the only in-family route):

> "The SPARQL query returns result set solutions for all bindings of the
> variable value that violate the constraint. There is a validation result
> for each solution in that result set" [CW6](sources.md#cw6)

> "When the SPARQL queries of SPARQL-based constraints and the validators of
> SPARQL-based constraint components are processed, the SHACL-SPARQL
> processor pre-binds values for the variable $this to the current focus
> node." [CW6](sources.md#cw6)

> "Using the prefix handling rules, the value of sh:select is a valid SPARQL
> 1.2 SELECT query." [CW6] (SHACL 1.2 editor's draft — SHACL 1.2 work is in
> progress at W3C.)

A worked example of a lifecycle state machine split across OWL, SHACL and
runtime code [CW7](sources.md#cw7):

> "Each lifecycle value (e.g. rfa:Implement) is declared as an OWL class, an
> OWL named individual, and a SKOS concept at once. As an individual it can
> be the object of rfa:currentState and a transition endpoint; as a class it
> participates in subclass and disjointness axioms" [CW7](sources.md#cw7)

> "Closed-world validation (SHACL) — shapes.ttl requires exactly one
> rfa:currentState from the enumerated state list per Work Item, complete
> transitions (one from-step, to-step, guard, and reason code each), labeled
> and defined vocabulary terms, and PROV attribution on execution records."
> [CW7](sources.md#cw7)

> "Runtime relation check — checkAppliedLifecycleTransition in
> work-item-lifecycle observes (production) or enforces (tests) that every
> applied transition is declared." [CW7](sources.md#cw7)

> "At runtime, work-item-lifecycle wraps every applied state change in
> checkAppliedLifecycleTransition: an undeclared pair is a logged warning in
> production ('observe' mode) and a fatal invariant defect under test ('strict'
> mode)" [CW7](sources.md#cw7)

Reading of CW7: the *declaration* of a transition relation is representable
in OWL/SHACL (each transition is a node with from/to/guard, validated for
completeness by SHACL), but the *enforcement* that an applied state change is
a declared transition is done in application code, not by the SHACL
validator — the README gives no rationale sentence for this split
([CW7](sources.md#cw7), searched for a rationale: not found). This is a single project
(single-source). [uncertain] as a generalisation; consistent with the
absence finding in cluster-w3c-specs (SHACL Core has no before/after
comparison component).

## Workflow / DAG-template ontologies (formula shapes)

> "The Ontology for Provenance and Plans (P-Plan) is an extension of the
> PROV-O ontology created to represent the plans that guided the execution
> of scientific processes. P-Plan describes how the plans are composed and
> their correspondence to provenance records that describe the execution
> itself." [CW8](sources.md#cw8)

> p-plan:Plan: "A p-plan:Plan is a specific type of prov:Plan. It is composed
> of smaller steps (p-plan:Step) that use and produce Variables
> (p-plan:Variable)." [CW8](sources.md#cw8)

> p-plan:Step: "A p-plan:Step represents the plan for a specific activity. A
> p-plan:Step can be a p-plan:Plan." [CW8](sources.md#cw8)

> p-plan:isPreceededBy: "links a p-plan:Step to the p-plan:Step preceeding
> it." Characteristics: "transitive"; domain p-plan:Step, range p-plan:Step.
> [CW8](sources.md#cw8)

> p-plan:correspondsToStep: "links a p-plan:Activity to its planned
> p-plan:Step." Characteristics: "functional". [CW8](sources.md#cw8)

Relevance: P-Plan is an existing OWL 2 vocabulary whose shape matches pim's
formula/pour pair — a `Plan` of ordered `Step`s (template) and `Activity`
instances that `correspondsToStep` (the poured bead). It gives vocabulary,
not validation: P-Plan is OWL and so carries the open-world semantics above;
"this step must have exactly one predecessor of kind X" would still need a
SHACL shape. [CW8](sources.md#cw8), [CW1](sources.md#cw1)

Other hits from the workflow query (BIGOWLWorkflows, OPMW, WiLD, a BPMN-to-KG
example) confirm the pattern is common but add no constraint-level
evidence; not recorded as sources.

## Absence findings

- No source found that validates a *transition* (old value → new value)
  purely in SHACL Core. Searched: "SHACL state machine status transition
  validation sh:sparql previous state" (exa). Results were the SHACL-SPARQL
  spec draft [CW6](sources.md#cw6) and the ready-for-agent example [CW7](sources.md#cw7), which defers
  enforcement to code.
- No academic paper on "SHACL vs OWL closed world" surfaced in the exa results
  for the query used; all five comparison sources are TopQuadrant or
  spinrdf.org (Knublauch). Bias: single vendor viewpoint; counter-evidence
  from an OWL-first advocate was not retrieved. [uncertain]
