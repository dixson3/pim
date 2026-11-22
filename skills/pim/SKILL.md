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

Select a persistent store with `--store ladybug:DIR`. Persistent clients share the store's owner process. Use `--namespace NS` to select an app instance within the same store. `pim --json namespace list` shows available namespaces. `pim --json app list` shows installed apps. `pim --json app bind NS NAME` binds an installed app to a namespace.

## Common operations

| Namespace binding | Examples |
| --- | --- |
| Any | `node list`, `node show ID`, `edge list ID`, `ref list ID` |
| `issue` | `create TITLE`, `claim ID`, `ready --explain`, `gate ID`, `resolve ID --run` |
| `guidance` | `remember TEXT --scope S`, `recall --scope S`, `retire ID` |
| `provenance` | `claim-fact STATEMENT`, `support CLAIM SUMMARY`, `pending` |
| `process` | `run start PROCESS`, `run ready RUN`, `run claim OCC`, `run complete OCC`, `run show RUN`, `run cancel RUN`, `run invoke PROCESS --owner ID --hook H`, `run invocations OWNER`, `run caller RUN`, `run repeat PROCESS --owner ID --hook H --subject REV`, `run rounds OWNER --hook H` |

Guard an issue's completion with `pim node guard enable ID`, then seal its required hooks with `pim node guard seal ID --hook H` (or `--none`). After that, closing requires every hook's current-generation invocation to have succeeded and every child to be closed. `pim node guard show ID` explains a refusal. A directed dependency points from the dependent node to its prerequisite. Set `--to-namespace` on `edge add` to name a target in another namespace. Inspect prerequisites before resolving gates.

## Work with graph files

Use `pim --json doc validate FILE` before instantiating a definition. `pim --json doc instantiate DEF OUT` creates an instance file. `pim --json doc show OUT` reports its state. To add a definition to a live store, run `pim --json graph mount FILE --as NAME`. Its aliases become `NAME#ALIAS`, and `data.sha256` is its content digest. Repeating the request returns `status: existing`, and a conflicting binding fails with `conflict` without writing. For read-dependent writes, pass the `frontier` from the last read to `--expected-frontier` on operations that accept it.
