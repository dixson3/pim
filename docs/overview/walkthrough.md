# How an orchestrator agent gets a plan reviewed

A planner agent gets a small assignment: build a calculator that can add and divide. It produces a draft plan and hands it back. A review agent reads the draft and asks a good question. What should the calculator display when the second number is zero?

The planner adds an error message and a test to revision 2. Then the session ends. The agent that picks up the work tomorrow needs to know whether the review covered revision 1 or revision 2. A message saying “looks good” gives it too little to go on.

PIM gives an **orchestrator agent** a place to keep that work between sessions. The orchestrator is the agent responsible for the next handoff. It looks for work that can start, selects a worker agent or tool, sends the instructions and relevant inputs, and records the result. PIM keeps the assignment and its history. An explicit human-review gate lets the orchestrator wait for a person when the procedure requires their authority.

![The orchestrator agent, its interfaces and the work PIM remembers](diagrams/review-landscape.svg)

## Give the planner a requirement it can check

For ordinary division, the requirement says that entering `6` and `3`, choosing **Divide**, and pressing **Calculate** should produce `2`. For division by zero, the page should display `Cannot divide by zero`. These are observable results. A coding agent can implement them, and a test agent can check them without access to the planner’s conversation.

There are two decisions here. First, is the *plan* clear enough for an implementation agent to follow? Later, does a particular *code revision* meet the requirements? The orchestrator keeps these decisions separate. [Calculator requirements, implementation plan and recurring checks](../../examples/calculator/README.md)

## Send one plan revision through review

1. **Draft.** The planner agent identifies the revision, lists the work and gives each requirement an acceptance example.
2. **Review.** The orchestrator sends that revision and the objective to a review agent. The agent asks whether an implementation agent could complete the job and reports gaps against specific plan items.
3. **Check conformance.** A conformance agent checks the plan against its required structure and criteria. If the division-by-zero requirement has no test, it returns `revise`. The planner records a corrected revision. The current run ends here.
4. **Red-team the plan.** On `pass`, an independent agent reads the same revision and challenges its assumptions. For example, would the proposed test still pass if division returned a rounded result? The orchestrator can give this agent a fresh context so the first reviewer’s opinion does not steer its reading.
5. **Wait for human approval.** This example reserves the last decision for a human operator. The orchestrator presents the revision and findings, waits and records the actual decision. Approval accepts that revision. A request for changes gives the planner a rework task and ends this run. The next review starts on the replacement draft.

The **UML activity diagram** shows what those instructions mean. Start at the filled circle. A rounded box is an action. At a diamond, follow the arrow labeled with the reported answer. A circle with a ring marks an end. Trace the draft that fails conformance. It returns to the planner before the orchestrator needs a human decision. [Full plan-review narrative, diagram and EDN](../../examples/review-processes/plan-review.md)

![UML activity for the agent-led plan review and its human approval gate](diagrams/plan-activity.svg)

## Give agents a list of jobs

A ticket on a work board is a useful picture for an **issue**. In PIM, an issue is a stored job an agent can inspect and claim. For this plan, one issue can hold the drafting job and a second can hold the review. The review must wait for the draft.

Those issues and their links make a **graph**. Each job is a **node**. Each link is an **edge**. The dependency picture below is a **directed acyclic graph**, or **DAG**. Its arrows have a direction, and following them cannot take an agent in a circle. If two jobs each needed the other to finish first, both would wait forever.

The issue app stores `blocks` from the waiting job to its prerequisite. The orchestrator can follow that link to explain why a review is waiting. It can also group jobs under an **epic** to find everything belonging to one project. Membership in the epic does not itself decide the order.

For each handoff, the orchestrator asks `pim ready` which issues are available. It chooses a job, checks that its claim succeeded and dispatches the assigned agent. Independent jobs can go to separate agents. A list of available jobs is useful evidence for scheduling, but seeing a job in that list does not reserve it. [Issue tutorial](../tutorial/issues.md) · [How Beads handles ready work](beads.md)

## Give the orchestrator instructions it can reuse

A list of jobs describes work for one plan. An orchestrator that reviews many plans also needs a reusable answer to “what happens if the conformance check fails?” It can load a **process definition**, a file containing the steps and permitted answers. Following it for one plan revision creates a **run**. Following the same instructions for another revision creates a separate run with its own results.

