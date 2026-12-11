# PIM EDN reference

An EDN definition can describe the plan an orchestrator will work through or the reusable review process it will invoke. It can also define the app that gives those nodes, edges and commands their meaning. A generated instance or store file serves a different purpose. It preserves the identities and mutations of work already created. [Offline documentation](../overview/index.html)

| Guide | What it covers |
| --- | --- |
| [EDN forms](forms.md) | Reader syntax, document roles, declarations, generated journal forms and the `edn:` store file format |
| [Build an AppSpec](appspec.md) | Define vocabulary and commands from primitives using issue and process examples |
| [Builtin commands](builtins.md) | Registry IDs, arguments, defaults and the commands each shipped app exposes |
| [Node and edge mutations](mutations.md) | Declare, update and remove graph data, and inspect how changes are persisted |
| [Mount and link a subgraph](composition.md) | Insert a definition into a populated store and traverse a cross-namespace edge in both directions |

A version 1 document starts with `(pim {:format :pim/document :version 1 :role ROLE} ...)`. Its role determines the permitted declarations.

| Role | Contents | Use |
| --- | --- | --- |
| `:definition` | A namespace, an app name or pin, and graph declarations | Validate and instantiate a graph |
| `:app-definition` | An app name, version, vocabulary, commands and rules | Compile an AppSpec |
| `:instance` | Instance metadata, namespace journal events and a closing count and digest | Resume an instance or persist its history |

## File DSNs and graph interchange

`file:graph.edn` resolves against the caller’s current working directory. `file:///tmp/graph.edn` names an absolute local path. Percent-encode spaces and reserved characters using their UTF-8 bytes, as in `file:review%20notes.edn`. The parser rejects an empty path, a foreign authority or scheme, malformed escapes, a query or fragment, NUL and encoded path separators.

### Selecting a file or store

A new project uses an inline EDN journal at `<git-common-dir>/pim/store.edn` in Git or `<cwd>/.pim/store.edn` outside Git. Discovery continues to open the old Ladybug path named `store` beside `store.edn` when present. Override discovery with a project `store` setting or the higher-priority `--store` flag. [Store selection](../adr/0006-store-selection-and-ownership.md)

| Spelling | Meaning | Example use |
| --- | --- | --- |
| `file:dir/name.edn` | Local file relative to the command's working directory | `pim graph mount file:plans/release.edn --as release` |
| `file:///dir/name.edn` | Absolute local file with an empty authority. The parser also accepts `file:/dir/name.edn`. | `pim app import file:///tmp/issue.app.edn` |
| `ladybug:DIR` | Persistent store directory shared through its owner | `pim --store ladybug:./data graph mounts` |
| `ladybug-memory:` | In-memory LadybugDB for the lifetime of the client process | A binding can perform multiple calls on one handle. |
| `offline:PATH` | Read-only inspection of a graph export, an EDN store file or a Ladybug store directory | `pim --store offline:backup.edn namespace list` |
| `edn:PATH` | Store kept in the EDN file `PATH`, with no owner. `PATH` may not end in `-log.edn`. | `pim --store edn:notes.edn init --app issue` |

Use `/` for path separators in file DSNs. Letters, digits, `-`, `.`, `_` and `~` pass through literally. A literal `#` in a filename becomes `%23`, and `%` becomes `%25`. The retired `git:` locator is refused with `unsupported`. Store locators take ordinary filesystem paths after the scheme, so quote the entire argument when it contains spaces (for example, `--store 'ladybug:my data'`). A relative `--store` path starts at the working directory. A relative `store` setting in `.pim/pim.json` starts at the project directory containing `.pim/`. [File DSN parser](../../crates/pim-document/src/file_dsn.rs) · [Store locator parser](../../crates/pim-app/src/store.rs)

App commands accept file DSNs for EDN definitions:

```sh
pim init --app file:apps/issue.app.edn
pim app import file:apps/issue.app.edn
pim app export issue -o file:out.app.edn
```

For a `ladybug:` source, `pim graph export` captures the complete journal in a version 1 `pim-authority-backup` EDN map. It includes every namespace, app definition, binding, event identity and command receipt through the captured head. Run the following commands in the same working directory. Export creates a new file. Import creates the destination store or verifies that an existing store already matches the backup. A different destination is refused.

```sh
pim --store ladybug:/tmp/source-pim graph export file:graph.edn
pim --store ladybug:/tmp/destination-pim graph import file:graph.edn
```

