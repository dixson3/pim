# Execution log

## 2026-11-15 — Planning persisted; execution not started

- Operator selected a Lispy EDN graph language for PIM plans, process flows, app definitions and resumable instances; requested a Markdown plan before compaction and execution through fresh acpx sessions.
- Operator clarified that `.edn` is acceptable. The plan uses `.edn` by default, an optional `.pim` alias, and a content-declared format/version/role plus app/schema resolution. No universal EDN schema convention is assumed.
- Baseline inspected: `main` at `46dddcc`; no pre-existing working-tree changes were reported. Existing `MemoryJournal`, `Store::apply`, AppSpec modules, journal identity contracts, Momotron examples and the draft AppSpec-v2 proposal informed the plan.
- Created local epic `pim-pan` and phase beads `pim-pan.1` through `pim-pan.9` with dependency links. All remain open. Existing `pim-gmi` / GitHub #50 is related architecture work, not a duplicate implementation epic or accepted contract.
- The yf-plan skill/manager was not found under the repository or installed agent roots. Wrote a standalone plan without fabricating formal approval/intake/landing receipts.
- Used the installed acpx skill to prepare a fresh-session `exec --file` handoff. Local acpx version: `0.22.0`. No execution agent was launched through acpx; no production source or Momotron files were changed.
- Overview disposition: no change to `docs/overview/` in this planning turn. No ADR decision/amendment or implementation milestone occurred; the plan explicitly schedules overview disposition at those milestones and distinguishes proposed from implemented capabilities.
- Validation: local Markdown links, code fences and whitespace checks passed for all three files; `bd dep cycles` found no cycles. Independent focused plan/handoff review reported no material issues. Production tests were not run because this turn changes planning documents only.
- Next action after compaction: read `plan.md`, query `bd show pim-pan.1 --json`, and launch `session-prompt.md` through the operator-selected acpx adapter for P0 only.

## 2026-11-15 — Operator-directed Opus controller hierarchy

- The operator stopped the initial direct Codex/acpx launch. P0 remains `in_progress`; no P0 artifacts or commits were present afterward. Do not resume that cancelled session.
- New execution requirement: interactive coordinator launches an Opus 5.5 plan-controller through acpx; the controller launches Opus 5.5 workers through acpx, actively supervising them synchronously; the interactive coordinator checks the controller asynchronously.
- Created fresh Claude controller `pim-edn-plan-controller`, acpx record `3137c65e-d0f7-4ca4-889f-71557d647e80`. The adapter rejected literal `opus-5-5`; session metadata verifies native model ID `opus` has display name `Opus 5.5`. All prompts explicitly select that ID; no model fallback is authorized.
- Persisted `controller-prompt.md` and updated the plan's execution protocol. Current phase authorization remains P0 only. Runtime logs/status live under `/tmp/pim-edn-controller-3137c65e/`; planned asynchronous checks are approximately every two minutes while active.
- Controller owns subsequent plan/bead updates and verified P0 completion. Worker scope is contract/parser/fixture artifacts; it returns evidence to the controller. No P1 launch or push is authorized by this orchestration change.

## 2026-11-15 — P0 execution started under Opus controller

- Controller `pim-edn-plan-controller` (acpx record `3137c65e-d0f7-4ca4-889f-71557d647e80`, Claude adapter, model `opus` = Opus 5.5) began P0 at 10:15 PST. Checkout: `main` at `0344f23`, clean; no P0 artifacts existed from the cancelled direct session.
- Epic `pim-pan` set `in_progress`; `pim-pan.1` remains `in_progress` until the controller verifies acceptance.
- Worker: fresh acpx Claude session `pim-edn-P0-opus-worker-1`, `--model opus`, prompt [handoffs/P0-worker.md](handoffs/P0-worker.md). Scope: `contracts.md`, parser-selection evidence/probes, fixture/acceptance matrix and illustrative fixtures under this plan directory. Worker does not touch beads, plan.md, log.md or `evidence/P0.md`, and does not commit.
- Supervision: controller waits synchronously on each worker turn, reviews actual files, sends corrections to the same session, and writes evidence/bookkeeping. Runtime status: `/tmp/pim-edn-controller-3137c65e/progress.json` (disposable). Default acpx permission policy unchanged.
