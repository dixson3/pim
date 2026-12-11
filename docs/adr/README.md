# Architecture decisions

Start with the question an agent is trying to answer. These decisions define the contracts behind the [walkthrough](../overview/walkthrough.md) and the [architecture guide](../architecture.md).

## What connects this task to the work it needs?

[ADR 0001](0001-journal-and-identity.md) explains how nodes, edges and events keep their identities as the graph changes. [ADR 0003](0003-apps-and-graph-operations.md) explains how the app bound to a namespace gives those records meaning. Together they explain how a release can keep referring to the same prerequisite after someone edits its title.

## How does a caller pick up the right step?

[ADR 0010](0010-client-interfaces.md) describes the CLI, the high-level Python and Node clients, the raw interfaces and their coverage gaps. [ADR 0014](0014-edn-documents.md) defines the EDN process vocabulary, including which BPMN constructs a caller can use. [ADR 0015](0015-definition-mounts.md) explains how one store can hold revisions of a reusable definition. [ADR 0016](0016-invocation-bindings.md) explains how an owner can call that definition through a hook and find the same invocation after an interruption.

## Which result lets the plan advance?

[ADR 0017](0017-run-outcomes.md) defines successful and exceptional ends, output contracts, cancellation and retry exhaustion. [ADR 0018](0018-review-rounds.md) preserves successive reviews of a changing draft. [ADR 0019](0019-completion-guards.md) explains how a guarded owner checks its current generation's required hooks and children before closing. These decisions let a reader distinguish an attempted check, a successful check and an accepted revision.

## What will another agent see tomorrow?

[ADR 0006](0006-store-selection-and-ownership.md) specifies how a client selects a store and when a store needs an owner. [ADR 0021](0021-edn-file-stores.md) describes the EDN command log, export, restore and what compression discards. [ADR 0020](0020-consumer-contract.md) states what a caller can rely on when it reconnects, retries a report, inspects an export offline or takes over a Ladybug store.

For an executable example, follow the [application tutorials](../tutorial.md). The [plan history](../plan-history.md) records earlier proposals and their dispositions.
