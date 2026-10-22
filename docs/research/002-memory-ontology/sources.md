---
title: Sources — 002-memory-ontology
created: 2026-04-23
tags:
- research
- 002-memory-ontology
- sources
type: Reference
okf_spec: OKF-RESEARCH
---

# Sources — 002-memory-ontology

Citation format: `[ID](sources.md#id)` from Summary.md and artifacts.

## closed-world (CW)

### CW1
- **Title:** SHACL and OWL Compared
- **URL:** https://spinrdf.org/shacl-and-owl.html
- **Author:** Holger Knublauch (TopQuadrant; SHACL spec co-editor)
- **Published:** 2017-07
- **Credibility:** 60 (verify)
- **Rationale:** scorer: authority 30, currency 80 (evergreen), expertise 92, bias 55; tier3 expert essay by SHACL co-editor; vendor-adjacent
- **Quote:** > OWL restrictions are not actually data constraints, but rather describe inferences to be applied based on them.

### CW2
- **Title:** What Is SHACL?
- **URL:** https://www.topquadrant.com/blog/what-is-shacl
- **Author:** TopQuadrant
- **Published:** 2025
- **Credibility:** 56 (questionable)
- **Rationale:** scorer: authority 30, currency 80 (evergreen), expertise 75, bias 55; tier3 vendor explainer
- **Quote:** > SHACL validates. Checks that what was asserted conforms, and treats missing data as a violation. OWL infers. Derives what must also be true, and treats absence as unknown rather than false.

### CW3
- **Title:** Why I Don't Use OWL Anymore
- **URL:** https://www.topquadrant.com/blog/why-i-dont-use-owl-anymore
- **Author:** Irene Polikoff (TopQuadrant)
- **Published:** 2020
- **Credibility:** 52 (questionable)
- **Rationale:** scorer: authority 30, currency 80 (evergreen), expertise 75, bias 35; tier3 practitioner opinion; vendor-adjacent, one-sided by design
- **Quote:** > This assumption immediately makes cardinalities and, to some extent, restrictions on class membership in OWL models practically unusable

### CW4
- **Title:** Why I Use SHACL For Defining Ontology Models
- **URL:** https://www.topquadrant.com/blog/why-i-use-shacl-for-defining-ontology-models
- **Author:** Irene Polikoff (TopQuadrant)
- **Published:** 2020
- **Credibility:** 52 (questionable)
- **Rationale:** scorer: authority 30, currency 80 (evergreen), expertise 75, bias 35; tier3 practitioner opinion; vendor-adjacent
- **Quote:** > There are no unexpected impacts of the open world assumption. As expected, SHACL gives you results based on the data you have, not based on what may or may not in principle exist elsewhere.

### CW5
- **Title:** Export Ontology as OWL File — TQ Data Foundation documentation
- **URL:** https://docs.topquadrant.com/latest/reference/Export_ExportOntologyAsOWLFile.html
- **Author:** TopQuadrant
- **Published:** 2025
- **Credibility:** 77 (verify)
- **Rationale:** scorer: authority 77, currency 80 (evergreen), expertise 75, bias 75; tier2 product documentation
- **Quote:** > Like the RDF Schema conversion, the mapping to OWL is based on heuristics and is lossy, because not all SHACL features have an equivalent construct in OWL.

