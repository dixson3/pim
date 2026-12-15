# Architecture decisions

At an explicit review gate a human operator approves revision 2 of a plan. A week later an orchestrator agent resumes the work. It needs to find the accepted draft, the recorded decision and the next eligible task. To try the review in the issue and process apps, start with the examples. The records below explain how PIM preserves those answers. [Plan review examples](../../examples/review-processes/README.md) · [Tutorial](../tutorial.md) · [Architecture guide](../architecture.md)

## Which task is waiting?

*Start implementation* can depend on *Review the plan*. Renaming an issue preserves its ID and dependency. The issue app uses that relationship to decide readiness. A separate link can point to evidence the orchestrator includes with the draft when dispatching a reviewer agent. [ADR 0001 · Journal and identity](0001-journal-and-identity.md) · [ADR 0003 · Apps and graph operations](0003-apps-and-graph-operations.md)

## What does the orchestrator claim?

For an issue the orchestrator finds and claims an eligible task. For a process it claims one step of a particular run. That step is an **occurrence**, and its claim starts an **attempt**. The orchestrator dispatches the worker or external tool and records its report for the attempt. The client and document decisions describe how the CLI, Python and Node expose these operations and which process forms are supported. [ADR 0010 · Client interfaces](0010-client-interfaces.md) · [ADR 0014 · EDN documents](0014-edn-documents.md)

## Which run belongs to this plan?

Mounting a reusable review definition makes it available in a store. A named **hook** on an owning issue can bind that issue to its own run. After a restart the orchestrator looks up the binding to find the review already in progress. [ADR 0015 · Definition mounts](0015-definition-mounts.md) · [ADR 0016 · Invocation bindings](0016-invocation-bindings.md)

## Which result permits closure?

A success end can require the revision and decision record and identify the attempts that supplied them. The orchestrator can also run a bounded series of reviews on successive revisions. When it asks to close a guarded issue, PIM checks the requirements sealed for the issue's current generation. [ADR 0017 · Run outcomes](0017-run-outcomes.md) · [ADR 0018 · Review rounds](0018-review-rounds.md) · [ADR 0019 · Completion guards](0019-completion-guards.md)

## What survives a restart?

The store selection decision describes how a client finds its store and which backend needs an owner. It also records which stores a Rust build without the LadybugDB engine serves and how that build refuses the rest. The EDN store decision covers command replay, export, restore and the history that compression discards. The consumer contract specifies backend guarantees for retries, offline inspection and owner takeover. [ADR 0006 · Store selection](0006-store-selection-and-ownership.md) · [ADR 0021 · EDN file stores](0021-edn-file-stores.md) · [ADR 0020 · Consumer contract](0020-consumer-contract.md)

## Can a leaked secret be removed?

A worker's report can carry an API key into the journal, and from there into every export. On an `edn:` store the operator can replace the value with a fixed marker while compressing, which discards the store's history. The decision record lists the positions PIM replaces and the ones it refuses, what a recipient of each kind of file can still verify, and the copies the operator must find outside the store. `ladybug:` stores have no remedy today. [ADR 0022 · Removing journal values](0022-removing-journal-values.md)

For earlier proposals and their dispositions, see the [plan history](../plan-history.md).
