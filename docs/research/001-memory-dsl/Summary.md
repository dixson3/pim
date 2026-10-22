---
title: 'Memory DSL: lisp / prolog / datalog / miniKanren-style traversal and programmability
  over an agent-memory DAG'
idx: '001'
topic: memory-dsl
created: 2026-10-20
status: packaged
tags:
- research
- memory-dsl
- datalog
- prolog
- scheme
- rust
type: Research Report
okf_spec: OKF-RESEARCH
---

# Memory DSL: lisp / prolog / datalog / miniKanren-style traversal and programmability over an agent-memory DAG

Technical report for the operator, feeding the follow-on build plan
(`plan-001-james-dixson-c3af0a`, Issue 7.1). Citations resolve to `sources.md`; direct
quotes are given for each cited claim. Credibility scores are from
`credibility_scorer.py` (see `artifacts/triangulation.md` → Scoring note for the rubric's
known bias against repo-hosted primary sources).

## Executive summary

A Datalog-style rule language is a well-evidenced fit for the *query/traversal* layer
over a DAG of typed nodes and first-class edges: the three engines with documented
reachability examples (Cozo, Datomic, Soufflé) each express it as a two-rule fixpoint,
and stratified negation gives exactly the semantics a `ready(X) :- task(X), not
blocked(X)` rule needs [EN3](sources.md#en3) [EN8](sources.md#en8) [EN10](sources.md#en10) [EX13](sources.md#ex13). SPARQL property paths are the non-rule alternative for plain
transitive traversal [EN11](sources.md#en11). The same evidence shows the limits: Datalog always
terminates and is not Turing-complete [EX13](sources.md#ex13), and multi-edge-type traversal in pure
rules is reported to get complicated beyond two or three edge types, with host-defined
"fixed rules" as the documented escape hatch [EN9](sources.md#en9) [EN3](sources.md#en3) [EN4](sources.md#en4).

On the *programmability* question (formula as function, step as subroutine), no
external prior art models a workflow template as a recursive function inside a graph
store `[gap — additional retrieval found no evidence]`. The two camps that exist both
isolate non-determinism behind a deterministic boundary; they disagree only on whether
the control flow around that boundary is declarative rules (Dedalus/Bloom) or host code
(Temporal; the local ystack note) [EX1](sources.md#ex1) [EX2](sources.md#ex2) [EX10](sources.md#ex10) [EX14](sources.md#ex14). The local note's explicit
rejection of lisp-as-execution-model is single-source but is corroborated on its two
load-bearing premises — non-deterministic execution and acyclic iteration-as-growth —
by Temporal's determinism constraint [EX10](sources.md#ex10) [EX14](sources.md#ex14).

On Rust crates: only Ascent documents evaluating rules over host-owned data structures
(BYODS), and it is compile-time [RC1](sources.md#rc1) [RC2](sources.md#rc2) [RC3](sources.md#rc3). The runtime-loaded engines with
documented data paths (egglog, cozo, scryer-prolog) take data into their own store
[RC10](sources.md#rc10) [RC13](sources.md#rc13) [RC8](sources.md#rc8); nemo's data path was not evidenced in retrieved text.
Licenses are permissive except cozo (MPL-2.0) and scryer-prolog (BSD-3-Clause); cozo and
datafrog are stale; nemo is git-only and self-described unstable; steel is pre-1.0; rhai
is the only stable-1.x scripting host [RC14](sources.md#rc14) [EN6](sources.md#en6) [RC4](sources.md#rc4).

## Evidence map

![Where a memory DSL can sit: harness, rule layer, formula, deterministic store](diagrams/dsl-layers.png)

The diagram places the candidate DSL as a rule/query layer that *reads* the store, keeps
stochastic execution and loop control in the harness, and treats the formula as a quoted
process instantiated by a deterministic `pour`. Source: `diagrams/dsl-layers.d2`.

## Q1 — Can a lisp/prolog/datalog/miniKanren-style language be the query/traversal DSL?

### What the systems do

| System | Traversal construct | Negation | Host extension |
|:--|:--|:--|:--|
| CozoDB | inline recursive rules; magic sets; semi-naive [EN2](sources.md#en2) | stratified, safety-checked [EN1](sources.md#en1) | host-defined fixed rules [EN4](sources.md#en4) |
| egglog | fixpoint Datalog + equality [EN5](sources.md#en5) | not covered in retrieved text | `rust_rule`, primitives [RC10](sources.md#rc10) |
| Nemo | Datalog rules [EN6](sources.md#en6) | stratified [EN6](sources.md#en6) | language bindings [EN6](sources.md#en6) |
| Datomic | recursive rules to fixpoint [EN8](sources.md#en8) | `not` as set difference [EN7](sources.md#en7) | rules as data; Clojure/Java fns [EN7](sources.md#en7) |
| DataScript | in-memory Datalog, index lookups [EN12](sources.md#en12) | not covered | Clojure/JS host [EN12](sources.md#en12) |
| Soufflé | recursive rules, `.plan` [EN10](sources.md#en10) | stratifiable [EN10](sources.md#en10) | compiled C++ (not quoted) |
| Logica | Datalog compiled to SQL; recursion unrolled or iterated [EN15](sources.md#en15) | not covered | SQL engines [EN15](sources.md#en15) |
| SPARQL 1.1 | property paths `*` `+` [EN11](sources.md#en11) | NOT EXISTS / MINUS [EN11](sources.md#en11) | none [EN11](sources.md#en11) |
| miniKanren | relational goals in a Scheme host [EX4](sources.md#ex4) | not covered | host language [EX4](sources.md#ex4) [EX6](sources.md#ex6) |

Per-source credibility scores are listed in `sources.md`.

Recursion is uniformly a base case plus a recursive case evaluated to a fixpoint:

> "A rule can invoke itself, giving you recursive logic that Datomic evaluates to a fixpoint: it keeps applying the rule until no new facts are derived. The canonical example is reachability in a graph." [EN8](sources.md#en8)
> "Relation `B` has two rules: `B(x,y) :- A(x,y).` and `B(x,y) :- A(x,y), B(y,z).`" [EN10](sources.md#en10)

Cozo's execution pipeline is the most completely documented: DNF canonicalisation,
stratification over the rule graph, magic-set rewriting so a bound query does not
materialise the whole closure, then semi-naive evaluation [EN2](sources.md#en2):

> "Without magic set rewrites, the whole `reachable` relation is generated first, then most of them are thrown away, keeping only those starting from `'A'`. Magic set rewriting avoids this problem." [EN2](sources.md#en2)

SPARQL covers arbitrary-length connectivity without rules and is cycle-safe by
definition [EN11](sources.md#en11):

> "The graph matched may include cycles. Connectivity matching is defined so that matching cycles does not lead to undefined or infinite results." [EN11](sources.md#en11)

### Where rules strain

Datomic staff report that traversal across several edge *types* does not fit rules
well (single-source, forum post):

> "if you don’t use the same attribute for your ‘edges’ then you’d have to do something more complex to get traversal logic into a rule. I can imagine a method that might use mutually recursive rules to do so, but that approach will likely get complicated once you end up with more than 2 or 3 link ‘types’." [EN9](sources.md#en9)

Cozo's answer is a host-defined relation-valued function:

> "Fixed rules take input relations as arguments, apply custom logic to them and produce its output relation. They’re functions that return relations, defined outside the Cozo engine itself (either built-in or loaded from a library or defined by the host language)." [EN3](sources.md#en3)

Prolog without tabling does not terminate on cyclic inputs, which is why the benchmark
authors required tabled systems [EN13](sources.md#en13); miniKanren addresses the same concern with a
complete interleaving search and tabling [EX5](sources.md#ex5).

### Answer

Yes for the query/traversal layer, with the Datalog subset (stratified, bottom-up) as the
best-evidenced choice: pure Datalog evaluation terminates [EX13](sources.md#ex13) and engines evaluate
recursive rules to a fixpoint [EN8](sources.md#en8), with the qualification that engines which add
explicit unification or datatypes can admit infinite queries and say so:

> "It is not even in principle possible for Cozo to rule out all infinite queries without wrongly rejecting valid ones." [EN1](sources.md#en1)
> "Extensions implemented in some Datalog engines, such as algebraic data types, can even make the resulting language Turing-complete." [EX13](sources.md#ex13)

Its negation semantics match blocking/readiness rules (F2), and the three engines with
documented examples give reachability in two rules [EN3](sources.md#en3) [EN8](sources.md#en8) [EN10](sources.md#en10). DataScript shows
the same engine model works as an in-memory data structure rather than a database
[EN12](sources.md#en12); Logica shows the compile-to-SQL route and its recursion-depth trade-off [EN15](sources.md#en15).
Prolog and miniKanren add top-down/relational power at the cost of termination
management [EN13](sources.md#en13) [EX5](sources.md#ex5). Typed multi-edge traversal needs either a per-edge-type relation
scheme or a host escape hatch [EN9](sources.md#en9) [EN3](sources.md#en3).

## Q2 — Formula as function, step as subroutine; embed execution or keep it outside?

### What beads formulas are

> "Formulas are declarative workflow templates." [EX7](sources.md#ex7)
> "Writing declarative TOML or JSON workflow templates with steps, variables, dependencies, gates, and aspects, then cooking them into protos." [EX7](sources.md#ex7)
> "A proto is an uninstantiated template (reusable work pattern)" [EX9](sources.md#ex9)
> "Dependencies control execution. `blocks` = sequential. No dep = parallel." [EX8](sources.md#ex8)

`pour` is instantiation with variable substitution; gates are blocking conditions on
steps, not step types [EX7](sources.md#ex7); execution is reduced to readiness [EX8](sources.md#ex8). No source documents
a formula calling another formula recursively or a loop construct; `--attach` composes
protos after spawn [EX9](sources.md#ex9) (single-source; whether that is a "call" is `[uncertain]`).

### The local design position (single-source)

The ystack note frames the formula as a quoted process and the molecule as its instance,
and places iteration and loop control outside the store:

> "A formula is a reusable DAG of task relationships — a generic/class, a quoted process (data describing computation not yet run). It is not a node" [EX14](sources.md#ex14)
> "A DAG has no back-edges. ybeads expresses \"refine until good enough\" not as a cycle but as monotonic growth: a node's execution appends new nodes (discovered-from / new edges), unrolling iteration into a trace (like SSA / loop-unrolling). The graph stays acyclic, decidable, and replay-deterministic — but the loop control lives in yharness, not ybeads" [EX14](sources.md#ex14)
> "A task that emits a new molecule is a macro that expands stochastically and may not terminate." [EX14](sources.md#ex14)

### Prior art on where execution lives

Inside the logic (Dedalus/Bloom, distributed protocols):

> "Dedalus reduces to a subset of Datalog with negation, aggregate functions, successor and choice, and admits an explicit representation of time into the logic language." [EX1](sources.md#ex1)
> "Bloom is purely declarative: the syntax of a program contains the full specification of its semantics, and there is no need for the programmer to understand or reason about the behavior of the evaluation engine." [EX2](sources.md#ex2)

Outside the store (Temporal, durable execution):

> "Workflow code must be deterministic to support replay. To handle non-deterministic operations like API calls, LLM/AI invocations, database queries, and other external interactions, put them in Activities. Activities execute outside the replay path" [EX10](sources.md#ex10)

Both camps quarantine the non-deterministic step: Bloom's "points of order" [EX3](sources.md#ex3),
Temporal's Activities [EX10](sources.md#ex10), ystack's gates [EX14](sources.md#ex14). The disagreement (C1 in
triangulation) is whether the surrounding control flow is rules or code; the evidence
does not resolve it and the domains differ (protocols vs stochastic agents). The
Temporal/Vercel blogs argue code over graph, but they are vendor advocacy (47) and
their "code" is still deterministic-replay code with effects outside [EX11](sources.md#ex11) [EX12](sources.md#ex12).

### Answer

A formula *can* be read as a function (template + variables → instance) and a step as a
call site — this framing is the report's own analytical synthesis of the "quoted
process" description [EX14](sources.md#ex14) and the pour mechanics [EX7](sources.md#ex7) [EX9](sources.md#ex9) — but the evidence
supports doing so only at the level of a deterministic graph-rewrite algebra — pour, gate-resolve, discovered-from growth — not as an eval
loop inside the store [EX14](sources.md#ex14). Loops and recursion are then expressible as *growth*
(unrolled traces) driven by the harness [EX14](sources.md#ex14), which is also how Temporal expresses
them (deterministic code with replay) [EX10](sources.md#ex10). A Datalog layer cannot host unbounded
loops by construction [EX13](sources.md#ex13); a Scheme host can [EX4](sources.md#ex4), which is why the question
reduces to S3. `[gap — additional retrieval found no evidence]` of a published system
that embeds a recursive workflow-template language inside a graph store.

## Q3 — Which Rust crates fit each role?

| Crate | Role | Version (date) | License | MSRV | Embed API | External graph without copy |
|:--|:--|:--|:--|:--|:--|:--|
| ascent | compile-time Datalog | 0.8.1 (2026-08-29) [RC14](sources.md#rc14) | MIT [RC14](sources.md#rc14) | 1.85 [RC14](sources.md#rc14) | `ascent!` relations as fields [RC1](sources.md#rc1) | yes, BYODS traits [RC2](sources.md#rc2) [RC3](sources.md#rc3) |
| crepe | compile-time Datalog | 0.2.0 (2025-12-14) [RC14](sources.md#rc14) | MIT OR Apache-2.0 [RC14](sources.md#rc14) | – | `crepe!` [RC11](sources.md#rc11) | not found |
| datafrog | Datalog engine lib | 2.0.1 (2019-01-02) [RC14](sources.md#rc14) | Apache-2.0/MIT [RC14](sources.md#rc14) | – | `Relation`/`Variable`/`Iteration` [RC12](sources.md#rc12) | no, `Vec<Tuple>` [RC12](sources.md#rc12) |
| egglog | runtime Datalog + EqSat | 3.0.0 (2026-08-19) [RC14](sources.md#rc14) | MIT [RC14](sources.md#rc14) | – | `parse_and_run_program`, `update`, `rust_rule` [RC10](sources.md#rc10) | no, rows built from host data [RC10](sources.md#rc10) |
| cozo | runtime Datalog DB | 0.7.6 (2023-12-11) [RC14](sources.md#rc14) | MPL-2.0 [RC14](sources.md#rc14) | – | `DbInstance::run_script`, `FixedRule` [RC13](sources.md#rc13) | only via custom `Storage` [RC13](sources.md#rc13) |
| nemo | runtime Datalog engine | git-only [RC14](sources.md#rc14) [EX15](sources.md#ex15) | MIT/Apache [EX15](sources.md#ex15) | – | bindings [EN6](sources.md#en6) | not found |
| steel | Scheme host | 0.8.3 (2026-08-20) [RC14](sources.md#rc14) | MIT OR Apache-2.0 [RC14](sources.md#rc14) | – | native fns/structs, FFI [RC4](sources.md#rc4) | via registered fns [RC4](sources.md#rc4) |
| rhai | scripting host | 1.26.1 (2026-09-10) [RC14](sources.md#rc14) | MIT OR Apache-2.0 [RC14](sources.md#rc14) | 1.66 [RC14](sources.md#rc14) | `Engine::register_fn`, `Scope` [RC5](sources.md#rc5) [RC6](sources.md#rc6) | via registered fns / `Rc<RefCell>` [RC5](sources.md#rc5) |
| scryer-prolog | ISO Prolog | 0.10.0 (2025-09-27) [RC14](sources.md#rc14) | BSD-3-Clause [RC14](sources.md#rc14) | 1.85 [RC14](sources.md#rc14) | `MachineBuilder::build`, `consult_module_string`, `run_query` [RC7](sources.md#rc7) | no, facts as text [RC8](sources.md#rc8) |

Key quotes:

> "With BYODS, any relation in an Ascent program can be tagged with a data structure provider" [RC2](sources.md#rc2)
> "the user supplies a data structure which exposes an interface for fact enumeration; Horn clauses are then compiled to joins which perform tuple enumeration indirectly, via a concretization function." [RC3](sources.md#rc3)
> "Reach for `EGraph::update` only when you really need to do reads and writes from Rust (e.g. building rows from non-egglog data, integrating with a Rust-side data structure)." [RC10](sources.md#rc10)
> "These changes make it possible to run Prolog queries on a `Machine` instance in a 3rd-party crate that pulls-in Scryer as a library dependency, interfacing with the machine only with in-memory Strings." [RC8](sources.md#rc8)
> "The API is relatively stable, however it may change at any time while pre 1.0." [RC4](sources.md#rc4)
> "Nemo is in heavy development and the current releases should still be considered unstable." [EN6](sources.md#en6)
> "Only cozo offers a persisted graph+Datalog store, and it is unmaintained." [EX15](sources.md#ex15)
> "The latest crates.io release can be significantly behind the version available in the git repository" [RC9](sources.md#rc9)

The registry snapshot and the local exp-003 table agree on every version, date, and
license (F5) [RC14](sources.md#rc14) [EX15](sources.md#ex15). The crates.io `nemo` package (0.2.1, 2015) is an unrelated
crate [RC14](sources.md#rc14). API-shape statements are single-source where only one page documents
them: scryer's strings-only interface (single-source claim [RC8](sources.md#rc8), corroborated by the
method signatures in [RC7](sources.md#rc7)); steel's pre-1.0 API warning (single-source claim [RC4](sources.md#rc4));
nemo's instability (single-source claim [EN6](sources.md#en6)).

### Answer

- Static rules (allowed edges, readiness, validation): **ascent** — active, MIT, and the
  only crate with a documented path to evaluate over the host's own graph structures
  [RC1](sources.md#rc1) [RC2](sources.md#rc2) [RC3](sources.md#rc3). crepe is the same model with less activity [RC11](sources.md#rc11) [RC14](sources.md#rc14).
- Runtime-editable rules: **egglog** is active and MIT but copies data in and brings
  equality-saturation machinery [RC10](sources.md#rc10) [EN5](sources.md#en5); cozo is stale and MPL [RC14](sources.md#rc14); nemo is
  git-only and unstable [EN6](sources.md#en6) [RC14](sources.md#rc14).
- Scripting host for user-authored traversal/formula logic: **rhai** (stable 1.x, MSRV
  1.66) or **steel** (Scheme, pre-1.0) — both operate on the graph only through
  host-registered functions [RC5](sources.md#rc5) [RC4](sources.md#rc4).
- scryer-prolog is usable as a library but takes facts as consulted text and has a
  BSD-3-Clause license [RC7](sources.md#rc7) [RC8](sources.md#rc8) [RC14](sources.md#rc14). datafrog is stale (2019) [RC14](sources.md#rc14).

## Secondary questions

### S1 — Performance at ~10k nodes / 20k edges

`[gap — additional retrieval found no evidence]` for a measurement at that size. The
nearest peer-reviewed data: XSB computes transitive closure at roughly 5.3e6 rule
instances/s [EN13](sources.md#en13); SQLite/PostgreSQL are 3–5x slower on most graphs [EN13](sources.md#en13); no engine
wins every workload and deduplication dominates cost [EN14](sources.md#en14); magic sets avoid full
materialisation for bound queries [EN2](sources.md#en2).

> "A first try for runtime prediction for XSB and the transitive closure program is to assume a speed of 5.3 ∗ 10 6 rule instances per second." [EN13](sources.md#en13)
> "there is no single system always being the winner across all Datalog workloads, even within the same application domain." [EN14](sources.md#en14)

No magnitude is asserted for the target size. The only defensible statement is
structural: closure cost scales with the number of derived reachable pairs (bounded
above by nodes squared, 10^8 for 10k nodes, and in practice far lower for sparse DAGs),
and bound queries avoid full materialisation via magic sets [EN2](sources.md#en2). Measuring this is
listed under the Verdict's revisit conditions.

### S2 — Negation and stratification for blocking/readiness

Consensus (F2): negated atoms bind nothing, recursion through negation is rejected, and
the engine stratifies or aborts [EN1](sources.md#en1) [EN2](sources.md#en2) [EN10](sources.md#en10) [EN7](sources.md#en7) [EX13](sources.md#ex13).

> "Note that symbols occurring only in negated positions are not considered bound" [EN3](sources.md#en3)
> "Negated literals do not bind variables." [EN10](sources.md#en10)

So `ready(X) :- task(X), not blocked(X)` is well-formed and stratifiable as long as
`blocked` does not depend (transitively) on `ready` through negation; if readiness must
feed back into blocking, the rule set becomes unstratifiable and must be restructured
[EN2](sources.md#en2) [EN10](sources.md#en10). CALM frames such negation as the point where coordination is needed [EX3](sources.md#ex3).

### S3 — Arguments against lisp-as-execution-model

The local note (single-source, operator-authored) gives three:

> "McCarthy's primitives are pure, total, referentially transparent — that is why you can reason algebraically. An inference step is none of those: run the same task twice, get different results. So there is no algebra over task execution." [EX14](sources.md#ex14)
> "A task that emits a new molecule is a macro that expands stochastically and may not terminate." [EX14](sources.md#ex14)
> "Lisp-as-execution-model. The graph algebra is Lisp-like (closed over its data structure); execution is not (non-deterministic, non-total). Importing eval-semantics would smuggle in determinism the domain does not have." [EX14](sources.md#ex14)

Independent corroboration of the premises: Temporal forbids non-deterministic logic in
workflow code and moves LLM calls out to Activities [EX10](sources.md#ex10); Bloom/CALM separate monotonic
logic from the coordination points [EX2](sources.md#ex2) [EX3](sources.md#ex3). No source was found that argues *for*
a Lisp eval loop as the execution model of an agent-memory store.

Evidence-base caveat: the S3 evidence consists of one operator-authored note [EX14](sources.md#ex14) and
two vendor advocacy posts arguing the adjacent "code, not graph" position [EX11](sources.md#ex11) [EX12](sources.md#ex12).
No neutral academic or practitioner source on agent-orchestration control flow was
retrieved. The conclusion below therefore rests on *absence* of evidence for the
lisp-as-execution-model position, not on evidence against it.

## Verdict

**Defer** on "adopt a lisp/prolog/datalog-style DSL as pim's query+formula layer in the
follow-on build plan".

Reasoning:

1. **Query/traversal — recommended, scoped to Datalog semantics (the strongest part of
   the evidence).** Stratified Datalog rules express reachability, readiness and
   blocking cleanly, and pure Datalog evaluation terminates [EN3](sources.md#en3) [EN8](sources.md#en8) [EN10](sources.md#en10) [EX13](sources.md#ex13),
   with the engine-extension caveat quoted under Q1 [EN1](sources.md#en1). This scoped recommendation
   does not change the headline: the compound "query+formula layer" is deferred because
   its second half is unevidenced.
   The concrete Rust path with the fewest copies is Ascent + BYODS for the fixed rule set
   [RC2](sources.md#rc2) [RC3](sources.md#rc3). SPARQL property paths remain the no-new-dependency alternative for
   pure transitive traversal [EN11](sources.md#en11).
2. **Formula/execution layer — defer.** No external prior art supports embedding a
   recursive formula language inside the store `[gap — additional retrieval found no
   evidence]`; the one local source that addresses stochastic agent execution rejects it
   [EX14](sources.md#ex14), and the external systems that do put control flow in code still keep it
   deterministic and effects outside [EX10](sources.md#ex10). Adopting a Lisp/Scheme host (steel) for
   formulas would be a design decision without supporting evidence, on a pre-1.0 crate
   [RC4](sources.md#rc4).
3. **Runtime-editable rule engines — not now.** cozo is stale and MPL, nemo is git-only
   and unstable, egglog copies data and carries EqSat machinery [RC14](sources.md#rc14) [EN6](sources.md#en6) [RC10](sources.md#rc10).

What a `defer` needs to be revisited:

- A measured benchmark of Ascent (and one runtime engine, e.g. egglog) on a synthetic
  pim-shaped DAG at ~10k nodes / 20k edges for closure and bound readiness queries
  (closes S1's gap) [EN13](sources.md#en13) [EN14](sources.md#en14).
- A prototype showing BYODS traits over pim's node/edge store without copying, with the
  readiness/blocking rules stratified (validates F4 against a real store) [RC2](sources.md#rc2).
- A written design for formula-as-growth (pour / gate / discovered-from) that
  demonstrates a loop and a partial application as unrolled traces, so the
  "function/subroutine" framing is tested without an eval loop [EX14](sources.md#ex14) [EX7](sources.md#ex7).
- A steel or rhai spike only if a user-authored traversal need arises that the fixed
  Datalog rules cannot express [RC4](sources.md#rc4) [RC5](sources.md#rc5).

## Unanswered or thinly evidenced

- S1 absolute performance at the target size: not measured by any source.
- Whether egglog or nemo can bind to external data without copying: not stated in
  retrieved text `[uncertain]`.
- beads `--attach` as composition/call semantics: single-source, `[uncertain]`.
- The C1 contradiction (rules vs code for control flow) is left open; domains differ.

## Sources

Full list with credibility scores in `sources.md` (generated from `sources.json`).
Score summary: 3 high_trust, 19 verify, 22 questionable (see Scoring note in
`artifacts/triangulation.md` for why primary repo sources score low under the rubric).
