# Run a review with agents

An orchestrator agent opens a run for one revision, gives each ready task to its named executor and records the result. A human decides whether to approve that revision. Start with the walkthrough for the artifact you are reviewing. Each includes the agents’ handoffs, an example decision, both recovery paths, a UML activity diagram and the full EDN definition.

| Review | What the agents do | Human decision | Files |
| --- | --- | --- | --- |
| [Plan](plan-review.md) | The planner identifies the proposed work. A reviewer assesses whether it meets the objective before the conformance reviewer checks the structure. An independent reader challenges the plan. | The operator approves the plan revision or requests changes. | [EDN](plan-review.edn) · [UML](plan-review.svg) |
| [Code](code-review.md) | The author identifies the diff and base. After the conformance reviewer checks conventions and command results, two readers examine caller behavior and failure paths. | The maintainer approves the candidate or requests an amended patch. | [EDN](code-review.edn) · [UML](code-review.svg) |
| [Prosevoice](prosevoice.md) | The editor resolves guidance and edit authority. The writer and editorial agents check the essay, collect independent readings and assess readiness for the requested format. | The author approves the Markdown revision or directs further edits. | [EDN](prosevoice.edn) · [UML](prosevoice.svg) |

## Try all three reviews

From the PIM checkout root, run the verifier with Bash, Cargo and `jq` available. It builds the checkout’s CLI and creates a temporary EDN store for each process. To use an existing build, set `PIM_BIN` to its absolute path. [Verifier](verify.sh)

```bash
bash examples/review-processes/verify.sh
```

The verifier validates and mounts each definition and walks three paths with fixture outputs. It checks that the expected occurrence is the only actionable step, claims and completes that occurrence, and verifies the terminal end and outcome. On approval it also checks the two contracted output values. The nine output rows give the process key, end, outcome and run ID. The fixture supplies decisions and evidence references so the verifier can exercise the graph without real reviews.

Inspect any run using the printed temporary directory, the matching store name and the run ID in the last column. For example, after a default build, run the following from the checkout root with the two placeholders replaced.

```bash
work=/path/printed/by/verify.sh
run_id=RUN_ID_FROM_A_PLAN_ROW
p() { target/debug/pim --json --store "edn:$work/plan-review.edn" --namespace reviews "$@"; }
p run show "$run_id" | jq '.data | {process_key, status, outcome, occurrences}'
```

## Read an assignment from the mounted task

Each task carries the worker’s instructions and a description of the information it needs and must return. For example, the planner needs the objective and an identifiable draft. After reviewing the inputs, it returns a `revision` that later agents can use to retrieve exactly that draft. The reusable definition describes those values; the orchestrator supplies the actual values for this run. A task can also link to a helper script or template with a `ref` form. Use `pim ref list ELEMENT_ID` in the same namespace to inspect its kind, role and locator. The orchestrator resolves each `file:` path relative to the directory containing the originating EDN document. For example, `file:premise_fingerprint.py` on the prose `premise-pair` task names the bundled script beside `prosevoice.edn`. The `preflight` and code `conformance` tasks carry HTTPS references to helpers that run with their respective upstream skills. [Premise helper](premise_fingerprint.py)

To inspect the first task, use a fresh store with `pim` on your path. This example stops after displaying the assignment.

```bash
scratch=$(mktemp -d)
p() { pim --json --store "edn:$scratch/review.edn" --namespace reviews "$@"; }
p init --app process >/dev/null
p graph mount examples/review-processes/plan-review.edn --as plans >/dev/null
run=$(p run start 'plans#plan-review' | jq -er '.data.run')
occ=$(p run ready "$run" | jq -er '.data.actionable[0].occurrence')
p node show "$occ" | jq -ef examples/review-processes/task-packet.jq |
  jq '.definition | {executor, instructions, inputs, outputs}'
```

The example reads the **occurrence**, which holds the task definition captured when the run started. The orchestrator claims that occurrence to start an attempt. The [packet reader](task-packet.jq) also returns the **element ID** of the reusable task so the orchestrator can inspect its artifact references. Before dispatch it resolves and checks the required inputs. Before reporting completion it checks the worker’s output fields and types. PIM records the attempt and applies the process’s routing rules. At a successful end, PIM checks the declared terminal output contract. The task-level field maps are a convention for orchestrators using these examples. [Process forms](../../docs/pim-edn/forms.md#process-scope-and-routing)

## Conduct a review with agents

1. **Start the run.** The orchestrator agent validates the EDN, initializes a process store, mounts the definition and starts the process. The mount name and local process name form the process key, as in `plan-review#plan-review`. Supply an immutable revision reference at `draft`. For prose, complete `preflight` first.
2. **Dispatch the next occurrence.** Read `run ready RUN_ID`, claim the actionable occurrence with `run claim OCCURRENCE --by ACTOR`, and retain the returned attempt ID. Prepare the named executor’s inputs, including references to the relevant passages, diff or checks. Keep independent readers’ contexts separate as described in the walkthrough. The host integration supplies access to models, tools and the authenticated human decision maker.
3. **Record the executor’s work.** Use `run complete OCCURRENCE --attempt ATTEMPT --by ACTOR --outputs JSON`. Give `draft` a string `revision`. Record actual findings and evidence with the producing attempt. The conformance reviewer supplies `route` as `pass` or `revise`. Claim and complete the subsequent gateway to follow that route. Both exclusive gateways default to `revise`.
4. **Collect the human decision.** When `decision` becomes ready, present the revision, findings and evidence to the human named in the table. Wait for their explicit decision, then record the human response with `route` set to `approve` or `revise` and a string `decision_record`. Claim and complete `decision-gate` to apply that choice.
5. **Read the end and recover when required.** `approved` records `succeeded` and exposes the `revision` from `draft` and the `decision_record` from `decision`. A conformance revision goes through `correct` to `incomplete`. A human revision request goes through `rework` to `revision-required`. Both record `exception`. Keep the replacement revision and dispositions on the correction attempt, then start a fresh run and cross-reference the previous one.

For a command-by-command introduction to occurrences, attempts and routing, see the [process tutorial](../../docs/tutorial/process.md). For bounded child review rounds attached to an owner, see the [review-rounds example](../../docs/tutorial/review-rounds.edn) and [architecture decision](../../docs/adr/0018-review-rounds.md).

## See the plan as issue tickets

The issue definition represents the approved path with six tickets connected by five prerequisites. The coordinator agent claims work as it becomes eligible and chooses follow-up tickets when a review finds gaps. The human operator owns the approval decision. [Issue definition](plan-issues.edn)

With `pim` on `PATH`, try this from the checkout root in a fresh store. The filtered ready list shows the planner agent’s draft ticket. Once the coordinator has it claimed and closed, the reviewer agent’s ticket becomes eligible.

```bash
scratch=$(mktemp -d)
issue() { pim --json --store "edn:$scratch/tickets.edn" --namespace work "$@"; }
issue init --app issue
issue graph mount examples/review-processes/plan-issues.edn --as calculator-plan
issue ready | jq '.data.ready[] | select(.kind == "task")'
```
