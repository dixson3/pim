---
type: Reference
okf_spec: OKF-PLAN
description: 'BPMN standards, core/app ADR and real-code hydration sequence: preserve independent early work, require accepted profile-specific execution contracts, and keep regression oracles stable.'
---
# PIM investigation and hydration sequence

> **Full open-issue ordering review, 2026-10-29 UTC:** [execution-order.md](execution-order.md) expands this BPMN-focused intake with the existing safety defects, binding work and completion housekeeping. Use it for the preferred plan walk; keep this document for the original scope/owner rationale. Neither document approves execution.

This is an **issue-level roadmap**, not an approved implementation plan or BPMN conformance claim. The initial pass publishes the work sequence and establishes the layman overview. Detailed standards research has not run; no formalism or new core process model has been selected.

## What the new application changes

A reusable process definition, a running process, a visit to a step and an attempt at its work may need distinct identities. A single issue status cannot be assumed to encode loops, concurrent branches and repeated runs correctly. The investigation must decide the actual representation rather than hard-code a token model at intake.

Similarly, a graph relationship, a condition becoming true, permission to advance a process and permission to execute a host action are different concerns. Links to work/evidence in other namespaces must preserve app interpretation, visibility, authority and provenance. None of these is supplied merely by parsing BPMN XML or drawing a flowchart.

The desired planning example is a process run that generates issue/research/experiment work and collects facts linked to both that work and its specific process occurrence. It is a demanding consumer, not the definition of every PIM application.

## New coarse owners

