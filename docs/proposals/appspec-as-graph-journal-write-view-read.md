---
type: Proposal
status: draft
author: james-dixson
created: 2026-10-31
related: ["#9", "#29", "#30", "#38", "#5", "#15", "#16", "#49"]
---
# AppSpec as a graph: journal for writes, views for reads

Proposal, not a decision. Keeps `_config`, `app`/`app_hash` stamps, content-hashed spec nodes and the existing `CommandSpec` templates; changes two things: the app document is split into **admission / views / commands / surface**, and it is imported as a **subgraph** in `_config` rather than stored as one TOML blob prop.

## Principle

- A document is a serialization of a subgraph in `_config`. `pim app import` compiles it into `Create`/`EdgeAdd`/`label_add` ops. `app_hash` = hash of the canonical subgraph (keep the byte hash as a second prop for evidence).
- The node kinds used by that subgraph are declared by a meta-app `_schema`, written in the same format and importable by the same path. `_schema` is the fixed point: it declares the kind `kind` and is itself a node of kind `app`.
- **Writes** only go through `commands` → ops, validated by `admission` at the current head. **Reads** only go through `views`, which are rules folded from the journal. A CLI emulator is a `surface`: argument parsing and output shaping, owning no state.
- Admission reads the view at head, so validation and append are serialized per store. A merged journal may contain states admission would refuse (cycles, ambiguous bindings); views report them, never refuse (#15/#16 direction).

## AppSpec sections mapped to sides

| Section | Side | Becomes |
| :-- | :-- | :-- |
| `kinds`, `label_sets`, `edge_types.from/to/required_props`, `transitions`, `invariants` | admission (write) | checks on a proposed op before append; refuse or append, never repair |
| `edge_types.blocking` + readiness role, `readiness.*`, cycle reporting | views (read) | Datalog-style rules over base relations `node/prop/label/edge/ref/op_at/actor_of` |
| `commands` | compiler | verb + args → read view → validate → emit ops |
| `surface` | adapter | id scheme, JSON shaping, unsupported verbs, conformance suite |

## Beads emulator app (`beads.yaml`)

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

## Meta-app (`_schema.yaml`)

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

`compile_document` is the only engine primitive beyond ordinary ops: it creates one content-keyed node per declared item and the `declares`/`from_kind`/… edges. Rules and queries are stored as text props; the view engine parses them when building a projection.

## Benefits

- Self-description: `pim app show` is a graph query; "which commands emit `edge_add blocks`" and the #5 stale-stamp lint are view rules.
- No-migration versioning: a new app version is a new subgraph; `bind` switches; old nodes keep their stamp and are reported by `stale_stamp`.
- Engine-swappable views: rules are small Datalog; the in-memory fold, Cozo, an RDF/SPARQL projection or LadybugDB (#49) can evaluate them. Primitives beyond joins/negation (`scc`, `latest`, `max`) are listed explicitly in `_schema`.
- The emulator owns nothing; the #29 conformance suite diffs it against real `bd`.

## Costs / open questions

1. Rule language and evaluator (stratified negation, recursion) are new scope.
2. `compile_document` and canonical subgraph hashing need a spec; byte hash retained as evidence.
3. Invariants read the view at head: admission and append serialized per store.
4. Views must tolerate post-merge violations and report them.
5. TOML vs YAML: treat as interchangeable serializations of the same subgraph.

## Suggested path

Fold into the AppSpec ADR work (#9/#38): adopt the four-section split and the `_schema` fixed point as the contract; start the rule evaluator as the existing hand-coded readiness fold with rules checked against it by the H0 corpus; implement the beads emulator (#30) as the first `surface`.
