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
- Planning: `/yf-plan`. Plans live under `docs/plans/`.
- Python helpers: `uv run` only.
- Attribution: James Dixson (dixson3), MIT.
