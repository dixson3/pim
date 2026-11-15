# First fresh-session handoff: PIM EDN contracts

Execute **P0 / pim-pan.1 only** from `docs/plans/edn-native-pim/plan.md`. This prompt is intended to be launched by the operator after context compaction, using a fresh acpx session. It is not a request to implement all nine phases at once.

Read the repository instructions, the full plan, `log.md`, and the current bead/epic state. Read the source and ADR references needed for P0. Recheck the checkout, dirty files, baseline and current architecture before relying on planning observations. The recorded planning baseline is `46dddcc`; newer work must not be reset or overwritten.

The operator selected Lispy EDN declarations: `(issue research {...})`, `(depends-on edge-id decide research {...})`, and equivalent process forms. Large map/vector documents as the primary authoring form do not meet the intent. Nested property maps/vectors are expected. `.edn` is the default extension; `.pim` is optional. EDN has no universal schema declaration: specify a content envelope, format/version/role and app/schema resolution in the PIM parser/validator. A namespaced tagged literal is optional, not a requirement. No Lisp evaluation or host execution on load.

Reuse the existing Rust `Store<MemoryJournal>`, app operations, journal and SQLite/Git backends. Preserve original iotas and identity/provenance on resume. Definitions, app definitions and exact instances need explicit roles. Source aliases differ from runtime IDs. Process definitions/runs/occurrences/attempts must remain distinguishable. Do not assume existing AppSpec readiness implements BPMN or that `Store::apply` is a cross-process/multi-namespace transaction.

Produce `contracts.md`, parser-selection evidence, and the P0 fixture/acceptance matrix. Resolve the plan's contract table, including safe source updates and authoritative history. Investigate current AppSpec v2 proposal `pim-gmi` / #50 without presenting it as accepted. Record ADR compatibility and any exact decisions that remain blocked. The remaining phases should have sufficiently precise contracts to implement without guessing.

Use beads for status and dependencies; do not create Markdown TODO checklists. Claim the phase through the current beads workflow. Update `evidence/P0.md` and `log.md` with actual observations, decisions, commands, unresolved questions, and the next bead. Commit plan-folder bookkeeping as it changes. Do not commit unrelated files, push, launch later phases, or change real stores. This phase permits scoped disposable probes but does not authorize a production process engine or shared tool installation.

The yf-plan skill/manager was unavailable when this standalone plan was written. Do not invent formal workflow receipts or block useful contract work solely on its absence. If available now and needed, distinguish its actual requirements from the operator's existing authority.

If launched by a coordinator with a narrower worktree/write boundary, return the proposed primary-side bookkeeping edits for that coordinator to commit. Finish with the exact files, bead status, evidence, unresolved decisions and a self-contained handoff for P1. Do not claim P0 complete if essential identity/authority/schema contracts remain unsettled.
