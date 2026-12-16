# pim-py

An orchestrator agent running in Python can use `Pim` to mount a reusable review procedure and invoke it for an issue. It claims a ready step, sends the reviewer agent the exact revision and criteria, and records the report for that attempt. Every call goes through [`pim-embed`](../pim-embed/README.md), the Rust client interface the CLI also runs through. On restart it can look up the issue's bound run and resume. `Store` provides low-level graph access outside the bound app’s rules. The binding uses PyO3 and maturin, with Pydantic v2 models generated from pim-core’s JSON schema. [Client interfaces and command coverage](../../docs/adr/0010-client-interfaces.md) · [Offline documentation](../../docs/overview/index.html)

## Stores and the bundled owner

| locator | mode |
|---|---|
| `ladybug:DIR` (high-level `Pim`), or a directory path / `ladybug:DIR` (low-level store) | persistent LadybugDB store, always reached through its **per-store owner** process (private Unix socket, protocol v3). Several handles, processes and the CLI share one owner per store; each handle has its own writer replica and actor; reads are current (owner-coherent). |
| `ladybug-memory:` (`Pim`), `":memory:"` (low-level) | memory-only LadybugDB store owned by the handle; no owner, no durability. |
| `offline:PATH` (`Pim`) | read-only inspection of a graph export, live EDN store file or Ladybug store directory. |
| `edn:PATH` (`Pim`) | Each call opens the file for the duration of the operation. `Pim(...)` accepts `sidecar_log`, `compress_on_close` and `lock_timeout_ms` ([Lock waits](#lock-waits-on-an-edn-store)). Use `client.batch(ops)` for an atomic write and `client.compress(log="inline")` to compact the store. `last_command` stays empty. |

`Pim()` discovers the store from the process working directory. To create a missing store in a particular directory, use `Pim(cwd=project, create=True)`. An empty store string also requests discovery.

An explicit URI takes precedence over the nearest `.pim/pim.json` store setting. Without either, new projects use `.pim/store.edn` outside Git or `<git-common-dir>/pim/store.edn` inside Git, shared by linked worktrees. An existing Ladybug `store` at the same location takes precedence even when `store.edn` also exists.

`pim.require_contract()` checks consumer contract version 3. The manifest reports `compatible: [3]`.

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
created at the store path in either case. `pim.native_identity()` / Node `nativeIdentity()` report the
linked engine, the library path + SHA-256 and the bundled owner's verification.

**Packages.** `uv run --no-project scripts/ladybug-packages/package.py` builds the local npm
tarball, abi3 wheel and CLI tarball plus `platform-native-manifest.json` (nothing is published);
`bash scripts/check-ladybug-packages.sh` installs them into isolated environments and runs the
multi-client / multi-store / failure / lifecycle check. Supported: macOS arm64 (>= 14.0; OpenSSL
bundled and relinked to `@loader_path`) and Linux x86_64 glibc (system OpenSSL 3); other targets
are refused (`package.py` exit 3; npm `EBADPLATFORM`; wheel platform tag).

## `Store` low-level API

`Store` bypasses the app layer. Writes through it skip validation of runs, occurrences,
attempts and their links.

```python
from pim import Store
store = Store("/tmp/pim-store")                    # Store() = in-memory
nid = store.create("issue", {"title": "hello"})
store.apply([{"target": nid, "op": {"op": "label_add", "label": "mem"}}])   # atomic batch
node = store.get(nid)                              # pim.models.Node (pydantic v2) | None
store.query(kind="issue", label="mem")             # list[Node]
store.query(kind="issue", props={"priority": 2})   # nodes whose priority equals 2
```

Each mutation passed to `apply` has exactly the keys `op`, `target` and `by`. `target` is a 64-hex node id string and `by` is an actor string; omit either or pass `None` for the default. Any other key, a non-string `target` or `by`, or a `target` that is not a node id raises `ValueError` with the `[invalid_args]` prefix. The message names the key and the mutation's zero-based position in the batch, for example `mutation 1: unknown key "unknown"`. The whole batch is checked before anything is written, so a refused batch leaves the store unchanged.

`query` returns nodes in id order and every given filter must match. Every listed `props` entry must equal the stored property by JSON equality with no coercion, so `{"n": 1}` does not match the text `"1"`. `{"k": None}` matches a node whose `k` is unset or null. The wrapper sends the filter to the store through `json.dumps`. Property names must be strings: `json.dumps` turns an int, float, bool or `None` key into a string, so `{1: 2}` filters on the property `"1"`. A value that `json.dumps` cannot serialise raises `TypeError` before the query runs. A malformed filter, such as a JSON-serialisable `props` that is not a mapping, raises `ValueError` with the `[invalid_args]` prefix. [Raw store contract](../../docs/adr/0010-client-interfaces.md#amendment-2026-12-12-raw-store-envelope-and-query-issues-47-and-86)

## `Pim` app commands

```python
from pim import Pim, PimError
pim = Pim("ladybug:/tmp/pim-store", "work", actor="me", create=True)  # or "ladybug-memory:", "edn:PATH"; "" = discover
pim.init("/tmp", "issue")                                          # writes /tmp/.pim/pim.json
# For a local EDN app definition, use pim.init("/tmp", "file:apps/my%20issue.edn").
node = pim.node_create({"kind": "task", "prop-str": ["title=hi"]})["node"]
pim.run("claim", {"id": node["id"]}, by="alice")                    # app verb: a [[commands]] row
pim.builtin("readiness", {"explain": True})                         # registry builtin
pim.node_list(open=True, limit=10)                                  # kwargs: prop_str= -> "prop-str"
```

`Pim(store, namespace=None, *, actor=None, raw=False, cwd=None, replica=None, create=False,
sidecar_log=False, compress_on_close=False, gate_commands=False, lock_timeout_ms=None)` opens a store through
`pim-embed`. Every method returns the `data` dict `pim --json` prints for the same call; errors
raise `pim.PimError(code, message)`.

- **Generic verbs**, one snake_case method each (`pim.VERBS`): `node_create`, `node_show`,
  `node_update`, `node_close`, `node_reopen`, `node_rm`, `node_list`, `edge_add`, `edge_rm`,
  `edge_list`, `label_add`, `label_rm`, `comment`, `ref_add`, `ref_list`, `app_bind`, `app_show`,
  `namespace_list`, plus `init(dir, app, *, force=False, by=None)` and `verb(name, args)`. Args are
  one dict whose keys are the CLI long names (`prop-str`, `to-namespace`) or the positional's id
  (`id`, `from`, `node`); repeatable flags are lists, switches are Python **bools**, unknown keys
  raise `PimError("invalid_args", ...)`.
- **`run(command, args=None, by=None, *, lock_timeout_ms=None)`** runs the bound app's `[[commands]]` row `command`.
  **`builtin(id, args=None, *, lock_timeout_ms=None)`** runs `readiness`, `gate.resolve` or `gate.show` honouring the bound
  spec's enablement and row `defaults`; disabled or unbound raises `invalid_args`, as the CLI
  does. Their `args` map is `str -> str | bool`: bools are coerced to `"true"` / `"false"`,
  absent = false (unless a row default pins it). `lock_timeout_ms` here and on
  `verb(name, args, *, lock_timeout_ms=None, **kwargs)` and `read_session(*, lock_timeout_ms=None)`
  is a lock wait for that call only ([Lock waits](#lock-waits-on-an-edn-store)).
- The handle re-resolves namespace and app per call, so `init` / `app_bind` on an open handle take
  effect on the next call.
- **Store and app administration** on the handle: `app_import`, `app_export`, `app_list`,
  `app_unbind`, `namespace_create`, `namespace_default` and `ref_rm`, taking the CLI's argument
  names as a dict or keyword arguments (`app_import(file="app.toml")`). The CLI creates a missing
  store for `app import` and `namespace create` / `default`; open the handle with `create=True`
  instead.
- **Module functions** that open the store themselves: `status()`, `prime(...)`,
  `graph_export(file_dsn, ...)`, `graph_import(file_dsn, ...)` and `graph_fork(file_dsn, ...)`,
  with the CLI's global options as keywords (`store`, `namespace`, `app`, `replica`, `raw`,
  `sidecar_log`, `compress_on_close`, `lock_timeout_ms`, `actor`, `cwd`). A `ladybug:` store starts the bundled
  owner as `Pim` does. As in the CLI, `sidecar_log` changes only `graph_import` and `graph_fork`
  into an `edn:` store (the new store records `:log :sidecar`), and `compress_on_close`
  compresses the selected `edn:` store after a successful call. `status` and `prime`
  report this package's version. Failures raise `PimError`.
- **`last_error()`** returns `{"code", "message", "details", "exit_code"}` for the handle's last
  failed call, or None after a success; the call still raises `PimError`. An argument the
  binding refuses before the call is recorded too and clears `last_command()`, as every call
  does. A Python type error raised before the call, such as a value `json.dumps` cannot serialize
  or a missing keyword argument, is a `TypeError`: it changes neither `last_error()` nor
  `last_command()`.
- **`store_identity()`** returns `backend`, `store_id`, `journal_id`, `head` and `seq` for the open
  store and has no CLI command. On `edn:` `head` is the chain's hash string and `seq` the last
  committed command's number, as in `read_session().cursor`; on `ladybug:` and `ladybug-memory:`
  `head` is `{"sequence", "id"}`, as in `last_command()`. It writes nothing and, like every call,
  clears `last_command()`.
- CLI-only, no method: the `owner` subcommands.

### Lock waits on an `edn:` store

An `edn:` store is guarded by a file lock. A call that finds it held by another process waits, then raises `PimError` with code `db_busy`. The wait applies to the whole call: a writing app command opens the store once to read its row and again to write, and both opens, plus the compression of `compress_on_close`, share one wait. An open that starts with no time left makes one attempt. Two cases fall outside it: after a gate command's child process ends, the handle may wait the full wait again to take the lock back, because the child's run time is not lock waiting; and compress-on-close gets what is left of the wait, at least one attempt, and stays a warning if it fails. No test exercises either case.

The wait in force for a call is, in order:

1. the keyword `lock_timeout_ms` of `run`, `builtin`, `verb` or `read_session`, for that call only;
2. `lock_timeout_ms` of `Pim(...)`, or of a module function (`prime`, `graph_export`, `graph_import`, `graph_fork`);
3. the `PIM_EDN_LOCK_TIMEOUT_MS` environment variable, read at each call;
4. 10 seconds.

Values are whole milliseconds as an `int`; 0 means one attempt. A negative value, a `float`, a `bool` or a string raises `PimError("invalid_args")`. The environment variable is read only when no option sets the wait, so an invalid value of it is `invalid_args` only then. A per-call bound does not change the handle's wait for later calls. `verb` takes `lock_timeout_ms` out before it merges the other keywords into the verb's arguments; no verb has an argument of that name. The convenience verb methods (`node_list`, `graph_mount`, ...) and the process helpers take no per-call bound and use the handle's wait: on them every keyword is still a verb argument, so `pim.node_list(lock_timeout_ms=200)` is `invalid_args`, as before. On a store other than `edn:` the option is accepted and has no effect. The `lock-timeout-ms` argument of a document operation (`doc`, `doc_set`, ...) is a different wait: the instance-file lock of a document, which fails with `lock_unavailable`.

When the wait runs out, the `PimError` has `exit_code` 5 and `details` `{"waited_ms": N, "lock_timeout_ms": M}`: the milliseconds this call actually waited, summed over its opens, and the wait in force. The message states the time waited. Every other `db_busy`, for example a busy owner, has empty details. The type is `pim.ErrorDetailsLockWait`.

```python
from pim import Pim, PimError

client = Pim("edn:work.edn", "work", create=True, lock_timeout_ms=2000)
try:
    client.verb("node_list", lock_timeout_ms=200)   # this call waits at most 200 ms
except PimError as e:
    if e.code == "db_busy" and "waited_ms" in e.details:
        print(e.details["waited_ms"], e.details["lock_timeout_ms"])
client.node_list()                                  # back to the handle's 2000 ms
```

## Gate commands

A gate can hold `command` conditions, which `gate.resolve` executes. A `Pim` executes them only when it is constructed with `gate_commands=True`, which runs them with the shell (`sh -c`), as the `pim` CLI does. The default is `False`. Before this option existed, every `Pim` executed gate commands; now a handle constructed without it never spawns one:

```python
client = Pim("edn:work.edn", "work", cwd=cwd, gate_commands=True)
```

On a handle without the option, `builtin("gate.resolve", ...)` and `run("resolve", ...)` behave as follows:

- With `run=True`, the call raises `PimError` with code `unsupported` when at least one command condition would run. It writes nothing. `err.details["reason"]` is `"gate_command_refused"`, `err.details["gate"]` is the gate's id, `err.details["alias"]` is its alias or `None`, and `err.details["commands"]` lists `{"condition", "command", "cwd"}` for each command that would have run.
- Without `run`, when the call has nothing this actor can report by hand and a command condition is open, the call returns normally. This also applies when the gate has another approver's pending condition or a timer that has not expired. It re-checks the gate, so a timer can still close it, and the returned data has `commands_not_run`, with the same entries.

Earlier errors (an unknown gate or condition, a resolved gate, `run` with `reject`) are reported first, as before. A gate command runs in the process's working directory unless `gate.resolve` gets a `cwd` argument; the `cwd` option does not apply to it. An unknown keyword argument is a `TypeError`. A `ReadSession` has no `run` or `builtin` method, so it cannot reach `gate.resolve`.

## Reading one committed EDN view

Use `read_session()` on a live `edn:` handle when several decisions depend on the same store state. PIM holds a shared lock only while copying the main file and any sidecar. It releases the lock before replay and answers every session query from that one graph. The `cursor` gives the store UUID (`store_id`), journal digest (`head`) and command sequence number (`seq`).

Run this example in an empty directory. The live handle can write while `view` is open. Open another session to read the new task.

```python
from pim import Pim

writer = Pim("edn:work.edn", "work", create=True)
writer.node_create(kind="task")
view = writer.read_session()
count = view.node_list()["count"]
writer.node_create(kind="task")
assert view.node_list()["count"] == count

latest = writer.read_session()
assert latest.cursor["seq"] > view.cursor["seq"]
assert latest.node_list()["count"] == count + 1
```

The session provides `node_list`, `node_show`, `ref_list`, `ref_show`, `graph_mounts`, `guard_show`, `rounds`, `invocations`, `run_show`, `run_ready`, and `readiness`. Use `namespace=` on any of these methods to read another namespace at the same cursor. Use the live `Pim` handle for writes, gate execution and compression. `Pim("offline:PATH")` also supports inspection, but reading a live EDN file that way can see a command before its writer finishes syncing. [EDN capture semantics](../../docs/adr/0021-edn-file-stores.md#amendment-for-committed-read-sessions-issue-73)

## Removing a value from an EDN store

When a secret such as an API key ends up in a store, `client.compress` can remove it while it rewrites the file. You name the text to remove, called a literal. PIM writes `[pim:redacted]` in place of every value that contains it. It also deletes the sidecar log, the `NAME-log.edn` file that a store opened with `sidecar_log` keeps its recent commands in. The package exports that marker text as the constant `pim.REDACTION_MARKER`.

Run this example in an empty directory with the package installed. It writes the literal to a values file outside the store directory, one literal per line.

```python
import tempfile
from pathlib import Path

from pim import REDACTION_MARKER, Pim

client = Pim("edn:work.edn", "work", create=True)
node = client.node_create({"kind": "note", "prop-str": ["body=the key is zq-example-key-1"]})["node"]

with tempfile.TemporaryDirectory() as outside:
    values = Path(outside) / "values.txt"
    values.write_text("zq-example-key-1\n")
    result = client.compress(redact_values_file=values)

print(result["redacted"])                                                    # 1
print(client.node_show(id=node["id"])["node"]["props"]["body"] == REDACTION_MARKER)  # True
print(b"zq-example-key-1" in Path("work.edn").read_bytes())                  # False
```

You can name literals in two ways, both keyword-only. When you use both in one call, the literals of the list are numbered first. PIM resolves a relative file path against the handle's `cwd`.

| Argument | Value | Where the literal travels |
|---|---|---|
| `redact_values_file` | The path of a UTF-8 file with one literal per line | Only in the file. It stays out of your program's arguments and out of a command line. |
| `redact_value` | A list of strings | In the list your program builds |

PIM refuses an argument of the wrong type, such as a string where the list belongs, with `PimError` and the code `invalid_args`. The error does not quote the argument.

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

A refused call raises `PimError` with `code == "invalid_args"`, and `client.last_error()` returns the same code and message.

A redacting call returns the fields of a plain `compress` and four more:

| Field | Meaning |
|---|---|
| `redacted` | The number of values PIM replaced |
| `matched` | For each literal, in the order given, the number of values replaced |
| `present_before` | For each literal, whether its text was in the store file or the sidecar before the rewrite |
| `positions` | One `{"node": ..., "field": ...}` entry for each replaced value, such as `props.body` or `comments[0]` |

A `matched` count of `0` with `present_before` `True` is what an overwritten value gives: the literal was in history that the rewrite dropped.

A redaction has limits you need to plan around:

- PIM matches only the exact text. It does not find the secret in another encoding or split across two values.
- The rewrite drops history, as any compression does. A value that an earlier update overwrote is gone from the file afterwards, but it is not counted in `matched`.
- PIM rewrites the store file and removes its sidecar and temporary journal files left by interrupted writes. Earlier exports, backups, and copies of the file can still hold the value.
- PIM does not recompute IDs or stored digests. A node, edge or reference ID is a SHA-256 hash over the event that created it, including props given at creation. `result_sha256` on an attempt, `invocation.params_sha256` on a run and the digest PIM records when you mount a definition are hashes over content that may have held the value. Someone who can guess a short or predictable secret can test the guess against these hashes.
- Redaction covers `edn:` stores. It does not cover `ladybug:` stores: `compress` on one raises `PimError` with the code `unsupported`.

The binding tests run this redaction on a store with the value in a prop, two comments and a run attempt's outputs, then read the store, an export and a restored copy as bytes. They also cover the label refusal and a literal of the wrong type. The CLI tests in [`edn_redact_cli.rs`](../pim-cli/tests/edn_redact_cli.rs) and [`edn_redact_integrity_cli.rs`](../pim-cli/tests/edn_redact_integrity_cli.rs) exercise the other rows of the table through the same engine function.

## Settling a worker attempt

Keep the occurrence, the attempt ID returned by the claim, and the submitted payload together. After a lost acknowledgement, the controller can replay the same submission. A controller that uses structured refusal reasons can require the capability before dispatch. This example surfaces a superseded assignment to the caller and preserves other errors for their handlers. [Recovery for every refusal code](../../docs/adr/0020-consumer-contract.md)

```python
import pim

pim.require_contract(3, ["attempt_identity@2"])

def submit_review(client, occurrence, attempt, outputs):
    try:
        return client.run_complete(occurrence, attempt=attempt, outputs=outputs)
    except pim.PimError as exc:
        if exc.details.get("contract_code") == "stale_attempt":
            raise RuntimeError(f"Review attempt {attempt} has closed") from exc
        raise
```

## PIM EDN documents

```python
import pim
o = {"actor": "me", "replica": "r1"}                   # also cwd=; all optional
pim.doc_instantiate("plan.edn", "run.edn", instance_id="i1", **o)
pim.doc_ready("run.edn")                               # {"ready": [...], "frontier": ...}
pim.doc_claim("run.edn", "research", **o)
pim.doc_set("run.edn", "decide", set_str=["owner=me"], **o)
pim.doc_freeze("run.edn", "run.db")
pim.doc_ready("run.db", frozen=True)                   # a frozen store
pim.doc("show", {"file": "run.edn", "alias": "decide"})  # the generic form
```

`pim.doc(op, args=None, /, *, actor=None, replica=None, cwd=None, **kwargs)` is a module function
(no store handle), with one wrapper per operation: `doc_validate`, `doc_instantiate`,
`doc_show`, `doc_ready`, `doc_claim`, `doc_close`, `doc_reopen`, `doc_set`, `doc_update`,
`doc_edit`, `doc_export`, `doc_format`, `doc_freeze`, `doc_restore`, `doc_app_compile`, `doc_app_export`, and
the process-run wrappers `doc_run_start`, `doc_run_ready`, `doc_run_show`, `doc_run_claim`,
`doc_run_complete` (`outputs=` mapping, `result=` any JSON value) and `doc_run_fail`.
Each returns the `data` dict that `pim --json doc <op>` prints, as a plain dict; no pydantic
model is generated for document shapes, and they have no result type (the typed shapes are in
[Result types](#result-types)). Keyword arguments are merged into the arguments with `_` changed to `-` (a key given both ways is
`invalid_args`),
and `os.PathLike` values become strings. A failure raises `PimError(code, message, details, exit_code)`,
where `details` is the CLI envelope's `details` and can include `document_code`, `rule`, `diagnostics` and the attempt settlement reason `contract_code`.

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
option (a list); `frozen` and `definition` on `export` are bools; `lock-timeout-ms` is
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

## Result types

The `Pim` and `ReadSession` methods and the module functions return plain dicts, the `data`
of the CLI's `--json` envelope. For the stable families they are annotated with `TypedDict`s
from `pim.shapes`, exported from `pim`, so a type checker knows each result's keys. The package
ships `py.typed`.

| Call | Result type |
| :-- | :-- |
| `node_create`, `node_show`, `node_update`, `node_close`, `node_reopen`, `node_rm` | `NodeResult` (the node with `effective_status`) |
| `node_list` | `NodeListResult` |
| `edge_add`, `edge_rm`, `edge_list` | `EdgeAddResult`, `EdgeRmResult`, `EdgeListResult` |
| `label_add`, `label_rm`, `comment` | `PlainNodeResult` (the node without `effective_status`) |
| `ref_add`, `ref_list`, `ref_rm` | `RefResult` |
| `verb(name)` for those names, `builtin("readiness")` | the same types, through `@overload`; any other name returns `dict[str, Any]` |
| `last_command()` | `CommandReceipt \| None` |
| `last_error()` | `ErrorPython \| None` (`code`, `message`, `details`, `exit_code`) |
| `store_identity()` | `StoreIdentity`: `StoreIdentityEdn`, `StoreIdentityLadybug` or `StoreIdentityOfflineJournal` |
| `status()` | `StatusResult` |
| `ReadSession.node_show`, `node_list`, `ref_list`, `ref_show`, `readiness` | `NodeResult`, `NodeListResult`, `RefResult`, `RefRecord`, `ReadinessResult` |

Every other method still returns `dict[str, Any]`: `run`, the process-run helpers (`invoke`,
`repeat`, `rounds`, ...), the other builtins, the app, namespace, graph and guard methods, `batch`,
`compress`, `init`, `capabilities`, `prime`, `native_identity`, `doc` and the `doc_*` wrappers.
[Issue #113](https://github.com/dixson3/pim/issues/113) tracks those shapes. The low-level `Store`
keeps returning the pydantic models `ApplyReport` and `Node`.
`PimError.details` stays `dict[str, Any]`. To read one of its variants, check the
discriminator key, then cast:
`ErrorDetailsContract` (`contract_code`), `ErrorDetailsGateCommandRefused`
(`reason == "gate_command_refused"`), `ErrorDetailsCommandOutcome` (`command_status`),
`ErrorDetailsNotCurrent` (`journal_head`), `ErrorDetailsLockWait` (`waited_ms`) or `ErrorDetailsEmpty`.

```python
from typing import cast
import pim
from pydantic import TypeAdapter

p = pim.Pim("edn:work.edn", "work", create=True)
made = p.node_create({"kind": "task"})          # NodeResult: made["node"]["effective_status"]
node = TypeAdapter(pim.NodeResult).validate_python(made)  # validated; still a dict
try:
    p.builtin("gate.resolve", {"gate": "abc", "run": True})
except pim.PimError as e:
    if e.details.get("reason") == "gate_command_refused":
        refused = cast(pim.ErrorDetailsGateCommandRefused, e.details)
```

**Validation without a change of return type:** `pydantic.TypeAdapter(pim.NodeResult).validate_python(result)`
checks a result against its type and returns it unchanged. Each generated `TypedDict` sets
`__pydantic_config__` (`extra` "forbid"), so a key the schema does not list is refused at every
level. The open maps (node and edge `props`, error `details`) and `ErrorDetailsContract` accept
any keys. `tests/test_shapes_validation.py` runs this on `edn:` and `ladybug-memory:` stores.

The types are generated from `docs/contract/data.schema.json`, which also drives the Node
typings. Regenerate them with `uv run scripts/gen_result_types.py python`;
`tests/test_result_types.py` fails when `python/pim/shapes.py` is stale or an annotation names
another type than the schema's operation table. The strict type check runs outside pytest,
because its first run downloads pyright:

```sh
uv run crates/pim-py/scripts/check_types.py
```

It checks `tests/typecheck/typed_sample.py` (no error) and `tests/typecheck/wrong_key_sample.py`
(an error on each marked line) with pyright in strict mode.

## Errors

Errors: `pim.PimError` has `.code` / `.message` / `.details` (structured fields when available, otherwise `{}`) / `.exit_code` (the CLI's exit code) and `str()` = `[<code>] message` (codes =
pim-core `Error::code`); the low-level `Store` raises `ValueError("[invalid_args] ...")` for bad
input / app-spec violations, `pim.PimError` otherwise.

## Layout

| path | what |
| :-- | :-- |
| `src/lib.rs` | native module `pim._native` (cdylib): `Pim`, `Store` (JSON text in/out), `model_json_schema()`, `VERBS` |
| `python/pim/__init__.py` | typed wrapper: JSON <-> pydantic models |
| `python/pim/models.py` | **generated** pydantic v2 models (`Node`, `Edge`, `ExternalRef`, ...) |
| `schema/pim-model.schema.json` | **generated** JSON schema (schemars, draft 2020-12) the models are built from |
| `scripts/build_native.py` | `maturin build` + unpack the wheel into `<target>/pim-py/site` |
| `scripts/gen_models.py` | regenerate schema + models (datamodel-code-generator 0.86.0) |
| `python/pim/shapes.py` | **generated** result `TypedDict`s (`uv run scripts/gen_result_types.py python`) |
| `scripts/check_types.py` | strict pyright check of the result types |
| `tests/` | pytest; `conftest.py` builds the extension when `pim` is not importable |

## Implementation

- The native layer calls `pim_embed` (`Pim`, `Facade`, `doc`), which has no napi or pyo3 dependency. It exchanges JSON
  with the Python wrapper, which constructs the Pydantic models.
  `tests/test_roundtrip.py::test_schema_is_current` checks the committed schema against the Rust
  types. Regenerate it with `uv run crates/pim-py/scripts/gen_models.py`.
- The `cp310-abi3` wheel supports CPython 3.10 and newer on the platforms listed above.
- The `extension-module` feature builds a `cdylib` without linking libpython. The binding runs
  its tests through pytest.

## Running the tests

From the workspace root, run

```sh
uv run --with maturin --with pydantic --with pytest pytest crates/pim-py/tests
```

`uv run` gives an ephemeral env with maturin, pydantic and pytest but not `pim`. `tests/conftest.py`
therefore runs that env's `maturin build` and puts the unpacked
wheel (`target/pim-py/site`) first on `sys.path`. No venv or `maturin develop` step is needed.
Alternatives: `maturin develop` into your own venv (conftest then uses the installed `pim`), or
`PIM_PY_NO_BUILD=1` to forbid the build and require an installed `pim`. Like an installed wheel,
the unpacked one gets the bundled `pim/pim-owner` + manifest (built from this workspace), and the
tests run owners in a private runtime directory and stop them at session end. On macOS the build
uses `MACOSX_DEPLOYMENT_TARGET=14.0` (the engine's C++ bridge needs >= 13.3).
