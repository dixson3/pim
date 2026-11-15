# P0 worker prompt — PIM EDN contracts (pim-pan.1)

You are the **P0 worker**, launched through acpx by the Opus plan-controller `pim-edn-plan-controller`. The controller supervises you synchronously, reviews your files, and owns all bookkeeping. Work in `/Users/james/workspace/dixson3/pim` (checkout `main`, baseline at launch `0c42637`). Read `AGENTS.md` first.

## Substantive brief (from session-prompt.md)

Execute **P0 / pim-pan.1 only** from `docs/plans/edn-native-pim/plan.md`. It is not a request to implement all nine phases at once.

Read the repository instructions, the full plan, `log.md`, and the current bead/epic state (`bd show pim-pan.1`, read-only). Read the source and ADR references needed for P0. Recheck the checkout, dirty files, baseline and current architecture before relying on planning observations. The recorded planning baseline is `46dddcc`; newer work must not be reset or overwritten.

The operator selected Lispy EDN declarations: `(issue research {...})`, `(depends-on edge-id decide research {...})`, and equivalent process forms. Large map/vector documents as the primary authoring form do not meet the intent. Nested property maps/vectors are expected. `.edn` is the default extension; `.pim` is optional. EDN has no universal schema declaration: specify a content envelope, format/version/role and app/schema resolution in the PIM parser/validator. A namespaced tagged literal is optional, not a requirement. No Lisp evaluation or host execution on load.

Reuse the existing Rust `Store<MemoryJournal>`, app operations, journal and SQLite/Git backends. Preserve original iotas and identity/provenance on resume. Definitions, app definitions and exact instances need explicit roles. Source aliases differ from runtime IDs. Process definitions/runs/occurrences/attempts must remain distinguishable. Do not assume existing AppSpec readiness implements BPMN or that `Store::apply` is a cross-process/multi-namespace transaction.

Produce `contracts.md`, parser-selection evidence, and the P0 fixture/acceptance matrix. Resolve the plan's contract table ("Contracts to settle in P0" — every row), including safe source updates and authoritative history. Investigate current AppSpec v2 proposal `pim-gmi` / GitHub #50 without presenting it as accepted. Record ADR compatibility and any exact decisions that remain blocked. The remaining phases should have sufficiently precise contracts to implement without guessing.

Also from the plan's P0 section: capture current core/app capabilities and known failures; inventory Momotron plan/process fields and actual execution behavior (`~/workspace/dixson3/momotron`, read its `AGENTS.md`; **read-only** — do not modify Momotron); map impacts to GitHub #9/#25/#28/#37/#38/#50 and current local beads (read-only `gh issue view` / `bd show` are fine); reconcile journal authority (ADR 0001) and the deferred DSL verdict (ADR 0011) explicitly — declarative compilation is intended, new execution/rule semantics are separate decisions; decide how the broader admission/views/commands/surface proposal affects this slice without silently accepting it.

**P0 acceptance (the controller will review against this):** a fresh session can implement P1/P2 without inventing identity, role, atomicity or app-resolution semantics. At least one complete issue-plan example and one process-definition example have unambiguous lowering and expected results. P0 is contract work, not permission to introduce an unreviewed process engine. Do not claim P0 complete if essential identity/authority/schema contracts remain unsettled — list them as blocked with the exact decision needed.

Status discipline in `contracts.md`: label each decision **accepted** (already true per an accepted ADR/current code), **P0-decided** (ordinary scoped implementation choice made here), **proposed-ADR-change** (would change accepted semantics; needs operator/ADR disposition — do not present as accepted), or **blocked**. Keep AppSpec v2 and process proposals at their actual (proposed) status. Cite source references as `path:line` or ADR/issue numbers.

## Ownership override (controller-imposed; takes precedence over the brief above)

- **Do not** update beads (no `bd update/close/create/claim`), `plan.md`, `log.md`, `session-prompt.md`, `controller-prompt.md`, or `evidence/P0.md`. Do not run `git commit`, `git push`, `git reset`, `git checkout`/`stash` of others' files, or create branches/worktrees.
- **Do not** advance phases, implement production source under `crates/`, change real stores, install shared tools, or launch any agent/subagent/acpx session. No nested delegation.
- You **own only** these paths under `docs/plans/edn-native-pim/`:
  - `contracts.md` — the contract decisions (every contract-table row), format/version/envelope sketch, roles, identity, app resolution, authority, editing, transactions, concurrency, history/restore, process profile and its unsupported register, format-transition table, ADR compatibility, issue impact map, Momotron field inventory, and blocked decisions.
  - `parser-selection.md` — evidence for candidate Rust EDN crates (compliance, maintenance/license, error locations, comment/trivia retention, recursion limits) with your actual probe commands and results, and the decision (crate, wrapper, or own minimal reader) plus final P1 module/crate location.
  - `probes/` — disposable probe sources. A Rust probe must be a standalone package (include an empty `[workspace]` table so it is not absorbed into the repo workspace) and build with `CARGO_TARGET_DIR=/tmp/pim-edn-controller-3137c65e/probe-target`. Fetching crates for the probe is fine; do not add them to repo workspace manifests. Use `uv run` for any Python.
  - `fixture-matrix.md` — fixture/acceptance matrix mapping each fixture to phase (P1–P8), contract row, expected result (accept + exact lowering/expected graph/readiness, or exact diagnostic class), and status.
  - `fixtures/` — illustrative `.edn` fixtures: at minimum one complete issue-plan definition and one process-definition (Momotron research example) with fully specified expected lowering (aliases → node/edge kinds, labels, properties, edge direction, expected ready set) and a set of negative fixtures (unknown form, bad arity, duplicate alias, unresolved ref, unknown/missing format/version/role, unsupported EDN constructs, extension mismatch, etc.). Sketch an app-definition and an instance-document fixture as far as the contracts settle them.
- If you need anything outside this boundary, stop and say so in your reply instead of doing it.

## Return format

When finished, reply with:

1. Files written (exact paths).
2. Exact commands run for probes/checks and their results (summarized, with exit status).
3. Key decisions per contract row with status label, and source references.
4. Unresolved/blocked decisions, each with the exact question and who must decide.
5. A self-contained P1 handoff (scope, module location, parser choice, fixtures to pass, diagnostics contract, what not to do).

Be precise and concrete; the controller will verify your claims against the files and may send corrections in this same session.
