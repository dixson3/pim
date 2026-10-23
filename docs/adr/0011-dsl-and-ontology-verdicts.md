# ADR 0011: DSL and ontology verdicts: Datalog-style queries and formula language deferred; OWL/SHACL/SPARQL is an optional export

**Status:** accepted
**Date:** 2026-10-22
**Plan:** plan-001-james-dixson-c3af0a (Issue 7.3)

## Context

ADR 0005 kept two requirements open as research questions instead of building them: a
lisp / prolog / Datalog-style DSL for traversal and programmability, and SPARQL / OWL /
SHACL as an ontology layer (plan objective 8: "to be evaluated, may be orthogonal"). Issue
7.1 and Issue 7.2 ran each one as a `/yf-research` project. Both are now `status: packaged`
on `main`:

- `docs/research/001-memory-dsl/` (epic `pim-mol-jm3`): go / no-go / defer verdict on a
  memory DSL. Covers Q1 traversal, Q2 formula-as-function, Q3 Rust crates, and S1–S3.
- `docs/research/002-memory-ontology/` (epic `pim-mol-jrh`): integral / optional-export /
  orthogonal verdict on OWL / SHACL / SPARQL. Includes one concrete provenance query over
  an oxigraph projection of the `provenance.toml` app.

This record does not redo either report. It records each verdict verbatim, with file and
line, and turns the two verdicts into one list of what the follow-on build plan must
include, defer or drop. It also discharges plan risk R8: "Research tracks (Epic 7) return
'orthogonal' and the SPARQL requirement is dropped without a measurement", whose
mitigation is that "ADR 0011 records the measured gap" (plan.md line 255).

Four outcomes were possible for each track. For the DSL: adopt a DSL for queries and
formulas (go), reject it (no-go), or defer it. For the ontology: make RDF tooling part of
`apply` (integral), ship it as an optional export, or treat it as orthogonal and drop the
SPARQL requirement.

All research citations below are repo-relative paths (`docs/research/...`) with line
numbers into the packaged files on `main`.

## Decision

pim's native core stays authoritative. The follow-on build plan does **not** adopt a
query+formula DSL (001 verdict: **Defer**). It **does** carry OWL/SHACL/SPARQL as an
**optional export** behind a feature flag, never inside `apply` (002 verdict:
**optional-export**). The SPARQL requirement is kept, not dropped. Its one open
obligation is a code measurement, because every result so far is on paper.

Verdicts as written in the reports:

- **001-memory-dsl** (`docs/research/001-memory-dsl/Summary.md` lines 285–286):
  > "**Defer** on "adopt a lisp/prolog/datalog-style DSL as pim's query+formula layer in the
  > follow-on build plan"."
- **002-memory-ontology** (`docs/research/002-memory-ontology/Summary.md` line 567, restated
  at line 56):
  > "**Role of OWL/SHACL/SPARQL in pim's follow-on build plan: optional-export.**"

Rules the follow-on build plan must follow:

**Include**

- **Queries stay structured Rust over the `Projection`** (ADR 0005 unchanged). Readiness
  and blocking stay Rust functions. The research confirms these are stratified Datalog
  semantics (`ready(X) :- task(X), not blocked(X)`; 001 Summary lines 251–262), so they
  should be written and tested as rules that could later run in a Datalog engine. That
  means no recursion through negation.
- **An optional RDF 1.2 projection feature** (002 Summary lines 599–605):
  - The projection is rebuilt from the journal into oxigraph's in-memory `Store::new()`.
    It is never `Store::open`, which would be a second persistent copy (lines 422–429).
  - Mint one reifier IRI per pim edge id and emit the asserted edge explicitly
    (lines 283–308).
  - Threshold-derived predicates such as `supportsStrong` are projection parameters.
  - Generate SHACL Core shapes from the AppSpec TOML, for static rules only (kinds, label
    sets, required props, closed props; lines 141–150).
  - Write a PROV-O / P-Plan vocabulary mapping document (lines 484–511, 258–277).
  - Pin oxigraph features `rdf-12` / `sparql-12` (line 401–402).
