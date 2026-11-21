# Journal-authority implementation handoff

Status: six implementation stages were accepted; execution is blocked at `performance-retirement#1` after the frozen 64 MiB workload exhausted its native pool and the required parity target was absent. `verify-all` and `independent-acceptance` have not run. The driver is stopped; no criterion has been waived.

Under the operator's integration-first direction, the accepted macOS `documents-bindings#1` packages have been pinned separately and passed a bounded actual Momotron lifecycle probe. Controlled integration can proceed with that candidate while memory/layout optimization is deferred (`pim-6y3`). See the [integration handoff](../../research/005-memory-and-integration-readiness/README.md) for artifact hashes, measured scope and remaining owner/pending-outcome gaps. This does not accept the blocked stage, include its unaccepted source edits, or authorize landing/publication.

James Dixson approved the reviewed definition with **approve and proceed** on 2026-11-21. See [execution handoff](execution-handoff.md) and the native ledger for attempt history.

Publication update: candidate `ead5512` is published. This merge consolidates it with the primary planning/research records and the overview source-relocation fix. Deferred performance code and evidence are preserved separately on `wip/journal-authority-performance` (`4a9e0b8`); they are not accepted production changes.

Reviewed definition: `20351dbe74cc0427680a415c0c1ee5faec7d77636a4aa8c2b93082fcfd779bf1`.

- [Rendered workflow](plan.html)
- [Independent review](reviews/red-team-review-1-review-red-team-1.md): no blocking concerns; one optional readability note and four implementation obligations already covered by the plan. `verify-baseline` checks frozen source hashes and every required archive member's content before product edits.

James Dixson selected the second recovery approach: persist the exact original command before applying it to Ladybug. This is a recorded architectural re-scope after two failed repair successors. Earlier failures stay blocked.

## Review the concrete change

- [Implementation contract](plan-assets/journal-authority-contract.md): authoritative Git command ref, synchronization, uncertain outcomes, native application, freshness, documents and resource limits.
- [Execution definition](plan.yaml): nine serialized stages, including baseline preservation, frozen full verification and independent acceptance.
- [Git implementation assessment](references/git-journal-assessment.md): existing `gix` infrastructure and the durability work still required.
- [Application/API map](references/materialization-map.md): exact-event staging, typed outcomes, clients and document semantics.
- [Frozen numerical budget](plan-assets/performance-budget.json): unchanged thresholds, adopted for the complete journal-plus-native path on plan approval.
- [Verifier self-tests](reviews/verify-selftest.json): 25 bounded synthetic cases; no native experiments or builds.

One journal publication commits all command events, clocks/metadata and frozen result. A separate native transaction applies the complete command and its applied-head marker. A native failure after journal commitment is **committed, materialization pending**; it does not reject the command. New writes stop until catch-up, and default reads cannot claim an older graph is current. Client-generated tokens and stored results support exact retries.

The default becomes Git authority plus Ladybug graph. Explicit `git:` remains distinct. SQLite stays retired, the native engine pin stays fixed, and current native-authoritative stores are not automatically migrated or discarded. Full authority backups preserve command receipts; ordinary EDN event transport does not implicitly promise that.

There is one implementation approval gate after review; no second routine resource/design gate is added. Demonstrated infeasibility, missing platform durability, exhausted budgets or scope changes still stop execution. The previous 10k/20k fixture, 500-mutation commands and numerical limits remain required, including journal synchronization/storage costs.

The original execution grant excluded product commits and publication. The operator subsequently authorized publishing the tested candidate, installing it in user scope, merging it into main and synchronizing remaining work. Real-store migration remains outside this work; blocked acceptance criteria have not been waived.

Overview disposition during authoring: no change to the existing product overview yet. This bundle records the operator-selected replacement and pending implementation approval; the command-journal stage explicitly amends ADRs and overview with selected/implemented status. Existing overview pages must not present this unimplemented proposal as delivered behavior.
