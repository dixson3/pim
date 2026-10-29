---
type: Reference
okf_spec: OKF-PLAN
description: 'Recommended plan walk for every open PIM issue: regression bootstrap, bounded integrity fixes, early accepted hydration, sourced process decisions, native and compatibility consumers, then release; no status changes or execution approval.'
---
# Recommended PIM plan order — 2026-10-29 UTC

## Assertion

**Start the next implementation-planning session with #36's regression bootstrap and the bounded #27 current-format contract. Start #37's standards study independently.** Do not begin with a general BPMN engine, a full restore protocol, package publication or a repeat of the already delivered consumer capture.

Use the plan-sized sequence below as the default single-implementation-lane **priority order, not a blanket prerequisite chain**. Independent, isolated work may overlap; where the recorded scope permits it, a capability can depend on a reviewed milestone of a still-open issue. In particular, #15/#16 can run alongside storage repairs, #5 can begin early, and app-owned completion/views in #39 need not wait for all of #28. New write/rebuild paths still require their applicable safety gates.

This does not waive existing whole-issue prerequisites: #40 currently requires #36 and #38 complete. A milestone-only substitution for either requires explicit scope/dependency reconciliation first. Existing operator acceptance and a separately approved execution plan remain required.

## Inventory corrections

The fully paginated GitHub inventory contains **35 open issues**. This document covers the **32 PIM issues**; the separate tooling plan covers its three issues without mixing skill design into PIM architecture.

All 35 have local mappings, but only 25 are locally open. #14–#22 are locally closed **hoisted-upstream tombstones**, not completed fixes. They remain genuine upstream work. #6 maps to the completed plan-005 epic and is a completion-reconciliation candidate, not another implementation project. These ten records explain the misleading difference between the local push enumeration and GitHub's worklist. When a plan consumes a hoisted defect, give its implementation real open execution work or use the approved unhoist procedure; never treat the old closed transfer record as a satisfied technical prerequisite.

Plan-005 implementation commits are ancestors of HEAD and cached origin/main, with recorded native/parity evidence; tests were not rerun by this ordering review. Its deferred publishing, wrappers and sync work remains in #10/#11/#12. Propose #6 closure after checking its completion receipt; do not close it merely because its local bead is closed.

Plans 003, 010 and 011 remain **scoping**, without approved execution fingerprints. There is no already-approved next plan to execute.

## Default plan walk

| Order | Plan-sized scope | Issues | Reason and exit boundary |
| :-- | :-- | :-- | :-- |
| 0 | Completion housekeeping | #6 | Reconcile the completed binding plan's tracker; keep #10–#12 open. No new implementation plan needed. |
| 1 | Regression bootstrap and current-format contract | #36, bounded #27 | Establish reusable real-backend cases and explicit admission/reload rules. Record known failures instead of requiring them fixed before the harness exists. |
| 2 | Safe opening and decoding | #17, #18, #21 | Refuse unsupported/ambiguous data before target mutation and avoid lossy identity reconstruction. Supporting old formats is not required. |
| 3 | Journal admission, sync and cold recovery | #19, #20, #22 | Fence writes after journal/rebuild failure, validate before authoritative reference promotion and recover from unusable snapshots when the WAL is intact. |
| 4 | Deterministic dependency readiness | #15, #16 | Correct current same-version merged dependency behavior and diagnostics before relying on it to assess new workflow behavior. Do not ban arbitrary graph or process cycles. |
| 5 | H1 stable edge implementation | #28 with #14 disposition | Implement the accepted identity direction and settle conflicting same-ID input/index invariants in the same plan. No requirement to support mutable endpoints. |
| 6 | First H2 app-state slice and inspection | Applicable #39 slices, #5 | Completion/views may run independently of unfinished edge work; consume #28 only where a slice needs it. Read-only #5 can begin earlier. Do not guess foreign-state interpretation or claim production deletion/restore. |
| 7 | Process identity and app factoring | #38 framing, #25 | Use #37 evidence plus early #29 mapping and #41 consumer scenarios. Establish definition/run/occurrence and mixed-app ownership contracts. #38 is not closed by this framing milestone. |
| 8 | Event/host authority and minimum portability decisions | #8, then bounded #9 | Use separate focused plans: execution intent/correlation and host-effect authority first; decide what definition/spec/binding portability means without smuggling in full instance-bundle export. |
| 9 | Bounded cross-ADR/AppSpec consolidation and remaining H2 | Final #38 decisions, applicable #39 slices | Accept the factoring, amendment dispositions and interfaces needed by the chosen process profile, recording unrelated unresolved capabilities separately. Keep deletion/purge on their distinct branches. Do not silently treat partial #38 as full completion. |
| 10 | H3 then H4 native consumer | #40, then #41 | Implement one honest supported process profile, then prove the planning/task/provenance interaction with real reload/resume traces. No full BPMN or real-workflow cutover claim. |
| 11 | Compatibility consumer completion | #29 conformance, #30 | Finish the agreed consumer contract against implemented primitives and build the adapter without a shadow engine. Mapping starts earlier; this is not a requirement that #30 wait for BPMN. |
| 12 | Optional binding-surface consolidation | #12, #11 | Sync may be exposed earlier after its safety gate; typed wrappers follow settled canonical shapes. Neither is an automatic prerequisite to publishing a narrower generic-envelope package. |
| 13 | Release-profile verification and publication | #10 | Start Linux/Windows CI preparation early enough to expose platform problems. Actual publication follows evidence and authorization for the explicitly included capabilities, not every earlier row. |

