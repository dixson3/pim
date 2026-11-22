# Bundled apps

| EDN definition | Purpose |
| --- | --- |
| [issue.app.edn](issue.app.edn) | Epics, issues, dependencies, readiness and release gates |
| [guidance.app.edn](guidance.app.edn) | Rules and guidance for a workflow |
| [provenance.app.edn](provenance.app.edn) | Claims, evidence and confidence |
| [process.app.edn](process.app.edn) | Process definitions, runs and task attempts |
| [_config.app.edn](_config.app.edn) | Internal namespace for app definitions, bindings and settings |

`pim-document` embeds these definitions and compiles each one to canonical AppSpec TOML. The `blake2b-256` digest of the compiled bytes identifies the stored app. A namespace binding pins those bytes. Updating a bundled definition affects fresh imports. See the [app architecture decision](../docs/adr/0003-open-kind-and-appspec.md).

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
