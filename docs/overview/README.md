# Maintaining the PIM overview

Open [the PIM documentation](index.html) directly in a browser or copy that single file to another computer. The four introductory chapters, both interactive diagrams and the documentation library work offline. The library embeds the Markdown tutorials, app and EDN references, sample definitions, client and skill guides, examples, numbered ADRs and maintenance notes. Links between guides and their headings stay in the file. Links to implementation sources, upstream projects and issue discussions open on GitHub. The [ADRs](../adr/README.md) define the product contract. [Issue #42](https://github.com/dixson3/pim/issues/42) stays open across contributions.

## Impact check

The author of an ADR acceptance, amendment or code-hydration milestone reviews the overview in the same change. This includes follow-up work on [#28](https://github.com/dixson3/pim/issues/28), [#39](https://github.com/dixson3/pim/issues/39), [#40](https://github.com/dixson3/pim/issues/40) and [#41](https://github.com/dixson3/pim/issues/41). Check which reader actions, statuses, examples, glossary definitions and diagram paths the change affects. Issue closure alone does not establish implementation.

1. Compare the decision with the shipped app definition, runtime and executable examples or regression tests. Edit the [walkthrough](walkthrough.md), [architecture guide](../architecture.md), [decision guide](../adr/README.md) or [capabilities and gaps](scope.md) where the change affects the handoff. Edit detailed instructions in their own Markdown files. The build renders each guide in the offline library and pins links to implementation files at the reviewed commit. Use the contradicted/known-defect status when observed behavior conflicts with a claim and explain the actual limitation. Preserve rejected choices when a reader could mistake them for a supported guarantee.
2. In `baseline.json`, set `revision` to the full Git commit that contains the reviewed product sources. Commit product changes first when the guide cites them. Set `impact` to the milestone, affected chapters and what changed, or an explicit no-change rationale. Git retains prior reviews. For a numbered ADR with no reader-facing impact, record its repository-relative path and reason in the optional `adr_no_change` object. The build checks every ADR even when it has a no-change disposition.
3. If a diagram or its evidence changed, review the native candidate, source line references and text equivalent in `diagrams/`. Advance its own revision after checking those references. Regenerate both the viewer and its verification receipt using the [diagram instructions](diagrams/README.md).
4. Check the cited GitHub issues against the saved titles, states and description hashes. After reviewing a substantive change, use `--record-issues` to refresh `issues.json`. Product sources have immutable Git links. Issue links open live discussions, and the reader shows the issue state observed at review.
5. Rebuild and commit `index.html` with the reviewed inputs. Record the commands and results in the change or implementation log. Keep planning records and renderer design out of the product chapters and ADRs. Put instructions for rebuilding the reader in the library’s maintenance section.

## Build and verify

Run from the repository root. The reader build uses the Markdown parser pinned in the script and the local Git object database. uv installs the parser on first use. A shallow clone must fetch the reviewed commit. After that setup, the normal build and `--check` work offline. The live issue check uses the authenticated GitHub CLI.

```sh
uv run scripts/build-overview.py
uv run scripts/build-overview.py --check
uv run scripts/build-overview.py --check --check-issues
```

`--check` compares the numbered ADRs, diagram evidence and cited implementation files against the reviewed revision. Markdown guides are editable inputs. Changing a guide changes the published HTML on the next build. It checks the diagram input and output hashes, byte counts and verification receipts, then reproduces the published HTML byte for byte. On a source mismatch, inspect the change before advancing the pin. `--record-issues` fetches and records issue evidence and rebuilds the reader.

CI also opens a single copy of the reader in offline Chromium at desktop and mobile widths. To run the same keyboard, diagram interaction, link, layout and accessibility checks locally, use a scratch directory for axe-core.

```sh
uv run --with playwright==1.66.0 playwright install chromium --only-shell
overview_audit=$(mktemp -d)
npm install --prefix "$overview_audit" --no-save --ignore-scripts axe-core@4.10.3
uv run scripts/test-overview.py --axe "$overview_audit/node_modules/axe-core/axe.min.js"
```

The browser checks verify local navigation and that the reader makes no requests for external resources. Repository citation targets are verified against Git, and `--check-issues` verifies the live issue links. See [diagram verification](diagrams/README.md) to reproduce the native Archify viewers from their JSON sources.
