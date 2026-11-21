# Initial PIM overview renderer prototype

MIT — James Dixson (dixson3), 2026.

This directory contains authoring and verification machinery, not PIM product semantics, a new skill, or a graph engine. Product explanation lives in [docs/overview](../../../docs/overview/index.html). No script opens a PIM or beads store, commits, or publishes upstream.

## Sources and outputs

- `docs/overview/content.json`: durable prose, six sections, per-block status and source IDs, glossary, diagram references.
- `docs/overview/source-map.json`: repository paths and excerpt ranges. The implementation baseline is frozen at `7fc06d3`; operator-instruction sources are separately hash-pinned current requirements, not evidence from that implementation commit.
- `docs/overview/sources.json`: generated immutable-by-default source pins, complete-file SHA-256s and offline excerpts. Repository sources come from `git show <revision>:<path>`, not uncommitted bytes. Checks also compare the working tree to those hashes.
- Working-tree evidence (added for the PIM EDN tab): a source with `"origin":"working-tree"` and a `note` is read from the working tree and hash-pinned like an operator instruction; it is labelled as not part of the shipped baseline. Blocks citing such work use status `working-tree`, which requires `content.workingTree` (`baseline` commit and a header `note`); the badge reads "Implemented · reviewed source (baseline …)"; the header note records whether that source has been committed locally. A repository source that changed after the baseline may carry `"drift":{"sha256","note"}`: the excerpt stays the baseline text, the check compares the working tree to the drift hash instead, and the source panel shows the note. Drift is an explicit, reviewed acknowledgement, not an auto-refresh. A repository source whose file was moved after the baseline may carry `"moved":{"path","note"}`: the excerpt and pin stay the baseline text read from git, the check reads the working-tree file at the new path (against `drift.sha256` when drift is also acknowledged, else the baseline hash, so a byte-for-byte move needs no drift), a missing file is refused, and the source panel shows the new path and note. A move must name a different path and a note, and is not allowed on `origin` sources.
- `docs/overview/operator-scope.md`: delegated operator requirements and explicitly fictional example context.
- `docs/overview/diagrams/*.candidate.json`: genuine native Archify Architecture inputs. The core/app diagram is repository-backed; the desired-process diagram is explicitly illustrative.
- `docs/overview/diagrams/*.html`: unmodified Archify output. Sibling delivery sidecars preserve byte provenance. The tab shell embeds these pages rather than recreating their SVG.
- `docs/overview/index.html` and `overview.md`: generated product-facing editions. `overview.css` and `overview.js` are the shell's local assets.
- `receipts/`: finalizer receipts, browser evidence, screenshots and review notes. These are tooling evidence, not PIM knowledge sources.

## Repeat a prose build

From the repository root, with Node.js installed:

```sh
node Incubator/authoring-tools/prototype/render.mjs --render
node Incubator/authoring-tools/prototype/render.mjs --check
uv run Incubator/authoring-tools/prototype/test_overview.py
```

The renderer has no package dependencies. It fails on missing sources, missing block status, stale source bytes, invalid ranges, edited native diagram bytes/candidates or stale generated output. Coverage is structural: it cannot establish that every English claim is entailed by its cited passage. Semantic review remains necessary.

Use `--pin` only after deliberately reviewing source/map changes. It is not a “make stale checks green” command. To advance the shipped baseline, update both content/map revisions, inspect changed facts, update diagram evidence, finalize affected diagrams, and re-pin. The current operator policy explicitly does not require backward compatibility or forward migrations during architecture hydration; historical source excerpts retain their historical wording.

At each ADR/hydration milestone, record the content impact and update the explanation or state why no change is needed. Issue #42 owns maintained-overview work; an initial overview does not close that scope.

## Regenerate native diagrams

Use the installed Archify CLI, not a vendored copy. Its path is an argument so it is not tied to this machine:

```sh
node Incubator/authoring-tools/prototype/render-diagrams.mjs /absolute/path/to/archify/bin/archify.mjs
```

The wrapper runs full `finalize` serially, with showcase validation and repository evidence for the core/app map. A fresh timestamped receipt directory prevents overwriting earlier browser evidence. Archify may perform its own update-awareness check during generation; published pages do not need that network connection. Archify 3.2.0 produced the initial artifacts.

After a changed candidate, capture with Archify's `visual-check --summary --require-provenance --out-dir <fresh-directory>` and inspect the images; rerun the shell tests too. The preserved first core/app revision was replaced by a narrower two-column composition after actual mobile inspection found clipping. Its old receipts are historical evidence only. The current core/app receipt is under `receipts/core-app/review-2/`; the current desired-process receipt is under `receipts/desired-process/`.

## Browser tests and portability

`test_overview.py` is a PEP 723 script using uv-managed Python and pinned open-source Playwright. It launches existing Chrome (`ARCHIFY_CHROME` overrides the macOS default); it never downloads a browser or installs a system package. uv may obtain isolated Python dependencies on the first run.

Tests cover desktop 1440×1000 and mobile 390×844, six tab clicks, arrow/Home/End/Space keyboard behavior and focus, direct section/source hashes, browser Back, expanded citations, no-JavaScript anchor fallback, local resources, no automatic external requests, and an offline copy outside the repository. Fault injection operates only in disposable copies under this directory and proves that missing citations and changed source bytes fail. Native Archify finalization additionally measures its own four desktop viewports and light/dark states.

Copy all of `docs/overview/` to publish a portable offline reader. Opening `index.html` via `file://` works; no server, build tool or package is required by readers. Optional GitHub links need a network. Rebuilding source evidence requires repository history and the installed authoring tools. The native delivery sidecars retain original absolute provenance paths; they are audit receipts, not a portable rerun guarantee.

## Limits

The shell has keyboard and semantic-role tests, not a screen-reader or WCAG certification. Browser tests cover Chrome, not Safari/Firefox. Native diagrams are detailed desktop views: at phone widths labels are small and some viewer controls are partially clipped; prose and full-diagram links remain available. No hand-edited native HTML or replacement SVG was used to conceal that limitation. Screenshot capture and automated containment are not proof of mobile legibility or proof of PIM semantics.
