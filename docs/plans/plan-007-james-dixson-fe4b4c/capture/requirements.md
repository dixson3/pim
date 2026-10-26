---
type: Evidence
okf_spec: OKF-PLAN
description: What yoshiko-flow requires of bd, joined to verified source contracts and a measured bd 1.3.1 baseline; tentative boundaries only.
---
# Consumer requirements (Issue 3.1)

Machine-readable form: [requirements.json](requirements.json) (34 rows). Inputs:
[source-scope.md](source-scope.md) (pinned yoshiko-flow `8c97581e`, bd 1.3.1),
[call-sites.json](call-sites.json) (2,446 candidates, every one dispositioned),
[consumer-contracts.json](consumer-contracts.json) (128 contracts, all mechanically verified
against the pinned source), [scenarios.json](scenarios.json) and
[results.json](../evidence/baseline/results.json) (33 scenarios measured twice in confined
disposable stores; [isolation.md](../evidence/isolation.md)). Counterexamples:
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

**Totals.** strength: 24 required, 5 optional, 1 convention, 3 excluded, 1 unresolved.
evidence: 21 measured-consistent, 3 measured-divergent, 5 measured-mixed, 4 source-only,
1 unknown. boundary: 12 library-capability, 9 app-policy, 8 adapter-syntax, 2 unresolved,
3 excluded. Every one of the 128 contracts maps to at least one row.

**Validator warnings (accepted).** `validate_capture.py --section requirements` warns that R-02,
R-05 and R-11 are *measured-consistent* while citing S-F5-01, which has unmatched checks. Those
checks are S-F5-01's over-specified frontier check (the open parent epic is itself ready;
revision R1) and the stale "gate list carries no metadata" expectation. Neither contradicts what
R-02 (create), R-05 (gates excluded from listings/readiness) or R-11 (frontier) claim; R-05 and
R-11 record them as notes.

## Requirements

| ID | Title | Strength | Evidence | Boundary (tentative) | Families | Scenarios |
| :-- | :-- | :-- | :-- | :-- | :-- | :-- |
| R-01 | Tolerant JSON output shapes | required | measured-consistent | adapter-syntax | F1 | S-F1-01 |
| R-02 | Create typed nodes with props and edges in one call | required | measured-consistent | library-capability | F1, F3, F9 | S-F1-01, S-F3-01, S-F5-01, S-F9-04 |
| R-03 | Point read with a distinguishable not-found | required | measured-consistent | library-capability | F1, F2 | S-F1-02 |
| R-04 | Complete enumeration with filters; default view hides closed | required | measured-mixed | library-capability | F1, F7, F9 | S-F1-03, S-F1-04, S-F9-02, S-F9-04 |
| R-05 | Gates excluded from default listings and readiness | required | measured-consistent | app-policy | F1, F5 | S-F1-05, S-F5-01 |
| R-06 | Containment hierarchy with direct-children queries | required | measured-consistent | library-capability | F1, F3, F9 | S-F3-04 |
| R-07 | Beads status lifecycle and terminal predicate | required | measured-consistent | app-policy | F2 | S-F2-01, S-F2-05 |
| R-08 | Close refuses nodes with open blockers | required | measured-consistent | app-policy | F2, F3 | S-F2-02 |
| R-09 | Claim | required | measured-consistent | app-policy | F2 | S-F2-03 |
| R-10 | Mutations target explicit ids | required | measured-divergent | adapter-syntax | F2 | S-F2-04 |
| R-11 | Multi-ready frontier | required | measured-consistent | library-capability | F3, F7 | S-F3-01, S-F3-03, S-F2-03, S-F5-01, S-F7-01 |
| R-12 | Typed dependency edges; only blocking types gate readiness | required | measured-consistent | library-capability | F3 | S-F3-03 |
| R-13 | Epic-blocking rule | convention | measured-divergent | app-policy | F3 | S-F3-02, S-F3-05 |
| R-14 | Blocking-cycle prevention | optional | measured-consistent | app-policy | F4 | S-F4-01 |
| R-15 | Removal by tombstone, not deletion | required | measured-mixed | unresolved | F4, F2 | S-F4-02 |
| R-16 | Gates: structured metadata, explicit resolution | required | measured-mixed | app-policy | F5 | S-F5-01, S-F5-02 |
| R-17 | Complete gate enumeration | required | measured-consistent | adapter-syntax | F5 | S-F5-03 |
| R-18 | Formula instantiation (pour) | required | measured-divergent | library-capability | F6, F5, F3 | S-F6-01, S-F6-02, S-F6-03 |
| R-19 | Formula catalog | optional | measured-consistent | adapter-syntax | F6 | S-F6-03 |
| R-20 | Loop growth during execution | required | measured-consistent | library-capability | F7, F3 | S-F7-01 |
| R-21 | Ephemeral instantiation (wisps) | optional | measured-consistent | unresolved | F8 | S-F8-01 |
| R-22 | Local external reference per node | required | measured-consistent | library-capability | F9 | S-F9-01 |
| R-23 | Per-node metadata map | required | measured-consistent | library-capability | F9, F2 | S-F9-02, S-F2-05 |
| R-24 | Labels | optional | measured-consistent | library-capability | F9 | S-F9-04 |
| R-25 | Store configuration keys | required | measured-consistent | adapter-syntax | F9 | S-F9-03 |
| R-26 | Atomic batch of writes | required | measured-consistent | library-capability | F10, F3 | S-F10-01 |
| R-27 | Resume after crash | required | measured-consistent | app-policy | F10, F2 | S-F10-02, S-F2-05 |
| R-28 | Health and version probes | required | measured-mixed | adapter-syntax | F1, F2, F10 | S-F1-06, S-F10-03 |
| R-29 | bd/Dolt store maintenance | excluded | source-only | excluded | F10 |  |
| R-30 | Shared store resolution from linked worktrees | required | unknown | adapter-syntax | F10, F1 | S-F10-04 |
| R-31 | Upstream issue sync through bd backends | excluded | source-only | excluded | F9 |  |
| R-32 | Reporting and completion helpers | optional | source-only | adapter-syntax | F1, F2, F4, F6 |  |
| R-33 | Gate deferral by tombstoning blocked work | unresolved | measured-mixed | app-policy | F5, F2 | S-F2-02 |
| R-34 | Consumer-shape fakes | excluded | source-only | excluded | F9, F10 |  |

