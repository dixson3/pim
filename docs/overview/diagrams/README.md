# PIM overview diagrams

The release example follows the `work` namespace in the issue tutorial. Select a node to read its role. The arrows show stored edge direction, including the `blocks` edges from Publish draft to its prerequisites. The publication example follows the `accept` branch of `reviews/publish`. Its lanes distinguish the reusable template, PIM operations and the worker that performs each task.

## Embed

Read `index.json` in order. Each `file` is a complete offline HTML viewer relative to this directory. Assign its UTF-8 contents to `iframe.srcdoc`, use `sandbox="allow-scripts"`, and set the iframe title from `title`. The `summary` field is the text equivalent for readers who skip the interactive diagram. Each `candidate` is the editable native Archify JSON. Its elements carry line-level `sources` at `meta.repository.revision`. The manifest lists their distinct repository-relative paths for the overview pin check.

## Rebuild and verify

From the checkout root, run either command with the Archify 3.3.5 skill and Google Chrome installed. `ARCHIFY_HOME` can point to an alternative installation of the same skill version. The default is `~/.agents/skills/archify`. The verification environment used Node 24.21.0, Chrome 159.0.8154.59, uv 0.13.13, Python 3.14.10 and Playwright 1.66.0. uv resolves the script's pinned Playwright dependency. Readers need only a browser.

```sh
uv run docs/overview/diagrams/verify.py --build
uv run docs/overview/diagrams/verify.py
```

`--build` refreshes the HTML files and `receipt.json` after both candidates pass. The second command rebuilds in a temporary directory, compares the output byte for byte, checks that each cited file still matches the pinned Git revision, and compares the receipt. Both commands run Archify's showcase validation, delivery, strict artifact check and browser check. They also scan the generated HTML for local paths and exercise each viewer inside a sandboxed offline `srcdoc` frame, checking node visibility, keyboard selection, theme switching, runtime errors and external resource requests.

After Archify finalizes each viewer, the build changes the interactive SVG's accessible role from `img` to `group` so screen readers can reach its named node buttons. The portable receipt hashes the delivered bytes after that adjustment. The overview browser test audits those bytes with axe-core.

## Portable receipt

Validate `archify_version` against the renderer version. Match `diagrams[].candidate` and `file` to the manifest filenames. Recompute `candidate_sha256` and `file_sha256` over the exact file bytes and compare `bytes` to the HTML file length. Require `pass` for `checks.validate`, `deliver`, `check`, `browser-check`, `offline_srcdoc` and `portable_paths`. The build keeps Archify's machine-specific receipts in its temporary directory.
