---
type: Environment
okf_spec: OKF-PLAN
---
# Project Environment Context

_Snapshot taken at plan-authoring time. Cold readers: verify these values
against the current environment before acting. The snapshot header below
records the machine and date of capture._

## Project environment

This is portable authoring infrastructure incubated in the PIM repository, not PIM product architecture. Future skills belong under .agents/skills/; plans, tests and prototypes remain under Incubator/authoring-tools/. The initial consumer is a sourced tabbed PIM overview; later hoist to yoshiko-flow is intended but not yet authorized.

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
- Plan directory: `Incubator/authoring-tools/plans/plan-011-james-dixson-689f19`

## Operator identity

- Git user: `james-dixson`
- Attribution: James Dixson (dixson3), MIT; Yoshiko Studios LLC; dixson3@gmail.com. Retain third-party attribution.
- Authority: operator approved local incubation, issue publication and initial overview. Reusable skill execution plans, global installs, hoist and Git push require their separate authorization.

## Runtime assumptions

The baseline prototype uses Node.js, installed Archify 3.2.0, uv-managed Python and an existing Chrome executable. Readers need only the copied offline overview folder. Rebuilding requires repository history and explicit installed tool paths; no browser/system package is installed automatically. Project-local discovery/override behavior must be tested, not inferred from a skill name. No code opens PIM/beads stores for the overview. This is a scoping record without an approved execution fingerprint.

## Adjacent-concept glossary

Catalog fingerprint: source-bound identity of reviewed items. Save: persist a draft, not accept an ADR. Reconciliation: explicit authorized adoption recorded separately. Archify artifact checks: renderer/provenance/browser evidence, not proof of semantic correctness.

## Additional context

Portable requirements and complete upstream #43–#45 bodies are under references/. The external prototype is prior art, not the plan's acceptance evidence for completed reusable skills. Product explanations must contain no skill-development design.