With an `edn:` destination, `graph import` creates a new `edn:` store from the same file instead: the same events and command boundaries under a new store id. This conversion from a Ladybug backup requires a fresh destination and assigns a new identity automatically.

```sh
pim --store edn:notes.edn graph import file:graph.edn
```

An EDN source produces a `:pim/store-archive` containing the snapshot and retained commands. Use `edn:NEW` as the import destination. Normal import preserves the source identity. `--fork` creates a new identity. Both operations restore graph IDs and provenance.

For a Ladybug backup and Ladybug destination, a verbatim import keeps the store identity. On the host where the original is still registered, the copy is refused with `duplicate_identity`. `graph import file:graph.edn --fork` creates a new store from the same events under a fresh identity. `--store offline:graph.edn` answers read-only queries from the file without an owner. See ADR 0020.

## Store files

An `edn:` store holds one form per line. The store header precedes the commands. After `pim compress`, the file holds records and a snapshot followed by later commands. `NAME-log.edn` beside it is the one optional sidecar log, and `NAME.edn.lock` is its lock file. Opening the store folds the snapshot and commands in order, including the sidecar when present. Keep an uncompressed archive to retain the original events, actors and command boundaries. `pim doc` commands accept document files and refuse store files. [Store files and sidecar logs](forms.md#store-files-and-sidecar-logs) · [EDN store tutorial](../tutorial/edn-store.md) · [Store decision](../adr/0021-edn-file-stores.md)

## Graph definitions

```clojure
(pim {:format :pim/document :version 1 :role :definition :id "release"}
  (namespace release {:app issue}
    (issue build {:title "Build the package"})
    (issue verify {:title "Verify the package"})
    (depends-on verify-needs-build verify build)))
```

Here `verify` depends on `build`. The dependency has its own alias, `verify-needs-build`. The compiler resolves aliases within scope and rejects duplicated names or missing targets. Generic node and edge forms and app-specific forms describe the same graph. Properties accept nil, booleans, integers, finite floats, strings, keywords, vectors and maps. PIM treats declarations as data. [Document compiler](../../crates/pim-document/src/lib.rs)

`pim doc validate` checks a definition. `pim doc instantiate` creates a separate instance document. To add the release definition to a store that already has work in it, use `pim graph mount file:release.edn --as release-v1`. The definition chooses the namespace. The mount qualifies local aliases such as `build` as `release-v1#build` and stamps the nodes with the mount digest. Repeating that mount returns the same nodes. `pim graph mounts` lists the mounted definitions. [Definition mounts](../adr/0015-definition-mounts.md)

To connect this release to a task declared in another EDN file, mount both definitions and add an edge using their returned node IDs. A bare alias resolves inside its own definition. A general import/reference form for cross-file edges is proposed in issue #72. [Mount and link a subgraph](composition.md) · [Issue #72](https://github.com/dixson3/pim/issues/72)

The source hash identifies exact file bytes, the semantic hash identifies the normalized definition, and the app hash identifies the stored AppSpec. Instance operations use journal identities for nodes and edges. Freeze and restore preserve the original events. [Document runtime](../../crates/pim-app/src/document.rs)

## Process definitions

A plan can have two document tasks that each need the same review. Mount the review process once. For each task, `pim run invoke` binds a distinct run of that process to the task's review hook. Each run records its own occurrences, claims, attempts and outputs. Repeating the same invocation request returns the run already bound to it. [Invocation bindings](../adr/0016-invocation-bindings.md) · [Process tutorial](../tutorial/process.md)

The supported BPMN profile has one start, tasks, exclusive gateways, one or more ends, and directed sequence flows. A task declares its executor. An external worker does the work and reports the result. An outcome can direct a gateway. An end signals success by default, and `{:result :exception}` marks an exception. A success end can require outputs, such as `{:outputs {:url {:type :string :from :distribute}}}`. The run must reach that end with its contract met to succeed. [Process validator](../../crates/pim-document/src/process.rs) · [Run outcomes](../adr/0017-run-outcomes.md)

The validator rejects cycles and ambiguous joins. To repeat a failed task, bounded rework records a new attempt on its occurrence. To review successive revisions, declare `:repeat {:max_rounds N}` on the owning task and run each round as a child process. Both forms keep the definition acyclic and preserve the earlier results. [Review rounds](../adr/0018-review-rounds.md) · [Process app](../../apps/process.app.edn)
