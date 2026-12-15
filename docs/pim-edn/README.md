# Write a plan review in EDN

An orchestrator agent needs to know when it can dispatch an implementation worker. In this example implementation must wait until a reviewer agent finishes reviewing the rollback plan. The following file defines both tasks and their dependency in EDN, the text format PIM reads for graph definitions.

```clojure
(pim {:format :pim/document :version 1 :role :definition :id "review-plan"}
  (namespace work {:app issue}
    (issue review {:title "Review the rollback plan"})
    (issue implement {:title "Start implementation"})
    (depends-on needs-review implement review)))
```

Read the last line as “implementation depends on review.” `needs-review` names the dependency. `review` and `implement` name tasks in this file. Save the example as `review.edn` and run `pim doc validate review.edn` to check it. [Issue tutorial](../tutorial/issues.md)

## Graph definitions

From the directory containing `review.edn`, create a practice store with `pim --store edn:practice.edn --namespace work init --app issue`. Load the definition with `pim --store edn:practice.edn graph mount file:review.edn --as plan-v1`. A **mount** loads the named definition into the namespace it declares. In this example you can refer to the review as `plan-v1#review`. Repeating the same mount returns the existing nodes. `pim graph mounts` lists loaded definitions. [Definition mounts](../adr/0015-definition-mounts.md)

