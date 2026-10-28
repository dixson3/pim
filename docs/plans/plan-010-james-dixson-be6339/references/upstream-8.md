---
type: Reference
okf_spec: OKF-PLAN
description: 'Upstream #8: Investigate gate types, execution authority, and partial-success
  semantics'
---
# Upstream #8: Investigate gate types, execution authority, and partial-success semantics

URL: https://github.com/dixson3/pim/issues/8

State at capture: OPEN

Complete body captured after authorized publication (2026-10-28 UTC):

## Current operator direction — BPMN and architecture hydration (2026-10-28 UTC)

Extend the existing gate/host-authority investigation with BPMN consumer requirements from #37/#38: event subscriptions/correlation, timers, event races, branching/join conditions, repeated occurrences, scoped cancellation and compensation. A dependency becoming satisfied is not automatically a side-effect execution grant. Compare durable transition intents and idempotent host handoff with the current local post-commit callback behavior; replay must not re-execute effects.

Coordinate #25 run/occurrence ownership and mixed-app predicates with #38 expressiveness. Do not equate compensation with graph restore (#34), BPMN completion with successful task completion, or message/control/evidence edges. Normative semantics and supported profile remain to be researched, not selected by this addition. Supply the minimum accepted event/gate interfaces needed for #40; unrelated advanced gate families need not block an explicitly bounded profile.

**Current development policy:** incremental real-core hydration is permitted as architectural points are settled, under scoped acceptance/execution gates. Backward compatibility and forward migrations are not requirements during this phase. Reloadable multi-app regression datasets must preserve established ADR behavior, identity/provenance and current-format safety; no permission to erase existing or real beads data is implied.

---

## Historical scope (retained; current direction above supersedes conflicting phase-policy/prerequisite wording)

## Current coordination update — post-plan-006 operator review

The authoritative updated decisions and recommended plan order are in #7. This supersedes the historical preference-only edge wording below: the stable edge-instance recommendation (including immutable endpoints/type) is now accepted as a direction; execution still requires a separate plan. Pre-v1 is migration-forward (#27), not old-client interoperability.

Finalize gate semantics after #23 participation/workflow and #24 deletion topology, with #25 per-dependency versus whole-run authority. Initial gate research may proceed earlier. The operator raised possible synthesis of a synchronization node after a keystone deletion; investigate explicit app/host authority and intended ordering, not automatic topology repair. No deletion-induced gate synthesis is approved. Run cancellation, disconnected components, all/any/n-of-m and partial success must feed #26 cleanup: an empty ready set is not sufficient evidence of run completion. Relevant gate decisions precede final ephemeral-purge design. No shell/network effects during replay.

---

## Historical intake (preserved)

## Purpose
Seed a future yf-plan investigation and a gate-semantics ADR. The operator accepted the 2026-10-25 ADR audit recommendation, but requested more research into gate types before semantics are finalized. This issue does not approve a gate redesign or bless every current implementation choice.

## Current evidence
Repository baseline: dixson3/pim commit a3aff5d. ADR0009 records local-write triggers and loop growth; ADR0012 records enabled/renamable gate builtins. Neither fully explains gate execution, time, authority, or partial-success behavior.

- `crates/pim-core/src/gate.rs`: `GateKind` includes human, command, timer and external; composition is all/any/n-of-m. Results are per-condition node props (`record_mutation`, around line 710).
- `gate_state` (around lines 528–575) evaluates composition, command results and timers; lifecycle closed or application resolved overrides state.
- `ShellRunner::run` (around lines 639–667) executes `sh -c` / `cmd /C` and captures output. Command outcomes are judged by exit code.
- `record_and_maybe_close` (around lines 725–785) persists results first, then separately attempts Close, then a status=resolved fallback on AppSpec rejection. The compound operation is not a single Store::apply transaction. Recording can succeed even when closing does not.
- `crates/pim-app/src/builtins/gate_resolve.rs:125–161` can run pending command conditions without `--run` when no reportable condition is eligible.
- Plan001 Issue 5.1/SC6 requires a failed command gate not to auto-close. Clarify this against composite gates: an any/n-of-m gate can satisfy its overall composition even with another failed condition.
- ADR0009 trigger failures occur after a committed write and do not undo it; these are not the same as gate-condition failures.
- Origin commits: 9a3e8d9 (gate semantics), f1396bb (readiness), d4f41eb and 4ead5f3 (builtin surface).

## Research and decision questions
1. Build a taxonomy of approval/attestation, executable check, deadline/delay, external event and dependency/fan-in gates. Which share one condition/result algebra, and which need separate semantics? A scheduler or polling service is not automatically part of pim.
2. Specify pending/pass/fail/expired/cancelled and retry/revocation/staleness behavior, distinguishing recorded observations from current satisfaction. Are human approvals durable attestations? Can a command pass expire when inputs change?
3. Define all/any/n-of-m behavior with failures, unavailable conditions, changed definitions and duplicate results. Decide whether a failed condition prohibits closing or merely fails its contribution to a composition.
4. Decide invocation authority: whether `resolve` may execute a shell command implicitly, what explicit consent/policy is required, and how untrusted synced gate definitions, actor identity, cwd, environment, timeouts, output bounds and secrets are handled. AppSpec enablement is not itself a sandbox.
5. Define the boundary between deterministic journal replay, time-dependent queries and host side effects. No command or network work during fold/rebuild/sync. Consider injectable clocks and runners.
6. Decide atomicity: keep result-first/close-second partial success with an explicit report, or use an atomic final transition where possible. External execution itself cannot be rolled back. Cover idempotency and retry after crashes.
7. Reconcile lifecycle/visibility redesign with gate satisfaction, readiness and trigger events. Keep these concerns separate until the lifecycle issue is decided.
8. Compare documented semantics with executable probes and adversarial cases, not only library feature lists. Future web research should use yf-research if its output is persisted.

## Expected future deliverables
A scoped yf-plan with evidence matrix, alternatives and a dedicated gate ADR; explicit host/core boundaries; a migration/compatibility assessment; and tests for all/any/n-of-m, failed and stale checks, timers with fake clocks, unauthorized actors, implicit execution policy, concurrent resolutions, and partial success/retry. Preserve ADR0009's no-side-effects-on-replay rule unless explicitly superseded.

## Scope boundaries
No implementation is authorized by this issue. Encryption remains plan003 scoping until the underlying data model and core primitives are solid. This is a research/design seed, not a claim that the audited behavior has been freshly runtime-verified.

## Planning-session handoff (2026-10-25)

Shared operator direction, edge-identity alternatives, and local worktree/validation state are captured in https://github.com/dixson3/pim/issues/7 under “Operator follow-up and cold-session handoff”. Read that section before drafting this plan. The operator leans toward stable edge-instance identity (B), but explicitly defers selection until the lifecycle investigation is complete; no edge-update API is approved. This does not prevent independent investigation of this axis.

The audit corrections, short-ID implementation, and deferred edge-identity decision are now **committed and pushed to `main`**: https://github.com/dixson3/pim/commit/60e5caa7bec392181b6ba0d8d23f214d8528a48d. This supersedes the earlier uncommitted-worktree warning. New sessions should fetch/pull this commit (or a descendant) before planning. Coordinate overlapping files across sessions. Encryption remains in plan-003 scoping pending sufficiently solid data models/core primitives.

Coordinate gate readiness and satisfaction with lifecycle participation versus workflow status; do not presume that archived/inactive means completed or that a failed condition means the gate is complete. Binding-portability context: https://github.com/dixson3/pim/issues/9. ADR/SPEC-grounding standard: https://github.com/dixson3/yoshiko-flow/issues/453.

