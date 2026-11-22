# Architecture decisions

| Decision | Contract |
| --- | --- |
| [Journal and identity](0001-journal-is-truth.md) | Command publication, graph materialization, replay and identities |
| [Apps and graph operations](0003-open-kind-and-appspec.md) | Namespace bindings, typed edges, rules, gates and formulas |
| [Store selection and ownership](0006-storage-backends.md) | Ladybug store locators, JSON configuration, per-store owners and the retired `git:` backend |
| [Client interfaces](0010-embedding-architecture.md) | Shared Rust runtime, CLI, Node and Python |
| [EDN documents](0014-edn-documents.md) | Graph input, instance history and the process profile |
| [Definition mounts](0015-definition-mounts.md) | Loading a definition into a populated store by content digest and mount name |
| [Invocation bindings](0016-invocation-bindings.md) | One run per caller, hook and generation, with pinned inputs and reverse lookup |
| [Run outcomes](0017-run-outcomes.md) | Terminal outcomes, success and exception ends, output contracts, exhaustion and cancel |
| [Review rounds](0018-review-rounds.md) | Bounded, independent review and rework as a series of preserved child rounds |
| [Completion guards](0019-completion-guards.md) | Opt-in close requirements: sealed hooks, successful current-generation runs and closed children |
| [Consumer contract](0020-consumer-contract.md) | Capability manifest and version policy, attempt identity, app revisions, offline inspection and same-host recovery |

[Architecture overview](../architecture.md) · [Application tutorials](../tutorial.md)
