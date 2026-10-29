---
type: Evidence
okf_spec: OKF-PLAN
description: 'Observed reviewer-role routing conflict: unwanted direct pushes, no repo/bead mutation; ambiguous delegate reviews are not counted.'
---
# Minimal reviewer-role routing observation

This is process evidence for later triage, not a tooling repair or a new plan.

## Intended invocation

Parent launched two Agent calls at code 6066e4d, explicitly scoped to **read-only completion review of existing approved plan-012**, with findings returned only in the final Agent response. The prompt explicitly prohibited Herdr/master pushes, planning/intake/init/pour, queue/bead/repository writes and replay of the outer planning launch protocol. No new tabs were created.

## Observed behavior

- Agent `d55d1735-fe57-438` reported that an inherited outer-planner developer contract conflicted with its reviewer request. It read the serial-walk contract and sent two direct master notifications/metadata stamps, then refused the code review. **No code review was performed; it is not correctness evidence.**
- Agent `56d408c1-6495-4f8` performed source/probe work but sent three direct master pushes, starting with `PLANNING_STARTED ... bounded H0 ... conflicting read-only reviewer request`. Its prompt required no such push. It was steered to STOP and return status only, and returned a stopped status report. Its sole file-write tool call targeted an owned `/tmp/pim-h1-review.Jo17BK/probe.cjs`; build/probe artifacts were also confined to that reviewer-owned temporary directory.
- Actual unwanted command shape was `herdr agent prompt "$YF_PARENT_PANE" ...` plus `herdr pane report-metadata "$HERDR_PANE_ID" --source pim-serial-walk ...`. Recorded transport replies were `agent_prompted`; no claim is made about when the master consumed each message.

## Independent mutation check

Parent compared current state after STOP against the pre-review snapshot: primary and execute git status clean; same primary/development/execute worktrees; no new bead IDs; no plan-init/pour/git-commit calls found in the inspected child shell transcript. No queue/approval changes were reported or observed. The role leak did cause direct messages and pane-metadata updates, which are real side effects, not read-only review behavior.

No safe no-push role isolation was established under this invocation. Parent stopped further Agent delegation and performed the remaining source/counterexample review personally. Useful H1 leads were independently reproduced before inclusion; no delegate verdict is being counted as a separate mandatory pass.

## Attribution limit

The agents themselves cited an inherited outer-planner contract. The observed prompts/tool calls support a routing/instruction-scope conflict, but this note does not establish whether the root cause lies in harness inheritance, configuration, role construction, or agent interpretation. No global configuration, installed skill, model or tool was changed. A later narrowly scoped process investigation may use these facts without treating this note as an accepted architectural diagnosis.
