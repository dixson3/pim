# 0010 — Client interfaces

The CLI, the Node addon and the Python extension call one Rust application runtime for store selection, namespace binding, graph operations and app commands. App-specific command names come from the selected spec. `pim --json prime` reports the active selection and command surface. With `--json` the CLI returns one envelope per command, `{schema_version, ok, data}` or `{schema_version, ok, error}`. [Runtime](../../crates/pim-app/) · [CLI](../../crates/pim-cli/)

Each binding has two tiers. The high-level `Pim` handle mirrors the CLI: it takes the same store locator and namespace, applies the bound app's rules and uses the same durable command handling. It returns the envelope's `data` and raises an error carrying the envelope's code. The caller passes the actor explicitly. The runtime never reads it from the environment, and only the CLI fills it in from `PIM_ACTOR` or the user name. [Node binding](../../crates/pim-node/README.md) · [Python binding](../../crates/pim-py/README.md)

The low-level store (`PimStore` in Node, `Store` in Python) is a raw path. It does not resolve a namespace binding or validate against an app, it accepts locator forms the CLI does not, and it always creates the store. Use it only where `--raw` would be acceptable on the CLI.

For an EDN store, ordinary high-level calls open the file per operation so idle clients leave it available to other readers and writers. Low-level EDN handles release their lock on `close()`. For a persistent Ladybug store, a binding starts the store owner executable bundled with it, after checking its manifest, digest and identity. The CLI starts its own `pim owner serve`. `pim owner` subcommands call the owner crate directly and do not pass through the application runtime. [Store ownership](0006-store-selection-and-ownership.md)

An external executor claims work, performs its side effect and reports the outcome through the app: `claim` and `close` in the issue app, and `run claim`, `run complete` and `run fail` in the process app. There is one exception. `resolve --run` on a gate with a command condition runs that command itself.

**Coverage.** The live handles cover a subset of the CLI, and the two bindings differ. Python has helpers for mounts, invocations, review rounds, outcomes and result digests that Node lacks. Neither binding exposes `prime`, app import and export, namespace management, graph export and import, or owner operations. The parity scenario runs against the CLI and Python only. Closing these gaps is tracked in [issue #55](https://github.com/dixson3/pim/issues/55), with the raw tier's envelope handling in [issue #47](https://github.com/dixson3/pim/issues/47).

## Amendment (2026-12-09): batch, prop filter and last-modified time

`pim batch` reads a JSON array of write operations from standard input or `--file` and applies them as one journal command. Each operation is `{verb, args, by}`. A verb is a generic write verb (`node create`, `node update`, `node close`, `node reopen`, `node rm`, `edge add`, `edge rm`, `label add`, `label rm`, `comment`, `ref add`, `ref rm`) or a template command of the app bound to the namespace. Operations run in order in one namespace, each seeing the writes before it. The first refusal rolls back the whole batch; the error keeps its code and its message names the operation. A success returns `count` and per-operation `results`. Both high-level bindings expose `batch`. [Batch](../../crates/pim-app/src/batch.rs) · [issue #64](https://github.com/dixson3/pim/issues/64)

`pim node list` accepts `--prop KEY=VALUE` and `--prop-str KEY=VALUE` (repeatable, all must match; `KEY=null` matches an unset prop). The low-level `Store.query` accepts the same filter as `props: {key: value}` ([issue #62](https://github.com/dixson3/pim/issues/62)).

Node JSON carries `updated_at`: the wall-clock time, in unix milliseconds, of the latest event folded into the node ([issue #63](https://github.com/dixson3/pim/issues/63)).

## Amendment for committed EDN read sessions (issue #73)

An orchestrator can read a task, its evidence references and its review run at one journal head. Open a `ReadSession` on a high-level `Pim` handle that selects `edn:`. Use `read_session()` in Python or `readSession()` in Node. Each session exposes a `cursor` with `store_id` (the store UUID), `head` (the journal digest) and `seq` (the command sequence number). All namespaces share that cursor. [Python example](../../crates/pim-py/README.md#reading-one-committed-edn-view) · [Node example](../../crates/pim-node/README.md#repeatable-reads-from-an-edn-store)

The session supports node and reference list/show, graph mounts, completion guards, review rounds, invocations, run status, run-ready steps and app readiness. Pass `namespace` on a query to select another namespace for that call. Execute writes, gate commands and compression on the live handle. Opening a new session after a write picks up the new head. An existing session keeps its answers even if a writer compacts the store. Other backends, including `offline:`, return `unsupported` when asked to open a session. [Query dispatch](../../crates/pim-node/src/facade/verbs.rs) · [Capture and locking](0021-edn-file-stores.md#amendment-for-committed-read-sessions-issue-73)