- **A gating code experiment before that feature is committed.** It is the R8 measurement
  (see below). Run the §2.2 provenance query on oxigraph 0.5.x over a projection of a
  synthetic `provenance.toml` journal, and record three things: in-memory footprint,
  rebuild time per 10^5 journal events, and whether the query parses and returns the
  expected rows.

**Defer** (each has a stated revisit condition)

- **A Datalog rule engine.** Ascent + BYODS is the named candidate (001 Summary lines
  296–298). Revisit after two things exist: a measured benchmark at about 10k nodes / 20k
  edges for closure and bound readiness queries, and a BYODS prototype over pim's
  node/edge store with no copying (lines 311–315). ADR 0007's ascent-vs-rhai comparison
  (Issue 3.4) is the in-plan input to this.
- **A formula/execution language** (formula as function, step as subroutine). Loops and
  recursion stay *growth*: pour / gate-resolve / discovered-from, with loop control in the
  harness (001 Summary lines 175–184, 299–305). Revisit with a written formula-as-growth
  design that shows a loop and a partial application as unrolled traces (lines 316–318).
  This matches the trigger + re-pour loop in Issue 5.2 / ADR 0009.
- **A scripting host (steel or rhai) for user-authored traversal.** Spike it only if a
  need comes up that the fixed rules cannot express (001 Summary lines 319–320).
- **SHACL-SPARQL transition checks over a journal-event projection, and SHACL-AF rules**
  (002 Summary lines 606–608). Transition enforcement and readiness stay in pim's
  `apply` / Rust.

**Drop**

- **Runtime-editable rule engines for now.** cozo is stale and MPL; nemo is git-only and
  unstable; egglog copies data in (001 Summary lines 306–307).
- **Lisp-as-execution-model**, meaning an eval loop inside the store (001 Summary lines
  264–281; rests on absence of contrary evidence, see Consequences).
- **OWL as a validation layer, Protégé as an AppSpec authoring workflow, and the unqualified
  "SPARQL is the wrong shape" prior** (002 Summary lines 609–611).

### R8: the measured / on-paper provenance-query gap

R8 did not happen. The verdict is optional-export, not orthogonal, and the SPARQL
requirement survives. It survives on **on-paper** evidence only. The gap is recorded here
so the follow-on plan cannot treat it as measured:

| Aspect | Status | Source |
| :-- | :-- | :-- |
| oxigraph in-memory store works as an in-process SPARQL layer over an exported projection | **API confirmed from README, not executed.** exp-003 labels this "measured", but its basis is "oxigraph README shows `Store::new()` + `SparqlEvaluator::new()`". | exp-003 line 80; 002 Summary lines 392–394 |
| The concrete provenance query (all evidence transitively supporting claim X, every hop confidence ≥ 0.7, with on-chain hop confidence and cited sources) | **Written, not run.** Expressible once the projection pre-computes `supportsStrong`. | 002 Summary lines 312–352, 373–375 |
| Per-hop `confidence ≥ 0.7` inside a `+` path | **Not expressible** in SPARQL. Must be materialised at projection time. | 002 Summary line 364 |
| "Net support" (sum/min of confidence along a path) | **Not expressible** in SPARQL. Belongs in pim's Rust query layer. | 002 Summary line 369 |
| `refutes` on intermediate chain nodes | **Partial**: direct refutation of X only. | 002 Summary line 370 |
| Exact `<<( ... )>>` nested-pattern syntax on oxigraph 0.5.x; `supportsStrong*` zero-length behaviour | **Uncertain**. Must be verified in code. | 002 Summary lines 316–318, 623–626 |
| In-memory footprint, bulk-load rate, rebuild time | **No figure in any source.** Must be measured. | 002 Summary lines 417–420, 603–605, 615–616 |
| Syntax stability | **Caveat**: SPARQL 1.2 is a Working Draft; RDF 1.2 is a CR. | 002 Summary line 371 |

