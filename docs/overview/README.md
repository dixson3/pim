# Maintaining the PIM overview

Open [the PIM documentation](index.html) directly in a browser or copy that file to another computer. It starts with the [rationale](rationale.md) and [architecture](../architecture.md). The process memory chapter brings the [plan](../../examples/review-processes/plan-review.md), [code](../../examples/review-processes/code-review.md) and [prose](../../examples/review-processes/prosevoice.md) reviews together. Each includes the handoffs between agents, a UML activity diagram and the full runnable EDN. The [Momotron calculator case](../../examples/momotron-calculator/README.md) follows with its brief, definitions and recorded evidence.

The walkthrough, decision guide, capabilities and gaps, and documentation library follow those chapters. The library also contains the [browser calculator example](../../examples/calculator/README.md) with its interactive calculator and issue graph. Chapters, library pages, diagrams and their headings have offline fragment links. Links to implementation sources, upstream projects and issue discussions open on GitHub. The [ADRs](../adr/README.md) define the product contract. [Issue #42](https://github.com/dixson3/pim/issues/42) stays open across contributions.

## Impact check

The author of an ADR acceptance, amendment or code-hydration milestone reviews the overview in the same change. This includes follow-up work on [#28](https://github.com/dixson3/pim/issues/28), [#39](https://github.com/dixson3/pim/issues/39), [#40](https://github.com/dixson3/pim/issues/40) and [#41](https://github.com/dixson3/pim/issues/41). Check which reader actions, statuses, examples, glossary definitions and diagram paths the change affects. Issue closure alone does not establish implementation.

1. Compare the decision with the shipped app definition, runtime and executable examples or regression tests. Edit the [walkthrough](walkthrough.md), [architecture guide](../architecture.md), [decision guide](../adr/README.md) or [capabilities and gaps](scope.md) where the change affects the handoff. Edit detailed instructions in their own Markdown files. The build renders each guide in the offline library and pins links to implementation files at the reviewed commit. Use the contradicted/known-defect status when observed behavior conflicts with a claim and explain the actual limitation. Preserve rejected choices when a reader could mistake them for a supported guarantee.
2. In `baseline.json`, set `revision` to the full Git commit that contains the reviewed product sources. Commit product changes first when the guide cites them. Set `impact` to the milestone, affected chapters and what changed, or an explicit no-change rationale. Git retains prior reviews. For a numbered ADR with no reader-facing impact, record its repository-relative path and reason in the optional `adr_no_change` object. The build checks every ADR even when it has a no-change disposition.
3. When a review changes, compare the agent roles, explicit human gate, activity diagram, text equivalent and full source listing with the [executable definitions](../../examples/review-processes/README.md). Check the calculator issue graph against its actual issue prerequisites and hook invocation names. Keep issue dependency arrows pointing to prerequisites, process routes pointing to the next step, and hook lines distinguishable from dependencies. Follow the [diagram instructions](diagrams/README.md) to regenerate the drawings.
4. Check the cited GitHub issues against the saved titles, states and description hashes. After reviewing a substantive change, use `--record-issues` to refresh `issues.json`. Product sources have immutable Git links. Issue links open live discussions, and the reader shows the issue state observed at review.
5. Rebuild and commit `index.html` with the reviewed inputs. Record the commands and results in the change or implementation log. Keep planning records and renderer design out of the product chapters and ADRs. Put instructions for rebuilding the reader in the library’s maintenance section.

## Build and verify

Run from the repository root. The reader build uses the Markdown parser pinned in the script and the local Git object database. uv installs the parser on first use. A shallow clone must fetch the source commit named by `revision` in `docs/overview/baseline.json`. After that setup, the normal build and `--check` work offline. For merge verification, run the checks from a clean checkout of the pull request head. The live issue check uses the authenticated GitHub CLI with read access to this repository. If GitHub access prevents the lookup, record the live failure and the separate offline result, and get maintainer approval before deferring the live check. If a live lookup finds a pin mismatch, review the issue, update the recorded snapshot as described above, and rerun the checks.

```sh
uv run scripts/build-overview.py --check
uv run scripts/build-overview.py --check --check-issues
```

After intentional reader changes, regenerate the HTML with `uv run scripts/build-overview.py`. Commit the result before recording verification against the new head.

`--check` compares the numbered ADRs and cited implementation files, including those named as diagram evidence, against the reviewed revision. It reproduces the drawings and the published HTML. The Markdown guides and worked review examples are editable inputs. Keep calculator case materials under `examples/momotron-calculator/`. The builder renders its root README as the case chapter. It indexes companion Markdown, EDN, source and text evidence files recursively in both the chapter and the library, using paths relative to the case directory. Git ignore rules apply to untracked text files. The `calculator-run.zip` beside the case README is the complete recorded run. In the case README, use `[Download the recorded run](calculator-run.zip)`. The reader embeds the archive once and offers the original filename, byte count and SHA-256 digest. The browser checks download it offline and compare its digest with the case archive. Readers can also inspect `plan-log.edn` and `result.edn` directly in the library. After an intentional issue citation change, use `--record-issues` to refresh the snapshot.

Exercise all three review processes and the calculator’s per-issue hooks when changing the example definitions. The calculator driver uses Node and Chromium against a temporary candidate. Its reviewer reports and human decisions are fixtures.

```sh
bash examples/review-processes/verify.sh
uv run --with playwright==1.66.0 playwright install chromium --only-shell
PIM="$PWD/target/debug/pim" uv run examples/calculator/plan_demo.py
```

Verify the reader in offline Chromium at desktop and mobile widths. The browser check needs `uv`, Node.js and npm. Use a scratch directory for the pinned axe-core bundle. On supported Debian and Ubuntu hosts, add `--with-deps` to the Playwright install command if the host needs Chromium’s system packages. On other Linux distributions, install the required system libraries through the host package manager.

```sh
uv run --with playwright==1.66.0 playwright install chromium --only-shell
overview_audit=$(mktemp -d)
npm install --prefix "$overview_audit" --no-save --ignore-scripts axe-core@4.10.3
uv run scripts/test-overview.py --axe "$overview_audit/node_modules/axe-core/axe.min.js"
```

The browser checks verify local navigation and that the reader makes no requests for external resources. Repository citation targets are verified against Git, and `--check-issues` verifies the live issue links.
