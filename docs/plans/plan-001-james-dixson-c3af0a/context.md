---
type: Environment
okf_spec: OKF-PLAN
---
# Project Environment Context

_Snapshot taken at plan-authoring time. Cold readers: verify these values
against the current environment before acting. The snapshot header below
records the machine and date of capture._

## Project environment

`pim` is a greenfield Rust agent-memory system (library + CLI). At plan time the repo
contains only `README.md`, `AGENTS.md`, `CLAUDE.md`, `.beads/` and this plan bundle — no
`Cargo.toml` yet; Epic 1 creates the workspace. Upstream is `github.com/dixson3/pim`
(private). Beads is local-only (embedded Dolt). Third-party reference checkouts the plan
reads: `~/workspace/3rdparty/beads` (Go, bd 1.3.1), `~/workspace/3rdparty/grite` (Rust,
v0.5.3), `~/workspace/3rdparty/pi` (pi monorepo; `packages/durable` is pi-durable 1.3.0).
Prior-art notes live in the Obsidian vault `~/Documents/Obsidian/Primary/Incubator/`.

## Tool inventory

<!-- snapshot: host=d3-mbp-m5.local date=2026-10-20 -->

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
- Plan directory: `docs/plans/plan-001-james-dixson-c3af0a`

## Operator identity

- Git user: `james-dixson`
- Attribution: James Dixson (GitHub `dixson3`), Yoshiko Studios LLC, dixson3@gmail.com;
  sole operator and approver for this plan. Licence for new code: MIT.

## Runtime assumptions

- macOS arm64, zsh/bash; stable Rust (`rustc 1.99.1`, `cargo 1.99.1`) installed via rustup;
  Node `v24.20.0`; `uv 0.13.3` with managed Python 3.14.
- Network access to crates.io, npm and GitHub is required for builds and research tracks.
- `gh` is authenticated as `dixson3`; the only upstream side effect is one tracking issue.
- Side effects are confined to this repo, `~/.agents|.claude|.codex/skills/pim` (Issue 6.1
  install), and scratch dirs; nothing is written into the third-party checkouts.
- Research tracks (Epic 7) run via `/yf-research` and need `bd` ≥ 1.1.0.

## Adjacent-concept glossary

_Optional._ Terms, acronyms, or project-specific jargon the plan uses.

## Additional context

_Optional._ Anything else a cold reader needs that does not fit above.
