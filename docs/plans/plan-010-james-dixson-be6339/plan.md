---
type: Plan
okf_spec: OKF-PLAN
description: Scoping record for BPMN semantics, core/app ADR implications and interleaved
  real-code hydration; issue roadmap published, no implementation plan approved.
id: plan-010-james-dixson-be6339
author: james-dixson
created: '2026-10-27'
status: scoping
---
# Plan: BPMN application and incremental architecture hydration

**ID:** plan-010-james-dixson-be6339
**Author:** james-dixson
**Created:** 2026-10-27
**Status:** scoping

## Objective
Capture the requested BPMN-flavored application, separate standards/formalism modeling from core/AppSpec ADR implications, and publish an interleaved investigation/code-hydration roadmap. Establish a truthful initial layman overview. This file is an issue-level scoping record, **not** an approved umbrella implementation plan.

## Motivation
The operator wants selected process definitions instantiated into namespaces, task-driven process advancement, cross-app readiness checks and planning work linked to evidence/facts. Repeated steps, concurrent runs, host effects and provenance expose questions beyond a static dependency DAG. Architecture should now be tested in real PIM increments instead of waiting for every design decision; stable regression oracles replace a requirement for backward compatibility or forward migration during this phase.

## Upstream Issues
| Issue | Title | Disposition | Notes | Resolved By |
| :-- | :-- | :-- | :-- | :-- |
| #36 | H0 reloadable regression corpus | deferred | New code/test foundation owner | Future scoped execution |
| #37 | BPMN semantics and formalisms | deferred | New standards investigation owner | Future tracked research |
| #38 | Core/AppSpec factoring and ADR impact | deferred | Separate from standards interpretation | Future scoped investigation |
| #28 | H1 stable-edge implementation | partial | Existing owner; revised prerequisites | Future slice plans |
| #39 | H2 accepted lifecycle hydration | deferred | New implementation owner; independent slices | Future slice plans |
| #40 | H3 bounded BPMN runtime | deferred | After accepted profile-specific contracts | Future scoped execution |
| #41 | H4 planning/provenance application | deferred | Native consumer; not emulator cutover | Future scoped execution |
| #42 | Maintained layman overview | partial | Initial baseline in this pass; ongoing maintenance remains | Baseline plus later updates |
| #7, #8, #9, #25, #26, #27, #29, #30, #34, #35 | Existing cross-cutting owners | partial | Scope/policy clarified without duplication | Their separate investigations |

## Investigation Findings
Read-only local scoping identified actual existing formula pour and app binding surfaces, single-AppSpec readiness, non-durable local trigger callbacks, and unresolved foreign-state/process interpretation. See `findings/local-scoping.md`. This is repository evidence, not BPMN standards research. No formalism has been selected.

## Approach
The BPMN intake and slice gates are in [roadmap.md](roadmap.md). The subsequent complete open-issue review and preferred plan walk are in [execution-order.md](execution-order.md), including the existing integrity/readiness defects, bindings and completion housekeeping. Source authority and the operator's changed development policy are in [operator-direction.md](references/operator-direction.md). The first-pass choice was issues plus initial overview; detailed research and implementation are deferred to scoped sessions.

Use #36 and #37 as independent starting points. Hydrate settled #28/#39 slices while #37 informs #38/#25/#8/#9. Implement #40 only against accepted, applicable interfaces, then demonstrate #41. #34/#35/#26 gate safe restore/production deletion preview/purge claims, not all independent work.

## Epics
No executable epics are approved or poured. Coarse scope and ownership are recorded in mapped upstream issues; detailed task decomposition and success commands belong to each selected investigation or hydration plan. Do not infer implementation authorization from this scoping record.

## Gates
### Start Gate (mandatory)
- Type: human
- Approvers: operator

The roadmap/intake delivery is authorized. New ADR acceptance and execution approval remain separate acts. This plan has no approved content fingerprint and must not be passed to execute as though it were ready.

## Risks & Mitigations
| # | Risk | Severity | Mitigation |
| :-- | :-- | :-- | :-- |
| R1 | Flatten BPMN into a static DAG and lose behavior | high | Whole-surface inventory, explicit profile/unsupported register and semantic traces |
| R2 | Encode unsettled run/authority semantics in a spike | high | Accepted slice contracts and an explicit ADR impact register before authoritative hydration |
| R3 | Change fixture expectations to fit new code | high | Preserve semantic oracles and frozen evidence; report new/unsupported cases separately |
| R4 | Continue obsolete migration prerequisites | med | Supersede phase policy in #27/#28 and retain historical wording as history |
| R5 | Overview implies accepted means implemented | high | Separate status badges, source pins, code baseline and update checks |

## Success Criteria
Detailed execution criteria are intentionally not drafted yet. The criteria below cover this intake only; they do not satisfy future implementation criteria or make this scoping record ready for execution.

| # | Criterion | Verification | Discharged-by |
| :-- | :-- | :-- | :-- |
| SC1 | Publish deduplicated scopes and explicit hydration gates with the revised policy | manual: inspect roadmap, mapped issues and full-body publication receipts | Intake record; no execution bead |
| SC2 | Establish a sourced overview distinguishing shipped, accepted and proposed behavior | manual: inspect overview, semantic review and browser/source test receipts | Initial overview contribution to #42 |
