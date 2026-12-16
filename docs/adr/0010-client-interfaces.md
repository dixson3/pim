# 0010 — Client interfaces

The CLI, the Node addon and the Python extension call one Rust application runtime for store selection, namespace binding, graph operations and app commands. They reach it through one Rust client interface, `pim-embed` ([amendment below](#amendment-2026-12-13-pim-embed-the-shared-rust-client-interface-issue-90)). App-specific command names come from the selected spec. `pim --json prime` reports the active selection and command surface. With `--json` the CLI returns one envelope per command, `{schema_version, ok, data}` or `{schema_version, ok, error}`. [Runtime](../../crates/pim-app/) · [CLI](../../crates/pim-cli/)

Each binding has two tiers. The high-level `Pim` handle mirrors the CLI: it takes the same store locator and namespace, applies the bound app's rules and uses the same durable command handling. It returns the envelope's `data` and raises an error carrying the envelope's code. The caller passes the actor explicitly. The runtime never reads it from the environment, and only the CLI fills it in from `PIM_ACTOR` or the user name. [Node binding](../../crates/pim-node/README.md) · [Python binding](../../crates/pim-py/README.md)

The low-level store (`PimStore` in Node, `Store` in Python) is a raw path. It does not resolve a namespace binding or validate against an app, it accepts locator forms the CLI does not, and it always creates the store. Use it only where `--raw` would be acceptable on the CLI. It checks only the shape of its mutations and queries. [Raw store contract](#amendment-2026-12-12-raw-store-envelope-and-query-issues-47-and-86)

For an EDN store, ordinary high-level calls open the file per operation so idle clients leave it available to other readers and writers. Low-level EDN handles release their lock on `close()`. For a persistent Ladybug store, a binding starts the store owner executable bundled with it, after checking its manifest, digest and identity. The CLI starts its own `pim owner serve`. `pim owner` subcommands call the owner crate through `pim_embed::owner` and do not pass through the application runtime. [Store ownership](0006-store-selection-and-ownership.md)

An external executor claims work, performs its side effect and reports the outcome through the app: `claim` and `close` in the issue app, and `run claim`, `run complete` and `run fail` in the process app. A gate's command condition is the one case where PIM can perform the side effect itself: `resolve --run` executes the command when the handle allows it. Whoever opens the handle decides. The CLI allows it, and pim-embed, Node and Python handles refuse unless their opener opts in ([gate commands](#amendment-2026-12-13-who-executes-gate-commands-issue-96)).

**Coverage.** An orchestrator can drive PIM from the CLI, from Node or from Python and get the same records: the bindings expose the same command set, and each method returns the `data` that `pim --json` prints for that command. Both bindings call one `pim-embed` function per operation ([operation table](../../crates/pim-embed/README.md#operations)). The parity scenario runs against all three clients, and the root README lists the commands a maintainer runs before merging; this repository has no CI. [Issue #55](https://github.com/dixson3/pim/issues/55)

| CLI command | Node | Python |
| :-- | :-- | :-- |
| the global options `--store`, `--namespace`, `--replica`, `--raw`, `--sidecar-log`, `--compress-on-close`, `--lock-timeout-ms`; the CLI executes gate commands | `Pim.open(store?, namespace?, {actor, raw, cwd, replica, create, sidecarLog, compressOnClose, gateCommands, lockTimeoutMs})` | `Pim(store, namespace, *, actor, raw, cwd, replica, create, sidecar_log, compress_on_close, gate_commands, lock_timeout_ms)` |
| `status` | `status()` | `status()` |
| `capabilities` | `capabilities(args?)` | `capabilities(require_contract=, require=)` |
| `prime` | `prime(opts?)` | `prime(store=, ...)` |
| `init` | `Pim.init` | `Pim.init` |
| `node create`, `show`, `update`, `close`, `reopen`, `rm`, `list` | `nodeCreate` ... `nodeList` | `node_create` ... `node_list` |
| `node guard enable`, `seal`, `show` | `guardEnable`, `guardSeal`, `guardShow` | `guard_enable`, `guard_seal`, `guard_show` |
| `edge add`, `rm`, `list` | `edgeAdd`, `edgeRm`, `edgeList` | `edge_add`, `edge_rm`, `edge_list` |
| `label add`, `rm` | `labelAdd`, `labelRm` | `label_add`, `label_rm` |
| `comment` | `comment` | `comment` |
| `ref add`, `list`, `rm` | `refAdd`, `refList`, `refRm` | `ref_add`, `ref_list`, `ref_rm` |
| `batch` | `batch` | `batch` |
| `app import`, `export`, `list`, `show`, `bind`, `unbind` | `appImport`, `appExport`, `appList`, `appShow`, `appBind`, `appUnbind` | `app_import`, `app_export`, `app_list`, `app_show`, `app_bind`, `app_unbind` |
| `namespace list`, `create`, `default` | `namespaceList`, `namespaceCreate`, `namespaceDefault` | `namespace_list`, `namespace_create`, `namespace_default` |
| `compress`, with `--redact-value` and `--redact-values-file` ([ADR 0022](0022-removing-journal-values.md)) | `compress`, with `'redact-value'` and `'redact-values-file'`; constant `REDACTION_MARKER` | `compress`, with `redact_value` and `redact_values_file`; constant `REDACTION_MARKER` |
| `graph export`, `graph import`, `graph import --fork` | `graphExport`, `graphImport`, `graphFork` | `graph_export`, `graph_import`, `graph_fork` |
| `graph mount`, `graph mounts` | `graphMount`, `graphMounts` | `graph_mount`, `graph_mounts` |
| `doc OP` | `doc(op, args?, opts?)` | `doc(op, args=None, /, *, actor, replica, cwd, **kwargs)` |
| a bound app's commands (`create`, `claim`, `run ...`) | `run(command, args?, by?, opts?)` | `run(command, args, by, *, lock_timeout_ms)` |
| a builtin an app enables (`readiness`, `gate.resolve`, ...) | `builtin(id, args?, opts?)` | `builtin(id, args, *, lock_timeout_ms)` |
| `run complete` / `run fail` with `--attempt` | `runComplete`, `runFail` | `run_complete`, `run_fail` |
| `run invoke`, `invocations`, `caller` | `invoke`, `invocations`, `invocationCaller` | `invoke`, `invocations`, `invocation_caller` |
| `run repeat`, `rounds` | `repeat`, `rounds` | `repeat`, `rounds` |
| `run show` (its `outcome`), `run cancel` | `runOutcome`, `cancelRun` | `run_outcome`, `cancel_run` |

`status`, `capabilities`, `prime`, `doc` and the three graph export and import functions are module functions that open the store themselves; everything else is a method on the `Pim` handle. `prime` and the graph functions take the CLI's global options `--store`, `--namespace`, `--app`, `--replica`, `--raw`, `--sidecar-log`, `--compress-on-close` and `--lock-timeout-ms`, plus `actor` and `cwd`. As in the CLI, `--sidecar-log` changes only an import or fork into an `edn:` store, and `--compress-on-close` compresses the selected `edn:` store after a successful call. `verb(name, args)` runs any generic verb by its snake_case name in both bindings. For an `edn:` store, `run`, `builtin`, `verb` and the read session's opener also take a lock wait for that call only (Node `opts.lockTimeoutMs`, Python `lock_timeout_ms=`), and `lockTimeoutMs` / `lock_timeout_ms` on the handle sets it for every call ([lock waits](0021-edn-file-stores.md#amendment-for-the-lock-wait-option-issue-74)). Arguments use the CLI's names: Node takes one object whose keys are the CLI long names, or for the run helpers the camelCase of the Python keywords. The CLI creates a missing store for `app import`, `namespace create` and `namespace default`; a binding handle has already opened its store, so open it with `create` for a new one.

Only the `pim owner` subcommands stay CLI-only. A binding starts the owner executable bundled with it after checking its manifest, digest and identity, and gives its callers no control of that process.

Some entries have no CLI command:

- the binding's native identity (`nativeIdentity` / `native_identity`);
- the digest of a submitted result (`resultDigest` / `result_digest`);
- the open store's identity and journal head (`storeIdentity` / `store_identity`);
- EDN read sessions (`readSession` / `read_session`), the last receipt (`lastCommand` / `last_command`) and the last error (`lastError` / `last_error`);
- the low-level store (`PimStore` / `Store`), a raw path documented in the [raw store amendment](#amendment-2026-12-12-raw-store-envelope-and-query-issues-47-and-86).

Python also has conveniences over the operations above: `require_contract` wraps `capabilities`, and the `doc_*` helpers wrap `doc`. Its `VERBS`, `DOC_OPS`, `SCHEMA_VERSION` and `CONTRACT_VERSION` constants and `model_json_schema` serve its typed models; Node has no equivalents, and `status` reports `schema_version`. Both bindings declare result types for the stable operation families ([typed results](#amendment-2026-12-13-typed-results-issue-11)).

Errors differ in shape. Python raises `PimError` with `code`, `message`, `details` and `exit_code` for every refusal pim makes, including an argument the binding refuses before the call, and `Pim.last_error()` returns the same fields for the handle's last failed call. A Python type error raised before the call, such as a value `json.dumps` cannot serialize or a missing keyword argument, is not a `PimError`, and `last_error()` does not record it. Node handle methods throw an `Error` whose message is `[code] message` and record `{code, message, details, exitCode}` in `lastError()`. Node `doc`, `prime`, `graphExport`, `graphImport` and `graphFork` throw an `Error` carrying `code`, `details` and `exitCode`. `Pim.open`, `capabilities`, `resultDigest`, read-session queries and `PimStore` throw only `[code] message`.

The capability manifest does not list binding methods or describe result shapes. A consumer that needs a method tests for it, for example `typeof pim.storeIdentity === 'function'` in Node or `hasattr(pim.Pim, "store_identity")` in Python.

## Amendment (2026-12-09): batch, prop filter and last-modified time

`pim batch` reads a JSON array of write operations from standard input or `--file` and applies them as one journal command. Each operation is `{verb, args, by}`. A verb is a generic write verb (`node create`, `node update`, `node close`, `node reopen`, `node rm`, `edge add`, `edge rm`, `label add`, `label rm`, `comment`, `ref add`, `ref rm`) or a template command of the app bound to the namespace. Operations run in order in one namespace, each seeing the writes before it. The first refusal rolls back the whole batch; the error keeps its code and its message names the operation. A success returns `count` and per-operation `results`. Both high-level bindings expose `batch`. [Batch](../../crates/pim-app/src/batch.rs) · [issue #64](https://github.com/dixson3/pim/issues/64)

`pim node list` accepts `--prop KEY=VALUE` and `--prop-str KEY=VALUE` (repeatable, all must match; `KEY=null` matches an unset prop). The low-level `query` on `PimStore` and `Store` accepts the same filter as `props: {key: value}`. The raw store amendment below gives its matching rules.

Node JSON carries `updated_at`: the wall-clock time, in unix milliseconds, of the latest event folded into the node ([issue #63](https://github.com/dixson3/pim/issues/63)).

## Amendment for committed EDN read sessions (issue #73)

An orchestrator can read a task, its evidence references and its review run at one journal head. Open a `ReadSession` on a high-level `Pim` handle that selects `edn:`. Use `read_session()` in Python or `readSession()` in Node. Each session exposes a `cursor` with `store_id` (the store UUID), `head` (the journal digest) and `seq` (the command sequence number). All namespaces share that cursor. [Python example](../../crates/pim-py/README.md#reading-one-committed-edn-view) · [Node example](../../crates/pim-node/README.md#repeatable-reads-from-an-edn-store)

The session supports node and reference list/show, graph mounts, completion guards, review rounds, invocations, run status, run-ready steps and app readiness. Pass `namespace` on a query to select another namespace for that call. Execute writes, gate commands (on a handle that allows them) and compression on the live handle. Opening a new session after a write picks up the new head. An existing session keeps its answers even if a writer compacts the store. Other backends, including `offline:`, return `unsupported` when asked to open a session. [Query dispatch](../../crates/pim-embed/src/verbs.rs) · [Capture and locking](0021-edn-file-stores.md#amendment-for-committed-read-sessions-issue-73)

## Amendment (2026-12-12): raw store envelope and query (issues #47 and #86)

The low-level store (`PimStore` in Node, `Store` in Python) refuses a malformed mutation or query with `invalid_args`, instead of ignoring the parts it does not recognize. It still applies no app rules, so a write through it can record run state that the process app would refuse. The CLI parity scenario does not cover it; the binding tests do. [Facade](../../crates/pim-embed/src/lib.rs) · [Rust tests](../../crates/pim-node/tests/roundtrip.rs) · [Python query tests](../../crates/pim-py/tests/test_query_props.py) · [issue #47](https://github.com/dixson3/pim/issues/47) · [issue #86](https://github.com/dixson3/pim/issues/86)

`apply` takes an array of mutations. Each mutation is an object with exactly the keys `op`, `target` and `by`, and `op` is required. A `target` is a string holding a 64-hex node id, and `by` is a string naming the actor. A missing `target` or `by` and JSON `null` mean the same thing: no target, or the default actor. The store refuses any other key, a `target` or `by` of another JSON type, and a `target` that is not a node id. The message names the mutation's zero-based position in the batch and the key, for example `mutation 1: unknown key "unknown"`. The store parses the whole batch before it writes, so a batch with one refused mutation writes nothing. The tests check this on a `:memory:` store by comparing the full query result before and after, and on an `edn:` store by comparing the file's bytes after `close()`.

`query` takes an object with any of the keys `kind`, `status`, `label`, `ids`, `props` and `limit`. It returns, in id order, the nodes that match every given key, and `null` for a key means the key is absent. The store refuses any other key, a `kind`, `status` or `label` that is not a string, `props` that is not an object, and a `limit` that is negative, fractional or not a number. Each of these messages names the key. A whole-valued float `limit` such as `2.0` is accepted, and a Node `limit` of `2 ** 32` returns every node.

`props` maps property names to JSON values. A node matches when every listed property equals the stored value by JSON equality, with no coercion: `{"n": 1}` does not match a node whose `n` is the text `"1"`. `null` matches a property that is unset or stored as null. Python `Store.query` takes the filter as the keyword argument `props`. The Python tests run five filters through `Store.query` and through `pim node list --prop` or `--prop-str` on the same `edn:` store, and both return the same nodes.

## Amendment (2026-12-13): pim-embed, the shared Rust client interface (issue #90)

The CLI, the Node addon and the Python extension run every operation through the Rust crate `pim-embed`. A Rust program can embed the same crate to open a store and get the `data` that `pim --json` prints. [pim-embed](../../crates/pim-embed/README.md) · [issue #90](https://github.com/dixson3/pim/issues/90)

**What it owns.** `pim-embed` contains:

- the high-level handle `Pim`, moved from `pim-node`. It runs generic verbs (the operations every namespace has, such as `node create`), app commands (the bound app's commands, such as `claim`), builtins (commands pim provides for an app to enable, such as `readiness`), `init`, `batch`, `compress` and EDN read sessions;
- the document API (`doc`) and the low-level store (`Facade`, behind `PimStore` and `Store`), also moved from `pim-node`;
- the lookup of the owner executable shipped with a binding package, and the binding's native identity (`bundle`);
- the store operations that have no generic verb: `status`, `prime`, `graph export` and `graph import`, which both bindings expose since issue #55, and the `pim owner` subcommands (`pim_embed::owner`), which stay CLI-only;
- what the CLI does around a command (`pim_embed::front`):
  - its global options and project discovery;
  - store resolution and the environment actor default;
  - the bound app's commands, the envelopes and compress-on-close.

`pim-node` keeps only the code that converts JavaScript values to and from `pim-embed` calls (napi), plus a test owner binary. `pim-py` keeps the matching Python conversion code (pyo3). Neither binding depends on the other: `cargo tree -p pim-node` and `cargo tree -p pim-py` list `pim-embed` and `pim-core`, plus `pim-owner` for the Node test owner. `pim-cli` depends on `pim-embed` and not on `pim-app` or `pim-owner` (`cargo tree -p pim-cli -e normal --depth 1`).

**One function per operation.** Each operation has one function in `pim-embed`. It takes the argument struct the CLI parses, and it is the crate's only call into `pim-app` for that operation. The CLI command and the binding method both call it, so they cannot run different logic for the same command. A binding's JSON entry, such as `Pim::verb("node_create", ...)`, decodes its arguments into the same struct first. The [operation table](../../crates/pim-embed/README.md#operations) lists every CLI command and binding entry against its function.

`Pim::call` hands the open application context to a closure and is the one raw path outside this rule. No CLI or binding code calls it. Two Node binding tests do: `crates/pim-node/tests/app_verbs.rs` and `verbs_roundtrip.rs`.

**Receipts.** A receipt is the command journal's record of a committed command: its status, journal id, command id and the journal head after the commit. A call that executes a command returns three things (`Outcome`): its `data`, the CLI's human rendering, and the receipt of the command it committed. The receipt comes from the committing call itself. A caller no longer reads it afterwards from the handle or from a thread-local. [Receipt tests](../../crates/pim-embed/tests/outcome.rs)

`ladybug:` and `ladybug-memory:` stores issue receipts; `edn:` and `offline:` stores do not. A read or a failed call returns none. The Node and Python methods still return `data`, and `lastCommand()` / `last_command()` still report the last receipt.

**Two commit behaviors for `init`.** `pim init` runs without a transaction: each write is its own command, and the CLI reports no receipt. The bindings' `init` runs as one command with one receipt. This change keeps both. `Pim::init_with` takes the choice as `InitCommit`. [Tests](../../crates/pim-embed/tests/init_commit.rs)

**Embedding.** Each rule below has an executed example in the [crate README](../../crates/pim-embed/README.md#using-the-handle):

- `Pim` is `Send` but not `Sync`, and each call blocks on file I/O or on requests to the store's owner. An async host keeps the handle behind a mutex and makes calls on a blocking thread.
- Generic verbs take a JSON object. App commands and builtins take a map of strings, which `coerce_args` builds. No issue tracks unifying the two shapes.
- Which commands take an actor is covered by [issue #95](https://github.com/dixson3/pim/issues/95).
- A Rust program that is neither the CLI nor a binding package has no bundled owner. To open a `ladybug:` store, it passes an owner command (`OpenOpts::owner`). The handle runs that command without the manifest, digest and identity checks a binding applies. Without a command, the open fails with `owner_unavailable` before the handle creates any store files. The Node and Python options cannot set this field.

**Not yet possible.** Two builds wait on [issue #91](https://github.com/dixson3/pim/issues/91): a build outside this workspace, and an `edn:`-only build without the LadybugDB engine. Registry publication waits on #91 and on versioned internal dependencies. The manifest has no `publish = false`, but `cargo publish -p pim-embed --dry-run` stops because `pim-app` has no version.

## Amendment (2026-12-13): the `ladybug` feature of pim-embed (issue #91)

`pim-embed` has a Cargo feature `ladybug`, on by default. It turns on the feature of the same name in `pim-app` (ADR 0006) and the dependencies on `pim-owner` and `pim-ladybug`. `pim-cli`, `pim-node` and `pim-py` depend on `pim-embed` with `default-features = false, features = ["ladybug"]`, so their builds name the engine instead of relying on a default. `pim-regression` names `pim-app`'s feature the same way. [Manifest](../../crates/pim-embed/Cargo.toml)

A Rust program that depends on `pim-embed` with `default-features = false` gets the handle, read sessions, the document API, the `front` module, `capabilities`, `result_digest` and the low-level `Facade` for `edn:` and `offline:` stores. These items are absent from that build's API because their types come from `pim-owner` or exist only to find an owner: the `owner` module (`pim owner` subcommands), the `bundle` module (the bundled-owner lookup and `bundle::native_identity`), `front::OwnerCommand`, `OpenOpts::owner`, `OpenOpts::owner_dir` and `Facade::open_with`. A Ladybug store is refused by `pim-app`'s open with `unsupported`, not by a missing bundle. `Facade::open` therefore opens only explicit `edn:` and `offline:` URIs: `:memory:`, the empty string and a plain directory path all name Ladybug stores. [Tests without the engine](../../crates/pim-embed/tests/no_engine.rs) · [Crate README](../../crates/pim-embed/README.md#without-the-ladybug-engine)

`capabilities` reports the backends compiled in: a build without the engine lists `edn` and `offline` only and reports `build.features.ladybug` as false (ADR 0020).

In a build without the engine, `Pim::store_identity` reports `edn:` stores, `offline:` EDN store files and EDN archives. It refuses a `ladybug:` store, an `offline:` directory and any other `offline:` file with `unsupported`. The entries for `prime` and the graph functions attach no owner, so `pim-app` refuses a `ladybug:` store they select with `unsupported`. The gate-command policy does not depend on the engine, and an `edn:` handle refuses gate commands by default in both builds. [Tests without the engine](../../crates/pim-embed/tests/no_engine.rs) · [Gate-command tests](../../crates/pim-embed/tests/gate_commands.rs)

This updates **Not yet possible** in the amendment above. A crate outside this workspace builds and runs an `edn:`-only consumer with no engine variables and no native engine; `scripts/check-edn-only-consumer.sh` checks it. A full-engine build outside the workspace needs the engine pin in that project's own `.cargo/config.toml`. In the check run on macOS arm64, a build without the pin failed with pim-ladybug's instruction, which appeared only after the `lbug` build script had already downloaded the mutable `latest` engine. Cargo does not order the two build scripts, so another build can differ. The instruction can appear before the download. The `lbug` build script can also fail first, for example when its download and its fallback source build both fail, and the build can then stop with `lbug`'s error before pim-ladybug's instruction appears. Registry publication still waits on versioned internal dependencies. [Crate README](../../crates/pim-embed/README.md#not-yet-possible)

## Amendment (2026-12-13): who executes gate commands (issue #96)

A gate is a node that holds back the work it blocks until its conditions pass. A `command` condition names a shell command, and it passes when that command exits with status 0. Executing it spawns a process on the host that runs PIM, so the program that opens a handle chooses who executes gate commands on that handle. The choice is a gate-command policy, set once per handle. [Policy](../../crates/pim-app/src/store.rs) · [Resolve handler](../../crates/pim-app/src/builtins/gate_resolve.rs) · [issue #96](https://github.com/dixson3/pim/issues/96)

| Policy | Who executes a gate command | How a front end selects it |
| :-- | :-- | :-- |
| Refuse | Nobody. No process is spawned | The default for every handle that sets no policy |
| Shell | `sh -c` (`cmd /C` on Windows) | The `pim` CLI always; `gateCommands: true` in Node, `gate_commands=True` in Python, `OpenOpts::gate_commands` in Rust |
| Runner | A `CommandRunner` that a Rust program supplies, which also receives the call's `cwd` argument | `OpenOpts::gate_runner`, Rust only. It takes precedence over `gate_commands` |

`pim resolve` behaves as it did before this amendment. Every other entry point now refuses unless its opener opts in: the Node and Python `Pim` handles, `pim_embed::Pim::open`, `Pim::open_global` with a `GlobalArgs` that sets no policy, a pim-app `Context` built from a default locator, and a document `Instance`. Each of these executed gate commands before. This is a behavior change for Node and Python callers and for Rust callers of these entry points. No document operation runs a gate command, so the `Instance` default changes nothing it does today.

**What the orchestrator sees.** The orchestrator agent, or the harness tool acting for it, calls `resolve` on a gate. On a refusing handle, the outcome depends on whether it asked to run commands:

- **`run` requested.** When at least one command condition would run, the call fails with code `unsupported` and PIM records nothing. The gate stays as it was. The error's `details` carry `reason: "gate_command_refused"`, the gate's id, its `alias` (`null` when it has none), and one `{condition, command, cwd}` entry for each command that would have run. `cwd` is the absolute path of the call's `cwd` argument, otherwise the process's working directory. When no command condition would run, the call proceeds as on any handle. Errors that came first before this amendment still come first: an unknown gate or condition, a node that is not a gate, a resolved gate, `run` with `reject`, and a `condition` that is not a command.
- **No `run`, nothing to report by hand.** Where the call would have run the pending commands, it checks the gate instead. A timer that has expired can still satisfy the gate, and PIM then closes it. The command conditions stay open, and the call returns them in `data.commands_not_run` with the same entries. PIM records no command result.

On a handle that executes, PIM records each command's result on the gate: a pass for exit status 0, otherwise a failure with the exit code and an excerpt of the output. It closes the gate when the conditions are satisfied. A supplied runner's reported outcome goes through the same recording, and the Rust tests show a passing outcome closing the gate and a failing one leaving it open.

**Where approval belongs.** The refusal is the point where a harness puts a human gate or a sandboxed executor. It can show the command text and directory to an operator, or send them to an executor it controls. A command condition cannot be reported by hand, because its exit code decides it. To record the outcome, the harness calls `resolve` with `run` on a handle that allows execution: a Node or Python handle opened with the option, or a Rust handle with a runner that performs the approved execution. [Rust tests](../../crates/pim-embed/tests/gate_commands.rs) · [Node tests](../../crates/pim-node/tests/gate-commands.test.cjs) · [Python tests](../../crates/pim-py/tests/test_verbs.py)

## Amendment (2026-12-13): typed results (issue #11)

An integrator who picks Node or Python gets the same result types for the stable operations. The type names the keys a result carries, which keys are always present and which values a key can take. Before this change Python declared every one of these results `dict[str, Any]`, and Node declared all of them `any` except `storeIdentity()` and `status()`. [Issue #11](https://github.com/dixson3/pim/issues/11)

| Operation family | Node type | Python type |
| :-- | :-- | :-- |
| node create, show, update, close, reopen, rm | `NodeResult` | `NodeResult` |
| node list | `NodeListResult` | `NodeListResult` |
| edge add, rm, list | `EdgeAddResult`, `EdgeRmResult`, `EdgeListResult` | the same names |
| label add and rm, comment | `PlainNodeResult` | `PlainNodeResult` |
| ref add, list, rm; the read session's ref show | `RefResult`; `RefRecord` | `RefResult`; `RefRecord` |
| `readiness` builtin and read-session query | `ReadinessResult` | `ReadinessResult` |
| store identity | `StoreIdentity`, one variant per backend | `StoreIdentity` |
| last receipt | `CommandReceipt \| null` | `CommandReceipt \| None` |
| last error | `ErrorNode \| null`, with `exitCode` | `ErrorPython \| None`, with `exit_code` |
| `status` | `StatusResult` | `StatusResult` |
| low-level store `apply`, `get`, `query` | `ApplyResult`, `NodeRecord \| null`, `NodeRecord[]` | unchanged pydantic models `ApplyReport`, `Node \| None`, `list[Node]` |

The node verbs return the node with `effective_status`, the status the bound app derives. Label and comment results return the plain node without it, so they have their own type. The read-session methods return the same types as the handle methods. `verb(name)` with one of the typed verb names and `builtin("readiness")` return the typed result through an overload. Every other name returns `any` or `dict[str, Any]`.

One committed schema defines every shape, [docs/contract/data.schema.json](../contract/data.schema.json). Each definition names the Rust function that builds the value. The schema's operation table maps each Node and Python method to its definition, and its untyped list names every other public method. [scripts/gen_result_types.py](../../scripts/gen_result_types.py) generates the Node declarations, which `napi build` puts at the top of `index.d.ts`, and the Python module `pim.shapes`. A test in each binding fails when a generated file is stale or a method names a different type than the table assigns.

The tests check the types against real output:

- The Python schema test runs every operation in the table on each backend its row names. The read-session rows name `edn:` only, and only read rows name `offline:`. It validates each result against the schema and fails on a key the schema does not list or a missing required key. [Schema test](../../crates/pim-py/tests/test_data_schema.py)
- The Node test checks the keys of one operation of each family on an `edn:` store, including `lastError()` after a failed call. The receipt and the Ladybug store-identity variant do not occur on `edn:`. The Python test covers them, and both bindings return the same pim-embed value for them. [Node test](../../crates/pim-node/tests/result-types.test.cjs)
- No test can produce two error-details variants, the typed command outcome (`command_status`) and `not_current` (`journal_head`). The lock-wait variant (`waited_ms`, issue #74) is checked against a real `db_busy` the schema test produces. Their definitions come from the code that builds them and have not been checked against output. The Ladybug store-identity variant with `backend: "offline"` also comes from the code only. An `offline:` open of a Ladybug authority backup returns it, and the tests open `offline:` only over an EDN store file and a Ladybug store directory.

The types are for the type checker. Both bindings still return plain JavaScript objects and Python dicts, and nothing validates a result at run time. A Python caller who wants a checked result passes it to pydantic: `pydantic.TypeAdapter(pim.NodeResult).validate_python(result)` refuses a key the schema does not list, at every level, and returns an equal dict. Node offers no validator.

The Python package now ships `py.typed`, so a type checker reads these annotations. Code that passes a result where `dict[str, Any]` is declared gets a report, because a `TypedDict` is not assignable to `dict[str, Any]`. Some keys are omitted when empty, such as a node's `labels`, `props`, `refs` and `comments`. Subscripting one of them without a check is reported, so read it with `.get()`. In Node, the methods that returned `any` now return interfaces. Reading a field the interface lacks is a compile error, and an open map's values, such as a node's `props`, are `unknown`, which TypeScript requires you to narrow before use. Nothing changes at run time. `examples/pi-durable-ext` is unaffected: it loads the addon through `createRequire` and a cast, so these types do not reach its type check.

The other results stay untyped:

- app, namespace, graph, guard, batch, compress and init results;
- process runs (`run`, `invoke`, `repeat`, `rounds`, ...) and the other builtins (`gate.resolve`, `gate.show`);
- `capabilities`, `prime`, `nativeIdentity` / `native_identity`, the documents (`doc` and Python's `doc_*`);
- the read session's mounts, guard and run queries, and its cursor, which Node types by hand.

[Issue #113](https://github.com/dixson3/pim/issues/113) tracks them. The capability manifest does not describe result shapes; a consumer reads them from the installed package's types.
