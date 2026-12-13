# PIM embeddability in a rig harness: findings

Recorded 2026-12-12 against PIM `73d26f9` and rig `0.47.2` (stable) / `0.48.0-rc.1` (`c34234e`, source read).

## Question

Can PIM be embedded in a Rust agent harness built on rig, so that an agent works PIM's ready/claim loop as a tool, runs parallel workers on independent tasks, and resumes after a restart? If so, what should a repository example demonstrate?

## Answer

PIM can be embedded today for an example that lives in this repository and uses the EDN store. Both spikes in `spikes/` build and run. PIM is not yet usable as a dependency by a crate outside this repository, and the issue app's claim loop has two gaps for parallel agents. Rig has no task tracker that PIM would replace.

## Evidence from the spikes

`spikes/embed` drives `pim_node::facade::Pim` from tokio. `spikes/rig` attaches the same handle to a rig agent as a `Tool`. Build either from its directory with `cargo run`; the repository's `.cargo/config.toml` supplies the native engine pin.

Issue #90 replaced `pim_node::facade` with the `pim-embed` crate (`crates/pim-embed`, `pim_embed::Pim`); the spikes are recorded as they were and still use the old path.

| Check | Result |
| --- | --- |
| rig 0.47.2 and PIM in one binary | Compiles without dependency conflicts; 442 crates |
| PIM handle as a rig `Tool` | Works. `Pim` is `Send`, not `Sync`, and synchronous, so the tool holds `Arc<Mutex<Pim>>` and calls it in `spawn_blocking` |
| `AgentBuilder::tool(...)` accepts the tool | Yes; no model call was made |
| PIM error codes reach the model | Yes, as `[code] message` |
| 4 async workers on one shared handle | 8 claims, 8 distinct tasks |
| 8 threads, one handle each, same EDN file | 8 claims, 8 distinct tasks, 56 `conflict` refusals |
| Drop all handles with claims outstanding, reopen | In-progress tasks and their assignees are found; the owner's repeated `claim` succeeds; work completes |
| Latency at 356 commands, 225 KB journal | `ready` 60 ms and `create` 160 ms with the release CLI; 176 ms and 228 ms embedded in a debug build |

## Gaps in PIM

