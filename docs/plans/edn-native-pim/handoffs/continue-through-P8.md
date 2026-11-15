# Controller continuation authority — P1 through P8

The operator's latest instruction is: **“if there are no decisions i need to make, i want [you] to automatically continue to P2 and any subsequent phases until all planned work is complete.”**

This is standing authority to execute the remaining phases of `docs/plans/edn-native-pim/plan.md` in dependency order, without asking for phase-by-phase permission. It supersedes the P1-only / do-not-launch-P2 boundaries in prior controller prompts and handoffs. Preserve the current P1 work and worker sessions; do not restart or duplicate them.

After each phase satisfies its acceptance criteria, complete review and evidence, close the corresponding bead, prepare a self-contained next-phase handoff, and launch a fresh Opus 5.5 worker through acpx. Continue P1 → P2 → P3 → P4 → P5 → P6 → P7 → P8, adjusting dependency order only when the plan permits and evidence warrants it. The controller remains active and supervises workers synchronously; the interactive coordinator checks asynchronously. Explicitly verify `opus` still resolves to Opus 5.5. No Astra/model fallback.

## Decision boundary

The operator wants pauses only for decisions that truly require them. Read contracts.md §B and resolve ordinary implementation details using accepted architecture, explicit defaults, tested evidence and the user's stated intent. A B-item being listed as open is not automatically a permission gate. Do not ask for approval merely to proceed to the next phase, run tests, create scoped fixtures, update documentation or fix defects within the authorized design.

Do stop dependent work and report a concrete choice when proceeding would change accepted architecture without existing authority, select materially different product/process semantics not settled by the plan, migrate/discard real data, or require an external action not authorized in this conversation. Do useful independent work first where possible. For each genuine decision, explain the exact affected contract/ADR, evidence, recommended option, alternatives and consequences; group related decisions rather than asking one at a time. Do not silently promote AppSpec-v2 or process proposals to accepted decisions.

Implementation in the Momotron repository is included when P7 becomes ready: read its current instructions, inspect/preserve its working state, and use the scoped plan's ownership rules. No real-store migration/deletion, publication or upstream push is authorized. Plan-bookkeeping commits remain required. The previous production-source commit/merge boundary remains: leave production changes reviewable and uncommitted unless the operator explicitly changes that authority. Preserve source modifications across phases and distinguish the initial committed baseline from the evolving tested working tree; never reset earlier phase work.

## Progress and completion

Use `/tmp/pim-edn-controller-3137c65e/P1/progress.json` as the continuation's status pointer even after P1. Update its `phase`, `bead`, `state`, active worker, most recent verified outcome, artifact/evidence paths, and blocker on every meaningful transition. Phase-specific logs can live in sibling directories; include their paths in the pointer. This lets the interactive coordinator follow phase transitions without assuming P1 completion means the plan is complete.

Do not return solely because P1 finishes. Continue until P8 and the epic meet their acceptance criteria, or a concrete operator decision/blocker prevents further authorized work. At completion, summarize all delivered phases, evidence, actual checks, source working-tree state, bookkeeping commits and residual limits; close the epic only if the whole planned scope is delivered.

If this instruction arrives queued after the current controller prompt finishes, resume from its latest verified state and continue with the next ready phase. Do not redo completed work. If you read this file while the existing prompt is still active, apply it immediately, record that the continuation instruction has been consumed in progress.json, and keep the queued follow-up harmless/idempotent if it later arrives.
