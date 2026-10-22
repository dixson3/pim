---
type: Research Artifact
okf_spec: OKF-RESEARCH
---
# Cluster: execution-model (EX)

Retrieval artifact for research questions Q2, S2, S3 (and Q1 for miniKanren). Source
metadata lives in `sources-execution-model.json` (merged into `sources.json`). Local
files are cited path-only (EX14, EX15).

## Method

- Providers: `web_search` (exa backend), `fetch_content` (answer mode), and direct
  local reads of two files named in the plan.
- Queries: "Dedalus Datalog in time and space Alvaro Hellerstein"; "Bloom language
  disorderly programming Hellerstein Alvaro CALM consistency"; "miniKanren relational
  programming The Reasoned Schemer core.logic"; "steveyegge beads formula molecule pour
  variables gate steps"; "Temporal workflow as code vs declarative DAG Airflow comparison
  determinism replay loops recursion"; Wikipedia "Datalog" (stratification, termination).
- Local: `~/Documents/Obsidian/Primary/Incubator/ystack/shared/CONCEPTS.md` §4–§7 (the
  plan named `ystack/ybeads/CONCEPTS.md`; that path does not exist — the file is under
  `ystack/shared/`), and
  `docs/plans/plan-001-james-dixson-c3af0a/findings/exp-003-crate-landscape.md` §4–§5.
- Not found: a published source that frames a *workflow template* (formula) explicitly
  as a lambda/function with recursion; the closest prior art is the "workflow as code"
  (Temporal) and "formula as quoted process" (local CONCEPTS) framings below.

## [EX1](sources.md#ex1) Dedalus: Datalog in Time and Space

