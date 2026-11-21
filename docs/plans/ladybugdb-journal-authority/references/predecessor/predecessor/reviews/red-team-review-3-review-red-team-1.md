---
type: Review
okf_spec: MOMOTRON-PLAN
description: Independent red-team review of the scoped LadybugDB query, write, memory and recovery repair successor plan.
---
# Independent red-team review

Verdict: **pass**. No BLOCKING concern remains. This verdict assesses the plan, not implemented repair behavior, resource-budget approval, successor execution approval or landing authority.

Attempt: `review-3:review/red-team#1`. Candidate definition digest supplied by the packet: `d08a7eadf2f0e9d01914f0b99fafb0c41b67ac909edc8f63c6471301465dd09f`.

## Scope and method

Read the complete packet role and permissions, complete final `plan.yaml`, both contracts, repair worker/reviewer roles, frozen `plan-assets/verify.py`, dependency conformance report, planning-review process, and supporting bundled investigation, retirement report/result, predecessor criteria/execution summary, source map, request, snapshot inventory and verifier self-test receipt. Review was static and bundle-only. No product code, native workload, Momotron command, gate or external checkout was executed or modified. The supplied synthetic self-test receipt is supporting evidence, not an independently rerun test or proof of product correctness.

## Concerns

| ID | Class | Severity | Evidence: file and key | Consequence | Minimum fix or named later check |
| :-- | :-- | :-- | :-- | :-- | :-- |
| RT1 | NONBLOCKING | low | `references/source-map.md`, “New planned components” and final capture paragraph; `plan-assets/implementation-contract.md` §8 versus `plan.yaml` bindings/capture-reproduce and `plan-assets/repair-contract.md` Authority and completion | Inherited material describes creating the initial implementation and importing source into a new checkout. A reader could initially confuse that historical sequence with this successor. The current plan, repair contract and repair-worker role explicitly require preserving the existing dirty implementation and forbid re-import/reset, so there is no unresolved authorized destructive path. | Label the source map as predecessor-era context when next maintaining the bundle; execute the explicit successor preservation instructions. No extra verification layer is required. |
| RT2 | NONBLOCKING | low | `plan-assets/verify.py`, `main`: `subprocess.run` precedes appending its receipt; `TimeoutExpired` is caught by the outer failure handler | A required command that times out produces a failed result, but its partial log is omitted from `result.artifacts` and the command is absent from `verification.json.commands`. This weakens failure diagnostics, not acceptance: the node cannot succeed and its timeout summary is retained. | On a future verifier maintenance pass, record the interrupted argv/log and timeout disposition before returning failure. No additional product acceptance test is needed solely for this reporting issue. |
| RT3 | DEFERRED | high | `plan-assets/repair-contract.md`, Write-path, memory and recovery repairs; `plan.yaml` repair-recovery/R3 and independent-acceptance | Recovery of an actually recovery-pending store could mutate refused bytes, lose publication recoverability or duplicate a command if implemented incorrectly. Current planning evidence establishes the defect, not the viability of the chosen repair. | `diagnose-design` and `resource-decision` select an evidence-backed design; `repair-recovery`, `verify-final` and `independent-acceptance` must establish actual pending-state recovery, refusal-byte safety, interrupted publication, keyed exact retry and honest unkeyed reconciliation. These are expressly required future implementation/acceptance obligations. |
| RT4 | DEFERRED | high | `plan.yaml` integrate-measure/verify-final/independent-acceptance; `plan-assets/repair-contract.md`, Verification and measurement | A checker could measure a cheaper path, reuse stale Linux artifacts, hide deferred checkpoint cost or accept a relaxed fixture. The frozen runner alone cannot establish semantic adequacy of future checker/test implementations. | `integrate-measure` must deliver fail-closed acceptance/negative controls, final source/artifact identities, actual app/owner measurements, drained checkpoint costs and both platform package checks. `verify-final` runs them; the fresh `independent-acceptance` reviewer inspects their adequacy and independently exercises a negative control. Missing current evidence fails acceptance. |

Deferred severity describes the consequence of a faulty implementation, not a present plan blocker. Nothing above may be deferred beyond its named execution/acceptance checks.

## Failure-path assessment

**Approval enforcement.** `processes/planning-review/process.yaml` requires human approval of the candidate. Within the product plan, `resource-decision` is followed by mandatory script node `verify-budget`; all repair workers depend transitively on its success. `approved_budget` reads the current run's native ledger gate, requires `outcome == approve` and an actor, and compares exact budget/design SHA-256 hashes. Missing records, rejection, malformed data or changed hashes fail. It also rejects missing/nonpositive/nonfinite required limits and enforces the original 10k/20k fixture and at least 500 supported command mutations. Verification checks hashes again after commands. Ordinary rejection therefore cannot authorize a shipping repair worker merely because the gate has completed. Actor authentication and protected ledger authority remain the runner/operator boundary; speculative forged ledger evidence is not an ordinary execution failure.