1. **No embedding crate.** The Rust handle that mirrors the CLI is `pim_node::facade::Pim`, in a crate named for Node with `publish = false` and a napi build script. `pim-py` already uses it with `default-features = false`.
2. **The native engine is not optional.** `pim-app` depends on `pim-ladybug`, `pim-owner` and `gix` with no feature gate. A crate built outside this workspace does not inherit `.cargo/config.toml`; the first spike build failed there when `lbug` requested the unpinned `latest` engine (HTTP 404) and then failed a source build. An EDN-only embedder still links the engine: the debug binary is 77 MB and links Homebrew OpenSSL dynamically.
3. **No atomic claim of the next ready task.** Each worker reads `ready` and claims the first entry, so N workers produce N−1 conflicts per task. Claims are exactly-once; the cost is retries.
4. **`close` does not check the claim.** In the issue app, actor `bob` closed a task assigned to `alice` (CLI and embedded). The process app's attempt identity (ADR 0020) covers this for process work.
5. **Claims have no lease.** A task claimed by a worker that died stays `in_progress` until some actor decides to release or finish it. The harness needs a resume policy.
6. **Facade coverage.** `prime`, app import and export, and namespace management are not exposed (ADR 0010, issue #55). `prime` is what a harness would use to generate tool schemas from the bound app.
7. **Argument handling is uneven.** App commands take a string map. `ready` refuses an actor (`builtin "readiness" takes no actor`), so a tool cannot pass `by` uniformly.
8. **`resolve --run` executes a shell command.** A tool exposed to a model should not offer it without a human gate.
9. **Per-call open folds the whole journal.** Latency grows with history until `compress`. This is small next to a model call.

Not tested from Rust: the document API (`pim_node::facade::doc`: `instantiate`, `run-start`, `run-claim`, `run-complete`), which is what Momotron uses.

## What rig provides

Verified against a clone of `0xPlaygrounds/rig` at `c34234e`.

- **Structure.** `rig` is now a facade over `rig-core` (providers, `Tool`) and `rig-agent` (`Agent`, `AgentBuilder`, the run loop). It also ships a terminal coding agent built from Bevy plugins. An embedded example depends on `rig` with `default-features = false, features = ["reqwest", "agent", "derive", "rustls"]`.
- **Tool surface.** `Tool` has `NAME`, `description()`, `parameters()` and `call(&self, &mut ToolContext, Args)`. Tools must be `Send + Sync`. `DynamicTool` covers tools defined at run time, which suits commands read from an AppSpec.
- **Task tracking.** No published rig crate has a task graph, dependencies or claims. The repository's unpublished `corpus` has a flat per-agent todo list and a linear prompt queue, both tied to the Bevy harness. `rig::pipeline` was removed in 0.40. The nearest ecosystem crate, `taquba-workflow`, is a durable step queue; its dependency model was not checked.
- **Durability.** `AgentRun` serialises one agent run and `agent.resume(run)` continues it, at least once per unrecorded tool call and only on the same rig version. Rig persists conversations (`rig-memory`) but not run state. PIM would hold the durable work state; the conversation is replaceable.
- **Parallelism.** `Agent::into_tool()` makes an agent callable by another. `tool_concurrency(n)` runs one reply's tool calls concurrently; the default is 1. Repository examples orchestrate workers with plain Rust control flow.
- **Models.** `OpenAIConfig::new(key).with_base_url(url).client().chat(model)` reaches any OpenAI-compatible endpoint. Anthropic has the same base-URL option.
- **Claude Code.** `rig-bridge` drives `claude --print` as a model provider, but only as a plugin of rig's coding agent. It exposes no completion model for a library `AgentBuilder`.
- **A2A and MCP.** Rig has an official MCP client (`rig-rmcp`) and no official A2A support. Community `rig-a2a` and `rig-mcp-server` were about two weeks old with under 250 downloads each.
- **Churn.** Minor releases every two to three weeks break APIs. MSRV is 1.97.1. The example must pin an exact version.

## Process app and parallelism

The process app has exclusive gateways only. A process run has no parallel branches. Parallel work comes from the issue app: several tasks become ready together, and each can bind its own process run through a hook (ADR 0016). The example should fan out at the issue level.

## Recommendation

1. Add an embedding crate (working name `pim-embed`) that owns the `Pim` handle and the document API. `pim-node` and `pim-py` depend on it. Put Ladybug, the owner and `gix` behind a default-on feature so an EDN-only build needs no native engine.
2. Build `examples/rig-embed` on the issue app first: an orchestrator agent, parallel worker agents on a fan-out of case tasks, and a restart in the middle. Test it against a scripted OpenAI-compatible stub so it runs without a model or a key.
3. Extend the example with one process run. `plan-review.edn` (7 tasks, 1 human decision) is the smallest shipped definition; `prosevoice.edn` has 10 tasks.
4. Treat a standalone Momotron as a later plan. The current runtime is about 10,400 lines of Python over PIM's document API, with acpx controller and worker sessions.
5. Decide gaps 3 to 5 before the example claims safe parallel execution.

## Decisions (2026-12-12)

The operator accepted all four recommendations and added one requirement: `pim-cli` uses the same embedding crate as the bindings.

| Decision | Upstream issue |
| --- | --- |
| Tracker: example and embedding gaps | [#97](https://github.com/dixson3/pim/issues/97) |
| Embedding crate shared by the CLI, Node and Python | [#90](https://github.com/dixson3/pim/issues/90) |
| Optional native engine | [#91](https://github.com/dixson3/pim/issues/91) |
| Claim the next ready task | [#92](https://github.com/dixson3/pim/issues/92) |
| `close` ownership check | [#93](https://github.com/dixson3/pim/issues/93) |
| Abandoned-claim recovery | [#94](https://github.com/dixson3/pim/issues/94) |
| Uniform actor handling and command metadata | [#95](https://github.com/dixson3/pim/issues/95) |
| Refuse gate command execution on an embedded handle | [#96](https://github.com/dixson3/pim/issues/96) |
| Facade coverage | existing [#55](https://github.com/dixson3/pim/issues/55), commented |

The example uses an OpenAI-compatible base URL with a scripted stub, starts with the issue-app loop and then adds one process run. A standalone Momotron on rig is a later plan.

`origin/main` advanced to `a4983bb` during the investigation and now has EDN read sessions (#73). The issue app and crate manifests are unchanged from `73d26f9`, so gaps 1 to 8 stand. Gap 9 (per-call journal fold) should be re-measured with a read session.