This is several narrow plans, not a plan with all the rows as epics. Research, ADR acceptance, code hydration and release authorization remain distinct deliverables.

## Work that starts earlier or proceeds alongside the default lane

### #37 — start the standards study alongside foundation work

Source and pin BPMN behavior before choosing the PIM process model. Compare alternative formalisms with explicit semantic losses; assess OWL2's possible vocabulary/inference/constraint role without assuming it executes processes. The study need not wait for storage fixes, and storage fixes need not wait for the study. Preserve reusable source-processing tools and clause-linked outputs so later plans do not repeat the entire research context.

### #29 — split mapping from full conformance

Stage-1 capture is delivered. Use it now to map consumer requirements to app policies and expose missing contracts; do not repeat all capture work merely because a new application was added. That mapping informs #25/#8/#38. Full conformance follows implemented primitives and can grow alongside #30, but neither a mapping document nor one native example closes #29.

The native #40/#41 path does not wait for the emulator. Conversely, a beads adapter using already accepted/implemented primitives need not wait for the full BPMN profile. With one available context, prefer the native planning example before finishing the adapter: it tests the shared model without simultaneously debugging the legacy interface. Reassess scope only by explicit operator decision; do not silently cancel #30.

### #41 — bring native consumer requirements forward

Before #25/#8/#38 are finalized, capture the native planning scenario's one-step/many-tasks behavior, repeated review occurrences, fact-to-task/occurrence links, evidence retention and task-generation authority. Use those as acceptance scenarios when choosing #40's profile. This is requirements work, not early execution of the demonstration or another prerequisite to unrelated foundation work. Keep the implemented demonstration after #40.

### #12 and #11 — useful, but not architecture prerequisites

Expose sync after #19/#20 admission and recovery tests are trustworthy; no BPMN dependency is needed. Keep parity checks with each core change throughout the sequence. Typed wrappers should follow a deliberately selected canonical envelope/app-command surface, not a universal feature freeze and not prematurely guessed process structures. Package CI preparation should begin early enough to reveal Linux/Windows constraints. Actual publication under #10 requires its own authorization and release-profile evidence. A generic-envelope release can explicitly exclude typed wrappers, sync and BPMN; it then does not depend on those optional capabilities. Do not quietly grow the release profile to include every preceding issue.

## Conditional decision/code branches

**These are separate branches, not a deletion/restore/purge barrier in front of #40/#41.** Required app-state and process contracts feed the native runtime; deletion, restoration and reclamation feed only a profile that claims them.

