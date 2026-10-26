---
type: Environment
okf_spec: OKF-PLAN
---
# Project Environment Context

_Snapshot taken at plan-authoring time. Cold readers: verify these values
against the current environment before acting. The snapshot header below
records the machine and date of capture._

## Project environment

pim is a Rust library/CLI for general agent graph/memory, with app-defined workflows, provenance/ontology ambitions, and SQLite/Git backends. This plan captures consumer requirements for one application (beads compatibility), not a core redesign. Source repos are `dixson3/pim` and `dixson3/yoshiko-flow`; current baseline and source scoping will be pinned in execution evidence. The available yoshiko-flow checkout at planning was clean at `8c97581e85fd48ebdfac45866b03fd213b9a783a`.

## Tool inventory

<!-- snapshot: host=d3-mbp-m5.local date=2026-10-25 -->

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
- Plan directory: `docs/plans/plan-007-james-dixson-fe4b4c`

## Operator identity

- Git user: `james-dixson`
- Attribution: James Dixson (dixson3), Yoshiko Studios LLC. Operator approves scope and later execution; planning is not authorization to change production behavior or replace bd.

## Runtime assumptions

Use uv-managed Python and a pinned available bd binary. The source gate resolves `YF_SOURCE_ROOT` when supplied, otherwise the sibling yoshiko-flow checkout relative to the primary pim checkout (not an execution worktree). Read source/install manifests without modifying them. Probe execution is offline in disposable directories with isolated home/config/database and explicitly neutralized beads routing; never print environment values or use live databases. Do not execute arbitrary consumer shell/command gates or launch upstream helpers; use inert fixtures only. Active pim stores do not exist per operator; real beads stores are not disposable. Network is limited to read-only source/issue retrieval and separately authorized upstream reconciliation. Source relocation and tool-version differences are recorded, not silently treated as equivalent.

## Adjacent-concept glossary

Consumer contract: behavior a yoshiko-flow caller requires, distinct from incidental bd output. Baseline capture: pinned real-bd observations, not a pim implementation. Conformance suite: later cross-implementation tests, outside this stage. Participation: default inclusion, distinct from workflow completion or deletion. Non-beads counterexample: a use case exposing overfitting, not an approved ontology architecture.

## Additional context

Read [scope-answers.md](scope-answers.md) and [references/operator-direction.md](references/operator-direction.md) before implementation. #29 remains open after partial delivery; #23 may begin on this evidence without waiting for app definitions or emulator completion. Plan-003 encryption remains scoping.

## Intake handoff

Operator approved intake. Fingerprint is recorded in plan.md. Coarse execution tracker: https://github.com/dixson3/pim/issues/31, mapped to intake tracking bead `pim-acj`. No execution molecule exists yet. At execute start, pour once and stamp the same tracker URL on the execution epic. At final reconciliation close the intake tracking bead only after actual completion; otherwise the tracker retains an open mapping. #29 remains open after partial delivery. Plan commits are local on main; repository push remains separately authorized.
