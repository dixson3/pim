# 0019 — Completion guards

Readiness decides when work may **start**. A completion guard decides when an issue may **close**. Setting `completion_guard: true` on an issue-app `task` or `epic` opts it in, which `pim node guard enable ID` does. The issue app and its hash do not change. `pim node guard seal ID --hook H... | --none` and `pim node guard show ID` operate on the guard. Python exposes `Pim.guard_enable`, `guard_seal` and `guard_show`, and Node exposes `guardEnable`, `guardSeal` and `guardShow`. These commands sit under `pim node` instead of adding a top-level generic verb, so stored apps that define a `guard` command still open. [Guard implementation](../../crates/pim-app/src/closeguard.rs)

**Start work.** A guarded issue remains ready, can be claimed and moves through every other status as before.

**Close.** Closing a guarded issue needs all of these:

1. **A sealed hook set for the current generation.** `guard seal` records it in the `hook_seals` history as `{generation, hooks, by}`. The set may be explicitly empty with `--none`. It is immutable for that generation. Sealing the same set again is a no-op, and sealing another set returns `already_sealed`.
2. **A satisfying invocation for every sealed hook.** The invocation (ADR 0016) must be bound to this owner, this hook and the **current** `hook_generation`. Its run must have outcome `succeeded` *recorded* on the run, and its output references must be present. Both are written only when a success end's output contract held, as described in ADR 0017. A completed run without a recorded outcome, such as legacy data, does not satisfy a hook. For a repeat series (ADR 0018), only a round decided `accept` counts.
3. **Closed children.** Every child, that is every `parent-child` edge into the issue, must be closed. Children closed in the same batch count.

`guard show` reports each sealed hook as `satisfied`, `pending` (a current run that has not finished), `failed` (a current run ended without success, or a series was exhausted), `stale` (only earlier generations ran) or `missing`. It also lists the hook's runs as history. A refused close returns `close_guarded` (envelope `conflict`) with every reason and writes nothing.

**Boundary.** The check runs in the apply of every validated generic verb and app command (`process::guarded_apply`). It runs before the batch is applied and inside the command's transaction. That apply serves `pim close`, `pim node close`, `pim node update --status closed`, `pim doc close`, `pim doc set` and the Python and Node verbs. On LadybugDB the command holds the store's writer lock from its first read. Concurrent closes and a close that races a hook's completion therefore serialize, and no close passes a pending, failed or stale hook. Raw writes (`--raw`) attach no spec and are **outside** these guarantees, as are tombstones.

**Generation.** A validated reopen of a closed guarded issue increments `hook_generation` in the same batch. Earlier successes remain readable but no longer satisfy a hook, and the new generation needs its own seal and new successful invocations. On a guarded issue, validated writes may not unset `completion_guard` or write `hook_generation` or `hook_seals`, and attempts fail with rule `guard_state_protected`.

**Data.** Guard state is ordinary node props, and satisfaction is recomputed from runs on every close. Journal replay, graph export and import produce the same decision. Stores and instances without guard props behave exactly as before.
