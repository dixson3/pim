# PIM EDN language reference

PIM EDN is the declarative text format for PIM graphs. A document describes nodes, edges,
labels and references, or an app definition, or a complete instance history. It uses the
Lispy declaration style `(issue research {...})`: parenthesized forms are data, never function
calls. Nothing in a document is evaluated.

## Status of this reference

The [index](README.md) explains the three status labels. Everything below is **implemented**
in the reviewed working tree on baseline `d60bacc`, which is not yet committed, unless a
paragraph says otherwise. Sections marked *accepted, not implemented* or *proposed* describe
behaviour that does not exist yet.

The authority for this behaviour is
[contracts.md](../plans/edn-native-pim/contracts.md), including its "Amendments recorded during
execution". The code lives in `crates/pim-document` (reader, compiler, diagnostics) and
`crates/pim-app/src/document*` (runtime).

## Contents

- [Envelope and roles](#envelope-and-roles)
- [EDN profile](#edn-profile)
- [Forms](#forms)
- [Aliases and identity](#aliases-and-identity)
- [Canonical formatting](#canonical-formatting)
- [Diagnostics](#diagnostics)
- [Limits](#limits)

## Envelope and roles

A document is UTF-8 text with no byte-order mark. It holds exactly one top-level form:

```clojure
(pim {:format :pim/document :version 1 :role :definition :id "storage-plan" :doc "optional"}
  BODY...)
```

The header map is closed:

| Key | Required | Value |
| :-- | :-- | :-- |
| `:format` | yes | `:pim/document` |
| `:version` | yes | `1` |
| `:role` | yes | `:definition`, `:app-definition` or `:instance` |
| `:id` | no | string. For a definition this is its identity for `update` (lineage) |
| `:doc` | no | free-text string |

Any other key is `unknown_header_key`. A missing key is `missing_header_key`. The role is never
inferred, and the file extension never selects or overrides the semantics. Path loading accepts
only `.edn` (the default) and `.pim` (an alias for the same format). Any other extension is
`unsupported_extension`. A second top-level form is `extra_top_level_form`. Valid EDN with a
different top-level form is `not_pim_document`.

The body depends on the role:

| Role | Body | Written by | See |
| :-- | :-- | :-- | :-- |
| `:definition` | exactly one `(namespace NAME {:app APP [:app_hash HEX64]} DECL...)` | people | [Forms](#forms) |
| `:app-definition` | exactly one `(app NAME {:version N} APP-DECL...)` | people | [App-definition forms](#app-definition-forms) |
| `:instance` | `(instance {...})`, then one `(journal "NS" (event ...)...)` per namespace, then `(end {...})` | PIM only | [roles-and-persistence.md](roles-and-persistence.md) |

Passing a document with the wrong role to an operation is `role_mismatch`; for example,
`instantiate` given an instance file.

### The namespace header

`(namespace NAME {:app APP})` names the runtime namespace exactly as written. `NAME` must match
`[A-Za-z0-9._-]+` and cannot be `_config`. `:app` is required (`app_required`), so there is no
unbound "generic" document mode. `:app_hash` is optional. When present it must be the full 64
hex digits of the ADR 0012 app hash (`invalid_app_hash` otherwise), and it must match the
resolved app exactly (`app_hash_mismatch`). Version 1 allows exactly one namespace per
definition (`multi_namespace_unsupported`) and one app per namespace.

### App resolution

Apps are resolved only from a closed catalog. A document never names a path or URL:
`app_locator_unsupported` is reported for app names containing `/`, `\` or `:`, or ending in
`.toml`, `.edn` or `.pim`. Loading never reads other files or the network. The catalog is:

1. on resume or update, the app already bound in the instance's own `_config` journal;
2. otherwise, the shipped apps (`issue`, `guidance`, `provenance`, `process`), compiled from
   the [bundled EDN definitions](#bundled-apps), plus any app documents the caller passes
   explicitly (`--app-file`, TOML or EDN).

Without a hash pin, the single catalog entry with that name is used. If several entries share
the name, the result is `app_ambiguous`; if none matches, `app_unresolved`. Entries are
unique by name and hash, so an `--app-file` that compiles to the same canonical TOML as the
shipped app is the same entry. A *different* `issue` document passed with `--app-file`, such as
the pre-EDN `apps/compat/issue.toml`, needs an `:app_hash` pin, because the shipped `issue` app
is always in the catalog (see [operations.md](operations.md#errors)).

## EDN profile

PIM EDN is a strict subset of EDN.

**Admitted**: lists (declarations only), vectors, maps, strings, keywords, symbols, integers,
floats, `true`, `false`, `nil`, `;` comments, commas (whitespace) and `#_` discards.
Multiline strings are allowed and kept exactly.

**Recognized and refused** with `unsupported_construct`. These are valid EDN, but they have no
exact JSON property mapping in version 1: sets `#{}`, characters `\c`, every tagged literal
(`#inst`, `#uuid`, `#pim/...`), `N` and `M` number suffixes, and lists in value position.

**Stricter than EDN**, refused as `invalid_token` even where some readers accept them:

- symbols or keywords with `:` or `#` after the first character;
- `::kw` and `#:ns{}`;
- the reader macros `'`, `@`, `` ` ``, `^` and `~`;
- `#"re"` and `#(...)`;
- leading-zero integers (`007`), `0x..` and ratios.

Only the escapes `\t \r \n \\ \"` and `\uXXXX` are allowed. A lone surrogate is
`invalid_escape`. `.0`, `1.` and malformed `\u` escapes are refused, as the EDN specification
requires.

**Duplicates** are errors, never last-wins: `duplicate_map_key` and `duplicate_set_element`.
They point at the second occurrence.

### Values

Property values map to JSON:

| EDN | JSON | Notes |
| :-- | :-- | :-- |
| `nil` | `null` | |
| `true` / `false` | boolean | |
| string | string | |
| integer | integer | must fit in i64, else `integer_out_of_range`. Never wrapped, widened or turned into a float |
| float | number | finite, correctly rounded. `1e999` is `float_out_of_range`; NaN and infinity cannot be written |
| keyword | string | `:open` → `"open"`, `:a/b` → `"a/b"` |
| vector | array | |
| map | object | |
| symbol | refused | `symbol_in_value`: references are declarations, not data |

Property keys are keywords or strings, copied verbatim with **no case conversion**
(`:min_sources` stays `min_sources`). Two keys that map to the same JSON key are
`duplicate_property_key`.

Numbers keep their kind: an integer stays an integer and a float stays a float. Canonical
printing writes a float exactly as PIM's canonical JSON does (`1.0`, `-0.0`, `1e+16`,
`5e-324`), so float text always contains `.` or `e`. Reading uses a correctly rounded parser.
For every representable value, printing, reading back and re-encoding gives identical bytes.

Canonical printing sorts object keys. It prints a key as a keyword when it is a valid simple
keyword and as a string otherwise. Strings escape only `"`, `\` and C0 control characters.

### No evaluation

Reading never runs code, never resolves a reference, never reads another file and never touches
the network. No reader-tag handlers exist. Executor maps, check `argv` vectors and command
templates are inert data, and loading a document never runs an app command, gate, executor or
check.

## Forms

A namespace body holds declarations. Every form name in a namespace must be unique across the
structural, generic, app-derived and alias groups below (`form_name_collision`, checked when the
app is resolved). An unknown head symbol is `unknown_form`. A wrong argument count is
`bad_arity`, and a wrong argument type is `bad_argument`. A form in the wrong place, for example
`process` under the issue app, is `form_not_allowed_here`.

### Structural forms

`pim` (envelope), `namespace` (definition body), `app` (app-definition body),
`instance`/`journal`/`event`/`end` (instance body), and `process` (a scope, only under the
process app).

### Generic forms

These are always available in a namespace body:

| Form | Meaning |
| :-- | :-- |
| `(node ALIAS KIND PROPS?)` | a node of KIND (keyword or string) |
| `(edge ALIAS TYPE FROM TO PROPS?)` | an edge of TYPE, literally FROM → TO |
| `(label TARGET "text")` | a label on a node |
| `(ref TARGET REFKIND "locator" {:role "..."}?)` | an external reference. REFKIND is `:url`, `:path`, `:node`, `:commit`, `:blob` or `{:custom "name"}` |

A ref has no alias in version 1. It is identified by (target, kind, locator, role), and an exact
duplicate is `duplicate_declaration`. There is no `comment` form, because comments are history,
not definition. Generic forms keep round-trip coverage beyond what the convenience forms
express. `pim doc export --definition` writes only generic forms.

### App-derived forms

Every kind declared by the bound app whose name is a valid symbol becomes `(KIND ALIAS PROPS?)`.
Every declared edge type becomes `(TYPE ALIAS FROM TO PROPS?)`, with literal direction FROM → TO.
For the issue app these are `task`, `epic`, `gate`, `blocks`, `parent-child`, `waits-for`,
`discovered-from` and `related`.

### Alias tables

Alias tables are built-in data, not code. They cannot add validation.

**Issue app** (`issue`):

| Form | Lowers to | Direction |
| :-- | :-- | :-- |
| `(issue ALIAS PROPS?)` | node of kind `task` | |
| `(depends-on ALIAS DEPENDENT PREREQUISITE PROPS?)` | edge `blocks` | DEPENDENT → PREREQUISITE |
| `(contains ALIAS CONTAINER MEMBER PROPS?)` | edge `parent-child` | **MEMBER → CONTAINER** |

The direction follows the issue app's convention: the edge is written on the dependent or the
child. `contains` therefore reverses its argument order, which is the most common surprise.

**Process app** (`process`):

| Form | Lowers to |
| :-- | :-- |
| `(process ALIAS PROPS? ELEMENT... FLOW...)` | a `process` node, and a scope for its elements |
| `(start ALIAS PROPS?)` | node of kind `start-event` |
| `(end ALIAS PROPS?)` | node of kind `end-event` |
| `(task ALIAS PROPS?)`, `(exclusive-gateway ALIAS PROPS?)` | app-derived node forms |
| `(sequence-flow ALIAS FROM TO PROPS?)` | app-derived edge form; `{:outcome :name}` on a gateway outflow |

Nesting under `(process ...)` gives alias scope and membership, **never ownership**. Each element
gets the qualified alias `<process>/<element>` and a generated `element-of` edge (element →
process) with alias `<process>/<element>#element-of`. Nesting implies no cascading deletion or
lifecycle. Run-state kinds (`process-run`, `occurrence`, `attempt`) and run links cannot be
declared (`invalid_process`, rule `run_state_in_definition`). Known BPMN constructs outside the
profile are `unsupported_bpmn_construct`, never `unknown_form`. The list is in
[process-profile.md](process-profile.md#unsupported-register).

**Other apps** (`guidance`, `provenance`, caller-supplied apps) get their app-derived forms
only.

*Proposed, not implemented:* per-app alias tables declared by a `(form ...)` declaration or an
AppSpec `[[forms]]` section (decision B-3, option a). `(form ...)` in an app-definition is
refused with `unsupported_construct` "form (B-3, proposed)".

### App-definition forms

An `:app-definition` is a serialization of the existing AppSpec. It is not a new app model.

```clojure
(pim {:format :pim/document :version 1 :role :app-definition :id "app/issue"}
  (app issue {:version 1}
    (kind task {:required_props ["title"] :statuses [:open :closed] :initial_status :open})
    (label-set priority {:values [:p0 :p1] :exclusive true})
    (edge-type blocks {:blocking true :readiness :dependency})
    (readiness {:actionable_statuses [:open] :done_statuses [:closed]})
    (transition task {:from :open :to [:closed]})
    (command close {:description "close a task" :args [...] :update {...}})))
```

| Form | AppSpec TOML section |
| :-- | :-- |
| `(kind NAME MAP?)` | `[[kinds]]` |
| `(label-set NAME MAP?)` | `[[label_sets]]` |
| `(edge-type NAME MAP?)` | `[[edge_types]]` |
| `(readiness MAP?)` | `[readiness]`, at most once |
| `(transition KIND MAP)` | `[[transitions]]` |
| `(command NAME MAP?)` | `[[commands]]`. Templates are data |

Map keys are spelled exactly like the TOML keys, and each map's key set is closed. Kind
references (`applies_to`, edge-type `:from`/`:to`, `gate_kinds`, the `transition` kind) are
symbols or strings that must name a `kind` declared in the same document. A symbol anywhere
else is `symbol_in_value`. The document compiles to canonical AppSpec TOML, which goes through
the unchanged AppSpec parser and validator. This is decision B-4, Option A; see
[Aliases and identity](#aliases-and-identity) for the hash.

Two checks are not done when an app is compiled. They run when a definition is resolved against
the app: the vocabulary checks (`vocabulary_mismatch`, `form_name_collision`) and
`reserved_label_set`, which refuses an app that declares a label set named `pim-alias`.

### Bundled apps

The shipped apps are authored as `:app-definition` documents in `apps/`. These files are
the only authoritative definitions. They are embedded in the library, CLI and bindings by
`crates/pim-document/src/bundled.rs`, and each is compiled once, with the compiler above, to
canonical AppSpec TOML.

| File | App | Role |
| :-- | :-- | :-- |
| `apps/issue.app.edn` | `issue` | issue tracking: tasks, epics, gates, readiness |
| `apps/guidance.app.edn` | `guidance` | rules and guidance with supersession |
| `apps/provenance.app.edn` | `provenance` | claims, sources and evidence |
| `apps/process.app.edn` | `process` | process definitions and bounded runs ([process-profile.md](process-profile.md)) |
| `apps/_config.app.edn` | `_config` | internal: how the reserved `_config` namespace stores app metadata and bindings (kinds `appspec`, `binding`, `settings`, `namespace` and their required props). It is not a schema for every AppSpec field |

EDN is the bundled **default source**. Stored and runtime identity are unchanged: the
compiled canonical TOML is what `pim init`, `pim app import` and document instantiation
store, and the app hash is the BLAKE2b-256 of those exact bytes (ADR 0012). The SHA-256 of
the EDN source is recorded as the optional `edn_source_sha256` prop. Explicit TOML input
still works (`pim app import X.toml`, `pim init --app X.toml`, `--app-file X.toml`). The
pre-EDN TOML files are kept, byte-exact, under `apps/compat/` as compatibility and
regression fixtures; they are not loaded as defaults.

Because the stored document changed from the hand-written TOML to the compiled TOML, every
shipped hash changed:

| App | Old (raw TOML, `apps/compat/`) | New (canonical compiled TOML) |
| :-- | :-- | :-- |
| `issue` | `6756aa8d567d2049980ecea6f36a0fbf49f063c389c4d65b9be31804c86664c5` | `bc4ad21526ca8df47c28bde93bf5d0d48f04f1d654d5e2d0d69c344d40dab505` |
| `guidance` | `5a9e4a8cca06ef59757657bbf8a3db49059788c283630a7ce0d36b9549764187` | `dadb6903c34dd1f903c1d43491ddedf07763b8526d716e763278a0905d784ae7` |
| `provenance` | `0ea5031f1a97a6b201417315bf880bb6fc8d52b513515c84808b4377734ebfa5` | `b8117069592ed0c3b7abe334b2893617627103ee6b8fee34e027a17ee979f334` |
| `process` | `35123b87035d45af01673932076fd5b27167cb17ed5dc81642ce8f6279ea9120` | `c306a45c2608c781ea54acd690cda8eb15959c9a47af6d18963b09f31d56095e` |

`_config` is never imported into a store, so it has no stored hash; only its AppSpec is used.

- Existing stores and instance files carry their own stored AppSpec bytes and hashes, which
  stay authoritative when reopened. They are never rewritten or rebound.
- A definition pinned to an old hash (`{:app issue :app_hash "6756aa8d…"}`) is refused with
  `app_hash_mismatch` against the defaults. Pass the old document with
  `--app-file apps/compat/issue.toml` (or the original TOML file).
- `pim init --app issue` on a namespace bound to the old document is refused with `conflict`.
  A refused `init` imports no spec and writes no journal entries; it changes no binding and
  not `.pim/pim.toml`. Opening the store can still create an empty store (now the implicit
  LadybugDB store; `.pim/pim.db` before SQLite was retired).
  `--force` rebinds explicitly.

To regenerate or check a bundled file:

```sh
pim doc app-export apps/compat/X.toml --out apps/X.app.edn   # canonical EDN from a TOML spec
pim doc app-compile apps/X.app.edn                            # canonical TOML, `# app_hash` on stderr
```

`app-export --out` currently leaves an empty `apps/X.app.edn.lock` next to the output; delete
it. The test `bundled_edn_defaults_equal_the_previous_toml` in
`crates/pim-document/tests/appdef.rs` checks every bundled file. It checks that the file
compiles to the same typed AppSpec as its `apps/compat/` TOML, and that the file is exactly
that spec's canonical export. It also checks that the compiled TOML is a fixpoint and that the
hash is the hash of the compiled TOML. [apps/README.md](../../apps/README.md) has the
details.

## Aliases and identity

An **alias** is the source name of a declaration. It must match
`^[A-Za-z][A-Za-z0-9_.-]{0,63}$`, so `/`, `:` and `#` are excluded (`invalid_alias`
otherwise). Nodes and edges share one alias space per scope, and a re-declared alias is
`duplicate_alias`; its `related` entry points at the first declaration. An inner scope may not
shadow an outer alias. References may point forward. A bare name resolves in the current
scope, then each enclosing scope, then the namespace. `SCOPE/ALIAS` resolves only inside that
scope. No match is `unresolved_reference`. In version 1 a reference must name a node: an edge
endpoint, a label target or a ref target that names an edge is `bad_argument`.

**Aliases are not ids.** A node's qualified alias is stored in the journal as the label
`pim-alias:<qualified-alias>`, and an edge's alias as the edge prop `"pim-alias"`. Both are
written in the instantiate batch, so they survive freezing without any new storage. The alias →
id map is always derived from those carriers. It is never stored separately and never written
into an instance file. Two live entities with the same alias give `ambiguous_alias` when the
alias is used or exported. The carriers can still be forged or removed by generic writes; that
is detected, but not prevented (decision B-8 is open). The reserved keys `app`, `app_hash` and
`pim-alias`, and the label prefix `pim-alias:`, cannot be written in a document
(`reserved_property`).

### Four hashes, never conflated

| Hash | Over | Algorithm | Where you see it |
| :-- | :-- | :-- | :-- |
| **source hash** | the exact file bytes | SHA-256 | `source_sha256`; `edit --expected-sha256` |
| **semantic hash** | the canonical semantic form of a definition (below) | SHA-256 of canonical JSON | `semantic_sha256` from `validate` and in the instance header |
| **app hash** | the exact AppSpec TOML bytes (ADR 0012) | BLAKE2b-256 | `app_hash` stamps; `:app_hash` pins; `app-compile` |
| **node, edge and ref ids** | the canonical birth event, excluding `at` | SHA-256 (ADR 0002) | every id in output and instance files |

The **semantic form** is
`{"format","version","role","namespace","app":{"name"[,"hash" if pinned]},"nodes","edges","refs"}`.
Nodes, edges and refs are sorted canonically. Labels exclude the alias carrier, and props exclude
the `app`/`app_hash` stamps and the initial `status` that PIM injects. Comments, layout,
declaration order, the header `:id` and `:doc`, and the choice of generic versus convenience
forms do **not** affect it. A reformatted document, or the same plan written with `node`/`edge`
instead of `issue`/`depends-on`, has the same semantic hash and a different source hash.

For an EDN app-definition, the **app hash** is the BLAKE2b-256 of the *generated canonical
TOML*. This is also the hash of the shipped apps, which are compiled from
[bundled EDN](#bundled-apps). An app that is semantically equal to the pre-EDN
`apps/compat/issue.toml` therefore has a different hash from that file (`bc4ad215…` versus
`6756aa8d…`). The EDN source's SHA-256
is kept as the optional `edn_source_sha256` prop on the stored app; the first recorded source
wins.

### Ids and replicas

Instantiation lowers declarations in a canonical order. Creates come first, sorted by
qualified alias, then labels, edges and refs. Ids are predicted and applied in one atomic batch.
Ids depend on the replica id stamped on each event. By default every writer session (an
instantiate, or one operation on an instance) uses a fresh replica `pim-doc-<uuid-v4>`, so two
independent instantiations of one definition get different ids. With the same injected replica
(`--replica`), identical input gives identical ids. Parallel edges always stay distinct, because
each edge declaration has its own alias.

## Canonical formatting

PIM never reformats a file implicitly. A no-op read/write keeps every byte, and a localized
`pim doc edit` changes only the bytes of the edited values, keeping comments and layout. Only the
explicit `pim doc format DEFINITION [--out FILE]` (contract C8.6; library
`pim_document::format_definition`) rewrites a definition into canonical layout, and **only
`format` discards comments and layout**:

- the header keys in the order `:format :version :role :id :doc`, then
  `(namespace NS {:app N})`, with `:app_hash H` only if the source pinned one;
- declarations in canonical lowering order within each scope: nodes, then labels, then edges,
  then refs, each sorted as for the semantic form;
- one declaration per line, indented two spaces per nesting level;
- values printed by the canonical rules above (keys sorted, simple keys as keywords, others as
  strings). Keyword *values* come back as strings (`:agent` becomes `"agent"`), because both
  map to the same JSON string;
- always the generic forms `node`, `edge`, `label` and `ref`. The one exception is the bound
  app's scope form (`process`), which is kept so elements stay scoped. Inside a scope,
  references to that scope's members use local aliases; all other references are qualified;
- exactly one trailing newline.

Before returning, `format` compiles its own output again. The semantic hash, `:id` and `:doc`
must equal the input's, otherwise it refuses with `nonrepresentable_value` and outputs nothing.
It accepts only `:definition` documents, honours `--app-file`, refuses `--frozen`, and creates no
instance, store, journal or lock. The source file is never modified. With `--out`, the file is
written atomically (a temporary file, then a hard link) and must not exist yet:
`destination_not_empty` (exit 4) for an existing path, `not_found` (exit 3) for a missing parent
directory. The formatted output has the same semantic hash and a different source hash.

## Diagnostics

Every refusal carries one or more diagnostics:

```text
Diagnostic { code, rule?, severity: error|warning, file?, span?: {byte_start, byte_end, line,
             column, end_line, end_column}, alias?, form?, message, related: [{span, message}] }
```

Lines and columns are 1-based, and columns count Unicode scalar values. The CLI prints the first
diagnostic as `file:line:col: code: message`. `--json` (and the bindings) carry the full list in
`error.details.diagnostics`, with `error.details.document_code` and, where relevant,
`error.details.rule`.

**Determinism.** The reader stops at the first syntax error, and envelope errors stop at the
first one. Vocabulary and resolution diagnostics are all collected, then sorted by
(`byte_start`, `code`, `alias`). A core error during instantiation reports the first failing
declaration in canonical order, with that declaration's span. The same input always gives the
same output.

**Anchors.**

| Diagnostic | Anchored at |
| :-- | :-- |
| `unknown_form` | the head symbol |
| `bad_arity` | the opening paren |
| `duplicate_alias` | the second alias (`related` points at the first) |
| `unresolved_reference` | the reference symbol |
| header errors | the offending key or value, or the header map when a key is missing |
| `unsupported_construct` | the construct's first token |
| `duplicate_map_key`, `duplicate_property_key` | the second key |
| `unbalanced_delimiter` | the innermost unclosed opener |
| passed-through core errors | the failing declaration's opening paren, with the core `rule` |

### Code set and surface mapping

The document code is mapped to one of PIM's existing envelope codes. The CLI, Node and Python use
this same mapping, and the exit code follows the envelope code: 0 ok; 2 `invalid_args` or
`appspec_violation`; 3 `not_found`; 4 `conflict`; 5 `db_busy`; 1 everything else, including
`unsupported`.

| Group | Document codes | Envelope code |
| :-- | :-- | :-- |
| Syntax | `invalid_encoding`, `size_limit_exceeded`, `depth_limit_exceeded`, `invalid_token`, `invalid_escape`, `invalid_number`, `integer_out_of_range`, `float_out_of_range`, `unbalanced_delimiter`, `odd_map_entries`, `duplicate_map_key`, `duplicate_set_element` | `invalid_args` |
| Profile | `symbol_in_value`, `duplicate_property_key`, `reserved_property` | `invalid_args` |
| Profile | `unsupported_construct` | `unsupported` |
| Envelope | `not_pim_document`, `extra_top_level_form`, `missing_header_key`, `unknown_header_key`, `unknown_format`, `unsupported_version`, `unknown_role`, `role_mismatch` | `invalid_args`, except `unsupported_version`: `unsupported` |
| Envelope | `unsupported_extension` | `unsupported` |
| Vocabulary and resolution | `unknown_form`, `form_not_allowed_here`, `bad_arity`, `bad_argument`, `invalid_alias`, `duplicate_alias`, `duplicate_declaration`, `unresolved_reference`, `ambiguous_alias`, `invalid_process` (with a `rule`) | `invalid_args` |
| Vocabulary and resolution | `unsupported_bpmn_construct`, `multi_namespace_unsupported` | `unsupported` |
| App | `app_required`, `app_ambiguous`, `app_hash_mismatch`, `invalid_app_hash`, `vocabulary_mismatch`, `form_name_collision`, `reserved_label_set` | `invalid_args` |
| App | `app_unresolved` | `not_found` |
| App | `app_locator_unsupported` | `unsupported` |
| Core passthrough | `appspec_violation` (with the AppSpec `rule`, for example `missing_required_prop`, `run_state_protected`) | `appspec_violation` |
| Core passthrough | `conflict` (for example a blocking cycle or a refused claim) | `conflict` |
| Runtime | `revision_conflict`, `stale_document`, `destination_not_empty`, `process_definition_changed` | `conflict` |
| Runtime | `lineage_mismatch` | `invalid_args` |
| Runtime | `lock_unavailable` | `db_busy` |
| Runtime | `structural_removal_unsupported`, `edge_payload_update_unsupported` | `unsupported` |
| Restore integrity, in check order | `partial_document`, `unknown_event_field`, `namespace_mismatch`, `invalid_event_order`, `digest_mismatch`, `identity_mismatch`, `incomplete_closure` | `invalid_args` |
| Restore destination | `restore_conflict`, `destination_not_empty` | `conflict` |
| Export only | `nonrepresentable_value` | `unsupported` |

`already_restored` is an outcome, not an error: the restore succeeds and writes nothing.

**`invalid_process` rules**: `missing_executor`, `invalid_outcomes`, `undeclared_default`,
`start_event_count`, `end_event_count`, `flow_into_start`, `flow_out_of_end`, `missing_outcome`,
`undeclared_outcome`, `duplicate_outcome`, `unexpected_outcome`, `process_cycle_unsupported`,
`unreachable_element`, `cannot_reach_end`, `ambiguous_join`, `invalid_rework`,
`element_outside_process`, `cross_process_flow` and `run_state_in_definition`. A second outflow
from a start event or task is refused as `unsupported_bpmn_construct` with rule
`implicit_parallel_split`.

Process-run operations add two error shapes: `conflict` with document code
`process_definition_changed`, and `invalid_args` with a message prefixed `malformed_run:` for a
run whose graph shape is damaged. They are described in
[process-profile.md](process-profile.md#pinning-and-guards).

## Limits

| Limit | Value | Code |
| :-- | :-- | :-- |
| Input size | 16 MiB | `size_limit_exceeded` |
| Collection nesting | 128 levels. Only open collections count | `depth_limit_exceeded` |
| Chained `#_` and tag prefixes | 128 | `depth_limit_exceeded` |
| Alias length | 64 characters | `invalid_alias` |
| Integers | i64 | `integer_out_of_range` |
| Floats | finite f64 | `float_out_of_range` |
| Namespaces per definition | 1 | `multi_namespace_unsupported` |

The reader is iterative and never recurses on input, so deep or truncated input is refused
without a panic or stack overflow. Memory use is not bounded separately: see
[limits.md](limits.md) for this and every other residual limit.
