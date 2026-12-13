# 0016 — Invocation bindings

A caller needs exactly one run of a process definition per logical hook. The binding has to survive a lost acknowledgement and a restart. `pim run invoke PROCESS --owner OWNER --hook HOOK` ensures that run. It runs in the namespace of the bound process app. `run invocations OWNER` and `run caller RUN` provide reverse lookup. Python exposes `Pim.invoke`, `Pim.invocations` and `Pim.invocation_caller`, and Node exposes `invoke`, `invocations` and `invocationCaller` ([issue #55](https://github.com/dixson3/pim/issues/55)). These operations belong to the existing `process` builtin, so they added no kinds or statuses to the process app. The app was later revised to revision 2 ([ADR 0020](0020-consumer-contract.md)). [Invocation implementation](../../crates/pim-app/src/invoke.rs) · [Process runs](../../crates/pim-app/src/process.rs)

**Key.** An invocation is keyed by (plan, owner, hook, generation), plus the invocation `attempt` described under **Retry**.

- `owner` is the calling node's id. It must be an issue-app `task` or `epic`, or a process `occurrence`. `--owner` accepts an id, unique prefix, exact alias or `RUN:ELEMENT` in `--owner-namespace`, which defaults to the run namespace.
- `plan` names the plan instance. By default it is the owner's mount name from ADR 0015. For an occurrence owner, it defaults to the plan of the invocation that started the occurrence's run. If that run has no caller, it defaults to the mount name of the run's process. Otherwise `--plan` is required. For a guarded owner (ADR 0019), the seal of the current generation pins the plan: an omitted `--plan` defaults to the sealed plan, and any other plan is refused with `plan_mismatch`. Unguarded owners may use any plan.
- `hook` must be a declaration alias.
- `generation` is the owner's `hook_generation` prop, an integer that defaults to 1. A request may state `--generation N`. Any value other than the current generation is refused. Reopening a closed guarded owner through any validated status transition advances the generation. Earlier generations remain readable. The completion guard owns this transition and rejects direct writes to `hook_generation` on issue-app tasks and epics.

The key digest is `sha256(canonical_json({plan, owner, hook, generation}))`, using the canonical JSON defined in ADR 0015. From attempt 2 on, the key also contains `attempt`, so existing first-attempt keys are unchanged. A review round adds its `iteration` (ADR 0018).

**Retry.** A key has numbered invocation attempts, recorded in the binding as `attempt` (1 when absent). A request without `--retry` ensures the key and returns the **latest** attempt. `--retry` starts attempt n + 1 only when attempt n ended in a terminal outcome other than `succeeded` (ADR 0017), keeping the same pinned definition and parameters. It is refused with `retry_not_allowed` when attempt n is still running or succeeded, or when the key has no attempt yet. `--expect-attempt N` makes a retry safe to repeat after a lost acknowledgement: if attempt N exists, it is returned; if N = n + 1, it is created; otherwise the request is refused. Without `--expect-attempt`, a repeated retry finds the new attempt running and is refused, so a lost acknowledgement never creates a third attempt. Every attempt stays readable in `run invocations`, in attempt order. Review rounds advance with `run repeat`, not `--retry`.

**Immutable inputs.** The binding pins the definition and the parameters. The definition is the process node's mount digest and local process key when mounted, plus the graph digest that the run records as `definition_sha256`. Parameters are a JSON object hashed as `sha256(canonical_json(params))`, so key order and whitespace do not matter. `--digest SHA` additionally requires the target to have that mount or graph digest.

**Record.** The binding is the `invocation` prop of the `process-run` node. It is written in the run's own create, in the same apply as the occurrences and links. The run and binding therefore commit together or not at all. The record contains `version` (1), `key_sha256`, `plan`, `owner`, `owner_namespace`, `owner_kind`, `hook`, `generation`, `attempt`, `definition` (`process`, `process_key`, `mount`, `mount_sha256`, `definition_sha256`), `params`, `params_sha256` and `parent_run`, the run of an occurrence owner. A review round's binding also carries its `round` object (ADR 0018). Validated writes cannot change run nodes, so a binding is immutable unless raw writes are used. Journal replay and graph export or import preserve it as ordinary data.

**Ensure.** The key is looked up across every namespace in the store.

- Same inputs: the existing run and its current `run_view` are returned. Nothing is written, so a retry or resume is safe.
- New key: the run is created with `status: created`.
- On LadybugDB, the command holds the writer lock from its first read, so concurrent ensures of one key produce one run.

**Recursion.** If the owner is an occurrence, the ancestry is its run, that run's caller if it was an occurrence, and so on. Invoking any definition that started a run in that chain is refused. A mounted definition is identified by its mount digest together with its local process key, and an unmounted one by its graph digest. Two different processes of one mount are therefore different definitions, and one may run under an occurrence of the other.

**Errors.** Each refusal is checked before any write.

| Code | When | Envelope |
| --- | --- | --- |
| `invocation_drift` | Same key, different definition, parameters or round. Another process of the same mount is a different definition | `conflict` |
| `stale_generation` | `--generation` is not the owner's current generation | `conflict` |
| `definition_mismatch` | `--digest` does not identify the target | `conflict` |
| `recursive_invocation` | The definition already ran in the owner's ancestry | `conflict` |
| `plan_mismatch` | A guarded owner's sealed plan differs from the requested plan | `conflict` |
| `retry_not_allowed` | `--retry` while the latest attempt runs or succeeded, without an attempt to retry, or with another `--expect-attempt` | `conflict` |
| `invalid_owner` | The owner is not a task, epic or occurrence | `invalid_args` |

**Outcomes.** Views report the run's outcome record in `run_state`: `status`, `outcome`, `terminal`, `success` and `recorded` (ADR 0017). The binding itself never changes.
