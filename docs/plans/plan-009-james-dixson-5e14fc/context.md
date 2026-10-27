---
type: Environment
okf_spec: OKF-PLAN
---
# Project Environment Context

_Snapshot taken at plan-authoring time. Cold readers: verify these values
against the current environment before acting. The snapshot header below
records the machine and date of capture._

## Project environment

pim is a Rust agent-memory library/CLI with typed graph records, AppSpecs, readiness, formulas, ontology/provenance and SQLite/git journals. This is a bundle-only design/probe investigation for issue #24, not a production feature change. Baseline commit30052b3 includes the accepted plan008 operator decisions; source crates remain unchanged from that baseline. Primary-side plan documents are separate from disposable development/probe worktrees.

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
- Plan directory: `docs/plans/plan-009-james-dixson-5e14fc`

## Operator identity

- Git user: `james-dixson`
- Attribution: James Dixson (dixson3), Yoshiko Studios LLC, dixson3@gmail.com; MIT, 2026.
- Authority: operator requested planning; no execution, deletion policy acceptance, implementation, publication or push granted by that request.

## Runtime assumptions

Authoring host is macOS arm64. Probes use Rust/cargo, bash, and uv-managed Python; d2 produces documentation diagrams. Dependencies may be fetched normally; fixtures must use disposable MemoryJournal/SQLite/git stores, no real pim or beads data. GitHub issue snapshots were read via authenticated gh. No resolver/network access is allowed during replay or reference interpretation. Planning uses local-only beads; Git bookkeeping is committed locally, while publication/push need separate authorization. Paths above are context, not portable prerequisites. The approved execution session must recheck source fingerprints and tool availability.

## Adjacent-concept glossary

Tombstone: logical existence marker, not erasure or workflow completion. Incident edges: both incoming and outgoing assertion instances. C: explicit cascade candidate. L: endpoint-derived liveness candidate, unrelated to the rejected derived-participation model from plan008. Frontier: a scoped set of ready/blocked survivors, not a single next task. AD8: accepted readiness separation and explicit named journaled edge-removal constraint.

## Additional context

No active pim stores exist; preserve intentional regression fixtures. Plan003 encryption remains scoping. #15/#16 are baseline defects, not silently repaired prerequisites. #25 walk ownership, #8 gates and #26 purge remain downstream. Original statements and captured consumer requirements are in bundle references; scope-answers.md and references/decision-authority.md define precedence over historical proposal wording.
