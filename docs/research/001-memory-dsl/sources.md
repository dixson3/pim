---
title: Sources — 001-memory-dsl
created: 2026-10-20
tags:
- research
- 001-memory-dsl
- sources
type: Reference
okf_spec: OKF-RESEARCH
---

# Sources — 001-memory-dsl

Citation format: `[ID](sources.md#id)` from Summary.md and artifacts.

## engines (EN)

### EN1
- **Title:** CozoDB documentation: Queries
- **URL:** https://docs.cozodb.org/en/latest/queries.html
- **Author:** CozoDB project
- **Published:** unknown
- **Credibility:** 73 (verify)
- **Rationale:** domain=77 currency=80 expertise=75 bias=55; basis: official docs
- **Snippet:** CozoScript, a Datalog dialect, is the query language of the Cozo database. Inline rules (:=) and fixed rules (<~).
- **Quote:** > Recursion cannot occur in negated positions (safety rule): `r[a] := not r[a]` is not allowed.

### EN2
- **Title:** CozoDB documentation: Query execution (stratification, magic sets, semi-naive)
- **URL:** https://docs.cozodb.org/en/latest/execution.html
- **Author:** CozoDB project
- **Published:** unknown
- **Credibility:** 73 (verify)
- **Rationale:** domain=77 currency=80 expertise=75 bias=55; basis: official docs
- **Snippet:** Describes DNF canonicalization, stratification over the rule graph, magic-set rewrites and semi-naive bottom-up evaluation.
- **Quote:** > The strongly connected components of the graph of rules are then determined and tested, and if it found that some strongly connected component contains a stratifying link, the graph is deemed unstratifiable, and the execution aborts.

### EN3
- **Title:** CozoDB v0.7 Tutorial (graphs, negation, recursion, fixed rules)
- **URL:** https://docs.cozodb.org/en/latest/tutorial.html
- **Author:** CozoDB project
- **Published:** unknown
- **Credibility:** 73 (verify)
- **Rationale:** domain=77 currency=80 expertise=75 bias=55; basis: official docs
- **Snippet:** Tutorial showing a graph as a stored relation, closed-world negation, recursive reachability, and PageRank as a fixed rule.
- **Quote:** > The single greatest advantage of Datalog over SQL is that recursive/graph queries area much simpler.

### EN4
- **Title:** CozoDB documentation: Utilities and algorithms (fixed rules)
- **URL:** https://docs.cozodb.org/en/latest/algorithms.html
- **Author:** CozoDB project
- **Published:** unknown
- **Credibility:** 73 (verify)
- **Rationale:** domain=77 currency=80 expertise=75 bias=55; basis: official docs
- **Snippet:** Graph algorithms are fixed rules behind the graph-algo feature; custom fixed rules can be defined by the host.
- **Quote:** > If you are using the Cozo libraries in Rust, Python or NodeJS, or if you are using the standalone executable, you can also easily define custom fixed rules in the hosting environment

### EN5
- **Title:** Better Together: Unifying Datalog and Equality Saturation (PLDI 2023)
- **URL:** https://doi.org/10.1145/3591239
- **Author:** Yihong Zhang, Yisu Remy Wang, Oliver Flatt, David Cao, Philip Zucker, Eli Rosenthal, Zachary Tatlock, Max Willsey
- **Published:** 2023-06-06
- **Credibility:** 64 (verify)
- **Rationale:** domain=30 currency=80 expertise=92 bias=75; basis: peer-reviewed
- **Snippet:** egglog is a fixpoint reasoning system unifying Datalog and equality saturation; semi-naive evaluation; merge expressions for functional-dependency repair.
- **Quote:** > egglog is essentially a Datalog engine with two main extensions. First, egglog has a built-in, extensible notion of equality.

