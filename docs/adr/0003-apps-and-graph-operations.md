# 0003 — Apps and graph operations

A namespace binds to at most one AppSpec at a time. The reserved `_config` namespace records each stored spec and each binding, so a client reopening the store recovers its interpretation. An unbound namespace runs in generic mode, with no app rules. Shipped app sources are EDN. [App definitions](../../apps/)

**Spec identity.** A spec's hash is blake2b-256, in hex, of the canonical AppSpec TOML text that its EDN source compiles to. Stored specs are content-addressed by that hash and can be named as `name@hashprefix`. `pim app import` also accepts AppSpec TOML directly and hashes the file's bytes, so the same app imported from TOML and from EDN has two hashes. The files under `apps/compat/` keep the hashes of earlier releases for stores that were bound to them. App-governed node creation stamps the app name and spec hash on the node as `app` and `app_hash`.

**Open kinds.** Nodes carry a kind, properties and labels. Edges have identity, endpoints, a type and properties. Kinds and edge types are open strings in the graph model. A bound spec closes them for its namespace: a write with an undeclared kind is refused with `unknown_kind`, and an undeclared edge type with `unknown_edge_type`. App rules also constrain required properties, status transitions and which kinds an edge may join. Two paths skip these rules. A generic-mode namespace accepts any kind. `--raw` bypasses validation in a bound namespace, skips the stamps, and records the actor as `raw:<actor>`.

**Commands.** Generic graph commands operate on the shared model. The bound app adds named command templates and can enable built-in operations. There are four built-ins: `readiness`, `gate.show`, `gate.resolve` and `process`. The issue app enables the first three. Provenance enables `readiness` under the name `pending`. The process app enables `process` under the name `run`. Guidance enables none. [Issue app](../../apps/issue.app.edn) · [Provenance app](../../apps/provenance.app.edn) · [Process app](../../apps/process.app.edn)

**Rebinding.** `pim app bind` closes the previous binding and records the new one. It refuses when the namespace holds nodes stamped with another app's name, unless `--force` is given. It compares names only. Rebinding to another revision of the same app leaves existing nodes on their old `app_hash`, and nothing re-stamps them. No command reports mixed stamps yet ([issue #5](https://github.com/dixson3/pim/issues/5)). Merging two replicas can leave a namespace with more than one active binding. Clients then use the most recent one, report the namespace as ambiguous, and `pim app bind` repairs it. A store keeps its stored spec when a later release ships a changed definition. [App revisions](0020-consumer-contract.md)

The process built-in has its own records: [process profile and runs](0014-edn-documents.md), [run outcomes](0017-run-outcomes.md) and [review rounds](0018-review-rounds.md).

## Amendment (2026-11-22): formulas retired

Formulas and `pim formula pour` have been removed, along with the `pim-formula` crate. A formula was a TOML template that created issue-app nodes and links from parameters. Reusable graphs of work are now EDN definitions loaded with `pim graph mount`. [Definition mounts](0015-definition-mounts.md)
