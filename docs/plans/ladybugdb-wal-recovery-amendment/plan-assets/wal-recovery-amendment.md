# Proposed amendment: witnessed recovery of incomplete WAL tails

Status: proposed, unimplemented, awaiting successor approval. This document is the recovery policy envelope for the successor, not authorization to alter either predecessor.

## Decision and authority

Replace the rejected idea of inferring “unacknowledged” from malformed WAL bytes with a candidate **durable commit witness** protocol. An intact witness is independent validation metadata for the native journal; it is not a second event journal, redo log or authority from which to synthesize events. A missing or contradictory witness causes refusal, not reconstruction.

Approval of this plan authorizes bounded proof work first. It does not authorize shipping a witness or permissive replay immediately. A fresh `resource-decision` gate must approve the resulting exact protocol and resource-budget hashes after proof. Failure to establish the protocol ends in an honest block. No automatic native-engine switch, weaker test or fault-model reduction is a fallback.

This amendment has precedence over the inherited repair contract only for: (1) the bounded proof work below; (2) proposing a required PIM-envelope feature and independent durability metadata; (3) conditional removal of a classified uncommitted suffix from an isolated candidate, while retaining the complete original; and (4) revalidation of recovery and query changes. Native version v0.22.3/storage version 49, original immutable events, native command atomicity, identity, provenance, app pins, deterministic Rust reduction and all original C1–C10 remain binding. The existing performance budget is the starting proposal, not permission to silently increase any limit.

Both predecessor ledgers remain blocked historical records. The current dirty implementation includes unaccepted query changes: preserve it and revalidate it, never reset or import primary source over it. `predecessor` means the immediate query/memory repair bundle; `original` means the initial Option B bundle. Neither is writable.

## Established facts and limits

The source review in `references/recovery-investigation.md` establishes an information limit: identical surviving database/WAL bytes can arise from an interrupted unacknowledged append or from later truncation of an acknowledged append. A valid COMMIT boundary, checksums, contiguous surviving events and `verify()` cannot independently prove history completeness. The engine's commit/durable counters are in memory. Non-strict replay catches broader failures than a narrowly classified incomplete tail and can truncate its input.

The three preserved refusal fixtures recovered acknowledged prefixes in experiments, but lack production witnesses and do not prove a general salvage policy. Full fixtures are now archived with per-file hashes under `references/recovery-block/`; do not open originals. The report labels the 3/17 suite failures as idle runs with suite-internal concurrency; only the separate probe used ten external load processes. Timing exposure is a hypothesis, not a proven read-path defect. Source inspection has not independently established binary/source equivalence.

## Candidate protocol to prove

### Witness meaning and acknowledgement ordering

The proposed witness binds store UUID, required envelope feature/version, generation, a monotonic native commit identity and a cryptographic digest covering ordered original history plus command/receipt identity needed to detect omitted acknowledged effects. Define canonicalization, empty/no-event commands, maintenance metadata, request IDs and hash-chain continuity explicitly. A digest stored solely inside the same vulnerable native transaction is insufficient.

All mutation paths must obey one serialized ordering under existing exclusive owner/write coordination:

1. Stage the complete command and atomically commit its original events, graph, clocks, hidden metadata and request receipt in the native transaction.
2. Establish what native commit actually became durable. A post-commit checkpoint error is an unknown outcome until positively reconciled; an English error string is not proof.
3. Durably replace the witness using a proven file-write, sync, atomic-replace and directory-sync protocol. The prior intact witness must survive a process interruption before replacement. The proof must specify platform semantics, failed sync/rename states and recovery generation handling.
4. Only then return successful acknowledgement. Direct Rust APIs, owner responses, installed language bindings and idempotent receipt retries all obey this rule. A stored native receipt alone cannot bypass an incomplete witness publication.

Witness publication failure after native commit returns a typed unknown outcome and blocks further acknowledgements/writes until reconciliation; it must not roll back an already committed command or report success. Keyed retries must reconcile native receipt and witness before success without duplicating effects. Unkeyed requests retain explicit unknown/reconciliation behavior and are never silently replayed.

