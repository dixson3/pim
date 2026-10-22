---
type: Research Artifact
okf_spec: OKF-RESEARCH
---
# Triangulation

Cross-reference of the three retrieval artifacts (`cluster-engines.md`,
`cluster-execution-model.md`, `cluster-rust-crates.md`). 44 sources scored with
`credibility_scorer.py batch --evergreen` (scores in `sources.json`). Confidence levels:
**consensus** (3+ independent sources agree), **supported** (2 sources), **single-source**,
**[insufficient evidence]**.

## Scoring note

The rubric's domain-authority weight scores `github.com` and project sites as Tier 4
regardless of whether the page is the *primary* source for the artifact it describes
(a crate's own README, docs.rs API listing, or crates.io registry record). Twenty-two
sources land in `questionable` for that reason. For claims about what a crate *is*,
its API names, license, and version, the primary source is the authoritative one; the
synthesizer should treat RC/EX repo and registry sources as reliable for those facts and
apply the `questionable` caution to evaluative claims only. Vendor blogs EX11/EX12 (47)
are advocacy and are cited only as the position they argue.

## F1 — Datalog-family rules express DAG reachability as fixpoint recursion (consensus)

Cozo, Datomic, Soufflé, and the Datalog reference all describe reachability as a base
rule plus a recursive rule evaluated to a fixpoint.

> "The single greatest advantage of Datalog over SQL is that recursive/graph queries area much simpler." [EN3](sources.md#en3)
> "A rule can invoke itself, giving you recursive logic that Datomic evaluates to a fixpoint: it keeps applying the rule until no new facts are derived. The canonical example is reachability in a graph." [EN8](sources.md#en8)
> "Relation `B` has two rules: `B(x,y) :- A(x,y).` and `B(x,y) :- A(x,y), B(y,z).`" [EN10](sources.md#en10)
> "In particular, evaluating Datalog programs always terminates; Datalog is not Turing-complete." [EX13](sources.md#ex13)

SPARQL reaches the same capability with path operators instead of rules:

> "Connectivity between the subject and object by a property path of arbitrary length can be found using the \"zero or more\" property path operator, `*`, and the \"one or more\" property path operator, `+`." [EN11](sources.md#en11)

## F2 — Negation must be stratified; negated atoms bind nothing (consensus)

> "Recursion cannot occur in negated positions (safety rule): `r[a] := not r[a]` is not allowed." [EN1](sources.md#en1)
> "if it found that some strongly connected component contains a stratifying link, the graph is deemed unstratifiable, and the execution aborts." [EN2](sources.md#en2)
> "Such circular definitions are forbidden. Technically, rules involving negation must be stratifiable." [EN10](sources.md#en10)
> "Negated literals do not bind variables." [EN10](sources.md#en10)
> "Datomic will attempt to push the not clause down until all necessary variables are bound, and will throw an ::anom/incorrect anomaly if that is not possible." [EN7](sources.md#en7)
> "Stratified negation can be added to Datalog while retaining its model-theoretic and fixed-point semantics." [EX13](sources.md#ex13)

Implication for a `ready(X) :- task(X), not blocked(X)` rule: the positive domain
(`task(X)`) must be stated explicitly; Cozo's tutorial shows the same closed-world
requirement [EN3](sources.md#en3). Dedalus extends stratification to time [EX1](sources.md#ex1); CALM classifies such
negation as a "point of order" requiring coordination [EX3](sources.md#ex3).

## F3 — Multi-edge-type traversal in pure rules is awkward; host escape hatches are the documented alternative (supported)

> "I can imagine a method that might use mutually recursive rules to do so, but that approach will likely get complicated once you end up with more than 2 or 3 link ‘types’." [EN9](sources.md#en9)
> "Fixed rules take input relations as arguments, apply custom logic to them and produce its output relation. They’re functions that return relations, defined outside the Cozo engine itself (either built-in or loaded from a library or defined by the host language)." [EN3](sources.md#en3)
> "If you are using the Cozo libraries in Rust, Python or NodeJS, or if you are using the standalone executable, you can also easily define custom fixed rules in the hosting environment" [EN4](sources.md#en4)

Two sources (Datomic staff, Cozo docs); the Datomic one is a forum post (56). Marked
**supported**, not consensus.

## F4 — Only Ascent (BYODS) documents evaluating rules over host-owned data structures; every runtime-loaded engine copies data in (supported; absence finding)

> "With BYODS, any relation in an Ascent program can be tagged with a data structure provider" [RC2](sources.md#rc2)
> "the user supplies a data structure which exposes an interface for fact enumeration; Horn clauses are then compiled to joins which perform tuple enumeration indirectly, via a concretization function." [RC3](sources.md#rc3)

Contrast:

> "Reach for `EGraph::update` only when you really need to do reads and writes from Rust (e.g. building rows from non-egglog data, integrating with a Rust-side data structure)." [RC10](sources.md#rc10)
> "interfacing with the machine only with in-memory Strings." [RC8](sources.md#rc8)
> "the intent is that this code can be dropped in the middle of an otherwise normal Rust program, run to completion, and then the results extracted as vectors again." [RC12](sources.md#rc12)
> "Storage — Swappable storage trait for Cozo's storage engine" [RC13](sources.md#rc13)

No evidence found for in-place host data access in steel, rhai, scryer, egglog, crepe,
nemo, or cozo (short of implementing cozo's `Storage` trait). Ascent's mechanism is
compile-time only: rules are fixed when the crate builds [RC1](sources.md#rc1).

## F5 — Crate maturity/license/MSRV (consensus between registry and local finding)

crates.io metadata [RC14](sources.md#rc14) agrees with the local exp-003 table [EX15](sources.md#ex15) on every crate:

| Crate | Version (date) | License | MSRV | Status |
|:--|:--|:--|:--|:--|
| ascent | 0.8.1 (2026-08-29) | MIT | 1.85 | active |
| crepe | 0.2.0 (2025-12-14) | MIT OR Apache-2.0 | – | low activity |
| datafrog | 2.0.1 (2019-01-02) | Apache-2.0/MIT | – | stale |
| egglog | 3.0.0 (2026-08-19) | MIT | – | active |
| cozo | 0.7.6 (2023-12-11) | MPL-2.0 | – | stale |
| nemo | git-only (crates.io `nemo` unrelated) | MIT/Apache [EX15](sources.md#ex15) | – | "unstable" [EN6](sources.md#en6) |
| steel-core | 0.8.3 (2026-08-20) | MIT OR Apache-2.0 | – | pre-1.0 [RC4](sources.md#rc4) |
| rhai | 1.26.1 (2026-09-10) | MIT OR Apache-2.0 | 1.66 | stable 1.x |
| scryer-prolog | 0.10.0 (2025-09-27) | BSD-3-Clause | 1.85 | crates.io lags git [RC9](sources.md#rc9) |

> "Nemo is in heavy development and the current releases should still be considered unstable." [EN6](sources.md#en6)
> "The API is relatively stable, however it may change at any time while pre 1.0." [RC4](sources.md#rc4)
> "Only cozo offers a persisted graph+Datalog store, and it is unmaintained." [EX15](sources.md#ex15)

## F6 — Where execution lives: two coherent camps, both isolate non-determinism (consensus on the boundary, contradiction on the location)

Inside-the-logic camp:

> "We argue that the missing component from these previous languages is a notion of time." [EX1](sources.md#ex1)
> "Bloom is purely declarative: the syntax of a program contains the full specification of its semantics, and there is no need for the programmer to understand or reason about the behavior of the evaluation engine." [EX2](sources.md#ex2)

Outside-the-store camp:

> "Workflow code must be deterministic to support replay. To handle non-deterministic operations like API calls, LLM/AI invocations, database queries, and other external interactions, put them in Activities. Activities execute outside the replay path" [EX10](sources.md#ex10)
> "Every ybeads operation is graph-in → graph-out. create/update/close, edge add/remove, pour, gate-resolve each produce a deterministic set of graph deltas — and nothing else." [EX14](sources.md#ex14)
> "Lisp-as-execution-model. The graph algebra is Lisp-like (closed over its data structure); execution is not (non-deterministic, non-total). Importing eval-semantics would smuggle in determinism the domain does not have." [EX14](sources.md#ex14)

Shared boundary principle (Bloom "points of order" [EX3](sources.md#ex3), Temporal Activities [EX10](sources.md#ex10),
ystack gates [EX14](sources.md#ex14)): the non-monotonic / non-deterministic step is quarantined. The
**contradiction** is whether the control flow around it should be declarative rules
(Dedalus/Bloom) or deterministic host code (Temporal, ystack). Dedalus's target is
distributed protocols, not LLM agents; the ystack note is the only source addressing
stochastic task execution directly — **single-source** for that specific claim.

## F7 — Formula-as-function (insufficient evidence)

beads formulas are declarative templates with variables, deps, gates, aspects, poured
into molecules [EX7](sources.md#ex7) [EX9](sources.md#ex9); execution is dependency readiness [EX8](sources.md#ex8); the local note calls
the formula a "quoted process" and iteration "monotonic growth" with control outside the
store [EX14](sources.md#ex14). No published source was found that models a workflow template as a
first-class function with recursion/loops inside a graph store. `[insufficient evidence]`
— 0 external sources; 1 local design note. The Temporal/Vercel position that "code is
already a DAG" [EX12](sources.md#ex12) [EX11](sources.md#ex11) is the nearest external argument and it concludes the
*opposite* (put the DAG in code, not the code in the DAG).

## F8 — Performance at ~10k nodes / 20k edges (insufficient evidence)

No benchmark at that size was found. Available data:

> "A first try for runtime prediction for XSB and the transitive closure program is to assume a speed of 5.3 ∗ 10 6 rule instances per second." [EN13](sources.md#en13)
> "the relational databases PostgreSQL and SQLite are for most graphs only 3–5 times slower" [EN13](sources.md#en13)
> "there is no single system always being the winner across all Datalog workloads" [EN14](sources.md#en14)
> "there is a large gap between GF and UGF , which suggests efficient deduplication is critical" [EN14](sources.md#en14)
> "Magic set rewriting avoids this problem." [EN2](sources.md#en2)

`[insufficient evidence]` for an absolute number; two peer-reviewed sources (64 each)
give throughput and relative figures only. Any extrapolation to 10k/20k is analytical,
not measured.

## F9 — miniKanren is an embedded, host-language DSL (consensus)

> "miniKanren is a family of Domain Specific Languages for logic programming. … The core miniKanren language is very simple, with only three logical operators and one interface operator." [EX4](sources.md#ex4)
> "At its heart is an original implementation of miniKanren as described in William Byrd's dissertation" [EX6](sources.md#ex6)
> "unlike Prolog, miniKanren uses a complete (interleaving) search strategy by default." [EX5](sources.md#ex5)

The only Rust miniKanren found is `canrun` 0.5.0 (2023-05-31) [RC14](sources.md#rc14), marked stale and
toy-scale in the local finding [EX15](sources.md#ex15).

## Contradictions log

| # | Claim A | Claim B | Resolution |
|:--|:--|:--|:--|
| C1 | Execution semantics belong in the logic (Dedalus/Bloom) [EX1](sources.md#ex1) [EX2](sources.md#ex2) | Execution stays outside a deterministic store (Temporal, ystack) [EX10](sources.md#ex10) [EX14](sources.md#ex14) | Not resolved by evidence; different target domains (distributed protocols vs stochastic agents). Reported as F6. |
| C2 | Graphs should be code (Temporal/Vercel) [EX11](sources.md#ex11) [EX12](sources.md#ex12) | Formulas as declarative templates (beads) [EX7](sources.md#ex7) | Advocacy vs product docs; both are vendor-positioned. Reported as F7 context. |
| C3 | Credibility rubric marks crate READMEs `questionable` | They are primary sources for crate facts | Handled in Scoring note; factual crate claims accepted, evaluative ones flagged. |