| Issue | Kind | Deliverable | When it can start |
| :-- | :-- | :-- | :-- |
| [#36](https://github.com/dixson3/pim/issues/36) | H0 — code/test foundation | Reloadable multi-app graphs, stable semantic oracles, real SQLite/Git runner and per-case evidence | Now, under its scoped plan; independent of BPMN research |
| [#37](https://github.com/dixson3/pim/issues/37) | Standards/formalism investigation | Cited BPMN behavior inventory, alternatives, staged profile and unsupported register | Now; use tracked research, not an improvised engine |
| [#38](https://github.com/dixson3/pim/issues/38) | Core/app ADR investigation | Generic graph/operation and AppSpec contracts; explicit cross-ADR compatibility/amendment map | After #37 evidence, coordinated with #25/#8/#9 |
| [#39](https://github.com/dixson3/pim/issues/39) | H2 — real lifecycle code | Accepted app-owned completion, views/participation and supported deletion/repair slices | After H0 and the applicable slice contract; not after every future investigation |
| [#40](https://github.com/dixson3/pim/issues/40) | H3 — real process code | Load definition, instantiate, advance and resume an explicitly supported BPMN profile | After H0/#38 plus the necessary accepted/implemented slice interfaces |
| [#41](https://github.com/dixson3/pim/issues/41) | H4 — integrated application | Planning-process run, generated work and linked provenance facts with rework/resume tests | Implementation after H3; requirements may inform research now |
| [#42](https://github.com/dixson3/pim/issues/42) | Maintained explanation | Layman source and tabbed HTML, diagrams, source pins and truthful capability status | Initial baseline now; impact check at every later ADR/hydration milestone |

**H1 already has an owner:** [#28](https://github.com/dixson3/pim/issues/28), stable edge-instance identity and payload operations. It is not duplicated as a new issue. H0 supplies its real-backend regression gate.

## Recommended order and concurrency

**Start with H0 and the standards investigation independently.** H0 establishes how changes will be tested; #37 establishes which process behaviors must be understood. Neither needs the other to close before beginning.

**Hydrate independent accepted behavior early.** H1 (#28) and H2 (#39) use the accepted edge and lifecycle direction. Their implementation plans must settle still-open operation/serialization/conflict/API details. Work that does not depend on restore, purge or a full process engine should not wait for them.

**Use the BPMN evidence to inform the existing run/gate decisions before finalizing them.** #38, #25, #8 and #9 exchange draft interfaces after the relevant #37 findings. The next design investigation is therefore not simply #25 in isolation: its input should include the new process requirements. This does not reopen accepted lifecycle decisions automatically.

**Build one honest end-to-end profile.** H3 implements only reviewed semantics through real storage and library surfaces. Its plan names exactly which accepted milestones of H1/H2/#25/#8 it consumes. A broad issue need not be closed merely to provide one accepted interface; that interface must have explicit evidence and approval. A ready bead is not execution authority.

**Then exercise the planning/provenance application.** H4 supplies the cross-app example, including validation/rework and occurrence-specific evidence. It can use native PIM APIs without waiting for the whole beads emulator; it does not authorize replacement of real yoshiko-flow/beads usage.

## Existing investigations retained and updated

| Owner | Added input or changed boundary |
| :-- | :-- |
| [#7](https://github.com/dixson3/pim/issues/7) | Cross-cutting roadmap and current operator development policy; existing accepted lifecycle authority retained |
| [#25](https://github.com/dixson3/pim/issues/25) | Definition/run/occurrence identity, mixed-app satisfaction, repeated steps, completion and scope |
| [#8](https://github.com/dixson3/pim/issues/8) | Conditions/events, correlation, synchronization, durable host handoff and replay-safe effects |
| [#9](https://github.com/dixson3/pim/issues/9) | Definition versus AppSpec/binding/instance portability; no silent full-instance bundle |
| [#26](https://github.com/dixson3/pim/issues/26) | Durable facts citing ephemeral tasks/occurrences; retention, anti-resurrection and purge |
| [#27](https://github.com/dixson3/pim/issues/27) | Reframed from forward migration to current-format safety, reload/rebuild and fixture policy |
| [#28](https://github.com/dixson3/pim/issues/28) | H1 implementation owner; no blanket migration/all-lifecycle prerequisite |
| [#29](https://github.com/dixson3/pim/issues/29) | Beads consumer mapping and explicit app policies; planning process is another consumer |
| [#30](https://github.com/dixson3/pim/issues/30) | Incremental adapter over implemented library/app semantics, never a shadow process engine |
| [#34](https://github.com/dixson3/pim/issues/34) | Safe reversal remains unresolved; process compensation must not be presumed equivalent |
| [#35](https://github.com/dixson3/pim/issues/35) | Production deletion-preview guarantee, not automatic ownership of every process authorization question |

All eleven bodies were updated with the new scope; prior text is retained as historical where superseded. #27/#28 titles now reflect the new policy. No existing defect or delivered investigation was automatically closed.

## Hydration acceptance contract

Every code checkpoint identifies its accepted contract, unsupported boundary and real-code evidence. At minimum, report the source graph/loader, applicable ADR oracle, actual backend/API surface, replay/reopen behavior and negative controls. Add crash/concurrency schedules where the capability depends on them.

Keep expected behavior stable as formats change. A loader adjustment may change encoding, not quietly rewrite an assertion. Frozen plan-007/008/009 evidence remains historical; altered setups and new process cases are new evidence. An accepted-but-unimplemented rule is not counted as a pass. A known bug is not automatically a desired compatibility behavior.

During this architecture phase, **backward compatibility and forward migration are not requirements**. Current-format safety, identity and provenance still are. No store or real beads-data deletion is authorized. #17–#22 require individual evidence-based triage, not automatic dismissal under the new policy.

Conditional gates remain explicit: #34 before safe-restore claims; #35 before production deletion-preview claims; #26 before physical purge. Their absence does not block unrelated capabilities. No current code hydration may silently amend an accepted ADR.

## Work tracking and next-session handoff

The tracked coarse owners are GitHub issues with mapped local beads. Hard local dependencies encode only whole-issue prerequisites: #38 after #37; #28/#39 after #36; #40 after #36/#38; #41 after #40. Profile-specific readiness/authority prerequisites remain explicit in the bodies and must be translated into the implementation plan's gates; they are not falsely represented as broad issue closure.

Detailed plan-010 execution has **not** been approved or poured. Next, scope #36 for the regression foundation and #37 for the standards/formalism study in separate sessions; prepare #25/#8 with their BPMN consumer questions rather than select answers now. The product overview is under repository path `docs/overview/`; its initial delivery is a contribution to #42, not evidence that BPMN or the accepted lifecycle changes are implemented.