### EN6
- **Title:** Nemo README (knowsys/nemo)
- **URL:** https://github.com/knowsys/nemo
- **Author:** Knowledge-Based Systems group, TU Dresden (Ivliev, Gerlach, Meusel, Steinberg, Krötzsch)
- **Published:** unknown
- **Credibility:** 60 (verify)
- **Rationale:** domain=30 currency=80 expertise=92 bias=55; basis: repo README (academic group)
- **Snippet:** Datalog-based in-memory rule engine written in Rust; stratified negation, existential rules; CLI, bindings, browser build.
- **Quote:** > Nemo is a datalog-based rule engine for fast and scalable analytic data processing in memory. It is available as a command-line tool nmo, through bindings to other programming languages, and via a browser-based web application.

### EN7
- **Title:** Datomic Query Data Reference (rules, not clauses)
- **URL:** https://docs.datomic.com/query/query-data-reference.html
- **Author:** Datomic (Cognitect/Nubank)
- **Published:** unknown
- **Credibility:** 73 (verify)
- **Rationale:** domain=77 currency=80 expertise=75 bias=55; basis: official docs
- **Snippet:** Datomic datalog query/rule data format; rules as reusable composable :where clause sets; not-clauses as set difference.
- **Quote:** > Datomic datalog allows you to package up sets of :where clauses into named rules. These rules make query logic reusable, and also composable, meaning that you can bind portions of a query's logic at query time.

### EN8
- **Title:** Learn Datomic Datalog: Rules (recursive rules)
- **URL:** https://trydatomic.org/rules
- **Author:** trydatomic.org (Datomic learning site)
- **Published:** unknown
- **Credibility:** 56 (questionable)
- **Rationale:** domain=30 currency=80 expertise=75 bias=55; basis: tutorial site (unofficial)
- **Snippet:** Recursive rules evaluate to a fixpoint; reachability is the canonical example; a base case is required.
- **Quote:** > A rule can invoke itself, giving you recursive logic that Datomic evaluates to a fixpoint: it keeps applying the rule until no new facts are derived. The canonical example is reachability in a graph.

### EN9
- **Title:** Datomic forum: How to do graph traversal with rules
- **URL:** https://forum.datomic.com/t/how-to-do-graph-traversal-with-rules/132
- **Author:** @marshall (Datomic staff)
- **Published:** 2017-11-07
- **Credibility:** 56 (questionable)
- **Rationale:** domain=30 currency=80 expertise=75 bias=55; basis: vendor forum post by staff
- **Snippet:** Datomic staff note on multi-edge-type traversal via mutually recursive rules and direct datom access as the alternative.
- **Quote:** > if you don’t use the same attribute for your ‘edges’ then you’d have to do something more complex to get traversal logic into a rule. I can imagine a method that might use mutually recursive rules to do so, but that approach will likely get complicated once you end up with more than 2 or 3 link ‘types’.

### EN10
- **Title:** Soufflé documentation: Rules
- **URL:** https://souffle-lang.github.io/rules
- **Author:** Soufflé project
- **Published:** unknown
- **Credibility:** 56 (questionable)
- **Rationale:** domain=30 currency=80 expertise=75 bias=55; basis: official docs
- **Snippet:** Horn-clause rules, groundedness, transitive closure example, stratifiable negation, negated literals do not bind.
- **Quote:** > Such circular definitions are forbidden. Technically, rules involving negation must be stratifiable.

### EN11
- **Title:** SPARQL 1.1 Query Language (W3C Recommendation)
- **URL:** https://www.w3.org/TR/sparql11-query/
- **Author:** W3C SPARQL Working Group
- **Published:** 2013-03-21
- **Credibility:** 86 (high_trust)
- **Rationale:** domain=92 currency=80 expertise=92 bias=75; basis: W3C spec
- **Snippet:** Property paths give arbitrary-length connectivity (*, +, ?); NOT EXISTS and MINUS negation; no rule construct.
- **Quote:** > Property paths allow for more concise expressions for some SPARQL basic graph patterns and they also add the ability to match connectivity of two resources by an arbitrary length path.

