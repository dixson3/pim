---
type: Environment
okf_spec: OKF-PLAN
---
# Project Environment Context

_Snapshot taken at plan-authoring time. Cold readers: verify these values
against the current environment before acting. The snapshot header below
records the machine and date of capture._

## Project environment

PIM is a Rust workspace for shared agent memory, app-defined record semantics, issue/guidance/provenance examples, formula templates, SQLite/Git storage, CLI and native bindings. This intake adds BPMN as a desired consumer and separates standards research, ADR factoring and real-code hydration. The implementation baseline for the initial overview is commit 7fc06d3; current operator policy is captured separately.

## Tool inventory

<!-- snapshot: host=d3-mbp-m5.local date=2026-10-27 -->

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
- Plan directory: `docs/plans/plan-010-james-dixson-be6339`

## Operator identity

- Git user: `james-dixson`
- Attribution: James Dixson (dixson3), MIT; Yoshiko Studios LLC; dixson3@gmail.com.
- Authority: operator approved publishing scoped issues and establishing an initial overview, not accepting a BPMN model or executing every new issue. Git push remains separately authorized.

## Runtime assumptions

The authoring host is macOS with GitHub CLI authentication managed by gh, uv-managed Python and local-only beads. Do not export credentials or mutate real stores in tests. A warning reports embedded Dolt rather than the preferred server profile; no storage-engine migration was attempted. This is a scoping record with no approved execution fingerprint. New code requires its applicable accepted contract and scoped execution plan. No backward compatibility or forward migrations are required during this architecture phase; current-format safety and reloadable semantic regression evidence remain required.

## Adjacent-concept glossary

Hydration checkpoint: an accepted architectural slice implemented/tested in real PIM, not only a candidate model. Process definition/run/occurrence: proposed distinctions under investigation, not a selected token encoding. Semantic oracle: expected ADR behavior preserved even when fixture encodings change.

## Additional context

See roadmap.md, references/operator-direction.md, upstream body snapshots and publication receipts. #36 and #37 are independent first scopes; existing #25/#8/#9 remain decision owners. Safe restore, production deletion preview and purge have capability-specific gates rather than blocking all hydration.
