# PIM EDN forms (version 1)

Choose a file format by what the reader should recover. A **definition** describes a graph with local aliases. An **app-definition** describes the vocabulary and commands available to a graph. An **instance** preserves the journal identities and history of a particular graph. A full-store **authority backup** uses a separate top-level map and the `graph` commands.

| To look up | See |
| --- | --- |
| Available declarations, arguments and literal types | This page |
| AppSpec constraints, command arguments, templates and actions | [AppSpec](appspec.md) |
| Changing definitions, instances or stored graph state | [Mutations](mutations.md) |
| Sharing definitions, mounting and invoking processes | [Composition](composition.md) |

## Reader and literals

Files use UTF-8 without a byte-order mark. The file readers accept `.edn` and `.pim`. Spaces, tabs, CR, LF and commas separate forms. A semicolon starts a line comment. `#_` discards the next syntactically complete form. The reader limits input to 16 MiB, collection nesting to 128 levels, and simultaneously pending discard/tag prefixes to 128. It checks matching delimiters, map pairing and duplicate keys. [Reader](../../crates/pim-document/src/syntax.rs) · [Data profile](../../crates/pim-document/src/profile.rs)

| In graph property data | Stored value |
| --- | --- |
| `nil`, `true`, `false` | JSON null or boolean |
| `-24`, `0`, `17` | Signed 64-bit decimal integer |
| `0.25`, `-2e3` | Finite 64-bit floating-point number. Leading zeros, hexadecimal integers, ratios and non-finite literals are rejected. |
| `"line\nnext"` | String. Escapes are `\"`, `\\`, `\t`, `\r`, `\n` and `\uXXXX` (including paired surrogates). |
| `:open`, `:task/result` | Strings `"open"`, `"task/result"`. The leading colon is syntax. |
| `[1 :open nil]` | Ordered array of data values |
| `{:min_sources 2 "display name" "Draft"}` | Object. Keys may be keywords or strings. Spelling and case are preserved. `:x` and `"x"` in one map collide after conversion. |

Lists `(...)` introduce declarations. A bare symbol can name a form, alias or reference in its designated position. A bare symbol or list in property data is an error. Sets `#{...}`, tagged literals, characters, bigint (`1N`) and big decimal (`1M`) syntax have no property representation. The reader rejects quote, syntax quote, unquote, metadata, dereference, auto-resolved keywords, namespaced maps, regexes and anonymous functions. There is no evaluation, variable substitution or include in the document reader. App command templates have their own syntax.

A symbol or keyword can contain alphanumerics and `.*+!-_?$%&=<>` plus at most one namespace separator `/`. Each part is nonempty and cannot start with an ASCII digit or a number-like prefix such as `-2`. `/` alone is a special symbol. Declaration aliases have the narrower grammar below.

## Document envelope

Every document has exactly one effective top-level list `(pim HEADER BODY...)`. `HEADER` is a closed **keyword-keyed** map. It requires `:format :pim/document`, `:version 1` (integer), and one of the role keywords below. Optional `:id` and `:doc` both take strings. A definition's `:id` identifies its lineage across updates. `:doc` carries descriptive text. Neither changes the declared graph. File extensions do not select a role. [Envelope](../../crates/pim-document/src/envelope.rs) · [Semantic form](../../crates/pim-document/src/lower.rs)

| `:role` | Body |
| --- | --- |
| `:definition` | Exactly one `(namespace NAME APP-REF DECL...)` |
| `:app-definition` | Exactly one `(app NAME META? APP-DECL...)` |
| `:instance` | An `(instance ...)` header, journal sections and a final `(end ...)` trailer |

In the signatures below, uppercase words stand for arguments, `?` means optional, and `...` means zero or more. Literal EDN vectors always use square brackets.

## Graph definitions

```clojure
(pim {:format :pim/document :version 1 :role :definition :id "release"}
  (namespace release {:app issue}
    (issue build {:title "Build the package"})
    (node verify :task {:title "Verify the package"})
    (depends-on verification-input verify build)
    (label verify "priority:p1")
    (ref verify "file:checks/release.md" {:role "instructions"})))
```

