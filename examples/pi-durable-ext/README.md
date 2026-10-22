# pim as a pi-durable extension (`pim_query`)

A [pi-durable](https://github.com/earendil-works/pi/tree/main/packages/durable) extension that
registers one tool, `pim_query`, backed by the pim Node binding (`crates/pim-node`, napi-rs 3)
over a SQLite pim store (`pim-sqlite`). Plan-001 Issue 6.2 (EXP-007).

## Pinned upstream

| what | value |
| :-- | :-- |
| pi monorepo checkout | `~/workspace/3rdparty/pi` |
| pi monorepo commit | `fdce48eb404ec014adaf2ac10a3a53bc6b1740c2` (`git -C ~/workspace/3rdparty/pi rev-parse HEAD`, 2026-10-22) |
| `@earendil-works/pi-durable` | 1.3.0 (`packages/durable/package.json`) |
| Node | v24.20.0 (pi-durable requires >= 22.19.0) |
| vitest | 4.1.11 (from the monorepo's `node_modules`) |

pi-durable is marked experimental; re-pin before relying on this example against another commit
(plan risk R7).

## Layout

- `src/extension.ts` — `createPimExtension({ store })` returns `defineExtension({ name: "pim", tools: [pim_query] })`;
  `loadPim(path)` loads the `.node` addon with `createRequire`.
- `test/extension.test.ts` — opens a real `Harness` over `MemoryStorage` with pi-ai's faux provider,
  scripts a model turn that calls `pim_query`, and asserts the tool result text; also asserts that a
  binding error (`ids: ["not-hex"]`) comes back as an `isError` tool result carrying the binding's
  stable `[invalid_args]` code, not a crash.
- `vitest.config.ts` — merges the monorepo's `vitest.base.ts` source aliases plus the `source`
  condition and pi-durable alias from `packages/durable/vitest.config.ts`, so the test runs against
  the monorepo's TypeScript sources with **no build of the pi packages**.
- `run-test.sh` — builds `pim-node`, copies the cdylib to `pim.node`, symlinks
  `node_modules -> $PI_MONOREPO/node_modules`, runs vitest.

## Run

```sh
(cd ~/workspace/3rdparty/pi && npm ci --ignore-scripts)   # once; only fills gitignored node_modules (24 s, 331 packages)
examples/pi-durable-ext/run-test.sh                          # PI_MONOREPO=... to override; PIM_PROFILE=release
```

Measured result (2026-10-22, macOS arm64): `Test Files 1 passed (1) / Tests 3 passed (3)`, ~0.8 s.

## Extension shape: prior art read first

Both prior-art repos were fetched from GitHub (reachable):

- **jhonsfran/pi-durable-memory** @ `8ef368e` — `src/pi/extension.ts`: a factory
  `createPiMemoryExtension(options)` returning `defineExtension({ name, tools, sections })`; tools via
  `defineTool` with `Type.Object(...)` parameters and `replay: "safe"`; a `toolBoundary` wrapper turns
  model-actionable errors into `isError` results and rethrows bugs; a `section("memory", ...)`
  injects memory into the system prompt. Its `test/pi.test.ts` drives `Harness.open(new MemoryStorage(), { models, registry })`
  with `fauxProvider()` + `fauxToolCall` — the pattern this example's test copies.
- **kevinqz/optchat-durable** @ `6b2285c` — `src/extension.ts`: `createOptChat(options)` →
  `defineExtension({ name: "optchat", sections, tools, tasks, hooks })`; pi coding-agent packaging via
  `package.json` `"pi": { "extensions": ["./pi/index.ts"] }` (TypeScript loaded directly, no build).

Adopted: the factory-returns-`defineExtension` shape, `replay: "safe"` for read-only tools,
errors-as-tool-results, and the faux-provider harness test. Not adopted yet: a prompt `section`
(a "pim prime" summary is the natural candidate) and tasks/hooks.

**API drift observed:** both prior-art repos return tool results as `{ content: [...] }` (they pin
pi-durable 1.1.0); pi-durable 1.3.0 at the pinned commit types `ToolExecutionResult` with
`output: [...]` (`packages/durable/src/harness/types.ts`), which this example uses.

## Notes

- Synchronous binding calls inside an async `execute` are fine for an in-process SQLite store
  (sub-millisecond queries); a large store would want napi `AsyncTask`s.
- The Cloudflare Durable Object host cannot load a napi addon (EXP-007); there the tool body would
  be `env.exec(["pim", "--json", ...])` or a wasm build (Issue 6.4).
