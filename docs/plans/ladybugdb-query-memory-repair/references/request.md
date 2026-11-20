# Repair planning request

Operator request, verbatim:

> lets use momotron to develop a plan into investigate and repair the query/write paths and memory requirements

This follows the blocked `defaults-retirement` stage of `ladybugdb-option-b`. Seven predecessor stages were accepted, but the default 64 MiB pool failed the required history workload. A 512 MiB characterization completed with very large query/write regressions. The implementation is uncommitted in the isolated checkout; the primary checkout contains separate user work.

This request authorizes developing the repair plan. It does not approve repair execution, accept the regressions, increase resource defaults, resume the predecessor, land changes, publish packages or migrate real stores. The earlier request to bring the implementation plan through reviews to final approval continues to govern preparation of this linked repair candidate. Fresh final approval is required for this successor.

Use the existing approved Option B invariants and remaining obligations. Do not silently reopen all seven accepted stages or treat their receipts as acceptance of the final repaired state. Preserve their work and rerun the affected contracts. Complete retirement and independent final acceptance within the successor; the predecessor remains blocked historical evidence, never retroactively marked successful.

The predecessor requested Opus 5.5 controller/worker execution through ACPX. Preserve that preference for any later authorized execution. A worker must collect its background results and write its required result before ending its ACP turn.
