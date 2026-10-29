---
type: Environment
okf_spec: OKF-PLAN
---
# Project Environment Context

_Snapshot taken at plan-authoring time. Cold readers: verify these values
against the current environment before acting. The snapshot header below
records the machine and date of capture._

## Project environment

PIM is a Rust library/workspace and CLI for graph-backed agent memory: issue tracking, guidance, provenance and app-defined behavior over SQLite and Git-backed storage. Node.js and Python native bindings expose the core. This plan produces a regression foundation, not a parallel lifecycle engine. GitHub dixson3/pim is upstream; beads is local-only task tracking. The repository's real .beads data is protected and never a test target.

## Tool inventory

<!-- snapshot: host=d3-mbp-m5.local date=2026-10-28 -->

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
- Plan directory: `docs/plans/plan-012-james-dixson-d1af33`

## Operator identity

- Git user: `james-dixson`
- Attribution: James Dixson (dixson3), MIT; operator/maintainer and sole plan/architectural acceptance authority in the master session.
- Planner: cpa/gpt-6-astra; can draft and review but cannot approve, execute or authorize landing.

## Runtime assumptions

Authoring host is macOS arm64 with bash, git, gh, Rust/Cargo and uv. Python commands use uv only. Network reads of public GitHub issues are permitted; upstream mutation and publication require separate authority through yf-beads-upstream. No global install, migrations or operator-store mutation is authorized. Disposable temp stores are mandatory for probes; do not pass ambient PIM store paths. Beads health preflight passed; embedded Dolt concurrency warning remains, so tracker operations are serialized primary-side. Planning code inspection uses .worktrees/plan-012-james-dixson-d1af33-development pinned to 098ee943080fa0f2a8e389e8b47dfdeaf9b13cad; plan bookkeeping remains primary-side. Investigation wisp: pim-wisp-bsm. No execution pour occurred.

## Adjacent-concept glossary

H0 is the regression foundation checkpoint, not all future capabilities. A semantic oracle states desired observable behavior independently of storage encoding. Bootstrap records evidence and coverage honestly; certification requires the relevant capability's cases actually passing. A measured defect is a reproduced mismatch with a named upstream owner, never a correctness pass. Accepted-unimplemented means accepted design without shipped core support. Frozen evidence means historical plan-007/008/009 artifacts that must not be edited.

## Additional context

The master contract is Incubator/authoring-tools/orchestration/serial-plan-walk.md. Plan-010 supplies ordering only; plan-011 is separate tooling; plan-003 encryption remains scoping. No backward compatibility or forward migrations are required during this phase. This does not waive current-format refusal, identity/provenance integrity or protection of real beads data. No active PIM stores have been declared.