| Owner | Decision timing | What it actually gates |
| :-- | :-- | :-- |
| #35 | Before a production deletion preview/apply slice of #39 | The claimed freshness, integrity, restricted-visibility and mutation-time authority guarantees; not unrelated state/view work |
| #34 | Resolve D4 before choosing the deletion release profile; investigate stronger restore semantics when that capability is included | If the operator explicitly chooses irreversible-first, deeper safe-restore work can remain later. That choice has **not** been made and must not be silently inferred. |
| #26 | Establish relevant lifetime/retention policy after run identity is understood | Purge/reclamation or ephemeral-data guarantees. A retained-history native example need not wait for physical erasure across all replicas. |
| #9 | Minimum definition/spec/binding portability decision in the process-contract stage | A selected import/export surface. Full live-instance bundle implementation is not automatically required to load a definition. |

BPMN compensation is not presumed equivalent to graph restore. Cancellation is not successful completion. Default retention of history is not a purge guarantee. No registry-model demonstration is production tenant security.

Encryption plan-003 has no open tracker in this inventory and is still scoping. Revisit its identity/authorization interfaces with #8/#35/#38; do not accidentally require a complete encryption system before a local process experiment, or claim that such an experiment already supplies production access control.

## Why the integrity work stays in scope

The new no-backward-compatibility/no-forward-migrations policy removes a migration chain, not the obligation to protect data that current code opens or admits. #17/#18 concern mutation before safe recognition; #21 concerns identity-changing lossy decoding; #19/#20 concern active-journal admission and stale writers; #22 includes current-version snapshot failure despite an intact WAL.

Several reproductions use injected unsupported records. Retain that provenance: they do not prove ordinary valid writers generate those records. The appropriate resolution can be explicit safe refusal rather than continued interpretation or migration. #14's changed-endpoint replay must receive an explicit admissibility/index disposition; do not require a mutable-endpoint feature just to close it.

Corpus **bootstrap** may record these failures before fixes. Corpus **certification** for a capability may not count an expected defect as correct behavior. Isolated fresh-valid-store spikes can proceed with disclosed limits; trusted import/sync/recovery claims require the applicable fixes or reviewed contract resolution.

## Ongoing owners, not giant extra implementation plans

- **#7:** architecture coordination and remaining cross-cutting decisions. Do not duplicate #28/#39/#40 work as a second umbrella implementation.
- **#42:** update the layman overview, or record a no-change rationale, at each ADR/implementation milestone. Its initial baseline exists; ongoing explanation does not wait for generic authoring infrastructure.

This order review changes no ADR, core behavior or declared capability, so the overview's existing implementation/status claims do not need re-pinning merely to reflect scheduling.

An imminent beads cutover would move the selected #29/#30 lane ahead of the native demonstration. A near-term package release would elevate its exact binding/CI profile. Restore-enabled deletion would put deeper #34 work on that capability's critical path. Newly declared active stores would require revisiting #27. None of those changed priorities has been declared in this request.

## Complete PIM issue coverage

| Issues | Disposition in this order |
| :-- | :-- |
| #5 | Read-only inspection alongside early app-state hydration |
| #6 | Completion reconciliation, not new implementation |
| #7 | Continuous coordination |
| #8, #9, #25 | Focused process/run/authority/portability decisions |
| #10, #11, #12 | Deferred publication, typed wrappers and safe sync exposure; not lost behind the BPMN work |
| #14, #15, #16 | Edge-input/index disposition and current dependency-readiness defects |
| #17, #18, #19, #20, #21, #22 | Bounded current-format integrity, admission and recovery work |
| #26, #34, #35 | Explicit conditional retention, restore-rollout and deletion-preview gates |
| #27, #36 | Bounded foundation contract and reusable corpus, with later per-slice certification |
| #28, #39 | Early and later accepted hydration slices |
| #29, #30 | Early consumer mapping; later full conformance and adapter |
| #37, #38 | Standards research followed by staged core/app factoring and ADR consolidation |
| #40, #41 | Native runtime and integrated planning/provenance demonstration |
| #42 | Continuous product explanation |

The full issue bodies, local statuses and comments are preserved in `references/open-issue-order-*.json`. This is a recommendation, not an upstream status/dependency rewrite or approval to execute. No issue was closed or reopened by this review.
