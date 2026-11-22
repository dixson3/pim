# 0017 — Run outcomes and output contracts

A run's lifecycle `status` (`running`, `completed`) does not tell a caller whether the work succeeded. Each run now has one queryable **outcome**. `run show`, `run complete`, `run fail` and `run cancel` report it as `outcome`. Invocation views report it as `run_state`, and Python exposes `Pim.run_outcome` and `Pim.cancel_run`. The outcome record is `{outcome, reason, end, terminal, success, recorded}`. [Process runs](../../crates/pim-app/src/process.rs) · [Process profile](../../crates/pim-document/src/process.rs)

| Outcome | Terminal | Meaning |
| --- | --- | --- |
| `created` | no | The run started, and no attempt has been claimed |
| `running` | no | Work is actionable or in progress |
| `retrying` | no | A task attempt failed, and the occurrence waits for another claim within its rework budget |
| `succeeded` | yes | A success end was reached, and its output contract holds |
| `exception` | yes | An exception end was reached, the output contract failed, or the run could not progress |
| `cancelled` | yes | `run cancel` ended the run |
| `exhausted` | yes | A task used its rework budget, and the process declares no error end |

Only `succeeded` satisfies a success requirement. A completion guard is stricter: it also requires the outcome to be recorded on the run together with its `outputs` object, so a run that reads as `succeeded` with `recorded: false` does not satisfy a guard. [Completion guards](0019-completion-guards.md)

Terminal runs have status `completed` and record `outcome`, `outcome_reason` and `end` (the reached end's key, or null) on the run node. A succeeded run also records `outputs`. A cancelled run records `cancelled_by`. Nonterminal outcomes are derived from occurrences and attempts.

**Existing stores.** No new status values or kinds were added, so stores bound to the process app of that time keep validating. The process app was later revised to revision 2, and revision 1 stays resolvable by its hash ([ADR 0020](0020-consumer-contract.md)). A completed run without a recorded `outcome` was written when a process had exactly one end and no contract. It reads as `succeeded` with `recorded: false`.

**Ends.** A process has one or more end events. `:result` is `:success`, the default, or `:exception`, and at least one end must be a success end. An exception end without inflows is the **error end**, and a process may declare at most one. It is exempt from reachability and is never reached by flow. New profile rules are `invalid_end_result`, `success_end_count`, `error_end_count`, `invalid_outputs` and `unknown_output_source`. `end_event_count` now requires at least one end.

**Output contract.** A success end may declare `:outputs`, a map from name to a type or to `{:type T :required BOOL :from TASK}`. Valid types are `string`, `number`, `integer`, `boolean`, `object`, `array` and `any`. `:required` defaults to true. `:from` names the producing task by its local name. Otherwise the producer is the last task, in flow order, whose latest successful attempt reported the name. `run complete` refuses task outputs whose type contradicts a contract. The error code is `invalid_args` and the message starts with `output_contract_violation`. Nothing is written and the attempt stays open. In the map form `:type` defaults to `any`. A null output counts as absent. When the run reaches a success end, the contract is checked. If it holds, the run records `outputs` as `{name: {value, element, occurrence, attempt, n}}`, which names the producing attempt. Otherwise the outcome is `exception`, and the reason starts with `output_contract_violation`.

**Stuck runs.** A task's rework budget is its `:rework {:max_cycles N}`, which defaults to 1. After every transition the run is settled. When every occurrence except the error end is done, the reached end and its contract decide the outcome. When nothing is running or actionable, the run ends immediately instead of remaining a running process with no work. With an error end, the run ends there with outcome `exception`. Without one, it ends `exhausted` if a task used its rework budget, and `exception` otherwise, for example after a failed gateway. The reason names the exhausted or failed elements. Pending occurrences become `skipped`.

**Cancel.** `run cancel RUN [--reason R] [--by A]` applies only to a running run. Running attempts fail with reason `cancelled: R`, running occurrences fail and pending ones are skipped. Cancelling an ended run is `conflict`. Without `--reason` the reason is `cancelled`. A cancelled run's `end` is null. Cancel acts on the named run only and leaves its child runs as they are.
