---
type: Evidence
okf_spec: OKF-PLAN
description: What yoshiko-flow requires of bd, joined to verified source contracts and a measured bd 1.3.1 baseline; tentative boundaries only.
---
# Consumer requirements (Issue 3.1)

Machine-readable form: [requirements.json](requirements.json) (36 rows). Inputs:
[source-scope.md](source-scope.md) (pinned yoshiko-flow `8c97581e`, bd 1.3.1),
[call-sites.json](call-sites.json) (2,446 candidates, every one dispositioned),
[consumer-contracts.json](consumer-contracts.json) (128 contracts, all mechanically verified
against the pinned source), [scenarios.json](scenarios.json) and
`evidence/baseline/results.json` (34 scenarios measured twice in confined
disposable stores; `evidence/isolation.md`; both paths relative to this plan bundle's root). Counterexamples:
[non-beads-scenarios.md](non-beads-scenarios.md). Handoff: [handoff.md](handoff.md).

## How to read

- **strength** is the consumer's need. *required*: a yoshiko-flow path breaks without it.
  *optional*: used, with a fallback or only for reporting. *convention*: a habit yoshiko-flow
  keeps that bd no longer enforces. *excluded*: out of this stage's scope (bd/Dolt maintenance,
  upstream sync, mocks). *unresolved*: the source does not settle it.
- **evidence_status** is what was **measured** on bd 1.3.1. *measured-consistent*: bd behaves as
  the consumer expects. *measured-divergent*: it does not. *measured-mixed*: some of each.
  *source-only*: consumer evidence only, no probe. *unknown*: the probe was not run.
- **boundary** is a **hypothesis** about where the capability would live in pim
  (*adapter-syntax*: CLI/JSON impedance matching; *app-policy*: an AppSpec decision;
  *library-capability*: something general a non-beads app also needs; *unresolved*). Nothing
  here selects a pim API, app or lifecycle model.
- Measured statements cite scenario ids whose raw argv/exit/stdout/stderr and before/after state
  are retained under `evidence/baseline/raw/`. Model statements (non-beads) are labelled as such.

**Totals.** strength: 24 required, 6 optional, 1 convention, 3 excluded, 2 unresolved.
evidence: 21 measured-consistent, 3 measured-divergent, 7 measured-mixed, 4 source-only,
1 unknown. boundary: 12 library-capability, 10 app-policy, 9 adapter-syntax, 2 unresolved,
3 excluded. Every one of the 128 contracts maps to at least one row.

**Divergence is judged per scenario, not per check.** A scenario's verdict in
`evidence/baseline/interpretation.json` decides whether it diverges from the consumer; raw
check matching is retained beside it. Two checks were mis-specified and are documented rather
than changed: S-F5-01's empty-frontier check (revision R1) and S-F10-03's error-key check (R5).
The validator rejects a *measured-consistent* row citing a diverging scenario and a
*measured-divergent* row citing none. Rows were revised after the independent review
(`evidence/independent-review.md`, bundle-root path).

## Requirements

