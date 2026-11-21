---
type: Review
okf_spec: MOMOTRON-PLAN
description: Independent red-team review of the frozen exact-event Git journal authority implementation plan.
---
# Red-team review

Verdict: **pass**. No demonstrated BLOCKING concern remains in this implementation plan. This is planning review, not acceptance of an implementation, durability proof, resource result, or permission to execute or land.

Attempt: `review-1:review/red-team#1`  
Definition digest from packet: `20351dbe74cc0427680a415c0c1ee5faec7d77636a4aa8c2b93082fcfd779bf1`

## Concerns and dispositions

| ID | Class | Severity | Evidence (file and key/section) | Consequence | Minimum fix or later check |
| :-- | :-- | :-- | :-- | :-- | :-- |
| RT-1 | NONBLOCKING | low | `plan.yaml`, `steps.verify-baseline`: no description; conformance `C-desc-verify-baseline` | A reader must follow the script invocation to understand the exact preservation checks. The executable boundary itself is present. | Optional description naming archive membership/content verification and frozen source comparison. No definition change required for this pass. |
| RT-2 | DEFERRED | high | `plan-assets/journal-authority-contract.md`, §§2–3, 6; `plan.yaml`, `steps.command-journal`; `references/git-journal-assessment.md`, durability qualification | Existing gix atomic replacement does not establish ordered object/ref/directory durability. An incorrect adapter could acknowledge a command whose authority is not durable. This is explicitly implementation work, not a capability already claimed by the plan. | `command-journal` must qualify barriers and admission on supported filesystems, exercise deterministic boundary failures, and distinguish model/process evidence from physical power-loss claims. `independent-acceptance` must audit actual code and logs; inability to qualify blocks execution. No additional campaign requested by this review. |
| RT-3 | DEFERRED | high | `plan-assets/journal-authority-contract.md`, §§4–6; `plan.yaml`, `steps.native-materialization`, `steps.owner-client-outcomes`, `steps.documents-bindings`; `references/materialization-map.md`, items 3–8 | Product code must still propagate irrevocable commitment, stable retry identities and pending freshness through every API. Existing native-authoritative behavior is not accepted merely because the design is sound. | The already named materialization/outcome/snapshot/document targets and installed CLI/Node/Python checks must demonstrate these behaviors; `independent-acceptance` examines original-history/result oracles and source, not graph self-consistency alone. |
| RT-4 | DEFERRED | high | `plan-assets/journal-authority-contract.md`, §7; `plan-assets/roles/authority-worker.md`, supervisor prerequisite; `plan-assets/verify.py`, `run_command`; failed-proof summary `outputs.accounting` | The frozen verifier's local process-group timeout is not itself the independently surviving fault-campaign supervisor. Substituting it would repeat the supervision boundary error. The plan separately requires that supervisor before native campaigns. | `command-journal` must first implement and test independent sleep-aware ownership, termination and accounting; `performance-retirement`/`verify-all` audit the aggregate fault ledger, and `independent-acceptance` checks controller-loss behavior. Preserve exhausted historical campaigns; no relabeled retry. |
| RT-5 | DEFERRED | medium | `plan-assets/verify.py`, `validate_metrics`, `commands`; `plan.yaml`, `steps.verify-all`, `steps.independent-acceptance`; `plan-assets/roles/authority-reviewer.md` | Numeric bounds and required booleans cannot by themselves establish real fixtures, full cost accounting or installed-platform coverage. Passing JSON alone would be insufficient evidence. | Existing workspace/package/negative-control/measurement/fault-ledger commands must produce fresh raw evidence. Independent acceptance must audit logs, sample definitions, current source identity and both installed platforms. This is already a mandatory second check, so another evidence framework is unnecessary. |

## Conformance concerns

All four dependency concerns were considered:

- `C-checks-capture-baseline`: not a worker-only success boundary. `verify-baseline` depends on capture, and `command-journal` depends on that verification. `verify.py::check_baseline` compares every frozen source file, requires matching `source_files`, verifies archive hash, rejects duplicate archive member names, and checks each expected regular member's content. A claimed capture without the required source/archive evidence fails before product edits.
- `C-checks-verify-baseline`: this is a script executor, not a task relying on a worker summary. Its script returns failure and writes a failed result when baseline verification raises. An empty supplementary `checks` list is not absence of an executable verification.
- `C-desc-verify-baseline`: retained as RT-1, a nonblocking readability issue.
- `C-checks-verify-all`: this is also a script executor. It directly runs named Cargo targets and the checker verbs, enforces nonzero/timeout failures, rejects empty or ignored Cargo results, compares source identity before and after execution, preserves the engine pin, and validates all numeric budget metrics and sample counts. It is followed by an independent source/log audit with its own command. Missing supplementary checks do not bypass those dependencies.

## Authority and safety assessment

The frozen definition and new contract implement the operator's selected second approach. `references/request.md` and `journal-authority-contract.md` §§1 and 6 explicitly supersede native-only C2 and amend C8 while retaining unaffected obligations. The worker and acceptance roles repeat this precedence. The older `implementation-contract.md` remains useful for unaffected ownership, semantic, format, package and no-clobber requirements; its native-only commit/rollback statements are not current requirements.

The failed witness counterexample is materially addressed. The saved failed-proof summary records S01 and eleven S03 cases accepting loss of complete unwitnessed native commits. In this design, complete original command data, semantic metadata and frozen result reach the authoritative Git publication before native application begins. The native applied marker is a derived progress receipt, not authority. Complete surviving unacknowledged authoritative publications remain committed; dangling preparation does not become committed merely because its objects exist. Native failure therefore cannot legitimately erase a committed command or turn it into ordinary rejection.

Necessary boundaries are stated: strict parent CAS; missing initialized authority is corruption; symbolic refs and damaged reachable closure are refused; uncertain ref replacement blocks dependent mutations; no native application on an unconfirmed live publication; original-event and clock fidelity; receipt-only no-ops; immutable request identity/digest; same-key conflicting requests; atomic native applied marker; bounded pending backpressure; snapshot-local freshness; complete history retention; coordinated maintenance; full closure backup; and legacy/foreign-store preservation. Event-document transport explicitly does not promise full request-deduplication history. New-format native rebuild does not authorize deleting real or legacy stores.

The durability claim is bounded by documented functioning filesystem/device guarantees. Coordinated destruction or rollback of all authoritative evidence and successful flushes that lie are expressly outside that claim. Detectable loss when newer evidence survives must refuse rather than select a successful older prefix. Requiring universal recovery after arbitrary destruction would neither follow the selected contract nor supply a feasible review criterion.

The unchanged numeric contract includes Git/native synchronization and retained storage costs, exact fixtures and sample/concurrency requirements. Frozen verification rejects missing, negative, nonfinite and over-budget metrics and altered fixture/budget/source identity. Feasibility remains an implementation outcome: inability to meet the budget or qualify a platform must block, not silently narrow scope. Historical budget status labels do not create a new approval ambiguity because §7 explicitly explains their provenance and adoption by this plan's approval.

The frozen review process retains `approval_gate: approval`, reached only after the pass and portability path. The operator's architecture selection is not that approval. Product commits, landing, publication, push, deployment and real-store migration remain excluded. No gate was resolved in this review.

## Review method and limits

Read the packet and both embedded and bundle role text in full; inspected the complete `plan.yaml`, new authority contract, inherited implementation contract, frozen verifier, frozen performance budget, worker/reviewer roles, conformance output, approval workflow, operator request, Git journal assessment, materialization map, authority re-scope recommendation, prior independent assessment and saved failed-proof summary. Source assessments were reviewed as frozen evidence; their external paths were not followed into product source or caches.

This was static review. No native experiments, builds, product tests, additional agents, verifier execution, product edits or definition edits ran. The pass does not assert that future test targets/checker implementations exist or pass today. They are explicit deliverables, with missing evidence blocking later execution/acceptance. Only this attempt's review artifacts and result were written; runner submission and plan-bookkeeping commits remain with the primary coordinator because this packet grants no write authority for them.
