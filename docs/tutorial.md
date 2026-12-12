# Review a plan in PIM

Before implementation, an orchestrator agent gets one revision of a rollback plan from a planner agent. It sends that draft and its requirements to a reviewer agent. A second agent checks conformance. If the plan passes, an independent reviewer looks for missing failure paths. Only the final decision calls for a human operator. In this tutorial you use the CLI to play the orchestrator's part, first with issues and then with a reusable procedure. [Review examples and definitions](../examples/review-processes/README.md)

## Set up a practice store

From the checkout root, run these commands in Bash with the repository's Rust toolchain and `jq` installed. The setup script enters a temporary directory. Keep the same shell for both examples.

```bash
cargo build -p pim-cli --bin pim
export PIM="$PWD/target/debug/pim"
source docs/tutorial/setup.sh
review_store="edn:$WORK/review.edn"
issues() { "$PIM" --json --store "$review_store" --namespace work "$@"; }
```

## Find and claim the next issue

Give each handoff a task. `--needs` makes a task wait for its prerequisite. The setup helper `id` extracts the new task's ID so the next command can refer to it.

```bash
issues init --app issue
draft=$(issues create 'Identify the plan revision' | id)
review=$(issues create 'Review the plan steps' --needs "$draft" | id)
check=$(issues create 'Check scope, dependencies and acceptance criteria' --needs "$review" | id)
challenge=$(issues create 'Read independently for missing failure paths' --needs "$check" | id)
decide=$(issues create 'Decide whether the plan can proceed' --needs "$challenge" | id)
issues ready | jq -e --arg draft "$draft" '[.data.ready[].id] == [$draft]'
```

The readiness check prints `true` when only the draft task is ready. Claim it and record the revision. Closing the draft makes the review available.

```bash
issues claim "$draft"
issues close "$draft" --reason 'Submitted rollback-plan-v1'
issues ready | jq -e --arg review "$review" '[.data.ready[].id] == [$review]'
```

In an integration, the orchestrator claims the available review task, then sends the reviewer agent `rollback-plan-v1`, its acceptance criteria and the question to answer. It collects the findings and records them against that revision. If conformance finds a gap, the orchestrator keeps the check open and sends the planner agent the correction. Once the check passes, closing it releases independent review. At the decision task the orchestrator asks the human operator to approve that revision or request rework. It records the answer and closes the task on approval.

## Follow the same handoffs in a process

Load the plan review procedure from its file and start one review. Each step in this run gets an ID called an **occurrence**. `run ready` returns the available occurrence. Claim it as `planner` and report the revision the planner agent identified.

```bash
process() { "$PIM" --json --store "$review_store" --namespace reviews "$@"; }
process graph mount "$ROOT/examples/review-processes/plan-review.edn" --as plan-v1
run=$(process run start 'plan-v1#plan-review' | jq -er '.data.run')
step=$(process run ready "$run" | jq -er '.data.actionable[0].occurrence')
process run claim "$step" --by planner
process run complete "$step" --by planner --outputs '{"revision":"rollback-plan-v1"}'
process run ready "$run" | jq -r '.data.actionable[].element'
```

The next step is `review`, followed by `conformance`. The orchestrator collects each agent's report, completes the claimed step and checks `run ready` again. A `revise` from conformance leads to `correct`, where the planner agent records the replacement revision, then the run ends. A `pass` leads to `red-team` for independent review and then to `decision` for the human operator.

If the operator requests `revise`, `rework` records the changes and this run ends. After either correction or rework, start a new run for the replacement revision. If the operator selects `approve`, the plan is accepted. The successful run records both the revision and the operator's decision record. [Run the rest of the example](../examples/review-processes/README.md)

In the issue example you chose the tasks and recorded the revision in a close reason. In the process example the file defines the order and the required outputs. After a restart the orchestrator can inspect the run and its attempts to find the last reported result. Running the same file for another plan creates a separate review history. [Walkthrough](overview/walkthrough.md)

## Explore the other tutorials

Start each linked tutorial in a fresh Bash shell at the checkout root. The full set uses Bash, `jq`, `uv`, Node.js 22 or newer, and the CLI and owner binaries built by `cargo build -p pim-cli -p pim-owner --bins`.

| Tutorial | What you can try |
| --- | --- |
| [Issue plans](tutorial/issues.md) | Make publication depend on human approval, then restore the same issue IDs. |
| [Process execution](tutorial/process.md) | Route a review by its answer, repeat it for new revisions and guard issue closure. |
| [Provenance](tutorial/provenance.md) | Link a claim to its source and supporting evidence. |
| [Guidance](tutorial/guidance.md) | Find the active rule and the claim that justifies it. |
| [Build an AppSpec](pim-edn/appspec.md) | Give an app its vocabulary and commands. |
| [Mount and link a subgraph](pim-edn/composition.md) | Connect separate plans using their record IDs. |
| [EDN file stores](tutorial/edn-store.md) | Export, inspect and restore a store. |
| [Consumer contract](tutorial/contract.md) | Retry a report and inspect a backup offline. |

The calculator example combines all four apps in a release that requires passing tests and approval. To run the linked application tutorials and calculator checks, use `uv run docs/tutorial/verify.py`. [Calculator](../examples/calculator/README.md) · [Verification details](tutorial/verification.md)