| ID | Title | Strength | Evidence | Boundary (tentative) | Families | Scenarios |
| :-- | :-- | :-- | :-- | :-- | :-- | :-- |
| R-01 | Tolerant JSON output shapes | required | measured-consistent | adapter-syntax | F1 | S-F1-01 |
| R-02 | Create typed nodes with props and edges in one call | required | measured-consistent | library-capability | F1, F3, F9 | S-F1-01, S-F3-01, S-F9-02, S-F9-04 |
| R-03 | Point read with a distinguishable not-found | required | measured-consistent | library-capability | F1, F2 | S-F1-02 |
| R-04 | Complete enumeration with filters; default view hides closed | required | measured-mixed | library-capability | F1, F7, F9 | S-F1-03, S-F1-04, S-F9-02, S-F9-04 |
| R-05 | Gates excluded from default listings and readiness | required | measured-mixed | app-policy | F1, F5 | S-F1-05, S-F5-01 |
| R-06 | Containment hierarchy with direct-children queries | required | measured-consistent | library-capability | F1, F3, F9 | S-F3-04 |
| R-07 | Beads status lifecycle and terminal predicate | required | measured-consistent | app-policy | F2 | S-F2-01, S-F2-05 |
| R-08 | Consumer-enforced close ordering; bd refusal as backstop | optional | measured-consistent | app-policy | F2, F3 | S-F2-02 |
| R-09 | Claim | required | measured-consistent | app-policy | F2 | S-F2-03 |
| R-10 | Mutations target explicit ids | required | measured-divergent | adapter-syntax | F2 | S-F2-04 |
| R-11 | Multi-ready frontier | required | measured-mixed | library-capability | F3, F7 | S-F3-01, S-F3-03, S-F2-03, S-F5-01, S-F7-01, S-F3-06 |
| R-12 | Typed dependency edges; only blocking types gate readiness | required | measured-consistent | library-capability | F3 | S-F3-03 |
| R-13 | Epic-blocking rule | convention | measured-divergent | app-policy | F3 | S-F3-02, S-F3-05 |
| R-14 | Blocking-cycle prevention | optional | measured-consistent | app-policy | F4 | S-F4-01 |
| R-15 | Removal by tombstone, not deletion | required | measured-mixed | unresolved | F4, F2 | S-F4-02 |
| R-16 | Gates: structured metadata, explicit resolution | required | measured-mixed | app-policy | F5 | S-F5-01, S-F5-02 |
| R-17 | Complete gate enumeration | required | measured-consistent | adapter-syntax | F5 | S-F5-03 |
| R-18 | Template instantiation (formula pour) | required | measured-divergent | library-capability | F6, F5, F3 | S-F6-01, S-F6-02, S-F6-03 |
| R-19 | Formula catalog | optional | measured-consistent | adapter-syntax | F6 | S-F6-03 |
| R-20 | Loop growth during execution | required | measured-consistent | library-capability | F7, F3 | S-F7-01 |
| R-21 | Ephemeral instantiation (wisps) | optional | measured-consistent | unresolved | F8 | S-F8-01 |
| R-22 | Local external reference per node | required | measured-consistent | library-capability | F9 | S-F9-01 |
| R-23 | Per-node metadata map | required | measured-consistent | library-capability | F9, F2 | S-F9-02, S-F2-05 |
| R-24 | Labels | optional | measured-consistent | library-capability | F9 | S-F9-04 |
| R-25 | Store configuration keys | required | measured-consistent | adapter-syntax | F9 | S-F9-03 |
| R-26 | Atomic batch of writes | required | measured-consistent | library-capability | F10, F3 | S-F10-01 |
| R-27 | Resume after crash | required | measured-consistent | app-policy | F10, F2 | S-F10-02, S-F2-05 |
| R-28 | Health and version probes | required | measured-consistent | adapter-syntax | F1, F2, F10 | S-F1-06, S-F10-03 |
| R-29 | bd/Dolt store maintenance | excluded | source-only | excluded | F10 |  |
| R-30 | Shared store resolution from linked worktrees | required | unknown | adapter-syntax | F10, F1 | S-F10-04 |
| R-31 | Upstream issue sync through bd backends | excluded | source-only | excluded | F9 |  |
| R-32 | Reporting and completion helpers | optional | source-only | adapter-syntax | F1, F2, F4, F6 |  |
| R-33 | Gate deferral by tombstoning blocked work | unresolved | measured-mixed | app-policy | F5, F2 | S-F2-02 |
| R-34 | Consumer-shape fakes | excluded | source-only | excluded | F9, F10 |  |
| R-35 | Container completion is explicit | required | measured-mixed | app-policy | F2, F6 | S-F6-01, S-F3-06 |
| R-36 | No reliance on row order | unresolved | measured-consistent | adapter-syntax | F1, F3 | S-F1-03, S-F3-01, S-F3-03 |