**Frozen verification.** `verify-budget` and `verify-final` are script executors, so empty `checks` arrays do not make them prose-only success nodes. The final suite directly runs 12 named integration targets, core tests, the workspace wrapper, installed-package checks, checker negative controls and benchmark acceptance. Missing scripts/targets, command nonzero exits and timeouts fail. Commands have a one-hour individual cap and the runner has a finite aggregate deadline. A timeout can leave incomplete diagnostic receipts (RT2), but cannot create a successful result. No checker or test target is assumed to exist already: the plan explicitly assigns its implementation before use.

**Diagnosis and resources.** Investigation is bounded by sample count, experiment count, individual/aggregate time and aggregate RSS, with explicit stop/report behavior. It separates native pool from total process RSS, Rust overlays, transaction memory, checkpoint memory and disk. Budget fields include connection, queue, cache and command working-set limits. The operator receives measured design and finite absolute targets before shipping behavior changes. Failure to find a practical budget is an explicit unsuccessful branch; neither unlimited pools nor rejecting the required 500-mutation command constitutes success.

**Reads and writes.** Query repairs must preserve whole-logical-read snapshots, cache ownership/invalidation, fallible errors, namespace semantics and full hidden state where reduction requires it. Actual app readiness is explicitly distinguished from the core benchmark. Internal write batching cannot split a command into partial commits; nested rollback, clocks, event collisions, original events and request receipts remain mandatory. Over-envelope work must refuse before publication. These requirements directly address credible optimization regressions without prescribing an unmeasured implementation.

**Recovery and publication.** The report establishes the durable-commit/checkpoint-error plus read-only-admission dead end, including the original unkeyed call. The contract addresses both keyed and unkeyed paths and prohibits treating English error text as proof, bypassing metadata admission, erasing WAL or replaying unkeyed commands. It also requires interruption of recovery/publication itself under existing exclusive maintenance ownership. This is sufficient planning coverage; actual implementation proof belongs to RT3's named checks.

**Measured acceptance.** Historical 512 MiB results are correctly treated as shared-host characterization against an in-memory reference architecture, not clean SQL comparisons or accepted performance. Final measurements require serial release runs, unchanged histories, source/native/config identity, specified samples and all approved thresholds. Linux package/safety coverage remains mandatory, with emulation labelled and no unsupported native Linux latency claim. Full workspace prerequisites must be provisioned, failures must propagate, and the closed retired-cell registry cannot be expanded to conceal missing coverage.

## Conformance disposition

The dependency report `reviews/conformance-20261120T051439379856Z.md` passes with five missing-check warnings. The `verify-budget` and `verify-final` warnings are resolved by their direct script execution and fail-closed results. `capture-reproduce` and `integrate-measure` produce evidence consumed by later required verification and fresh acceptance, rather than serving as final proof. `independent-acceptance` is intentionally a fresh human-like code/evidence review task with explicit bounded independent exercises and instructions to fail on missing evidence. Adding a mechanical check merely to silence those warnings would duplicate existing responsibilities without demonstrating a missing safety property.

## Preservation of original C1–C10

The full original criteria remain required by repair-contract authority, R8 and the final reviewer role; the seven accepted predecessor stages are context, not an exemption.

| Original criterion | Successor coverage |
| :-- | :-- |
| C1: source preservation/native pin | Capture existing dirty baseline and rollback snapshot; verify manifest drift; retain immutable engine requirement and prohibit engine switch; verify final native/package identity. |
| C2: complete-command atomicity | repair-recovery/repair-writes, atomic_store and query_write_memory_contract; preserve clocks, metadata, receipts, rollback and no partial commits. |
| C3: visible/hidden semantic parity | Query/app tests, ladybug_parity and inherited replay/reducer contract; fresh acceptance checks current state. |
| C4: shared and independent stores/worktrees | owner_contract, complete workspace and installed clients; inherited ownership/discovery obligations explicitly retained at acceptance. |
| C5: private IPC, locks, lifecycle, retry and bounds | Recovery/snapshot tests, owner_contract, finite connection/queue/cache/RSS budgets and inherited maintenance/lifecycle requirements. |
| C6: safe admission/documents/publication | format_admission, recovery_contract, ladybug_documents, actual pending-state and interrupted-publication cases; unchanged-byte refusals remain required. |
| C7: actual installed clients on both platforms | Rebuilt Rust/Node/Python artifacts and package checks, final Linux receipt identity, missing-platform evidence explicitly fails independent acceptance. |
| C8: defaults and SQLite/duplicate-Projection retirement | defaults_retirement, dependency-closure review, bounded caches without a permanent full Projection; explicit Git semantics retained. |
| C9: honest comparable evidence/full suites | Original fixture preserved, finite approved budget, fail-closed measurements, workspace prerequisites, immutable historical outcomes and no widening of retired cells. |
| C10: documentation and independent handoff | ADR/overview/user updates tied to evidence; fresh independent acceptance of all inherited criteria; operator-controlled landing only. |

The plan can fail honestly at diagnosis, resource approval, implementation checks, frozen final verification or independent acceptance. It does not promise a successful repair in advance, authorize real-store mutation, retroactively accept the predecessor, or authorize landing. The remaining uncertainty is implementation feasibility under a practical approved budget, which is appropriately decided after bounded diagnosis.
