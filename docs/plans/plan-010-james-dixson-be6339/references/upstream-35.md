---
type: Reference
okf_spec: OKF-PLAN
description: 'Upstream #35: Define production deletion preview/apply integrity and
  authorization enforcement'
---
# Upstream #35: Define production deletion preview/apply integrity and authorization enforcement

URL: https://github.com/dixson3/pim/issues/35

State at capture: OPEN

Complete body captured after authorized publication (2026-10-28 UTC):

## Current operator direction — BPMN and architecture hydration (2026-10-28 UTC)

The BPMN investigation may consume generic preview/authorization concepts, but this issue remains specifically responsible for production deletion preview/apply enforcement. Do not silently expand its accepted contract into all process transitions or gate execution authority; #38 and #8 own those broader interfaces.

This issue gates the production deletion-preview guarantee, not independent #28/#39 slices that do not expose that capability. Backward compatibility and forward migrations are not required in the current hydration phase; real mutation-time authority and freshness checks are still required wherever this guarantee is claimed.

**Current development policy:** incremental real-core hydration is permitted as architectural points are settled, under scoped acceptance/execution gates. Backward compatibility and forward migrations are not requirements during this phase. Reloadable multi-app regression datasets must preserve established ADR behavior, identity/provenance and current-format safety; no permission to erase existing or real beads data is implied.

---

## Historical scope (retained; current direction above supersedes conflicting phase-policy/prerequisite wording)

## Purpose and authority

Follow-up to #24 / plan-009 REC-06 and REC-09. The operator accepted the behavioral preview/apply contract and requested capture of remaining questions not already owned by existing issues. No open issue currently explicitly owns production deletion-preview token enforcement.

The existing demonstration is a **replica-side registry model**, not a cryptographic token, authentication system or production authorization mechanism. This issue defines how the accepted behavior is enforced by real APIs; it does not reopen the accepted deletion direction or authorize implementation.

## Accepted behavioral requirements

- Apply only an issued, unmodified preview, bound to the intended operation, node, mode and target scope.
- Bind freshness to the graph snapshot and authority context; check stale authority before stale snapshot and revalidate authority at mutation time, including every namespace phase/retry.
- Strict deletion must not silently become partial. Partial results must expose unresolved effects without leaking unreadable identities.
- Preview must not promise knowledge of unseen remote or tenant-hidden edges. Preserve the PR1-4f case where a restricted preview cannot predict foreign effects and apply may report partial.
- Preserve accepted INT-01/INT-02, operation/edge identity, lineage and the rejection of AD-8a. Do not move authoritative lifecycle semantics into the CLI/emulator.

## Questions this issue owns

- Choose an issuance/validation mechanism and trust boundary: opaque server-side handles, integrity-protected payloads, or another justified design. Cryptography is not mandated merely because the model used a registry.
- Specify operation/node/mode/scope and principal binding, token replay/reuse, expiration, cross-process/restart and cross-replica behavior, and invalidation after deletion/restoration.
- Define real snapshot identity and authority-version/epoch sources. A graph snapshot unchanged since preview does not imply permissions remain valid.
- Specify the validation-to-write atomicity boundary and TOCTOU behavior. Authority loss between phases must produce truthful denial/partial states, not unauthorized writes or false success.
- Define restricted-visibility prediction accuracy, redaction and error precedence. Distinguish permitted uncertainty from a falsely advertised applied/complete result.
- State backend/app/host responsibilities and map the contract to library APIs and bindings. Reuse existing authorization where appropriate; do not expand this into the whole encryption-at-rest plan.

## Required evidence and output

A proposed production enforcement contract, explicit threat/trust assumptions and integration interfaces, plus concrete acceptance tests corresponding to frozen F13 and supplemental PR1-4a–4f. Include altered node/mode/token, forged/unknown tokens, stale graph, authority revocation with unchanged graph, restricted scope, retries, duplicate application and restart/replica cases. Distinguish model tests from real backend enforcement and document unsupported environments.

Source: [plan-009 impact-preview contract](https://github.com/dixson3/pim/blob/1a939eda2b43637d7548dcdefd4808ddafb2a471/docs/plans/plan-009-james-dixson-5e14fc/design/impact-preview.md), REC-09 in `design/deletion-adr.md`, and the PR-1 resolution evidence. No shipped vulnerability is alleged: the preview API itself remains proposed.

#28 remains the edge/API implementation owner; #27 owns required record formats; #30 is adapter-only; #8 gate execution authority is a different concern. Coordinate with plan-003 only where an actual authorization dependency is established. Production code requires a separately approved plan; this issue does not grant that authority.

