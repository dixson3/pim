# Log

## 2026-10-25
- complete: Authorized plain-PTY landing merged/pushed at 5eabe54; manual close fallback expressly approved for inapplicable gate-consistency; other close checks passed, including corrected pour fidelity. ADRs remain proposed; #7 OPEN; tracker #13 and bugs #14-22 published.
- executing: execution DAG drained: all 10 issues closed; 5.1 independent review APPROVE-WITH-CONCERNS (high C1 resolved via spec-config sweep); 5.2 final handoff review APPROVE-WITH-CONCERNS, SC6 may discharge, FH-1..8 errata; reconcile gate pim-mol-p9j.6 resolved; reconcile step pim-mol-p9j.7 left open (upstream #7 mention needs authorization). land --dry-run verdict pass, merge preview clean; #7 draft at assets/upstream-drafts/7.md (local only). STOP: land --apply (push + upstream reconcile) and coarse tracker creation await operator authorization
- executing: epic 4 complete: proposed compatibility/migration contract (eeaf936): migration writes nothing, Close never mapped to archive, legacy ids valid, version gate + fail-closed proposals; operator decision points carried into the package: replicas-upgrade-first policy (F4/sync), separating journal version from CLI envelope schema_version (CD-2), core-write-path gate for native low-level APIs
- executing: epic 3 complete: edge models 88 cases/31503 permutations (ff2f323); proposed edge-identity ADR (29af3a0) recommends stable birth-id assertion instances, immutable endpoints/type as proposal (ED-2), per-key payload, F1 index repair precondition; relation-key identity rejected (merges independent assertions, 0/8 legacy ids match)
- executing: epic 2 complete: lifecycle models 272 cases/2974 permutations (c1abcec, 497cafa); proposed ADR recommends A2 orthogonal participation register with participation-blind readiness guard, A3 static-precedence kept as OD-1; A1 rejected on counterexamples; 4.1 compatibility baseline 20/20 (72e552a) with follow-ups F4-F9 (pim-7mk, pim-2ir, pim-xcs, pim-iuj, pim-71s, pim-18x)
- executing: epic 1 complete: grounding + 78-scenario frozen matrix (5bb41a0); baseline probes 50/50 (a3242d5); follow-ups F1 stale incoming index (pim-jl8), F2 parent-child cycle report (pim-fqy), F3 blocks cycle report (pim-pw6) recorded not fixed
- executing: execute-start deviations: resolve-start-gate INCONCLUSIVE on bd 1.3.1 (wrapper pim-mol-8xn poured as type gate, bd children omits gates) so gate pim-mol-3h1 resolved and wrapper closed by hand with the generated REQ-PLAN-077 reason; duplicate 1.1 bead pim-mol-p9j.1.1 from a failed pour script closed as duplicate; pour_fidelity issues/edges/epics clean, gate count 2 vs 3 is the two-bead start gate; worktree .worktrees/plan-006-james-dixson-f3ddb6 branch plan-006-james-dixson-f3ddb6-execute base main (e0d3abc)
- executing: start gate resolved; epic pim-mol-p9j poured at execute-start (10 issues, reconcile gate pim-mol-p9j.6/step pim-mol-p9j.7); investigation wisp pim-wisp-twm and source bead pim-k5l left untouched per operator; no coarse upstream tracker yet (pending intake item, no gh writes)
- intake: epic pim-mol-p9j poured
- delegation: Operator requested a new tab in current Herdr workspace. Approved/fingerprinted at daf2273; fresh fingerprint verified. Agent plan-006 (pi), workspace w1Q, tab w1Q:tP, pane w1Q:pR; parent w1Q:pM. Execution owns pour. No remote push or new coarse upstream tracker created; upstream writes remain authorization-gated. Initial multiline start argument was rejected before launch; single-line contract start succeeded in the same tab.
- approved: Operator approved and requested execution in a new Herdr tab in the current workspace
- ready-for-approval: Second review cycle: pass-2 APPROVE, three non-blocking concerns resolved (target-dir override, diff scope, 4.1 split into 4.1/4.2); 10 issues; audit and ready-check green
- review-pass: pass-2 APPROVE (reading); measured cold-build cost C1 plus low C2 diff scope and C3 scheduling recorded before resolution.
- ready-for-approval: Independent red-team APPROVE; non-blocking clarifications resolved; audit and ready-check pass. Gate consistency inconclusive because only Start/Reconcile gates exist.
- review-pass: pass-1 APPROVE (reading); non-blocking C1 build isolation and C2 final-package review recorded before resolution.
- review: Conformance PASS: required sections, 9 issues, acyclic dependencies, SC ownership and upstream partial wiring; doc lint/strict extraction/audit pass
- drafting: Synthesized two measured investigations into design-only work breakdown
- investigating: Operator chose design and probes only; hidden unfinished work still blocks as hypothesis; two planning investigations

- scoping: initial scope captured

