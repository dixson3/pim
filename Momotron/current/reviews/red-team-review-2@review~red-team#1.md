---
type: Review
okf_spec: MOMOTRON-PLAN
description: Independent review of candidate revision 2 against the three findings from review 1.
---
# Red-team review, revision 2

**Route `revise`.** RT-1 and RT-3 are addressed. RT-2 still permits deletion of the source before anyone checks the backup. The dependency review (`reviews/conformance-20261121T231206515491Z.md`) reported zero mechanical concerns.

| ID | Class | Severity | Evidence and failure scenario | Consequence | Minimum fix |
|---|---|---|---|---|---|
| RT-2 | BLOCKING | high | `references/scope.md` requires preservation of actual user data outside the checkout. `plan.yaml`, `implement.description`, requires external backup readback **before accepting** retirement. Follow this sequence with a temporary tracker containing a known record: attempt a backup outside the checkout, remove the original during cleanup, then reopen the copy for acceptance. If the copy is incomplete, `verify.description` can detect the missing record only after the original is gone. | Rejecting cleanup at verification cannot recover the missing record. | In `implement.description`, require the master session to reopen the external copy and confirm the expected records **before removing the original**. On failed readback, leave the original intact. The existing controller check suffices. |

## Closed findings

- **RT-1.** `plan.yaml`, `implement.executor.role`, now assigns implementation to `worker`. `verify.depends_on` requires the implementation result before `verify.executor.role` dispatches the controller. This supplies the predecessor missing in revision 1.
- **RT-3.** `plan.yaml`, `implement.description`, requires an inventory of every former product plan objective with its surviving ADR or disposition. `verify.description` requires the controller to check that inventory against the checkout and return discrepancies for repair. An omitted objective now violates an explicit deliverable.
