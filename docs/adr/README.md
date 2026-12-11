# Architecture decisions

| Decision | Contract |
| --- | --- |
| [Journal and identity](0001-journal-and-identity.md) | Command publication, graph materialization, offline rebuild, replay and identities; retired native-authoritative stores |
| [Apps and graph operations](0003-apps-and-graph-operations.md) | Namespace bindings, open kinds, typed edges, rules, built-in operations and rebinding |
| [Store selection and ownership](0006-store-selection-and-ownership.md) | Store locators, selection precedence, per-store owners, store layout and the retired `git:` backend |
| [Client interfaces](0010-client-interfaces.md) | Shared Rust runtime, CLI, the two binding tiers and their coverage gaps |
| [EDN documents](0014-edn-documents.md) | Graph input, instance history and the process profile |
| [Definition mounts](0015-definition-mounts.md) | Loading a definition into a populated store by content digest and mount name |
| [Invocation bindings](0016-invocation-bindings.md) | One run per plan, owner, hook and generation, with pinned inputs, retries and reverse lookup |
| [Run outcomes](0017-run-outcomes.md) | Terminal outcomes, success and exception ends, output contracts, exhaustion and cancel |
| [Review rounds](0018-review-rounds.md) | Bounded, independent review and rework as a series of preserved child rounds |
| [Completion guards](0019-completion-guards.md) | Opt-in close requirements: sealed hooks, successful current-generation runs and closed children |
| [Consumer contract](0020-consumer-contract.md) | Capability manifest and version policy, attempt identity, app revisions, offline inspection and same-host recovery |
| [EDN file stores](0021-edn-file-stores.md) | `edn:` stores journaled into EDN files, sidecar logs, compression, EDN archive export and restore, import from a `ladybug:` export, and deprecation of the Git command journal |

[Architecture overview](../architecture.md) · [Application tutorials](../tutorial.md) · [Plan history](../plan-history.md)