### EN12
- **Title:** DataScript README (tonsky/datascript)
- **URL:** https://github.com/tonsky/datascript
- **Author:** Nikita Prokopov (tonsky)
- **Published:** unknown
- **Credibility:** 56 (questionable)
- **Rationale:** domain=30 currency=80 expertise=75 bias=55; basis: repo README
- **Snippet:** Immutable in-memory Datalog engine in Clojure/ClojureScript; queries are hashmap lookups; designed for in-browser app state.
- **Quote:** > An immutable in-memory database and Datalog query engine in Clojure and ClojureScript.

### EN13
- **Title:** Performance Analysis and Comparison of Deductive Systems and SQL Databases (Brass & Wenzel)
- **URL:** https://ceur-ws.org/Vol-2368/paper3.pdf
- **Author:** Stefan Brass, Mario Wenzel (Univ. Halle)
- **Published:** 2019
- **Credibility:** 64 (verify)
- **Rationale:** domain=30 currency=80 expertise=92 bias=75; basis: peer-reviewed workshop paper
- **Snippet:** TCFF/SGFF transitive-closure benchmarks across XSB, YAP, SQLite, PostgreSQL, MariaDB, Jena, Soufflé; XSB ~5.3e6 rule instances/s.
- **Quote:** > Although the transitive closure is a typical problem for a logic programming system such as XSB, the relational databases PostgreSQL and SQLite are for most graphs only 3–5 times slower (for PostgreSQL, the worst factor in our TCFF tests was 7.0, for SQLite 9.7).

### EN14
- **Title:** Towards Better Understanding of the Performance and Design of Datalog Systems
- **URL:** https://ceur-ws.org/Vol-3203/paper10.pdf
- **Author:** CEUR Vol-3203 (Datalog 2.0 workshop) authors
- **Published:** 2022
- **Credibility:** 64 (verify)
- **Rationale:** domain=30 currency=80 expertise=92 bias=75; basis: peer-reviewed workshop paper
- **Snippet:** Profiles RecStep, Soufflé, DDlog on TC/SG workloads; no single winner; deduplication critical.
- **Quote:** > As shown in Section 3, there is no single system always being the winner across all Datalog workloads, even within the same application domain.

### EN15
- **Title:** The Logica System: Elevating SQL Databases to Declarative Data Science Engines
- **URL:** https://ceur-ws.org/Vol-3801/short5.pdf
- **Author:** Evgeny Skvortsov (Google), Yilin Xia, Shawn Bowers, Bertram Ludäscher
- **Published:** 2024
- **Credibility:** 64 (verify)
- **Rationale:** domain=30 currency=80 expertise=92 bias=75; basis: peer-reviewed workshop paper
- **Snippet:** Logica compiles Datalog rules to SQL (DuckDB, SQLite, PostgreSQL, BigQuery); shallow recursion unrolled, deep recursion via Python-driven iteration.
- **Quote:** > Logica (= Logic + aggregation) is a freely available, open-source, feature-enhanced version of Datalog that automatically compiles logic rules to a number of popular SQL platforms (DuckDB, SQLite, PostgreSQL, and BigQuery).

## execution-model (EX)

### EX1
- **Title:** Dedalus: Datalog in Time and Space (UCB/EECS-2009-173)
- **URL:** https://www2.eecs.berkeley.edu/Pubs/TechRpts/2009/EECS-2009-173.pdf
- **Author:** Peter Alvaro, William R. Marczak, Neil Conway, Joseph M. Hellerstein, David Maier, Russell Sears
- **Published:** 2009-12-16
- **Credibility:** 82 (high_trust)
- **Rationale:** domain=92 currency=80 expertise=92 bias=55; basis: peer-reviewed / tech report
- **Snippet:** Dedalus adds explicit logical time to Datalog so that mutable state and asynchronous execution have a declarative semantics; stratified negation over time.
- **Quote:** > Dedalus reduces to a subset of Datalog with negation, aggregate functions, successor and choice, and admits an explicit representation of time into the logic language.

