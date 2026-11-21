---
name: pim
description: >-
  Drive the `pim` agent-memory CLI (nodes, typed edges, gates, formulas, external refs, app verbs
  like remember/claim) through its `--json` envelope. TRIGGER when: /pim; the user asks to
  record, query or prime agent memory with pim; listing ready work from a pim store; creating,
  claiming or closing pim tasks; remembering or recalling pim rules; pouring a pim formula;
  resolving a pim gate; attaching an external ref to a pim node; validating or operating PIM EDN
  documents (`pim doc`) and process runs (`pim run`). SKIP for: beads (`bd`) issue
  tracking (`beads`); editing pim's own Rust source.
user-invocable: true
skill-group: pim
depends-on-tool: [pim]
depends-on-skill: []
---

# pim

`pim` is a Rust CLI over an append-only journal of original operations, stored by default in
a LadybugDB store served by its own per-store owner process (or, explicitly, in git refs;
SQLite is retired and refused). This skill is the
harness surface: the binary on PATH, `--json` on every call, this file as the guide.

## Start here

1. `pim --json status` — confirms the binary and its `schema_version`. If the command is not
   found, stop and report: `cargo install --path crates/pim-cli` from the pim repo installs it.
2. `pim --json prime` — the contract, the global options and how they resolve, the generic
   verbs, the app verbs of the current namespace, and a read-only store summary. Read it before
   writing anything.
3. No store yet? `pim --json init --app issue` (or `guidance`, `provenance`, or a spec file)
   creates one, binds namespace `local` to the app and makes it the default.

Owners: the first command on a persistent store starts its owner from the `pim` binary itself
(never from `PATH`); it exits after 5 min idle (`PIM_OWNER_IDLE_TIMEOUT_MS` changes that for
owners this command starts). `pim --json owner status|stop --store-dir DIR` inspects or stops
one; `owner_unavailable`/`owner_mismatch` are owner errors, not data errors.

## Model: store, namespace, app

Three orthogonal global options, accepted **anywhere** on the command line:

| Option | Means | Resolves (first hit wins) |
|:--|:--|:--|
| `--store <ladybug:DIR\|ladybug-memory:\|git:PATH>` | the physical store | flag → `.pim/pim.toml` → inside a git repo `ladybug:<git-common-dir>/pim/store` (shared by all worktrees) → `ladybug:<cwd>/.pim/store`. A `sqlite:` / `.pim/pim.db` store, or a git repo whose `refs/pim/*` already hold history, is refused (`unsupported`) unchanged: pass the store explicitly |
| `--namespace <NS>` | sub-store; one app instance | flag → `.pim/pim.toml` → the store's default (`pim namespace default`) |
| `--app <NAME[@HASH]>` | assertion about the binding | the namespace's binding decides; `--app` must match it (`conflict`) |

A namespace **bound** to an app (the binding lives inside the journal, in `_config`) validates
every write against that AppSpec, stamps new nodes with `app`/`app_hash`, and adds the app's
verbs. An unbound namespace is **generic**: any kind, no validation, no app verbs. `--raw`
bypasses validation on a bound namespace and records the actor as `raw:<actor>`.

## Envelope contract

stdout is exactly one JSON object per invocation:

- success: `{"schema_version":1,"ok":true,"data":{...}}`
- error: `{"schema_version":1,"ok":false,"error":{"code":"...","message":"...","details":{}}}`

Branch on `ok`, never on stdout text. Exit codes: 0 ok, 2 `invalid_args` / `appspec_violation`,
3 `not_found`, 4 `conflict`, 5 `db_busy`/environment, 1 anything else (incl. `unsupported`). A
non-zero exit still prints an envelope when `--json` is given.

## Store and app commands

| Command | Use |
|:--|:--|
| `pim --json init [--app NAME\|FILE] [--namespace NS] [--force]` | create store + `.pim/pim.toml`, import, bind, default; a refused init imports no spec and writes no journal entry, binding or `.pim/pim.toml` change (opening may still create an empty store) |
| `pim --json app import FILE [--name N]` | store an AppSpec (TOML, or an `.edn` app-definition compiled to TOML) in the journal (content-hash dedup) |
| `pim --json app export NAME[@HASH] [-o FILE]` | byte-exact export |
| `pim --json app list\|show NAME` | imported apps and bindings |
| `pim --json app bind NS NAME[@HASH] [--force]` / `app unbind NS` | (re)bind a namespace |
| `pim --json namespace list\|create NS\|default NS` | namespaces |

## Generic verbs (any namespace)

Generic verbs act on the DAG's **shape** and work on any namespace. Anything whose meaning
depends on the bound spec is an **app verb** (see below).

