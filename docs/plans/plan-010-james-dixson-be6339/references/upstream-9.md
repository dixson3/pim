---
type: Reference
okf_spec: OKF-PLAN
description: 'Upstream #9: Clarify binding portability: AppSpec documents, binding
  manifests, or app-instance bundles'
---
# Upstream #9: Clarify binding portability: AppSpec documents, binding manifests, or app-instance bundles

URL: https://github.com/dixson3/pim/issues/9

State at capture: OPEN

Complete body captured after authorized publication (2026-10-28 UTC):

## Current operator direction — BPMN and architecture hydration (2026-10-28 UTC)

Include reusable process-definition/version artifacts and their instantiation parameters in the portability comparison. Distinguish AppSpec document, namespace binding, definition, live process instance and exportable run snapshot. #37 supplies BPMN standards inputs; #38 proposes the generic factoring and #25 owns run/occurrence identity. Do not assume a process definition is just an AppSpec or that importing one implies executing it.

Preserve source element identity, exact document/version provenance as required by the selected contract, explicit unsupported-capability diagnostics and safe namespace remapping. Host credentials/execution authority remain excluded. Pointer-only apply/fold/rebuild/sync is unchanged. Initial definition loading need not bundle live-instance export; no full bundle is selected here.

**Current development policy:** incremental real-core hydration is permitted as architectural points are settled, under scoped acceptance/execution gates. Backward compatibility and forward migrations are not requirements during this phase. Reloadable multi-app regression datasets must preserve established ADR behavior, identity/provenance and current-format safety; no permission to erase existing or real beads data is implied.

---

## Historical scope (retained; current direction above supersedes conflicting phase-policy/prerequisite wording)

## Current coordination update — post-plan-006 operator review

Read #7's current operator decisions first; they supersede the historical preference-only edge wording below. Stable edge-instance identity and immutable endpoints/type are accepted as a direction, not implemented. Pre-v1 migration-forward is the policy (#27); no old-client compatibility or downgrade guarantee is required.

Portability investigation may proceed independently. If app-instance bundles are selected, final scope must align with #25 run ownership and #26 namespace/per-node retention: distinguish namespace, instance and run identity; specify whether ephemeral data may be exported/promoted, whether a bundle retains run receipts, and what happens to references crossing retention domains. Do not accidentally export credentials, host execution authority or purged payloads. These are investigation questions, not a decision to build a full instance bundle. Migration mappings follow #27, and the accepted pointer-only/no-dereference replay boundary remains.

---

## Historical intake (preserved)

## Purpose
Clarify binding-portability terminology and scope before implementing another import/export surface. The operator requested this question be captured upstream after the agreed ADR audit corrections; no particular solution is selected.

## Original request and interpretation gap
Project Pi session `2026-10-20T14-07-47-819Z_01a159a3-c66b-7174-9ebb-f07610aa8e79.jsonl`, line 433, timestamp 2026-10-24T19:11:44.817Z:

> yes .. lets revise to C + hybrid commands + journal-resident bindings .. for journal resident bindings i think this also begs the need to have some convienience subcommands to export/import the bindings into a store

The ensuing design interpreted portability chiefly as AppSpec document import/export. The session contains no explicit resolution of whether "bindings" also means namespace-to-AppSpec mappings. This is an ambiguity, not proof that the implementation violated an approved requirement.

## Current contract
ADR0012 records `_config` AppSpec documents, namespace registrations, settings and namespace→AppSpec bindings. The active binding is selected deterministically from open binding nodes, with ambiguity detection/repair. AppSpecs have byte-exact document hashes; app-bound nodes are stamped with app/app_hash. `pim app import/export` transfers AppSpec documents. Journal sync carries journal-resident bindings and specs, but that is not the same as selective portability between otherwise unrelated stores. Plan005's high-level bindings leave file import/export in the CLI.

Sources: `docs/adr/0012-cli-surface-and-journal-bindings.md`; `crates/pim-app/src/{app,config,store}.rs`; plan002 and plan005. Baseline a3aff5d.

## Alternatives to decide
1. AppSpec-only portability: current import/export is the desired scope; make terminology explicit and document binding a destination namespace separately.
2. Binding manifest: export selected namespace→spec mappings plus exact AppSpec documents/hashes and optionally default-namespace settings, without user graph data. Import offers explicit namespace remapping and conflict handling.
3. Store/app-instance bundle: include selected graph data with configuration. This is a substantially larger data migration product and must not be smuggled into a binding convenience command.

## Questions a future plan must resolve
- Is a binding identified by a source journal node ID, namespace name plus AppSpec hash, or a portable logical identity? Recreated config nodes can have different creation IDs.
- Are unbound namespaces, multiple instances of one app, ambiguity, inactive/closed historical bindings and defaults included?
- How are conflicts, existing differently stamped nodes, namespace remapping and --force handled? Is import atomic and idempotent? Provide dry-run output.
- Are exact source document bytes required? Hash verification should not silently normalize them.
- Must capabilities/builtin IDs be checked against the destination runtime? What happens to custom app commands on older clients?
- Where are local-only store paths, replica IDs and credentials excluded? Do not leak a machine's .pim/pim.toml as portable configuration.
- How does this interact with future encryption and namespace authorization? Plan003 stays scoping pending solid data models/core primitives; no encrypted-bundle format is approved here.

## Expected resolution
An explicit terminology decision and ADR0012 amendment, then a future yf-plan only if a new portable manifest/bundle is selected. Preserve existing document import/export behavior while the question is open.

## Planning-session handoff (2026-10-25)

Shared operator direction, edge-identity alternatives, and local worktree/validation state are captured in https://github.com/dixson3/pim/issues/7 under “Operator follow-up and cold-session handoff”. Read that section before drafting this plan. The operator leans toward stable edge-instance identity (B), but explicitly defers selection until the lifecycle investigation is complete; no edge-update API is approved. This does not prevent independent investigation of this axis.

The audit corrections, short-ID implementation, and deferred edge-identity decision are now **committed and pushed to `main`**: https://github.com/dixson3/pim/commit/60e5caa7bec392181b6ba0d8d23f214d8528a48d. This supersedes the earlier uncommitted-worktree warning. New sessions should fetch/pull this commit (or a descendant) before planning. Coordinate overlapping files across sessions. Encryption remains in plan-003 scoping pending sufficiently solid data models/core primitives.

Local ADR0013 preserves the accepted pointer-only reference boundary: apply/fold/rebuild/sync never dereference targets. The RFC 3986/RFC 8089 profile and resolver-trait signature remain proposals, not implemented APIs; portability must not silently become attachment copying, credential transport, or automatic dereferencing. Gate-semantics context: https://github.com/dixson3/pim/issues/8. ADR/SPEC-grounding standard: https://github.com/dixson3/yoshiko-flow/issues/453.