### EX2
- **Title:** Consistency Analysis in Bloom: a CALM and Collected Approach (CIDR 2011)
- **URL:** https://www.cidrdb.org/cidr2011/Papers/CIDR11_Paper35.pdf
- **Author:** Peter Alvaro, Neil Conway, Joseph M. Hellerstein, William R. Marczak
- **Published:** 2011-01
- **Credibility:** 64 (verify)
- **Rationale:** domain=30 currency=80 expertise=92 bias=75; basis: peer-reviewed
- **Snippet:** Bloom: disorderly programming; computation as an unordered set of declarative rules; based on Dedalus; CALM principle links monotonicity to coordination-free consistency.
- **Quote:** > Bloom is designed in the tradition of programming styles that are “disorderly” by nature. State is captured in unordered sets. Computation is expressed in logic: an unordered set of declarative rules, each consisting of an unordered conjunction of predicates.

### EX3
- **Title:** CALM: consistency as logical monotonicity (bloom-lang.net)
- **URL:** https://bloom-lang.net/calm/
- **Author:** Bloom project (UC Berkeley)
- **Published:** unknown
- **Credibility:** 56 (questionable)
- **Rationale:** domain=30 currency=80 expertise=75 bias=55; basis: project site
- **Snippet:** Informal statement of CALM: monotonic code needs no coordination; non-monotonic points of order need coordination.
- **Quote:** > logically monotonic distributed code is eventually consistent without any need for coordination protocols (distributed locks, two-phase commit, paxos, etc.)

### EX4
- **Title:** miniKanren.org
- **URL:** https://minikanren.org/
- **Author:** miniKanren community (Byrd, Friedman et al.)
- **Published:** unknown
- **Credibility:** 56 (questionable)
- **Rationale:** domain=30 currency=80 expertise=75 bias=55; basis: project site
- **Snippet:** miniKanren is a family of embedded DSLs for logic programming with three logical operators and one interface operator; hosted in Scheme and many other languages.
- **Quote:** > miniKanren is a family of Domain Specific Languages for logic programming. The name kanren comes from a Japanese word (関連) meaning "relation". The core miniKanren language is very simple, with only three logical operators and one interface operator.

### EX5
- **Title:** Relational Programming in miniKanren: Techniques, Applications, and Implementations (PhD dissertation)
- **URL:** https://scholarworks.iu.edu/iuswrrest/api/core/bitstreams/27f1ebb8-5114-4fa5-b598-dcfaddfd6af5/content
- **Author:** William E. Byrd (Indiana University)
- **Published:** 2009
- **Credibility:** 86 (high_trust)
- **Rationale:** domain=92 currency=80 expertise=92 bias=75; basis: PhD dissertation
- **Snippet:** Relational programming: every goal a pure relation; complete interleaving search unlike Prolog; tabling for termination.
- **Quote:** > Relational programming is a discipline of logic programming in which every goal is written as a “pure” relation. Each relation produces meaningful answers, even when all of its arguments are unbound logic variables.

### EX6
- **Title:** clojure/core.logic README
- **URL:** https://github.com/clojure/core.logic
- **Author:** Clojure core.logic contributors (David Nolen et al.)
- **Published:** unknown
- **Credibility:** 56 (questionable)
- **Rationale:** domain=30 currency=80 expertise=75 bias=55; basis: repo README
- **Snippet:** core.logic is a miniKanren implementation embedded in Clojure, designed to be extended.
- **Quote:** > core.logic offers Prolog-like relational programming, constraint logic programming, and nominal logic programming for Clojure. At its heart is an original implementation of miniKanren as described in William Byrd's dissertation