Aliases resolve inside the definition. The compiler rejects duplicate names and missing targets. To connect work in separate files, mount each one and add an edge using the returned IDs. Cross-file imports are proposed. [Composition example](composition.md) · [Imports #72](https://github.com/dixson3/pim/issues/72)

## Process definitions

To carry out the same review as a procedure, load `examples/review-processes/plan-review.edn`. The orchestrator claims the draft step, dispatches the planner agent and records the revision it identifies. For review and conformance it sends the named draft and requirements to the assigned agents and records their reports. A failed conformance check leads to `correct` for the planner agent and ends the run. A pass leads to `red-team` for independent review and then to `decision` for the human operator. The operator can request `rework` or approve the plan. Start a new run after either correction or rework. The success end requires the draft revision and the operator's decision record. Each new run keeps its own attempts and results. [Plan review example](../../examples/review-processes/README.md) · [First run](../tutorial.md)

The process language supports one start, tasks, exclusive gateways that choose a route, directed sequence flows and one or more ends. A task declares the intended executor, such as an agent with the role `reviewer`. The orchestrator uses that declaration to choose and dispatch the worker, collects its result and reports it to PIM. An end signals success by default. `{:result :exception}` marks an exception end. A success end can require a typed output from a named step. [Process validator](../../crates/pim-document/src/process.rs) · [Run outcomes](../adr/0017-run-outcomes.md)

The validator rejects cycles and ambiguous joins. A failed step can have bounded retries, each with a new attempt. For a series of reviews, a process task can declare `:repeat {:max_rounds N}` and own a child run for each revision. To attach a single run to an issue, `pim run invoke` binds the issue to the process through a named hook. Repeating the same invocation returns the bound run. [Review rounds](../adr/0018-review-rounds.md) · [Invocations](../adr/0016-invocation-bindings.md)

## Which EDN file do I have?

The opening `pim` form identifies the format, version and role of a document. `pim doc instantiate` turns a reusable definition into a separate instance document. Freeze and restore preserve the original events. A live `edn:` store has its own file format. [EDN forms](forms.md) · [Document runtime](../../crates/pim-app/src/document.rs)

| Role | What it contains |
| --- | --- |
| `:definition` | A namespace, an app name or pin, and declarations for the graph to create. |
| `:app-definition` | An app's name, version, vocabulary, commands and rules. PIM compiles these into an AppSpec. |
| `:instance` | Instance metadata, namespace journal events, a closing count and a digest identifying the recorded contents. |

Graph properties accept nil, booleans, integers, finite floats, strings, keywords, vectors and maps. The source hash identifies exact file bytes, the semantic hash identifies the normalized definition, and the app hash identifies the stored AppSpec. Graph nodes and edges keep their journal identities. [Document compiler](../../crates/pim-document/src/lib.rs)

| Reference | Look here to… |
| --- | --- |
| [EDN forms](forms.md) | Read declarations, generated journals and store records. |
| [Build an AppSpec](appspec.md) | Define vocabulary and commands. |
| [Builtin commands](builtins.md) | Look up command registry IDs, arguments and defaults. |
| [Node and edge mutations](mutations.md) | Create, change or remove a record or link. |
| [Mount and link a subgraph](composition.md) | Traverse a cross-namespace link in both directions. |

## File DSNs and graph interchange

`file:review.edn` names a local file relative to the command's working directory. `file:///tmp/review.edn` names an absolute path. Use `/` as the separator. Letters, digits, `-`, `.`, `_` and `~` pass through literally. Percent-encode spaces (`%20`), `#` (`%23`), `%` (`%25`) and other reserved characters using their UTF-8 bytes. The parser rejects empty paths, foreign authorities or schemes, malformed escapes, queries or fragments, NUL and encoded separators. [File DSN parser](../../crates/pim-document/src/file_dsn.rs)

App commands also take file DSNs. For example, `pim app import file:apps/issue.app.edn` imports the issue AppSpec, `pim init --app file:apps/issue.app.edn` selects it during initialization, and `pim app export issue -o file:out.app.edn` writes it to a file.

### Selecting a file or store

New projects default to `<git-common-dir>/pim/store.edn` inside Git and `<cwd>/.pim/store.edn` outside Git. Discovery still opens the older adjacent Ladybug directory named `store` when present. A project `store` setting overrides discovery. `--store` overrides the project setting. [Store selection](../adr/0006-store-selection-and-ownership.md)

| Spelling | What PIM opens |
| --- | --- |
| `file:dir/name.edn` | Relative document path. An absolute path can use `file:///dir/name.edn` or `file:/dir/name.edn`. |
| `edn:PATH` | A writable file store with local locking. `PATH` may not end in `-log.edn`. |
| `ladybug:DIR` | A persistent store directory served by an owner. |
| `ladybug-memory:` | An in-memory LadybugDB for the lifetime of the client process. |
| `offline:PATH` | Read-only access to a graph export, an EDN store file or a Ladybug store directory. |

Store locators take ordinary filesystem paths after the scheme. Quote an argument with spaces, for example `--store 'ladybug:my data'`. A relative `--store` path starts at the current directory. A relative `store` setting in `.pim/pim.json` starts at the project directory containing `.pim/`. The retired `git:` locator returns `unsupported`. [Store locator parser](../../crates/pim-app/src/store.rs)

### Export and restore

`pim graph export file:graph.edn` creates a new backup file. Use `--store offline:graph.edn` to inspect it without an owner. Import behavior depends on the source and destination. [Consumer contract](../adr/0020-consumer-contract.md) · [Store tutorial](../tutorial/edn-store.md)

| Source and destination | What `graph import file:graph.edn` does |
| --- | --- |
| EDN to EDN | Restores the snapshot and retained commands from a `:pim/store-archive` to a new store. Normal import preserves identity. `--fork` assigns a new store identity. Both restore graph IDs and provenance. |
| Ladybug to Ladybug | Restores a version 1 `pim-authority-backup` with namespaces, app definitions, bindings, event identities and command receipts through the captured head. Verbatim import creates the destination or verifies an existing match. A different existing destination is refused. On a host where the source is still registered, opening the copy can return `duplicate_identity`. Use `--fork` to create a fresh identity. |
| Ladybug to EDN | Creates a fresh EDN store from the backup with the original events and command boundaries under a new store identity. |

## Store files

An `edn:` store has one form per line, starting with the store header. Commands go into the store by default or into one optional `NAME-log.edn` sidecar. `NAME.edn.lock` is the lock file. After `pim compress`, the store holds records and a snapshot followed by later commands. Opening it folds the snapshot and commands in order, including the sidecar. Export before compression to retain the original events, actors and command boundaries. `pim compress --redact-values-file FILE` also replaces each value that contains a named text with the string `[pim:redacted]`. `offline:` and every other reader then return that string. `pim doc` accepts document files and refuses store files. [Store files and sidecar logs](forms.md#store-files-and-sidecar-logs) · [EDN store decision](../adr/0021-edn-file-stores.md) · [Removing journal values](../adr/0022-removing-journal-values.md)