The witness records a conservative durability floor, not proof the client received a reply. Complete native commits beyond it may have lost responses and must be retained. The witness cannot reconstruct missing data. Clarify how every fully committed transaction remains preserved even beyond that floor; if a damaged suffix could contain such a commit and the available evidence cannot exclude it, refuse unchanged. Do not substitute “not witnessed” for “not committed.”

### Admission and isolated recovery

Validate identity, envelope feature/version, native version, file identities and exclusive ownership before interpreting recovery artifacts. A witness-required store with missing, malformed, mismatched or ambiguous witness is refused unchanged. Never downgrade it to the legacy policy. A legacy store without the feature keeps strict recovery/refusal; do not manufacture a witness from a salvaged prefix. New-format creation, clean admission, rebuild/restore and explicit future conversion rules must be specified; no live-store migration is authorized.

For a witness-bearing store with an ordinary active WAL or checkpoint/shadow artifacts, first preserve an immutable complete source image and content hashes. Work only on a private candidate under the maintenance lock. Bound parsing lengths, allocations and candidate disk use. Classify the native record/checkpoint structure and prove the candidate contains the witnessed history and all complete later native transactions. Missing history at a clean COMMIT boundary must also fail witness validation.

A candidate may remove only a suffix positively classified as an incomplete uncommitted append under the approved fault model. Earlier checksum corruption, a later valid commit after the bad region, malformed lengths/headers, unsupported checkpoint combinations, witness mismatch or inability to classify are refusal cases. `throw_on_wal_replay_failure=false` plus `verify()` alone is prohibited. Prefer strict replay of an explicitly bounded candidate; if the pinned API cannot support the necessary classification, report infeasible. No ad hoc native WAL parser ships without format fixtures and adversarial tests against the pinned binary.

Run mandatory original-journal fold, full graph/hidden metadata/clock/app/receipt checks on the candidate; validate its witness independently. Publish the database, required envelope, witness and recovery-generation state as one recoverable protocol. Interruptions before, during and after publication must select a verified old or new generation, never a mixture. Existing recovery intent/backup handling may be reused only after proving witness coverage. Retain the untouched source image through successful reopening and explicit disposition; refuse rather than delete it to meet a disk limit. Define a finite retention policy and account for backups within approved disk/resource limits.

### Fault model and exclusions

Prove process-death behavior separately from storage corruption. Witness validation must detect lost/changed witnessed history, including a clean-boundary truncation. It does not promise recovery from arbitrary destruction, coordinated rollback of both data and witness to a consistent older generation, forged validation metadata, or a filesystem/device that violates the stated synchronization contract. Document these exclusions; do not claim power-loss certification from SIGKILL tests. Any power-loss claim requires separate storage-fault evidence.

Stale-but-valid witness, interrupted replacement, native commit without response and whole-store rollback are distinct states. The proof must state which can be detected, which conservatively refuse and which are explicitly outside the guarantee. If the proposed witness cannot preserve the accepted immutable-journal contract, stop for a different design; a narrower guarantee cannot be adopted implicitly.

## Bounded proof and the second decision

After plan approval, `prove-recovery-design` may preserve fixtures, add diagnostic/test tooling and prototype only in disposable copies. Do not modify shipping behavior in `repo`. Compare the current source hashes and make a complete rollback snapshot before any authorized implementation later. Maximum proof work: 12 named experiment scenarios, 120 seconds each; one integrated crash campaign up to 1800 seconds; aggregate experiment runtime 3600 seconds; aggregate test-process RSS 2 GiB. Count prototype reruns and failures, retain receipts, stop on cap. Compilation/source analysis time is reported separately and does not reset the experiment budget. No unrelated process may be killed.

Required proof cases:

- Demonstrate the indistinguishable-history case and clean-boundary loss using independently recorded acknowledgements, not `verify()` alone.
- Compare whole, truncated and damaged transactions at 4 KiB boundaries; earlier corruption with later commits; unknown record/header/length and checkpoint/shadow variants. Document every byte discarded from disposable copies.
- Trace all successful mutation/receipt response paths and inject faults before native commit, after native durability, before/during/after witness write/sync/replace, before response and during checkpoint/recovery publication.
- Exercise stale/missing/corrupt/wrong-store witnesses, lost response, exact keyed retry, payload collision, unkeyed unknown, no-event commands, concurrent writers and old-format refusal without byte changes.
- Use the pinned release library and independently durable expected-history/acknowledgement fixtures. Test both preservation of witnessed commits and retention of complete unwitnessed native commits. Identical source/binary/WAL hashes and isolated build targets prevent stale-build comparisons.
- Measure witness sync, acknowledgement and recovery/publication overhead and temporary/retained disk use. Add finite `recovery_completion_ms`, `recovery_peak_rss_mib`, `recovery_temp_disk_mib` and `retained_backup_disk_mib` fields, and specify whether they are additional or included in existing totals; no double-counting or hidden exclusions.

Produce `repo/.repair-evidence/wal-amendment-proof.json`, a protocol state table, command/result receipts, and a proposed new `repair-decision.md` and `repair-budget.json`. Preserve the prior approved files verbatim first. The decision must incorporate this amendment, name all changed format/API/acknowledgement behavior and exclusions, and bind the proof, measurement contract and final prototype source hashes. Numeric limits may be proposed for explicit re-approval; never describe them as already approved.

A required proof checker must fail for missing tests, missing fixtures, unproven ordering, contradictory history, exceeded proof bounds or failure to distinguish acknowledged loss. It may emit an honest infeasible outcome, but that is not step success. If proof succeeds, a human `resource-decision` gate approves exact design/budget hashes, followed by the frozen `verify-budget` script. Rejection or changed hashes cannot dispatch implementation.

## Implementation and completion after proof approval

`repair-recovery` implements only the proved, approved protocol, with required-format admission and the native journal remaining sole event authority. Preserve the original recovery test assertions; no allowing refusal on the fresh-store arbitrary-kill test to make the stage pass. Add `wal_tail_recovery_contract` and `commit_witness_contract` integration targets and validate fixtures, publication interruptions and response ordering. Run the full recovery suite under ordinary parallelism as well as isolated tests; report every failure. Deterministic boundary tests are primary evidence; repeated lucky runs alone cannot resolve a defect.

`repair-queries` revalidates the preserved query improvements against the new recovery behavior and fixes any remaining query defect. It must not repeat or erase accepted implementation unnecessarily. Then complete the inherited atomic write/memory repair, full fixture measurements, corrected workspace checks, actual installed packages on macOS arm64 and Linux x86_64, defaults/retirement and independent final acceptance. All validation applies to final file hashes after formatting. Missing/failed/stale checks fail acceptance.

The frozen final verifier directly runs the new witness/tail targets, the proof checker, the existing recovery/admission/query/atomic/owner/app/regression targets and budget/package/workspace checks. The final independent reviewer checks the protocol, mutation-path coverage and immutable-history guarantees, performs a bounded independent acknowledged-tail-loss negative control and commit/reopen/retry exercise, and rejects stale evidence or hidden cost exclusions.

The original accepted recovery stage is historical evidence, not immunity from revalidation. Both predecessors remain blocked. No product commit, landing, push, publication, deployment, real-store mutation or destructive cleanup is included.

## Architecture documentation

During this planning turn, no accepted ADR or implemented behavior changes; `docs/overview/` remains unchanged for that reason. The current readiness source-map drift remains an explicit outstanding item. Once protocol/format behavior is approved and implemented, update the applicable ADR amendments, envelope/recovery documentation and overview/source hashes to distinguish accepted-unimplemented and implemented behavior. Do not claim the witness already exists.
