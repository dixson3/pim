---
name: pim
description: Use the pim CLI to record and query agent memory, manage tasks and rules, review evidence, and run process graphs.
user-invocable: true
depends-on-tool: [pim]
---

# Operate PIM

1. Run `pim --json status` to check the CLI and envelope version.
2. In a new workspace, run `pim --json init --app issue`. The bound app controls which commands a namespace accepts.
3. Run `pim --json prime` to inspect the current namespace, binding and commands. Run `<command> --help` for its flags.

Use `--json` on every invocation. Check `ok` before reading `data`. On failure, inspect `error.code`, `error.message` and `error.details`. Keep node IDs from returned envelopes.

## Stores and namespaces

`--store` takes precedence over the nearest `.pim/pim.json` `store` setting. With neither, discovery uses `edn:<git-common-dir>/pim/store.edn` in Git or `edn:<cwd>/.pim/store.edn` elsewhere. An existing Ladybug directory named `store` beside `store.edn` wins even when both exist. Outside Git, `init` records `edn:.pim/store.edn` for the new default. Inside Git, worktrees share the discovered store.

EDN journals inline by default. Local readers share an advisory lock and concurrent writers serialize their commits. High-level bindings acquire access per call. `--sidecar-log` sends this and later commands to `NAME-log.edn`. `pim compress` replaces retained history with the current state and `--compress-on-close` does this after each successful command. To remove a leaked secret from an `edn:` store, get the operator's decision first, because it discards history. Then run `pim compress --redact-values-file FILE` with one literal per line. PIM writes `[pim:redacted]` in place of each value that contains a literal and refuses the command if one is in a name, label, ID, process definition or value PIM reads back. `graph export` captures the snapshot and all retained commands, including the sidecar. Select `--store ladybug:DIR` when you need an owner or durable command receipts.

Use `--namespace NS` to select an app instance within the same store. `pim --json namespace list` shows available namespaces. `pim --json app list` shows installed apps. `pim --json app bind NS NAME` binds an installed app to a namespace.

## Common operations

| Namespace binding | Examples |
| --- | --- |
| Any | `node list`, `node show ID`, `edge list ID`, `ref list ID` |
| `issue` | `create TITLE`, `claim ID`, `unclaim ID`, `ready --explain`, `gate ID`, `resolve ID --run` |
| `guidance` | `remember TEXT --scope S`, `recall --scope S`, `retire ID` |
| `provenance` | `claim-fact STATEMENT`, `support CLAIM SUMMARY`, `pending` |
| `process` | `run start PROCESS`, `run ready RUN`, `run claim OCC`, `run complete OCC`, `run show RUN`, `run cancel RUN`, `run invoke PROCESS --owner ID --hook H`, `run invocations OWNER`, `run caller RUN`, `run repeat PROCESS --owner ID --hook H --subject REV`, `run rounds OWNER --hook H [--plan P]` |

Guard an issue's completion with `pim node guard enable ID`, then seal its required hooks with `pim node guard seal ID --hook H --plan P` (or `--none`). The plan defaults to the issue's mount name. After that, closing requires every hook's current-generation invocation to have succeeded and every child to be closed. `pim node guard show ID` explains a refusal. A directed dependency points from the dependent node to its prerequisite. Set `--to-namespace` on `edge add` to name a target in another namespace. Inspect prerequisites before resolving gates.

## Check the contract

Run `pim --json capabilities --require-contract 3 --require attempt_identity` before relying on a feature. A guarded issue accepts invocations only under its sealed plan. Retry a failed hook with `run invoke ... --retry --expect-attempt N`, never with a new plan. Submit results with `run complete OCC --attempt ID`. Replaying the same result returns the same `ack` with `replayed: true`. A different result fails with `result_conflict`, and a superseded attempt fails with `stale_attempt`. Use `--store offline:EXPORT.edn` to read an export without an owner. Use `graph import FILE --fork` to make a same-host copy with a fresh identity. Use `pim --store edn:NEW.edn graph import FILE` to turn an export into a new `edn:` store.

## Work with graph files

To apply several writes as one atomic command, pipe a JSON array to `pim --json batch` (or pass `--file PATH`): `[{"verb": "close", "args": {"id": "ID", "reason": "done"}}, {"verb": "node update", "args": {"id": "ID", "status": "open", "set": ["assignee=null"]}}]`. A verb is a generic write verb (`node create|update|close|reopen|rm`, `edge add|rm`, `label add|rm`, `comment`, `ref add|rm`) or a command of the bound app. Either every operation is applied or none is; `data.results` lists each operation's result. Filter lists by prop with `node list --prop KEY=VALUE`.

Use `pim --json doc validate FILE` before instantiating a definition. `pim --json doc instantiate DEF OUT` creates an instance file. `pim --json doc show OUT` reports its state. To add a definition to a live store, run `pim --json graph mount FILE --as NAME`. Its aliases become `NAME#ALIAS`, and `data.sha256` is its content digest. Repeating the request returns `status: existing`, and a conflicting binding fails with `conflict` without writing. For read-dependent writes, pass the `frontier` from the last read to `--expected-frontier` on operations that accept it.