- Puts execution (state change, asynchrony) *inside* the logic by adding time.
  > "Dedalus reduces to a subset of Datalog with negation, aggregate functions, successor and choice, and admits an explicit representation of time into the logic language." [EX1](sources.md#ex1)
  > "These details have a semantics outside Datalog, which increases the complexity of the language or its interpretation, and forces programmers to think operationally. We argue that the missing component from these previous languages is a notion of time." [EX1](sources.md#ex1)
  > "stratified monotonic reasoning with negation over time, and efficient evaluation over time via a simple execution strategy." [EX1](sources.md#ex1)

## [EX2](sources.md#ex2) Bloom (CIDR 2011)

- A purely declarative, disorderly language built on Dedalus; a Ruby-embedded DSL.
  > "State is captured in unordered sets. Computation is expressed in logic: an unordered set of declarative rules, each consisting of an unordered conjunction of predicates." [EX2](sources.md#ex2)
  > "Bloom is purely declarative: the syntax of a program contains the full specification of its semantics, and there is no need for the programmer to understand or reason about the behavior of the evaluation engine. Bloom is based on a formal temporal logic called Dedalus [3]." [EX2](sources.md#ex2)

## [EX3](sources.md#ex3) CALM (bloom-lang.net)

- Monotonic rules need no coordination; non-monotonic ones (negation) are "points of order".
  > "Informally, a block of code is logically monotonic if it satisfies a simple property: adding things to the input can only increase the output. By contrast, non-monotonic code may need to “retract” a previous output if more is added to its input." [EX3](sources.md#ex3)
  > "eventual consistency can be guaranteed in any program by protecting non-monotonic statements (“points of order”) with coordination protocols." [EX3](sources.md#ex3)

## [EX4](sources.md#ex4) miniKanren.org

- miniKanren is an *embedded* DSL: three operators plus one interface, hosted in Scheme.
  > "miniKanren is a family of Domain Specific Languages for logic programming. … The core miniKanren language is very simple, with only three logical operators and one interface operator." [EX4](sources.md#ex4)
  > "The core language, using Scheme as the host language, is described in this short, interactive tutorial." [EX4](sources.md#ex4)

## [EX5](sources.md#ex5) Byrd dissertation

- Relational programming; complete search unlike Prolog; tabling for termination.
  > "Relational programming is a discipline of logic programming in which every goal is written as a “pure” relation. Each relation produces meaningful answers, even when all of its arguments are unbound logic variables." [EX5](sources.md#ex5)
  > "unlike Prolog, miniKanren uses a complete (interleaving) search strategy by default." [EX5](sources.md#ex5)

## [EX6](sources.md#ex6) core.logic

- A miniKanren embedded in Clojure, designed for extension.
  > "core.logic offers Prolog-like relational programming, constraint logic programming, and nominal logic programming for Clojure. At its heart is an original implementation of miniKanren" [EX6](sources.md#ex6)
  > "It is designed to be easily extended to forms of logic programming beyond the ones provided." [EX6](sources.md#ex6)

## [EX7](sources.md#ex7) beads: Formulas

- Formulas are declarative templates with variables, deps, gates, aspects.
  > "Formulas are declarative workflow templates." [EX7](sources.md#ex7)
  > "Writing declarative TOML or JSON workflow templates with steps, variables, dependencies, gates, and aspects, then cooking them into protos." [EX7](sources.md#ex7)
  > "Human sign-offs and async waits are expressed with a `[steps.gate]` block, not a step type — see Gates." [EX7](sources.md#ex7)

## [EX8](sources.md#ex8) beads: MOLECULES.md

- Execution semantics are entirely dependency-driven.
  > "Work = issues with dependencies. That's it. No special types needed." [EX8](sources.md#ex8)
  > "Dependencies control execution. `blocks` = sequential. No dep = parallel." [EX8](sources.md#ex8)
  > "Agents execute until blocked. When all ready work is done, the workflow is complete." [EX8](sources.md#ex8)

## [EX9](sources.md#ex9) beads: bd mol

- Pour instantiates a proto; gate-ready discovery drives resume.
  > "A proto is an uninstantiated template (reusable work pattern)" [EX9](sources.md#ex9)
  > "Find molecules where a gate has closed and the workflow is ready to resume." [EX9](sources.md#ex9)
  > "This enables discovery-based resume without explicit waiter tracking. The patrol system uses this to find and dispatch gate-ready molecules." [EX9](sources.md#ex9)

## [EX10](sources.md#ex10) Temporal: Workflow Definition

- Workflow-as-code requires determinism; effects are quarantined in Activities.
  > "Workflow code must be deterministic to support replay. To handle non-deterministic operations like API calls, LLM/AI invocations, database queries, and other external interactions, put them in Activities. Activities execute outside the replay path" [EX10](sources.md#ex10)
  > "If a generated Command doesn't match what it needs to in the existing Event History, then the Workflow Execution returns a non-deterministic error." [EX10](sources.md#ex10)

## [EX11](sources.md#ex11) Temporal blog: fallacy of the graph

- Advocacy for code over graph representations.
  > "There is no practical need to force procedural code into an unnatural graph-based representation." [EX11](sources.md#ex11)
  > "For a long time, representing your logic as a graph or an abstract syntax tree (AST), and augmenting that with persistence operations, was the only way to get this guarantee." [EX11](sources.md#ex11)

## [EX12](sources.md#ex12) Vercel blog

- Same position; notes in-flight versioning pain.
  > "An abstract syntax tree is a DAG. Software itself is a DAG." [EX12](sources.md#ex12)
  > "If I changed my workflow code while runs were still in flight, I was kind of stuck." [EX12](sources.md#ex12)

## [EX13](sources.md#ex13) Wikipedia: Datalog

- Termination, stratified negation, and Prolog contrast.
  > "In particular, evaluating Datalog programs always terminates; Datalog is not Turing-complete." [EX13](sources.md#ex13)
  > "Stratified negation can be added to Datalog while retaining its model-theoretic and fixed-point semantics." [EX13](sources.md#ex13)
  > "While it is syntactically a subset of Prolog, Datalog generally uses a bottom-up rather than top-down evaluation model." [EX13](sources.md#ex13)
  > "Extensions implemented in some Datalog engines, such as algebraic data types, can even make the resulting language Turing-complete." [EX13](sources.md#ex13)

## [EX14](sources.md#ex14) ystack CONCEPTS.md §4–§7 (local)

- Execution is non-deterministic, so no algebra over it; the algebra is at the graph layer.
  > "McCarthy's primitives are pure, total, referentially transparent — that is why you can reason algebraically. An inference step is none of those: run the same task twice, get different results. So there is no algebra over task execution." [EX14](sources.md#ex14)
- Homoiconic growth needs a gate.
  > "A task that emits a new molecule is a macro that expands stochastically and may not terminate." [EX14](sources.md#ex14)
- Iteration is monotonic growth; loop control lives outside the store.
  > "A DAG has no back-edges. ybeads expresses \"refine until good enough\" not as a cycle but as monotonic growth: a node's execution appends new nodes (discovered-from / new edges), unrolling iteration into a trace (like SSA / loop-unrolling). The graph stays acyclic, decidable, and replay-deterministic — but the loop control lives in yharness, not ybeads" [EX14](sources.md#ex14)
- Closed graph-rewrite algebra; formula is a quoted process, not a node.
  > "Every ybeads operation is graph-in → graph-out. create/update/close, edge add/remove, pour, gate-resolve each produce a deterministic set of graph deltas — and nothing else." [EX14](sources.md#ex14)
  > "A formula is a reusable DAG of task relationships — a generic/class, a quoted process (data describing computation not yet run). It is not a node" [EX14](sources.md#ex14)
- Explicit rejection.
  > "Lisp-as-execution-model. The graph algebra is Lisp-like (closed over its data structure); execution is not (non-deterministic, non-total). Importing eval-semantics would smuggle in determinism the domain does not have." [EX14](sources.md#ex14)
  > "A closure binds; a context ref merely suggests." [EX14](sources.md#ex14)

## [EX15](sources.md#ex15) exp-003-crate-landscape.md §4–§5 (local)

- Measured crate table; see cluster-rust-crates for the per-crate use. Key inference:
  > "ascent/crepe fit \"allowed edges, state transitions, validations\" when the rule set is fixed at compile time; cozo/nemo/egglog fit when rules must be user-editable at runtime. Only cozo offers a persisted graph+Datalog store, and it is unmaintained." [EX15](sources.md#ex15)

## Findings by question

### Q2 — Formula as function, step as subroutine; embed execution or keep it outside?

- beads formulas are declarative data: steps, `{{variables}}`, `needs`, gates, aspects;
  `pour` is instantiation [EX7](sources.md#ex7) [EX9](sources.md#ex9). Execution is reduced to dependency readiness
  [EX8](sources.md#ex8). No source describes a formula invoking another formula recursively or a loop
  construct; `--attach` composes protos after spawning [EX9] (`[uncertain]` whether this
  amounts to a call).
- The local design note names the formula a "quoted process" (class) and the molecule
  its instance, and states iteration is monotonic growth with loop control outside the
  store [EX14](sources.md#ex14).
- Prior art splits two ways on where execution lives:
  - *Inside the logic*: Dedalus/Bloom put state change and time into Datalog so that the
    whole program is declarative and analysable (CALM) [EX1](sources.md#ex1) [EX2](sources.md#ex2) [EX3](sources.md#ex3).
  - *Outside the store*: Temporal keeps control flow in deterministic code and quarantines
    effects in Activities [EX10](sources.md#ex10); the local note quarantines stochastic execution in the
    harness and keeps the store a deterministic graph algebra [EX14](sources.md#ex14).
- Both camps agree on one thing: the non-deterministic part must be isolated behind a
  deterministic boundary (Temporal's Activities [EX10](sources.md#ex10); Bloom's "points of order" [EX3](sources.md#ex3);
  ystack's gates [EX14](sources.md#ex14)).
- Datalog is not Turing-complete and always terminates [EX13](sources.md#ex13); a Datalog-family
  *query* layer therefore cannot by itself express unbounded loops/recursion-as-control —
  only recursion-as-fixpoint over data [EX13](sources.md#ex13) [EX1](sources.md#ex1). A Scheme/Lisp host (miniKanren's
  host [EX4](sources.md#ex4)) can.

### S2 — Negation/stratification for blocked/ready rules

- Stratified negation keeps fixpoint semantics [EX13](sources.md#ex13); Dedalus extends it to
  "stratified monotonic reasoning with negation over time" [EX1](sources.md#ex1); CALM classifies the
  negation as a point of order [EX3](sources.md#ex3).

### S3 — Arguments against lisp-as-execution-model

- The local note's three arguments: (1) execution is non-deterministic and non-total so
  eval-semantics would be false; (2) homoiconic macro-expansion is stochastic and may not
  terminate, so it must be gated; (3) a DAG cannot loop, so iteration must be growth with
  control outside the store [EX14](sources.md#ex14).
- Independent corroboration of (1)/(3): Temporal's determinism constraint and Activity
  quarantine [EX10](sources.md#ex10); Bloom's separation of monotonic logic from coordination [EX2](sources.md#ex2) [EX3](sources.md#ex3).
- Counter-position: Temporal/Vercel argue code (not a graph) should be the workflow
  representation — but their "code" is still deterministic-replay code with effects
  outside [EX10](sources.md#ex10) [EX11](sources.md#ex11) [EX12](sources.md#ex12); these are vendor advocacy posts `[uncertain]` as neutral
  evidence.