`namespace` takes a symbol made of ASCII letters, digits, `.`, `_` and `-`. The name must also be a readable symbol, cannot begin with `.`, cannot end with `.lock`, and cannot be `_config`. The required map accepts only `:app` and optional `:app_hash`. `:app` is a symbol or string naming a catalog app, using the alias grammar. Paths, URLs and filenames ending in `.toml`, `.edn` or `.pim` are rejected. `:app_hash` is a string of 64 hexadecimal digits pinning the app's BLAKE2b-256 identity. Use the catalog hash of the compiled AppSpec text. The SHA-256 of the EDN source identifies a different artifact. An unpinned name must resolve unambiguously. Historical catalog revisions require a pin. [App resolution tests](../../crates/pim-document/tests/app_resolution.rs) · [Catalog and vocabulary](../../crates/pim-document/src/vocab.rs)

| Form | Arguments and effect |
| --- | --- |
| `(node ALIAS KIND PROPS?)` | Create a node. `KIND` is a nonempty keyword or string. `PROPS` defaults to `{}`. `app` and `app_hash` at the root of the map are loader-owned. |
| `(edge ALIAS TYPE FROM TO PROPS?)` | Create a directed edge from one node to another. `TYPE` is a nonempty keyword or string. The loader reserves edge property `pim-alias`. |
| `(label TARGET TEXT)` | Add a nonempty string label to a node. `pim-alias:` is reserved. An identical label on the same node is a duplicate. |
| `(ref TARGET "locator" OPTS?)` | Attach an artifact to a node. A plain path or simple `file:` locator identifies a file. A URI can identify an artifact in another system. Options are `{}` or `{:role "text"}`. |
| `(ref TARGET KIND "locator" OPTS?)` | Set the kind explicitly with `:url`, `:path`, `:node`, `:commit`, `:blob` or `{:custom "name"}`. Existing typed refs retain their meaning. |

Nodes and edges share an alias space. An alias is a bare symbol matching `[A-Za-z][A-Za-z0-9_.-]{0,63}`. Endpoints and label/ref targets are node aliases. The compiler collects declarations first, so forward references work. A bare reference searches its scope and then enclosing scopes. `S/A` refers to local alias `A` in scope `S`. Duplicate aliases and shadowing an outer alias are errors. Strings inside properties remain data. The loader records a node's qualified alias in a `pim-alias:` label and an edge's qualified alias in its `pim-alias` property.

### File and URI references

Use `file:helper-script.js` when the script ships beside the definition. If the EDN lives in `reviews/`, the orchestrator opens `reviews/helper-script.js`. For a helper in a subdirectory, use `file:tools/helper-script.js`. An orchestrator that mounts a process for later use should retain the source directory or bundle location so a worker can resolve the path from another working directory. Compilation and mounting record the pointer without opening the file, making a network request or running the helper.

| Authored locator | Kind and target returned by `pim ref list` |
| --- | --- |
| `"file:helper-script.js"` or `"helper-script.js"` | `path`, `helper-script.js` |
| `"https://example.org/review.md#criteria"` | `url`, the full URI including the fragment |
| `"urn:example:review:v2"` | `url`, `urn:example:review:v2` |
| `"file://server/share/checks.js"` | `url`, the full file URI including its authority |

A URI scheme begins with an ASCII letter, followed by letters, digits, `+`, `-` or `.` and a colon. PIM preserves the spelling of a general URI. For a simple `file:` locator it removes the prefix and stores the path; a file URI with an authority, percent encoding, query or fragment retains its URI spelling. The orchestrator chooses the resolver for each scheme. For a literal path whose first component looks like a scheme, use `./` or the explicit `:path` form.

`(ref verify "file:helper-script.js")` and `(ref verify :path "helper-script.js")` represent the same reference. Owner, kind, stored target and role determine duplicate detection. Canonical EDN formatting emits the explicit kind, so existing readers can still read the canonical output.

### App-derived forms and sugar

Each app kind or edge type whose name is a plain unqualified symbol supplies a form head. `(KIND ALIAS PROPS?)` is shorthand for `node`. `(TYPE ALIAS FROM TO PROPS?)` is shorthand for `edge`. Use generic forms for names that cannot be form heads. App command names and label-set names do not add graph declarations. Structural names, generic heads, app-derived names and special aliases must resolve without collisions. An app cannot declare the loader's `pim-alias` label set. [Vocabulary construction](../../crates/pim-document/src/vocab.rs)

