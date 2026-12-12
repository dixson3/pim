# Why an orchestrator needs case memory

Suppose an operator asks an agent to prepare a release with a rollback plan. The first reviewer finds that the draft names the person who initiates rollback but leaves out who verifies recovery. The operator asks for a correction. When a different agent takes over tomorrow, it needs the outstanding requirement, the draft that failed, the finding, and who can approve the replacement. A copy of the latest draft answers only one of those questions.

A **case** is the work of resolving one request through a decision or handoff. The **orchestrator** is the client responsible for deciding what to do next. In this design it keeps two kinds of memory in PIM. **Plan memory** holds the case-specific commitments, dependencies, assignments and open questions. **Process memory** holds procedures the orchestrator can use again, together with distinct records of what happened each time it used them. The case can grow as people learn more. A run of a procedure has a defined subject, a bounded set of steps and a result. An issue epic and its related records can represent a case in the shipped apps. [Issue app](../../apps/issue.app.edn) · [Process tutorial](../tutorial/process.md)

## How one case grows

| Event in the illustrative release case | What the orchestrator records | What the next person can recover |
| --- | --- | --- |
| An operator requests the release. | Create an epic, a draft task and an approval task that depends on the draft. Record the release criteria and a reference to the proposed revision. | The goal, the current assignment and the prerequisite for approval. |
| A reviewer finds the missing verifier. | Record the finding against the draft that was read. Add a task to identify the verifier, link it to the issue where it was discovered and make approval depend on it. | Why the plan acquired another task and what would unblock approval. |
| The planner submits a corrected draft. | Preserve the first finding and disposition. Give the review procedure the replacement revision. Record the reviewer’s report and the operator’s decision against that revision. | Which version received which answer, who reported it and whether any work remains. |
| Another agent takes over for release. | Follow the approval issue to its deciding run, its outputs and the cited evidence. Claim the release task when it becomes eligible. | The approved instructions and the basis for acting on them. |

The issue app supplies parent, dependency and `discovered-from` edges. The orchestrator chooses which new obligations a finding creates. A small case can track the whole review with issues and comments. When several cases need the same conformance check, independent reading and approval, the orchestrator can mount one review definition and start a separate run for each review. The shipped plan review shows the correction and approval paths for one draft. [Issue tutorial](../tutorial/issues.md) · [Plan review example](../../examples/review-processes/plan-review.md)

## Reuse a procedure across cases

A checklist can tell a worker to verify that the rollback plan names a verifier. The run record lets an operator find who checked *this revision*, which instructions they used and what they returned. The reusable definition supplies the instructions and routes. The invocation identifies the calling issue and the inputs. The attempt records a particular worker’s result. A second issue can use the same definition and still require its own result. In the calculator fixture, `arithmetic` and `wire` both require the shared test and code-review procedures. A test of the arithmetic function alone cannot establish what a user sees in the browser. [Calculator plan and checks](../../examples/calculator/README.md) · [Invocation bindings](../adr/0016-invocation-bindings.md)

## Give the next worker enough context to decide

For the rollback review, the orchestrator might retrieve the release policy from a document system and the candidate from source control. Retrieving the facts and source material the worker needs now is **grounding**. The same policy revision becomes part of **case memory** when the orchestrator records which passage the reviewer relied on. A rule in PIM can identify the required check. A provenance claim can identify the observation that supports or challenges it. A reference and a digest can identify the exact external report. The document system or artifact store supplies its bytes. [Guidance tutorial](../tutorial/guidance.md) · [Provenance tutorial](../tutorial/provenance.md) · [Graph identity and references](../adr/0001-journal-and-identity.md)

At handoff the immediate question is “may this issue close?” Months later it may be “why did we approve that release?” The first calls for a guard over the current case. The second calls for a retained record of the decision and retrievable versions of its supporting material. An organization could also curate selected cases for training or evaluation, for example pairing the deficient draft with the finding and approved correction. Selection, permission to reuse the material, preparation of examples and model training belong to that organization. PIM supplies the recorded relationships and export. [Completion guards](../adr/0019-completion-guards.md) · [Store retention and export](../adr/0021-edn-file-stores.md)

The next chapter follows an issue through its procedure, the attempt that produced its decision and the archive a later reader can reopen. [Architecture](../architecture.md)