The gap, then: no SPARQL query has been executed against an oxigraph projection of pim
data, and no performance or footprint number exists. The include list above makes that
measurement a gate before the RDF export feature is committed. If the experiment fails
(the query does not parse, or the footprint is unacceptable), the outcome is a superseding
ADR that downgrades the verdict with numbers. It is never a silent drop.

## Consequences

- **Easier.** The follow-on plan has a short, fixed scope for this area. It adds no new
  query language and no rule engine. Readiness and transitions stay in Rust, where ADRs
  0003–0005 already put them. RDF work is isolated behind a feature flag, so `pim-core`
  gains no RDF dependency, and the journal-is-truth stance (ADR 0001) is kept: the RDF
  store is a disposable cache.
- **Harder.** Writing readiness and blocking as stratifiable rules in Rust is a discipline,
  not a compiler check. Because the export depends on in-flux pieces, its schema needs
  versioning: RDF 1.2 CR, the SPARQL 1.2 WD, oxigraph feature gates, and unresolved rudof
  crate naming (`shacl_validation` 0.2.12 vs `shacl` 0.3.10; 002 triangulation
  contradiction 4).
- **Evidence caveats carried forward.**
  - 001's rejection of lisp-as-execution-model rests on one operator-authored note plus two
    vendor posts. The report states that it is "absence of evidence for the
    lisp-as-execution-model position, not on evidence against it" (001 Summary lines
    277–281; critique R6). C1 (rules vs code for control flow) is unresolved.
  - 002's agent-memory convergence evidence is three low-tier projects that *ship* an RDF
    export. No source shows a consumer that needs one (002 Summary lines 60–62; critique
    item 16).
  - 002's two absence claims have a bounded search scope: no Rust SHACL-AF, and no oxigraph
    backend in rudof (002 Summary lines 627–629).
- **Owed.**
  - The R8 code experiment (oxigraph query, footprint, rebuild time).
  - The Datalog benchmark at 10k/20k and the BYODS prototype, if a rule engine is to be
    reconsidered.
  - A formula-as-growth design document.
  - Issue 8.1 (`docs/architecture.md`) must carry the include / defer / drop lists above
    into the follow-on plan objective and the deferred list.

## Evidence