### EX7
- **Title:** Formulas — Beads Documentation
- **URL:** https://beads.gascity.com/workflows/formulas
- **Author:** beads project (Steve Yegge / gastownhall)
- **Published:** unknown
- **Credibility:** 56 (questionable)
- **Rationale:** domain=30 currency=80 expertise=75 bias=55; basis: official docs
- **Snippet:** Formulas are declarative TOML/JSON workflow templates with steps, {{variables}}, needs-dependencies, gates, and aspects; cooked into protos, poured into molecules.
- **Quote:** > Formulas are declarative workflow templates.

### EX8
- **Title:** docs/MOLECULES.md — beads
- **URL:** https://github.com/steveyegge/beads/blob/main/docs/MOLECULES.md
- **Author:** beads project
- **Published:** unknown
- **Credibility:** 56 (questionable)
- **Rationale:** domain=30 currency=80 expertise=75 bias=55; basis: repo docs
- **Snippet:** Work = issues with dependencies; molecules are just epics; bonding = adding dependencies; agents execute until blocked.
- **Quote:** > Work = issues with dependencies. That's it. No special types needed.

### EX9
- **Title:** bd mol — Beads CLI reference
- **URL:** https://beads.gascity.com/cli-reference/mol
- **Author:** beads project
- **Published:** unknown
- **Credibility:** 56 (questionable)
- **Rationale:** domain=30 currency=80 expertise=75 bias=55; basis: official docs
- **Snippet:** Proto → pour → Mol; wisp for ephemeral; `bd mol ready --gated` discovers molecules whose gate closed.
- **Quote:** > Pour a proto into a persistent mol - like pouring molten metal into a mold.

### EX10
- **Title:** Temporal: Workflow Definition (deterministic constraints)
- **URL:** https://docs.temporal.io/workflow-definition
- **Author:** Temporal Technologies
- **Published:** unknown
- **Credibility:** 73 (verify)
- **Rationale:** domain=77 currency=80 expertise=75 bias=55; basis: official docs
- **Snippet:** Workflow code must be deterministic for replay; non-deterministic operations go in Activities.
- **Quote:** > Workflow code must be deterministic to support replay. To handle non-deterministic operations like API calls, LLM/AI invocations, database queries, and other external interactions, put them in Activities. Activities execute outside the replay path

### EX11
- **Title:** The fallacy of the graph: Why your next agentic workflow should be code, not a diagram (Temporal blog)
- **URL:** https://temporal.io/blog/the-fallacy-of-the-graph-why-your-next-workflow-should-be-code-not-a-diagram
- **Author:** Maxim Fateev (Temporal)
- **Published:** unknown
- **Credibility:** 47 (questionable)
- **Rationale:** domain=30 currency=80 expertise=55 bias=35; basis: vendor blog (advocacy)
- **Snippet:** Argues durable execution lets procedural code replace graph/AST workflow representations.
- **Quote:** > There is no practical need to force procedural code into an unnatural graph-based representation.

### EX12
- **Title:** The best workflow engine is a programming language (Vercel blog)
- **URL:** https://vercel.com/blog/the-best-workflow-engine-is-a-programming-language
- **Author:** Vercel
- **Published:** unknown
- **Credibility:** 47 (questionable)
- **Rationale:** domain=30 currency=80 expertise=55 bias=35; basis: vendor blog (advocacy)
- **Snippet:** Code is already a DAG; explicit DAG frameworks like Airflow bury logic inside nodes; versioning in-flight workflows is hard.
- **Quote:** > A workflow is a DAG, a directed acyclic graph. Before Temporal (and Cadence before it), nearly every workflow framework made you draw that DAG by hand. Apache Airflow is the canonical example.