| Command | Use |
|:--|:--|
| `pim --json node create --kind K [--prop k=v] [--prop-str k=v] [--label L]` | create; `--prop` values parse as JSON, else string |
| `pim --json node show\|close\|reopen <id>` / `node rm <id> --yes` | read / close / reopen / tombstone |
| `pim --json node update <id> [--set k=v] [--status S] [--add-label L] [--rm-label L]` | change a node |
| `pim --json node list [--kind K] [--status S] [--label L] [--open\|--closed] [--limit N]` | list (created order) |
| `pim --json edge add FROM TO --type T [--prop k=v] [--to-namespace NS]` | edge `from -> to`: from depends on / is held by to |
| `pim --json edge rm FROM EDGE` / `edge list ID [--incoming]` | remove / list edges |
| `pim --json label add\|rm ID LABEL` / `pim --json comment ID TEXT` | labels, comments |
| `pim --json formula pour NAME --var k=v [--dry-run]` | hydrate `.pim/formulas/NAME.formula.toml` |
| `pim --json ref add\|list\|rm ID` | external refs |

## App verbs (bound namespaces only)

Declared by the AppSpec's `[[commands]]`; `pim --help` (or `prime`) lists those of the current
namespace. An app verb is either a **template** (create / update / list) or a **builtin** the spec
enables by registry id: `readiness` (ready work, `--explain`), `gate.resolve` (resolve or `--run` a
gate's conditions) and `gate.show`. The spec picks the builtin's name and may pin flag defaults;
its arguments are fixed. There is no generic `ready` or `gate`: on an unbound namespace, or an app
that does not enable the builtin, the verb does not exist (`invalid_args`). Shipped:

| App | Verbs |
|:--|:--|
| issue | `create TITLE [--kind task\|epic] [--priority pN] [--parent ID] [--needs ID]`, `claim ID`, `close ID [--reason R]`, `reopen ID`; builtins `ready [--explain]` (readiness), `resolve GATE [--run] [--condition C] [--reject] [--by A]` (gate.resolve), `gate GATE` (gate.show) |
| guidance | `remember TEXT --scope S [--kind rule\|guidance] [--strength must\|should\|may] [--supersedes ID]`, `recall [--scope S] [--kind K]`, `retire ID [--reason R]`; no builtins |
| provenance | `claim-fact STATEMENT [--source ID]`, `cite CLAIM SOURCE`, `support CLAIM SUMMARY [--confidence C]`, `refute CLAIM SUMMARY`; builtin `pending` (readiness, explain on: claims awaiting review and the open evidence holding the rest) |
| process | builtin `run OP TARGET` (process): `run start PROCESS`, `run ready\|show RUN`, `run claim OCC`, `run complete OCC [--outputs JSON] [--result JSON] [--attempt ID]`, `run fail OCC [--reason R] [--attempt ID]`; OCC is an occurrence id or `RUN:ELEMENT-ALIAS`. Process activation, not dependency readiness (no `ready`). Writes need a SQLite store; Git is read-only for runs |

`claim` refuses a task assigned to someone else (`conflict`); `remember --supersedes` requires the
same kind and moves the old node to `superseded`.

Run `pim <command> --help` for flags; do not guess them.

## PIM EDN documents (`pim doc`)

`pim doc` works on `.edn` / `.pim` files, not on a store: `--store`, `--namespace`, `--app` and
`--raw` are refused. A `:definition` document is authored intent; `instantiate` turns it into an
`:instance` file (the full journal), which the other subcommands operate on under a file lock.

| Command | Use |
|:--|:--|
| `pim --json doc validate FILE` | any role; exact `file:line:col` diagnostics in `error.details.diagnostics` |
| `pim --json doc instantiate DEF.edn OUT.edn [--instance-id ID]` | new instance file (refused if OUT exists) |
| `pim --json doc show\|ready INST.edn` / `claim\|close\|reopen INST.edn ALIAS` | issue-app operations by alias |
| `pim --json doc set INST.edn ALIAS [--set k=EDN] [--set-str k=T] [--unset k] [--add-label L]` | one atomic batch |
| `pim --json doc update INST.edn DEF2.edn` / `doc edit DEF.edn ALIAS --set-str k=T` | apply a new definition revision / patch a definition in place |
| `pim --json doc export INST.edn [--definition] [--out F]` | instance or definition snapshot |
| `pim --json doc format DEF.edn [--out F]` | canonical layout of a definition (drops comments; source unchanged; `--out` must be new) |
| `pim --json doc freeze INST.edn DB` / `doc restore INST.edn DB` | a LadybugDB store; then `doc --frozen <op> DB ...` (needs no live owner on DB) |
| `pim --json doc run-start\|run-ready\|run-show\|run-claim\|run-complete\|run-fail ...` | process runs in a document (as `run` above) |
| `pim --json doc app-compile APP.edn` / `doc app-export APP.toml` | EDN app-definition ⇄ canonical AppSpec TOML |

Pass `--expected-frontier REV` (the `frontier` of your last read) on writes that depend on that
read; a stale one is `conflict`. Reference: `docs/pim-edn/` in the pim repo.

## Bindings

`pim-node` (napi) and `pim-py` (pyo3) embed the same `pim-app` layer in-process, on
`ladybug:DIR` (through the package's bundled, verified owner), `ladybug-memory:` and `git:`
stores. **Envelope-mirror rule:** a method returns exactly the `data` object
`pim --json` would print for the same call; on error Node throws an `Error` whose message is
`[code] message`, Python raises `pim.PimError(code, message)` (`.code`, `.message`). Branch on
`code`, never on message text.

Open: Node `Pim.open(store, namespace?, {actor?, raw?, cwd?, replica?, create?})`, Python
`pim.Pim(store, namespace=None, *, actor=None, raw=False, cwd=None, replica=None, create=False)`.
`store` is a `--store` value (`""` discovers from `cwd`, like the CLI); `actor` stands in for
`$PIM_ACTOR`; `create` creates a missing store (else `not_found`). The handle re-resolves
namespace and app on every call, so `init` / `appBind` on an open handle are seen by the next call.

One method per generic verb, derived from the generic-verb table above (`VERBS` in
`crates/pim-node/src/facade/verbs.rs`). Each takes one args object: keys are the CLI long names
(`prop-str`, `to-namespace`, `add-label`), positionals by their id (`id`, `from`, `node`, ...),
repeatable flags as arrays, unknown keys `invalid_args`:

| CLI | Node | Python | Args keys |
|:--|:--|:--|:--|
| `init --app A` | `init(dir, app, {force?, by?})` | `init(dir, app, *, force, by)` | writes `dir/.pim/pim.toml` |
| `node create` | `nodeCreate` | `node_create` | `kind`, `prop[]`, `prop-str[]`, `label[]`, `by` |
| `node show` | `nodeShow` | `node_show` | `id` |
| `node update` | `nodeUpdate` | `node_update` | `id`, `set[]`, `set-str[]`, `status`, `add-label[]`, `rm-label[]`, `by` |
| `node close` / `reopen` | `nodeClose` / `nodeReopen` | `node_close` / `node_reopen` | `id`, `reason` (close), `by` |
| `node rm` | `nodeRm` | `node_rm` | `id`, `yes: true`, `by` |
| `node list` | `nodeList` | `node_list` | `kind`, `status`, `label[]`, `stamp`, `open`, `closed`, `limit` |
| `edge add` | `edgeAdd` | `edge_add` | `from`, `to`, `type`, `prop[]`, `to-namespace`, `by` |
| `edge rm` / `edge list` | `edgeRm` / `edgeList` | `edge_rm` / `edge_list` | `from`, `edge`, `by` / `id`, `incoming` |
| `label add` / `rm` | `labelAdd` / `labelRm` | `label_add` / `label_rm` | `id`, `label`, `by` |
| `comment` | `comment` | `comment` | `id`, `text`, `by` |
| `ref add` / `ref list` | `refAdd` / `refList` | `ref_add` / `ref_list` | `node`, `kind`, `target`, `role`, `by` / `node` |
| `app bind` / `app show` | `appBind` / `appShow` | `app_bind` / `app_show` | `ns`, `app`, `force`, `by` / `app` |
| `namespace list` | `namespaceList()` | `namespace_list()` | none |
| app verb `CMD` | `run(command, args?, by?)` | `run(command, args=None, by=None)` | the `[[commands]]` row's args |
| builtin | `builtin(id, args?)` | `builtin(id, args=None)` | `id` = `readiness`, `gate.resolve`, `gate.show` |

`run` dispatches a bound app's `[[commands]]` row (template or builtin row) by name.
`builtin` calls a registry builtin by id as the bound spec enables it: the row's `defaults`
apply, and an unbound namespace or a spec that does not enable it is `invalid_args`, as on the
CLI. Python generic verbs also accept keyword args (`prop_str=` becomes `prop-str`).

Two boolean encodings: generic-verb args take **JSON booleans** (`{"open": true}`); `run` /
`builtin` args are a string map, so switches are `"true"` / `"false"` (the bindings coerce
`true` / `false`; other value types are `invalid_args`); absent = false unless the row's
`defaults` pin it.

Documents: Node `doc(op, args?, opts?)` (a module function, no store handle) and Python
`pim.doc(op, args=None, *, actor, replica, cwd)` plus `pim.doc_<op>` wrappers (`doc_run_start`,
...) run every `pim doc` subcommand: `op` is the subcommand name, args keys are its CLI names
(`instance-id`, `frozen: true`), documents are paths, and the result is the `--json` `data`.
Errors carry `code`, `details` and the exit code.

CLI-only (no binding method): `sync` (`GitJournal::sync` shells out to `git`; not yet a
`pim` subcommand either), `formula pour`, `prime`, `status`, `app import` / `app export` (file I/O stays in the
shell), `app list`, `app unbind`, `namespace create` / `namespace default`, `ref rm`. The
low-level `PimStore` (Node) / `Store` (Python) `create` / `apply` / `get` / `query` API remains,
over LadybugDB (`":memory:"` or a store directory).

## Rules

- Always pass `--json`; parse with a JSON parser.
- Use `--dry-run` before a `formula pour` that writes to a shared store.
- Node ids accept a unique hex prefix; prefer the full id from a prior envelope.
- `appspec_violation` (exit 2) names the rule broken (`missing_required_prop`,
  `illegal_transition`, ...): fix the call; use `--raw` only when deliberately bypassing the app.
- On `db_busy` (exit 5) retry after a short wait; on `invalid_args` fix the call, do not retry.