| Bundled app | Node heads | Edge heads and special forms |
| --- | --- | --- |
| `issue` | `task`, `epic`, `gate`, `issue` (alias for `task`) | `blocks`, `parent-child`, `waits-for`, `discovered-from`, `related`. `(depends-on E DEPENDENT PREREQUISITE PROPS?)` means `blocks` from dependent to prerequisite. `(contains E CONTAINER MEMBER PROPS?)` means `parent-child` **from member to container**. |
| `guidance` | `rule`, `guidance` | `supersedes`, `elaborates` |
| `provenance` | `claim`, `source`, `evidence` | `supports`, `refutes`, `cites`, `derived-from` |
| `process` | `process` (scope), `start-event` (`start`), `task`, `exclusive-gateway`, `end-event` (`end`) | `sequence-flow` connects elements. The scope generates `element-of` membership. See restrictions below. |

The selected AppSpec defines required properties, allowed statuses, labels and edge constraints. Ordinary property maps are open to additional data. Properties such as `:title`, `:description` and `:params` have no special EDN reader syntax. [Bundled app definitions](../../apps) · [AppSpec](appspec.md)

### Process scope and routing

`(process ALIAS PROPS? DECL...)` creates a process root and a child scope. Each element declared there gains an `element-of` edge to the root. The process app requires a root `title`. Several sibling processes can share a namespace. Scopes cannot nest. Elements must belong to a process, and sequence flows must stay within one process. The process validator rejects run-state kinds `process-run`, `occurrence`, `attempt` and run links `instance-of`, `occurrence-of`, `in-run`, `attempt-of` in authored definitions. [Process validator](../../crates/pim-document/src/process.rs) · [Process vocabulary](../../apps/process.app.edn)

| Form in a process scope | Recognized process properties and constraints |
| --- | --- |
| `(start ALIAS PROPS?)` | Exactly one start event per process. No incoming flow. |
| `(task ALIAS PROPS?)` | Requires non-null `:executor`. A descriptor such as `{:kind :agent :role "editor"}` tells the external executor who should claim the task. Optional `:rework {:max_cycles N}` permits bounded rework, with nonnegative integer `N`. A repeating task uses `:repeat {:max_rounds N :independent true}` for bounded child rounds at run time. |
| `(exclusive-gateway ALIAS PROPS?)` | `:outcomes` is a nonempty vector of distinct nonempty names (keywords become strings). Optional `:default` names one of them. |
| `(sequence-flow ALIAS FROM TO PROPS?)` | For a gateway source, `:outcome` names a declared outcome and must be unique among its outgoing flows. Other sources cannot label a flow with an outcome. A start or task may have at most one outgoing flow. |
| `(end ALIAS PROPS?)` | `:result` defaults to `:success` and also accepts `:exception`. At least one success end is required. End events have no outgoing flow. An exception end without inflow serves as an error end (at most one). |

