# P8 worker prompt: qualification, documentation, overview and format transition (pim-pan.9)

You are the **P8 worker**, launched through acpx by the Opus plan-controller `pim-edn-plan-controller`. The controller supervises you synchronously, runs its own qualification, commissions an independent integrated review, and owns all bookkeeping.

- Work in `/Users/james/workspace/dixson3/pim` (branch `main`).
- Read `AGENTS.md` first. Pay particular attention to its overview rules and its rule that new diagrams use Archify.

## Inherited state (do not reset, stage or commit)

- **PIM:** the P1–P7 source is uncommitted for operator review. The baseline is `d60bacc`.
- **Momotron:** P7 changes live in the worktree `/Users/james/workspace/dixson3/momotron-pim-edn-p7` (branch `pim-edn-p7`), also uncommitted. The primary Momotron checkout holds someone else's work; do not touch it.
- `.pi/` is unrelated; leave it alone.
- Read every phase evidence file (`evidence/P0.md`…`P7.md`, `P7a.md`), `contracts.md` (including the Amendments), `decisions-P6.md` and `plan.md` P8.

## Deliverable

### 1. Product documentation

Create a new directory, `docs/pim-edn/`, written in plain, accurate prose. Distinguish **implemented** behaviour (in the reviewed working tree) from **accepted but not implemented** and from **proposed**. It contains:

- **`reference.md`: language reference.**
  - The envelope and roles.
  - The EDN profile and the stricter-than-EDN rules.
  - Generic forms and app-derived forms, plus the issue and process alias tables.
  - Aliases and identity, the semantic hash and the source hash.
  - Diagnostics: the full code set and the surface mapping.
  - Limits.
- **`operations.md`: commands and bindings.**
  - The `pim doc …` command set (including `run-*`, `freeze`, `restore`, `--frozen`, `app-compile` and `app-export`) and `pim run …`.
  - Node and Python examples.
  - Every example must be real and tested: re-run each one and paste its actual output.
- **`process-profile.md`: the supported BPMN profile.**
  - Run, occurrence and attempt identity; states; routing; rework; pinning and guards.
  - The full unsupported register.
  - The bounded-slice status: #25, #37, #38 and #40 are still open.
- **`roles-and-persistence.md`.**
  - Definition, app-definition and instance documents.
  - Instantiate, resume, update and edit.
  - Locking and revisions.
  - Freeze and restore semantics, including destination states and crash boundaries.
- **`format-transition.md`.**
  - The C13 table, with final dispositions. B-9 is decided: **retain** all TOML and YAML entry points in this plan; none is removed.
  - Momotron's optional PIM backend and its YAML default.
- **`limits.md`.** Every residual limit recorded in the evidence files, consolidated and deduplicated, each with its source.

### 2. Skill and binding documentation

Update `skills/pim/SKILL.md` (the "Bindings" section, as noted in P7a) and any existing user-facing CLI/README entry points so that they mention `pim doc` and `pim run`. Keep the changes minimal and accurate.

### 3. Overview update (`docs/overview/`)

Follow AGENTS.md: the overview is not ADR authority, and you must distinguish implemented, accepted-unimplemented and proposed.

- The overview's status vocabulary is tied to a committed source baseline. PIM EDN is implemented only in an **uncommitted, reviewed working tree**. Represent that honestly, with an explicit status such as "Implemented in reviewed working tree, not yet committed (baseline d60bacc)". Never call it "Shipped".
- Add a scoped section, or tab, on PIM EDN documents and bounded process execution, with a source map.
- Use the existing source format (`content.json`, `sources.json`, `source-map.json`, `overview.md`) and the existing prototype renderer (`Incubator/authoring-tools/prototype/render.mjs`, with tests in `test_overview.py`). Read their usage before running them.
- Do not create new diagrams unless you need them. If you do, use Archify, not d2.
- Keep historical evidence and the AppSpec YAML proposal tabs unchanged.

### 4. Optional hardening

Only do this if it is cheap and safe. One candidate: the P1 residual where a valid 16 MiB document can use 1–2 GB of memory. Do it only if it is a contained change in `pim-document` with tests. Otherwise leave it documented as a limit.

## Validation (report exit statuses and counts)

- The overview renderer and its tests.
- For every doc example: re-run it and record the exact output.
- A link check across `docs/pim-edn/` and the overview changes.
- If you change any source: fmt, clippy and the affected tests.

Run everything in the foreground.

## Prohibitions

- Do not commit, push or publish.
- Do not edit plan bookkeeping: beads, `plan.md`, `log.md`, `handoffs/` or `evidence/`.
- Do not launch agents.
- Do not change semantics. Doc-only changes to source comments are fine.

## Return format

1. Files changed.
2. A summary of each doc.
3. The overview change and how its status is represented.
4. Commands and results.
5. Any discrepancy you found between the docs, the evidence and the actual behaviour (important).
