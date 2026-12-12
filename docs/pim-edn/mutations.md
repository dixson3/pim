# Node and edge mutations in PIM EDN

To create a graph, declare nodes and edges by alias in a `:definition`. To change an instance, use `pim doc` commands against its file. To explicitly remove an edge, detach a ref or tombstone a node, use the generic store commands against a persistent store. The instance records each change as a journal event. Version 1 has no general EDN patch language.

## Declare a graph

Save the following as `release.edn` in an empty directory. The examples use the bundled `issue` app and a current `pim` on `PATH`.

```clojure
(pim {:format :pim/document :version 1 :role :definition :id "release"}
  (namespace release {:app issue}
    (node build :task {:title "Build"})
    (node ship :task {:title "Publish" :status "open"})
    (edge needs-build :blocks ship build {:reason "Needs artifact"})
    (label ship "release")
    (ref ship "file:release.md" {:role "checklist"})))
```

| Form | Meaning |
| --- | --- |
| `(node ALIAS :KIND PROPS?)` | Create a node. The bound app defines valid kinds, required properties and initial status. Set an initial status with `:status` in the property map. |
| `(edge ALIAS :TYPE FROM TO PROPS?)` | Create a directed edge with its own alias and optional properties. Both endpoints resolve to node aliases. In the issue app, `:blocks ship build` means `ship` depends on `build`. |
| `(label NODE "text")` | Add one string to the node’s label set. Repeat the form for different labels. |
| `(ref NODE "locator" OPTS?)` | Attach a file path or a URI, optionally with `{:role "text"}`. In this example the checklist lives beside `release.edn`. The typed form `(ref NODE KIND "locator" OPTS?)` also accepts `:node`, `:commit`, `:blob` and custom kinds. Use an edge for graph adjacency. [File and URI references](forms.md#file-and-uri-references) |

The issue app also supplies `(issue build {:title "Build"})` and `(depends-on needs-build ship build)` as shorthand for a task and its dependency. The compiler checks alias uniqueness, endpoints and app constraints. Props accept strings, keywords, booleans, integers, finite floats, `nil`, vectors and maps in the PIM EDN profile. Loader-managed node props `app` and `app_hash`, node labels beginning with `pim-alias:`, and the edge prop `pim-alias` carry identity or provenance. Leave them to the loader. [Definition vocabulary](../../crates/pim-document/src/vocab.rs) · [Value profile and reserved names](../../crates/pim-document/src/profile.rs)

## Change a running instance or revise its definition

Run these commands in order in the directory containing `release.edn`.

```sh
pim doc validate release.edn
pim doc instantiate release.edn run.edn --instance-id demo
pim doc set run.edn ship --set 'checks_done=[1 2]' --add-label reviewed --rm-label release --by reviewer
pim doc edit release.edn ship --set-str 'title=Ship package'
pim doc update run.edn release.edn
pim doc close run.edn build --reason 'Artifact built'
pim doc validate run.edn
pim --json doc show run.edn ship
```

`doc instantiate` requires a new output file. In this run, `doc validate run.edn` accepted the instance and counted 17 events, including configuration events. The final `doc show` returned the title `Ship package`, `checks_done` equal to `[1,2]`, and labels `pim-alias:ship` and `reviewed`. The dependency and checklist ref were still present. Changing the definition’s title preserved the live-only property and label changes.

| Intent | Command and behavior |
| --- | --- |
| Change one live node by alias | `pim doc set FILE ALIAS` takes repeatable `--set KEY=EDN`, `--set-str KEY=TEXT`, `--unset KEY`, `--add-label L` and `--rm-label L` in one validated batch. Quote shell arguments containing EDN strings, maps or vectors. An ordinary property unset writes a `set` with a `nil` value. The projected prop can still appear as JSON `null`. |
| Move between statuses | `doc set FILE ALIAS --set-str status=STATE` uses the app’s status transitions. For the issue app, `doc claim`, `doc close` and `doc reopen` accept `FILE ALIAS` and invoke the bound app’s verbs. `effective_status` in `doc show` reports the app state. The top-level node `status` tracks the open/closed lifecycle. Closing records the time and optional reason. Reopening clears them. |
| Change the reusable source | `pim doc edit DEFINITION ALIAS` takes `--set`, `--set-str` and `--unset` for node props. It patches the affected source bytes and preserves surrounding comments and layout. `--unset` removes the source map entry. Edit structural declarations directly in the definition file. Use `doc validate` before applying them. |
| Apply that revision to an existing file | `pim doc update FILE DEFINITION` requires the same explicit definition `:id`, namespace and bound app hash. It matches aliases, adds nodes, edges and refs, and applies declared label additions/removals and nonconflicting changes to node props. Existing aliases keep their identities. |
| Guard against concurrent edits | Supply `--expected-sha256 HASH` to `doc edit` for the source file. Instance write commands accept `--expected-frontier REV` for the instance revision. `doc show FILE` reports the revision. A stale precondition refuses the write. |

`doc update` compares the previous definition, the new definition and the live node. An unchanged source prop preserves the live value. A changed source prop applies if the live value still equals the old value. If the live value already equals the new value, no prop write is needed. A third value yields `revision_conflict`. Removing an ordinary prop from the source can therefore unset it. Omitting a previously explicit status asks for the app’s initial status. Labels use the difference between the old and new declarations. [Update implementation](../../crates/pim-app/src/document/update.rs)

Removing a declared node, edge or ref from a revision yields `structural_removal_unsupported`. Renaming a node or edge alias implies removing its old declaration. Existing node kinds and edge types/endpoints are fixed. Changing an existing edge’s props yields `edge_payload_update_unsupported`. There is no `doc set` for edge payloads and no `doc rm`. A rejected revision leaves the instance intact. For a separately instantiated graph, the revised source is free to declare a different structure.

## Read the persisted journal

Open `run.edn` after the example. Its `:instance` document contains metadata, `(journal "_config" ...)` for the app and definition lineage, `(journal "release" ...)` for graph changes, and a final `(end {:events N :digest "…"})`. Each `(event IOTA {:digest "…"})` contains one operation. The iota uses **string keys**. The namespace and target identify the affected node, `(lamport, replica)` orders events, `at` is Unix time in milliseconds, and `by` identifies the actor when supplied. Target IDs, stamps and digests vary between instantiations.

This is one complete persisted event from the example, with whitespace added for readability. It is an excerpt to inspect inside a journal. `doc validate` takes the complete document.

```clojure
(event {"at" 1795358018012 "by" "reviewer" "lamport" 10 "ns" "release"
        "op" {"field" "checks_done" "op" "set" "value" [1 2]}
        "replica" "pim-doc-11a818a2-d237-46e4-974b-07768b693730"
        "target" "9a7e6bd6ef3cbd55ca5e0c4a6c4be2da3d10fe2cb42ffe548ef10a39c40f4a85"}
       {:digest "b0ddee85a3c1bec6bfa80d2893adbbdb59672a14d426cdbf3f5ca8f3e6f7eec7"})
```

The following are inner `"op"` maps. Uppercase identifiers stand for generated IDs or values.

| Change | Generated operation and effect |
| --- | --- |
| Create node | `{"op" "create" "kind" "task" "props" {...}}` targets the new node ID. Instantiation also emits `label_add` for `pim-alias:ALIAS`. |
| Change one prop | `{"op" "set" "field" "title" "value" "Ship package"}`. Each set names one field. A vector or map supplies the value for the whole field. |
| Change status | A nonclosed state uses `set` on `status`. Closing uses `{"op" "close" "reason" "Artifact built"}` (reason optional). Moving a closed node to a nonclosed state can emit a status `set` followed by `{"op" "reopen"}`. App verbs can add other operations. |
| Change labels | `{"op" "label_add" "label" "reviewed"}` or `{"op" "label_remove" "label" "release"}`. Membership is tracked per label. |
| Add an edge | `{"op" "edge_add" "id" EDGE "type" "blocks" "from" SHIP "to" BUILD "props" {"pim-alias" "needs-build" "reason" "Needs artifact"}}`. The iota targets `SHIP`, the source node. Incoming edges are derived from the same relationship. |
| Remove an edge | `{"op" "edge_remove" "id" EDGE}` targets the source and removes that specific relationship from the live adjacency. Both endpoint nodes survive. |
| Attach or detach a ref | `{"op" "ref_add" "id" REF "kind" "path" "target" "release.md" "role" "checklist"}` or `{"op" "ref_remove" "id" REF}`. The outer iota target is the owning node, the inner ref target its locator. |
| Remove a node | `{"op" "tombstone"}` marks its ID deleted. The journal retains its history. Live node listings exclude it, further writes to it conflict, and `reopen` cannot undo deletion. Tombstoning does not emit an `edge_remove` for each incident edge. |

Use the CLI to generate event records and their integrity metadata. `pim doc validate FILE` checks the instance’s ordering, counts, digests, identities and closure. `pim doc export FILE` produces an instance with history. `pim doc export FILE --definition` produces a reusable snapshot without IDs or event history. Whole-store `graph export` has its own backup format. [Instance format](../../crates/pim-document/src/instance.rs) · [Core op definitions](../../crates/pim-core/src/model.rs) · [Projection semantics](../../crates/pim-core/src/merge.rs) · [Graph interchange](README.md#file-dsns-and-graph-interchange)

## Explicit removals in a store

To try removal on a separate persisted copy, continue in the same directory with `jq` installed. `doc freeze` copies the instance journal into a Ladybug store. Subsequent store commands affect that copy. Read edge and ref IDs from their respective lists because multiple relationships or refs can share a target.

```sh
pim doc freeze run.edn store
p() { pim --store "ladybug:$PWD/store" --namespace release --json "$@"; }
ship=$(pim --json doc show run.edn ship | jq -er '.data.node.id')
edge=$(p edge list "$ship" | jq -er '.data.edges[0].id')
ref=$(p ref list "$ship" | jq -er '.data.refs[0].id')
p edge rm "$ship" "$edge"
p ref rm "$ship" "$ref"
p node rm "$ship" --yes
pim owner stop --store-dir "$PWD/store"
```

Here each list has exactly one entry. The first two removals returned `ok: true`. The node removal returned `data.node.tombstoned: true`. A subsequent `node update` on that ID returned `conflict`.

For other store mutations, `node create --kind K` accepts `--prop k=v`, `--prop-str k=v` and `--label L`. `node update ID` accepts `--set k=v`, `--set-str k=v`, `--status S`, `--add-label L` and `--rm-label L`. Store property flags parse **JSON** with a string fallback. For an ordinary property use `--set k=null` to unset it and `--set-str k=null` for the literal string. `node close` and `node reopen` change lifecycle state. `label add|rm ID LABEL` changes one label. `edge add FROM TO --type TYPE` accepts initial `--prop` values. Replacing a live edge explicitly means removing its ID and adding a new relationship. `ref add ID --kind KIND --target LOCATOR [--role ROLE]` generates a ref ID. Store commands address nodes by full ID or unique prefix. Use `--help` on the specific command for its flags. App validation and process guards still apply to writes.
