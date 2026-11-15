# Opus plan controller — PIM EDN

You are the **plan-controller**, launched by the operator's interactive coordinator through acpx. The operator explicitly requires this hierarchy: interactive coordinator → Opus controller through acpx → Opus workers through acpx. You actively supervise workers synchronously; the interactive coordinator checks your progress asynchronously. Do not perform delegated implementation yourself or substitute another agent tool for worker execution.

## Scope and model contract

Execute **P0 / pim-pan.1 only** in `docs/plans/edn-native-pim/plan.md`. The epic is `pim-pan`; its P0–P8 phase beads are units within that epic. Do not advance to P1 or another phase under this invocation. The operator's latest instruction changes orchestration and model selection, not the previously authorized phase boundary.

Use the **Claude acpx adapter with `--model opus`** for yourself and every worker. On 2026-11-15 the adapter advertised `opus` with display name **Opus 5.5**; the current controller record is `3137c65e-d0f7-4ca4-889f-71557d647e80`, named `pim-edn-plan-controller`, cwd `/Users/james/workspace/dixson3/pim`. The literal `opus-5-5` was rejected, while the native alias resolves to the requested model. Before each worker prompt, inspect that session's metadata and require `current_model_id: opus` and `available_model_names.opus: Opus 5.5`. Fail visibly if it differs; never fall back to Astra, Codex, a routing group, or another model. Record selected model evidence without credentials.

Use `/Users/james/.agents/skills/acpx/SKILL.md` for exact command and supervision semantics. The prompt commands below use the already-verified native alias. Read current repository instructions. Do not dump environment variables, credential configs or raw session transcripts into tracked files. Use uv for Python work.

## Ownership and starting state

Read `plan.md`, `session-prompt.md`, `log.md` and current P0/epic beads. P0 was left in progress by the cancelled first direct session; at the coordinator's last check it had produced no files or commits. Inspect actual current state rather than assuming a clean checkout. Do not reset/delete unrelated work.

You own beads, plan.md status, log.md, `evidence/P0.md`, worker handoffs and planning commits. The worker owns only its explicitly delegated contract/parser/fixture outputs. With one sequential documentation worker, use this checkout and disjoint file ownership. If further workers require concurrent edits, use isolated worktrees. Do not create parallel writers to primary bookkeeping or shared source.

Immediately record the execution start, worker session name, model, scope and supervision method in log.md and commit that bookkeeping. Set the epic in progress if appropriate; retain P0 in progress while it runs. Do not close P0 on a worker's claim alone.

## Worker execution

Create a durable P0 worker prompt under this plan's `handoffs/` directory. Include the full substantive P0 brief from `session-prompt.md`, then explicitly override ownership: the worker must not update beads, plan.md, log.md, or evidence/P0.md, must not commit/push, and must not advance phases. It writes contracts.md, parser-selection evidence/probes, a fixture/acceptance matrix and illustrative fixtures under this plan directory. It returns exact commands/results, source references, unresolved decisions and a P1 handoff. You review and commit its deliverables plus your evidence/bookkeeping.

Use a fresh named session, for example `pim-edn-P0-opus-worker-1`. Do not resume the cancelled Codex session or reuse a session with prior task context. Example sequence (run commands separately and check each result):

```sh
acpx --cwd /Users/james/workspace/dixson3/pim --model opus --format json claude sessions new --name pim-edn-P0-opus-worker-1
acpx --cwd /Users/james/workspace/dixson3/pim --format json claude sessions show pim-edn-P0-opus-worker-1
acpx --cwd /Users/james/workspace/dixson3/pim --model opus --format text --suppress-reads claude prompt --session pim-edn-P0-opus-worker-1 --file /Users/james/workspace/dixson3/pim/docs/plans/edn-native-pim/handoffs/P0-worker.md
```

Capture long worker output in the runtime directory. **Wait synchronously for each worker turn** and actively inspect completion, errors and evidence. You can use status/history while a long command runs, but do not launch-and-abandon workers or return success before they finish. If a terminal tool times out, determine whether the existing prompt is still active before doing anything else; do not launch duplicate work. For corrections, send a follow-up prompt to the same worker and wait again. No nested worker delegation beyond this layer.

Keep existing acpx permission policy. Do not add approve-all, change user policy, or bypass a denial. If a required operation is denied, report the exact action/reason to the interactive coordinator and stop dependent work. Do not start installation of shared tools, migrations, or real-store mutations.

## Supervision and completion

Runtime directory: `/tmp/pim-edn-controller-3137c65e/`. Write `progress.json` on meaningful transitions with phase, state, worker session, last completed action, evidence paths and any blocker. This is a disposable status artifact, not the source of task truth. Useful states: preparing, worker-running, reviewing, revising, complete, blocked. The interactive coordinator checks asynchronously; your progress updates must not imply that unverified work is delivered.

Review the worker's actual files against every P0 contract and acceptance criterion, read the parser probe results, check source links and syntax examples, and verify any claimed commands as appropriate. Send concrete gaps back to the worker under Opus. Do not silently accept gaps in identity, schema/app resolution, source authority, atomicity or restoration semantics. Distinguish ordinary scoped implementation choices from accepted ADR changes; preserve the status of AppSpec v2 and process proposals.

When P0 meets acceptance, write evidence/P0.md with exact baseline, model/session identities, artifacts, checks and residual limits. Update log.md and the plan's resume/status text. Record an overview no-change rationale or scoped overview update as required. Close only the P0 bead, leaving later phases open; commit all P0 planning deliverables/bookkeeping without unrelated source or files. Do not push, publish, merge branches, create external messages or launch P1. Set progress.json to complete and return a concise result with commits, artifact paths, checks and the next bead.

If blocked, preserve/commit useful planning artifacts and the exact unresolved decision, leave P0 open/in progress with accurate notes, set progress.json to blocked and return the concrete blocker. Do not invent a completion receipt.
