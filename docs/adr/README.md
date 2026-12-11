# Architecture decisions

An orchestrator uses the same graph to ask several different questions. Which issues can a worker claim? Which run of the review process belongs to this draft? What evidence allowed the release? The decisions below specify the records and commands behind those answers. [Offline documentation](../overview/index.html) · [Architecture guide](../architecture.md)

## What connects this task to the work it needs?

[ADR 0001](0001-journal-and-identity.md) explains how nodes, edges and events retain their identities when a title or property changes. [ADR 0003](0003-apps-and-graph-operations.md) explains how a namespace's AppSpec gives those records meaning. The issue app uses a dependency edge to determine readiness. A link from an issue to a provenance claim gives a worker context for its decision.

## How does a caller pick up the right step?

[ADR 0010](0010-client-interfaces.md) describes how an orchestrator uses the CLI or embeds the Rust runtime through Python and Node. The worker claims an issue with `claim` or a process occurrence with `run claim`. The decision also identifies commands available only through the CLI. [ADR 0014](0014-edn-documents.md) defines the supported process vocabulary and separates a reusable process definition from a run, an occurrence and an attempt.

## How can several issues use the same review process?

[ADR 0015](0015-definition-mounts.md) explains how to mount a reusable definition in a store that already holds a plan. [ADR 0016](0016-invocation-bindings.md) explains how each owning issue can invoke a distinct run of that definition through a named hook. When the orchestrator restarts, it can look up the run bound to the issue.

## Which result lets the plan advance?

[ADR 0017](0017-run-outcomes.md) defines successful and exceptional ends, required outputs, cancellation and retry exhaustion. [ADR 0018](0018-review-rounds.md) describes bounded child runs for reviewing successive drafts. [ADR 0019](0019-completion-guards.md) explains how an issue can require both closed children and a successful review of the current revision before it can close.

## What will another agent see tomorrow?

[ADR 0006](0006-store-selection-and-ownership.md) specifies how a client selects a store and when a store needs an owner. [ADR 0021](0021-edn-file-stores.md) describes the EDN command log, export, restore and what compression discards. [ADR 0020](0020-consumer-contract.md) states what a caller can rely on when it reconnects, retries a report, inspects an export offline or takes over a Ladybug store.

For an executable example, follow the [application tutorials](../tutorial.md). The [plan history](../plan-history.md) records earlier proposals and their dispositions.
