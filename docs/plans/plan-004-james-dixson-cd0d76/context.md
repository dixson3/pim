---
type: Environment
okf_spec: OKF-PLAN
---
# Project Environment Context

_Snapshot taken at plan-authoring time. Cold readers: verify these values
against the current environment before acting. The snapshot header below
records the machine and date of capture._

## Project environment

`pim` is a Rust agent-memory system (nine-crate Cargo workspace; see `docs/architecture.md`).
plan-002 (landed 2026-10-22, ADR 0012) gave the CLI `--store/--namespace/--app`,
journal-resident AppSpec bindings, generic node/edge verbs and `[[commands]]` app verbs. This
plan reshapes `ready`/`gate` into spec-enabled built-ins. Beads local-only; upstream
`github.com/dixson3/pim`.

## Tool inventory

<!-- snapshot: host=d3-mbp-m5.local date=2026-10-24 -->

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
- Plan directory: `docs/plans/plan-004-james-dixson-cd0d76`

## Operator identity

- Git user: `james-dixson`
- Attribution: James Dixson (GitHub `dixson3`), Yoshiko Studios LLC, dixson3@gmail.com; sole operator and approver. New code: MIT.

## Runtime assumptions

- macOS arm64; stable Rust (`rustc 1.99.1`); `uv`; `bd` ≥ 1.1.0; `gh` authenticated as `dixson3`.
- No new dependencies expected; network only for crates.io.
- Side effects: this repo; `~/.cargo/bin/pim` and `~/.agents|.claude|.codex/skills/pim` are operator-side reinstall steps after landing.
- Tests never touch the development repo's `.git`; store tests use `tempfile`.

## Adjacent-concept glossary

_Optional._ Terms, acronyms, or project-specific jargon the plan uses.

## Additional context

_Optional._ Anything else a cold reader needs that does not fit above.