PIM calls a named area of the store a **namespace**. An issue namespace can hold the jobs for a particular plan. A process namespace can hold the review definition and its runs. The two pictures below show the same procedure from those two viewpoints.

![The issue DAG points from each waiting agent job to its prerequisites](diagrams/issue-dag.svg)
![The process DAG points to the next permitted step](diagrams/process-dag.svg)

Find **conformance** in both pictures. In the issue DAG, the outgoing dependency arrow tells the orchestrator which earlier job must finish. If the check finds a gap, the orchestrator chooses the corrective work. The six solid jobs and the links between them form a **subgraph**. That is the part included in the approval-path issue file. [Open the issue EDN](../../examples/review-processes/plan-issues.edn)

In the process DAG, follow the flow forward from the conformance task. Its gateway uses the reported `pass` or `revise` to select between two declared routes. A `revise` run records the correction and ends without dispatching a red-team agent. This version is written in **EDN**, the text format PIM accepts. The UML picture explains it to a reader; loading a general UML drawing into PIM would require an importer. [Open the process EDN](../../examples/review-processes/plan-review.edn)

## Follow one result back to its worker

Suppose the orchestrator has started a review of revision 2. It asks `pim run ready RUN` which steps in *this run* can be claimed. The conformance step inside this run is an **occurrence**. Claiming the occurrence starts an **attempt**. The ready row also identifies the reusable task. Its properties contain the full instructions, the inputs the conformance agent needs and the outputs it must return.

The orchestrator fills those inputs with this revision’s plan, review brief and earlier findings. When the agent finishes, the orchestrator checks its report against the task’s output fields and submits it against the claimed attempt. A later retry gets its own attempt ID. [Inspect a mounted assignment with the CLI](../../examples/review-processes/README.md#read-an-assignment-from-the-mounted-task)

If the acknowledgement is lost, the orchestrator resubmits the same payload with the original attempt ID. PIM can replay the acknowledgement for the latest attempt. On refusal, the orchestrator reads `details.contract_code` to decide whether to correct the submission, inspect a settled attempt or wait for another claim. [Settlement reasons and recovery](../adr/0020-consumer-contract.md)

This distinction matters on restart. An agent that inherits the work can tell which revision was examined, which attempt produced the result and whether a decision is still pending. It can recover the actual reason only if an agent recorded the finding or linked the evidence. The **journal** preserves recorded changes so PIM can reconstruct the store. [Store and journal tutorial](../tutorial/edn-store.md) · [Recording evidence](../tutorial/provenance.md)

## Run the same checks for more than one implementation job

After plan approval, a coding agent can implement part of the calculator and return a candidate revision. Now the orchestrator needs evidence about code. For each implementation issue, it can request a test run and a code review. A named attachment for such a request is a **hook**. The orchestrator mounts each process definition once, then invokes it for the particular issue it is deciding whether to close.

In the calculator plan, `arithmetic` implements the operations and `wire` connects them to the page. Both require `test-suite` and `code-review`. The orchestrator invokes both hooks for `arithmetic`. Later it invokes them again for `wire`, this time including the form behavior in the test assignment. The two shared definitions produce four distinct runs on the approval path. The orchestrator requests each run explicitly.

If a test agent reports a failure, its result belongs to that issue’s run. A passing test on another issue cannot supply the missing success. A **completion guard** lets PIM enforce the required results when the orchestrator tries to close the issue. The [calculator implementation graph and worked example](../../examples/calculator/README.md) show the shared procedures and the individual jobs that use them. [How PIM connects issues and runs](../architecture.md)

## Follow a different agent workflow

Each worked example follows one artifact from assignment to result. The activity diagram and full EDN definition are on the same page.

- [Plan review](../../examples/review-processes/plan-review.md) follows a planner, reviewer, conformance agent and independent challenger up to the operator’s decision.
- [Code review](../../examples/review-processes/code-review.md) follows a candidate diff through automated checks and independent agent review to a maintainer gate.
- [Prosevoice](../../examples/review-processes/prosevoice.md) follows an essay revision through drafting, editorial checks, independent readings and the author’s decision.

Continue to [architecture](../architecture.md) for the records behind those handoffs, or [capabilities and gaps](scope.md) for the work the orchestrator still supplies.
