# PIM EDN reference

A version 1 document starts with `(pim {:format :pim/document :version 1 :role ROLE} ...)`. Its role determines the permitted declarations.

| Role | Contents | Use |
| --- | --- | --- |
| `:definition` | A namespace, an app name or pin, and graph declarations | Validate and instantiate a graph |
| `:app-definition` | An app name, version, vocabulary, commands and rules | Compile an AppSpec |
| `:instance` | Instance metadata, namespace journal events and a closing count and digest | Resume an instance or persist its history |

## File DSNs and graph interchange

`file:graph.edn` resolves against the caller’s current working directory. `file:///tmp/graph.edn` names an absolute local path. Percent-encode spaces and reserved characters using their UTF-8 bytes, as in `file:review%20notes.edn`. The parser rejects an empty path, a foreign authority or scheme, malformed escapes, a query or fragment, NUL and encoded path separators.

App commands accept file DSNs for EDN definitions:

```sh
pim init --app file:apps/issue.app.edn
pim app import file:apps/issue.app.edn
pim app export issue -o file:out.app.edn
```

`pim graph export` captures the complete persistent Ladybug journal in a version 1 `pim-authority-backup` EDN map. It includes every namespace, app definition, binding, event identity and command receipt through the captured head. Run the following commands in the same working directory. Export creates a new file. Import creates the destination store or verifies that an existing store already matches the backup. A different destination is refused.

```sh
pim --store ladybug:/tmp/source-pim graph export file:graph.edn
pim --store ladybug:/tmp/destination-pim graph import file:graph.edn
```

A verbatim import keeps the store identity. On the host where the original is still registered, the copy is refused with `duplicate_identity`. `graph import file:graph.edn --fork` creates a new store from the same events under a fresh identity. `--store offline:graph.edn` answers read-only queries from the file without an owner. See [ADR 0020](../adr/0020-consumer-contract.md).

## Graph definitions

```clojure
(pim {:format :pim/document :version 1 :role :definition :id "release"}
  (namespace release {:app issue}
    (issue build {:title "Build the package"})
    (issue verify {:title "Verify the package"})
    (depends-on verify-needs-build verify build)))
```

Here `verify` depends on `build`. The dependency has its own alias, `verify-needs-build`. The compiler resolves aliases within scope and rejects duplicated names or missing targets. Generic node and edge forms and app-specific forms describe the same graph. Properties accept nil, booleans, integers, finite floats, strings, keywords, vectors and maps. PIM treats declarations as data. [Document compiler](../../crates/pim-document/src/lib.rs)

`pim doc validate` checks a definition. `pim doc instantiate` creates a separate instance. `pim graph mount file:release.edn --as release-v1` loads it into the definition's namespace in the current store instead. Aliases become `release-v1#build`, and every mounted node records the content digest. Repeating the mount returns the existing nodes. A conflicting name, digest or namespace binding writes nothing. `pim graph mounts` lists mounted definitions. See the [mount decision](../adr/0015-definition-mounts.md). A caller binds to one run of a mounted process with `pim run invoke`. See the [invocation decision](../adr/0016-invocation-bindings.md). The source hash identifies exact file bytes, the semantic hash identifies the normalized definition, and the app hash identifies the stored AppSpec. Instance operations use journal identities for nodes and edges. Freeze and restore preserve the original events. [Document runtime](../../crates/pim-app/src/document.rs) · [Application tutorials](../tutorial.md)

## Process definitions

The process app supports a start event, tasks, exclusive gateways, end events and sequence flows. An end event is a success end by default. `{:result :exception}` marks an exception end. A success end can declare an output contract, such as `{:outputs {:url {:type :string :from :distribute}}}`. A run succeeds only by reaching a success end with that contract met. See the [outcome decision](../adr/0017-run-outcomes.md). Repeated review stays acyclic. Each round is a child run of a round process, bounded by `:repeat {:max_rounds N}` on the owning task. See the [review rounds decision](../adr/0018-review-rounds.md). Tasks declare executors. Gateway flows use declared outcomes. The validator checks reachability, rejects ambiguous joins and requires an acyclic sequence-flow graph. Bounded rework records another attempt at an occurrence. The external executor claims work and reports the result. [Process validator](../../crates/pim-document/src/process.rs) · [Process app](../../apps/process.app.edn)
