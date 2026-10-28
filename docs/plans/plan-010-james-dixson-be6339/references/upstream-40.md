---
type: Reference
okf_spec: OKF-PLAN
description: 'Upstream #40: H3: Hydrate an accepted BPMN profile through real definition
  loading and process advancement'
---
# Upstream #40: H3: Hydrate an accepted BPMN profile through real definition loading and process advancement

URL: https://github.com/dixson3/pim/issues/40

State at capture: OPEN

Complete body captured after authorized publication (2026-10-28 UTC):

## Purpose
Implement a bounded end-to-end BPMN application using real pim libraries after its semantic profile and core/app contracts are accepted. Load a definition, instantiate/pour into a namespace, update work, and advance the process with durable observable state. This is not blanket full BPMN support.

## Required path
- Parse/validate input safely, pin definition identity/version and preserve source element identity. Refuse or explicitly report unsupported constructs without silently dropping their meaning.
- Separate reusable definition, run/instance and step occurrence/attempt according to accepted contracts. Define pour idempotency and parameter binding, repeated instantiation and restart behavior.
- Implement the accepted branching/join/loop/event subset, run completion and task-driven advancement; name unsupported features. Cross-namespace state checks expose work when eligible without granting mutation/host execution authority.
- Preserve intent/correlation and idempotency through interruption, duplicate notifications, competing completions and rebuild. Replaying a journal must not repeat external side effects. A callback firing once in one process is not a durable scheduler.
- Keep app interpretation in the designated library layers; CLI/native bindings are consistent surfaces, not separate engines. Real host workers or timers need explicit interfaces and tests, not hidden background magic.

## Dependencies and tests
Consume the semantics/formalism study, accepted AppSpec/core factoring, #25 ownership, #8 gate/event authority, #28 identity and applicable H2 lifecycle slices. The regression corpus provides real SQLite/Git evidence. Use defined per-slice milestones if a coarse upstream issue contains more than the first profile needs; do not fake closure of the broader issue.

Deliver supported-profile manifest, small traceable BPMN examples, real backend traces and cold-resume tests. Include at least the accepted profile's branch/join and repeated-step adversarial cases rather than only a linear happy path. Complete behavioral inventory/negative diagnostics remains mandatory even when implementation is staged.


## Development and authority boundary
During the current architecture-hydration phase, backward compatibility and forward migrations are not requirements. Preserve reloadable regression datasets and accepted ADR behavior; this is not authority to erase existing data or the real beads database. Current-format integrity, identity/provenance and explicit unsupported input handling still matter. Model success is not real-backend proof. Filing this issue does not approve a particular architecture or execute its implementation plan.

## Sequence and ownership
Whole-issue prerequisites: #36 and #38. Before execution, its specific profile additionally requires accepted, implemented applicable milestones from #28/#39 and accepted interfaces from #25/#8; explicitly identify these in the implementation plan. Do not equate a locally ready bead with implementation approval, or require unrelated advanced slices to close first.

