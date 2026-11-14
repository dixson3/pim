---
title: "AppSpec v2: YAML apps, core operations, and a beads clone"
author: James Dixson
---

# AppSpec v2: YAML apps, core operations, and a beads clone

An app describes the records a user works with, the changes allowed to those records, the questions the system can answer, and the commands exposed to users. In the proposed AppSpec v2 design, YAML expresses that definition. PIM imports the definition as a graph, records changes in its journal, and derives readable views from that journal.

**Status: proposed, not an implemented YAML contract.** This guide explains [issue #50](https://github.com/dixson3/pim/issues/50) and its [AppSpec-as-graph proposal](../../proposals/appspec-as-graph-journal-write-view-read.md). The proposal awaits the ADR process. Its rule language, canonical graph hashing, and several helpers remain design work. The examples below are explanatory source material, not files that the current CLI can load. Reviewed against the repository on 2026-11-07.

The current [Rust AppSpec](../../../crates/pim-core/src/appspec.rs) loads TOML with top-level `app`, `kinds`, `label_sets`, `edge_types`, `transitions`, `readiness`, and `commands`. The proposed YAML reorganizes this into `app` identity plus four sections: `admission`, `views`, `commands`, and `surface`. YAML and TOML are intended to be interchangeable serializations of the same definition graph.

## 1. The generic app schema

![An AppSpec document contains app identity and four peer sections: admission, views, commands, and surface.](diagrams/sections.svg "Figure 1. Ownership of the proposed app definition.")

The following is a structural outline. Empty collections show where definitions go; they do not establish defaults or optionality. Issue #50 does not yet define a machine-enforceable JSON Schema, complete types, or all required fields.

```yaml
app:
  name: example
  version: 1
  schema: _schema@1
admission:
  kinds: []
  label_sets: []
  edge_types: []
  transitions: []
  invariants: []
views:
  rules: []
  queries: {}
commands: []
surface:
  binary: example
  ids: { scheme: short-hash, prefix: example, resolve: short_id }
  json: {}
  unsupported: []
  conformance: tests/example-conformance/
```

| Section | Shape in the proposal | Responsibility |
| :-- | :-- | :-- |
| `app` | Mapping: `name`, `version`, `schema` | Identify the app and the meta-app describing its definition. |
| `admission` | Mapping of declaration lists | Check proposed writes against kinds, labels, edges, transitions, and invariants. |
| `views` | Rule list and named query mapping | Derive facts and query results from journal state. |
| `commands` | List of named command mappings | Bind arguments, read views, and emit changes or select a query. |
| `surface` | Adapter mapping | Define command-line identity, user-facing IDs, output shape, and compatibility limits. |

### Admission: what may be written

`kinds` declare record categories. A kind can name required properties, permitted statuses, and its initial status. `label_sets` constrain labels such as type or priority, including exclusivity and applicable kinds. `edge_types` constrain directed relationships by source kind, destination kind, and any required edge properties. `transitions` declare permitted status changes. `invariants` name refusal conditions, optionally scoped to commands with `on`.

| Declaration | Fields illustrated by the proposal | Meaning |
| :-- | :-- | :-- |
| Kind | `name`, `required_props`, `statuses`, `initial_status` | Record shape and lifecycle vocabulary. |
| Label set | `name`, `values`, `exclusive`, `applies_to` | Allowed labels and where they apply. |
| Edge type | `name`, `from`, `to`, `required_props` | Relationship shape; required properties are discussed in the section mapping. |
| Transition | `kind`, `from`, `to` | Allowed destination statuses for a given source status. |
| Invariant | `id`, `on`, `refuse`, `message` | Refusal predicate and user-facing explanation. |

The proposed beads YAML also carries `blocking` and `readiness` on edge declarations. Those fields describe read-side behavior, even though the declarations sit under `admission`. The explicit view rules express that behavior. Resolving redundancy and precedence between metadata and rules remains part of the contract work.

Admission checks a proposed operation against the view at the current head. Validation and append must be serialized per store so another writer cannot change the checked state between those steps. A refusal appends nothing; admission does not silently repair invalid input.

### Views: what can be read

The engine exposes base relations for nodes, properties, labels, edges, external references, operation times, and actors:

```text
node(id, kind, status)       prop(id, key, value)
label(id, set, value)        edge(eid, type, from, to)
ref(id, kind, target)        op_at(id, at)
actor_of(id, by)
```

`views.rules` contains Datalog-style strings. Read `head :- body` as “the head is true when the body is true.” Uppercase identifiers such as `N` and `D` are variables; `_` ignores a value; `not` expresses negation. These are proposed conventions, not a finalized parser grammar.

```yaml
views:
  rules:
    - "done(N) :- node(N, _, S), S in [closed]"
    - "ready(N) :- actionable(N), not blocked(N)"
  queries:
    ready:
      select: [N]
      where: ["ready(N)"]
      order: ["label(N, priority, _) asc"]
```

This excerpt assumes other rules define `actionable` and `blocked`. Named queries supply `select`, `where`, and optionally `order`. The full proposal also uses recursion, `scc`, `latest`, and `max`; evaluator semantics for these are explicitly unresolved.

Merged history may contain cycles or ambiguous bindings that local admission would reject. Views must still build and report those violations. They must not make merged history unreadable by rejecting it.

### Commands: arguments to changes or answers

A command has a `name`, optional `args`, optional named `invariants`, and either an `emit` sequence or a `query` name. Argument declarations illustrate `positional`, `flag`, `required`, `choices`, `default`, `node`, and `repeat`. The proposal does not yet define their full typing and validation rules.

```yaml
commands:
  - name: close
    args:
      - { name: id, positional: true, node: true }
      - { name: reason, flag: true }
      - { name: force, flag: true }
    invariants: [close-blocked-needs-force]
    emit:
      - close: { target: $id, reason: $reason }
  - { name: ready, query: ready }
```

`$id` and `$reason` denote argument substitution in the sketch. A `when` field on an emitted action conditionally includes that action. `@alloc_short_id` denotes a proposed allocation helper. Neither placeholder syntax nor absent-argument behavior should be treated as a stable executable contract yet.

### Surface: user-facing compatibility

`surface.binary` selects the command-line identity. `ids` describes display and resolution of external IDs. `json` maps internal data into consumer-facing output fields. `unsupported` names verbs the adapter will reject; `conformance` identifies the proposed comparison suite.

The surface owns no authoritative state. It parses arguments and shapes results. Lifecycle checks, ID allocation facts, and dependency semantics must remain journal-backed and reproducible from views. A derived index may accelerate reads, but it must be rebuildable.

## 2. The core execution model

![Arguments pass from the surface to a command and admission; accepted operations enter the journal, which supplies views and shaped responses.](diagrams/flow.svg "Figure 2. A successful write and its derived read result.")

A write follows this sequence:

1. The surface parses a verb and arguments and resolves user-facing references.
2. The command reads the current view and expands its operation templates.
3. Admission checks the proposed changes, including command-specific invariants.
4. Accepted operations append to the journal under the same store serialization boundary as validation.
5. Views fold journal data into readable facts; the surface formats the result.

A read-only command such as `ready` selects its named view query and returns a shaped result without appending operations. The diagram shows the successful write path; refusal ends before append. Exact atomicity of a multi-operation command is still a contract to specify.

### Actual journal operations versus command helpers

The current [core `Op` enum](../../../crates/pim-core/src/model.rs) defines the following journal vocabulary. Operation names below use their snake-case wire spelling. Target identity and provenance belong to the surrounding operation envelope; a template's `target` is not necessarily a field inside the core operation itself.

| Actual core operation | Effect |
| :-- | :-- |
| `create` | Create a node with a kind and initial properties. |
| `set` | Set one property, using the field's merge policy. |
| `close`, `reopen` | Set closed/open lifecycle state. |
| `tombstone` | Mark a node deleted; further operations are rejected. |
| `edge_add`, `edge_remove` | Add or remove an outgoing typed edge. |
| `label_add`, `label_remove` | Add or remove a label. |
| `ref_add`, `ref_remove` | Attach or detach an external reference. |
| `comment` | Append a comment. |
| `gate_resolve` | Record gate resolution and its actor. |

The YAML examples are command templates, not serialized journal entries. In particular, the proposed `set: {props: {...}}` shorthand must expand into one or more core `Set {field, value}` operations. Likewise, a template list of labels must expand into individual label operations. The compiler must supply targets, identifiers, timestamps, and provenance as required by the actual envelope.

| Helper in the proposal | Intended role | Status relative to core `Op` |
| :-- | :-- | :-- |
| `compile_document` | Turn an app definition into content-keyed configuration nodes and edges. | Proposed compiler primitive; not an `Op` variant. |
| `formula_pour` | Instantiate a formula's graph as journal changes. | Higher-level expansion; not an `Op` variant. |
| `close_open_bindings` | Close existing active bindings before a replacement is created. | Proposed compound helper; not an `Op` variant. |
| `@alloc_short_id` | Allocate and record a beads-compatible external ID. | Proposed allocator; collision and dotted-ID semantics remain open. |

The proposal calls `compile_document` the additional engine primitive. That statement does not define the expansion semantics of the other helpers; they still need a concrete contract. None licenses a write path that bypasses the journal.

## 3. The app definition is itself a graph

![A namespace binding points to an app that conforms to the schema meta-app. The app declares commands, which emit templates or answer queries.](diagrams/config-graph.svg "Figure 3. Representative relationships in the proposed configuration graph.")

The proposal imports app definitions into the `_config` namespace as content-keyed subgraphs. Each declared kind, rule, command, and other item becomes a node. Typed edges preserve the relationships between those declarations. The diagram is a representative subset; an individual command emits changes or answers a query, rather than necessarily doing both.

| Meta-app node kinds | Purpose |
| :-- | :-- |
| `app`, `kind`, `label_set`, `edge_type` | Describe app identity and domain vocabulary. |
| `transition`, `invariant` | Describe permitted changes and refusal rules. |
| `rule`, `query` | Describe derived facts and read interfaces. |
| `command`, `arg`, `template`, `surface` | Describe commands and their user-facing adapter. |
| `binding`, `namespace`, `settings` | Describe configuration and namespace selection. |

The proposed relationships include `declares`, `from_kind`, `to_kind`, `applies_to`, `has_arg`, `emits`, `answers`, `uses`, `conforms_to`, and `binds`. `_schema@1` is the meta-app declaring this vocabulary. It describes itself using the same model; the bootstrap and validation details still need specification.

`app_hash` is intended to identify a canonical subgraph, with a separate byte hash retained as evidence of the imported document. The canonicalization algorithm is not specified yet. An app version produces a new subgraph; a binding chooses the active app for a namespace. Existing records retain their app stamp, so a `stale_stamp` view can identify records associated with a different definition from the current binding.

This guide does not change the accepted architecture or the existing overview's implementation status. The main overview remains unchanged because this document explains an unaccepted proposal, not an implementation milestone.

## 4. Worked example: the beads clone

The proposal's first surface is a `bd`-compatible adapter. [Issue #29](https://github.com/dixson3/pim/issues/29) owns consumer behavior and the conformance suite; [issue #30](https://github.com/dixson3/pim/issues/30) owns the emulator implementation. The example here describes the proposed implementation, not a completed drop-in replacement.

### Records and labels

The sample defines four kinds: `issue`, `epic`, `molecule`, and `gate`. Issues require a title and use `open`, `in_progress`, `blocked`, `deferred`, or `closed`. Molecules additionally require `formula`; gates require `await_type`. The sample specifies `initial_status: open` for issues; it does not explicitly give initial statuses for every other kind.

```yaml
app: { name: beads, version: 1, schema: _schema@1 }
admission:
  kinds:
    - name: issue
      required_props: [title]
      statuses: [open, in_progress, blocked, deferred, closed]
      initial_status: open
    - { name: epic, required_props: [title], statuses: [open, closed] }
    - { name: molecule, required_props: [title, formula], statuses: [open, closed] }
    - { name: gate, required_props: [title, await_type], statuses: [open, closed] }
  label_sets:
    - { name: type, values: [task, bug, feature, chore], exclusive: true, applies_to: [issue] }
    - { name: priority, values: [p0, p1, p2, p3, p4], exclusive: true }
```

This is an excerpt. The complete proposed document appears in the appendix. Exclusivity expresses the label constraint; exact cardinality and label replacement behavior need to be specified before enforcing compatibility with real `bd`.

### Directed dependencies and readiness

![Issue A depends on B through a blocks edge. B is a child of release epic P. Closing B can make A ready if no other blocker remains.](diagrams/beads.svg "Figure 4. Edge direction matters: dependent to dependency, child to parent.")

In the proposed rule, `edge(_, blocks, N, D)` means **N depends on D**. The edge name can be misleading in ordinary English: `A → B` says that B blocks A. `parent-child` points from child to parent.

| Edge | Source → destination | Read-side behavior in the sample |
| :-- | :-- | :-- |
| `blocks` | Dependent → dependency | Dependent is blocked while dependency is neither done nor a satisfied gate. |
| `parent-child` | Child → parent | Child inherits the parent's derived blocked state. |
| `waits-for` | Waiting node → parent container | Waiting node is blocked while a child of that container is not done. |
| `discovered-from` | New issue → source issue or epic | Provenance relationship; no blocking rule in this sample. |

```yaml
views:
  rules:
    - "done(N) :- node(N, _, S), S in [closed]"
    - "actionable(N) :- node(N, K, S), S in [open], not K in [gate, molecule]"
    - "blocked(N) :- edge(_, blocks, N, D), not done(D), not gate_satisfied(D)"
    - "blocked(N) :- edge(_, parent-child, N, P), blocked(P)"
    - "blocked(N) :- edge(_, waits-for, N, P), edge(_, parent-child, C, P), not done(C)"
    - "ready(N) :- actionable(N), not blocked(N)"
```

Readiness is derived, not a stored status. The sample's `actionable` rule excludes gates and molecules and includes only status `open`; an issue in `in_progress` is therefore not in this particular ready set. An open epic is not excluded by that rule. The stored status `blocked` and the derived predicate `blocked(N)` are distinct: the shown predicate is derived from relationships, not directly from that status.

For the diagram, assume A and B are open issues, P has no blocking dependencies, and B has no other blockers. B is ready; A is blocked by B. Closing B removes that reason for blocking A. A becomes ready only if every other readiness condition holds.

### Commands and output

| Proposed `bd` verb | Definition behavior |
| :-- | :-- |
| `create` | Create an issue, allocate its short ID, add type/priority labels, and optionally attach a parent. |
| `update` | Set provided fields and optionally attach a GitHub reference. |
| `close` | Check the blocked-close invariant, then emit `close`. |
| `dep add` | Check the cycle invariant, then add the selected edge type. |
| `mol pour` | Expand a formula with supplied variables. |
| `gate resolve` | Record the gate's resolver. |
| `ready`, `show`, `list` | Run named queries and shape output. |

A proposed create template illustrates how one user action expands into several changes:

```yaml
emit:
  - create:
      kind: issue
      props:
        title: $title
        description: $description
        bd_id: "@alloc_short_id"
  - label_add: ["type:$type", "priority:$priority"]
  - edge_add: { when: $parent, type: parent-child, to: $parent }
```

The omitted target on later actions implies the newly created issue in the sketch. The compiler must define that targeting rule explicitly. Labels, parent linkage, and external IDs are recorded facts, so they survive view rebuilding.

```yaml
surface:
  binary: bd
  ids: { scheme: short-hash, prefix: pim, resolve: short_id }
  json:
    issue:
      id: bd_id
      title: title
      status: status
      issue_type: "label(type)"
      priority: "label(priority)"
      external_ref: "ref(github)"
      updated_at: updated_at
  unsupported: [dolt, migrate, vc]
  conformance: tests/beads-conformance/
```

This mapping gives consumers the intended field names. It does not yet guarantee byte-for-byte or type-compatible output: for example, `p2` labels may need conversion to the priority representation expected by real `bd`. Error shape, exit codes, ordering, argument defaults, and unsupported verbs also belong in the conformance suite.

## 5. What remains to specify

The source is an architectural sketch. These gaps matter when turning its YAML into an executable schema:

- **Grammar and types:** define required fields, unknown-key rejection, argument types, substitution, optional values, helper expansion, and command atomicity.
- **Rule semantics:** define recursion, stratified negation, aggregation, optional query parameters, ordering, and the exact relation exposed by each journal operation.
- **Missing predicates and commands:** the sample references `gate_satisfied` without defining it and declares a claim invariant without a `claim` command. `assignee`, `arg`, and actor/target bindings require a contract.
- **Cycle coverage:** `scc(blocks, M), size(M) > 1` omits single-node self-loops and does not establish a policy for cycles involving other blocking edge types.
- **Lifecycle completeness:** only issue transitions are listed. Other kinds' transitions and defaults need a decision. The proposal's molecule `closable` query checks children; it is not a complete admission policy.
- **Binding and hashing:** define canonical graph identity, concurrent active binding resolution, `_schema` bootstrap, and the relationship between `active`, node status, and `latest`.
- **Beads compatibility:** define collision-safe short/dotted IDs, numeric priority conversion, claim behavior, formula/gate semantics, and comparisons against real `bd`.

These are limitations of the proposal, not additional accepted requirements introduced by this guide.

## 6. Sources and editable diagrams

- [Issue #50: AppSpec v2 proposal](https://github.com/dixson3/pim/issues/50).
- [Full source proposal](../../proposals/appspec-as-graph-journal-write-view-read.md), including the beads and meta-app YAML sketches.
- [Issue #29: consumer contract and conformance](https://github.com/dixson3/pim/issues/29) and [issue #30: beads emulator](https://github.com/dixson3/pim/issues/30).
- Current [AppSpec model and loader](../../../crates/pim-core/src/appspec.rs) and [core operation model](../../../crates/pim-core/src/model.rs).
- Editable Pikchr: [sections](diagrams/sections.pikchr), [execution flow](diagrams/flow.pikchr), [configuration graph](diagrams/config-graph.pikchr), and [beads dependencies](diagrams/beads.pikchr).

The HTML version embeds styles and diagrams for offline reading. Relative source links are useful inside the repository; they require the corresponding repository files when following them.

## Appendix A. Complete proposed beads YAML

The following is reproduced from the source proposal without semantic changes. It is a design example, not a validated runnable configuration. See the limitations above before implementing it.

```yaml
app:
  name: beads
  version: 1
  schema: _schema@1

admission:
  kinds:
    - { name: issue,    required_props: [title], statuses: [open, in_progress, blocked, deferred, closed], initial_status: open }
    - { name: epic,     required_props: [title], statuses: [open, closed] }
    - { name: molecule, required_props: [title, formula], statuses: [open, closed] }
    - { name: gate,     required_props: [title, await_type], statuses: [open, closed] }
  label_sets:
    - { name: type,     values: [task, bug, feature, chore], exclusive: true, applies_to: [issue] }
    - { name: priority, values: [p0, p1, p2, p3, p4],       exclusive: true }
  edge_types:
    - { name: blocks,          from: [issue, epic, molecule, gate], to: [issue, epic, molecule, gate], blocking: true, readiness: dependency }
    - { name: parent-child,    from: [issue, epic, gate],          to: [epic, molecule],               blocking: true, readiness: parent }
    - { name: waits-for,       from: [issue, gate],                to: [epic, molecule],               blocking: true, readiness: children }
    - { name: discovered-from, from: [issue],                      to: [issue, epic] }
  transitions:
    - { kind: issue, from: open,        to: [in_progress, blocked, deferred, closed] }
    - { kind: issue, from: in_progress, to: [open, blocked, closed] }
    - { kind: issue, from: blocked,     to: [open, in_progress, closed] }
    - { kind: issue, from: deferred,    to: [open, closed] }
    - { kind: issue, from: closed,      to: [open] }
  invariants:
    - { id: no-blocking-cycle,        refuse: "cycle(_)",                                  message: "dependency cycle" }
    - { id: close-blocked-needs-force, on: [close], refuse: "blocked(target) and not arg(force)", message: "cannot close blocked issue (use --force)" }
    - { id: single-open-claim,        on: [claim], refuse: "assignee(target, other) and other != actor", message: "already claimed" }

views:
  # Engine base relations: node(id, kind, status), prop(id, key, value), label(id, set, value),
  # edge(eid, type, from, to), ref(id, kind, target), op_at(id, at), actor_of(id, by)
  rules:
    - "done(N)        :- node(N, _, S), S in [closed]"
    - "actionable(N)  :- node(N, K, S), S in [open], not K in [gate, molecule]"
    - "blocked(N)     :- edge(_, blocks, N, D), not done(D), not gate_satisfied(D)"
    - "blocked(N)     :- edge(_, parent-child, N, P), blocked(P)"
    - "blocked(N)     :- edge(_, waits-for, N, P), edge(_, parent-child, C, P), not done(C)"
    - "ready(N)       :- actionable(N), not blocked(N)"
    - "cycle(M)       :- scc(blocks, M), size(M) > 1"
    - "short_id(N, S) :- prop(N, bd_id, S)"
    - "updated_at(N, T) :- max(op_at(N, T))"
  queries:
    ready:    { select: [N], where: ["ready(N)"], order: ["label(N, priority, _) asc", "updated_at(N, _) asc"] }
    show:     { select: [N, kind, status, props, labels, edges, refs, "blocked(N)"], where: ["short_id(N, $id)"] }
    list:     { select: [N, kind, status, title], where: ["node(N, $kind?, $status?)", "edge(_, parent-child, N, $parent?)"] }
    cycles:   { select: [M], where: ["cycle(M)"] }
    closable: { select: [N], where: ["node(N, molecule, open)", "not (edge(_, parent-child, C, N), not done(C))"] }

commands:
  - name: create
    args:
      - { name: title, positional: true, required: true }
      - { name: type, flag: true, choices: [task, bug, feature, chore], default: task }
      - { name: priority, flag: true, default: p2 }
      - { name: parent, flag: true, node: true }
      - { name: description, flag: true }
    emit:
      - create: { kind: issue, props: { title: $title, description: $description, bd_id: "@alloc_short_id" } }
      - label_add: ["type:$type", "priority:$priority"]
      - edge_add: { when: $parent, type: parent-child, to: $parent }
  - name: update
    args: [{ name: id, positional: true, node: true }, { name: status, flag: true }, { name: description, flag: true }, { name: external-ref, flag: true }]
    emit:
      - set: { target: $id, props: { status: $status, description: $description } }
      - ref_add: { when: $external-ref, target: $id, kind: { custom: github }, value: $external-ref }
  - name: close
    args: [{ name: id, positional: true, node: true }, { name: reason, flag: true }, { name: force, flag: true }]
    invariants: [close-blocked-needs-force]
    emit: [ { close: { target: $id, reason: $reason } } ]
  - name: dep add
    args: [{ name: from, positional: true, node: true }, { name: to, positional: true, node: true }, { name: type, flag: true, default: blocks }]
    invariants: [no-blocking-cycle]
    emit: [ { edge_add: { type: $type, from: $from, to: $to } } ]
  - name: mol pour
    args: [{ name: formula, positional: true }, { name: var, flag: true, repeat: true }]
    emit: [ { formula_pour: { formula: $formula, vars: $var } } ]
  - name: gate resolve
    args: [{ name: id, positional: true, node: true }, { name: by, flag: true }]
    emit: [ { gate_resolve: { target: $id, by: $by } } ]
  - { name: ready, query: ready }
  - { name: show,  query: show, args: [{ name: id, positional: true }] }
  - { name: list,  query: list, args: [{ name: parent, flag: true }, { name: status, flag: true }, { name: all, flag: true }] }

surface:
  binary: bd
  ids: { scheme: short-hash, prefix: pim, resolve: short_id }
  json:
    issue: { id: bd_id, title: title, status: status, issue_type: "label(type)", priority: "label(priority)", external_ref: "ref(github)", updated_at: updated_at }
  unsupported: [dolt, migrate, vc]
  conformance: tests/beads-conformance/
```

## Appendix B. Complete proposed meta-app YAML

This is the proposal's self-describing `_schema` example. Its omission of `surface` does not by itself establish an optional-field rule for the final schema.

```yaml
app: { name: _schema, version: 1, schema: _schema@1 }

admission:
  kinds:
    - { name: app,        required_props: [name, version, hash] }
    - { name: kind,       required_props: [name] }
    - { name: label_set,  required_props: [name, values] }
    - { name: edge_type,  required_props: [name] }
    - { name: transition, required_props: [from, to] }
    - { name: invariant,  required_props: [id, refuse] }
    - { name: rule,       required_props: [head, body] }
    - { name: query,      required_props: [name, select, where] }
    - { name: command,    required_props: [name] }
    - { name: arg,        required_props: [name] }
    - { name: template,   required_props: [op] }
    - { name: surface,    required_props: [binary] }
    - { name: binding,    required_props: [namespace, active] }
    - { name: namespace,  required_props: [name] }
    - { name: settings,   required_props: [codec] }
  edge_types:
    - { name: declares,   from: [app], to: [kind, label_set, edge_type, transition, invariant, rule, query, command, surface] }
    - { name: from_kind,  from: [edge_type, transition], to: [kind] }
    - { name: to_kind,    from: [edge_type, transition], to: [kind] }
    - { name: applies_to, from: [label_set, invariant], to: [kind, command] }
    - { name: has_arg,    from: [command], to: [arg] }
    - { name: emits,      from: [command], to: [template] }
    - { name: answers,    from: [command], to: [query] }
    - { name: uses,       from: [query, invariant], to: [rule] }
    - { name: conforms_to, from: [app], to: [app] }
    - { name: binds,      from: [binding], to: [app] }
  invariants:
    - { id: one-active-binding, refuse: "binding(ns, A), binding(ns, B), A != B, both active", message: "ambiguous binding" }

views:
  rules:
    - "active_binding(NS, APP) :- node(B, binding, open), prop(B, namespace, NS), edge(_, binds, B, APP), latest(B)"
    - "app_of(N, APP)          :- prop(N, app_hash, H), prop(APP, hash, H)"
    - "stale_stamp(N)          :- app_of(N, APP), active_binding(ns_of(N), CUR), APP != CUR"
  queries:
    bound: { select: [APP], where: ["active_binding($ns, APP)"] }

commands:
  - name: app import
    args: [{ name: file, positional: true }]
    emit: [ { compile_document: $file } ]
  - name: app bind
    args: [{ name: namespace, positional: true }, { name: app, positional: true, node: true }]
    emit:
      - { close_open_bindings: $namespace }
      - { create: { kind: binding, props: { namespace: $namespace, active: true } } }
      - { edge_add: { type: binds, to: $app } }
```
