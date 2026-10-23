# pydantic-ai tool interface — what a pim integration plugs into

One-page note for plan-001 Issue 6.3 (closes EXP-007's "pydantic-ai memory/tool interface:
**unverified**"). Every statement below is from pages fetched on 2026-10-22, not inferred:

- [T] Function Tools — <https://ai.pydantic.dev/tools/> (served from `pydantic.dev/docs/ai/tools-toolsets/tools/`)
- [TS] Toolsets — <https://ai.pydantic.dev/toolsets/>
- [D] Dependencies — <https://ai.pydantic.dev/dependencies/>
- [A] Advanced Tool Features — <https://ai.pydantic.dev/tools-advanced/>
- [M] Harness Memory — <https://pydantic.dev/docs/ai/harness/memory/>

## 1. Registering a tool

Three ways [T]: the `@agent.tool` decorator ("for tools that need access to the agent context"),
`@agent.tool_plain` ("for tools that do not need access to the agent context"), or the
`tools=` argument to `Agent`, which "can take either plain functions, or instances of `Tool`".
Collections of tools are **toolsets**: "register them with an agent in one go via the `toolsets`
keyword argument to `Agent`. Internally, all `tools` and `toolsets` are gathered into a single
combined toolset" [T]; `FunctionToolset(tools=[...])` is the stock implementation and a custom one
inherits `AbstractToolset` [TS].

## 2. The schema is the Python signature

"Function parameters are extracted from the function signature, and all parameters except
`RunContext` are used to build the schema for that tool call", and parameter descriptions come
from the docstring via griffe (google / numpy / sphinx) [T]. "If a tool has a single parameter that
can be represented as an object in JSON schema (e.g. dataclass, TypedDict, pydantic model), the
schema for the tool is simplified to be just that object" [T]. "Tools can return anything that
Pydantic can serialize to JSON" [T].

**Consequence for pim:** the generated pydantic v2 models (`pim.models.Node`, `Edge`,
`ExternalRef`) can be tool *return* types as-is, and a pydantic query model can be the single
parameter. No pyo3 type ever reaches pydantic — which is why pim-py passes JSON across the FFI
boundary (plan risk R6).

## 3. State reaches tools through `deps`

"Dependencies can be any python type ... dataclasses are generally a convenient container"; pass
the *type* as `deps_type=` to `Agent` and an instance as `deps=` to `agent.run(...)`;
"Dependencies are accessed through the `RunContext` type" (`ctx.deps`) [D]. An open
`pim.Store` belongs in `deps`, so one agent definition serves many stores / users.

## 4. Errors

"Raise `ModelRetry` when the model should try the tool call again with corrected arguments ...
Raise `ToolFailed` when the tool call should be reported to the model as a failed result, without
consuming the tool's retry budget. Any other exception propagates out of the agent run" [A].
Mapping for pim: `ValueError("[invalid_args] ...")` -> `ModelRetry`; `PimError("[conflict] ...")`
etc. -> `ToolFailed`; anything else propagates. Retries are per tool (`Tool(max_retries=N)`,
`FunctionToolset(max_retries=N)`, `Agent(retries={'tools': N})`) [A].

## 5. Memory already has a contract: `pydantic_ai_harness.Memory`

pydantic-ai ships a memory **capability** (0.x, "the API may change between minor releases") [M]:
`Memory(store)` gives the model four tools (`write_memory`, `read_memory`, `delete_memory`,
`search_memory`) over a Markdown notebook (`MEMORY.md` + topic files), injects a bounded snapshot
"beside the latest user prompt as delimited user-role context", and resolves `namespace` from
`RunContext` deps so "the model cannot select another user's namespace" [M]. Backends:
`InMemoryStore`, `FileStore`, `SqliteMemoryStore`, `PostgresMemoryStore`; a custom backend
implements the `MemoryStore` (and optionally `SearchableMemoryStore`) protocol, and "the store
contract includes optimistic compare-and-swap mutations and idempotency ... custom stores must
implement them atomically" [M]. It also states: "Memory records do not carry source citations or
verified provenance. If an application needs auditable facts, store provenance in the note itself
or implement a custom store and schema" [M].

## Implications for pim-py

1. **Primary integration = a `FunctionToolset` of pim tools** (`pim_query`, `pim_get`,
   `pim_create`, `pim_apply`) taking `RunContext[PimDeps]` with `deps.store: pim.Store`, returning
   the generated models. Mirrors the pi-durable `pim_query` tool (examples/pi-durable-ext).
2. **Secondary = a `MemoryStore` adapter** so `Memory(PimMemoryStore(store))` works unchanged:
   notebook files map to pim nodes; CAS maps onto pim's journal (version = latest lamport of the
   node) and idempotency onto the operation id. This needs a compare-and-swap primitive in
   `Store::apply` that pim-core does not expose today — a gap for the follow-on plan, not 6.3.
3. pim's differentiator against [M] is exactly what [M] disclaims: typed nodes/edges, refs, and
   provenance. That argues for (1) as the main surface, with (2) as a compatibility shim.
4. The harness's durable-execution notes (Temporal / Prefect / DBOS replay memory operations from
   workflow history) [M] mean pim tool calls should be idempotent per tool-call id — the same
   property pi-durable expresses as `replay: "safe"`.

Not done here: no `pydantic-ai` dependency is added and no agent is run; this note only fixes the
interface the bindings target.
