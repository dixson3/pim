# PIM EDN documents

PIM EDN is a text format for PIM graphs, written in Lispy, declarative EDN. You write a plan or a
process as a *definition*, for example `(issue research {...})` and
`(depends-on decide research)`. PIM turns it into a self-contained *instance* file, which records
everything that happens to it. You can operate on that file directly, freeze it into SQLite, and
restore it later with the same ids and history. Nothing in a document is ever executed.

## Status

These pages use three status labels:

| Label | Meaning |
| :-- | :-- |
| **Implemented** | present in the reviewed working tree on baseline `d60bacc`. Each phase was independently reviewed and its tests pass, but the source is **not yet committed**. It is not "shipped" in the sense the overview uses for committed source |
| **Accepted, not implemented** | decided, with no code yet |
| **Proposed** | not decided |

Unless a paragraph says otherwise, everything in these pages is *implemented* in that sense. The
authority for the behaviour is the plan's
[contracts.md](../plans/edn-native-pim/contracts.md), with its amendments,
[decisions-P6.md](../plans/edn-native-pim/decisions-P6.md) and the per-phase
[evidence](../plans/edn-native-pim/evidence/). These pages explain that behaviour; they are
not ADRs.

## Pages

| Page | Read it for |
| :-- | :-- |
| [reference.md](reference.md) | the language: envelope and roles, the EDN profile, forms and alias tables, identity and hashes, diagnostics, limits |
| [operations.md](operations.md) | `pim doc`, `pim run`, Node and Python, with tested examples |
| [process-profile.md](process-profile.md) | the supported BPMN slice: runs, occurrences, attempts, routing, rework, guards, the unsupported register |
| [roles-and-persistence.md](roles-and-persistence.md) | definition, app-definition and instance documents; instantiate, resume, update and edit; locking; freeze and restore |
| [format-transition.md](format-transition.md) | EDN versus TOML and YAML: what was added, what is retained, Momotron's optional backend |
| [limits.md](limits.md) | every known limit and gap, with its source |

## A first walkthrough

```sh
cargo build -p pim-cli
docs/pim-edn/examples/walkthrough.sh      # validate → instantiate → ready → claim → close →
                                          # update → freeze → --frozen → restore → a process run
```

The script uses [examples/storage-plan.edn](examples/storage-plan.edn) and
[examples/review-process.edn](examples/review-process.edn) in a temporary directory. Its
recorded output is [examples/walkthrough.out](examples/walkthrough.out).
