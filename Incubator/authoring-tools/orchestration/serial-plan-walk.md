# Serial Herdr plan-walk contract

Operator authorization: 2026-10-29 UTC. This is orchestration/tooling guidance, not a PIM ADR or product capability.

## Authorized sequence

Process the reviewed worklist **one plan at a time**. Keep this master session as the operator interface and preserve its focus.

1. Start a fresh Herdr **planning tab**, running Pi with exact model `cpa/claude-fable-5-1` (operator direction 2026-10-31; earlier planning tabs through plan-013 used `cpa/gpt-6-astra`).
2. Invoke the installed `yf-plan` workflow on a bounded item. Complete scoping, investigation, conformance, independent adversarial review and mechanical readiness checks. Commit plan bookkeeping as it changes.
3. Escalate questions and the verified ready plan to the master. **The operator approves each plan here**, unless the operator has recorded standing authorization for bounded plans within the agreed ordering; the master then verifies exact scope before intake without a routine questionnaire. Standing authorization is not individual review of future plan content or acceptance of new ADR decisions, which still escalate.
4. Only after that approval and a fresh approved fingerprint, start a fresh **execution tab** using `cpa/claude-opus-5-5`. Route execution questions to its planning tab; unresolved questions route onward to the master/operator.
5. After execution, inspect actual changes and evidence. Prepare and validate the landing decision. Run apply only in a new **plain Herdr terminal with no agent**, never as a direct command inside a subordinate agent process.
6. Verify landing, merge/publication receipts and upstream reconciliation. Prune only that plan's positively identified clean/merged worktrees and branches; close its execution and landing tabs. Preserve plan evidence and unrelated user state.
7. Deduplicate and file PIM follow-ups to `dixson3/pim`; file demonstrated yf-* process defects to **`dixson3/yoshiko-flow`** through that repository's own upstream workflow. The misspelled repository without the hyphen did not resolve.
8. Close the planning tab after its handoff/evidence/follow-ups are durable. Advance to the next eligible bounded item. Do not start the next item while the current one is planning, executing, landing or blocked.

Validated ordinary landing/publication and scoped cleanup after an approved plan are authorized by the operator's requested sequence. Failed gates, waivers, destructive operations outside that scope, unrelated publication, unresolved policy and material plan amendments still stop and escalate. A plan approval does not silently accept an ADR produced later by execution.

## Queue boundary

The queue is the **reviewed 35-issue worklist plus follow-ups necessary to unblock it**. Other discovered work is filed for a later batch, not recursively added forever. Continuous coordination/documentation obligations get bounded delivery criteria; do not create endless maintenance iterations. Never claim the whole queue complete because only its first plan finished.

Use the current preferred-order documents:

- PIM: `docs/plans/plan-010-james-dixson-be6339/execution-order.md`.
- Separate tooling: `Incubator/authoring-tools/plans/plan-011-james-dixson-689f19/execution-order.md`.

The earlier parallel lanes are now **serial interleaving**, because the operator explicitly requested one item at a time. Start with #36 regression bootstrap plus the bounded #27 current-format contract. Bring #37 standards requirements, #29 mapping and #41 consumer requirements forward before final process decisions. Preserve the recorded whole-issue #36/#38 prerequisites on #40. Do not infer D4's deletion rollout choice or a safe restore guarantee.

#6 is completion bookkeeping, not a reason to rerun delivered plan-005. #14–#22 are hoisted unresolved defects despite locally closed records. Represent actual execution work when consuming them; never use a closed transfer marker as evidence of a fix.

## Hierarchy and authority

- **Master:** sole operator-facing approval point, authoritative queue/state writer, tab ownership ledger, launch/landing authorization and final verification.
- **Planner:** owns one bounded plan; reports questions, readiness, execution-review results and deviations to master. It cannot approve itself, waive failed gates or start unrelated work. While execution is active, avoid competing writes with the executor.
- **Executor:** implements only fresh approved plan content in its proper isolated worktree. Report epic boundaries without stopping unnecessarily. Escalate through planner; never run landing directly.
- **Landing terminal:** plain shell only. Validated commands and receipts; no autonomous agent in it.

Use `YF_PARENT_PANE` for each child's immediate parent: planning → master; execution → planning. Runtime metadata may also provide the master handle for recovery, not to bypass the normal question chain.

## Push protocol and recovery

Every child reports a started acknowledgement, then significant milestones, questions/blocked gates, approval readiness, completion or abort. Never spam per-bead updates and never pass `--wait` on a child-to-parent push.

Pair each push with `herdr pane report-metadata <own-pane> --source <run-or-plan> --token <key>=<value>`. The token is a recovery signal, not proof the parent received or accepted the message. A blocked parent's input can swallow a prompt; read metadata after returning from an operator question and reconcile outstanding requests.

Questions belong in the master session, not an unseen interactive questionnaire in a background tab. A child sends the concrete question, options/recommendation and affected decision/gate, then pauses. A ready plan report includes its exact path, current fingerprint/readiness evidence, scope, risks and any requested ADR decisions. The master reads and verifies it before asking the operator.

On compaction/restart, read `.yf/plan-walk/current.json` in the primary checkout and inspect the recorded live pane/agent state before sending anything. Do not duplicate a tab, resubmit a potentially delivered prompt, or interpret idle as completion. A temporary API/model/tool failure pauses the current item; no silent model substitution.

## Baseline and safety

The operator explicitly authorized validating, committing and pushing the pending overview/prototype/instruction baseline before launching planning. Thereafter worktree bases must be committed and recorded.

No backward compatibility or forward migrations are required during this architecture phase, but semantic regression oracles, current-format safety and real beads data remain protected. Use Archify for new diagrams and maintain the layman overview at ADR/implementation milestones. Keep authoring skills/plans/artifacts separate from PIM product documentation.

Use installed skill paths and their actual current CLI contracts. All upstream writes route through `yf-beads-upstream`; do not switch the PIM repository's tracker configuration to file a process issue elsewhere. Preserve known failures/unsupported cases rather than making tests pass by changing oracles. No global skill update, new package-registry publication or unrelated cleanup is implied by the serial-loop authorization.
