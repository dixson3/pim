# How does an agent know what to do next?

Suppose an agent finishes fixing division in a calculator. A second agent takes over and sees a task called “Publish the calculator.” Can it publish? The title alone tells it very little. It needs to know which tests ran against the fix, whether someone reviewed that result, and what to do if either is missing. PIM is a **graph-biased memory system** built for this kind of handoff. It records the plan and the relationships that give each step its meaning. An agent can leave halfway through the work and another can pick it up by reading those records.

## Start with the issue tracker

[Beads](https://github.com/gastownhall/beads) inspired PIM. Its issue tracker lets an agent ask which issues are ready to work on. PIM takes that question beyond the issue tracker. A dependency between two issues, a decision in a business process, and the evidence for approving a release all connect one record to another. Could the same memory hold all three, with an app supplying the rules for each?

Consider a smaller publication plan. “Write draft” and “Publish draft” belong to the same project. That grouping tells an agent where the tasks belong. A separate dependency says that publication must wait for the draft, and another says it must wait for approval. You can explore those relationships in the diagram. Follow the arrows *from* “Publish draft” to see what it needs. [Issue tutorial](../tutorial/issues.md)

[Explore the issue graph](diagrams/issue-graph.html)

## Hand the next step to an agent

The original idea was a `ready` call that could hand an agent its next instruction, much like taking a job off a queue. In the issue app, that handoff has two steps. `pim ready` lists the work an agent could take. The caller selects one task and uses `pim claim` to record who has taken it. Two agents can inspect the same list. Reading it leaves the work available until someone successfully claims it.

For the draft, a controller could claim “Write draft” and give a writing agent an instruction such as “Write the calculator release notes. Describe the division fix and link to its test result. Return the draft for approval.” The task supplies the instruction, and its links identify what the agent needs to read. The agent writes the draft and reports completion. On the next call, publication still waits for approval. PIM remembers the outstanding condition across sessions. The controller decides how to call the agent and deliver its instructions. [Issue app](../../apps/issue.app.edn) · [Client and executor responsibilities](../adr/0010-client-interfaces.md)

## Run a plan with a decision in it

Sometimes the *next* step depends on an answer that nobody has yet. Imagine a reusable review procedure. A reviewer inspects a draft. Approval sends it to publication. A request for changes sends it to revision. BPMN and UML activity diagrams are two ways people describe flows like this. Supporting that wider family of workflows was a design goal. The shipped process app implements a bounded BPMN-style vocabulary in EDN, including tasks and decisions that select one route. It has no UML activity-diagram importer. [Process profile and limits](../adr/0014-edn-documents.md)

The definition below can serve many drafts. Starting it for one draft creates a **run**. Within that run, `pim run ready` identifies the step waiting for a worker. The worker claims that occurrence, reviews the draft and reports `accept` or `revise`. Completing the decision step selects the matching route. A later reader can see which route this draft took, which step was skipped and who attempted the work. A second draft gets its own history. [Executable review walkthrough](../tutorial/process.md)

[Explore the publication run](diagrams/publication-run.html)

## Make approval depend on an observable result

Back at the calculator, what would count as permission to publish? The release example requires **both** a mechanical check and a review. A worker runs the addition, division and zero-divisor tests. With the test file missing, publication stays blocked. With the file restored but division failing, it stays blocked again. When all three tests finally pass, there is a successful attempt for someone to review. Publication still waits.

The reviewer approves *that particular attempt*. The review checker reads the recorded test and approval, and the worker resolves the release gate. Only then does “Publish the calculator” appear as ready. The example supplies the reviewer's answer so you can reproduce the sequence. In a workflow with human oversight, the human supplies that judgment. The issue app also supports human gates directly and command gates that run a configured check when explicitly invoked. [Calculator demonstration](../../examples/calculator/README.md) · [Gate operations](../tutorial/issues.md)

## Ask why this release was allowed

A week later, a third agent asks why the team requires a division test. It can start with the guidance rule, follow its rationale to a claim about the calculator, and follow the supporting evidence to the test attempt. That trail is **provenance**. It lets the agent inspect what somebody observed and which decision relied on it. If a later test contradicts the claim, the contrary evidence can be recorded alongside it. [Provenance tutorial](../tutorial/provenance.md) · [Calculator evidence](../../examples/calculator/demo.py)

This is where workflow memory meets an **ontology** and **GraphRAG**. An ontology gives shared names and meanings to kinds of things and their relationships. Calling a record a *claim* and a link *supports* tells a reader more than a generic link between two notes. GraphRAG uses relationships to retrieve context for a model answering a question. For example, a client answering “Which policy required this review?” could follow a guidance rule’s reference into an external policy graph. It could retrieve the policy clause and give it to the agent alongside the local approval and test result. Recording the clause’s source and version with the decision would let a later reader check the policy that applied at release time. PIM supplies typed records and references today. Looking up the outside material and assembling an answer belong to the integrating client. [Provenance vocabulary](../../apps/provenance.app.edn) · [References and identity](../adr/0001-journal-and-identity.md)

To follow a single claim or completion through the software, continue to [how PIM carries out a handoff](../architecture.md).
