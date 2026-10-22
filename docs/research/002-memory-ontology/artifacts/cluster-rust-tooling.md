---
type: Research Artifact
okf_spec: OKF-RESEARCH
---
# Cluster: rust-tooling (RT)

Method: direct fetch of oxigraph / rudof / Protégé primary docs plus crates.io
API metadata; one exa search for rudof validation modes. Retrieved 2026-10-20.
Nine sources: RT1 … RT9 (see `sources-rust-tooling.json`).

## oxigraph 0.5

### Version and licence

> "oxigraph max 0.5.12 updated 2026-10-18 downloads 883127 | latest 0.5.12
> 2026-10-18 license MIT OR Apache-2.0 msrv 1.87" [RT5] (crates.io API,
> machine-read)

The fetched CHANGELOG copy ends at `# [0.5.7] - 2026-04-19` [RT1](sources.md#rt1); crates.io
reports 0.5.12 [RT5](sources.md#rt5). 0.5.8–0.5.12 entries were not visible in the fetched
page — treat changes after 0.5.7 as unreviewed. [uncertain]

### RDF-star vs RDF 1.2 — the central finding

> "Support for current W3C working drafts RDF 1.2 and SPARQL 1.2, hidden
> behind the rdf-12 or sparql-12 features. RDF 1.2 includes triple terms using
> a slightly different syntax as RDF-star and directional language strings"
> [RT1] (0.5.0-beta.1, Added)

> "RDF-star support is now dropped in favor of RDF 1.2. The rdf-star feature
> is not available anymore but triple terms are supported using rdf-12. RDF
> 1.2 does not support triple terms in the subject position anymore. Existing
> databases are automatically migrated on the first opening with Oxigraph 0.5
> to keep most SPARQL queries working. However, serialization in
> N-Triples/Turtle/... has changed." [RT1] (0.5.0-beta.1, Removed)

> "SPARQL: fixes evaluation of RDF 1.2 annotation syntax (e.g. SELECT * WHERE
> { ?s ?p ?o {| ?p2 ?o |})." [RT1] (0.5.2, 2025-10-25)

> "SPARQL 1.2: support VERSION declaration." [RT1] (0.5.3, 2025-12-19)

> "SPARQL: allow triple terms in the subject position in more places." [RT1](sources.md#rt1)
> (0.5.0, 2025-09-13)

> "RDF/XML: support of the current 1.2 draft behind the rdf-12 cargo feature
> (directional language strings and triple terms)." [RT1] (0.5.4, 2026-01-24)

Implication: a pim projection that annotates edges must use the RDF 1.2
reifier pattern (`rdf:reifies` + triple term in object position, or the
`{| |}` annotation shorthand), not the 2021 CG-style `<< s p o >>` quoted
triples in subject position. [RT1](sources.md#rt1)

### SPARQL 1.1 conformance

> "Oxigraph implements the following specifications: SPARQL Query, SPARQL
> Update, and SPARQL Federated Query. Turtle, TriG, N-Triples, N-Quads,
> RDF/XML and JSON-LD RDF serialization formats for both data ingestion and
> retrieval. ... RDF Dataset Canonicalization." [RT3](sources.md#rt3)

> "Most implementations are nearly fully conformant with the latest
> recommendations (1.1 for RDF, SPARQL and JSON-LD) with preliminary support
> for 1.2 RDF and SPARQL drafts." [RT3](sources.md#rt3)

> "Oxigraph is in heavy development and SPARQL query evaluation has not been
> optimized yet." [RT3](sources.md#rt3)

> "SPARQL: The property path evaluator was sometime emitting duplicates when
> evaluating disjunctive patterns (a|b). It is now fixed." / "SPARQL: Property
> path evaluation with both start and end variables bound has been
> optimized." [RT1] (0.3.x era entries)

### In-memory store vs RocksDB store

> `Store::new()`: "New in-memory Store without RocksDB." [RT2](sources.md#rt2)

> `Store::open`: "Opens a read-write Store and creates it if it does not
> exist yet." ... "Only one read-write Store can exist at the same time."
> [RT2](sources.md#rt2)

> Struct doc: "An on-disk RDF dataset. Allows querying and updating it using
> SPARQL. It is based on the RocksDB key-value store." [RT2](sources.md#rt2)

> `open`, `open_with_options`, `open_read_only`, `flush`, `optimize`, `backup`
> are each marked "Available on crate feature rocksdb and non-target_family=
> wasm only." [RT2](sources.md#rt2)

> "Default in memory storage is now a brand new implementation based on hash
> sets and linked list. ... It provides proper transaction rollbacks and
> allows concurrent reads while a write transaction is happening. It is now
> used when a Store is created without an underlying storage directory."
> [RT1] (0.4.0-alpha.7, 2024-05-18)

> "The in memory storage stores all quads in a hash set. Similarly to RDFox,
> each quad is also annotated with 4 pointers to the last previously inserted
> quad with the same subject, predicate, object or graph name and an other
> pointer to the last previously inserted quad." [RT4](sources.md#rt4)

> "In the in-memory storage, read isolation is implemented using the MVCC
> approach. However, concurrent writes are not supported yet, only a single
> write transaction is allowed at any time" [RT4](sources.md#rt4)

> "Oxigraph stores its data inside of RocksDB using eleven key-value tables.
> It uses one table (id2str) to fetch the string matching a given unique
> string id, nine tables for different quad orders and one table for the list
> of existing named graphs." [RT4](sources.md#rt4)

> "Rust: The oxigraph crate can now be compiled for wasm32-wasi with the basic
> in-memory backend but without RocksDB." [RT1] (0.3.x)

### Bulk load and memory

> `bulk_loader`: "Creates a bulk loader allowing to load at a lot of data
> quickly into the store." [RT2](sources.md#rt2)

> `load_from_reader` / `load_from_slice`: "This function is atomic, quite slow
> and memory hungry. To get much better performances, you might want to use
> the bulk_loader." [RT2](sources.md#rt2)

> `extend`: "This operation uses a memory heavy transaction internally, use
> the bulk_loader if you plan to add ten of millions of triples." [RT2](sources.md#rt2)

> `start_transaction`: "Note that the transaction keeps the complete set of
> changes into memory, do not use them to load tens of millions of triples."
> [RT2](sources.md#rt2)

> "bulk loader: avoid duplicated each file. It reduces the storage footprint
> by half in some cases." [RT1] (0.5.1)

Absence finding: no published figure for bytes-per-quad of the in-memory
store, and no load-rate benchmark, was found in the README, CHANGELOG, docs.rs
Store page, or the Architecture wiki page. The nearest statement is the term
encoding: "Oxigraph encodes terms using a type byte defining the term 'kind'
and a value composed of at most 32 bytes (except the inlined RDF-star quoted
triples)." [RT4](sources.md#rt4) The README has no benchmark sentence [RT3](sources.md#rt3).

### Query API

> `query`: "Deprecated since 0.5.0: Use SparqlEvaluator interface instead" —
> "Executes a SPARQL 1.1 query." [RT2](sources.md#rt2)

> Example: `SparqlEvaluator::new().parse_query("SELECT ?s WHERE { ?s ?p ?o
> }")?.on_store(&store).execute()?` [RT2](sources.md#rt2)

## rudof / shacl_validation

### Crate identity

> "shacl_validation max 0.2.12 updated 2026-04-22 downloads 47626 | license
> MIT OR Apache-2.0" [RT5](sources.md#rt5)

> "The code can be used as a Rust library but it also contains a binary called
> rudof which can be used as an RDF playground." [RT6](sources.md#rt6)

> "We provide binaries for Linux, Windows, Mac and Docker ... as well as
> Python bindings." [RT6](sources.md#rt6)

> Main modules include: "[shacl_ast] defines the SHACL core Abstract syntax.
> [shacl_validation] contains the code required to validate RDF using SHACL."
> [RT6](sources.md#rt6)

> "Starting from version 0.2.17, all rudof dependencies are version-aligned.
> Therefore, if you need to use a specific dependency, it must match the same
> version used by rudof." [RT6](sources.md#rt6)

> "The use of versions between 0.2.19 and 0.3.0 (inclusive) is discouraged due
> to some problems with the CI/CD pipeline." [RT6](sources.md#rt6)

Observation: docs.rs now also carries a crate named `shacl` (0.3.10) with
the validator API, while `shacl_validation` on crates.io is at 0.2.12 — the
crate layout is in flux. [RT7](sources.md#rt7), [RT5](sources.md#rt5) [uncertain — which crate name is the
supported entry point going forward]

### Validation modes

> "Backend used for the validation. According to the SHACL Recommendation,
> there exists no concrete method for implementing SHACL. Thus, by choosing
> your preferred SHACL Validation Mode, the user can select which engine is
> used for the validation." [RT7](sources.md#rt7)

> "Native — designed for in-memory graphs. Constraints are evaluated with Rust
> logic. When the sparql Cargo feature is enabled, inline sh:sparql
> (SHACL-SPARQL) constraints are routed to the SPARQL execution path so that
> in-memory validation validates them as well. This is the recommended mode
> whenever the data already lives in the process." [RT7](sources.md#rt7)

> "Sparql — designed for validating against a remote SPARQL endpoint. Every
> constraint is translated to SPARQL queries (SELECT/ASK). Use this mode when
> the data graph cannot be loaded in-memory; pick Native otherwise." [RT7](sources.md#rt7)

> CLI: "-S, --shacl-mode <MODE> SHACL validation mode (default = native)
> [possible values: native, sparql]" [RT8](sources.md#rt8)

> CLI: "--backend <BACKEND> RDF data backend selection: memory | qlever |
> endpoint=<URL_OR_NAME>" [RT8](sources.md#rt8)

> CLI: "--recursion-semantics <MODE> SHACL only: whether to accept a recursive
> (cyclic) shape reference, and how to resolve it [possible values: none,
> cautious, brave]" [RT8](sources.md#rt8)

> CLI: "--with-evidences SHACL only: also retain evidence for why (node,
> shape) pairs conform" [RT8](sources.md#rt8)

Absence finding: no oxigraph-backed store is documented for rudof — the
backends are `memory`, `qlever`, and a SPARQL `endpoint` [RT8](sources.md#rt8); the
`shacl_validation` docs.rs module list names a `store` module "for handling
local graphs (serialized), SPARQL endpoints and SHACL shapes graphs" with no
oxigraph mention [RT7 crate index]. Validating an oxigraph projection would
therefore go through serialization (Turtle/N-Triples) into rudof's own graph,
or through oxigraph exposed as a SPARQL endpoint. Not stated in any source:
whether SHACL Core is fully covered; the README and docs.rs give no coverage
table. [uncertain]

## Protégé

> "Protégé is available as a desktop application and as a web-based editor.
> Both are free, open source, and support the OWL 2 Web Ontology Language."
> [RT9](sources.md#rt9)

> "Protégé Desktop is a standalone ontology editor with full support for OWL 2
> and direct connections to description logic reasoners like HermiT and
> Pellet." [RT9](sources.md#rt9)

> "Ontologies can be uploaded and downloaded in RDF/XML, Turtle, OWL/XML, OBO,
> and other formats." [RT9] (WebProtégé)

> "Protégé Desktop is maintained as a community project." [RT9](sources.md#rt9)

Absence finding: the Protégé software page lists no SHACL editing feature and
no TOML/config import; it is an OWL 2 editor with reasoner integration. A
config-file-driven AppSpec would have to be exported to OWL/Turtle to be
opened in Protégé, and changes made there would not round-trip into TOML
without a custom converter. [RT9] (searched page for "SHACL", "TOML",
"import": only ontology imports mentioned.)
