# Overview and example diagrams

Open any generated SVG directly in a browser. Each has a visible title, a caption explaining how to read the figure, an accessible image name and a full text description. The walkthrough issue and process figures use corresponding rows. Issue arrows point up to prerequisites. Process arrows follow sequence flows. The UML activities use a filled initial circle, rounded actions, decision diamonds with bracketed guards, open arrowheads and ringed activity finals.

## Reader integration

Read both arrays in [content.json](../content.json).

- The four `diagrams` records are in walkthrough order. Resolve their `file` basenames against `docs/overview/diagrams/`. Keep the issue and process figures side by side when space permits and stack them on narrow screens.
- The four `example_diagrams` records carry repository-relative `file` and `page` paths. Resolve each Markdown image against its source page, match the resulting SVG path to `file`, and render the figure in its `page` chapter. Resolve links from other chapters to that figure’s anchor.
- Each figure uses `title` and `summary` as its visible caption. Inline the SVG and place its `description` paragraphs in a keyboard-operable details element labelled “Read the diagram in words”. Escape metadata as text. The SVG scales to its container with its aspect ratio intact.
- The eight asset files have disjoint IDs, including the two depictions of plan review. If a page inlines one file more than once, prefix the SVG IDs and all references (`aria-labelledby`, `aria-describedby`, and `url(#…)`) per occurrence. Give each figure wrapper its own anchor.
- `sources` contains commit-pinned app definitions and ADRs. `fixtures` contains working-tree example definitions and the calculator driver.

## Rebuild and check

```sh
uv run docs/overview/diagrams/verify.py --build
uv run docs/overview/diagrams/verify.py
```

The generator reads the review nodes, executor roles, guarded flows and layout order from the three review EDNs. The issue view adds two possible correction tickets to the six-ticket approval fixture. The calculator view reads epic membership and prerequisites from `calculator-plan.edn` and checks the two guarded tasks against the mounts, seals and named invocations in `plan_demo.py`.

The verifier uses the Python standard library. It compares the reconstructed SVGs and receipt byte for byte, checks the graph topology and UML symbols, and resolves accessibility and marker references across the eight figures. Run the reader’s browser verifier after assembling the chapters.

`receipt.json` uses version `2`. `content_sha256` covers the exact manifest bytes. Each `sha256` key matches the corresponding manifest `file`. `fixture_sha256` keys are repository-relative paths, including the calculator driver. Rebuild the receipt after an input changes.
