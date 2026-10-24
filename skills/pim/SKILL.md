---
name: pim
description: >-
  Drive the `pim` agent-memory CLI (nodes, typed edges, gates, formulas, external refs, app verbs
  like remember/claim) through its `--json` envelope. TRIGGER when: /pim; the user asks to
  record, query or prime agent memory with pim; listing ready work from a pim store; creating,
  claiming or closing pim tasks; remembering or recalling pim rules; pouring a pim formula;
  resolving a pim gate; attaching an external ref to a pim node. SKIP for: beads (`bd`) issue
  tracking (`beads`); editing pim's own Rust source.
user-invocable: true
skill-group: pim
depends-on-tool: [pim]
depends-on-skill: []
---

# pim

`pim` is a Rust CLI over an append-only journal (SQLite file or git refs). This skill is the
harness surface: the binary on PATH, `--json` on every call, this file as the guide.

## Start here

1. `pim --json status` — confirms the binary and its `schema_version`. If the command is not
   found, stop and report: `cargo install --path crates/pim-cli` from the pim repo installs it.
2. `pim --json prime` — the contract, the global options and how they resolve, the generic
   verbs, the app verbs of the current namespace, and a read-only store summary. Read it before
   writing anything.
3. No store yet? `pim --json init --app issue` (or `guidance`, `provenance`, or a spec file)
   creates one, binds namespace `local` to the app and makes it the default.

## Model: store, namespace, app

Three orthogonal global options, accepted **anywhere** on the command line:

| Option | Means | Resolves (first hit wins) |
|:--|:--|:--|
| `--store <sqlite:PATH\|git:PATH>` | the physical journal | flag → `.pim/pim.toml` → git repo enclosing the cwd (`refs/pim/*`) → `.pim/pim.db` |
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
| `pim --json init [--app NAME\|FILE] [--namespace NS] [--force]` | create store + `.pim/pim.toml`, import, bind, default |
| `pim --json app import FILE [--name N]` | store an AppSpec in the journal (content-hash dedup) |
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

`claim` refuses a task assigned to someone else (`conflict`); `remember --supersedes` requires the
same kind and moves the old node to `superseded`.

Run `pim <command> --help` for flags; do not guess them.

## Rules

- Always pass `--json`; parse with a JSON parser.
- Use `--dry-run` before a `formula pour` that writes to a shared store.
- Node ids accept a unique hex prefix; prefer the full id from a prior envelope.
- `appspec_violation` (exit 2) names the rule broken (`missing_required_prop`,
  `illegal_transition`, ...): fix the call; use `--raw` only when deliberately bypassing the app.
- On `db_busy` (exit 5) retry after a short wait; on `invalid_args` fix the call, do not retry.
