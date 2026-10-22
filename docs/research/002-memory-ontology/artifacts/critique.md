---
type: Research Artifact
okf_spec: OKF-RESEARCH
---
# Red-team critique of Summary.md

Scope: `Summary.md` and `sources.json` only. Items are numbered for the
refiner; severity: **must** (correctness / epistemics), **should**
(strengthen), **minor** (polish).

## A. Correctness of the on-paper artifacts

1. **must** — §1.2 Turtle shapes use `rdf:type` inside `sh:ignoredProperties`
   without declaring the `rdf:` prefix, and list `pim:status` in
   `sh:ignoredProperties` while also constraining it with a property shape.
   Under `sh:closed true` a property with its own `sh:property` shape is
   already permitted; listing it in `sh:ignoredProperties` is redundant and
   misleading. Fix both.
2. **must** — §2.2 query, clause (b): `?evidence pim:supports ?next` binds
   *any* outgoing `supports` edge from `?evidence`, including edges to
   claims unrelated to `?claim`. The reported `?conf` can therefore belong to
   a hop that is not on the chain to X. Constrain `?next` to the chain
   (`?next pim:supportsStrong* ?claim`) or state the limitation.
3. **should** — §2.2 clause (c) `FILTER NOT EXISTS { ?evidence pim:refutes
   ?claim }` only excludes *direct* refutation of X; the prose says "refutes
   anything on the chain". Align prose with the query.
4. **should** — §1.2 shape uses `sh:minInclusive` / `sh:maxInclusive`; these
   components are not among the quoted SHACL extracts. Either cite the spec
   section or mark the two lines as unquoted constructs.
5. **should** — §2.2 states the `<<( ... )>>` triple-term pattern is
   "SPARQL 1.2 syntax as implemented by oxigraph 0.5". The oxigraph evidence
   [RT1](sources.md#rt1) says "triple terms are supported using rdf-12" and that the `{| |}`
   annotation form is evaluated; it does not show the `<<( )>>` nested-pattern
   form being parsed by oxigraph. Mark the exact-syntax claim `[uncertain]`
   or cite an oxigraph test/doc that shows it.

## B. Citation and epistemic hygiene

6. **must** — The report asserts facts about pim itself (AppSpec fields,
   `provenance.toml` kinds/edges, first-class edges with identity,
   journal-is-truth) with no citation. They read as model knowledge. Add a
   local source for the pim description (the plan or spec file that defines
   AppSpec and `provenance.toml`) and cite it at first use in §1, §2.1 and
   §5, or mark `[background — operator brief]`.
7. **must** — §4.1 maps `cites` → `prov:hadPrimarySource`. That term does not
   appear in any quoted PROV-O extract. Mark `[uncited]` or add the PROV-O
   definition quote.
8. **should** — §5 verdict leans on "no Rust implementation of SHACL-AF rules
   was found" and "no oxigraph backend in rudof". Both are absence claims
   whose search scope is one README / one CLI page. State the search scope in
   the report (what was searched, where) so the absence is auditable, or run
   one targeted search each before relying on them.
9. **should** — §3.1 in-memory engine description cites the Architecture wiki
   [RT4](sources.md#rt4), which self-declares "The current answers target the upcoming v0.4
   version". The 0.5 in-memory engine may differ. Add that caveat where
   [RT4](sources.md#rt4) is used for implementation details.
10. **should** — §3.1 "Compiles to wasm32-wasi with the basic in-memory
    backend" comes from a 0.3-era changelog entry [RT1](sources.md#rt1). Current wasm target
    naming and support may have changed; mark as historical or verify.
11. **minor** — EP4 is cited six times but its author is recorded as "not
    extracted from fetched excerpt". Resolve the author list for a
    peer-reviewed source that carries this much weight (edge-collapse claim
    is single-source).

## C. Credibility scoring vs rubric

12. **should** — WC4 (CG Final Report, "not a W3C Standard"), WC5 (CR
    Snapshot), WC6 (Working Draft) and WC8 (WG Note) all score 90/100,
    identical to the four Recommendations. The rubric's Tier 1 is for
    "peer-reviewed journals, .gov, IEEE, ACM ... established textbooks";
    a Working Draft that is "inappropriate to cite ... as other than a work
    in progress" is not equivalent to a Recommendation. The scorer is
    domain-keyed and cannot see status; the report should say so in the
    Sources note and avoid presenting the four non-Recommendation documents
    as equally settled (the body text does this well; the score list does
    not).
13. **minor** — RT5 (crates.io registry metadata) at 55 "questionable" is
    under-rated for a machine-read registry fact (version, licence); the
    note already corroborates it with LP2. No action beyond the existing
    note.

## D. Argument and bias

14. **should** — All five SHACL-vs-OWL comparison sources (CW1..CW5) are
    TopQuadrant/Knublauch. The report acknowledges this and anchors F1 on
    the W3C primer. One retrieval attempt for an OWL-first counter-view
    (e.g. OWL-with-closed-world-reasoner approaches, or integrity
    constraints in OWL / "OWL IC" work) would close the gap or confirm the
    absence. Recommend one gap-fill search; if nothing credible is found,
    record it as an absence with the query used.
15. **should** — §5 "Not integral" cites edge-identity collapse [EP4](sources.md#ep4) as a
    reason. The report's own §2.1 shows the reifier-per-edge convention
    solves this. The argument for "not integral" should rest on transitions
    and readiness (genuinely out of scope) plus the dependency/stability
    points, not on a problem the report already solves.
16. **minor** — The verdict says the projection is "worthwhile" for
    "interoperability and ad-hoc provenance queries" but no source
    demonstrates a consumer that needs the RDF export. The agent-memory
    projects [LP5..LP7] show others *ship* an export, not that anyone
    *consumes* it. Soften to "plausible" or keep the pattern evidence framing.

## E. Unanswered-question handling

17. **minor** — The gap list is good. Add the §A.2/§A.5 query-syntax
    uncertainties to it so the follow-on build plan sees them as
    experiments.

## F. `[uncertain]` tags

18. **should** — §3.2 `[uncertain — which crate name is the supported entry
    point]` is correctly kept. §1.1 "Single-source claim [LP2](sources.md#lp2)" on the LGPL
    / reasoner point should also carry `[uncertain]`, since it was not
    re-verified by this research.

No item requires new primary retrieval except 11 and 14 (both bounded to one
fetch/search each).

## Refiner disposition (2026-10-20)

All 18 items addressed in `Summary.md`: 1–5 (shape prefix/ignored-props,
query `?next` constraint, refutes prose, value-range note, `<<( )>>`
uncertainty), 6 (new local source LP8 cited in the preamble), 7
(`prov:hadPrimarySource` marked `[uncited]`), 8 (search scope stated), 9–10
(RT4 v0.4 caveat, wasm marked historical), 11 (EP4 authors resolved), 12
(status-blind scorer noted), 14 (gap-fill: CW9 Motik/Horrocks/Sattler OWL IC,
CW10 Stardog ICV now SHACL — confirms rather than rebuts), 15 (verdict
argument reworked; edge identity removed as a reason), 16 ("plausible"), 17
(gaps added), 18 (`[uncertain]` on LP2). No new retrieve beads were needed;
both gap-fills were one bounded exa search each.
