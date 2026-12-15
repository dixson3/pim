# What PIM supports today

An independent reviewer agent spots a missing rollback check. At the approval gate the human operator requests changes. The orchestrator agent sends the finding to the planner agent, gets a replacement revision and arranges a fresh review. It can track the outstanding work as an issue, run a review procedure for each draft or require a qualifying review before the issue closes. [Plan review examples](../../examples/review-processes/README.md) · [Walkthrough](walkthrough.md)

## Who takes the next review?

For an issue the orchestrator lists eligible tasks with `pim ready` and claims one with `pim claim ID`. For a process it lists available steps with `pim run ready RUN` and claims one with `pim run claim OCCURRENCE`. A listing leaves the work available. After a successful claim the orchestrator dispatches the selected worker. Independent tasks and separate runs can have different workers. [Issue tutorial](../tutorial/issues.md) · [Process tutorial](../tutorial/process.md)

Beads v1.4.0 can select and claim an eligible issue atomically on supported backends with `bd ready --claim`. PIM has separate issue and per-run work lists. Selection across both kinds of work remains an open design question. The observation investigation recommends snapshot polling first and treats notifications as wakeups. Its EDN prototype demonstrates reconnect and expiry. Python and Node observers can now open a committed EDN read session and read several namespaces at one journal position. [Observer capabilities and delivery contract](../architecture.md#observe-a-running-plan) · [EDN read sessions #73](https://github.com/dixson3/pim/issues/73) · [Beads comparison](beads.md) · [Named plans #52](https://github.com/dixson3/pim/issues/52) · [Notifications #51](https://github.com/dixson3/pim/issues/51)

## What happens when the plan needs changes?

`run repeat` can open a new review round for a new revision and retain the old verdict. A task that fails can also have a bounded retry. The first operation creates a run for a new review. The second creates an attempt on the existing step. [Review rounds](../adr/0018-review-rounds.md)

A process written in EDN can have one start, tasks, decisions that select one route, directed flows and one or more ends. General BPMN or UML file execution, arbitrary cycles and parallel fork/join within a single definition are outside the shipped profile. [Supported forms](../adr/0014-edn-documents.md) · [Plan execution proposal #52](https://github.com/dixson3/pim/issues/52)

## Who checks the task’s inputs and outputs?

The three worked reviews store instructions and field definitions on each task. The orchestrator reads that assignment, checks the incoming values before dispatch and checks the agent’s report before calling `run complete`. PIM currently accepts a completion with missing task-level fields. At the end of a successful route, it checks the terminal output declarations against the producing attempts. This means a worker can be asked to return several findings even when the process only publishes the reviewed revision and final decision. [Inspect a worker assignment](../../examples/review-processes/README.md#read-an-assignment-from-the-mounted-task) · [Run outcomes](../adr/0017-run-outcomes.md)

## Can a reviewer bring in a specialist?

The orchestrator can load a specialist's procedure into the store (mount it) and invoke it as a child of a claimed step. It supplies the specialist agent with the relevant revision, the question and the evidence to inspect, then collects the report. After a restart the orchestrator can look up the bound child run and inspect its result. Each run keeps the definition it started with. Automatically turning a skill into a process or inserting an arbitrary subgraph into an active run would need additional runtime support. [Mounts](../adr/0015-definition-mounts.md) · [Child invocations](../adr/0016-invocation-bindings.md)

If two authored files need to refer to the same check, mount each file and add an edge using the returned IDs from the source namespace. An alias resolves within its own definition. Cross-file imports and references are proposed. [Composition example](../pim-edn/composition.md) · [Imports #72](https://github.com/dixson3/pim/issues/72)

## Who decides whether the change is sufficient?

The orchestrator sends the relevant draft and criteria to a reviewer agent or external tool. At an explicit human decision step it presents the revision and findings to the operator and records the operator's answer. A report can supply a `route` for a decision that selects one path, called an **exclusive gateway**. A command gate also supports `resolve --run` for its configured check. A built-in decision-model executor with recorded confidence is proposed. PIM can recognize a repeated report for a particular attempt. The orchestrator handles retries of external requests separately, since recording a report only covers the PIM attempt. [Client responsibilities](../adr/0010-client-interfaces.md) · [Reports](../adr/0020-consumer-contract.md) · [Decision models #58](https://github.com/dixson3/pim/issues/58) · [Gateway decisions #59](https://github.com/dixson3/pim/issues/59)

A reviewer agent can cite the applicable rule and source revision in its report. The orchestrator can link them to the judgment. For ontology reasoning or GraphRAG retrieval, an integrating client performs the query and records the relevant result. Ranking guidance rules for a task is a separate proposal. [Guidance](../tutorial/guidance.md) · [Provenance](../tutorial/provenance.md) · [Guidance ranking #60](https://github.com/dixson3/pim/issues/60)

## What can an integrating client inspect?

In Python and Node, an EDN read session can list mounts, show a guard, inspect invocations and review rounds, and read the ready steps for a run. Opening another session observes subsequent commits. The live clients support writes, including claims and completion reports. Both bindings expose the same command set, and the parity scenario runs against the CLI, Python and Node. [Client coverage](../adr/0010-client-interfaces.md) · [Binding parity #55](https://github.com/dixson3/pim/issues/55)

## Can a leaked secret be removed?

A worker's report can carry an API key into the journal. On an `edn:` store the operator can decide to remove it: `pim compress --redact-values-file FILE` replaces each value that contains the named text with `[pim:redacted]` and discards the store's history, as any compression does. PIM refuses the command when the text is in a name, a label, an ID, a process definition or a value PIM reads back. Earlier exports, backups and Git history of a committed store file still hold the value. A sanitized export, a refusal at write time and a remedy for `ladybug:` stores are proposed. [Removing journal values](../adr/0022-removing-journal-values.md) · [Sanitized export #117](https://github.com/dixson3/pim/issues/117) · [Write-time refusal #118](https://github.com/dixson3/pim/issues/118) · [Ladybug stores #119](https://github.com/dixson3/pim/issues/119)

Merged history needs two checks when investigating a stalled plan.

- Two replicas can each record a dependency that passes the cycle check alone and forms a loop after the merge. `pim --json ready` lists every node on the loop under `cycles`; the human output does not show it. On a `blocks` loop the members stay blocked by each other until an edge is removed; a `parent-child` loop blocks its members only when one of them has a blocker of its own. A child of a blocked epic on a `parent-child` loop is blocked whatever the node IDs, so `pim claim` refuses it. A loop that leaves the namespace through a node readiness never reads is listed as if that node were live. [Parent cycles #15](https://github.com/dixson3/pim/issues/15) · [Dependency cycles #16](https://github.com/dixson3/pim/issues/16) · [Readiness and cycles](../adr/0003-apps-and-graph-operations.md)
- An edge replayed under the same ID with a new destination appears only under the winning destination, whatever the replay order. [Incoming index #14](https://github.com/dixson3/pim/issues/14) · [Edge replay](../adr/0001-journal-and-identity.md)

An approval gate can hold work even when the task list hides the gate. Removing a prerequisite can release a dependency without recording that anyone completed the prerequisite. When investigating an approval, inspect the review record and its outcome. [Issue tutorial](../tutorial/issues.md) · [Run outcomes](../adr/0017-run-outcomes.md)
