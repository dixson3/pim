---
type: Environment
okf_spec: OKF-PLAN
---
# Project Environment Context

_Snapshot taken at plan-authoring time. Cold readers: verify these values
against the current environment before acting. The snapshot header below
records the machine and date of capture._

## Project environment

`pim` is a Rust agent-memory system: a nine-crate Cargo workspace (`pim-core`, `pim-cli`,
`pim-sqlite`, `pim-git`, `pim-formula`, `pim-node`, `pim-py`, two probe crates) delivered by
plan-001 (landed on `main` 2026-10-22, ADRs 0001–0011, `docs/architecture.md`). The CLI is
`crates/pim-cli` (clap 4, JSON envelope in `envelope.rs`, integration tests under `tests/`).
AppSpecs live in `apps/{issue,guidance,provenance}.toml`. The harness skill is `skills/pim/`
(installed to `~/.agents|.claude|.codex/skills/pim`). Beads is local-only; upstream is
`github.com/dixson3/pim`.

## Tool inventory

<!-- snapshot: host=d3-mbp-m5.local date=2026-10-22 -->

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
- Plan directory: `docs/plans/plan-002-james-dixson-610e9b`

## Operator identity

- Git user: `james-dixson`
- Attribution: James Dixson (GitHub `dixson3`), Yoshiko Studios LLC, dixson3@gmail.com;
  sole operator and approver. New code: MIT.

## Runtime assumptions

- macOS arm64; stable Rust (`rustc 1.99.1`); `uv 0.13.3`; `bd 1.3.1`; `gh` authenticated as `dixson3`.
- Network needed only for crates.io (one possible new dep: `tabled`).
- Side effects: this repo, `~/.cargo/bin/pim` (reinstall), and `~/.agents|.claude|.codex/skills/pim`
  (skill re-copy). No test may touch the development repo's own `.git`; all store tests use
  `tempfile` repositories/paths.
- Outward-facing writes: none planned beyond the single plan tracking issue.

## Adjacent-concept glossary

_Optional._ Terms, acronyms, or project-specific jargon the plan uses.

## Additional context

_Optional._ Anything else a cold reader needs that does not fit above.
