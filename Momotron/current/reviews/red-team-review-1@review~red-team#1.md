---
type: Review
okf_spec: MOMOTRON-PLAN
description: Independent red-team review of candidate revision 1 against the approved scope.
---
# Red-team review

**Route** `revise`. The mechanical conformance review reports zero concerns. The following failures follow from the published task and role contracts. They are review scenarios, not product runs.

| ID | Class | Severity | Evidence and failure scenario | Consequence | Minimum fix |
|---|---|---|---|---|---|
| RT-1 | BLOCKING | high | Dispatch `plan.yaml` step `implement` to its declared `executor.role: controller`. `processes/_roles/controller.md` requires a submitted worker result and check results as input and requires a decision as its only output. `implement` is the first task and has no worker predecessor. | A role-following executor has no submission to assess and cannot deliver implementation through its specified response. `verify` depends on this step. | Assign `implement` an implementation-capable worker role that can coordinate the disjoint work. Reserve the decision contract for assessment of a submitted result. |
| RT-2 | BLOCKING | high | `references/scope.md` requires preservation of actual user data outside the checkout when retiring tracking infrastructure. `plan.yaml` step `implement` says only “Preserve real data.” Consider copying a live store to a backup directory inside the checkout and retiring the tracker. Neither `criteria.current` nor `criteria.apps` examines the backup location or its contents. Removing that checkout would remove the only copy. | Tests on fixtures and the calculator can pass while the operator loses real tracker records. | Before retirement, require the master session to create a recoverable copy outside the checkout and reopen it to confirm the expected records. Keep the original intact if this fails. |
| RT-3 | BLOCKING | medium | `references/scope.md` requires retained plan objectives to be documented in ADRs. `plan.yaml` assigns broad ADR and historical-document work, while `verify.description` checks retired references, links, commands and the calculator. Remove a legacy plan with a still-current objective absent from the ADRs. The reference scan can become clean and both published criteria can still hold. | An accepted objective disappears from current specifications during the requested pruning. | Before deleting plan material, compare its retained objectives with the surviving ADRs and carry over any missing objective. Include that comparison in `verify`. |
