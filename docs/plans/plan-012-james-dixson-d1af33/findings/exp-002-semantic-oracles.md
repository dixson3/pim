---
type: Finding
okf_spec: OKF-PLAN
description: 'Ten finite multi-app cases can reuse frozen oracles; model passes and reproduced defects cannot certify shipped behavior.'
---
## Finding: EXP-002 — accepted semantic oracles and overview impact

### Approach Tested

Read-only independent investigator `f87f4521-76d0-491`, model cpa/gpt-6-astra, inspected accepted plan-008/009 decisions, frozen plan-007/008/009 evidence, actual Rust/AppSpec sources and overview pins in isolated checkout 78c714ce2c87a6e97ca85703e36ef32e1af96e08 (baseline plus initial plan bookkeeping). No runtime tests or bd commands; no store opened; final git status empty. Main planner separately read the two accepted operator-decision records before synthesis.

### Result

- **measured:** Current GitHub #36 and #27 are OPEN and explicitly permit corpus bootstrap without universal defect remediation or migrations.
- **measured:** plan-008 `evidence/baseline.json` has 250 current-library observations: 138 pass, 96 unsupported, 16 not-run at source revision 2793bf2eba1fac1cf0e2883143da3d2e1c47452f. Some historical pass records deliberately reproduce a defect: S-93 reports `both_blocked: true, cycles_reported: 0`. Historical probe success is not semantic correctness.
- **measured:** plan-008 `design/operator-decisions.md` accepts RQ-1 and AD-1–AD-8: visibility, app-opt-in participation and app state are distinct; views/participation never feed satisfaction. These are accepted design, not shipped capabilities.
- **measured:** plan-009 `design/operator-decisions.md` accepts INT-01/02 and REC-01–12, rejects AD-8a. Tombstone alone is not completion; explicit named removals and retained lineage are required. D4, D5 and PR1-1j remain unresolved/bounded. Baseline B-01 nevertheless records `A_ready_after: true`, live blocking edge and zero edge-removal records. Current `crates/pim-core/src/appspec/readiness.rs` still treats tombstone as satisfaction; `model.rs::Op` lacks participation, restore and stable-payload-update operations.
- **measured:** Existing `crates/pim-sqlite/tests/journal.rs::rebuild_equivalence_memory_vs_sqlite_file` covers exact iota copying, reopen and rebuild; `crates/pim-git/tests/journal.rs` covers rebuild and snapshot/replay. These are reusable seams, not evidence this new corpus has run.
- **measured:** All 16 source files pinned by `docs/overview/sources.json` match their recorded SHA-256 values. Its pinned revision is 7fc06d32c869c70aad6bf4614c501b2595d503c5; overview already separates shipped, accepted-unimplemented and proposed behavior.

### Implications for Plan

**inferred, corroborated by frozen scenario IDs and actual AppSpec/tests:** use five logical datasets with two cases each, not an unbounded Cartesian product:

| Case | Source oracle | Boundary |
| :-- | :-- | :-- |
| I1 retained completion | plan-007 NB-5; plan-008 S-01/S-53 | Record/point reads and close reason are distinct from unimplemented shared participation/views. |
| I2 dependency and gate | plan-008 S-04/S-08/S-52/S-54; `pim-core/tests/readiness.rs` | Basic readiness/gates exist; hidden/excluded target semantics stay separate. |
| G1 guidance supersession | plan-007 NB-1; plan-008 S-02/S-49; `apps/guidance.toml` | Recall/lineage and command behavior, not universal lifecycle. |
| G2 generic-write limits | ADR 0007 R4; `appspec_apps.rs::appspec_guidance_app_inexpressible_rules_are_accepted` | Generic writes do not inherit all command policy; no global rule engine added. |
| P1 evidence/assessment | plan-007 NB-2; plan-008 S-03/S-06/S-35/S-50 | Prefix-fold history is not a public as-of API; status changes are explicit app writes. |
| P2 parallel assertion identity | plan-009 B-06/S-F04-01/S-F07-02; ADR 0004/0007 | Distinct add/remove instances exist; stable payload update and confidence/range rules remain gaps. |
| X1 foreign edge and opaque ref | plan-008 S-19/S-20; plan-009 B-10/B-11/S-F09-01; ADR 0013 | ExternalRef is inert; current source-spec behavior is calibration, not accepted general foreign-state policy. |
| X2 cross-app refusal | plan-007 NB-4; plan-008 S-18 | Shipped provenance AppSpec refuses hypothetical claim-to-issue edge; refusal is a pass only for the refusal oracle, not support for the feature. |
| N1 legitimate graph cycle | plan-007 NB-3; plan-008 S-09; plan-009 S-F06-01 | Unbound nonblocking relation cycles are allowed; no ontology app or inference claim. |
| N2 blocking-cycle controls | plan-008 S-91/92/93; plan-009 B-08/09/12 | #14/#15/#16 remain measured defect owners; relation cycles are not scheduling errors. |

**inferred, corroborated by issue #36 and S-93 ambiguity:** separate harness-execution success from semantic result status. A reproduced defect is a successful measurement of incorrect behavior. Each new runtime cell starts not-run until exercised. Require manifest completeness rather than dropping cells.

**inferred, corroborated by #27 and execution-order:** contract and failure inventory may precede fixes. Do not certify trusted import/sync/recovery while applicable defects remain. Different logical loads record fresh label-to-birth-ID mappings; exact journal replay preserves original IDs/hashes.

### Recommendations

Preserve original bundles byte-for-byte. Add separate live/reopen/rebuild observations, explicit schedule sets, no silent SQLite-sync claim, and negative controls for retained visibility, blockers, parallel-edge multiplicity, legitimate cycles, inert references and refusal mutation. Carry individual #14–#22 owners and valid-writer versus injected-input provenance. Keep deletion target assertions accepted-unimplemented and current tombstone-only release a mismatch, never an accepted target oracle.

Ratify bounded admission recognition, unknown-field/identity handling, oracle-regeneration review and certification boundary explicitly. Do not resolve new foreign-state policy, restore D4, cancellation D5 or preview enforcement. Planning alone needs a no-change overview rationale; implementation later assesses its actual impact without silently re-pinning unrelated sources.
