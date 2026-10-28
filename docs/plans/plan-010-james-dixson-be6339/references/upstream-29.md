---
type: Reference
okf_spec: OKF-PLAN
description: 'Upstream #29: Define yoshiko-flow beads compatibility contracts, pim
  apps, and conformance tests'
---
# Upstream #29: Define yoshiko-flow beads compatibility contracts, pim apps, and conformance tests

URL: https://github.com/dixson3/pim/issues/29

State at capture: OPEN

Complete body captured after authorized publication (2026-10-28 UTC):

## Current operator direction — BPMN and architecture hydration (2026-10-28 UTC)

The new #41 planning-process application is an additional concrete consumer: BPMN-modeled planning steps generate/associate issue, research and experiment tasks and link result facts to task and process occurrences. Capture any resulting interface/app-policy requirements here without redefining all PIM behavior around yoshiko-flow.

Keep stage-1 captures frozen; new conformance cases are explicit additions. Cancellation/cascade choices remain explicit per-app D5 decisions, not successful completion by default. #37/#38/#25/#8 own process semantics, factoring, run and event authority; #40 provides accepted native process capabilities. A native planning demonstration may precede full #30 emulator delivery, and does not prove all existing consumers conform or authorize cutover.

**Current development policy:** incremental real-core hydration is permitted as architectural points are settled, under scoped acceptance/execution gates. Backward compatibility and forward migrations are not requirements during this phase. Reloadable multi-app regression datasets must preserve established ADR behavior, identity/provenance and current-format safety; no permission to erase existing or real beads data is implied.

---

## Historical scope (retained; current direction above supersedes conflicting phase-policy/prerequisite wording)

## Plan-009 acceptance handoff: explicit cancellation/cascade mapping — 2026-10-28 UTC

The operator accepted plan-009 INT-01/INT-02 and REC-01–REC-12, rejecting AD-8a. This is input to app mapping/conformance, not a claim that conformance is complete or that production behavior changed.

The proposed `beads-*.toml` app set must explicitly decide, from actual caller requirements, **which apps receive cancellation states and/or declared cascade rules**, or record that none are needed. Specify state meaning, permitted authority and transitions, readiness versus successful completion, container/run aggregation and the tests demonstrating the selected behavior. Retain-all/no cascade remains the default; cancellation must not be silently equated with successful completion. This is the still-open D5 choice, not automatically decided by accepting optional policies.

#7 owns the broader non-beads cross-app decision; #25 and #8 consume these policies for run ownership and synchronization. #34 owns safe restore plus the irreversible-first/restore-enabled release decision; #35 owns production preview/apply enforcement. Reuse those contracts rather than create adapter-owned lifecycle semantics. Earlier captured requirements and known bd divergences remain evidence, not authorization to reproduce bugs.

#29 remains OPEN: stage-1 capture is delivered, while app mapping and full conformance remain unfinished. This addition assigns an explicit decision inside that existing scope; it does not reopen or duplicate the capture project.

---

## Goal and operator authority
A primary pim goal is replacing the operator's use of beads in yoshiko-flow. Define a compatibility/conformance suite for the DAG-oriented workflows actually depended on there, then use it to evaluate pim's app definitions and a future beads-emulator. This is requirements/test-design intake; no implementation plan is approved by filing it.

## Scope: observed consumers, not all of beads
Inventory yoshiko-flow source, installed skill/helper call sites and relevant tests to identify the exact bd commands, options, JSON fields, exit codes and behavioral assumptions in use. Record which source/version was inspected and pin the reference bd version(s); do not infer the required surface from beads documentation alone or claim the inventory is already done.

Cover the used subset of tasks/beads, epics/containment, gates, formulas and pour/instantiation, loops, wisps/ephemeral work, readiness and blockers, typed dependency management, claims/status/close/reopen, references and graph inspection/repair. Include history/provenance, discovery/linkage and resume/idempotency where consumers depend on them. Determine required bulk/transaction behavior from actual calls. Upstream-oriented GitHub/GitLab sync/mirroring is excluded; external refs used as local node metadata may still be required and must not be dropped just because the name contains 'ref'. No Dolt-storage emulation requirement is implied.

## Deliverables
- A versioned consumer-contract matrix: caller and source location, command/options, expected JSON and exit behavior, semantic effects, confidence/evidence, required/optional/excluded classification, and intentional incompatibilities.
- A proposed `beads-*.toml` app set that expresses the required workflows using pim's app facilities. Justify single versus multiple apps/namespaces; filenames alone are not an architecture decision. Identify missing pim capabilities rather than concealing them in adapter code.
- Executable black-box/differential scenarios runnable against isolated real-bd and pim-backed fixtures, plus consumer integration tests. Use a genuinely independent expected semantic contract rather than simply asserting two copies of the same implementation agree.
- Assert resulting graph/state and subsequent ready/dependency outcomes as well as CLI/JSON shape. Normalize generated IDs/timestamps only where consumers do not rely on their structure or ordering; do not normalize away real semantic differences.
- Exercise malformed/missing input, closed and live gates, cycles, diamond/fan-in graphs, disconnected components, repeated requests, crash/resume and partial success, formula expansion, loop growth, wisp completion/removal, and references to removed/ephemeral objects where required by consumers.
- Maintain a gap report mapping each missing behavior to a pim-library/app capability or permitted adapter conversion. Do not demand bug-for-bug replication: document and obtain approval for deviations from consumer-required behavior.

## Architectural boundary
The future emulator may perform argument/option translation, ID/error/JSON impedance matching, output formatting and calls into pim's APIs. Authoritative graph, memory, lifecycle/state, readiness, dependency, gate, formula/loop and retention behavior must be implemented through pim libraries and app definitions. No adapter-owned shadow graph, readiness algorithm, workflow engine or independent persistence backend. Necessary missing capabilities become pim work, not adapter shortcuts.

## Dependency sequence
Start the inventory and baseline contract capture alongside #23, BEFORE freezing lifecycle/readiness/gate/ephemeral contracts in #23–#26 and #8. This is an external-use-case constraint on those investigations, not a reason to implement every beads concept in core. Incremental tests can run as capabilities become available; full conformance does not block beginning #23. The emulator implementation depends on this matrix and the applicable accepted pim contracts. #27's no-active-store scope applies: test fixtures only; no production pim migration is needed. Umbrella: #7.

## Implementation consumer
#30 is the beads-emulator implementation consuming this matrix and test suite. Provide early constraints to #23 before lifecycle acceptance.

