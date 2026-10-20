---
type: Finding
okf_spec: OKF-PLAN
description: "pi-durable (@earendil-works/pi-durable 1.3.0, ~/workspace/3rdparty/pi/packages/durable) is Node>=22.19 primary with a Cloudflare Durable Object secondary; napi-rs viable on Node, DO path needs wasm or out-of-process; ExecutionEnv.exec() makes a `pim --json` subprocess CLI a first-class tool strategy. CLI-as-skill convention confirmed (binary on PATH + --json + SKILL.md). pydantic path inferred only."
plan: plan-001-james-dixson-c3af0a
experiment: EXP-007 sizing (embedding targets)
date: 2026-10-20
---
## Finding: What are "pi-durable" and "pydantic" as embedding targets for the Rust `pim` library, and what binding shape is feasible for each plus a CLI-as-skill surface?

### Approach Tested

1. Read the investigator contract.
2. Fetched https://earendil.com/posts/pi-durable/ (answer-mode extraction).
3. Read the local source at `~/workspace/3rdparty/pi/packages/durable`: `package.json` (exports, engines, dependencies), `README.md` (Storage, Environment), `src/env/{index,node}.ts`, `src/storage/sqlite/node.ts`, `test-workers/wrangler.jsonc`, and `../chord/src/sqlite/node.ts`.
4. Grepped the installed pi coding-agent docs (`extensions.md`, `packages.md`, `codemode.md`, `skills.md`) for runtime and skill-invocation conventions.
5. Checked skill precedent: `bd --version`, `~/.agents/skills/yf-beads-*/SKILL.md`, mirrored dirs under `~/.claude/skills` and `~/.codex/skills`.
6. Listed `/Users/james/workspace/dixson3/pim`.
7. Item 2 (pydantic/pyo3/pydantic-ai) was not fetched; marked inferred.

### Result

**1. pi-durable — measured.**
- Identity: `@earendil-works/pi-durable` 1.3.0, "Durable conversation, task, and document runtime for Pi", in the pi monorepo at `~/workspace/3rdparty/pi/packages/durable` (`package.json`). Post: https://earendil.com/posts/pi-durable/. Status: "experimental, and the API might still change."
- Runtime: `package.json` declares `"engines": {"node": ">=22.19.0"}`. The Node SQLite backend uses Node's built-in `node:sqlite` (`chord/src/sqlite/node.ts:3-4: import { DatabaseSync } from "node:sqlite"`), and `src/env/node.ts` imports `node:child_process`, `node:fs`, `node:os`, `node:path`. Dependencies are pure JS/TS plus `@silvia-odwyer/photon` (a wasm image crate) — no napi dependency in the package itself.
- Secondary runtimes: exports include `./storage/sqlite/cloudflare` and `./images/cloudflare`; `test-workers/wrangler.jsonc` configures a SQLite-backed Durable Object (`new_sqlite_classes: ["TestSession"]`, `compatibility_flags: ["nodejs_compat"]`). Post: "The SQLite and JSONL storage code uses no Node APIs, so with a small adapter it runs on Bun or inside a Cloudflare Durable Object" and "anywhere there is a JavaScript runtime."
- Extension model: TypeScript `defineExtension({tools, sections, hooks, wraps, tasks})` installed via `registry.install(...)` in the host process; "Conversations store extension and tool names, never code." Tools reach the outside world through an `ExecutionEnv` (`src/env/index.ts`: `FileSystem`, `ShellExecResult`, `spawn_error`); README: `env.exec(["git","status",...])` "runs a program without a shell"; the post: "the harness can run on one machine while its tools run on another."
- Native/wasm: neither term appears in the post or README (measured absence).
- **Inferred:** pi-durable's primary host is a Node ≥22.19 process, where a napi-rs module loads normally; the Cloudflare DO path cannot load napi, so portability across *all* pi-durable hosts requires wasm or out-of-process. Corroborated by two independent signals: `engines.node` + `node:sqlite` import (Node primary) and the `storage/sqlite/cloudflare` export + wrangler DO config (Workers secondary). The `ExecutionEnv.exec()` abstraction is a sanctioned way for a tool to call a `pim` CLI even when the harness runs remotely — the CLI only needs to exist where the env runs.

**pi coding agent (CLI harness) — measured from local docs.** Extensions "run inside the Pi process", loaded with `jiti`; package `dependencies` are installed by `pi install`. Codemode "runs in a QuickJS sandbox... no Node APIs, file system, network, or timers; scripts reach the outside world only through tools"; `bash` resolves to `{output, exit_code,...}`. Skills are `SKILL.md` + `scripts/`. **Inferred:** napi package loadable by a pi extension (uncorroborated — no napi-using pi package inspected); codemode reaches pim only through a registered tool or `tools.bash`.

**2. pydantic — inferred, not fetched.** pyo3 + maturin wheel is standard; pydantic v2 accepts pyo3 classes via `arbitrary_types_allowed` or `__get_pydantic_core_schema__`. Alternative: `schemars` JSON Schema → generated pydantic models with a thin pyo3 handle passing JSON. pydantic-ai memory/tool interface: **unverified**.

**3. CLI-as-skill — measured.** `bd version 1.3.1 (Homebrew)` on PATH; `yf-beads-extra/SKILL.md` has 11 `--json` references and `depends-on-tool: [bd]`; identical `yf-beads-*` dirs exist under `~/.agents/skills`, `~/.claude/skills`, `~/.codex/skills`. **Inferred (corroborated by three harness dirs + frontmatter):** convention = binary on PATH + `--json` + SKILL.md; no MCP server in the precedent.

**4. pim repo — measured:** contains only `AGENTS.md CLAUDE.md docs README.md`; no `Cargo.toml`.

### Implications for Plan

- "Embed in pi-durable" = a TypeScript pi-durable extension (tools/hooks/tasks) that calls pim. On the Node host, napi-rs is viable and the fastest in-process path. For the DO host, only wasm or an external process/service works. pi-durable's own `ExecutionEnv.exec()` makes a subprocess CLI a first-class tool strategy that survives the harness/tool machine split.
- The pi CLI, claude-code, and codex all consume tools as subprocesses; a `--json` CLI covers all three plus pi codemode with zero binding work.
- sqlite + gix under `wasm32` is the open risk for the DO path; gix is unlikely to compile for Workers, which would force a storage abstraction rather than embedded git.
- The Python path is independent of the JS path.

### Recommendations

1. One Rust core (`pim-core`); binding layers in this order:
   a. **CLI `pim --json`** + SKILL.md installed to `.agents/.claude/.codex` like `yf-beads-*`; also the tool body for a pi-durable extension via `env.exec(["pim", ...])`.
   b. **napi-rs** (`@dixson3/pim-node`) for a pi-durable extension and pi package on Node ≥22.19 / Bun.
   c. **pyo3/maturin** wheel; pydantic models generated from `schemars` output; verify pydantic-ai's tool/memory interface first.
   d. **wasm-bindgen** only if the Cloudflare DO host is a real requirement; otherwise serve DO via MCP/HTTP sidecar.
2. EXP-007 spike measurements: per-layer cold/incremental build time; `maturin build` wheel size on macOS arm64; napi prebuild packaging on npm; `rusqlite` and `gix` compile for `wasm32-wasip1`/`wasm32-unknown-unknown` (expect gix to fail).
3. Before design, read `jhonsfran/pi-durable-memory` and `kevinqz/optchat-durable` (GitHub topic `pi-durable`) for prior-art extension shape.
4. One targeted fetch of pydantic-ai docs to close the unverified interface question.