### CW6
- **Title:** SHACL 1.2 SPARQL-Related Features (Editor's Draft)
- **URL:** https://w3c.github.io/data-shapes/shacl12-sparql/
- **Author:** W3C Data Shapes Working Group
- **Published:** 2026
- **Credibility:** 68 (verify)
- **Rationale:** scorer: authority 30, currency 80 (evergreen), expertise 92, bias 92; tier2 W3C editor's draft (not a Recommendation)
- **Quote:** > Using the prefix handling rules, the value of sh:select is a valid SPARQL 1.2 SELECT query.

### CW7
- **Title:** ready-for-agent — ontology/README.md (lifecycle state machine in OWL + SHACL + runtime check)
- **URL:** https://github.com/berenddeboer/ready-for-agent/blob/main/ontology/README.md
- **Author:** Berend de Boer
- **Published:** 2026
- **Credibility:** 60 (verify)
- **Rationale:** scorer: authority 30, currency 80 (evergreen), expertise 75, bias 75; tier4 single-author open-source project; worked example, not an authority
- **Quote:** > Runtime relation check — checkAppliedLifecycleTransition in work-item-lifecycle observes (production) or enforces (tests) that every applied transition is declared.

### CW8
- **Title:** The P-Plan Ontology (Ontology for Provenance and Plans)
- **URL:** http://www.opmw.org/model/p-plan/
- **Author:** Daniel Garijo (UPM), Yolanda Gil (USC/ISI)
- **Published:** 2013-09-17
- **Credibility:** 68 (verify)
- **Rationale:** scorer: authority 30, currency 80 (evergreen), expertise 92, bias 92; tier3 academic ontology; evergreen
- **Quote:** > P-Plan is an OWL2 ontology developed to describe abstract scientific workflows as plans and link them to their past executions.

### CW9
- **Title:** Adding Integrity Constraints to OWL (OWLED 2007)
- **URL:** https://www.cs.ox.ac.uk/people/boris.motik/pubs/mhs07adding-constraints.pdf
- **Author:** Boris Motik, Ian Horrocks, Ulrike Sattler (University of Manchester)
- **Published:** 2007
- **Credibility:** 85 (high_trust)
- **Rationale:** academic (.ac.uk) authority, evergreen, expert authors, neutral; scored by hand on the rubric (gap-fill after batch scoring)
- **Quote:** > Schema statements in OWL are interpreted quite differently from analogous statements in relational databases. If these statements are meant to be interpreted as integrity constraints (ICs), OWL's interpretation may seem confusing and/or inappropriate. Therefore, we propose an extension of OWL with ICs that captures the intuition behind ICs in relational databases.

### CW10
- **Title:** Data Quality Constraints (ICV) — Stardog Documentation Latest
- **URL:** https://docs.stardog.com/data-quality-constraints
- **Author:** Stardog Union
- **Published:** 2026
- **Credibility:** 77 (verify)
- **Rationale:** vendor docs, current, practitioner, mostly neutral; scored by hand on the rubric (gap-fill)
- **Quote:** > Stardog Integrity Constraint Validation ("ICV") validates RDF data stored in a Stardog database according to constraints described by users that make sense for their domain, application, and data. These constraints are written in SHACL (Shape Constraint Language).

## edge-props (EP)

### EP1
- **Title:** Edge Properties — Stardog Documentation (Latest)
- **URL:** https://docs.stardog.com/query-stardog/edge-properties
- **Author:** Stardog Union
- **Published:** 2026
- **Credibility:** 77 (verify)
- **Rationale:** scorer: authority 77, currency 80 (evergreen), expertise 75, bias 75; tier2 vendor product documentation
- **Quote:** > This feature is based on early RDF/SPARQL research proposals and does not implement the later RDF 1.2 and SPARQL 1.2 working drafts. It also has several known performance problems and is not recommended for new Knowledge Graph projects.

### EP2
- **Title:** Property Graphs meet Stardog (blog)
- **URL:** https://www.stardog.com/blog/property-graphs-meet-stardog
- **Author:** Stardog Union (Pavel Klinov)
- **Published:** 2020
- **Credibility:** 56 (questionable)
- **Rationale:** scorer: authority 30, currency 80 (evergreen), expertise 75, bias 55; tier3 vendor blog
- **Quote:** > This syntax works well most of the time but various Turtle shortcuts such as implicit bnodes ([]), predicate lists (;), and object lists (,) cannot be used inside the << >> patterns.

### EP3
- **Title:** RDF-star and SPARQL-star — GraphDB 11.x documentation
- **URL:** https://graphdb.ontotext.com/documentation/11.4/rdf-sparql-star.html
- **Author:** Ontotext
- **Published:** 2026
- **Credibility:** 60 (verify)
- **Rationale:** scorer: authority 30, currency 80 (evergreen), expertise 75, bias 75; tier2 vendor product documentation
- **Quote:** > GraphDB will not explicitly assert the referenced statement by an embedded triple! Every embedded triple acts as a new RDF type, which means only a reference to a statement.

### EP4
- **Title:** Converting Property Graphs to RDF: A Preliminary Study of the Practical Impact of Different Mappings (GRADES-NDA 2022, ACM)
- **URL:** https://doi.org/10.1145/3534540.3534695
- **Author:** Shahrzad Khayatbashi, Sebastián Ferrada, Olaf Hartig (Linköping University)
- **Published:** 2022-06
- **Credibility:** 68 (verify)
- **Rationale:** scorer: authority 30, currency 80 (evergreen), expertise 92, bias 92; tier1 peer-reviewed workshop paper (ACM)
- **Quote:** > When converting it using any of the two RDF-based approaches, we obtain an RDF graph consisting of 9,678,501 triples. In contrast, applying the RDF-star-based mapping results in an RDF-star graph with 8,261,110 triples.

### EP5
- **Title:** W3C specifications — GraphDB 11.5 documentation (RDF-star status note)
- **URL:** https://graphdb.ontotext.com/documentation/11.5/w3c-specs.html
- **Author:** Ontotext
- **Published:** 2026
- **Credibility:** 60 (verify)
- **Rationale:** scorer: authority 30, currency 80 (evergreen), expertise 75, bias 75; tier2 vendor product documentation
- **Quote:** > While this Community Group Report is currently the most official W3C document about RDF-star and SPARQL-star, it is not a Recommendation, or official W3C standard. Its contents will be incorporated into the eventual 1.2 updates to the RDF and SPARQL Recommendations.

## local-prior (LP)

### LP1
- **Title:** dagmarch — Research (local Obsidian note), section 2.4 and section 3
- **URL:** file:///Users/james/Documents/Obsidian/Primary/Incubator/dagmarch/research.md
- **Author:** James Dixson
- **Published:** 2026-04-30
- **Credibility:** 56 (questionable)
- **Rationale:** scorer: authority 30, currency 80 (evergreen), expertise 75, bias 55; local prior note, status draft; operator's own earlier judgement — tier4 (unverified claim, flagged by its own author as tentative)
- **Quote:** > oxigraph — RDF/SPARQL store. Wrong shape; SPARQL is overkill for our DAG.

### LP2
- **Title:** exp-003 crate landscape (local plan finding), section 6 RDF / SPARQL / OWL / SHACL
- **URL:** file:///Users/james/workspace/dixson3/pim/docs/plans/plan-001-james-dixson-c3af0a/findings/exp-003-crate-landscape.md
- **Author:** James Dixson (plan-001 EXP-003)
- **Published:** 2026-10-20
- **Credibility:** 60 (verify)
- **Rationale:** scorer: authority 30, currency 80 (evergreen), expertise 75, bias 75; local measured finding (crates.io / GitHub API reads); tier3
- **Quote:** > measured: oxigraph README shows Store::new() + SparqlEvaluator::new() — yes, it works as an in-process query layer over an exported projection loaded from Turtle/N-Quads.

### LP3
- **Title:** EvoOnt — Bug Ontology Model (BOM) and thesis 'Managing Temporal Graph Data While Preserving Semantics'
- **URL:** https://doi.org/10.5167/uzh-74542
- **Author:** Jonas Tappolet (University of Zurich, DDIS)
- **Published:** 2012
- **Credibility:** 68 (verify)
- **Rationale:** scorer: authority 30, currency 80 (evergreen), expertise 92, bias 92; tier1 doctoral thesis (academic); dated
- **Quote:** > we consider a bug report to be a task from a work flow. Therefore, Issue is a subclass of wf:Task defined in the workflow ontology.

### LP4
- **Title:** A Linked Data Platform adapter for the Bugzilla issue tracker (ISWC 2014 demo, CEUR Vol-1272)
- **URL:** https://ceur-ws.org/Vol-1272/paper_71.pdf
- **Author:** Nandana Mihindukulasooriya et al. (UPM)
- **Published:** 2014
- **Credibility:** 64 (verify)
- **Rationale:** scorer: authority 30, currency 80 (evergreen), expertise 92, bias 75; tier3 workshop demo paper (CEUR)
- **Quote:** > The ALM iStack ontology is generic so that it can be used with other issue trackers (e.g., JIRA, Redmine); thus there is an impedance mismatch between the ontology and the Bugzilla native model which is managed by the adapter.

### LP5
- **Title:** OpenOntology: Five nouns for a shared ontology (LogicSRC)
- **URL:** https://logicsrc.com/openontology
- **Author:** LogicSRC
- **Published:** 2026
- **Credibility:** 51 (questionable)
- **Rationale:** scorer: authority 30, currency 80 (evergreen), expertise 55, bias 55; tier4 vendor draft spec (0.1 Draft)
- **Quote:** > Status: 0.1 Draft. Ontologies are decades-old work and OpenOntology did not invent them — it is one open, agent-shaped contract among several, and it maps to JSON-LD and PROV-O rather than replacing them.

### LP6
- **Title:** claimgraph — bi-temporal, epistemically-typed knowledge graph for AI coding-agent memory
- **URL:** https://github.com/kirahowe/claimgraph
- **Author:** Kira Howe
- **Published:** 2026
- **Credibility:** 56 (questionable)
- **Rationale:** scorer: authority 30, currency 80 (evergreen), expertise 75, bias 55; tier4 single-author open-source project README
- **Quote:** > Every fact is a reified edge carrying a metadata bundle: valid time + transaction time, confidence, epistemic class (observation / commitment / preference), source type, scope, and provenance (episode).

### LP7
- **Title:** GMEOW — Global Metadata and Entity Ontology for the Web (agent-memory ontology, RDF 1.2-first)
- **URL:** https://github.com/Blackcat-Informatics/gmeow-ontology
- **Author:** Blackcat Informatics
- **Published:** 2026
- **Credibility:** 52 (questionable)
- **Rationale:** scorer: authority 30, currency 80 (evergreen), expertise 75, bias 35; tier4 open-source project README; self-promotional tone
- **Quote:** > GMEOW is RDF 1.2 / RDF*-first (Principles 2-3): statement-level metadata — provenance, confidence, temporal scope — is authored once as native RDF 1.2 / RDF* content ... and the OWL 2 axiom-annotation form (owl:Axiom + owl:annotatedSource/Property/Target) — the generated, reasoning-lossless downcast that the OWL 2 DL reasoners GMEOW gates on actually consume.

### LP8
- **Title:** plan-001 plan.md — Issues 1.2, 3.1, 3.2 (pim core model, AppSpec, provenance.toml definitions)
- **URL:** file:///Users/james/workspace/dixson3/pim/docs/plans/plan-001-james-dixson-c3af0a/plan.md
- **Author:** James Dixson
- **Published:** 2026-10-20
- **Credibility:** 60 (verify)
- **Rationale:** local plan document; definitional for pim, not external evidence; scored by hand (gap-fill)
- **Quote:** > Issue 3.1: AppSpec TOML format and loader — kinds, label_sets, edge_types (with blocking: bool), transitions (status state machine), required_props per kind/label; validator invoked inside Store::apply ... Issue 3.2: ... provenance.toml (claim/source/evidence; confidence: f32 required on supports/refutes edges; cites edge to an ExternalRef)

## rust-tooling (RT)

### RT1
- **Title:** oxigraph CHANGELOG.md (main branch)
- **URL:** https://github.com/oxigraph/oxigraph/blob/main/CHANGELOG.md
- **Author:** Thomas Pellissier Tanon (oxigraph maintainer)
- **Published:** 2026-04-19
- **Credibility:** 60 (verify)
- **Rationale:** scorer: authority 30, currency 80 (evergreen), expertise 75, bias 75; tier2 official project changelog; fetched copy stops at 0.5.7 although crates.io lists 0.5.12
- **Quote:** > RDF-star support is now dropped in favor of RDF 1.2. The rdf-star feature is not available anymore but triple terms are supported using rdf-12. RDF 1.2 does not support triple terms in the subject position anymore. Existing databases are automatically migrated on the first opening with Oxigraph 0.5 to keep most SPARQL queries working.

### RT2
- **Title:** oxigraph::store::Store — docs.rs (oxigraph 0.5)
- **URL:** https://docs.rs/oxigraph/latest/oxigraph/store/struct.Store.html
- **Author:** oxigraph project
- **Published:** 2026-10-18
- **Credibility:** 77 (verify)
- **Rationale:** scorer: authority 77, currency 80 (evergreen), expertise 75, bias 75; tier2 official API docs
- **Quote:** > This function is atomic, quite slow and memory hungry. To get much better performances, you might want to use the bulk_loader.

### RT3
- **Title:** oxigraph README.md
- **URL:** https://github.com/oxigraph/oxigraph/blob/main/README.md
- **Author:** oxigraph project
- **Published:** 2026
- **Credibility:** 60 (verify)
- **Rationale:** scorer: authority 30, currency 80 (evergreen), expertise 75, bias 75; tier2 official project README
- **Quote:** > Most implementations are nearly fully conformant with the latest recommendations (1.1 for RDF, SPARQL and JSON-LD) with preliminary support for 1.2 RDF and SPARQL drafts.

### RT4
- **Title:** oxigraph wiki — Architecture
- **URL:** https://github.com/oxigraph/oxigraph/wiki/Architecture
- **Author:** oxigraph project
- **Published:** 2024
- **Credibility:** 60 (verify)
- **Rationale:** scorer: authority 30, currency 80 (evergreen), expertise 75, bias 75; tier3 project wiki; self-declares it targets v0.4 and is a work in progress
- **Quote:** > The in memory storage stores all quads in a hash set. Similarly to RDFox, each quad is also annotated with 4 pointers to the last previously inserted quad with the same subject, predicate, object or graph name and an other pointer to the last previously inserted quad.

### RT5
- **Title:** crates.io API — oxigraph and shacl_validation crate metadata
- **URL:** https://crates.io/api/v1/crates/oxigraph
- **Author:** crates.io
- **Published:** 2026-10-18
- **Credibility:** 55 (questionable)
- **Rationale:** scorer: authority 30, currency 80 (evergreen), expertise 55, bias 75; tier2 registry metadata (machine-read)
- **Quote:** > oxigraph max 0.5.12 updated 2026-10-18 downloads 883127 | latest 0.5.12 2026-10-18 license MIT OR Apache-2.0 msrv 1.87 ; shacl_validation max 0.2.12 updated 2026-04-22 downloads 47626 | license MIT OR Apache-2.0

### RT6
- **Title:** rudof README.md (rudof-project/rudof)
- **URL:** https://github.com/rudof-project/rudof/blob/master/README.md
- **Author:** Jose Emilio Labra Gayo et al. (rudof project)
- **Published:** 2026
- **Credibility:** 60 (verify)
- **Rationale:** scorer: authority 30, currency 80 (evergreen), expertise 75, bias 75; tier2 official project README
- **Quote:** > The code can be used as a Rust library but it also contains a binary called rudof which can be used as an RDF playground.

### RT7
- **Title:** shacl crate (rudof) — docs.rs crate root and ShaclValidationMode
- **URL:** https://docs.rs/shacl/latest/shacl/
- **Author:** rudof project
- **Published:** 2026
- **Credibility:** 77 (verify)
- **Rationale:** scorer: authority 77, currency 80 (evergreen), expertise 75, bias 75; tier2 official API docs
- **Quote:** > Native — designed for in-memory graphs. Constraints are evaluated with Rust logic. When the sparql Cargo feature is enabled, inline sh:sparql (SHACL-SPARQL) constraints are routed to the SPARQL execution path so that in-memory validation validates them as well. This is the recommended mode whenever the data already lives in the process.

### RT8
- **Title:** rudof CLI docs — validate / shacl commands
- **URL:** https://rudof-project.github.io/rudof/cli_usage/validate.html
- **Author:** rudof project
- **Published:** 2026
- **Credibility:** 60 (verify)
- **Rationale:** scorer: authority 30, currency 80 (evergreen), expertise 75, bias 75; tier2 official docs
- **Quote:** > --backend <BACKEND> RDF data backend selection: memory | qlever | endpoint=<URL_OR_NAME>

### RT9
- **Title:** Protégé — Software (Desktop vs WebProtégé)
- **URL:** https://protege.stanford.edu/software/
- **Author:** Stanford Center for Biomedical Informatics Research
- **Published:** 2026
- **Credibility:** 82 (high_trust)
- **Rationale:** scorer: authority 92, currency 80 (evergreen), expertise 75, bias 75; tier2 official product page
- **Quote:** > Protégé Desktop is a standalone ontology editor with full support for OWL 2 and direct connections to description logic reasoners like HermiT and Pellet.

## w3c-specs (WC)

### WC1
- **Title:** OWL 2 Web Ontology Language Primer (Second Edition)
- **URL:** https://www.w3.org/TR/owl2-primer/
- **Author:** W3C OWL Working Group
- **Published:** 2012-12-11
- **Credibility:** 90 (high_trust)
- **Rationale:** scorer: authority 92, currency 80 (evergreen), expertise 92, bias 92; tier1 standards body; evergreen
- **Quote:** > If some fact is not present in a database, it is usually considered false (the so-called closed-world assumption) whereas in the case of an OWL 2 document it may simply be missing (but possibly true), following the open-world assumption.

### WC2
- **Title:** Shapes Constraint Language (SHACL) — W3C Recommendation
- **URL:** https://www.w3.org/TR/shacl/
- **Author:** W3C RDF Data Shapes Working Group
- **Published:** 2017-07-20
- **Credibility:** 90 (high_trust)
- **Rationale:** scorer: authority 92, currency 80 (evergreen), expertise 92, bias 92; tier1 standards body; evergreen
- **Quote:** > The SHACL Core language includes a property called sh:closed that can be used to specify the condition that each value node has values only for those properties that have been explicitly enumerated via the property shapes specified for the shape via sh:property.

### WC3
- **Title:** SPARQL 1.1 Query Language — W3C Recommendation
- **URL:** https://www.w3.org/TR/sparql11-query/
- **Author:** W3C SPARQL Working Group
- **Published:** 2013-03-21
- **Credibility:** 90 (high_trust)
- **Rationale:** scorer: authority 92, currency 80 (evergreen), expertise 92, bias 92; tier1 standards body; evergreen
- **Quote:** > A property path is a possible route through a graph between two graph nodes. A trivial case is a property path of length exactly 1, which is a triple pattern. The ends of the path may be RDF terms or variables. Variables can not be used as part of the path itself, only the ends.

### WC4
- **Title:** RDF-star and SPARQL-star — W3C Community Group Final Report
- **URL:** https://www.w3.org/2021/12/rdf-star.html
- **Author:** W3C RDF-DEV Community Group (Hartig, Champin, Kellogg, Seaborne, eds.)
- **Published:** 2021-12-17
- **Credibility:** 90 (high_trust)
- **Rationale:** scorer: authority 92, currency 80 (evergreen), expertise 92, bias 92; tier2: W3C CG report, not a Recommendation
- **Quote:** > An RDF-star triple used as the subject or object of another RDF-star triple is called a quoted triple. An RDF-star triple that is an element of an RDF-star graph is called an asserted triple. Note that, in a given RDF-star graph, the same triple MAY be both quoted and asserted.

### WC5
- **Title:** RDF 1.2 Concepts and Abstract Data Model — W3C Candidate Recommendation Snapshot
- **URL:** https://www.w3.org/TR/rdf12-concepts/
- **Author:** W3C RDF & SPARQL Working Group
- **Published:** 2026
- **Credibility:** 90 (high_trust)
- **Rationale:** scorer: authority 92, currency 80 (evergreen), expertise 92, bias 92; tier1 standards body; CR snapshot (not yet Recommendation)
- **Quote:** > A reifying triple is a triple where the predicate is rdf:reifies and the object is a triple term. The subject of that triple is called a reifier, and it can be the subject or object of other triples.

### WC6
- **Title:** SPARQL 1.2 Query Language — W3C Working Draft
- **URL:** https://www.w3.org/TR/sparql12-query/
- **Author:** W3C RDF & SPARQL Working Group (Hartig, Seaborne, Taelman, Williams, Pellissier Tanon)
- **Published:** 2026-10-08
- **Credibility:** 90 (high_trust)
- **Rationale:** scorer: authority 92, currency 80 (evergreen), expertise 92, bias 92; tier1 standards body; Working Draft — work in progress
- **Quote:** > SPARQL also defines the so-called annotation syntax, which is a shorthand notation for matching the combination of a reifying triple together with both an asserted triple that corresponds to the triple term of the reifying triple and further triples that have the reifier of the reifying triple as their subject.

### WC7
- **Title:** PROV-O: The PROV Ontology — W3C Recommendation
- **URL:** https://www.w3.org/TR/prov-o/
- **Author:** W3C Provenance Working Group
- **Published:** 2013-04-30
- **Credibility:** 90 (high_trust)
- **Rationale:** scorer: authority 92, currency 80 (evergreen), expertise 92, bias 92; tier1 standards body; evergreen
- **Quote:** > The Qualification Pattern restates an unqualified influence relation by using an intermediate class that represents the influence between two resources. This new instance, in turn, can be annotated with additional descriptions of the influence that one resource had upon another.

### WC8
- **Title:** SHACL Advanced Features — W3C Working Group Note
- **URL:** https://www.w3.org/TR/shacl-af/
- **Author:** W3C RDF Data Shapes Working Group
- **Published:** 2017-06-08
- **Credibility:** 90 (high_trust)
- **Rationale:** scorer: authority 92, currency 80 (evergreen), expertise 92, bias 92; tier2: WG Note, not a Recommendation
- **Quote:** > SHACL rules build on SHACL to form a light-weight RDF vocabulary for the exchange of rules that can be used to derive inferred RDF triples from existing asserted triples.
