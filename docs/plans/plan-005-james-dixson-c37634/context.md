---
type: Environment
okf_spec: OKF-PLAN
---
# Project Environment Context

_Snapshot taken at plan-authoring time. Cold readers: verify these values
against the current environment before acting. The snapshot header below
records the machine and date of capture._

## Project environment

`pim` is a Rust workspace (edition 2024, rustc 1.99.1 stable) implementing an agent-memory
store: `pim-core` (model, AppSpec, ops), `pim-sqlite` and `pim-git` (gix 0.89) storage backends,
`pim-formula`, the `pim` CLI (`crates/pim-cli`, clap, bin-only today), and two in-process bindings
— `crates/pim-node` (napi-rs 3, Node 24 on this host) and `crates/pim-py` (pyo3 0.30 abi3,
maturin 1.15, pydantic models generated from schemars). App specs ship as `apps/*.toml` and are
embedded under `crates/pim-cli/apps/`. The CLI `--json` envelope `{schema_version, ok, data|error}`
is the contract every surface is checked against (ADR 0010). Tests: `cargo test --workspace`;
the Python wheel is built with `uv run crates/pim-py/scripts/build_native.py`. Build with
`cargo build -p pim-cli`; the binary is `target/debug/pim`.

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
- Plan directory: `docs/plans/plan-005-james-dixson-c37634`

## Operator identity

- Git user: `james-dixson`
- Attribution: James Dixson (dixson3), repo owner and sole operator; authorizes merges to `main`,
  `git push`, and upstream (`gh issue`) writes. Commits attributed MIT, Yoshiko Studios LLC.

## Runtime assumptions

- macOS arm64 host, bash/zsh, stable Rust toolchain with rustfmt + clippy; Node ≥ 20 with npm;
  `uv` (managed Python 3.14) with `maturin` resolvable via `uvx`; `git` on PATH (pim-git sync
  shells out to it); `d2` optional (diagrams only).
- No network access is required to build or test; EXP-002 measured no system libraries beyond
  libiconv/libSystem. Upstream writes (`gh`) need an authenticated `gh` and are operator-gated.
- Beads is local-only (`dolt.local-only true`, embedded Dolt); plan execution runs in a git
  worktree (`.worktrees/<plan-id>`), landing strategy `main`, autonomy `autonomous`.
- Side effects limited to the repo tree, `target/`, and a scratch `CARGO_TARGET_DIR` under `/tmp`
  for size/time measurements.

## Adjacent-concept glossary

_Optional._ Terms, acronyms, or project-specific jargon the plan uses.

## Additional context

_Optional._ Anything else a cold reader needs that does not fit above.
