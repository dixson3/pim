# pim-node

Node.js binding for pim (napi-rs 3). Plan-001 Issue 6.2 (`PimStore`); plan-005 Epic 2 (`Pim`,
over `pim-app`); plan `ladybugdb-option-b` (LadybugDB memory and owner-served persistent stores,
bundled owner, installable package).

## Stores and the bundled owner (plan `ladybugdb-option-b`)

| locator | mode |
|---|---|
| `ladybug:DIR` (high-level `Pim`), or a directory path / `ladybug:DIR` (low-level store) | persistent LadybugDB store, always reached through its **per-store owner** process (private Unix socket, protocol v1). Several handles, processes and the CLI share one owner per store; each handle has its own writer replica and actor; reads are current (owner-coherent). |
| `ladybug-memory:` (`Pim`), `":memory:"` (low-level) | memory-only LadybugDB store owned by the handle; no owner, no durability. |
| `git:PATH` | the Git journal (reference backend; run writes refused). |
| `sqlite:PATH` | **retired**: refused `[unsupported]` unchanged, as is a SQLite file given as a LadybugDB path; nothing is created. |

**Owner distribution (one strategy for Node and Python).** The installed package carries the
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
// opts: {actor?, raw?, cwd?, replica?, create?}; store "" = discover from cwd;
// also "ladybug-memory:", "git:PATH" ("sqlite:PATH" is retired and refused)
pim.init("/tmp", "issue");                                    // {force?, by?}; writes /tmp/.pim/pim.toml
const { node } = pim.nodeCreate({ kind: "task", "prop-str": ["title=hi"] });
pim.run("claim", { id: node.id }, "alice");                   // app verb: a [[commands]] row
pim.builtin("readiness", { explain: true });                  // registry builtin, as the spec enables it
pim.nodeList({ open: true, limit: 10 });
```

Every method returns the `data` object `pim --json` prints for the same call, and throws an
`Error` whose message is `[code] message` (e.g. `[not_found] ...`) on failure.

- **Generic verbs**, one camelCase method each (`VERBS` in `src/facade/verbs.rs`):
  `nodeCreate`, `nodeShow`, `nodeUpdate`, `nodeClose`, `nodeReopen`, `nodeRm`, `nodeList`,
  `edgeAdd`, `edgeRm`, `edgeList`, `labelAdd`, `labelRm`, `comment`, `refAdd`, `refList`,
  `appBind`, `appShow`, `namespaceList`, plus `init(dir, app, args?)`. Each takes one object
  whose keys are the CLI long names (`prop-str`, `to-namespace`, `add-label`) or the positional's
  id (`id`, `from`, `node`); repeatable flags are arrays, switches are **JSON booleans**, unknown
  keys are `[invalid_args]`.
- **`run(command, args?, by?)`** runs the bound app's `[[commands]]` row `command` (template or
  builtin row). **`builtin(id, args?)`** runs `readiness`, `gate.resolve` or `gate.show`
  honouring the bound spec's enablement and row `defaults`; disabled or unbound throws
  `[invalid_args]`, as the CLI does. Their `args` is `Record<string, string | boolean>`:
  booleans are coerced to `"true"` / `"false"`, absent = false (unless a row default pins it).
- The handle re-resolves namespace and app per call, so `init` / `appBind` on an open handle
  take effect on the next call. `storeUri` is the envelope `store` field.
- CLI-only, no method: `sync`, `formula pour`, `prime`, `status`, `app import` / `export` /
  `list` / `unbind`, `namespace create` / `default`, `ref rm`.

Full method/flag table: `skills/pim/SKILL.md`, "Bindings".

## `doc`: PIM EDN documents (plan edn-native-pim P7a)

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
`document_code`, `rule`, `diagnostics`) and `exitCode`.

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
| `run-complete` | `file`, `occurrence` | `outputs`, `result`, `attempt`, `by`, `expected-frontier`, `lock-timeout-ms`, `frozen` |
| `run-fail` | `file`, `occurrence` | `reason`, `attempt`, `by`, `expected-frontier`, `lock-timeout-ms`, `frozen` |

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
(`src/facade/doc.rs`), so `data` and errors are the CLI's by construction; nothing launches a
process. Parity: `scripts/doc-parity.sh`.

**Process runs** (P6; an instance of a definition under the shipped `process` app): `run-start`
takes a process alias; `run-ready` / `run-show` a run id (or unique prefix); `run-claim`,
`run-complete` and `run-fail` an occurrence id or `RUN:ELEMENT-ALIAS`. `outputs` (a JSON object;
`route` drives a downstream exclusive gateway) and `result` take JSON text as a string, or any
other JSON value, which is serialized. `run-ready` is process activation, never dependency
readiness (`ready`, which the `process` app does not enable). PIM records what the caller
reports; nothing runs an agent, command or check.

## `PimStore`: the low-level API (kept for compatibility)

The low-level API is an unvalidated raw path (as with #47): it bypasses the app layer, so
process run state (runs, occurrences, attempts and their links) written through it is not guarded.

```js
const { PimStore } = require("@dixson3/pim-node"); // or require("./pim.node")
const store = PimStore.open("/path/pim-store");    // ":memory:" for in-memory; (path, replica?, namespace?)
const id = store.create("issue", { title: "hello" });
store.apply([{ target: id, by: "agent", op: { op: "label_add", label: "mem" } }]); // atomic batch
store.get(id);                                      // Node JSON | null
store.query({ kind: "issue", label: "mem" });       // Node JSON[]   ({kind,status,label,ids,limit})
```

Errors are thrown as JS `Error`s whose message starts with pim's stable code, e.g.
`[invalid_args] mutation requires a target`.

## Design

- **JSON across the boundary.** Every value is `serde_json::Value` <-> JS object (napi `serde-json`
  feature). The wire shapes (mutation `{target?, by?, op}` with pim-core's `"op"`-tagged `Op`, apply
  report `{created, iotas}`, Node JSON, query object) are defined once in `src/facade.rs` (`Facade`)
  and reused by the Python binding (`pim-py` depends on this crate with `default-features = false`,
  i.e. without napi). `edge_add` / `ref_add` may omit the store-derived `id` / `from`. The `Pim`
  class's logic is the binding-neutral `facade::Pim` (`src/facade/verbs.rs`), also shared with
  `pim-py`; `src/binding.rs` only adds the `#[napi]` glue and the error mapping.
