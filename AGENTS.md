# pim — agent memory system

Rust library + CLI for agent memory: beads-style issue/epic tracking, rules/guidance,
provenance facts with confidence, ontology structures; formula/DAG templates; pluggable
SQLite / git storage; SPARQL query.

## Upstream Tracking

- **Source:** github
- **Repo:** dixson3/pim
- **Tool:** `gh issue`
- **Notes:** one coarse tracking issue per plan; beads are the local worklist (`dolt.local-only`).

## Landing (yf-plan `land --apply`)

Once the operator has approved landing a plan, the agent is **authorized** to run
`plan_manager.py land --apply <decision.json>` in a **new herdr tab that is a plain pty — no agent
started in it** (`herdr tab create --no-focus` + `herdr pane run <pane> <apply command>`), without
asking again. This is the standing grant tracked in dixson3/yoshiko-flow#452. Preconditions stay:
`--validate-decision` must be `pass` first; never run the apply from an agent subordinate; use the
absolute skill path (`~/.agents/skills/yf-plan/scripts/plan_manager.py`, not the vendored one).

## Conventions

- Task tracking: `bd` (beads). Never markdown TODOs.
- Planning: `/yf-plan`. PIM plans: `docs/plans/`; authoring-tool plans: `Incubator/authoring-tools/plans/`.
- Python helpers: `uv run` only.
- Attribution: James Dixson (dixson3), MIT.

## Architecture development and explanation

- Hydrate accepted architecture in scoped, approved real-core slices; do not wait for all ADRs. During this phase, backward compatibility and forward migrations are not requirements. Preserve reloadable multi-app regression oracles, identity/provenance and current-format safety; never discard real beads data.
- After an ADR decision/amendment or implementation milestone, check `docs/overview/` and update the layman HTML/source or record a no-change rationale. Distinguish implemented, accepted-unimplemented and proposed behavior; the overview is not ADR authority.
- New explanatory diagrams use Archify, not d2; retain historical evidence unchanged.
- Keep reusable skill development and its artifacts in `Incubator/authoring-tools/`, with project skills under `.agents/skills/`; exclude tooling design from PIM ADRs and product documentation. Target later hoist to `dixson3/yoshiko-flow`.
- Current scope and hydration sequence: `docs/plans/plan-010-james-dixson-be6339/roadmap.md`. Tooling sequence: `Incubator/authoring-tools/upstream-roadmap.md`.
