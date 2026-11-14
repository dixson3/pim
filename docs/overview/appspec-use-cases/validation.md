# AppSpec use-case overview validation

Reviewed 2026-11-07; subsequently restyled as a blog article with a pale off-white background (`#faf9f6`), dark text, and white SVG diagram panels, including when the system prefers dark mode. This record concerns documentation and rendering, not execution of the proposed AppSpecs.

## Results

| Check | Result |
| :-- | :-- |
| Markdown and relative links | Clean for `index.md` and the generated main `overview.md`. |
| YAML parsing | All three sketches parse and contain the four proposed sections. They are not validated against an executable AppSpec v2 schema; none exists here. |
| Mermaid compilation | Five diagrams rendered to SVG using the retained configuration. |
| Browser checks | 16 chapter/theme/viewport combinations: four use cases, light/dark, 1440px/390px. Links and images resolve, no page overflow, no browser exceptions or external requests. |
| Reader interactions | Expand, zoom in, fit width and Escape-to-close passed in both system themes at desktop/mobile widths. Diagrams use embedded `image/svg+xml` data URLs. |
| Overview shell regression | 215 checks passed in a disposable tree populated with the existing pinned implementation-source bytes. New tabs, navigation, offline resources and existing source-check fault injection passed. |
| Current-tree overview freshness | **Fails on pre-existing drift:** `crates/pim-core/src/model.rs` differs from the overview's pinned baseline. The ordinary renderer guard is preserved. This is not a current-source validation pass. |
| Runtime conformance | Not run. BPMN, OWL, beads differential parity, graph replay and crash/concurrency scenarios are proposed acceptance obligations. |

The main overview retains its historical `7fc06d3` implementation baseline. Its four added use-case tabs link to the separate proposal chapters. No existing source pins or historical Archify diagram artifacts were refreshed. The normal current-tree freshness failure must be resolved through a separate review of changed implementation claims; do not re-pin merely to make the check green.

## Rebuild the proposal reader

Run from the repository root. Requires existing Mermaid CLI and pandoc installations.

```sh
for name in journal beads process knowledge guidance; do
  mmdc -q \
    -i "docs/overview/appspec-use-cases/diagrams/$name.mmd" \
    -o "docs/overview/appspec-use-cases/diagrams/$name.svg" \
    -c docs/overview/appspec-use-cases/diagrams/mermaid-config.json \
    -b '#ffffff' -w 1600 || exit
done
pandoc docs/overview/appspec-use-cases/index.md \
  --standalone --toc --toc-depth=2 \
  --template=docs/overview/appspec-use-cases/article-template.html \
  --embed-resources \
  --resource-path=docs/overview/appspec-use-cases \
  -o docs/overview/appspec-use-cases/index.html
```

The reader embeds its stylesheet, JavaScript and SVGs. Its article template supplies the blog layout; JavaScript adds reading progress, active chapter navigation and a zoomable diagram dialog. The prose, navigation links and diagrams remain available without JavaScript. Download links to YAML, Mermaid sources and full-size SVGs require the sibling files. Repository citations require the rest of the repository or GitHub; the reader makes no automatic network request.

The main overview renderer and shell-test instructions remain in the [authoring prototype](../../../Incubator/authoring-tools/prototype/README.md). The new local chapter-link field is validated by the renderer; shell tests derive the tab count from `content.json` rather than assuming six tabs. To reproduce the historical-shell result, use a disposable copy with the main overview files and tooling changes, populate the paths in `sources.json` from their recorded revisions, retain separately pinned operator-instruction bytes, and run the renderer plus shell tests there. Never replace current source files in the working repository with historical bytes.
