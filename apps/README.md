# Bundled apps

An AppSpec tells PIM how to interpret a namespace in the graph. In an issue namespace, for example, `claim` changes the status of an eligible task and records its assignee. In a process namespace, `run claim` starts an attempt on a particular occurrence. An AppSpec declares the allowed kinds of nodes and edges, the properties and transitions it requires, and the commands that operate on them. The orchestrator can use both namespaces in one store. [Architecture](../docs/architecture.md) · [Offline documentation](../docs/overview/index.html)

| EDN definition | Purpose |
| --- | --- |
| [issue.app.edn](issue.app.edn) | Epics, issues, dependencies, readiness and release gates |
| [process.app.edn](process.app.edn) | Reusable processes, gateway choices, runs, task attempts and reported outcomes |
| [guidance.app.edn](guidance.app.edn) | Rules and guidance that apply to a workflow |
| [provenance.app.edn](provenance.app.edn) | Claims, sources, supporting evidence and confidence |
| [_config.app.edn](_config.app.edn) | Internal namespace for app definitions, bindings and settings |

An edge can cross namespaces when the source app permits the relationship. For example, an issue's `related` edge can lead a reviewer to a provenance claim. To make closing an issue depend on a successful process run, invoke the process through a required hook and enable and seal the issue's completion guard. [Composition tutorial](../docs/pim-edn/composition.md) · [Completion guards](../docs/adr/0019-completion-guards.md)

`pim-document` embeds these definitions and compiles each one to canonical AppSpec TOML. The `blake2b-256` digest of the compiled bytes identifies the stored app. A namespace binding pins those bytes. Updating a bundled definition affects fresh imports. [Apps and graph operations](../docs/adr/0003-apps-and-graph-operations.md)

## Exchange an app

```sh
pim init --app file:apps/issue.app.edn
pim app export issue -o file:issue-copy.edn
pim app import file:issue-copy.edn
```

`file:dir/name.edn` resolves from the working directory. Use `file:///absolute/path.edn` for an absolute path. Encode spaces as `%20`, `%` as `%25`, and `#` as `%23`. Export creates a new file atomically. Reimporting canonical EDN preserves the compiled app hash.

## Validate a definition

```sh
pim doc app-compile file:apps/issue.app.edn
cargo test -p pim-document --test appdef
```

The tests compare the compiled definitions with the typed AppSpecs in `compat/`. The [application tutorials](../docs/tutorial.md) show how to bind and operate each app.