### EX13
- **Title:** Datalog — Wikipedia
- **URL:** https://en.wikipedia.org/wiki/Datalog
- **Author:** Wikipedia contributors
- **Published:** unknown
- **Credibility:** 60 (verify)
- **Rationale:** domain=30 currency=80 expertise=75 bias=75; basis: encyclopedia
- **Snippet:** Datalog always terminates, not Turing-complete; stratified negation preserves fixed-point semantics; bottom-up vs Prolog top-down.
- **Quote:** > In particular, evaluating Datalog programs always terminates; Datalog is not Turing-complete.

### EX14
- **Title:** ystack CONCEPTS.md §4–§7 (local note; path-only citation)
- **URL:** file:///Users/james/Documents/Obsidian/Primary/Incubator/ystack/shared/CONCEPTS.md
- **Author:** James Dixson
- **Published:** unknown
- **Credibility:** 56 (questionable)
- **Rationale:** domain=30 currency=80 expertise=75 bias=55; basis: local design note (operator-authored)
- **Snippet:** Local design note: Lisp/McCarthy framing is the right question but execution is not Lisp; DAG cannot loop so iteration is growth; graph layer is a closed rewrite algebra; lisp-as-execution-model deliberately not imported.
- **Quote:** > Lisp-as-execution-model. The graph algebra is Lisp-like (closed over its data structure); execution is not (non-deterministic, non-total). Importing eval-semantics would smuggle in determinism the domain does not have.

### EX15
- **Title:** exp-003-crate-landscape.md §4–§5 (local plan finding; path-only citation)
- **URL:** file:///Users/james/workspace/dixson3/pim/docs/plans/plan-001-james-dixson-c3af0a/findings/exp-003-crate-landscape.md
- **Author:** James Dixson (plan-001 experiment)
- **Published:** 2026-10
- **Credibility:** 56 (questionable)
- **Rationale:** domain=30 currency=80 expertise=75 bias=55; basis: local measured finding (operator-authored)
- **Snippet:** Local measured crate landscape: Datalog/rule engines and embeddable scripting/logic crates with versions, dates, licenses, embed API notes.
- **Quote:** > inferred: ascent/crepe fit "allowed edges, state transitions, validations" when the rule set is fixed at compile time; cozo/nemo/egglog fit when rules must be user-editable at runtime. Only cozo offers a persisted graph+Datalog store, and it is unmaintained.

## rust-crates (RC)

### RC1
- **Title:** Ascent README: Logic programming in Rust
- **URL:** https://github.com/s-arash/ascent
- **Author:** Arash Sahebolamri
- **Published:** unknown
- **Credibility:** 56 (questionable)
- **Rationale:** domain=30 currency=80 expertise=75 bias=55; basis: repo README
- **Snippet:** Datalog-like language embedded in Rust via macros; relations are struct fields assigned by the host; BYODS allows custom backing data structures.
- **Quote:** > Ascent is a logic programming language (similar to Datalog) embedded in Rust via macros.

### RC2
- **Title:** Ascent docs: BYODS
- **URL:** https://s-arash.github.io/ascent/BYODS.html
- **Author:** Arash Sahebolamri
- **Published:** unknown
- **Credibility:** 56 (questionable)
- **Rationale:** domain=30 currency=80 expertise=75 bias=55; basis: official docs
- **Snippet:** Any relation can be tagged with a data-structure provider; providers implement RelIndexRead/RelIndexWrite traits via macros.
- **Quote:** > With BYODS, any relation in an Ascent program can be tagged with a data structure provider

### RC3
- **Title:** Bring Your Own Data Structures to Datalog (OOPSLA 2023)
- **URL:** https://doi.org/10.1145/3622840
- **Author:** Arash Sahebolamri, Langston Barrett, Scott Moore, Kristopher Micinski
- **Published:** 2023-10
- **Credibility:** 64 (verify)
- **Rationale:** domain=30 currency=80 expertise=92 bias=75; basis: peer-reviewed
- **Snippet:** Formalises Datalog over user-supplied data structures with a concretization interface; semi-naive compatible; competitive runtimes.
- **Quote:** > In this approach, the user supplies a data structure which exposes an interface for fact enumeration; Horn clauses are then compiled to joins which perform tuple enumeration indirectly, via a concretization function.