| Claim | Source | Quote |
| :-- | :-- | :-- |
| 001 verdict | [001 Summary §Verdict](../research/001-memory-dsl/Summary.md) lines 285–286 | "**Defer** on "adopt a lisp/prolog/datalog-style DSL as pim's query+formula layer in the follow-on build plan"." |
| Query layer is recommended, scoped to Datalog, but does not change the headline | [001 Summary §Verdict](../research/001-memory-dsl/Summary.md) lines 290–295 | "This scoped recommendation does not change the headline: the compound "query+formula layer" is deferred because its second half is unevidenced." |
| Ascent + BYODS is the fewest-copy Rust path | [001 Summary §Verdict](../research/001-memory-dsl/Summary.md) lines 296–297 | "The concrete Rust path with the fewest copies is Ascent + BYODS for the fixed rule set" |
| Only Ascent evaluates over host-owned data | [001 triangulation F4](../research/001-memory-dsl/artifacts/triangulation.md) lines 72–75 | "No evidence found for in-place host data access in steel, rhai, scryer, egglog, crepe, nemo, or cozo … Ascent's mechanism is compile-time only" |
| Formula/execution layer deferred | [001 Summary §Verdict](../research/001-memory-dsl/Summary.md) lines 299–301 | "No external prior art supports embedding a recursive formula language inside the store" |
| Runtime engines not now | [001 Summary §Verdict](../research/001-memory-dsl/Summary.md) lines 306–307 | "cozo is stale and MPL, nemo is git-only and unstable, egglog copies data and carries EqSat machinery" |
| No performance number at target size | [001 triangulation F8](../research/001-memory-dsl/artifacts/triangulation.md) lines 138–140 | "`[insufficient evidence]` for an absolute number … Any extrapolation to 10k/20k is analytical, not measured." |
| S3 rests on absence of evidence | [001 Summary §S3](../research/001-memory-dsl/Summary.md) lines 280–281 | "The conclusion below therefore rests on *absence* of evidence for the lisp-as-execution-model position, not on evidence against it." |
| Headline kept as Defer after critique | [001 critique R10](../research/001-memory-dsl/artifacts/critique.md) line 25 | "Keep headline `Defer`; move the query-layer `go` into the reasoning as a scoped recommendation." |
| 002 verdict | [002 Summary §Verdict](../research/002-memory-ontology/Summary.md) line 567 | "**Role of OWL/SHACL/SPARQL in pim's follow-on build plan: optional-export.**" |
| Not integral: transitions and readiness are outside the Recommendation-track subset | [002 Summary §Verdict](../research/002-memory-ontology/Summary.md) lines 571–576 | "Not **integral**, because the two things pim's `apply` must enforce that go beyond static shape are not in the Recommendation-track subset" |
| Not orthogonal: clean mapping, concrete value | [002 Summary §Verdict](../research/002-memory-ontology/Summary.md) lines 588–590 | "Not **orthogonal**, because the mapping is clean and the value is concrete: AppSpec's static rules translate one-to-one to SHACL Core" |
| Include / defer / drop lists | [002 Summary §Verdict](../research/002-memory-ontology/Summary.md) lines 599–611 | "**Include (optional feature flag):** an RDF 1.2 projection rebuilt from the journal into `Store::new()` … Code experiment required before commitment: in-memory footprint and rebuild time per 10⁵ journal events `[gap — no published figures]`." |
| Per-hop filter not expressible in a path | [002 Summary §2.3](../research/002-memory-ontology/Summary.md) line 364 | "Per-hop `confidence ≥ 0.7` *inside* `+` \| **no**" |
| Query expressible with projection-time predicate | [002 Summary §2.3](../research/002-memory-ontology/Summary.md) lines 373–375 | "Net: the query is expressible once the projection pre-computes the threshold predicate. Confidence-weighted path scoring is not a SPARQL problem; it belongs in pim's Rust query layer." |
| oxigraph syntax uncertain until code | [002 Summary §2.2](../research/002-memory-ontology/Summary.md) lines 316–318 | "whether its parser accepts the exact `<<( ... )>>` nested-pattern spelling below is `[uncertain — not shown in any oxigraph source; verify in the code experiment]`" |
| No footprint / load-rate figures | [002 Summary §3.1](../research/002-memory-ontology/Summary.md) lines 417–420 | "**No footprint or load-rate number exists in any oxigraph source** … `[gap — memory footprint and bulk-load speed must be measured]`" |
| "Measured" in exp-003 is a README reading | [exp-003 §6](../plans/plan-001-james-dixson-c3af0a/findings/exp-003-crate-landscape.md) line 80 | "**measured:** oxigraph README shows `Store::new()` + `SparqlEvaluator::new()` — yes, it works as an in-process query layer over an exported projection loaded from Turtle/N-Quads." |
| "Wrong shape" prior replaced | [002 triangulation F13](../research/002-memory-ontology/artifacts/triangulation.md) lines 296–298 | "\"Overkill\" is not evaluable from sources; \"wrong shape\" is partly right (edge props) and partly wrong (transitive walks). Replace the prior with F6/F7." |
| 002 critique fully dispositioned | [002 critique](../research/002-memory-ontology/artifacts/critique.md) line 120 | "All 18 items addressed in `Summary.md`" |
| R8 risk and mitigation | [plan Risks](../plans/plan-001-james-dixson-c3af0a/plan.md) line 255 | "7.2 must evaluate oxigraph over an exported projection with a concrete provenance query, even if only on paper; ADR 0011 records the measured gap" |
| ADR 0005 handed SPARQL to this record | [ADR 0005](0005-queries-in-rust-no-duckdb.md) lines 45–49 | "Issue 7.2 must evaluate one concrete provenance query over an oxigraph projection of the `provenance.toml` app and return an *integral / optional-export / orthogonal* verdict, recorded in ADR 0011." |
| Both reports packaged | [001 index](../research/001-memory-dsl/index.md) line 6; [002 index](../research/002-memory-ontology/index.md) line 7 | "status: packaged" |
