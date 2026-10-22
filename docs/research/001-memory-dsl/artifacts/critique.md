---
type: Research Artifact
okf_spec: OKF-RESEARCH
---
# Red-team critique of Summary.md

Reviewed `Summary.md` against `sources.json` only (no access to plan.yaml). Mechanical
checks: all 41 distinct `[ID]` citations resolve to `sources.json`; three sources (EN12,
EN15, RC9) are in `sources.json` but never cited; tags present: 3 `[uncertain]`, 3
`[gap — …]`, 1 `[background — no source]`.

## Actionable items

| # | Severity | Item | Location | Action for refiner |
|:--|:--|:--|:--|:--|
| R1 | high | The S1 "Analytical note" states a magnitude claim ("low millions at worst … seconds for a full closure") that is model reasoning, not evidence. It is tagged `[background — no source]` but still reads as a finding. | Secondary → S1 | Either remove the magnitude or recast it as an explicit assumption with the arithmetic shown and no engine name attached. |
| R2 | high | Verdict item 1 says Datalog rules "terminate" citing EX13 (Wikipedia, 60) only. Termination is also implied by the fixpoint quotes (EN8) but EX13 is the sole explicit claim; one Tier-4/encyclopedia source for a load-bearing premise. | Verdict §1; Q1 Answer | Add a second source for termination (EN8's fixpoint quote, or EN1's warning that Cozo *cannot* rule out infinite queries when explicit unification is used — which actually qualifies the claim). State the qualification. |
| R3 | medium | "Every runtime-loaded engine … copies data into its own store" is stated as fact for nemo, but the nemo evidence (EN6) only lists file/SPARQL inputs; the Summary elsewhere marks nemo "not found". Overclaim. | Exec summary; Q3 Answer | Narrow to egglog/cozo/scryer where quotes exist; mark nemo as not evidenced. |
| R4 | medium | Q1 table cites egglog's negation as "not covered" but the Executive summary generalises "every surveyed engine" for reachability-as-two-rules; egglog and Nemo have no reachability quote. | Exec summary | Change "every surveyed engine" to name Cozo, Datomic, Soufflé. |
| R5 | medium | Single-source claims not labelled per convention ("Single-source claim [N]"): EN9 (Datomic forum), EX14 (local note) are labelled in prose; RC8 (scryer strings-only), RC4 (steel pre-1.0), EN6 (nemo unstable) are not. | Q3 | Add "single-source" labels or a second source (crates.io RC14 corroborates versions but not the API-shape claims). |
| R6 | medium | Source-selection bias: the only source arguing against lisp-as-execution-model is the operator's own note (EX14). Summary acknowledges this but the Verdict leans on it. The Temporal/Vercel posts are advocacy and cut the other way on "graph vs code". No academic source on agent-orchestration control-flow was retrieved. | S3; Verdict §2 | State explicitly that the S3 evidence base is one operator note plus two vendor posts, and that no neutral source was found; keep `defer` but say the verdict rests on absence of evidence, not on evidence against. |
| R7 | low | Credibility scores printed in the Q1 table as "64/73", "73/56", "56/86" are ambiguous (two sources per row). | Q1 table | Split into per-source scores or drop the column. |
| R8 | low | EN12 (DataScript), EN15 (Logica), RC9 (scryer README) are never cited; either use them or they are padding in sources. | Sources | Cite where relevant (DataScript as in-memory contrast; Logica as compile-to-SQL alternative; RC9 for crates.io-lags-git) or leave uncited and note it. |
| R9 | low | "`[uncertain]`" on `--attach` is correct, but the Q2 Answer still asserts "a step as a call site" without any source — this is the report's own framing. | Q2 Answer | Tag as analytical synthesis or cite EX14's "quoted process" quote directly beside it. |
| R10 | low | The Verdict's "narrow go" and "defer" use different objects (query layer vs formula layer). Fine, but the heading promises one of go/no-go/defer; make the single headline word unambiguous. | Verdict | Keep headline `Defer`; move the query-layer `go` into the reasoning as a scoped recommendation. |

## Checks with no finding

- All cited claims carry a direct quote or sit next to one in the same subsection.
- No `[uncited — possible model knowledge]` beyond R1.
- `questionable` sources (RC1/RC2/RC4/RC5/RC6/RC8/RC14, EX7–EX9, EX14/EX15) are used for
  factual crate/doc statements, consistent with the triangulation Scoring note; evaluative
  use is confined to EX14 (flagged in R6).
- Contradiction C1 is surfaced rather than resolved by fiat.
