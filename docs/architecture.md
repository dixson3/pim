# How PIM records a document review

An editor changes the installation guide and the migration guide. Both changes need the same independent review. Two reviewers can work at once. If one asks for a revision, the orchestrator must know which document to return to its editor. When a reviewer accepts, someone reading the plan a week later should be able to tell *which revision* passed. Here is how those facts fit together in one PIM store.

## Give each kind of work its rules

The orchestrator opens a store and selects a namespace. It binds the `work` namespace to the issue AppSpec and uses it to create an epic for the manuals and a task for each guide. In a second namespace, `reviews`, the process AppSpec supplies tasks, sequence flows, runs and attempts. The CLI and the high-level Python and Node clients use the same Rust runtime to interpret these bindings. [App and graph operations](adr/0003-apps-and-graph-operations.md) · [Client interfaces](adr/0010-client-interfaces.md)

Underneath both apps is a graph of nodes with properties and labels, and edges with their own identities, types, endpoints and properties. The graph accepts open-ended kinds. An AppSpec gives one namespace a vocabulary and constrains how its records can change. For instance, an issue task requires a title. A `parent-child` edge points from that task to its epic, while a `blocks` edge points from the waiting issue to its prerequisite. Creation records the app name and spec hash on the node. Renaming a guide leaves its task ID and edges intact. [Issue AppSpec](../apps/issue.app.edn) · [Graph identity](adr/0001-journal-and-identity.md)

## Mount the review once and use it for both guides

The file `review-rounds.edn` includes a process named `round`. It has a start, one reviewer task and an end that requires a string output named `verdict`. The orchestrator loads the definition with `pim graph mount docs/tutorial/review-rounds.edn --as reviews-v1`. PIM creates the definition nodes and their internal links together. The process now has a mounted alias, `reviews-v1#round`, and a content digest. Mounting that same file again under the same name finds the existing definition. [Review definition](tutorial/review-rounds.edn) · [Definition mounts](adr/0015-definition-mounts.md)

The orchestrator enables a completion guard on each issue and seals a required hook named `review` under the plan `manuals`. A hook names work the owner delegates. The owner here is the issue for one document. To start its first review, the orchestrator identifies that issue, the mounted process, the hook and the revision to read. This example uses the installation issue’s ID in `INSTALL` and an upper bound of three rounds.

```bash
pim --namespace reviews run repeat 'reviews-v1#round' \
  --owner "$INSTALL" --owner-namespace work --plan manuals --hook review \
  --subject installation-v1 --by editor --independent --max-rounds 3
```

The migration issue gets a separate run of the same definition. Each run pins the definition it started from and creates one **occurrence** per element. The two reviewers therefore have distinct occurrences of the same reviewer task. Repeating the installation request while that round is active returns its existing run. For a single delegated run, `run invoke` provides the corresponding operation. A claimed process occurrence can also own a child invocation, so an orchestrator can select a child process while the parent is running. [Process profile](adr/0014-edn-documents.md) · [Invocation bindings](adr/0016-invocation-bindings.md) · [Review rounds](adr/0018-review-rounds.md)

## Claim the work and record the answer

In `work`, `pim ready` lists eligible issues. The orchestrator claims an issue in a separate write. Issue revision 2 checks for blockers and an existing assignment to someone else before recording the assignee and `in_progress`. In `reviews`, `pim run ready RUN` instead lists the actionable occurrences of a particular run. `run claim` opens a numbered **attempt** on an occurrence. The orchestrator gives its worker the instructions and document revision. A worker can review the installation guide while a second worker reviews migration. [Issue workflow](tutorial/issues.md) · [Process runtime](../crates/pim-app/src/process.rs)

Suppose Alice reports `{"verdict":"revise"}` for `installation-v1`. The editor changes the guide and the orchestrator submits `installation-v2` on the same hook. PIM opens a second round with its own run and retains Alice’s attempt. Bob reads the new revision and reports `{"verdict":"accept"}`. The orchestrator calls `run repeat` with that revision to record acceptance. The independent-review rule refuses a claim by the actor who submitted the revision. The three-round limit prevents endless rework. The success output records the occurrence and attempt that produced Bob’s verdict. [Review and retry tutorial](tutorial/process.md) · [Output contracts](adr/0017-run-outcomes.md)

The guard on the installation issue can now permit closure. The migration issue still awaits its own review. Reopening a guarded issue advances its generation, so the next edit needs a fresh seal and review. Readiness tells the orchestrator when work may start. The guard checks the evidence again when the orchestrator closes the issue. [Completion guards](adr/0019-completion-guards.md)

## Follow the decision across apps

A reviewer may also need the policy that requires a second reader. The orchestrator can follow a `related` edge from the issue to a claim in a `provenance` namespace. The claim can identify its source and supporting evidence. A `guidance` namespace can hold the active review rule. A caller can attach a reference to the policy revision, record the context it sent, and add a comment explaining a judgment. Those links let the next reader reconstruct Bob’s reasoning if he or the orchestrator recorded it. The enforced review requirement comes from the sealed hook. [Cross-namespace edges](pim-edn/composition.md) · [Provenance](tutorial/provenance.md) · [Guidance](tutorial/guidance.md)

## Recover the work after a restart

A new project normally uses an `edn:` store. A write takes a local file lock and appends the events of its transaction as a hash-chained command. Commands go into the store file by default, or into a matching `NAME-log.edn` sidecar. On open, PIM folds the saved snapshot, if present, and the subsequent commands back into a graph. The mounted definition, issue IDs, round subjects, attempt IDs, verdicts and comments survive that replay. The input definition describes the review. The store files record what actually ran. [Store discovery](adr/0006-store-selection-and-ownership.md) · [EDN store and replay](adr/0021-edn-file-stores.md)

A returning orchestrator can inspect the issue’s guard, its hook history and the verdict’s producing attempt before deciding what still needs work. For a historical audit, export the store before `pim compress` discards the earlier commands, their individual actors and timestamps. The alternative `ladybug:` backend uses a single owner, a private Git command journal and a materialized graph. Its command receipts can resolve a request after an acknowledgement is lost. On `edn:`, a returning worker can retry a process report with its attempt ID and result digest. That protects the PIM record. The worker must make its own external effects safe to repeat. Contract version 3 publishes these capabilities by backend. [EDN store tutorial](tutorial/edn-store.md) · [Journal authority](adr/0001-journal-and-identity.md) · [Consumer contract](adr/0020-consumer-contract.md)
