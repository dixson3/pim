---
type: Research Artifact
okf_spec: OKF-RESEARCH
---
# Cluster: engines (EN)

Retrieval artifact for research questions Q1, S1, S2. Source metadata lives in
`sources-engines.json` (merged into `sources.json`).

## Method

- Providers: `web_search` (exa backend) and `fetch_content` (readable/answer mode) on
  known URLs. The exa MCP tools named in `retriever.md` were not available; the harness
  `web_search`/`fetch_content` tools were used instead.
- Queries: "CozoDB Datalog recursive queries graph stratified negation fixed rules";
  "egglog Better Together unifying Datalog and equality saturation PLDI 2023"; "Nemo rule
  engine knowsys stratified negation Datalog in-memory Rust"; "Datomic Datalog rules
  recursive query documentation"; "Datalog engine benchmark transitive closure reachability
  recursive graph query performance comparison Souffle cozo"; "Logica language Datalog
  compiles to SQL recursion"; "Datomic rules recursive transitive closure datalog rule
  example docs".
- Failed: `https://souffle-lang.github.io/negation` returned HTTP 404; the `rules` page
  was used instead.

## [EN1](sources.md#en1) CozoDB: Queries

- CozoScript is a Datalog dialect with two rule kinds: inline (`:=`) and fixed (`<~`).
  > "CozoScript, a Datalog dialect, is the query language of the Cozo database." [EN1](sources.md#en1)
  > "Fixed rules, distinguished by using `<~` to connect the head and the body. The logic used to compute the resulting relation is fixed according to which algorithm or utility is requested." [EN1](sources.md#en1)
- Negation safety and recursion restrictions are explicit.
  > "Recursion cannot occur in negated positions (safety rule): `r[a] := not r[a]` is not allowed." [EN1](sources.md#en1)
  > "When negating rule applications and stored relations, at least one binding must be bound somewhere else in the rule in a non-negated context (another safety rule)." [EN1](sources.md#en1)
- Non-termination is not statically excluded.
  > "It is not even in principle possible for Cozo to rule out all infinite queries without wrongly rejecting valid ones." [EN1](sources.md#en1)

## [EN2](sources.md#en2) CozoDB: Execution (stratification, magic sets, semi-naive)

- Stratification is computed over the rule-dependency graph; an SCC containing a
  stratifying (negation/aggregation/fixed-rule) edge aborts the query.
  > "when an inline rule applies another rule through negation," [EN2] (is a stratifying link)
  > "The strongly connected components of the graph of rules are then determined and tested, and if it found that some strongly connected component contains a stratifying link, the graph is deemed unstratifiable, and the execution aborts." [EN2](sources.md#en2)
- Magic-set rewriting avoids materialising a whole `reachable` relation for a bound query.
  > "Without magic set rewrites, the whole `reachable` relation is generated first, then most of them are thrown away, keeping only those starting from `'A'`. Magic set rewriting avoids this problem." [EN2](sources.md#en2)
- Evaluation is bottom-up semi-naive.
  > "The semi-naïve algorithm is a bottom-up evaluation strategy, meaning that it tries to deduce all facts from a set of given facts." [EN2](sources.md#en2)

## [EN3](sources.md#en3) CozoDB: Tutorial

- Graph stored as a relation; recursion via multiple rule definitions; closed-world
  negation requires an explicit domain.
  > "The single greatest advantage of Datalog over SQL is that recursive/graph queries area much simpler." [EN3](sources.md#en3)
  > "Note that symbols occurring only in negated positions are not considered bound" [EN3](sources.md#en3)
  > "To make our query finite, we have to explicitly give our query a closed world" [EN3](sources.md#en3)
- Fixed rules are host-defined functions over relations.
  > "Fixed rules take input relations as arguments, apply custom logic to them and produce its output relation. They’re functions that return relations, defined outside the Cozo engine itself (either built-in or loaded from a library or defined by the host language)." [EN3](sources.md#en3)

## [EN4](sources.md#en4) CozoDB: Utilities and algorithms

- Graph algorithms are fixed rules gated by a feature flag; hosts can register custom ones.
  > "If you are using the Cozo libraries in Rust, Python or NodeJS, or if you are using the standalone executable, you can also easily define custom fixed rules in the hosting environment" [EN4](sources.md#en4)

## [EN5](sources.md#en5) egglog (PLDI 2023)

- egglog is Datalog plus an extensible equality relation and functions with merge
  expressions; semi-naive incremental evaluation.
  > "egglog is essentially a Datalog engine with two main extensions. First, egglog has a built-in, extensible notion of equality." [EN5](sources.md#en5)
  > "Second, egglog has built-in support for (uninterpreted) functions. From a relational perspective, a function is a relation with a functional dependency from its arguments to its output" [EN5](sources.md#en5)
  > "egglog supports them for free with semi-naïve evaluation (Balbin and Ramamohanarao, 1987), a common technique that makes Datalog incremental." [EN5](sources.md#en5)

## [EN6](sources.md#en6) Nemo (knowsys/nemo)

- In-memory Datalog rule engine in Rust with stratified negation; self-described unstable.
  > "Nemo is a datalog-based rule engine for fast and scalable analytic data processing in memory. It is available as a command-line tool nmo, through bindings to other programming languages, and via a browser-based web application." [EN6](sources.md#en6)
  > "Rules: Datalog dialect with support for stratified negation, datatypes (including numeric comparison and arithmetic functions), aggregates, and existential rules (tuple-generating dependencies)" [EN6](sources.md#en6)
  > "Nemo is in heavy development and the current releases should still be considered unstable." [EN6](sources.md#en6)

## [EN7](sources.md#en7) Datomic: Query Data Reference

- Rules are reusable, composable, data-encoded; multiple heads are logical OR;
  `not` is set difference with a boundness check.
  > "Datomic datalog allows you to package up sets of :where clauses into named rules. These rules make query logic reusable, and also composable, meaning that you can bind portions of a query's logic at query time." [EN7](sources.md#en7)
  > "Rules with multiple definitions will evaluate them as different logical paths to the same conclusion (i.e. logical OR)." [EN7](sources.md#en7)
  > "Not clauses are evaluated like a subquery and return a set of tuples that is used to remove tuples from the query's result set via set difference." [EN7](sources.md#en7)
  > "Datomic will attempt to push the not clause down until all necessary variables are bound, and will throw an ::anom/incorrect anomaly if that is not possible." [EN7](sources.md#en7)

## [EN8](sources.md#en8) trydatomic.org: Rules

- Recursive rules evaluate to fixpoint; need a base case.
  > "A rule can invoke itself, giving you recursive logic that Datomic evaluates to a fixpoint: it keeps applying the rule until no new facts are derived. The canonical example is reachability in a graph." [EN8](sources.md#en8)
  > "Termination isn't the base case's job: Datomic evaluates rules to a fixpoint regardless of shape, even one that cycles back on itself, stopping once a full pass through all definitions derives no new results." [EN8](sources.md#en8)

## [EN9](sources.md#en9) Datomic forum: graph traversal with rules

- Multi-edge-type traversal in rules gets complicated; staff suggest direct datom access.
  > "if you don’t use the same attribute for your ‘edges’ then you’d have to do something more complex to get traversal logic into a rule. I can imagine a method that might use mutually recursive rules to do so, but that approach will likely get complicated once you end up with more than 2 or 3 link ‘types’." [EN9](sources.md#en9)
  > "depending on the size of your graph you may prefer an approach like the one Joshua Davey used here, which utilizes direct datoms access to implement the traversal algorithm." [EN9](sources.md#en9)

## [EN10](sources.md#en10) Soufflé: Rules

- Groundedness, transitive closure example, stratifiable negation, per-rule query plans.
  > "All variables of a rule must be grounded, i.e., a variable must occur at least once as an argument of a positive predicate in the body of a rule." [EN10](sources.md#en10)
  > "Such circular definitions are forbidden. Technically, rules involving negation must be stratifiable." [EN10](sources.md#en10)
  > "Negated literals do not bind variables. For example, `A(x,y) :- R(x), !S(y).` is not valid as the set of values that \"y\" can take is not clear." [EN10](sources.md#en10)

## [EN11](sources.md#en11) SPARQL 1.1 Query (W3C)

- Property paths give arbitrary-length connectivity without rules; cycle-safe; two
  negation forms.
  > "Property paths allow for more concise expressions for some SPARQL basic graph patterns and they also add the ability to match connectivity of two resources by an arbitrary length path." [EN11](sources.md#en11)
  > "Connectivity between the subject and object by a property path of arbitrary length can be found using the \"zero or more\" property path operator, `*`, and the \"one or more\" property path operator, `+`." [EN11](sources.md#en11)
  > "The graph matched may include cycles. Connectivity matching is defined so that matching cycles does not lead to undefined or infinite results." [EN11](sources.md#en11)
  > "The SPARQL query language incorporates two styles of negation, one based on filtering results depending on whether a graph pattern does or does not match in the context of the query solution being filtered, and one based on removing solutions related to another pattern." [EN11](sources.md#en11)

## [EN12](sources.md#en12) DataScript README

- In-memory immutable Datalog engine; queries are index lookups; designed to be ephemeral.
  > "An immutable in-memory database and Datalog query engine in Clojure and ClojureScript." [EN12](sources.md#en12)
  > "Unlike querying a real SQL DB, when you query DataScript, it all comes down to a Hashmap lookup. Or series of lookups. Or array iteration." [EN12](sources.md#en12)

## [EN13](sources.md#en13) Brass & Wenzel: deductive systems vs SQL DBs

- Transitive-closure (TCFF) benchmark; SQL engines are within 3–5x of XSB; a rule-instance
  throughput figure is given; untabled Prolog does not terminate on cyclic graphs.
  > "Although the transitive closure is a typical problem for a logic programming system such as XSB, the relational databases PostgreSQL and SQLite are for most graphs only 3–5 times slower (for PostgreSQL, the worst factor in our TCFF tests was 7.0, for SQLite 9.7)." [EN13](sources.md#en13)
  > "A first try for runtime prediction for XSB and the transitive closure program is to assume a speed of 5.3 ∗ 10 6 rule instances per second." [EN13](sources.md#en13)
  > "Since many of the test graphs are cyclic, a standard Prolog system would not terminate with these programs. We need systems that support tabling to detect repeated calls to the recursively defined predicate." [EN13](sources.md#en13)

## [EN14](sources.md#en14) Datalog systems performance profiling (CEUR Vol-3203)

- No single winner; deduplication dominates recursive workloads.
  > "As shown in Section 3, there is no single system always being the winner across all Datalog workloads, even within the same application domain." [EN14](sources.md#en14)
  > "there is a large gap between GF and UGF , which suggests efficient deduplication is critical to the overall good performance" [EN14](sources.md#en14)

## [EN15](sources.md#en15) Logica (CEUR Vol-3801)

- Datalog compiled to SQL; recursion unrolled or iterated by a Python driver.
  > "Logica (= Logic + aggregation) is a freely available, open-source, feature-enhanced version of Datalog that automatically compiles logic rules to a number of popular SQL platforms (DuckDB, SQLite, PostgreSQL, and BigQuery)." [EN15](sources.md#en15)
  > "(1) use WITH RECURSIVE and Common Table Expressions (CTEs), or (2) unroll recursive rules to a fixed depth. Both approaches have pros and cons, e.g., (1) cannot handle non-linear recursion, while (2) may result in incomplete answers when the recursion depth required exceeds the user-defined “unroll-depth”" [EN15](sources.md#en15)
  > "For predicates requiring deep recursion, Logica will create a JSON-like pipeline object to execute the generated SQL queries via the Python-based Logica Pipeline Driver." [EN15](sources.md#en15)

## Findings by question

### Q1 — Datalog-family languages as a DAG query/traversal DSL

| System | Recursion | Negation | Host extension point | Runs over external graph? |
|:--|:--|:--|:--|:--|
| CozoDB | inline rules, magic sets, semi-naive [EN2](sources.md#en2) | stratified, safety-checked [EN1](sources.md#en1) | fixed rules defined by host [EN4](sources.md#en4) | stored relations only; host rules receive relations [EN3](sources.md#en3) |
| egglog | fixpoint, semi-naive [EN5](sources.md#en5) | not covered in retrieved text | functions with merge expressions [EN5](sources.md#en5) | not covered in retrieved text |
| Nemo | Datalog rules [EN6](sources.md#en6) | stratified [EN6](sources.md#en6) | "bindings to other programming languages" [EN6](sources.md#en6) | file/SPARQL inputs listed [EN6](sources.md#en6) |
| Datomic/DataScript | recursive rules to fixpoint [EN8](sources.md#en8) | `not` = set difference, boundness check [EN7](sources.md#en7) | rules as data; Java/Clojure fns [EN7](sources.md#en7) | DataScript is an in-memory structure [EN12](sources.md#en12) |
| Soufflé | recursive rules, `.plan` [EN10](sources.md#en10) | stratifiable [EN10](sources.md#en10) | compiled to C++ (not quoted here) | not covered |
| SPARQL | property paths `*`/`+` [EN11](sources.md#en11) | NOT EXISTS / MINUS [EN11](sources.md#en11) | none (no rules) [EN11](sources.md#en11) | n/a |
| Logica | unroll or Python-iterated SQL [EN15](sources.md#en15) | not covered | SQL backends [EN15](sources.md#en15) | yes, any SQL table [EN15](sources.md#en15) |

- Every Datalog system surveyed expresses reachability as a two-rule (base + recursive)
  definition evaluated to a fixpoint [EN3](sources.md#en3) [EN8](sources.md#en8) [EN10](sources.md#en10); SPARQL expresses it as a path
  operator instead [EN11](sources.md#en11).
- Multi-edge-type traversal in rule form is reported to get complicated by Datomic staff;
  direct index access is offered as the alternative [EN9](sources.md#en9).
- Host-defined "fixed rules" (Cozo) are the documented route for algorithms outside
  Datalog [EN3](sources.md#en3) [EN4](sources.md#en4).
- `[uncertain]` Whether egglog or Nemo can bind rules to an external, host-owned graph
  without copying: no evidence found in retrieved text (README/paper do not state it).

### S1 — Performance at ~10k nodes / 20k edges

- No evidence found for a benchmark at exactly ~10k nodes / 20k edges. Closest data:
  Brass & Wenzel's TCFF table reports XSB real times from 0.28 s to 103 s across graphs
  up to X10000 and a throughput estimate of 5.3e6 rule instances/s [EN13](sources.md#en13); SQLite and
  PostgreSQL are 3–5x slower than XSB on most graphs [EN13](sources.md#en13); the CEUR profiling paper
  finds no single winner and identifies deduplication as the dominant cost [EN14](sources.md#en14).
- `[uncertain]` Extrapolation: a 20k-edge DAG's transitive closure is bounded by
  nodes×reachable pairs, so at the reported rates this is sub-second for XSB-class
  engines, but no source measures this directly.

### S2 — Negation and stratification (blocked/ready rules)

- Consensus across Cozo, Soufflé, Datomic: negated atoms do not bind variables and must
  be stratifiable; recursion through negation is rejected [EN1](sources.md#en1) [EN2](sources.md#en2) [EN10](sources.md#en10) [EN7](sources.md#en7).
- Closed-world "ready(X) :- task(X), not blocked(X)" needs an explicit positive domain
  (`task(X)`) — Cozo's tutorial demonstrates the same requirement [EN3](sources.md#en3).
- SPARQL offers NOT EXISTS / MINUS without stratification concepts since there is no
  recursion through rules [EN11](sources.md#en11).
