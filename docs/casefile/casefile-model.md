---
type: Design Proposal
title: Casefile ownership and execution model
---

# Casefile ownership and execution model

A Casefile (also called a case or plan here) holds one request, its subject, obligations, decisions and retained evidence. The proposed planner selects versioned processes and guidance and records a graph of bespoke and instantiated issues. The plan can grow as workers discover new obligations. Cases taking minutes and cases lasting weeks use the same lifecycle.

| Record | Identity and behavior |
| --- | --- |
| Casefile | Stable ID and subject, authorized participants, owned work and terminal decision. The store hosts many cases. |
| Reusable definition | Shared, versioned process or formula with a semantic digest. Each case may invoke it repeatedly. |
| Invocation | A caller, subject, definition revision, parameters and invocation request identity. Its generated tasks belong to this case. An intentional repeat links to its predecessor and trigger. |
| Task and attempt | A task is an obligation. An attempt identifies an assignment, worker, inputs and result. Multiple attempts can resolve to one deciding result. |
| Guidance binding | An ordered or otherwise deterministically resolved collection of resource references at case, epic, process or issue scope. Dispatch freezes the effective manifest and its origins. |
| Resolution | Outcome, actor, attempt, time and evidence supporting the decision. Evidence may be an artifact, a policy passage, a human answer or a tool observation. |
| Gate | Durable wait or decision with a subject, expected response, authority and disposition. A waiver retains its rationale and original requirement. |

## Write and read boundaries

Every case-owned record carries its case identity. Validate ownership at claim, traversal, dispatch, submission, intervention and export. Shared immutable definitions and permitted external resources can be referenced across cases. A membership label alone cannot authorize a write. The application also isolates worker context, artifact staging and retrieval permissions. Authorized oversight spanning multiple cases needs its own read and intervention policy.

Accepting a resolution checks the actor, current attempt and required evidence. The deciding outcome, evidence bindings, task transition and released obligations share one authoritative commit. External uploads can precede that commit. A repeated accepted request returns its original acknowledgment. An old attempt can remain inspectable without advancing the case. Opting into a Casefile must define how raw writes and alternate clients are prevented from bypassing these rules.

## Export boundary

A case archive selects its owned records in both relationship directions, explicitly pinned shared revisions, the deciding history and an artifact manifest. A reference identifies the locator, version or digest, section and access or retention expectations. Offline inspection reports unavailable material. A self-contained export includes the promised bytes. Reject an archive missing required relationships or evidence and preserve the distinction between a derived case archive and a whole-store authority backup. Define restore, fork and redaction semantics before claiming historical replay fidelity.

## Starting point in PIM

PIM already has digest-identified mounts, invocation bindings, attempt-aware outcomes, completion guards, provenance relationships, and whole-store EDN export. First-class case membership, selective shared-store export and distributed service enforcement are proposals. The calculator archive demonstrates recovery of a packaged run. It provides a baseline for the new multi-case acceptance scenarios. [Mounts](https://github.com/dixson3/pim/blob/main/docs/adr/0015-definition-mounts.md) · [Invocation bindings](https://github.com/dixson3/pim/blob/main/docs/adr/0016-invocation-bindings.md) · [Run outcomes](https://github.com/dixson3/pim/blob/main/docs/adr/0017-run-outcomes.md) · [Guards](https://github.com/dixson3/pim/blob/main/docs/adr/0019-completion-guards.md) · [Store archives](https://github.com/dixson3/pim/blob/main/docs/adr/0021-edn-file-stores.md) · [Calculator case](https://github.com/dixson3/pim/blob/main/examples/momotron-calculator/README.md)
