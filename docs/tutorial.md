# PIM tutorials

Use these tutorials to exercise the orchestrator's side of PIM. In the issue tutorial you choose among eligible tasks. In the process tutorial you claim an occurrence in a particular run and report the reviewer's answer. The calculator example brings the two together and records the evidence for a release. For the concepts and diagrams, open the [offline documentation](overview/index.html).

Start in the checkout with Bash, `jq`, `uv`, Node.js 22 or newer, and the repository's Rust toolchain. Build the CLI and owner, then open a fresh Bash shell for each tutorial. The shared setup enters a temporary directory outside Git, where `pim init` normally creates `.pim/store.edn` and journals inline. Examples that use Ladybug owners or backups select that backend explicitly.

```bash
cargo build -p pim-cli -p pim-owner --bins
export PIM="$PWD/target/debug/pim"
```

| Tutorial | What you will verify |
| --- | --- |
| [Issue plans](tutorial/issues.md) | Claim a draft task, record human approval, release its dependent task and restore the plan with the same IDs |
| [Process execution](tutorial/process.md) | Route a draft by its review outcome, reuse the definition for two epics and repeat review up to a declared limit |
| [Provenance](tutorial/provenance.md) | Link a claim to its source and supporting evidence, then check what still needs review |
| [Guidance](tutorial/guidance.md) | Find the active repository rule, its replacement and the provenance claim justifying it |
| [Build an AppSpec](pim-edn/appspec.md) | Construct issue and process apps from vocabulary, command templates and builtins |
| [Mount and link a subgraph](pim-edn/composition.md) | Attach a mounted test plan to an existing issue and trace an edge into a provenance namespace |
| [EDN file stores](tutorial/edn-store.md) | Sidecar logging, compression, archive export, offline inspection and restore from EDN or Ladybug |
| [Consumer contract](tutorial/contract.md) | A capability check, an acknowledged replay, a refused conflicting reply, offline inspection of an export and a forked copy |

The [calculator web app](../examples/calculator/README.md) combines all four apps in one persistent Ladybug store. Its release issue stays blocked across a missing test suite, a failing test and a passing suite awaiting review.

To execute every tutorial and the calculator from the checkout, run `uv run docs/tutorial/verify.py`. [Verification details](tutorial/verification.md)
