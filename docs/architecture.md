# How PIM carries out a handoff

An agent asks whether it can publish the calculator. What happens between that question and the moment another agent sees the task as claimed? The [walkthrough](overview/walkthrough.md) follows the people and workers involved. Here is the same handoff inside PIM.

## Read the plan in the right namespace

The caller selects a store and a namespace. Think of the namespace as the part of the graph where a particular set of rules applies. In the calculator example, the issue app in `work` understands tasks, dependencies and gates. The process app in `reviews` understands steps, attempts and outcomes. A relationship from a release gate can identify the review run it depends on. The guidance and provenance apps hold the rule and evidence that explain the release. They share a store, so a caller can follow a record across these boundaries. [Calculator example](../examples/calculator/README.md) · [Apps and graph operations](adr/0003-apps-and-graph-operations.md)

The core gives each node and each typed edge an identity. Renaming a task leaves its dependencies intact. A client can remove one dependency by its edge ID without removing either task. The bound app supplies the meaning of the relationship. For example, the issue app follows a `blocks` edge from the task being considered to the prerequisite it needs. Creating a node through a bound app records the app revision under which it was created. [Journal and identity](adr/0001-journal-and-identity.md) · [Shipped issue rules](../apps/issue.app.edn)

## Ask for work, then claim it

The CLI, Python and Node high-level clients call a shared Rust application runtime. When a client asks for ready issues, the runtime applies the bound app's rules to the current graph. A view can hide approval gates from the task list and still count an unresolved gate as a blocker. When the client submits a claim, the app checks the task again. A successful claim changes its state and records the actor. The caller can now hand the task to its worker. [Shared client interfaces](adr/0010-client-interfaces.md) · [Readiness rules](../crates/pim-core/src/appspec/readiness.rs)

For a process, the caller first loads a reusable definition. A named **mount** identifies the definition and its revision in the store. Starting a run creates a separate occurrence for each element. Claiming an occurrence opens an attempt. If a worker reports a failure and retries, the run retains both attempts. A **hook** lets a task delegate review to a particular run. Repeating the invocation with the same owner, generation and inputs lets a returning caller find that run again. [EDN documents](adr/0014-edn-documents.md) · [Definition mounts](adr/0015-definition-mounts.md) · [Invocation bindings](adr/0016-invocation-bindings.md)

## Record the check before releasing the next step

A worker performs the external action, such as running the calculator tests. It reports a result for an identified attempt. If the acknowledgement is lost, resubmitting the same attempt and result can recover it without recording a second completion. This guarantee covers the report to PIM. A worker that publishes a file or sends a message still owns retries of that external action. Consumers check the versioned capability manifest before relying on an operation. The current contract is version 3. [Consumer contract](adr/0020-consumer-contract.md)

The calculator's release gate waits for approval of the passing attempt. Other plans can require an output from a successful run, insist on an independent reviewer for a revised draft, or guard an epic so it closes only after its required hooks succeed and its live children close. These checks answer different questions. A task may be ready to **start** even though it has outstanding conditions to **finish**. [Run outcomes](adr/0017-run-outcomes.md) · [Review rounds](adr/0018-review-rounds.md) · [Completion guards](adr/0019-completion-guards.md)

## Reopen the store and explain the decision

Another agent needs to see the committed approval after the first agent exits. New projects use an `edn:` store. The client takes a local file lock, reconstructs the graph from the stored snapshot and subsequent commands, and appends each accepted command to a hash-chained log. Git worktrees share a default store. An existing Ladybug directory at the old default location takes precedence, and project configuration or an explicit store locator can select another store. A `file:` address locates an interchange document, such as a process definition. [Store selection](adr/0006-store-selection-and-ownership.md) · [EDN document reference](pim-edn/README.md)

With a persistent `ladybug:` store, a single owner serializes writes, commits commands to its journal, then applies the events to the queryable graph. Readers can check whether the graph has caught up. Ladybug still uses its deprecated private Git command journal. The standalone `git:` backend was retired. For EDN stores, `pim compress` keeps the current graph and discards earlier command history. Export before compression when an audit needs those individual commands. An export can be inspected offline, restored or forked under a fresh identity. Ladybug also supports takeover once the original store is retired. [Journal and identity](adr/0001-journal-and-identity.md) · [EDN file stores](adr/0021-edn-file-stores.md) · [Consumer contract](adr/0020-consumer-contract.md)

The returning agent can now ask two different questions of the same store. “Can I publish?” follows dependencies and evaluates the gate. “Why did we allow publication?” follows the approval back to a run, an attempt and the evidence behind a claim. The [decision guide](adr/README.md) maps each part of that path to its governing contract.
