---
name: pim
description: >-
  Drive the `pim` agent-memory CLI (nodes, typed edges, gates, formulas, external refs) through
  its `--json` envelope. TRIGGER when: /pim; the user asks to record, query or prime agent memory
  with pim; listing ready work from a pim store or AppSpec; pouring a pim formula; resolving a pim
  gate; attaching an external ref to a pim node. SKIP for: beads (`bd`) issue tracking (`beads`);
  editing pim's own Rust source.
user-invocable: true
skill-group: pim
depends-on-tool: [pim]
depends-on-skill: []
---

# pim

`pim` is a Rust CLI over an append-only journal (SQLite `.pim/pim.db` or git refs). This skill
is the harness surface: the binary on PATH, `--json` on every call, this file as the guide.

## Start here

1. `pim --json status` — confirms the binary and its `schema_version`. If the command is not
   found, stop and report: `cargo install --path crates/pim-cli` from the pim repo installs it.
2. `pim --json prime` — the contract, command list and a read-only summary of the store in the
   current directory (`--db <path>` to point elsewhere). Read it before writing anything.

## Envelope contract

stdout is exactly one JSON object per invocation:

- success: `{"schema_version":1,"ok":true,"data":{...}}`
- error: `{"schema_version":1,"ok":false,"error":{"code":"...","message":"...","details":{}}}`

Branch on `ok`, never on stdout text. Exit codes: 0 ok, 2 `invalid_args`, 3 `not_found`,
4 `conflict`, 5 `db_busy`/environment, 1 anything else. A non-zero exit still prints an envelope
when `--json` is given.

## Commands

| Command | Use |
|:--|:--|
| `pim --json status` | version + schema_version |
| `pim --json prime [--db P] [--ns N]` | primer + store summary; writes nothing |
| `pim --json ready --app apps/issue.toml --iotas F [--explain]` | actionable nodes from an AppSpec |
| `pim --json formula pour <name> --var k=v [--dry-run]` | hydrate `.pim/formulas/<name>.formula.toml`; returns `id_mapping` |
| `pim --json gate resolve\|show <id>` | resolve or inspect a gate |
| `pim --json ref add\|list\|rm <node> [--git P]` | external refs on a node |

Run `pim <command> --help` for flags; do not guess them.

## Rules

- Always pass `--json`; parse with a JSON parser.
- Use `--dry-run` before a `formula pour` that writes to a shared store.
- Node ids accept a unique hex prefix; prefer the full id from a prior envelope.
- On `db_busy` (exit 5) retry after a short wait; on `invalid_args` fix the call, do not retry.
