# Reviewing a plan in Beads and PIM

A reviewer agent finds a missing rollback check. After the planner agent revises the draft, an orchestrator agent needs to discover and claim the next review before dispatching implementation work. Beads inspired PIM's issue workflow. Both can track that work and hold a dependent task for approval. This comparison uses Beads v1.4.0. [Beads release](https://github.com/gastownhall/beads/releases/tag/v1.4.0) · [PIM plan review examples](../../examples/review-processes/README.md)

## Claim the review

In Beads, `bd ready --claim` selects and claims the first matching ready issue in one operation on supported backends. In PIM's issue app, `pim ready` lists eligible issues and the orchestrator chooses an ID for `pim claim`. In PIM's process app, `pim run ready RUN` lists available steps for one run and `pim run claim OCCURRENCE` claims a step. Once the claim succeeds the orchestrator sends the reviewer agent the draft revision, acceptance criteria and question for this review. [Beads ready command](https://github.com/gastownhall/beads/blob/v1.4.0/docs/cli-reference/ready.md) · [Beads claim interface](https://github.com/gastownhall/beads/blob/v1.4.0/beads.go) · [PIM issue tutorial](../tutorial/issues.md) · [PIM process tutorial](../tutorial/process.md)

## Hold implementation for approval

In Beads, a **gate** can wait for a person, timer, another bead, a successful GitHub Actions run or a merged pull request. A **formula** describes reusable work and produces an instance called a **molecule**. Two checks can run in parallel and a later task can wait for both. A **wisp** is an ephemeral workflow instance. [Beads gates](https://github.com/gastownhall/beads/blob/v1.4.0/docs/workflows/gates.md) · [Formulas](https://github.com/gastownhall/beads/blob/v1.4.0/docs/workflows/formulas.md) · [Wisps](https://github.com/gastownhall/beads/blob/v1.4.0/docs/workflows/wisps.md)

In PIM, implementation can depend on a review issue or a human approval gate. The orchestrator can record a reviewer agent's verdict in a reusable process, where a gateway selects the next route. Independent issues and separate runs can proceed concurrently. Parallel fork/join inside a single process definition remains a design objective. [Issue dependencies](../tutorial/issues.md) · [Process profile](../adr/0014-edn-documents.md)

## Send a revision back for review

Beads formulas support loops. The v1.4.0 compiler expands a fixed count or range into copies of the body. For an `until` loop it requires a positive `max`, emits the first iteration and records the condition and bound for a runtime executor. This describes compiler behavior. Execution through termination was unverified in this comparison. If the rollback step needs specialist review, **dynamic bonding** lets the caller attach another work graph at runtime. [Beads loop compiler](https://github.com/gastownhall/beads/blob/v1.4.0/internal/formula/controlflow.go) · [Fixed-count example](https://github.com/gastownhall/beads/blob/v1.4.0/examples/formulas/primitives/loop-count.formula.toml) · [Dynamic bonding](https://github.com/gastownhall/beads/blob/v1.4.0/docs/workflows/molecules.md#dynamic-bonding)

In PIM the orchestrator can mount a definition once and invoke it for different plans. A bounded review series records each subject revision and opens a new run for the next round. Retrying a failed step opens another attempt on the existing step. The orchestrator can invoke a specialist's procedure as a child run of a claimed step. Arbitrary loops and splicing steps into an active run are outside the shipped profile. [Mounts](../adr/0015-definition-mounts.md) · [Invocations](../adr/0016-invocation-bindings.md) · [Review rounds](../adr/0018-review-rounds.md)

## Find out which draft passed

Beads provides custom issue types, typed links and issue history. Callers can also use an optional append-only audit log for explicit agent and tool interactions. [Beads types](https://github.com/gastownhall/beads/blob/v1.4.0/docs/cli-reference/types.md) · [Graph links](https://github.com/gastownhall/beads/blob/v1.4.0/docs/core-concepts/graph-links.md) · [Audit records](https://github.com/gastownhall/beads/blob/v1.4.0/docs/cli-reference/audit.md)

A PIM issue can require a successful process review before closure. The review series records the draft, and the result identifies the attempt that supplied the verdict. Reopen the issue and its old approval remains in history. Closing it again requires a fresh seal and qualifying result for the new generation. On resuming the review, the orchestrator can follow recorded links to the rule or evidence behind the reviewer agent's verdict through PIM's guidance and provenance apps. An integrating client supplies any external ontology reasoning or GraphRAG retrieval. [Run outcomes](../adr/0017-run-outcomes.md) · [Completion guards](../adr/0019-completion-guards.md) · [App specifications](../pim-edn/appspec.md) · [Provenance](../tutorial/provenance.md)

## Embed the tracker

A Go host can open a Beads workspace through the public `beads.Storage` API. The default embedded Dolt database runs in-process, requires CGO and permits a single writer. Beads also supports server-backed operation. PIM exposes its Rust runtime through Python and Node. Python has helpers for mounts, invocations and review rounds. Node still lacks those helpers. [Beads library example](https://github.com/gastownhall/beads/tree/v1.4.0/examples/library-usage) · [Storage modes](https://github.com/gastownhall/beads/blob/v1.4.0/README.md#-storage-modes) · [Non-CGO builds](https://github.com/gastownhall/beads/blob/v1.4.0/beads_nocgo.go) · [PIM client coverage](../adr/0010-client-interfaces.md)