### RC4
- **Title:** Steel README
- **URL:** https://github.com/mattwparas/steel
- **Author:** Matt Paras
- **Published:** unknown
- **Credibility:** 56 (questionable)
- **Rationale:** domain=30 currency=80 expertise=75 bias=55; basis: repo README
- **Snippet:** Embeddable Scheme (bytecode VM), mostly R5RS, pre-1.0 API warning, Rust fn/struct integration via embedding or FFI.
- **Quote:** > Steel is an embeddable scheme interpreter, with a standalone interpreter/REPL included as well. The language is implemented as a bytecode virtual machine. At the moment, it is mostly compliant with R5RS, only missing let-syntax support.

### RC5
- **Title:** Rhai Book: Register a Rust Function
- **URL:** https://rhai.rs/book/rust/functions.html
- **Author:** Rhai project
- **Published:** unknown
- **Credibility:** 56 (questionable)
- **Rationale:** domain=30 currency=80 expertise=75 bias=55; basis: official docs
- **Snippet:** Engine::new, Engine::register_fn with closures, eval/run; shared Rc<RefCell<T>> for environment access.
- **Quote:** > To call these functions, they need to be registered via Engine::register_fn.

### RC6
- **Title:** Rhai README: Embedded Scripting for Rust
- **URL:** https://github.com/rhaiscript/rhai
- **Author:** Rhai project
- **Published:** unknown
- **Credibility:** 56 (questionable)
- **Rationale:** domain=30 currency=80 expertise=75 bias=55; basis: repo README
- **Snippet:** Embedded scripting engine; Scope passes clonable Rust values; compile to AST; MSRV 1.66.
- **Quote:** > Rhai is an embedded scripting language and evaluation engine for Rust that gives a safe and easy way to add scripting to any application.

### RC7
- **Title:** docs.rs: scryer_prolog::Machine
- **URL:** https://docs.rs/scryer-prolog/latest/scryer_prolog/struct.Machine.html
- **Author:** Mark Thom and contributors
- **Published:** unknown
- **Credibility:** 73 (verify)
- **Rationale:** domain=77 currency=80 expertise=75 bias=55; basis: official API docs
- **Snippet:** Machine built via MachineBuilder::build; load_module_string, consult_module_string, run_query -> QueryState.
- **Quote:** > pub fn run_query(&mut self, query: impl Into< String>) -> QueryState<'_>

### RC8
- **Title:** scryer-prolog PR #1880: Programatic use of Machine / Scryer as library
- **URL:** https://github.com/mthom/scryer-prolog/pull/1880
- **Author:** lucksus (merged by mthom)
- **Published:** 2023-11-02
- **Credibility:** 56 (questionable)
- **Rationale:** domain=30 currency=80 expertise=75 bias=55; basis: repo PR
- **Snippet:** Library embedding added by interfacing with the machine only through in-memory strings.
- **Quote:** > These changes make it possible to run Prolog queries on a `Machine` instance in a 3rd-party crate that pulls-in Scryer as a library dependency, interfacing with the machine only with in-memory Strings.

### RC9
- **Title:** Scryer Prolog README
- **URL:** https://github.com/mthom/scryer-prolog
- **Author:** Mark Thom
- **Published:** unknown
- **Credibility:** 56 (questionable)
- **Rationale:** domain=30 currency=80 expertise=75 bias=55; basis: repo README
- **Snippet:** ISO Prolog in Rust; aims to be industrial-strength; crates.io release can lag git.
- **Quote:** > Scryer Prolog aims to become to ISO Prolog what GHC is to Haskell: an open source industrial strength production environment that is also a testbed for bleeding edge research in logic and constraint programming, which is itself written in a high-level language.

