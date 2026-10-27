---
type: Reference
okf_spec: OKF-PLAN
description: 'Coordinator execution brief shared by every plan-008 issue agent: address spaces, evidence layers, result schema and run.sh contract.'
---
# plan-008 execution brief (shared by every issue agent)

You are executing ONE issue of the approved yf-plan `plan-008-james-dixson-c340b7` (pim repo,
dixson3/pim, upstream #23). The coordinator (main session) owns bd/beads, plan.md, log.md,
index.md and all upstream/GitHub interaction. You own only the files your issue names plus
small, clearly-attributed additions to shared probe infrastructure.

## Address spaces (READ CAREFULLY)

- WORKTREE (your cwd for ALL file writes and commits):
  `/Users/james/workspace/dixson3/pim/.worktrees/plan-008-james-dixson-c340b7`
  branch `plan-008-james-dixson-c340b7-execute`.
  Bundle inside it: `docs/plans/plan-008-james-dixson-c340b7/` (call it BUNDLE).
- Primary checkout `/Users/james/workspace/dixson3/pim` is READ-ONLY to you.
- Write ONLY under `BUNDLE/{capture,references,probes,evidence,design,assets}/`.
  NEVER edit `BUNDLE/plan.md`, `BUNDLE/log.md`, `BUNDLE/index.md`, `BUNDLE/reviews/`,
  `BUNDLE/findings/`, anything outside BUNDLE (crates/, apps/, root Cargo.toml/Cargo.lock,
  other plans' bundles, .beads/). Prior bundles (plan-006, plan-007) are immutable evidence:
  read and copy-with-provenance only.
- NEVER run `bd`, `gh`, `git push`, `herdr`, or anything touching a real beads/pim store or the
  operator's home config. Never open a store outside a fresh mktemp dir.
- Build output: `CARGO_TARGET_DIR` must be outside the checkout (run.sh handles this; if you call
  cargo directly, set `CARGO_TARGET_DIR=/tmp/pim-p8-target` — a shared reusable target dir is OK).
  Never `cargo test` from the repo root workspace. Never modify the root Cargo.lock.
- Python: `uv run --no-project ...` only. In the worktree prefix with `env -u VIRTUAL_ENV`.
- Commit your work on the execute branch in the worktree (`git -C <worktree> add <BUNDLE paths>`
  then `git commit -m "plan-008 <issue>: <summary>"`). Commit only BUNDLE paths you wrote. Do not
  amend or rewrite earlier commits. Before finishing, `git -C <worktree> status --short` must be
  clean and `git -C <worktree> diff --name-only main...HEAD` must list only BUNDLE paths.

## Pinned inputs

- pim baseline for source pins: the worktree HEAD's production tree (crates/, apps/) which is
  identical to `a2c2679ab8b4fc4ee825dd9991ea2315224686dd` for production files — VERIFY with
  `git diff --stat a2c2679 HEAD -- crates apps Cargo.toml Cargo.lock` and record the result.
- plan-007 inputs: `docs/plans/plan-007-james-dixson-fe4b4c/capture/{requirements.md,requirements.json,handoff.md,non-beads-scenarios.md}`,
  `evidence/execution-corrections.md`. plan-006: `docs/plans/plan-006-james-dixson-f3ddb6/`
  (probes/, design/decision-package.md, evidence/).
- Plan text: `BUNDLE/plan.md` (Approach section is binding), `BUNDLE/scope-answers.md`,
  `BUNDLE/references/operator-direction.md`, `BUNDLE/references/upstream-23.md`,
  `BUNDLE/findings/exp-001-probe-feasibility.md`.

## Core epistemic rules (binding on every issue)

1. Three evidence LAYERS, never conflated:
   - `current-library` — an observation of SHIPPED pim behaviour via real crate APIs.
   - `candidate-model` — execution of a bounded model written in this bundle (V-rich, P, D, C...).
     A green candidate-model result says nothing about shipped pim.
   - `proposed-contract` — a written contract clause. NEVER an executable pass.
2. Verdict vocabulary: `pass` | `fail` | `unsupported` | `not-run` | `conflict` | `proposed`.
   `proposed` is the ONLY verdict allowed for layer `proposed-contract`, and `proposed-contract`
   may never carry `pass`. `unsupported`/`not-run`/`conflict` stay visible — never dropped, never
   rewritten as pass. "Unmet adoption requirement" ≠ "existing library limitation" — say which.
3. Candidates: `baseline` (shipped library), `V-shipped` (shipped declarative views only),
   `V-rich` (views-only with explicitly PROPOSED richer predicates over authoritative app state),
   `P` (independent reversible Included/Excluded registers for nodes AND edges, opt-in coupling,
   local narrowing), `D` (participation derived from AppSpec mappings + explicit override policy),
   `C-derived` (progress class derived from authoritative app state), `C-register` (independently
   mutable class register). C cross-cuts V/P/D; it is not a fourth visibility mechanism.
4. V must NEVER write a lifecycle/workflow field (or any per-object field) merely to hide a
   record. Persistable view definitions are explicit configuration, not per-object participation.
   Plan-006 A1 is NOT a views-only candidate (it writes hide-state) — never reuse it as V.
5. No shared hidden selection/satisfaction logic across candidates that presupposes participation.
   Shared fixtures and report format are fine.
6. Oracles are FROZEN by issue 1.1 in `capture/scenarios.json` before any candidate is written.
   Later issues must not edit an expected outcome silently: append an amendment record to
   `capture/oracle-amendments.md` (scenario, old, new, reason, issue) instead.
7. Known defects F1–F9 (EXP-001) are controls/limitations, never evidence against a candidate.
   Do not repair production defects.
8. Selection never deletes data and never satisfies an unfinished prerequisite. Excluding an edge
   from a VIEW never silently disables a dependency. Record node AND edge IDs and blocker reasons,
   not just counts. Ontology cycles are not invalid scheduling dependencies.
9. History: cutoffs are logical (journal prefix / stamp), never wall-clock promises; record which
   AppSpec interpretation a historical query uses. No exactly-once host-effect claims.

## Evidence result schema (frozen by 1.1 in capture/evidence-schema.json; summary here)

Each probe suite `<suite>` (baseline, views_only, participation, classes, merge_history) prints
one line per result to stdout: `RESULT <single-line JSON>` with fields:

```
result_id   unique, e.g. "R-V-012"
suite       suite name
issue       plan issue id, e.g. "2.1"
scenario    scenario id from capture/scenarios.json (e.g. "S-07")
family      family id from capture/scenarios.json (e.g. "F-03")
candidate   one of the candidates above
layer       current-library | candidate-model | proposed-contract
command     the run.sh invocation, e.g. "probes/run.sh views_only"
case        test case name inside the suite
expected    JSON: the declared expectation (copied from the frozen oracle or the candidate's
            declared expectation for that oracle)
observed    JSON: what was actually observed — DETERMINISTIC (normalize random ids to logical
            labels; no timestamps, no temp paths)
verdict     pass | fail | unsupported | not-run | conflict | proposed
note        short free text (confounders, limitation kind: "library-limitation" vs
            "unmet-adoption-requirement", etc.)
evidence_hash  sha256 hex of canonical JSON (sorted keys, no whitespace, UTF-8) of the object
            {result_id, scenario, candidate, layer, expected, observed, verdict}
```

Negative controls: each semantic family needs >=1 expectation-flip negative control: with env
`PIM_PROBE_NEGATIVE_CONTROL=<control-id>` the suite flips that declared expectation and the case
MUST then fail (runner exits non-zero). run.sh's `--negative-controls` mode runs each control and
asserts non-zero, recording results in the suite evidence under `negative_controls`.

`probes/run.sh` contract (built in 1.2, extended by later issues):
- `bash probes/run.sh` (no args) = run EVERY mandatory suite listed in `probes/suites.json`
  (each later issue appends its suite there), run the negative controls, collect RESULT lines,
  fail non-zero on: any cargo failure, any `fail` verdict that is not declared-expected, a suite
  with zero results (accidentally empty), a mandatory measurement id (declared in suites.json)
  missing, or freshly computed evidence_hash set differing from the committed
  `evidence/<suite-file>.json` (stale evidence). Default mode NEVER writes into the bundle.
- `bash probes/run.sh --capture [suite...]` = same, then (re)write `evidence/<suite>.json`
  (file names: baseline.json, views-only.json, participation.json, classes.json,
  merge-history.json) with: suite, issue, source_revision (git rev of production paths only, i.e.
  `git rev-parse HEAD:crates` tree hash — stable across bundle-only commits), command, exit,
  results[], negative_controls[], counts by verdict/layer/candidate.
- `bash probes/run.sh --only <suite>` = run one suite (dev convenience) with the same checks.
- Build in a fresh or override CARGO_TARGET_DIR outside checkout; scratch stores under a fresh
  mktemp dir exported as PIM_PROBE_TMP; EXIT trap cleans scratch. Use `cargo test --locked`.
- Dependency downloads on a cold host must be recorded, not hidden (`--offline` first, fall back
  with a printed notice).

## Reporting back

Your final message must state: files written (paths), commit sha(s), the exact verification
commands you ran with exit codes and key counts, any deviation from the plan text, any finding
that exceeds your authority (e.g. a plan issue is unexecutable as written, an outward-facing
write would be needed), and open limitations. Do not claim anything you did not run.
