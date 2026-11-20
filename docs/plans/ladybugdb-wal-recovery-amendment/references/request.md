# Operator request and authority

Verbatim request: **develop and review the amendment**.

The operator selected development and review of a recovery-design amendment after the controller blocked `ladybugdb-query-memory-repair` at `product:repair-queries#2` for intermittent torn-WAL recovery refusal. This authorizes research, plan authoring and independent planning review. It does not approve implementation, enable permissive replay, waive crash tests, change the native engine, or restart either predecessor.

The goal is to determine whether and how isolated-copy recovery can preserve every acknowledged transaction while refusing corruption that cannot be safely classified. An incomplete final record is not by itself proof that the record was never acknowledged. Successful `verify()` on a recovered prefix is not proof that a later acknowledged transaction was not lost.

Keep the existing dirty implementation and both blocked predecessors intact. Original C1–C10 and all still-outstanding query/write/performance/package/retirement obligations remain required. Previously approved resource limits remain the proposal baseline; any additional durability mechanism must include its measured costs and require explicit approval of the resulting design and budget.

Use the Momotron successor and designated approval process. Preserve the execution preference for separate pi ACPX Opus 5.5 controller/workers after approval. Existing operational-mitigation authority does not authorize resolving this design block or executing this unapproved successor.
