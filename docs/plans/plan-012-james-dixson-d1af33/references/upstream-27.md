---
type: Reference
okf_spec: OKF-PLAN
description: 'Upstream issue #27 - Define current-format safety and reloadable fixtures
  during no-migration architecture hydration'
---
# Upstream #27: Define current-format safety and reloadable fixtures during no-migration architecture hydration

- **Number:** 27
- **Title:** Define current-format safety and reloadable fixtures during no-migration architecture hydration
- **URL:** https://github.com/dixson3/pim/issues/27
- **State:** OPEN
- **Labels:** 

## Body

## Current operator direction — BPMN and architecture hydration (2026-10-28 UTC)

## Replacement phase policy

During the current architecture-hydration phase, **neither backward compatibility nor forward migrations are required**. This replaces the earlier migration-forward requirement in the historical body below. No active PIM stores have been declared. Do not make a migration chain or old-format conversion a prerequisite for new core operations.

The replacement deliverable is a current-format integrity and reload/rebuild policy coordinated with #36: safe format detection/refusal before mutation, identity/hash/provenance integrity, deterministic reconstruction, fixture-loader validation and explicit treatment of unsupported/corrupt input. Preserve strong semantic regression datasets across representation changes. The data encoding/loader may change; accepted behavior and negative controls may not silently change to make a test pass.

No data deletion is authorized. Preserve existing fixtures deliberately needed for regressions and all actual beads data. A consumer's explicitly chosen beads interface (#29/#30) is not PIM-version compatibility. Future active-store/migration obligations require a new operator scope decision.

Triage #17–#22 individually: current-format integrity/recovery defects remain real where demonstrated; cases solely requiring obsolete-version interoperability may be explicitly reclassified with evidence. Do not auto-close them. #28/#39 can hydrate accepted slices without waiting for universal migration support; apply relevant safety gates to the slice's real write/rebuild path.

**Current development policy:** incremental real-core hydration is permitted as architectural points are settled, under scoped acceptance/execution gates. Backward compatibility and forward migrations are not requirements during this phase. Reloadable multi-app regression datasets must preserve established ADR behavior, identity/provenance and current-format safety; no permission to erase existing or real beads data is implied.

---

## Historical scope (retained; current direction above supersedes conflicting phase-policy/prerequisite wording)

## Current deployment scope — operator clarification

**No active pim stores exist.** The operator reports that all pim stores created so far are repository test fixtures and will explicitly identify active stores and migration requirements when that changes. Do not invent a production-store inventory, deployment migration, or a requirement to preserve every historical disposable fixture.

Pre-v1 remains migration-forward when migration is needed, without backward API/old-client compatibility. For now, known test fixtures can be regenerated or explicitly upgraded as appropriate to their test purpose; preserve historical fixtures deliberately needed for regression tests. A universal historical migration chain and operational active-store cutover are NOT prerequisites to #23 or the current design work. Inventory means formats/code paths and relevant test fixtures, not searching for nonexistent active deployments. No store deletion is authorized by this clarification.

Retain safe version detection/refusal, faithful identity handling and recovery tests as engineering requirements. #17–#22 remain subject to triage rather than automatic closure. The new beads compatibility work is #29 (consumer contracts, apps and conformance) and #30 (pim-backed emulator). Compatibility with yoshiko-flow's selected beads interface is separate from backward compatibility between pim versions. Existing beads data, if any, is not covered by the statement that no active pim stores exist; beads-data import/cutover is a future explicit scope.

---

## Operator decision
Until the operator declares a v1 tag, pim follows migration-forward: previous store/layout versions migrate to the current format. Backward API compatibility, old clients reading/writing new stores, downgrade support and mixed-version interoperability are NOT requirements. This supersedes the compatibility assumptions in plan-006 where they sought old-client interoperability. Migration support for previous stores is still required; do not treat this as permission to discard them.

## Scope
Specify how to migrate source formats to the latest across SQLite, Git journals, snapshots, AppSpec bindings and CLI/native surfaces. Decide automatic-on-open versus explicit upgrade, backup policy, exclusive access, migration planning, unknown/unversioned detection, atomic commit/resume, stale-handle fencing and rejoining offline replicas. Explain the policy for an unsupported or ambiguous source rather than silently stamping it current.

## Safety, not backward compatibility
- Unsupported newer formats must not be modified accidentally. Old-version support need not be promised, but the operational upgrade protocol must prevent unsafe writers.
- Preserve retained objects' identity and meaning where feasible; if a semantic migration requires a new representation, make the translation explicit and auditable. No silent Close-to-exclusion mapping. No reinterpretation of historical hashes without an explicit ID/reference-mapping contract.
- Unknown fields must not be silently dropped in a way that corrupts identity/provenance. Validate before admitting journal data; keep cold rebuild and replica convergence meaningful.
- Migration-forward does not authorize retroactive deletion; any purge must follow the separately accepted retention policy.
- Separate storage format, AppSpec version and API envelope version. Provide generated migration fixtures and failure-injection/recovery tests, not a promise of perpetual mixed-version operation.

## Existing measured defects
Triage #17 (writes before refusal), #18 (unversioned stamp), #19 (stale writer/undecodable sync), #20 (sync-path version discrepancy), #21 (unknown fields/hash changes), #22 (snapshot fallback) against this policy. These are not automatically obsolete because backward compatibility was dropped. Classify each as safety defect, migration prerequisite, or intentionally superseded behavior with evidence.

## Dependencies and output
Final semantic transformations depend on lifecycle/deletion/ownership/retention decisions. Inventory and safety fixes can proceed earlier in parallel. Deliver a pre-v1 upgrade policy/ADR and scoped implementation sequence before enabling new-format writes; no implementation starts merely from filing this issue.

## Upstream dependency sequence
Inventory and current-model safety fixes may start now. Final semantic migrations follow #23–#26 and relevant #8 contracts. Safe upgrade support precedes new-format operations in #28. For deliberately supported migration fixtures, test forward conversion; historical disposable test layouts need not all gain migration paths. Ambiguous/corrupt or newer input must fail safely rather than be silently stamped or discarded. Active-store migration coverage will be set when the operator identifies active stores. See #7 for the full sequence.

