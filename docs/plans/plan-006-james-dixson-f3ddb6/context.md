---
type: Environment
okf_spec: OKF-PLAN
---
# Project Environment Context

_Snapshot taken at plan-authoring time. Cold readers: verify these values
against the current environment before acting. The snapshot header below
records the machine and date of capture._

## Project environment

pim is a Rust agent-memory library and CLI with SQLite/git-backed journals, AppSpec-defined applications, typed edges, formulas, gates and Node/Python bindings. Baseline: `60e5caa7bec392181b6ba0d8d23f214d8528a48d`. Planning is decision-first and does not authorize changes to shipped behavior.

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
- Plan directory: `docs/plans/plan-006-james-dixson-f3ddb6`

## Operator identity

- Git user: `james-dixson`
- Attribution: James Dixson (dixson3), Yoshiko Studios LLC, MIT; operator approves architecture and implementation independently.
- Operator explicitly chose design and probes only, with excluded unfinished work still blocking as the starting hypothesis.

## Runtime assumptions

Run commands from the repository root with its pinned Rust toolchain. Python helpers use uv-managed Python only. Cargo may require network access for uncached dependencies; record unavailable tools rather than claiming a pass. Use isolated temporary stores and fixtures, never operator memory stores. Beads is local-only embedded Dolt: planning preflight passed with a non-blocking server-profile warning; do not migrate its engine. GitHub reads are authorized; upstream writes and code landing require separate authorization. Commit plan bookkeeping locally as it changes. No cryptography, dereferencing external references or production data migration is authorized.

## Adjacent-concept glossary

Participation means inclusion in normal views, not necessarily completion or existence. Domain state means app-defined issue/guidance/claim workflow. Tombstone means the existing irreversible node deletion marker, not physical erasure. Edge identity names an assertion instance, and is distinct from endpoint/type relation-key deduplication. These distinctions are analytical, not approval of additional stored fields.

## Additional context

Issue #7 is captured in `references/upstream-7.md`. Issues #8 (gate semantics) and #9 (binding portability) are adjacent only; encryption plan-003 remains scoping. The current planning investigation uses wisp `pim-wisp-twm`; the existing design bead is `pim-k5l`. No execution molecule is poured before approval and a new execute session.
