---
type: Plan
okf_spec: OKF-PLAN
description: 'Repair SQLite existing-store admission and typed journal decode loss
  for #17/#18/#21, with real H0 regressions and unchanged remaining defect boundaries.'
id: plan-013-james-dixson-079bc7
author: james-dixson
created: '2026-10-30'
status: delivered
deliverable_class: standard
fingerprint: 9a39f7312e0a5ae88e23aa0a24ac320e22d6976d73e6a57ef83397dd02d18a91
epic: pim-mol-5u3
---
# Plan: Production safe opening and identity/decode fixes for #17, #18 and #21

**ID:** plan-013-james-dixson-079bc7
**Author:** james-dixson
**Created:** 2026-10-30
**Status:** executing
**Deliverable-class:** standard
**Epic:** pim-mol-5u3
**Fingerprint:** 9a39f7312e0a5ae88e23aa0a24ac320e22d6976d73e6a57ef83397dd02d18a91

## Objective

Repair the next bounded ordered item: production safe SQLite opening (#17/#18) and unknown typed journal-field refusal that prevents lossy identity decoding (#21), from published main `0c3b247b3e226b390711001abeecd7bacf95406d`. Preserve actual stores, identity/provenance, current-format safety and reloadable semantic regressions. Deliver no migration, silent repair or unrelated architecture.

The normative repair and evidence obligations are [C1–C8](design/repair-contract.md), pinned at SHA-256 `13e2ceec5acdc284fde26fa4ef07e933e024d086d5637d9279a793c89087322c`. Any contract edit requires re-review and updating this content-bound pin. ESC-001/002 are resolved: facade coercion remains follow-up #47; the operator explicitly accepted bounded unsupported admission where bundled SQLite cannot establish coherent no-write recognition, preserving DB/sidecars. See [exact admission decision](references/sqlite-admission-decision.json). The master must verify exact plan/contract hashes after independent review and ready-check, before intake and a fresh Opus executor. The standing grant eliminates routine approval prompts; it does not assert the operator individually read future content. No execution pour, native-origin stamp or implementation occurs in this planning session.

## Motivation

H0 is delivered and exact-merge validated. It correctly records D17/D21/D22 as production defects rather than claiming universal safety. Existing SQLite open enables WAL and initialization DDL before reading version metadata, adopts unversioned/partial/foreign stores, and may recreate missing journal tables. Typed operation/Iota deserialization silently discards unrecognized fields and can change the re-encoded creation hash. These are current integrity defects despite the no-backward-compatibility/no-forward-migration policy.

Plan-010 is ordering context only; plan-012 H0 implementation is reused, not repeated. Its formal #46/YF receipts remain deferred/nonblocking; #27/#36 remain partial. [Authority](references/planning-authority.md), [standing direction](references/standing-authorization.json), accepted P1–P3 in `docs/regression/current-format-contract.md` and accepted plan-008/009 policies delimit this work. No lifecycle, BPMN, ontology, auth, edge, recovery or tooling redesign is authorized.

## Upstream Issues

| Issue | Title | Disposition | Notes | Resolved By |
| :-- | :-- | :-- | :-- | :-- |
| #17 | SQLite mutates before version refusal | include | Existing admission before writable setup, with actual target preservation evidence | 1.2, 3.2 |
| #18 | SQLite silently stamps absent version | include | Refuse ambiguous existing data, initialize only proven new stores | 1.2, 3.2 |
| #21 | Unknown fields drop on decode and change identity | include | Closed typed journal shapes, not universal malformed-input certification | 2.1, 3.2 |
| #48 | plan-013-james-dixson-079bc7 execution tracking | tracker | https://github.com/dixson3/pim/issues/48; ordinary mirror pim-yck, not execution root | Future native execution root |

Full current bodies and empty comment lists are retained in references; all three are open. Preserve upstream bodies/mappings. Other owners remain explicit in [triage](upstream-triage.md); do not close broad #27/#36 or #19/#20/#22 through this slice. New execution tasks replace no original tombstones; one coarse tracker is created only at authorized intake through the installed upstream workflow.

## Investigation Findings

- [EXP-001](findings/exp-001-sqlite.md): real-core and CLI probes reproduce mutation/adoption, duplicate metadata and missing-journal recreation. Read-only SQLite may create SHM; immutable may ignore committed WAL. Current SQLite tests 6+2 and frozen compatibility 33/33 pass while recording defects, not repairs. [Bundled-rusqlite follow-up](findings/exp-001b-bundled.md) confirms authoritative preservation under RO but auxiliary writes, writable-close checkpoint/delete and hot recovery. The operator accepted bounded unsupported refusal for unproven no-write sidecar states, not blanket corruption or a recovery design.
- [EXP-002](findings/exp-002-wire.md): all thirteen Op variants and Iota drop unknown typed fields. Valid nested props/birth identities survive; patches target the prior object, not their own hash. SQLite decodes Op while Git WAL/snapshots decode Vec<Iota>. Adjacent outer low-level facade coercion, raw duplicate-key validation and universal birth-hash enforcement are excluded; ESC-001 records master direction and scoped follow-up bead pim-mmz / GitHub #47.
- [EXP-003](findings/exp-003-h0.md): fresh D17/D21/D22 are measured defects. Synthetic corrected observations prove old expectations become UnexpectedDefectPass and old controls become ineffective after reclassification. Verified 16/16 delivered receipt hashes and 363/363 frozen files. Live D18, repaired-property controls, D22-owned expected-defect controls and truthful report exits are required.

No candidate repair was implemented by investigators. Sources/probes/results are retained under assets and findings; reported prior receipts are distinguished from fresh measurements. No operator data or beads was used as test input.

## Approach

Separate SQLite existing admission from owned new initialization in the real backend, then propagate app Existing/Create without an existence-check/CREATE race. Refuse missing, malformed, unsupported and ambiguous metadata and required structures without DDL, stamping, recovery or replacement. New files require exclusive creation; memory remains explicit. Admit valid current stores with preserved data. Sidecar/concurrency specifics follow the accepted ESC-002 boundary in C3: preserve DB/sidecars, safely refuse unsupported no-write admission states without calling them corruption, retain clean current/absent/memory operation, and do not claim hostile cross-process race safety.

Use strict production journal shape decoding on Iota/Op/Edge/ExternalRef across JSON and CBOR consumers. Preserve arbitrary app properties, legitimate optional/default fields and the current identity algorithm. No generic whole-Value roundtrip-equality policy and no patch-target rehash validation. No #19/#20 write fencing or #22 fallback fix.

Reuse H0 rather than build a shadow implementation. Keep semantic predicates, freeze historical evidence, and reclassify only current expectations after real repair. Add D18 current admission evidence, maintain D22 as the remaining live safety defect and keep full-profile certification refused. Demonstrate all retargeted controls and adversarial reports actually alter the intended property.

[Proposed repair/proof workflow](diagrams/safeopen-plan.html) is an Archify planning diagram, not a claim of shipped behavior; automated validation/delivery/browser checks passed, perceptual review was not requested. Detailed case and control obligations are in [repair contract](design/repair-contract.md). Exact source/contract consistency and overview disposition are recorded in [scope](scope-answers.md) and future validation evidence.

Implementation source changes are confined to `crates/pim-sqlite`, shared model/decode tests in `crates/pim-core` and `crates/pim-git`, app open-mode plumbing in `crates/pim-app`, relevant existing CLI/facade tests, H0 harness/current corpus/gate and current explanatory context. Binding API expansion, shared tool modifications, historical bundle rewrites and accepted-policy edits are excluded. Unexpected required expansion routes to master.

## Epics

### Epic 1: Pin reproductions and repair SQLite admission

- Issue 1.1: Add red/green production regression cases and retain fresh baseline evidence.
  Create `crates/pim-sqlite/tests/safe_open.rs` and baseline receipts under `evidence/baseline.md` and `assets/validation/` using owned scratch stores/HOME/build roots. Pin C1–C3 matrix, including absent/new/memory, zero-byte/foreign/partial/current, malformed/duplicate metadata, minimum schema, unsupported WAL/DELETE and the resolved sidecar/race boundary. Compare actual main/WAL/journal/derived sidecar state rather than only error text. Retain original D17/D21/D22 H0 observations and add D18 valid-writer-then-metadata-removal reproduction. New safety tests must fail on published production code for intended semantic reasons; no missing binary, setup error, zero selection or model-only substitute counts. Preserve all historical files.
- Issue 1.2: Implement minimal production existing/new admission split and propagate open modes.
  - depends-on: 1.1
  - resolves-upstream: #17 (include), #18 (include)
  Implement C1–C3 in `crates/pim-sqlite/src/lib.rs`; keep shape constructors routed to it and use `crates/pim-app/src/store.rs` for genuine Existing/Create propagation. No existing initialization DDL, auto-stamp, missing-table/index repair or destructive cleanup. Exclusive creation must not touch an existing winner; failed Existing creates nothing. Revalidate the precise admitted file/state as required by the resolved concurrency contract. Add application/CLI/legacy and high-level facade tests, including failed init with no config mutation and CLI pre-resolution. Keep public error categories unless a concrete need is reviewed. Valid existing multi-namespace data and clean reopen remain usable. Explicitly test valid current metadata/schema plus an unknown typed Op in DELETE and closed-WAL-header files through real app/backend open, preserving protected bytes/sidecars through destructor. Metadata/schema recognition alone cannot authorize conversion before required shared decode validation across the store's namespaces. This couples issues 1.2 and 2.1; retain the failing combined case until both repairs land.

### Epic 2: Repair typed journal decoding and prove identity preservation

- Issue 2.1: Reject unknown typed journal fields in the shared production model and real consumers.
  - depends-on: 1.1
  - resolves-upstream: #21 (include)
  Implement C4–C5 in `crates/pim-core/src/model.rs` and minimal actual consumer changes only if needed. Add `crates/pim-core/tests/strict_decode.rs` and `crates/pim-git/tests/strict_decode.rs`, plus SQLite replay cases in safe_open.rs or its existing journal tests. Cover every Op, unit variants, Iota envelope, flattened Edge/ExternalRef, JSON/CBOR, actual WAL and snapshot decoding, and refusal without input rewrite/lossy snapshot. Test valid Props/Set.value/custom refs/defaults, exact canonical birth IDs/actors/ns/replica/Lamport and unchanged patch targets. Preserve warm rebuild staging on failure. Demonstrate intended red on old source then green on repair. Do not add outer mutation-envelope coercion repair or universal duplicate/hash validators absent master scope amendment. Compare actual native generated schema after shared Edge/ExternalRef changes; if output changes, route the exact narrow schema/model refresh to master before editing generated Python artifacts and run existing test_schema_is_current. If unchanged, preserve comparison evidence. No blind regeneration or stale generated schema; this conditional obligation is not binding API expansion.
- Issue 2.2: Prove valid current-format semantic and surface regressions across both backends.
  - depends-on: 1.2, 2.1
  Retain P1/P2/X1 exact streams and multi-app projections through fresh load, close/reopen, Git snapshot/WAL and supported rebuild. Add scoped app/CLI/facade tests for the repaired boundaries without claiming native runtime coverage not executed. Record test identities/counts and source hashes. Keep #19/#20/#22 and all unrelated owner gaps distinct; do not fix them incidentally.

### Epic 3: Transition H0 evidence and validate the integrated slice

- Issue 3.1: Update only current H0 observations, expectations and effective forgery controls.
  - depends-on: 1.2, 2.1
  Apply C6–C7 in `crates/pim-regression/src/{defects,special,evidence,controls,adversarial}.rs` and relevant report-contract tests, current oracle/generator/manifest/profile files. Add mandatory live D18 with unchanged-data/no-stamp evidence. Record opening vs decode refusal correctly; strengthen D21 protected-byte/refusal consistency. Preserve D17/D21 semantic predicates and show the repaired old-expectation UnexpectedDefectPass before reviewed reclassification. Retarget expected-defect controls to still-defective D22 and add repaired-property regressions. Tests require changed observations, exact assertion/verdict and diagnostic; no-op forgeries are reported separately. Test repaired-only usable exit 0, D22 genuine nonconformance exit 1 and contradictory evidence exit 2. Full current-format-safety still refuses. Add `crates/pim-regression/tests/safeopen_contract.rs` for this bounded transition and include new targets in `scripts/check-h0.sh` if existing selectors skip them. Keep original historical receipt/oracle evidence immutable.
- Issue 3.2: Validate exact integrated production tree, document bounded outcome and reconcile only delivered scope.
  - depends-on: 2.2, 3.1
  Run C8 and all criteria, including full `bash scripts/check-h0.sh all` with owned roots, nonzero test selection, unchanged semantic mapping and D22 safety refusal. Re-run on the exact integration commit before scoped publication; retain `evidence/implementation-validation.json`, command logs, pre/post reports, code/corpus/oracle hashes, control deltas and independent implementation review. Verify all 363 frozen hashes and 16 H0 delivery hashes. Update current docs/regression gap/coverage explanations and mapping script explanation only, never accepted P1–P3 clauses. Write `evidence/overview-impact.md` with sourced updates or precise no-change rationale; diagrams use Archify. Record residual gaps including facade boundary. Direct validated integration/publication follows master handoff, not a new YF landing programme. Reconcile #17/#18/#21 only after their criteria pass; preserve #22/#19/#20 and partial #27/#36/#46. All upstream writes route through installed yf-beads-upstream with scoped preview/readback and preserved issue bodies/mappings. After verified published delivery, apply the standing cleanup policy in references/cleanup-policy.json only to positively owned idle tabs, clean worktrees and local branches whose tips are preserved in published history; stop on dirtiness, activity, unmerged commits or ambiguity, preserving databases/artifacts/backups and unrelated work.

## Gates

### Start Gate (mandatory)
- Type: human
- Approvers: operator

Standing authorization is recorded, not inferred from a test. Master verifies exact reviewed scope/contract and directs intake; the fresh executor alone captures prospective native pour/origin and resolves start using installed workflow. No additional routine questionnaire and no backfill of historical roots.

### Reconcile Gate
- Type: auto (all execution beads closed)
- Approvers: automatic coordinator after verifying all execution beads closed; no human approver required
- Blocks: reconcile step

No artificial capability gate requiring evidence produced by its own blocked task. Actual failures or new scope go to master; tool-only failures are reported honestly without shared tooling repair.

## Risks & Mitigations

| # | Risk | Severity | Mitigation |
| :-- | :-- | :-- | :-- |
| R1 | Read-only sidecars or stale immutable view defeat refusal guarantee | high | ESC-002, bundled-rusqlite evidence, main/WAL/journal distinction, explicit supported concurrency boundary; no guessed universal safety |
| R2 | Empty/partial input is mistaken for new data or creation race overwrites winner | high | Exclusive owned creation, existing-only mode, malformed/duplicate/schema matrix, no cleanup of pre-existing data |
| R3 | Strict decoding breaks legitimate extensible props/defaults or patch identity | high | All-variant negative tests plus positive golden JSON/CBOR identities, props/custom refs/defaults and patch-target controls |
| R4 | Harness turns fixes into false universal certification or dead controls | high | Preserve predicates, demonstrate UnexpectedDefectPass transition, D22 remains defective, real field deltas and separate 0/1/2 outcomes |
| R5 | Scope expands into journal recovery, API validation or YF repair | high | Explicit exclusions/ESC-001/002, master verification and no self-execution; tooling obstacles do not waive PIM checks |
| R6 | Historical evidence or operator data is mutated | high | Owned disposable state, frozen hashes, no source fixture edits, exact scoped git publication |

## Success Criteria

| # | Criterion | Verification | Discharged-by |
| :-- | :-- | :-- | :-- |
| SC1 | New SQLite matrix fails semantically on baseline and passes repair with authoritative-byte refusal and owned creation | `test -f crates/pim-sqlite/tests/safe_open.rs && cargo test --locked -p pim-sqlite --test safe_open` → exit 0 | 1.1, 1.2 |
| SC2 | Shared typed decode refuses all specified unknown fields and preserves valid identity/provenance/defaults | `test -f crates/pim-core/tests/strict_decode.rs && cargo test --locked -p pim-core --test strict_decode` → exit 0 | 2.1 |
| SC3 | Actual Git WAL/snapshot consumers enforce refusal without lossy rewrite; valid replay stays intact | `test -f crates/pim-git/tests/strict_decode.rs && cargo test --locked -p pim-git --test strict_decode` → exit 0 | 2.1, 2.2 |
| SC4 | Current H0 transition is honest, D18 live, controls non-no-op, D22 remains a real defect with correct 0/1/2 report exits | `test -f crates/pim-regression/tests/safeopen_contract.rs && cargo test --locked -p pim-regression --test safeopen_contract --test manifest_contract --test backend_matrix --test report_contract` → exit 0 | 3.1 |
| SC5 | Full retained real-core/app/CLI/facade and corpus gate passes on final integration without claiming universal safety | `test -f docs/plans/plan-013-james-dixson-079bc7/evidence/implementation-validation.json && bash scripts/check-h0.sh all` → exit 0 | 2.2, 3.2 |
| SC6 | Before/after evidence, independent implementation review, frozen source/receipt integrity, policy consistency and overview disposition support exact delivery | manual: master reviews evidence/baseline.md, evidence/implementation-validation.json, evidence/overview-impact.md and retained logs against C1–C8, 363 source hashes and 16 prior receipt hashes; verifies actual integration commit, semantic red/green reasons, no-op counts and remaining owners, not artifact existence alone | 1.1, 2.2, 3.2 |
