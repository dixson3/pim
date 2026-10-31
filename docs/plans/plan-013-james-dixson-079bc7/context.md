---
type: Environment
okf_spec: OKF-PLAN
---
# Project Environment Context

_Snapshot taken at plan-authoring time. Cold readers: verify these values
against the current environment before acting. The snapshot header below
records the machine and date of capture._

## Project environment

PIM is a Rust workspace providing shared agent-memory nodes, edges, append-only iotas and app-owned rules, with SQLite/Git backends, CLI and native bindings. This plan repairs bounded production admission/identity defects, using the already-delivered H0 real-backend corpus. It does not implement accepted future lifecycle or workflow designs.

## Tool inventory

<!-- snapshot: host=d3-mbp-m5.local date=2026-10-30 -->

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
- Plan directory: `docs/plans/plan-013-james-dixson-079bc7`

## Operator identity

- Git user: `james-dixson`
- Attribution: James Dixson (dixson3), MIT. Standing authorization is captured in `references/standing-authorization.json`; master must verify this bounded plan's exact scope before intake. It is not a personal review of future content.

## Runtime assumptions

Planning host is macOS ARM64 with bash, Rust/Cargo, SQLite via Rust bindings, git, uv and authenticated gh. Use owned disposable stores/HOME and separate Cargo targets for experiments. Never use real beads or operator stores as test data. Python runs through uv. Baseline is published main `0c3b247b3e226b390711001abeecd7bacf95406d`; later primary commits are plan bookkeeping. Primary owns beads and plan files; source inspection uses `.worktrees/plan-013-james-dixson-079bc7-development`. No shared tooling modifications, global installs, permission broadening, migration or data deletion. Preflights returned ok with accepted embedded-Dolt warning; do not migrate its engine. Network is needed only for scoped upstream reads/writes and dependency availability, not for fixture semantics.

## Adjacent-concept glossary

H0 = delivered reloadable regression foundation; measured-defect = observed incorrect production behavior, not a correctness pass; accepted-unimplemented = accepted direction not provided by current code. Current-format refusal is separate from migration/interoperability. Birth identity hashes a creation record; patch identity refers to an existing object's target, not necessarily that patch's hash.

## Additional context

The plan is planning-only until exact master handoff. No execution epic/native-origin stamp exists yet. Future first execution retains complete native pour output and origin stamp under installed yf-plan, not backfilled H0 receipts. Relevant PIM tests and direct integrated-state validation remain mandatory even when formal YF landing bookkeeping is unavailable. Standing post-delivery cleanup authority is retained in `references/cleanup-policy.json`: only positively owned idle tabs, clean worktrees and branches already preserved in published integration may be automatically removed. Stop on dirty/active/unmerged/ambiguous resources; preserve primary databases, artifacts, backups and unrelated work. Master's completed H0 cleanup receipt was archived administratively under plan-012 evidence, without reopening its implementation or formal receipts.
