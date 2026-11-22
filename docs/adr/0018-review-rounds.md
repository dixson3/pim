# 0018 — Bounded review rounds

Process definitions stay acyclic, so `process_cycle_unsupported` still refuses a flow from revision back to review. Rework that needs repeated, independent review runs as a **series of rounds**. Each round is a child invocation (ADR 0016) of an acyclic round process, such as review → done. `pim run repeat PROCESS --owner OWNER --hook HOOK --subject REV` advances a series, and `run rounds OWNER --hook HOOK [--plan PLAN]` reports the selected plan's series. Python exposes them as `Pim.repeat` and `Pim.rounds`. [Repeat implementation](../../crates/pim-app/src/repeat.rs) · [Tutorial definition](../tutorial/review-rounds.edn)

**Series and iteration.** A series belongs to one invocation identity (plan, owner, hook, generation). `repeat` and `rounds` resolve the plan the same way as `invoke` (ADR 0016). A guarded owner's seal pins the plan. Otherwise the owner mount or the caller's plan can supply a default. If no plan can be inferred, pass `--plan`. The series response includes `plan`. The owner is an issue-app task or epic, or a process occurrence. Each round's invocation key also includes its `iteration` (1, 2 and so on), so every round is a separate run that is never overwritten. The binding pins a `round` object containing `iteration`, `subject`, `max_rounds`, `independent` and `revised_by`. The counter is journal data, and it survives replay, export or import and restart.

**Bound.** For a process task occurrence, the bound can come from its element's `:repeat {:max_rounds N}`, which the parent definition's digest pins. For other owners it comes from `--max-rounds`. The process validator checks that a `:repeat` declaration is a map with only `:max_rounds` (positive integer) and `:independent` (boolean). Invalid declarations are refused with document code `invalid_process` and rule `invalid_repeat`. Round 1 pins it, and a request with a different bound returns `invocation_drift`. Without a bound, the request returns `invalid_args`. `:repeat {:independent true}` or `--independent` on the first round makes each round refuse a claim from the actor who submitted its subject, with `reviewer_not_independent`. The setting is pinned when the series starts. Every round records its reviser and its reviewers, the actors of its attempts.

**Verdict and subject.** A round's verdict is the `verdict` output of a `succeeded` round, `accept` or `revise`. The round process should declare `{:outputs {:verdict :string}}` on its success end. The subject is the opaque revision under review, such as a digest or revision ID. Each `run repeat` call reports the latest subject.

**Decisions.** Each decision is recorded on its round run as `round_decision` (`decision`, `reason`, `subject`, `by`), in the same command as its effects:

| Last round | Request subject | Decision |
| --- | --- | --- |
| none | `S` | Round 1 starts on `S` |
| running on `S` | `S` | None; the round is resumed without writing |
| running on an older subject | `S` | The stale review is cancelled; `continue`, or `exhaust` at the bound |
| `succeeded`, verdict `accept`, on `S` | `S` | `accept` |
| any other end, at the bound | any | `exhaust` |
| verdict `accept` on an older subject | `S` | `continue`, because the accept is stale |
| verdict `revise` on `S` | `S` | Refused with `revision_required`; the subject must be revised |
| other ends | `S` | `continue` |

`continue` starts round `iteration + 1` on `S`. `accept` and `exhaust` are final, and later requests return the series without writing. Only a round on the latest subject can be accepted. A review that was in progress when the subject changed is cancelled, so it cannot complete.

**Owner settlement.** An occurrence owner must be claimed while rounds start. On `accept`, its attempt completes with outputs `decision`, `subject`, `rounds` and `round_run`. On `exhaust`, the attempt is exhausted whatever its rework budget, and its run settles as described in ADR 0017. The tutorial's article declares an error end, so an always-revise series ends the article with outcome **`exception`** at `failed`. That outcome means the definition provides a declared failure path. Without an error end the outcome would be `exhausted`. In both cases, success is never satisfied.

**Recursion identity.** One mount can hold several processes, such as the article and its round, so ADR 0016's recursion check compares a process by mount digest plus local process key, or by its graph digest. A round process may run under an occurrence of another process in the same mount. A process still cannot run itself through its own ancestry. When an occurrence's run has no caller, the default plan is the mount name of that run's process.