Row statements, contract ids and notes are in `requirements.json`; contract rows carry caller
path, line range, verbatim excerpt and its sha256, consumed fields, exit handling and state
effects.

## Measured divergences between consumers and bd 1.3.1

All are **version-specific** observations of bd 1.3.1 embedded mode, not pim requirements.

1. **Formula gate steps pour a gate-typed wrapper** (R-18, S-F6-01). The `Begin:` wrapper is
   `issue_type: gate`, so it never appears in `ready`; yf-plan's `resolve-start-gate` looks for a
   *task* wrapper and reports inconclusive. Reproduced live at this plan's own execute start.
2. **Epic-blocking rule not enforced** (R-13, S-F3-02, S-F3-05) in either direction.
3. **Plain `list` does not truncate at 50** (R-04, S-F1-04); `gate list` still does, and *which*
   50 it returns varies between runs (R-17, S-F5-03).
4. **`gate list` carries metadata** (R-05, S-F5-01), contrary to coordinator.md's table.
5. **No gate auto-resolution** (R-16, S-F5-02): "the reconcile gate auto-resolves" is not bd
   behavior.
6. **Id-less `close` is refused non-interactively** (R-10, S-F2-04); the guarded hazard needs an
   interactive session or `BD_LAST_TOUCHED_FALLBACK=1`.
7. **Uninitialized `status --json`** exits 1 with plain-text stderr and no JSON (R-28, S-F10-03).

Contradictions inside the consumer source that the baseline settles: close of a blocked bead is
refused (R-08, CC-A-16 over CC-D-22); whole-object `--metadata` merges (R-23, CC-B-08);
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
- Behavior is **representative**: 33 scenarios, not a compatibility suite. Server/shared-server
  modes, concurrency between actors, worktree resolution (R-30) and a wedged store (R-28) were not
  measured.
- Contract extraction was performed by four read-only agents and verified mechanically (paths,
  line ranges, excerpts, call-site ids); semantic correctness is subject to the independent
  review in `evidence/independent-review.md`.
