# pim-node

An orchestrator agent running in Node.js can use `Pim` to find an eligible issue and claim it. The orchestrator sends the task, revision and review criteria to a worker agent or external tool, then records the report. Every call goes through [`pim-embed`](../pim-embed/README.md), the Rust client interface the CLI also runs through. `PimStore` provides low-level graph access outside the bound app’s rules. The binding uses napi-rs. [Client interfaces and command coverage](../../docs/adr/0010-client-interfaces.md) · [Offline documentation](../../docs/overview/index.html)

## Stores and the bundled owner

| locator | mode |
|---|---|
| `ladybug:DIR` (high-level `Pim`), or a directory path / `ladybug:DIR` (low-level store) | persistent LadybugDB store, always reached through its **per-store owner** process (private Unix socket, protocol v3). Several handles, processes and the CLI share one owner per store; each handle has its own writer replica and actor; reads are current (owner-coherent). |
| `ladybug-memory:` (`Pim`), `":memory:"` (low-level) | memory-only LadybugDB store owned by the handle; no owner, no durability. |
| `offline:PATH` (`Pim`) | read-only inspection of a graph export, live EDN store file or Ladybug store directory. |
| `edn:PATH` (`Pim`) | Each call opens the file for the duration of the operation. `Pim.open` accepts `sidecarLog`, `compressOnClose` and `lockTimeoutMs` ([Lock waits](#lock-waits-on-an-edn-store)). Use `pim.batch(ops)` for an atomic write and `pim.compress({log: 'inline'})` to compact the store. `lastCommand` stays empty. |

`Pim.open()` discovers the store from the process working directory. To create a missing store in a particular directory, use `Pim.open(undefined, undefined, { cwd, create: true })`. An empty store string also requests discovery.

An explicit URI takes precedence over the nearest `.pim/pim.json` store setting. Without either, new projects use `.pim/store.edn` outside Git or `<git-common-dir>/pim/store.edn` inside Git, shared by linked worktrees. An existing Ladybug `store` at the same location takes precedence even when `store.edn` also exists.

The capability manifest reports consumer contract version 3 and `compatible: [3]`.

The retired `git:` scheme is refused with `unsupported` before anything is opened or created; there is no fallback store.

**Owner distribution.** The installed package carries the
owner executable `pim-owner` and `pim-owner.manifest.json` (SHA-256 + reported identity) next to
its native library. Before opening a persistent store the binding locates that directory from
its own loaded library (never `PATH`, the environment or a caller argument) and verifies: the
platform is a supported owner target; the manifest identity equals the binding's (pim version,
owner protocol, pinned engine `release:LadybugDB/ladybug/v0.22.3` / storage 49, target); the
executable's SHA-256 equals the manifest's; and the executable's own `pim-owner identity` report
matches. Only then is it auto-started (when no live owner serves the store). A missing owner or
manifest fails with `owner_unavailable`; a different checksum, version, protocol or engine with
`owner_mismatch` (currently surfaced as `[internal_error] … pim owner [<code>] …`). Nothing is
created at the store path in either case. `nativeIdentity()` / `pim.native_identity()` report the
linked engine, the library path + SHA-256 and the bundled owner's verification.

**Packages.** `uv run --no-project scripts/ladybug-packages/package.py` builds the local npm
tarball, abi3 wheel and CLI tarball plus `platform-native-manifest.json` (nothing is published);
`bash scripts/check-ladybug-packages.sh` installs them into isolated environments and runs the
multi-client / multi-store / failure / lifecycle check. Supported: macOS arm64 (>= 14.0; OpenSSL
bundled and relinked to `@loader_path`) and Linux x86_64 glibc (system OpenSSL 3); other targets
are refused (`package.py` exit 3; npm `EBADPLATFORM`; wheel platform tag).

## `Pim`: the envelope mirror

```js
const { Pim } = require("@dixson3/pim-node");
const pim = Pim.open("ladybug:/tmp/pim-store", "work", { actor: "me", create: true });
// opts: {actor?, raw?, cwd?, replica?, create?, lockTimeoutMs?}; store "" = discover from cwd;
// also "ladybug-memory:", "edn:PATH", "offline:PATH"
pim.init("/tmp", "issue");                                    // writes /tmp/.pim/pim.json
// For a local EDN app definition, use pim.init("/tmp", "file:apps/my%20issue.edn").
const { node } = pim.nodeCreate({ kind: "task", "prop-str": ["title=hi"] });
pim.run("claim", { id: node.id }, "alice");                   // app verb: a [[commands]] row
pim.builtin("readiness", { explain: true });                  // registry builtin, as the spec enables it
pim.nodeList({ open: true, limit: 10 });
```

Every method returns the `data` object `pim --json` prints for the same call, and throws an
`Error` whose message is `[code] message` (e.g. `[not_found] ...`) on failure.

- **Generic verbs**, one camelCase method each (`VERBS` in `crates/pim-embed/src/verbs.rs`):
  `nodeCreate`, `nodeShow`, `nodeUpdate`, `nodeClose`, `nodeReopen`, `nodeRm`, `nodeList`,
  `edgeAdd`, `edgeRm`, `edgeList`, `labelAdd`, `labelRm`, `comment`, `refAdd`, `refList`,
  `appBind`, `appShow`, `namespaceList`, plus `init(dir, app, args?)`. Each takes one object
  whose keys are the CLI long names (`prop-str`, `to-namespace`, `add-label`) or the positional's
  id (`id`, `from`, `node`); repeatable flags are arrays, switches are **JSON booleans**, unknown
  keys are `[invalid_args]`.
- **`run(command, args?, by?, opts?)`** runs the bound app's `[[commands]]` row `command` (template or
  builtin row). **`builtin(id, args?, opts?)`** runs `readiness`, `gate.resolve` or `gate.show`
  honouring the bound spec's enablement and row `defaults`; disabled or unbound throws
  `[invalid_args]`, as the CLI does. Their `args` is `Record<string, string | boolean>`:
  booleans are coerced to `"true"` / `"false"`, absent = false (unless a row default pins it).
  `opts` is `{ lockTimeoutMs? }`, a lock wait for that call only ([Lock waits](#lock-waits-on-an-edn-store)).
- **`verb(name, args?, opts?)`** runs any generic verb by its snake_case name (`node_create`,
  `graph_mount`, ...); an unknown name is `[invalid_args]`. **`graphMount({ file, as?, by? })`**
  and **`graphMounts({ in? })`** mount a `:definition` document and list mounts. `namespace` is
  the namespace the handle was opened on, or `null`.
- **Process helpers** match the Python `Pim` methods of the same snake_case name: one positional
  argument, then one options object whose keys are the camelCase of the Python keywords.
  `runComplete(occurrence, { attempt, outputs?, result?, resultSha256?, by? })`,
  `runFail(occurrence, { attempt, reason?, resultSha256?, by? })`,
  `invoke(process, { owner, hook, ownerNamespace?, plan?, generation?, params?, digest?, retry?, expectAttempt?, by? })`,
  `runOutcome(run)`, `cancelRun(run, { reason?, by? }?)`,
  `repeat(process, { owner, hook, subject, ownerNamespace?, plan?, maxRounds?, independent?, params?, by? })`,
  `rounds(owner, { hook, ownerNamespace?, plan? })`, `invocations(owner, { ownerNamespace? }?)`
  and `invocationCaller(run)`. An unknown or mistyped option key is `[invalid_args]`. The module
  function `resultDigest(kind, outputs?, result?, reason?)` returns the digest to pass as
  `resultSha256`.
- `lastError()` returns `{ code, message, details, exitCode }` for the last failed call,
  including an argument the binding refused before reaching the store, and `null` after a
  success. Such a refusal also clears `lastCommand()`, as every call does.
- The handle re-resolves namespace and app per call, so `init` / `appBind` on an open handle
  take effect on the next call. `storeUri` is the envelope `store` field.
- **Store and app administration** on the handle: `appImport({ file, name?, by? })`,
  `appExport({ app, output? })`, `appList()`, `appUnbind({ ns, by? })`,
  `namespaceCreate({ ns, by? })`, `namespaceDefault({ ns?, by? }?)` and
  `refRm({ node, reference, by? })`, with the CLI's argument names. The CLI creates a missing
  store for `app import` and `namespace create` / `default`; open the handle with `create` instead.
- **Module functions** that open the store themselves: `status()`, `prime(opts?)`,
  `graphExport(fileDsn, opts?)`, `graphImport(fileDsn, opts?)` and `graphFork(fileDsn, opts?)`.
  `opts` is the CLI's global options by flag name plus `cwd`:
  `{ store?, namespace?, app?, replica?, raw?, 'sidecar-log'?, 'compress-on-close'?, 'lock-timeout-ms'?, actor?, cwd? }`;
  a `ladybug:` store starts the bundled owner as `Pim.open` does. As in the CLI, `'sidecar-log'`
  changes only `graphImport` and `graphFork` into an `edn:` store (the new store records
  `:log :sidecar`), and `'compress-on-close'` compresses the selected `edn:` store after a
  successful call. `status` and `prime` report this package's version. A
  failure throws an `Error` carrying `code`, `details` and `exitCode`, as `doc` does.
- **`storeIdentity()`** returns `{ backend, store_id, journal_id, head, seq }` for the open store
  and has no CLI command. On `edn:` `head` is the chain's hash string and `seq` the last committed
  command's number, as in `readSession().cursor`; on `ladybug:` and `ladybug-memory:` `head` is
  `{ sequence, id }`, as in `lastCommand()`. It writes nothing and, like every call, clears
  `lastCommand()`.
- CLI-only, no method: the `owner` subcommands.
- Two differences from Python remain. `runOutcome(run)` returns `null` when the run has no
  outcome, where Python `run_outcome` raises `KeyError`. `appList()`, `namespaceList()` and
  `status()` ignore extra arguments, where Python raises `TypeError`.

### Lock waits on an `edn:` store

An `edn:` store is guarded by a file lock. A call that finds it held by another process waits, then fails with `db_busy`. The wait applies to the whole call: a writing app command opens the store once to read its row and again to write, and both opens, plus the compression of `compressOnClose`, share one wait. An open that starts with no time left makes one attempt. Two cases fall outside it: after a gate command's child process ends, the handle may wait the full wait again to take the lock back, because the child's run time is not lock waiting; and compress-on-close gets what is left of the wait, at least one attempt, and stays a warning if it fails. No test exercises either case.

The wait in force for a call is, in order:

1. `opts.lockTimeoutMs` on `run`, `builtin`, `verb` or `readSession`, for that call only;
2. `lockTimeoutMs` in the `Pim.open` options, or `'lock-timeout-ms'` in a module function's options;
3. the `PIM_EDN_LOCK_TIMEOUT_MS` environment variable, read at each call;
4. 10 seconds.

Values are whole milliseconds; 0 means one attempt. A negative or fractional value throws `[invalid_args]`, and so does an unknown key in `opts`. The environment variable is read only when no option sets the wait, so an invalid value of it is `[invalid_args]` only then. A per-call bound does not change the handle's wait for later calls. The generic verb methods (`nodeList`, `graphMount`, ...) and the process helpers take no per-call bound; they use the handle's wait. On a store other than `edn:` the options are accepted and have no effect. The `lock-timeout-ms` argument of a `doc` operation is a different wait: the instance-file lock of a document, which fails with `lock_unavailable`.

When the wait runs out, `lastError()` (or the thrown error of a module function) has `code: 'db_busy'`, `exitCode: 5`, and `details: { waited_ms, lock_timeout_ms }`: the milliseconds this call actually waited, summed over its opens, and the wait in force. The message states the time waited. Every other `db_busy`, for example a busy owner, has no details. The details type is `ErrorDetailsLockWait`, a closed variant of `ErrorDetails` selected by the key `waited_ms`; check the key, then cast through `unknown`.

```js
const pim = Pim.open("edn:work.edn", "work", { lockTimeoutMs: 2000 });
try {
  pim.verb("node_list", {}, { lockTimeoutMs: 200 }); // this call waits at most 200 ms
} catch (e) {
  const { code, details } = pim.lastError();      // "db_busy", { waited_ms: 201, lock_timeout_ms: 200 }
}
pim.nodeList();                                      // back to the handle's 2000 ms
```

## Result types

The methods of the stable operation families return declared types, so TypeScript knows each result's keys. The values are the same plain objects as before; the types check nothing at run time.

```ts
import { Pim, type NodeResult } from "@dixson3/pim-node";

const pim = Pim.open("edn:work.edn", "work", { actor: "me", create: true });
const made: NodeResult = pim.nodeCreate({ kind: "task", "prop-str": ["title=hi"] });
made.node.effective_status;        // string: the node verbs add the app-derived status
pim.labelAdd({ id: made.node.id, label: "l" }).node.status;  // PlainNodeResult: no effective_status
const ready = pim.builtin("readiness", { explain: true });   // ReadinessResult, through an overload
const shown = pim.builtin("gate.show", { gate: "g" });       // any: gate.show is untyped
const err = pim.lastError();       // ErrorNode | null: { code, message, details, exitCode }
```

| Method | Result type |
| :-- | :-- |
| `nodeCreate`, `nodeShow`, `nodeUpdate`, `nodeClose`, `nodeReopen`, `nodeRm` | `NodeResult` |
| `nodeList` | `NodeListResult` |
| `edgeAdd`, `edgeRm`, `edgeList` | `EdgeAddResult`, `EdgeRmResult`, `EdgeListResult` |
| `labelAdd`, `labelRm`, `comment` | `PlainNodeResult` |
| `refAdd`, `refList`, `refRm` | `RefResult` |
| `verb(name)` for those verb names, `builtin("readiness")` | the same types; any other name returns `any` |
| `lastCommand()`, `lastError()` | `CommandReceipt \| null`, `ErrorNode \| null` |
| `storeIdentity()` | `StoreIdentity`: `StoreIdentityEdn`, `StoreIdentityLadybug` or `StoreIdentityOfflineJournal` |
| `status()` | `StatusResult` |
| `ReadSession` `nodeShow`, `nodeList`, `refList`, `refShow`, `readiness` | `NodeResult`, `NodeListResult`, `RefResult`, `RefRecord`, `ReadinessResult` |
| `PimStore` `apply`, `get`, `query` | `ApplyResult`, `NodeRecord \| null`, `NodeRecord[]` |

Keys that a result omits when empty, such as a node's `labels`, `props`, `refs` and `comments`, are optional. An open map, such as `props` or an error's `details`, has `unknown` values; narrow one before you use it. The `ErrorDetails*` interfaces describe the `details` variants. Because `details` is not a union of the variants, a key check does not narrow it. Check the discriminator key (`contract_code`, `reason === "gate_command_refused"`, `command_status` or `journal_head`), then cast, for example `details as ErrorDetailsContract`.

Every other method still returns `any`: `run`, the process-run helpers (`invoke`, `repeat`, `rounds`, ...), the other builtins, the app, namespace, graph and guard methods, `batch`, `compress`, `init`, `capabilities`, `prime`, `nativeIdentity` and `doc`. [Issue #113](https://github.com/dixson3/pim/issues/113) tracks them.

The types are generated from `docs/contract/data.schema.json` into `dts-header.d.ts`, which `napi build` puts at the top of `index.d.ts` (the `dtsHeaderFile` key in `package.json`). After a schema change, run from the repository root:

```sh
uv run scripts/gen_result_types.py typescript
npm --prefix crates/pim-node run build:debug
```

`npm test` first compiles `tests/types/results.ts` with `tsc` (`npm run test:types`). `tests/result-types.test.cjs` then checks that the header is current, that every method is typed from the schema's table or on its untyped list, and that one operation of each family on an `edn:` store returns exactly the keys its type lists.

## Gate commands

A gate can hold `command` conditions, which `gate.resolve` executes. A `Pim` executes them only when it is opened with `gateCommands: true`, which runs them with the shell (`sh -c`), as the `pim` CLI does. The default is `false`. Before this option existed, every `Pim` executed gate commands; now a handle opened without it never spawns one:

```js
const pim = Pim.open('edn:work.edn', 'work', { cwd, gateCommands: true });
```

On a handle without the option, `builtin('gate.resolve', ...)` and `run('resolve', ...)` behave as follows:

- With `run: true`, the call throws `[unsupported] ...` when at least one command condition would run. It writes nothing. The thrown error carries only the code and message; `lastError()` returns the details: `details.reason` is `'gate_command_refused'`, `details.gate` is the gate's id, `details.alias` is its alias or `null`, and `details.commands` lists `{condition, command, cwd}` for each command that would have run.
- Without `run`, when the call has nothing this actor can report by hand and a command condition is open, the call returns normally. This also applies when the gate has another approver's pending condition or a timer that has not expired. It re-checks the gate, so a timer can still close it, and the returned data has `commands_not_run`, with the same entries.

Earlier errors (an unknown gate or condition, a resolved gate, `run` with `reject`) are reported first, as before. A gate command runs in the process's working directory unless `gate.resolve` gets a `cwd` argument; the `cwd` option does not apply to it. A `ReadSession` has no `run` or `builtin` method, so it cannot reach `gate.resolve`.

## Repeatable reads from an EDN store

Use `pim.readSession()` on a live `edn:` handle when several queries must describe the same committed graph. PIM holds a shared lock while copying the main file and any sidecar, then releases it before replay. It answers every session query from that one graph. The cursor identifies the captured store (`store_id`), journal digest (`head`) and command sequence number (`seq`).

Run this example in an empty directory with the package installed. The live handle can write while `before` is open. Open another session to read the revised title.

```js
const { Pim } = require('@dixson3/pim-node');
const pim = Pim.open('edn:work.edn', 'work', { create: true });
const { node } = pim.nodeCreate({ kind: 'task', 'prop-str': ['title=Draft'] });
const before = pim.readSession();
pim.nodeUpdate({ id: node.id, 'set-str': ['title=Reviewed'] });
const after = pim.readSession();
console.log(before.nodeShow({ id: node.id }).node.props.title); // Draft
console.log(after.nodeShow({ id: node.id }).node.props.title);  // Reviewed
console.log(before.cursor.seq < after.cursor.seq);              // true
```

| Session method | Arguments |
|---|---|
| `nodeList`, `nodeShow` | Live node filters for `nodeList`, `{ id }` for `nodeShow` |
| `refList`, `refShow` | `{ node }` to list references, `{ node, reference }` to return one reference by ID |
| `graphMounts`, `guardShow` | Optional `{ in }` namespace filter for mounts, `{ id }` for the guard |
| `rounds`, `invocations` | `{ target, hook, plan? }` for rounds, `{ target }` for invocations. Both accept `"owner-namespace"`. |
| `runShow`, `runReady` | `{ target }` with a run ID |
| `readiness` | The bound app’s readiness options, such as `{ explain: true }` |

Every query accepts `namespace` in its argument object. For example, `before.nodeList({ namespace: 'reviews' })` reads another namespace at `before.cursor`. Use the live `Pim` handle for writes, gate execution and compression. Opening `offline:PATH` for inspection of a live EDN file can expose a command before its writer finishes syncing. [EDN capture semantics](../../docs/adr/0021-edn-file-stores.md#amendment-for-committed-read-sessions-issue-73)

## Removing a value from an EDN store

When a secret such as an API key ends up in a store, `pim.compress` can remove it while it rewrites the file. You name the text to remove, called a literal. PIM writes `[pim:redacted]` in place of every value that contains it. It also deletes the sidecar log, the `NAME-log.edn` file that a store opened with `sidecarLog` keeps its recent commands in. The package exports that marker text as the constant `REDACTION_MARKER`.

Run this example in an empty directory with the package installed. It writes the literal to a values file outside the store directory, one literal per line.

```js
const fs = require('node:fs');
const os = require('node:os');
const path = require('node:path');
const { Pim, REDACTION_MARKER } = require('@dixson3/pim-node');

const pim = Pim.open('edn:work.edn', 'work', { create: true });
const { node } = pim.nodeCreate({ kind: 'note', 'prop-str': ['body=the key is zq-example-key-1'] });

const values = path.join(fs.mkdtempSync(path.join(os.tmpdir(), 'values-')), 'values.txt');
fs.writeFileSync(values, 'zq-example-key-1\n');
const result = pim.compress({ 'redact-values-file': values });
fs.rmSync(path.dirname(values), { recursive: true });

console.log(result.redacted);                                              // 1
console.log(pim.nodeShow({ id: node.id }).node.props.body === REDACTION_MARKER); // true
console.log(fs.readFileSync('work.edn').includes('zq-example-key-1'));     // false
```

You can name literals in two ways. When you use both in one call, the literals of the array are numbered first. PIM resolves a relative file path against the handle's `cwd`.

| Argument | Value | Where the literal travels |
|---|---|---|
| `'redact-values-file'` | The path of a UTF-8 file with one literal per line | Only in the file. It stays out of the argument object and out of a command line. |
| `'redact-value'` | An array of strings | In the argument object your program builds |

PIM refuses an argument of the wrong type, such as a string where the array belongs, with `invalid_args`. The error does not quote the argument.

PIM replaces the whole value that contains the literal. A literal matches as exact, case-sensitive text, so a different spelling, encoding or split of the same secret stays in the store.

| Where the literal is | What `compress` does |
|---|---|
| A string or number inside a node prop value or an edge prop value, at any depth | Replaces the value |
| A comment body, a close reason or the target of an external reference | Replaces the value |
| A free-text result of a process run: an attempt's `outputs.NAME`, `result` and `reason`, a run's `outputs.NAME.value`, `outcome_reason`, `invocation.params` and `round_decision.reason`, and an occurrence's `definition.props.NAME` | Replaces the value |
| An ID, namespace, kind, node status, prop name, nested key, label, edge type, reference kind or role, actor or replica name, time or stamp, or any node of the `_config` namespace | Refuses |
| A prop of an element of a process definition in the store (kind `start-event`, `end-event`, `task` or `exclusive-gateway`), or the `outcome` or `pim-alias` prop of a sequence flow between two elements of that process. The digest PIM stores for a process definition covers these props. | Refuses |
| A value PIM reads back: the props `app`, `app_hash`, `status` and `assignee` on any node, the edge prop `pim-alias`, the outputs named `route`, `candidates` and `verdict`, an occurrence's `definition.props` named `result`, `outputs`, `outcomes`, `default`, `rework` and `repeat`, every other prop of a run, occurrence or attempt that the row above does not list, the `gate` prop of a node and each `gate_result:ID` prop except its `detail`, and the props `hook_seals`, `hook_generation` and `completion_guard` of a task or epic of the `issue` app | Refuses |
| A number PIM reads back, such as an attempt number or an output the process definition declares as a number or integer. When the records do not show the declared types, this covers every number in an attempt's `outputs` and `result` and in a run's `outputs`. | Refuses |
| A string that equals the full ID of a node, edge or reference in the store | Refuses |

A match in a protected position returns `invalid_args` and leaves the store file and its sidecar as they were. PIM refers to each literal by its number in the order you supplied it. For matches in record fields, the message identifies the node ID and field where it can show them without exposing the literal.

A refused call throws an `Error` whose message starts with `[invalid_args]`, and `pim.lastError()` returns the code `invalid_args` with that message.

A redacting call returns the fields of a plain `compress` and four more:

| Field | Meaning |
|---|---|
| `redacted` | The number of values PIM replaced |
| `matched` | For each literal, in the order given, the number of values replaced |
| `present_before` | For each literal, whether its text was in the store file or the sidecar before the rewrite |
| `positions` | One `{ node, field }` entry for each replaced value, such as `props.body` or `comments[0]` |

A `matched` count of `0` with `present_before` `true` is what an overwritten value gives: the literal was in history that the rewrite dropped.

A redaction has limits you need to plan around:

- PIM matches only the exact text. It does not find the secret in another encoding or split across two values.
- The rewrite drops history, as any compression does. A value that an earlier update overwrote is gone from the file afterwards, but it is not counted in `matched`.
- PIM rewrites the store file and removes its sidecar and temporary journal files left by interrupted writes. Earlier exports, backups, and copies of the file can still hold the value.
- PIM does not recompute IDs or stored digests. A node, edge or reference ID is a SHA-256 hash over the event that created it, including props given at creation. `result_sha256` on an attempt, `invocation.params_sha256` on a run and the digest PIM records when you mount a definition are hashes over content that may have held the value. Someone who can guess a short or predictable secret can test the guess against these hashes.
- Redaction covers `edn:` stores. It does not cover `ladybug:` stores: `compress` on one throws `[unsupported]`.

The binding tests run this redaction on a store with the value in a prop, two comments and a run attempt's outputs, then read the store, an export and a restored copy as bytes. They also cover the label refusal and a literal of the wrong type. The CLI tests in [`edn_redact_cli.rs`](../pim-cli/tests/edn_redact_cli.rs) and [`edn_redact_integrity_cli.rs`](../pim-cli/tests/edn_redact_integrity_cli.rs) exercise the other rows of the table through the same engine function.

## PIM EDN documents

```js
const { doc } = require("./pim.node");
const opts = { actor: "me", replica: "r1", cwd: "/work" };       // all optional
doc("instantiate", { definition: "plan.edn", out: "run.edn", "instance-id": "i1" }, opts);
doc("ready", { file: "run.edn" }, opts);                         // {ready: [...], frontier}
doc("claim", { file: "run.edn", alias: "research" }, opts);
doc("set", { file: "run.edn", alias: "decide", "set-str": ["owner=me"] }, opts);
doc("freeze", { file: "run.edn", db: "run.db" }, opts);
doc("ready", { file: "run.db", frozen: true }, opts);            // a frozen store
```

`doc(op, args?, opts?)` is a module function (no store handle) and returns the `data` object that
`pim --json doc <op>` prints. A failure throws an `Error` whose message is `[code] message`. The
error also carries `code` (the envelope code), `details` (the CLI envelope's `details`:
`document_code`, `rule`, `diagnostics` where applicable) and `exitCode`. On a refused document completion or failure, read `error.details.contract_code` for the settlement reason. [Controller recovery by reason](../../docs/adr/0020-consumer-contract.md)

| Operation | Positionals (keys) | Options (keys) |
| :-- | :-- | :-- |
| `validate` | `file` | |
| `instantiate` | `definition`, `out` | `instance-id`, `by` |
| `show` | `file`, `alias`? | `frozen` |
| `ready` | `file` | `frozen` |
| `claim`, `reopen` | `file`, `alias` | `by`, `expected-frontier`, `lock-timeout-ms`, `frozen` |
| `close` | `file`, `alias` | `reason`, `by`, `expected-frontier`, `lock-timeout-ms`, `frozen` |
| `set` | `file`, `alias` | `set[]`, `set-str[]`, `unset[]`, `add-label[]`, `rm-label[]`, `by`, `expected-frontier`, `lock-timeout-ms`, `frozen` |
| `update` | `file`, `definition` | `by`, `expected-frontier`, `lock-timeout-ms`, `frozen` |
| `edit` | `file`, `alias` | `set[]`, `set-str[]`, `unset[]`, `expected-sha256`, `lock-timeout-ms` |
| `export` | `file` | `definition` (bool), `out`, `frozen` |
| `format` | `file` | `out` |
| `freeze` | `file`, `db` | `lock-timeout-ms` |
| `restore` | `file`, `db` | |
| `app-compile` | `file` | |
| `app-export` | `file` | `out` |
| `run-start` | `file`, `process` | `by`, `expected-frontier`, `lock-timeout-ms`, `frozen` |
| `run-ready`, `run-show` | `file`, `run` | `frozen` |
| `run-claim` | `file`, `occurrence` | `by`, `expected-frontier`, `lock-timeout-ms`, `frozen` |
| `run-complete` | `file`, `occurrence` | `outputs`, `result`, `attempt`, `result-sha256`, `by`, `expected-frontier`, `lock-timeout-ms`, `frozen` |
| `run-fail` | `file`, `occurrence` | `reason`, `attempt`, `result-sha256`, `by`, `expected-frontier`, `lock-timeout-ms`, `frozen` |

Every operation also takes `app-file[]` (the CLI's global `--app-file`). `[]` marks a repeatable
option (a JSON array); `frozen` and `definition` on `export` are booleans; `lock-timeout-ms` is
a non-negative integer (or its string); everything else is a string; `null` = absent. Unknown keys
are `invalid_args` (never dropped), and so is `frozen` on an operation without a frozen form, as in
the CLI. **Paths, not bytes:** every document argument is a filesystem path, exactly where the CLI
reads or writes a file; a relative path resolves against the `cwd` option, else the process's
working directory, and returned paths come back as written (relative stays relative, as the CLI run
from `cwd` prints them). Options: `actor` (the CLI's `$PIM_ACTOR`), `replica` (`--replica`), `cwd`;
unknown option keys are `invalid_args`. Errors raised by clap itself (e.g. a non-numeric
`lock-timeout-ms`) keep clap's message, naming the argument, minus the usage lines. Their code and
exit code match the CLI, but the wording is not byte-identical.
The JSON args are parsed by the CLI's own clap definition and run through `doccmd::run`
(`crates/pim-embed/src/doc.rs`), so `data` and errors are the CLI's by construction; nothing launches a
process. Parity: `scripts/doc-parity.sh`.

**Process runs** use an instance of a definition under the shipped `process` app. `run-start`
takes a process alias; `run-ready` / `run-show` a run id (or unique prefix); `run-claim`,
`run-complete` and `run-fail` an occurrence id or `RUN:ELEMENT-ALIAS`. `outputs` (a JSON object;
`route` drives a downstream exclusive gateway) and `result` take JSON text as a string, or any
other JSON value, which is serialized. `run-ready` is process activation, never dependency
readiness (`ready`, which the `process` app does not enable). PIM records what the caller
reports; nothing runs an agent, command or check.

## `PimStore` low-level API

`PimStore` bypasses the app layer. Writes through it skip validation of runs, occurrences,
attempts and their links.

```js
const { PimStore } = require("@dixson3/pim-node"); // or require("./pim.node")
const store = PimStore.open("/path/pim-store");    // ":memory:" for in-memory; (path, replica?, namespace?)
const id = store.create("issue", { title: "hello" });
store.apply([{ target: id, by: "agent", op: { op: "label_add", label: "mem" } }]); // atomic batch
store.get(id);                                      // Node JSON | null
store.query({ kind: "issue", label: "mem" });       // Node JSON[]   ({kind,status,label,ids,props,limit})
store.query({ props: { priority: 2 } });            // nodes whose priority equals 2
```

Each mutation passed to `apply` has exactly the keys `op`, `target` and `by`. `target` is a
64-hex node id string and `by` is an actor string; omit either or pass `null` for the default.
Any other key, a non-string `target` or `by`, or a `target` that is not a node id is refused with
`[invalid_args]`. The message names the key and the mutation's position in the batch, for example
`[invalid_args] invalid arguments: mutation 1: unknown key "unknown" ...`. The whole batch is checked before
anything is written, so a refused batch leaves the store unchanged.

`query` accepts the keys `kind`, `status`, `label`, `ids`, `props` and `limit`, returns nodes in
id order and requires every given key to match. `null` means the key is absent. Any other key, a
non-string `kind`, `status` or `label`, and a negative or fractional `limit` are refused with
`[invalid_args]` naming the key. A caller that forwards arguments it did not build, as
`examples/pi-durable-ext` does for its query tool, now receives `[invalid_args]` for an unknown key
or a negative or fractional `limit` that was ignored before. Every listed `props` entry must equal
the stored property by JSON equality with no coercion, so `{ n: 1 }` does not match the text `"1"`.
`{ k: null }` matches a node whose `k` is unset or null. A JavaScript integer above 2^32-1 reaches
the store as a float, so it does not equal the same integer stored through Python or the CLI.
[Raw store contract](../../docs/adr/0010-client-interfaces.md#amendment-2026-12-12-raw-store-envelope-and-query-issues-47-and-86)

Errors are thrown as JS `Error`s whose message starts with pim's stable code, e.g.
`[invalid_args] invalid arguments: mutation requires a target`.

## Design

- **JSON across the boundary.** Every value is `serde_json::Value` <-> JS object (napi `serde-json`
  feature). The wire shapes (mutation `{target?, by?, op}` with pim-core's `"op"`-tagged `Op`, apply
  report `{created, iotas}`, Node JSON, query object) are defined once in the `pim-embed` crate (`Facade`)
  and reused by the Python binding (`pim-py` depends on `pim-embed` directly,
  not on this crate). `edge_add` / `ref_add` may omit the store-derived `id` / `from`. The `Pim`
  class's logic is the binding-neutral `pim_embed::Pim` (`crates/pim-embed/src/verbs.rs`), also shared with
  `pim-py`; `src/binding.rs` only adds the `#[napi]` glue and the error mapping.
- **Features.** The default `napi` feature builds the addon. The `dyn-symbols` feature resolves
  N-API symbols at load time, so Rust tests can link the `#[napi]` glue.
- **Build.** The crate produces a `cdylib` and an `rlib`. `build.rs` calls `napi_build::setup()`.
- **Test.** `tests/roundtrip.rs` drives `PimStore` (the `#[napi]` class, called as plain Rust) on
  a `:memory:` store: create, apply, get and query, `edge_add`, batch atomicity, and the envelope
  refusals with an `edn:` byte check. The `tests/*.test.cjs` files load the built addon and cover
  `Pim`, read sessions, discovery, the envelope and `query`. `examples/pi-durable-ext` also
  exercises the addon (vitest, real pi-durable `Harness`).

## Building and testing

Run from the repository root. `npm ci` needs network access; the build writes `pim.node` into
`crates/pim-node`, where the tests load it. `npm test` needs `uv` on `PATH`, because
`tests/result-types.test.cjs` runs the type generator's `--check` with `uv run`.

```sh
cargo test -p pim-node                      # Rust tests, no addon needed
npm --prefix crates/pim-node ci
npm --prefix crates/pim-node run build:debug  # or `run build` for a release addon
npm --prefix crates/pim-node test         # tsc type check, then every tests/*.cjs file
```
