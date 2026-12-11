# PIM tutorials

Start in the checkout with Bash, `jq`, `uv`, Node.js 22 or newer, and a Rust toolchain configured for this repository. Build the CLI and owner, then open a fresh Bash shell for each tutorial. The shared setup enters a temporary directory outside Git, where `pim init` normally creates `.pim/store.edn` and journals inline. Examples that use Ladybug owners or backups select that backend explicitly.

```bash
cargo build -p pim-cli -p pim-owner --bins
export PIM="$PWD/target/debug/pim"
```

| Tutorial | What you will verify |
| --- | --- |
| [Issues](tutorial/issues.md) | An epic with dependent tasks, an approval gate and a portable graph copy |
| [Provenance](tutorial/provenance.md) | A claim, cited source and supporting evidence that needs review |
| [Guidance](tutorial/guidance.md) | An active repository rule, its replacement and the provenance claim justifying it |
| [Process and BPMN](tutorial/process.md) | A process run with an exclusive gateway, one selected path and one skipped path |
| [Build an AppSpec](pim-edn/appspec.md) | Construct issue and process apps from vocabulary, command templates and builtins |
| [Mount and link a subgraph](pim-edn/composition.md) | Attach a mounted test plan to an existing issue and trace an edge into a provenance namespace |
| [EDN file stores](tutorial/edn-store.md) | Sidecar logging, compression, archive export, offline inspection and restore from EDN or Ladybug |
| [Consumer contract](tutorial/contract.md) | A capability check, an acknowledged replay, a refused conflicting reply, offline inspection of an export and a forked copy |

The [calculator web app](../examples/calculator/README.md) combines all four apps in one persistent Ladybug store. Its release issue stays blocked across a missing test suite, a failing test and a passing suite awaiting review.

To execute every tutorial and the calculator from the checkout, run `uv run docs/tutorial/verify.py`. [Verification details](tutorial/verification.md)