Row statements, contract ids and notes are in `requirements.json`; contract rows carry caller
path, line range, verbatim excerpt and its sha256, consumed fields, exit handling and state
effects.

## Measured divergences between consumers and bd 1.3.1

All are **version-specific** observations of bd 1.3.1 embedded mode, not pim requirements. Items
marked *(harness environment)* were observed non-TTY with `BD_NON_INTERACTIVE=1` and a scratch
environment, which resembles an agent session but is not the only way consumers run bd.

1. **Formula gate steps pour a gate-typed wrapper** (R-18, S-F6-01). The `Begin:` wrapper is
   `issue_type: gate`, so it never appears in `ready`; yf-plan's `resolve-start-gate` looks for a
   *task* wrapper and reports inconclusive. Reproduced live at this plan's own execute start.
2. **Poured molecule roots auto-close** when their last step closes (`close_reason: "all steps
   complete"`; R-35, S-F6-01); plain epics do not (S-F3-06). yoshiko-flow expects its own
   cascade to close containers.
3. **Open epics (not molecule roots) are in the ready frontier** at every nesting level, and `ready --parent` is
   recursive while `list --parent` is direct-only (R-11, R-06, S-F5-01, S-F3-06). A consumer loop
   that drains `ready` must filter containers.
4. **Epic-blocking rule not enforced** (R-13, S-F3-02, S-F3-05) in either direction.
5. **Plain `list --json` returned 55 of 55** despite the help's stated default limit of 50
   *(harness environment; unexplained)*; `gate list` truncates at 50 and *which* 50 varies
   between runs (R-04, R-17, S-F1-04, S-F5-03).
6. **`gate list` carries metadata** (R-05, S-F5-01), contrary to coordinator.md's table.
7. **No gate auto-resolution** (R-16, S-F5-02): "the reconcile gate auto-resolves" is not bd
   behavior.
8. **Id-less `close` is refused** *(harness environment)* (R-10, S-F2-04), as the help documents
   for non-terminal stdin; per the help text (not measured) an interactive shell keeps the hazard.

Not a divergence, but a measured property consumers must tolerate: **row order is unstable**
across identical runs (R-36): 10 of 34 scenarios differ only in order, S-F5-03 in content.

Contradictions inside the consumer source that the baseline settles: close of a blocked bead is
refused by bd, but as a backstop the consumer does not rely on (R-08, now optional); whole-object `--metadata` merges (R-23, CC-B-08);
`--parent`/`children` are direct-only (R-06); `delete` removes incident edges and an edge to a
deleted id cannot be re-added (R-15).

## Consumer-side defects observed (reported, not fixed)

From contract extraction (group C) and the baseline; yoshiko-flow is out of this plan's write
scope:

- hygiene `restore` re-adds edges untyped and to possibly deleted ids (CC-C-21; S-F4-02 shows the
  latter fails);
- hygiene `reconcile --record` writes JSON while `upstream.py unhoist --record` reads one id per
  line (group C open question);
- yf-beads-upstream SKILL.md tests an unset config key with `[ -z "$ENABLED" ]`, but text output
  is `(not set)` (R-25, S-F9-03);
- deferral by plain `close -r` of blocked beads (CC-B-24) is refused without `--force` (R-33).

## Coverage and limits

- Inventory is complete within the declared boundary (no sampling) but its dispositions are
  rule-derived with recorded adjudications; `call-sites.json` lists known scanner gaps. One gap
  reported by an extractor (string-built `bd` commands run via `bash -c`) was fixed by a rescan.
- Behavior is **representative**: 34 run scenarios, not a compatibility suite. Server/shared-server
  modes, concurrency between actors, worktree resolution (R-30) and a wedged store (R-28) were not
  measured.
- Contract extraction was performed by four read-only agents and verified mechanically (paths,
  line ranges, excerpts, call-site ids); semantic correctness is subject to the independent
  review in `evidence/independent-review.md`.
