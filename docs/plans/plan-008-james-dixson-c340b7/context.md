---
type: Environment
okf_spec: OKF-PLAN
---
# Project Environment Context

_Snapshot taken at plan-authoring time. Cold readers: verify these values
against the current environment before acting. The snapshot header below
records the machine and date of capture._

## Project environment

Pim is a Rust library/CLI for typed graph and agent memory, with AppSpec-defined domain workflows, SQLite/Git journals, Node/Python bindings and ontology/provenance use cases. This design-only plan adds a standalone probe crate and evidence inside its bundle, without changing production code. The baseline is a2c2679; plan-006 provides earlier probe infrastructure and plan-007 the consumer requirements.

## Tool inventory

<!-- snapshot: host=d3-mbp-m5.local date=2026-10-26 -->

- `bd`: bd version 1.3.1 (Homebrew)
- `git`: git version 2.54.0 (Apple Git-157)
- `uv`: uv 0.13.3 (502f93ca6 2026-10-19 aarch64-apple-darwin)
- `python`: Python 3.14.8
- `gh`: gh version 2.102.0 (2026-09-30)
- `glab`: glab 1.123.0 (5686d7484)
- `claude`: 2.1.304 (Claude Code)

## Paths

- Repo root: `/Users/james/workspace/dixson3/pim`
- Working directory at plan creation: `/Users/james/workspace/dixson3/pim`
- Plan directory: `docs/plans/plan-008-james-dixson-c340b7`

## Operator identity

- Git user: `james-dixson`
- Attribution: James Dixson (dixson3), Yoshiko Studios LLC, dixson3@gmail.com; MIT.
- Authority: operator authorized planning on #23 only. Execution requires plan approval and a fresh session. Publication/push and lifecycle recommendation acceptance are separate decisions.

## Runtime assumptions

Authoring host is macOS arm64 with bash, Cargo/Rust, uv-managed Python and d2 0.9.0. The scout ran relevant Rust tests offline successfully. Execution uses a clean isolated worktree, external build output and newly created disposable SQLite/Git stores only. Dependency downloads may be needed on a cold host and must be recorded, not mistaken for an offline guarantee. No real pim/beads store, operator-home scan, credential requirement or host-side trigger effect is part of a probe. Existing bd tracking is embedded/local-only; do not migrate it as part of this plan. All Python commands use uv. Installed yf-plan tools are resolved from the active skill directory, not an assumed vendored repository path.

## Adjacent-concept glossary

AppSpec is an app's schema/workflow/command definition. V is app-only views, P independent participation, D derived participation, C optional progress classification. A candidate-model result measures that model, not shipped pim capability. As-of means an explicitly pinned historical cutoff and AppSpec interpretation; it does not promise wall-clock causality.

## Additional context

No active pim stores exist; regression fixtures still matter and real beads stores are not disposable. #7 is the broader umbrella; #29 app mapping/full conformance and #30 emulator are not delivered here. The proposal may reject universal progress classes. See scope-answers.md and references/operator-direction.md for preserved boundaries.
