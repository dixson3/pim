# Where the implementation stops today

An orchestrator can already run a plan of issues, invoke a reusable process for a particular issue, and recover the evidence on which it closed. The following design questions matter when extending that arrangement to a general workflow engine.

## One work list for an agent swarm

Independent issue tasks can be claimed by different workers. Multiple runs of the same process can also proceed at once. The orchestrator currently has two places to look for work. In an issue namespace it calls `ready` and then `claim ID`. In a process namespace it calls `run ready RUN` and then `run claim OCCURRENCE`. Each query leaves the work available until a claim succeeds. The orchestrator chooses a worker, delivers instructions, and checks the claim result before dispatch. A unified work list would need to define how to select among runs and issues, and how workers discover new work. The named-plan proposal and observer investigation address parts of this design. [Issue workflow](../tutorial/issues.md) · [Process workflow](../tutorial/process.md) · [Plan execution proposal #52](https://github.com/dixson3/pim/issues/52) · [Change notifications #51](https://github.com/dixson3/pim/issues/51)

## Flow diagrams, loops and new work discovered at runtime

Today a process author can write EDN for one start, tasks, exclusive gateways, sequence flows and one or more ends. For “review until accepted,” use `run repeat` with a bound and a revision to review. For “try this task again after a failure,” use the task’s rework budget. Each review round gets a run and each worker retry gets an attempt. Executing a BPMN or UML Activity file directly, looping over arbitrary back edges and coordinating a parallel split and join would require a wider process profile. The planning proposal describes branch and join behavior that goes beyond the shipped profile. [Supported process forms](../adr/0014-edn-documents.md) · [Bounded review](../adr/0018-review-rounds.md) · [Proposed plan runtime #52](https://github.com/dixson3/pim/issues/52)

A worker that discovers a need for specialist review can ask the orchestrator to mount a compatible definition and invoke it as a child of the current occurrence. The orchestrator handles the handoff and the return. Each run pins its definition. Replacing an active element with an arbitrary subgraph would need rules for the existing claim, incoming and outgoing flows, and attempts already in history. Use a child invocation when the choice can be made inside one step. A skill can participate this way once its instructions, inputs and reported result have been represented as process work. [Definition mounts](../adr/0015-definition-mounts.md) · [Invocation bindings](../adr/0016-invocation-bindings.md)

## Sharing a node across two authored files

Suppose `release.edn` needs a check that `checks.edn` already owns. Reusing its alias in another declaration creates a separate record. Each definition currently resolves its own aliases. Mount the two definitions, take the returned IDs, then add the edge from the source namespace. A cross-file import needs a way to name the intended definition and entity and resolve it when the plan loads. Issue #72 uses this exact case and also asks how independent authors can recognize a reference to the same entity. [Working composition example](../pim-edn/composition.md) · [Imports and references #72](https://github.com/dixson3/pim/issues/72)

## Models, human judgment and evidence

The orchestrator can dispatch a shell tool, a human reviewer or a model. A command gate also has an explicit `resolve --run` path for running its configured check. For inference, a worker can send context and a question to a model, record the returned options, and supply a selected `route` for an exclusive gateway. A built-in decision-model executor with recorded confidence is proposed. An orchestrator retrying a script or an external call must account for effects the worker may already have performed. PIM can recognize a repeated report for an identified attempt. [Executor responsibilities](../adr/0010-client-interfaces.md) · [Result reporting](../adr/0020-consumer-contract.md) · [Decision models #58](https://github.com/dixson3/pim/issues/58) · [Gateway decisions #59](https://github.com/dixson3/pim/issues/59)

Guidance and provenance already let a client link a rule, claim, source and evidence to the work. To bring in an ontology or GraphRAG system today, have the client run the query and save the relevant source revision, result or artifact reference with its decision. Built-in retrieval and ontology reasoning would need an implementation of their own. Ranking guidance rules for a task is a narrower proposal. [Guidance tutorial](../tutorial/guidance.md) · [Provenance tutorial](../tutorial/provenance.md) · [Guidance ranking #60](https://github.com/dixson3/pim/issues/60)

## Embedding and inspecting a running plan

Python exposes helpers for mounting definitions, invoking runs and advancing review rounds. Node shares the Rust runtime but still lacks those helpers. Use the CLI for missing binding operations, and check the current client contract when choosing an embedded interface. [Client coverage](../adr/0010-client-interfaces.md) · [Binding parity #55](https://github.com/dixson3/pim/issues/55)

Known graph defects affect inspection after replay or a merge. If a replayed event changes an edge’s destination while keeping its ID, the old target can still list an incoming edge. Verify the edge from its source in that case. If independently recorded dependencies form a cycle on merge, readiness can omit the cycle or give an incomplete account of its members. For a parent-child cycle, the order of node IDs can even affect which children appear ready. Inspect the underlying `blocks` and `parent-child` edges before using that report to explain a stalled plan. [Incoming index #14](https://github.com/dixson3/pim/issues/14) · [Parent cycles #15](https://github.com/dixson3/pim/issues/15) · [Dependency cycles #16](https://github.com/dixson3/pim/issues/16)

## Terms used in a handoff

| Term | What it identifies |
| --- | --- |
| Node, edge, reference | A node is a record. A typed edge connects two records. A reference identifies something a caller can look up, such as a policy document or a particular commit. |
| AppSpec and namespace | The AppSpec defines a vocabulary, commands and rules. A namespace is the part of a store where a particular app is bound. |
| View and participation | A view selects what appears in a list. The app decides what counts when evaluating work. An approval gate can be absent from the task list and still hold publication. |
| Definition and mount | A definition describes reusable work. A named mount makes a particular definition available in a store. |
| Run, occurrence, attempt | A run follows a definition for one job. An occurrence identifies one element in that run. An attempt records one try at doing the work. |
| Gate, hook, guard | A gate tests a condition. A hook names delegated work for a particular owner. A completion guard checks the owner’s sealed requirements before closing it. |
| Existence and retention | A tombstone removes a record from normal listings. History retention determines which earlier mutations a reader can still inspect. Removing a prerequisite can release a dependency without recording successful completion of the removed task. |
