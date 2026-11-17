---
type: Review
okf_spec: MOMOTRON-PLAN
description: Independent red-team assessment of the revised LadybugDB Option B plan and complete implementation contract.
---
# Independent red-team review

Verdict: **pass**. No BLOCKING concern found. Three DEFERRED implementation obligations are recorded below; none may be deferred beyond final acceptance.

Attempt: `review-2:review/red-team#1`  
Definition digest supplied by packet: `4dd7a68bdab15f959fe6857d754c2d0cce1282298a27bccfdd21239ea88dbcc1`

## Review scope

Read the packet's complete role, result schema and write permissions; all of `plan.yaml` and `plan-assets/implementation-contract.md`; both implementation executor roles; the declared request, source map and spike report; reproduction guidance, source manifest and Rust probe report; the frozen review process/closure; bundle context/log; the current conformance review and previous red-team review. Used only packet and bundle files. The previous review was evidence, not authority for this verdict. The current conformance dependency reports no concerns, so there is no unresolved conformance finding to reconcile.

This assesses a proposed implementation. Named test targets, packaging scripts and crates are required future deliverables, not assertions that those tests already exist or pass. No product source inspection, product checks, probe execution, external research, additional agents, Momotron invocation or gate resolution was performed.

## Concerns

| ID | Class | Severity | Evidence: file and key | Consequence | Minimum fix or owning later check |
| :-- | :-- | :-- | :-- | :-- | :-- |
| RT2-1 | DEFERRED | high | `references/spike/README.md`, Timings and packaging; `references/spike/rust-probe/README.md`, Build measurements; `plan-assets/implementation-contract.md`, §§4–5, 7; `plan.yaml`, baseline-native, bindings-packages, C1/C7 | The historical engine selector is mutable latest and the measured binary links host-specific OpenSSL paths. Treating the spike as distributable engine evidence would leave native identity and supported-platform operation unproved. | `baseline-native` must establish immutable native identity; `bindings-packages` must demonstrate installed clients and deliberately located compatible owners on both required platforms; `independent-acceptance` verifies actual receipts. These are explicit fail conditions already, so no additional planning check is needed. |
| RT2-2 | DEFERRED | high | `references/spike/README.md`, PIM semantics and query evidence; `plan-assets/implementation-contract.md`, §§2–3; `plan.yaml`, core-boundary, ladybug-store, semantic-parity, app-documents, C2/C3 | Lossless journal transport alone can conceal native merge-state loss or partial multi-stage command commits. The historical Rust-fold probe cannot establish the intended replacement's correctness. | Existing storage_contract, atomic_store, ladybug_parity and document/CLI deliverables must exercise the native path, failure after an earlier internal apply/config change, hidden metadata equivalence and reordered histories. Fresh independent acceptance must inspect and exercise the delivered path. The plan already demands these behavioral checks. |
| RT2-3 | DEFERRED | high | `plan-assets/implementation-contract.md`, §§4–7; `plan.yaml`, ladybug-store, owner-runtime, app-documents, independent-acceptance, C5/C6; `references/spike/README.md`, Results and Remaining adoption evidence | A format envelope or successful process-death test alone cannot establish unchanged refusal for corrupt authoritative storage, safe restore publication or maintenance exclusion. Failure here can damage journal authority or expose inconsistent state. | The named format_admission, recovery_contract, owner_contract and ladybug_documents targets own these checks using disposable fixtures, including corrupt native contents, interruptions and refusal-byte preservation. Independent acceptance verifies them and the documented native/fsync limits. Required behavior is already explicit; further planning-only machinery would duplicate implementation evidence. |

## Independent assessment

The dependency chain establishes native feasibility and captures the actual dirty source state before changing storage, then introduces the transaction/reducer boundary before native implementation. It requires distinct canonical source and implementation checkouts, hash verification after import, preservation of unrelated work and concrete failure if safe capture is impossible. No task authorizes resetting the operator's checkout or changing real stores.

The atomicity requirement covers a complete application command, including multiple internal apply calls, configuration changes, clocks, hidden merge metadata and request outcomes. Fallible reads prevent database failures from becoming empty success. Original-event import is distinguished from local mutation admission, preserving valid merged cycles and event identity. Incremental and rebuilt native state must match the reference, including private state; retaining a permanent duplicate full Rust Projection is forbidden. These requirements prevent the earlier transport-only spike from satisfying final acceptance.

The ownership contract addresses ordinary multi-client failure paths: canonical physical identity, one lifetime owner, identity/generation/protocol handshake, startup races, live-unresponsive refusal, request reuse conflicts, unknown commit outcomes and retry status. Reads use the same owner as writes. Maintenance excludes clients, lock ordering avoids cross-store acquisition, and bounded queues/timeouts and idle shutdown are required. Actual linked-worktree and subprocess checks own proof of discovery and independence. No global fixed endpoint or machine-specific source path is part of the product contract.

Retirement follows document and installed-binding integration. Default routing distinguishes new implicit stores, explicit Git and existing SQLite paths; the latter must be refused unchanged. Packaging must select a deliberate owner distribution strategy and demonstrate both named platforms rather than use a successful host build as a substitute. Performance comparison preserves baseline fixtures and reports aggregate resource use without requiring a speedup claim. Independent acceptance inspects the diff and all C1–C10 criteria, reruns checks and performs its own failure/concurrency exercises. Missing capabilities and missing platform evidence cannot become passes.

Work is bounded by finite per-task rework and stop-on-infeasibility instructions. Final acceptance produces an operator handoff without product edits or external actions. The frozen review process routes a passing review through portability validation to human approval; the request and contract distinguish planning review from implementation authorization. This verdict does not approve implementation, land code or resolve a gate.

The earlier documentation concern is addressed by the revised bundle's included probe sources/manifests and `references/spike/REPRODUCTION.md`. That guide explains the required disposable source layout, dependence on real pim-core, preservation of historical receipts, dirty-source hashes and the mutable native-artifact limitation. I did not execute or certify historical reproduction. Its remaining limitations are explicitly disclosed and do not replace the plan's required fresh evidence.

No credible ordinary execution failure was found that requires revising this plan before the remaining planning-review stages. The deferred rows identify where implementation evidence is still required; they do not add scope or waive final capabilities.