### RC10
- **Title:** docs.rs: egglog crate
- **URL:** https://docs.rs/egglog/latest/egglog/
- **Author:** egraphs-good
- **Published:** unknown
- **Credibility:** 73 (verify)
- **Rationale:** domain=77 currency=80 expertise=75 bias=55; basis: official API docs
- **Snippet:** Run programs via EGraph::parse_and_run_program; EGraph::update for Rust-side reads/writes; rust_rule; add_*_primitive.
- **Quote:** > The default path: write your sorts, functions, and rules as an egglog program and run it via `EGraph::parse_and_run_program`. Reach for `EGraph::update` only when you really need to do reads and writes from Rust (e.g. building rows from non-egglog data, integrating with a Rust-side data structure).

### RC11
- **Title:** docs.rs: crepe 0.2.0
- **URL:** https://docs.rs/crepe/latest/crepe/
- **Author:** Eric Zhang
- **Published:** unknown
- **Credibility:** 73 (verify)
- **Rationale:** domain=77 currency=80 expertise=75 bias=55; basis: official API docs
- **Snippet:** Procedural-macro Datalog in Rust.
- **Quote:** > Crepe is a library that allows you to write declarative logic programs in Rust, with a Datalog-like syntax. It provides a procedural macro that generates efficient, safe code and interoperates seamlessly with Rust programs.

### RC12
- **Title:** docs.rs: datafrog
- **URL:** https://docs.rs/datafrog/latest/datafrog/
- **Author:** Frank McSherry / rust-lang
- **Published:** unknown
- **Credibility:** 73 (verify)
- **Rationale:** domain=77 currency=80 expertise=75 bias=55; basis: official API docs
- **Snippet:** Lightweight Datalog engine; Relation/Variable/Iteration over Vec<Tuple>; results extracted as vectors.
- **Quote:** > A lightweight Datalog engine in Rust

### RC13
- **Title:** docs.rs: cozo crate
- **URL:** https://docs.rs/cozo/latest/cozo/
- **Author:** Ziyang Hu
- **Published:** unknown
- **Credibility:** 73 (verify)
- **Rationale:** domain=77 currency=80 expertise=75 bias=55; basis: official API docs
- **Snippet:** DbInstance::new("mem"...) + run_script; FixedRule / SimpleFixedRule traits for host algorithms; swappable Storage trait.
- **Quote:** > This crate provides the core functionalities of CozoDB. It may be used to embed CozoDB in your application.

### RC14
- **Title:** crates.io API: latest versions, release dates, licenses, rust_version (queried 2026-10-20)
- **URL:** https://crates.io/api/v1/crates/{ascent,crepe,datafrog,egglog,cozo,steel-core,rhai,scryer-prolog,nemo,canrun}/versions
- **Author:** crates.io registry metadata
- **Published:** 2026-10-20
- **Credibility:** 56 (questionable)
- **Rationale:** domain=30 currency=80 expertise=75 bias=55; basis: registry metadata (authoritative for license/version)
- **Snippet:** ascent 0.8.1 2026-08-29 MIT rv1.85; crepe 0.2.0 2025-12-14 MIT OR Apache-2.0; datafrog 2.0.1 2019-01-02 Apache-2.0/MIT; egglog 3.0.0 2026-08-19 MIT; cozo 0.7.6 2023-12-11 MPL-2.0; steel-core 0.8.3 2026-08-20 MIT OR Apache-2.0; rhai 1.26.1 2026-09-10 MIT OR Apache-2.0 rv1.66.0; scryer-prolog 0.10.0 2025-09-27 BSD-3-Clause rv1.85; nemo 0.2.1 2015-10-26 MIT (unrelated crate); canrun 0.5.0 2023-05-31 MIT/Apache-2.0 rv1.64.0
- **Quote:** > cozo	0.7.6	2023-12-11	license=MPL-2.0	rust_version=null