- **git in the addon.** `pim-app` pulls in `pim-git` (gix) unconditionally (plan-005 D4), so the
  addon opens `git:` stores; the build-time and size figures below predate that and were measured
  without gix.
- **Features.** `napi` (default) = the addon. napi is used with its default features so that
  `dyn-symbols` is on: N-API symbols are resolved at load time, which is what lets `cargo test`
  link a test binary containing the `#[napi]` glue. With `default-features = false` on napi the
  `roundtrip` test binary failed to link (`_napi_wrap`, `_napi_throw`, ... undefined) — measured.
- **crate-type** `["cdylib", "rlib"]`; `build.rs` calls `napi_build::setup()` (EXP-010: nothing else
  is needed; no extra linker flags).
- **Test.** `tests/roundtrip.rs::roundtrip` creates a node through `PimStore` (the `#[napi]` class,
  called as plain Rust), applies a label, reopens the file-backed store and reads it back, then
  queries. `roundtrip_edge_and_bad_input` covers `edge_add` and batch atomicity.
  The JS side is exercised by `examples/pi-durable-ext` (vitest, real pi-durable `Harness`).

## Build times (measured 2026-10-22, macOS arm64, rustc/cargo 1.99.1, fresh `CARGO_TARGET_DIR`)

| build | command | time |
| :-- | :-- | :-- |
| cold, dev | `cargo build -p pim-node` | 9.8 s |
| incremental, dev (touch `src/binding.rs`) | `cargo build -p pim-node` | 0.39 s |
| cold, release | `cargo build -p pim-node --release` | 25.6 s |
| incremental, release (touch `src/binding.rs`) | `cargo build -p pim-node --release` | 1.49 s |
| packaging build, release (after a pim-core change) | `npx -p @napi-rs/cli@3 napi build --platform --release` (cli 3.10.9) | 8 s |

These timings predate plan `ladybugdb-option-b`: pim-node then linked rusqlite (bundled SQLite
C) and no gix. It now links the pinned LadybugDB engine and no SQLite; the build and package
sizes in the plan's `bindings-packages` evidence supersede the figures here.

Artifact: release `libpim_node.dylib` 3.3 MB (debug 6.9 MB); `otool -L` shows only
`libSystem` and `libiconv`; exports `_napi_register_module_v1`, so a plain rename to `.node` loads
(`node -e 'require("./pim.node")'` verified).

## npm packaging shape (historical, pre-LadybugDB; not published)

Superseded for local packages by `scripts/ladybug-packages/package.py` (one npm tarball per
supported platform holding the addon, the bundled owner, its manifest and, on macOS, the bundled
OpenSSL dylibs; `os`/`cpu` restrict it). The measurements below are kept as history.

`package.json` here carries the `@napi-rs/cli` 3 config (`napi.binaryName = "pim"`, target triples).
`napi build --platform --release` produced (measured):

- `pim.darwin-arm64.node` — the platform-suffixed addon (3.3 MB);
- `index.d.ts` — generated TypeScript declarations (committed here for reference);
- `index.js` — an 838-line generated loader that picks `./pim.<platform>-<arch>[-abi].node` locally,
  else `require('@dixson3/pim-node-<platform>-<arch>[-abi]')` (generated, gitignored).

The publish shape that loader expects is the standard napi-rs layout: one root package
`@dixson3/pim-node` (`index.js`, `index.d.ts`, `optionalDependencies` on every platform package) plus
one package per target (`@dixson3/pim-node-darwin-arm64`, `-darwin-x64`, `-linux-x64-gnu`,
`-linux-arm64-gnu`, `-win32-x64-msvc`), each holding just its `.node`, with `os`/`cpu` fields so
npm installs only the matching one. Those per-platform packages are created by
`napi create-npm-dirs` / `napi prepublish` in CI (one build per target). Not exercised: no npm
publish, and no Linux/Windows build (EXP-010 recommendation 2 still stands).
