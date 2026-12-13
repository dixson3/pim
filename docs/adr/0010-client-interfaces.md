# 0010 — Client interfaces

The CLI, the Node addon and the Python extension call one Rust application runtime for store selection, namespace binding, graph operations and app commands. They reach it through one Rust client interface, `pim-embed` ([amendment below](#amendment-2026-12-13-pim-embed-the-shared-rust-client-interface-issue-90)). App-specific command names come from the selected spec. `pim --json prime` reports the active selection and command surface. With `--json` the CLI returns one envelope per command, `{schema_version, ok, data}` or `{schema_version, ok, error}`. [Runtime](../../crates/pim-app/) · [CLI](../../crates/pim-cli/)

Each binding has two tiers. The high-level `Pim` handle mirrors the CLI: it takes the same store locator and namespace, applies the bound app's rules and uses the same durable command handling. It returns the envelope's `data` and raises an error carrying the envelope's code. The caller passes the actor explicitly. The runtime never reads it from the environment, and only the CLI fills it in from `PIM_ACTOR` or the user name. [Node binding](../../crates/pim-node/README.md) · [Python binding](../../crates/pim-py/README.md)

The low-level store (`PimStore` in Node, `Store` in Python) is a raw path. It does not resolve a namespace binding or validate against an app, it accepts locator forms the CLI does not, and it always creates the store. Use it only where `--raw` would be acceptable on the CLI. It checks only the shape of its mutations and queries. [Raw store contract](#amendment-2026-12-12-raw-store-envelope-and-query-issues-47-and-86)

For an EDN store, ordinary high-level calls open the file per operation so idle clients leave it available to other readers and writers. Low-level EDN handles release their lock on `close()`. For a persistent Ladybug store, a binding starts the store owner executable bundled with it, after checking its manifest, digest and identity. The CLI starts its own `pim owner serve`. `pim owner` subcommands call the owner crate through `pim_embed::owner` and do not pass through the application runtime. [Store ownership](0006-store-selection-and-ownership.md)

An external executor claims work, performs its side effect and reports the outcome through the app: `claim` and `close` in the issue app, and `run claim`, `run complete` and `run fail` in the process app. There is one exception. `resolve --run` on a gate with a command condition runs that command itself.

**Coverage.** The live handles cover a subset of the CLI, and the two bindings differ. Python has helpers for mounts, invocations, review rounds, outcomes and result digests that Node lacks. Neither binding exposes `prime`, app import and export, namespace management, graph export and import, or owner operations. The parity scenario runs against the CLI and the Python `Pim` handle only. It does not exercise the low-level store. Closing these gaps is tracked in [issue #55](https://github.com/dixson3/pim/issues/55). The Rust interface `pim-embed` already has a function for each of these operations ([operation table](../../crates/pim-embed/README.md#operations)); the gaps are in the Node and Python methods.

## Amendment (2026-12-09): batch, prop filter and last-modified time

`pim batch` reads a JSON array of write operations from standard input or `--file` and applies them as one journal command. Each operation is `{verb, args, by}`. A verb is a generic write verb (`node create`, `node update`, `node close`, `node reopen`, `node rm`, `edge add`, `edge rm`, `label add`, `label rm`, `comment`, `ref add`, `ref rm`) or a template command of the app bound to the namespace. Operations run in order in one namespace, each seeing the writes before it. The first refusal rolls back the whole batch; the error keeps its code and its message names the operation. A success returns `count` and per-operation `results`. Both high-level bindings expose `batch`. [Batch](../../crates/pim-app/src/batch.rs) · [issue #64](https://github.com/dixson3/pim/issues/64)

`pim node list` accepts `--prop KEY=VALUE` and `--prop-str KEY=VALUE` (repeatable, all must match; `KEY=null` matches an unset prop). The low-level `query` on `PimStore` and `Store` accepts the same filter as `props: {key: value}`. The raw store amendment below gives its matching rules.

Node JSON carries `updated_at`: the wall-clock time, in unix milliseconds, of the latest event folded into the node ([issue #63](https://github.com/dixson3/pim/issues/63)).

## Amendment for committed EDN read sessions (issue #73)

An orchestrator can read a task, its evidence references and its review run at one journal head. Open a `ReadSession` on a high-level `Pim` handle that selects `edn:`. Use `read_session()` in Python or `readSession()` in Node. Each session exposes a `cursor` with `store_id` (the store UUID), `head` (the journal digest) and `seq` (the command sequence number). All namespaces share that cursor. [Python example](../../crates/pim-py/README.md#reading-one-committed-edn-view) · [Node example](../../crates/pim-node/README.md#repeatable-reads-from-an-edn-store)

The session supports node and reference list/show, graph mounts, completion guards, review rounds, invocations, run status, run-ready steps and app readiness. Pass `namespace` on a query to select another namespace for that call. Execute writes, gate commands and compression on the live handle. Opening a new session after a write picks up the new head. An existing session keeps its answers even if a writer compacts the store. Other backends, including `offline:`, return `unsupported` when asked to open a session. [Query dispatch](../../crates/pim-embed/src/verbs.rs) · [Capture and locking](0021-edn-file-stores.md#amendment-for-committed-read-sessions-issue-73)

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
- the store operations only the CLI exposes: `status`, `prime`, `graph export` and `graph import`, and the `pim owner` subcommands (`pim_embed::owner`);
- what the CLI does around a command (`pim_embed::front`):
  - its global options and project discovery;
  - store resolution and the environment actor default;
  - the bound app's commands, the envelopes and compress-on-close.

`pim-node` keeps only the code that converts JavaScript values to and from `pim-embed` calls (napi), plus a test owner binary. `pim-py` keeps the matching Python conversion code (pyo3). Neither binding depends on the other: `cargo tree -p pim-node` and `cargo tree -p pim-py` list `pim-embed` and `pim-core`, plus `pim-owner` for the Node test owner. `pim-cli` depends on `pim-embed` and not on `pim-app` or `pim-owner` (`cargo tree -p pim-cli -e normal --depth 1`).

**One function per operation.** Each operation has one function in `pim-embed`. It takes the argument struct the CLI parses, and it is the crate's only call into `pim-app` for that operation. The CLI command and the binding method both call it, so they cannot run different logic for the same command. A binding's JSON entry, such as `Pim::verb("node_create", ...)`, decodes its arguments into the same struct first. The [operation table](../../crates/pim-embed/README.md#operations) lists every CLI command and binding entry against its function, and the operations no binding exposes.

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

This updates **Not yet possible** in the amendment above. A crate outside this workspace builds and runs an `edn:`-only consumer with no engine variables and no native engine; `scripts/check-edn-only-consumer.sh` checks it. A full-engine build outside the workspace needs the engine pin in that project's own `.cargo/config.toml`. Without it, the build fails with pim-ladybug's instruction. In the check run on macOS arm64 the instruction appeared only after the `lbug` build script had already downloaded the mutable `latest` engine; Cargo does not order the two build scripts. Registry publication still waits on versioned internal dependencies. [Crate README](../../crates/pim-embed/README.md#not-yet-possible)