The [review examples](../../examples/review-processes/README.md#read-an-assignment-from-the-mounted-task) use three task properties for agent dispatch. `:instructions` holds the actual assignment. `:inputs` and `:outputs` describe named fields with a type, a required flag and a description. These task properties participate in the process definition digest. A run records that digest. While it is running, PIM refuses an in-place edit to a task’s instructions. Mount a revised definition separately for new runs. The orchestrator can read the start-time assignment from the occurrence’s `definition.props`. It supplies revision-specific values and checks the task contract before reporting a result. `run ready` also names the reusable task’s `element_id` for looking up external references. A `ref` can point to a script or template; pin the artifact separately if its contents must be reproducible. [Definition digest](../../crates/pim-document/src/process.rs)

A success end may declare `:outputs`, a map keyed by nonempty output names. Each value is a type name or `{:type TYPE :required BOOL :from TASK}`. The type is `:string`, `:number`, `:integer`, `:boolean`, `:object`, `:array` or `:any`. In the map form, `:type` defaults to `:any` and `:required` defaults to `true`. Optional `:from` names a task of this process, for example `:distribute`. An exception end cannot declare outputs to publish. Output checks use the end reached by that run. Declaration of `:executor` is checked at compile time, while execution, output delivery and round limits have runtime semantics. [Publication example](../tutorial/publication.edn) · [Review rounds example](../tutorial/review-rounds.edn) · [Composition](composition.md)

The flow graph must be acyclic. Each element other than the error end must be reachable from the start and able to reach an end. A conditional branch cannot join a predecessor outside all of that gateway's branches in a way that makes the join ambiguous. General BPMN forms such as parallel gateways, subprocesses, loops, boundary events, pools and lanes are outside this profile. Use the validator's `rule` and source location to identify the offending element or flow.

## App definitions

```clojure
(pim {:format :pim/document :version 1 :role :app-definition}
  (app checklist {:version 1}
    (kind item {:required_props ["title"] :statuses [:open :closed]})
    (edge-type follows {:from [item] :to [item]})
    (transition item {:from :open :to [:closed]})))
```

An `app` takes a plain symbol or nonempty string name, optional metadata and declarations. Metadata has one key, `:version` (unsigned 32-bit integer, default `0`). App version is independent of document version. App records accept keyword or string keys with exact spelling. The compiler rejects unknown fields, duplicate normalized keys and repeated positional names in field maps. A declaration name is a plain symbol or nonempty string. Kind references use symbols or strings. Statuses, label values and readiness roles use keywords or strings. Lists of values use EDN vectors. [Compiler field tables and type reader](../../crates/pim-document/src/appdef.rs)

| App declaration | Accepted fields and meaning |
| --- | --- |
| `(kind NAME MAP?)` | `:required_props` (vector of property-name strings), `:statuses` (status names, default `[:open :closed]`), `:initial_status` (initial name). |
| `(label-set NAME MAP?)` | `:values` (allowed value names), `:exclusive` (at most one value per node), `:applies_to` (vector of kind references). |
| `(edge-type NAME MAP?)` | `:from` and `:to` (vectors of allowed endpoint kinds), `:required_props` (strings), `:blocking` (boolean), `:readiness` (role `:dependency`, `:blocker`, `:parent` or `:children`). |
| `(readiness MAP?)` | At most once. `:actionable_statuses` and `:done_statuses` classify statuses. `:gate_kinds` and `:gate_labels` identify gates. `:exclude_kinds` removes kinds from ready results. Kind fields take kind-reference vectors, labels take strings, and statuses take names. |
| `(transition KIND? MAP)` | Required `:from` (status name) and optional `:to` (vector of destination statuses). The optional positional kind restricts the transition. |
| `(command NAME MAP?)` | `:description` (text), `:args` (ordered vector of argument maps), one action (`:create`, `:update`, `:list` or `:builtin`), and `:defaults` (map of boolean, integer or string defaults). `:builtin` names a registered builtin with a string. |

### Command field directory

These keys belong inside the corresponding `command` field. Text templates are strings. A text map maps field names to strings. The command interpreter defines substitution, argument validation, edge direction and action execution. [Command semantics and examples](appspec.md)

| Map | Keys |
| --- | --- |
| One `:args` entry | Required `:name` string. `:positional`, `:flag`, `:required`, `:node` are booleans. `:default` and `:help` are strings. `:enum` lists string choices. |
| `:create` | Required `:kind` string, `:props` text map, `:labels` string vector, `:edges` vector of edge actions. |
| `:update` | Required `:target` string, `:set` text map, `:unset` string vector (props removed from the node; not `status`), `:add_labels` and `:remove_labels` string vectors, `:reason` and `:comment` strings, `:edges` vector, `:refuse_if` map. Its fields are `:assignee_set_to_other` (boolean), `:blocked` (boolean: refuse a target the app's readiness rules report as blocked) and `:status_not_in` (string vector: refuse unless the target's effective status is listed). |
| One `:edges` entry | Required `:to` and `:type` strings. `:when` condition string, `:props` text map, `:same_kind` boolean, `:then_set_target` text map. |
| `:list` | `:filter` map and `:show` string vector. Filter fields are `:kind` and `:status` strings, `:labels` string vector, `:props` text map (top-level props that must equal the string value) and `:open` boolean. |

The app compiler checks declarations and references and the CLI checks the builtin registry. A user-defined `(form ...)` declaration is unsupported. The shipped app files are complete working examples. [Issue app](../../apps/issue.app.edn) · [AppSpec](appspec.md)

## Instance journals

`pim doc instantiate` produces an instance file from a graph definition. Generate the file when exact events, timestamps, identities and lineage matter. All control maps below are closed and keyword-keyed. The following is a grammar sketch with placeholders. A runnable journal with real hashes is linked below. [Instance reader and writer](../../crates/pim-document/src/instance.rs) · [Complete instance fixture](../../crates/pim-app/tests/fixtures/s02-instance-issue-plan.edn)

```text
(pim {:format :pim/document :version 1 :role :instance}
  (instance {:id ID :definition LINEAGE :frontier HASH})
  (journal "_config" (event PAYLOAD {:digest HASH}) ...)
  (journal "user-namespace" (event PAYLOAD {:digest HASH}) ...)
  (end {:events COUNT :digest HASH}))
```

| Form or field | Meaning |
| --- | --- |
| `instance` | Exactly one header. `:id` is the nonempty instance identity string, `:definition` is the lineage record, `:frontier` hashes the per-namespace revision. |
| `:definition` | Required `:semantic_sha256` and `:source_sha256` hash the normalized definition and the original bytes respectively. Optional `:id` and `:source` are nonempty strings. Header hashes are 64 lowercase hex digits. |
| `journal` | First argument is a namespace string. Each namespace may appear only once. The writer emits `_config` first and omits empty sections. Events must agree with their section and increase strictly by `(lamport, replica)`. |
| `event` | Two maps. The payload is an exact wire event with **string keys throughout** and JSON values (`nil` spells null). Fields are `"lamport"`, `"replica"`, `"at"`, `"ns"`, `"target"`, `"op"` and optional `"by"`. Metadata is exactly `{:digest HASH}`. The event digest excludes wall-clock `at`. |
| `end` | Must be last. `:events` counts all events. `:digest` hashes their concatenated canonical JSON in section order, including `at`. |

The reader verifies payload shape and canonical encoding, count, order, event and trailer digests, frontier, lineage and content-derived IDs. CLI validation also checks journal closure. The `"op"` payload map has its own `"op"` discriminator. Each row lists the remaining keys in that map. A question mark marks an optional key.

| Operation | Wire fields |
| --- | --- |
| `create` | `kind`, `props?` |
| `set` | `field`, `value` |
| `close` | `reason?` |
| `reopen`, `tombstone` | None |
| `edge_add` | `id`, `from`, `to`, `type`, `props?` |
| `edge_remove`, `ref_remove` | `id` |
| `label_add`, `label_remove` | `label` |
| `ref_add` | `id`, `kind`, `target`, `role?` |
| `comment` | `body` |
| `gate_resolve` | `by` |

To change state, use the supported mutation operations and let the writer compute the resulting journal. [Operation schemas](../../crates/pim-core/src/model.rs) · [Mutations](mutations.md)

## Store files and sidecar logs

An `edn:` store (ADR 0021) is written by PIM and is not meant to be edited: every form is digest-protected, and a hand edit is refused as a defect. Unlike a version 1 document, a store file is a sequence of top-level forms. Each form occupies exactly one line and ends with a newline, so a command is appended without rewriting the file.

```clojure
;; NAME.edn
(pim {:format :pim/store :version 1 :id "STORE-ID" :log :inline})
(record {...})                        ; only after pim compress: one per node
(snapshot {:head "HASH" :seq 10 :records 6 :clock {"lamport" 15 "namespaces" {"local" 15}} :digest "HASH"})
(command {:seq 11 :parent "HASH" :digest "HASH"} (event {...} {:digest "HASH"}) ...)

;; NAME-log.edn
(pim {:format :pim/store-log :version 1 :store "STORE-ID" :base "HASH" :seq 10})
(command {:seq 11 :parent "HASH" :digest "HASH"} (event {...} {:digest "HASH"}) ...)
```

| Form | Meaning |
| --- | --- |
| `pim` in `NAME.edn` | The header, always the first line. `:id` is the store id. `:log` is `:inline` or `:sidecar` and says where commands go when no sidecar exists yet. It is a setting, not part of the store's identity. |
| `record` | One node's complete reducer record with string keys: the visible `"node"` and its merge state (`"created"`, `"field_stamps"`, `"status_stamp"`, `"labels"`, `"edges"`, `"refs"`, `"comments"`, `"gates"`). Tombstoned nodes are included. Records appear only before a `snapshot`, in node id order. |
| `snapshot` | Present only in a compressed file, after its records. `:head` and `:seq` are the head and number of the last command the records cover. `:records` is their count. `:clock` is the Lamport high-water mark, store-wide and per namespace. `:digest` covers the records, the clock, the head and the number. |
| `command` | One committed application command: every event it wrote, all or nothing. `:seq` numbers commands from 1 over the life of the store. `:parent` is the head before it. `:digest` is the sha256 of the canonical JSON of the parent, the number and the events including `at`, and becomes the head. |
| `event` | The instance-journal event form above: the exact wire event and its digest, which excludes `at`. |
| `pim` in `NAME-log.edn` | The sidecar header. `:store` is the id of the store it belongs to. `:base` and `:seq` are the head and number it continues from. |

The first command's parent is the genesis head, the sha256 of the canonical JSON of the header's format, version and store id. Each form is subject to the reader limits (16 MiB, 128 levels); the file as a whole has no size limit. A sidecar that exists is read after the store file, whatever `:log` says.

`pim compress --redact-value TEXT` writes records in which each value that contained `TEXT` is the string `"[pim:redacted]"`. The forms, the header and the snapshot's `:head` and `:seq` are otherwise those of a plain compress, and no form marks the file as redacted. [Removing journal values](../adr/0022-removing-journal-values.md)

Only the final line can be torn, and only when it has no newline. A complete, valid command that chains from the head is committed, and the next writer adds the newline. Anything else on that line was never acknowledged: a reader ignores it and the next writer truncates it. Every other defect is refused with `wal_error` and nothing is changed: a line that is not a valid form, a bad digest, a broken chain, a gap in the numbering, an unknown form, or a sidecar for another store or another head. [Format reader and printer](../../crates/pim-document/src/store_file.rs) · [Store backend](../../crates/pim-app/src/edn.rs) · [Record form](../../crates/pim-core/src/record.rs)

## Full-store graph backup

For an EDN store, `pim graph export file:graph.edn` writes this first line followed by the complete inline store representation. `HASH` is the lowercase hexadecimal SHA-256 of every byte after the first newline, including the final newline. The body preserves the store UUID, any snapshot, and the retained command chain from both the store file and its sidecar. `offline:` verifies the archive independently of neighboring files. `graph import` restores the verified body to a fresh EDN destination.

```text
(pim {:format :pim/store-archive :version 1 :sha256 HASH})
```

For a Ladybug store, the same command writes one top-level EDN map with string keys. `graph import` and the read-only `offline:` store reader consume this format. An `edn:` destination of `graph import` turns it into a store file of the format above. The map's `"format"` is `"pim-authority-backup"` and `"version"` is integer `1`. `"store_id"` and `"journal_id"` identify the source. `"head"` contains `"sequence"` and `"id"` for the captured journal head. `"commands"` is an ordered vector of records, each holding `"head"` and the exact `"envelope"` with command identity, events, clocks and receipt information. The chain starts at genesis, advances without gaps and ends at the captured head. Unknown backup fields are rejected. Document-reader size and representation limits apply to export as well as import. [Graph commands](../../crates/pim-app/src/graph.rs) · [Backup schema](../../crates/pim-ladybug/src/store/authority.rs) · [Envelope fields](../../crates/pim-core/src/authority.rs) · [Import and fork examples](README.md#file-dsns-and-graph-interchange)

## Validate a file

Save either complete example above with a `.edn` extension and run `pim --json doc validate FILE`. From the repository root the following commands exercise all three document roles, including the instance integrity checks.

```sh
pim --json doc validate docs/tutorial/publication.edn
pim --json doc validate apps/issue.app.edn
pim --json doc validate crates/pim-app/tests/fixtures/s02-instance-issue-plan.edn
```
