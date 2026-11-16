---
type: Plan
status: complete (P0–P8 and P7a delivered, verified and committed locally; no push or merge)
created: 2026-11-15
author: James Dixson
epic: pim-pan
execution: fresh-acpx-sessions
baseline: 46dddcc
---

# Native EDN graph documents and application runtime

## Resume here

**Commit receipt:** the operator authorized committing the completed work. PIM implementation: `189d39f` on `main`. Momotron implementation: `296cc44` on branch `pim-edn-p7`, in `/Users/james/workspace/dixson3/momotron-pim-edn-p7`. Neither was pushed, and Momotron was not merged to main. The local `.pi/` scheduler metadata is excluded. The receipt supersedes the uncommitted-source statements in the historical phase account and evidence below.

**Historical phase account (2026-11-15):** P0 / pim-pan.1 is **complete**: [contracts.md](contracts.md), [parser-selection.md](parser-selection.md), [fixture-matrix.md](fixture-matrix.md), [fixtures/](fixtures/), [probes/](probes/); verified in [evidence/P0.md](evidence/P0.md). No production source has changed. **P1 / pim-pan.2 is complete** (reader, CST, compiler and diagnostics in an uncommitted `crates/pim-document`; 73 tests; independently reviewed; [evidence/P1.md](evidence/P1.md)). **P2 / pim-pan.3 is complete** (in-memory `instantiate` in `pim-app::document`, `Opened::Memory`; 222 tests; reviewed; [evidence/P2.md](evidence/P2.md)). **P3 / pim-pan.4 is complete**: the first useful milestone. It adds instance `.edn` documents, document-mode operations with locking, a three-way `update`, source `edit` and the `pim doc` CLI; 251 tests; reviewed ([evidence/P3.md](evidence/P3.md)). B-1 was resolved by storing lineage in the journal on the `_config` binding node (see contracts.md amendments). **P4 / pim-pan.5 is complete**: verbatim SQLite freeze/restore, a write transaction, `pim doc freeze|restore|--frozen`, and Git parity. 461 tests; H0 `all` passes; reviewed ([evidence/P4.md](evidence/P4.md)). B-10 was fixed with serde_json `float_roundtrip`. **P5 / pim-pan.6 is complete**: EDN `:app-definition` compiles to canonical AppSpec TOML (B-4 Option A; B-3 option (c)); 493 tests; reviewed ([evidence/P5.md](evidence/P5.md)). **P6 / pim-pan.7 needs an operator decision** (B-5 execution profile, B-6 process AppSpec). No profile is accepted: #25, #37, #38 and #40 are open. The controller split out **P7a / pim-pan.10** (Node/Python binding exposure of the document API), which is independent of that decision, and completed it: 523 Rust and 30 Python tests; CLI/Node/Python doc parity PASS; reviewed ([evidence/P7a.md](evidence/P7a.md)). The operator accepted the bounded profile in [decisions-P6.md](decisions-P6.md) (1 = yes, 2 = A; this slice only). **P6 / pim-pan.7 is complete**: a shipped `process` app, bounded acyclic exclusive-gateway execution in `pim-app`, pinned run definitions and guarded run state. 569 Rust and 32 Python tests; independently reviewed ([evidence/P6.md](evidence/P6.md)). **P7 / pim-pan.8 is complete**: an optional PIM backend for Momotron that uses the native binding, in the uncommitted worktree `momotron-pim-edn-p7`. It passes 452 Momotron tests, 58 of them PIM-backed, with parity and resume, and was independently reviewed over four rounds ([evidence/P7.md](evidence/P7.md)). **P8 / pim-pan.9 is complete**: integrated qualification, a final integrated review (acceptance met), `docs/pim-edn/`, and an overview tab labelled as implemented in the reviewed working tree and not yet committed ([evidence/P8.md](evidence/P8.md)). **The plan and the epic are complete.** C8.6 canonical definition export (`pim doc format`) was delivered by a 2026-11-15 correction, after P8 was reopened for it (see evidence/P8.md). All PIM source and the Momotron worktree `momotron-pim-edn-p7` remain **uncommitted** for operator review; committing, merging and pushing are operator decisions. Production source and tests accumulate uncommitted in the working tree for operator review. Only plan bookkeeping is committed. Decision state (contracts.md §B and its Amendments):

- **Resolved by the controller** as ordinary choices: B-1 (lineage stored in the journal), B-3 (option c), B-4 (Option A) and B-10 (`float_roundtrip` defect fix; the #27 owner should be informed).
- **Accepted by the operator:** B-5 and B-6 (bounded P6 slice).
- **Still open:** B-2 (depends on #28) and B-8. B-7 is resolved as the native binding (P7). B-9 is resolved as retain (no TOML/YAML removal in this plan).

Original context: the operator requested this plan after choosing **Lispy EDN declarations** as PIM's native textual representation, with execution through fresh acpx sessions. [log.md](log.md) holds continuation evidence.

This is a standalone execution plan, not a generated or formally approved yf-plan artifact. The installed and repository yf-plan skill/manager could not be located during planning. Do not fabricate its approval, pour, or landing receipts. Beads is the work/status authority; this document defines scope and acceptance, not a second checkbox worklist. The local epic is `pim-pan`, with phase children listed below. No upstream issue was created in this planning turn; retain one coarse upstream tracker when execution intake establishes it, and link related existing issues without treating them as this plan's implementation authority.

Planning and committing this plan are authorized. The operator will initiate execution after compaction. That later direction authorizes bounded implementation; it does not automatically authorize publication, cross-repository landing, or declaring proposed ADR changes accepted. Use the existing session's authority rather than asking for the same approval again.

## Outcome and decisions carried forward

PIM should load an `.edn` document into its existing in-memory runtime, perform application-specific operations, and save or freeze the resulting instance without losing identity, provenance, or execution state. Momotron should use the same language for epic/issue plans and process definitions with explicitly supported BPMN equivalents.

The selected authoring style is declarations such as `(issue research {...})` and `(depends-on decide research {...})`. Re-encoding YAML as a large EDN map is not the goal. Maps and vectors remain useful for property payloads inside declarations.

Decisions from the conversation:

- Use EDN-compliant files and a small declarative vocabulary. The operator explicitly accepts `.edn`; use it as the default extension. A `.pim` extension may be an optional alias, not a separate format. Determine document semantics from the declared envelope/schema, not the filename. Parenthesized forms are data, not function calls. No Lisp interpreter, eval loop, macros, or implicit host execution.
- Reuse PIM's Rust graph, application, mutation, and journal infrastructure. Do not create an independent Python/TypeScript scheduler or lifecycle engine.
- Nodes and edges both carry properties; nested parameters, executor settings, checks and argument arrays must survive.
- Readiness and valid mutations belong to the app's semantics. Dependency readiness and process activation are different operations over related graph structures.
- Distinguish definitions from instances. Distinguish a process definition, run, occurrence/visit, and execution attempt.
- Make the PIM EDN vocabulary the intended common authoring/export representation for app definitions and namespace graphs. Stage replacement of TOML/YAML; syntax alone does not implement AppSpec v2 or the process engine.
- Iotas are event records, not a storage backend. SQLite persists iotas. Freezing an existing instance preserves the history and identities required to resume it, rather than recreating a graph with new creation-derived IDs.
- Backward compatibility and forward migration are not required in this architecture phase. Preserve real data, current-format safety, identity/provenance, and reloadable semantic regression oracles.

## Verified baseline and sources

Planning baseline: `main` at `46dddcc` (AppSpec use-case overview and proposed YAML sketches). Recheck the actual checkout before execution; do not reset a newer tree to this commit.

| Evidence | Implication |
| --- | --- |
| `crates/pim-core/src/journal.rs`: `Journal`, `MemoryJournal` | In-memory event storage already exists; append contract is per namespace. |
| `crates/pim-core/src/store.rs`: `Store::apply`, `predict_create_ids`, `with_appspec` | Mutations validate against a scratch projection and append through the journal. ID prediction requires no intervening write. This is not proof of cross-process serialization or a multi-namespace transaction. |
| `crates/pim-core/src/model.rs`: `Edge`, `Iota`, canonical encoding | Nodes/edges have identity and properties; canonical creation events determine IDs. Source aliases are not runtime IDs. |
| `crates/pim-core/src/appspec.rs`, `appspec/readiness.rs`, `appspec/commands.rs` | Existing AppSpec parsing, validation, readiness and command facilities are starting points, not a complete BPMN interpreter. |
| `crates/pim-formula/src/model.rs`, `pour.rs` | Existing formula lowering is a reference for using public mutations. Do not inherit its narrower dependency-only representation as the new language's full model. |
| `crates/pim-sqlite/src/lib.rs`, `crates/pim-git/` | Durable journals/replay and existing safety boundaries must be exercised, not inferred from memory tests. |
| `crates/pim-py/`, `crates/pim-node/`, `crates/pim-cli/` | Existing consumer surfaces; extend shared semantics rather than independently implementing them. |
| `docs/adr/0001-journal-is-truth.md` | Journal authority remains accepted. A projection-only export is not an exact instance backup. |
| `docs/adr/0003-open-kind-and-appspec.md`, `0004-first-class-edges.md`, `0007-appspec-rule-layer.md`, `0011-dsl-and-ontology-verdicts.md`, `0013-external-references-and-resolution-boundary.md` | Reconcile format and semantics against current accepted contracts; ADR 0011 excludes Lisp-as-execution-model. |
| `docs/proposals/appspec-as-graph-journal-write-view-read.md`; `pim-gmi`, GitHub #50 | Draft AppSpec v2: admission/views/commands/surface and graph-stored app definitions. It is not accepted or implemented merely because the new format can express it. |
| `docs/plans/plan-010-james-dixson-be6339/roadmap.md` and `execution-order.md` | Existing H0/H1/H2/H3/H4 ownership, process contracts, and real-backend regression obligations. Revalidate delivery status rather than assuming all listed gaps remain open. |
| `docs/overview/appspec-use-cases/`, `docs/overview/appspec-yaml/` | Existing proposals and explanatory examples; preserve their implemented/proposed distinction when replacing format examples. |

Momotron is a separate repository at `~/workspace/dixson3/momotron`. Read its current `AGENTS.md` before modifying it. Concrete initial oracles:

- `skills/momotron/processes/research/examples/plan-with-research.yaml`: epics, process invocation with nested params, dependent issue, executor map, checks with argv arrays, verification criteria.
- `skills/momotron/processes/research/process.yaml`: start/end events, tasks, an outcome gateway, nested settings, outputs and checks.
- `skills/momotron/scripts/momotron_lib/schema.py`: actual admitted structures.
- `skills/momotron/scripts/momotron_lib/runner.py`: separate graph and run state, `ready_nodes`, settlement and gateway handling.

## Proposed language shape

These examples convey the intended authoring experience. P0 must settle exact grammar, application names, property/label mapping, reference scope, and direction before they become conformance fixtures.

EDN has no universal schema-declaration convention. Its namespaced tagged literals provide an extension mechanism, not a schema validator. Default to an ordinary list envelope such as `(pim {:format :pim/document :version 1 :role :definition} ...)`, retaining generic-reader compatibility and the requested Lispy shape. P0 must specify how app/schema identity, revision/hash and required vocabulary are declared and resolved. Tags such as `#pim/document` are an alternative to evaluate, not a requirement to register custom reader handlers. Missing/unknown formats, versions or schemas must fail clearly; file extensions never override the declaration. Generic EDN linting still checks syntax; PIM supplies schema and semantic validation. If tools do not recognize `.pim`, `.edn` remains the interoperable default.

```clojure
(pim {:format :pim/document :version 1 :role :definition}
  (namespace storage-plan {:app issues}
    (epic choose-engine {:title "Choose a storage engine"})
    (issue research {:title "Research engines" :status :open})
    (issue decide {:title "Write the decision" :status :open})
    (contains membership-1 choose-engine research)
    (contains membership-2 choose-engine decide)
    (depends-on decision-input decide research
      {:reason "Decision must cite the research"})))
```

```clojure
(pim {:format :pim/document :version 1 :role :definition}
  (namespace research-process {:app processes}
    (process research
      (start begin)
      (task retrieve {:executor {:kind :agent :role "retriever"}})
      (exclusive-gateway sufficient)
      (task refine)
      (task package)
      (end finished)
      (sequence-flow f1 begin retrieve)
      (sequence-flow f2 retrieve sufficient)
      (sequence-flow f3 sufficient package {:outcome :accept})
      (sequence-flow f4 sufficient refine {:outcome :refine})
      (sequence-flow f5 refine package)
      (sequence-flow f6 package finished))))
```

Prefer named edge declarations in the first profile: source-level identity matters for editing/removal and parallel edges. Generic `node` and `edge` declarations must remain available for round-trip coverage beyond convenient app-specific forms. Decide explicitly whether nested process syntax is scope, containment, or both; do not infer ownership/deletion from visual nesting.

## Contracts to settle in P0

Record answers in `contracts.md`, with accepted/proposed status and source references. Ordinary implementation choices can be resolved by the executing session; changes to accepted semantics need an explicit ADR disposition.

| Concern | Required decision and default direction |
| --- | --- |
| EDN profile | One document envelope, version and role; symbols for declaration names/references; keywords for vocabulary; nested maps/vectors for properties. Reject unsupported EDN constructs with source diagnostics. Specify nil, numeric ranges/precision, keyword-to-property conversion, duplicate keys, tags, sets, characters, discard forms, escaping and multiline strings. Never silently coerce or truncate. |
| Parser/source model | Probe existing Rust EDN implementations for compliance, maintenance/license, error locations and comment retention. Choose a parser plus lossless source representation, or document a minimal wrapper. A generic S-expression reader alone is not necessarily EDN-compliant. |
| Vocabulary | Define generic forms and bounded app aliases. Unknown forms, bad arity, unknown props where constrained, and unresolved/ambiguous references must fail clearly. App command forms are data and cannot execute just by loading. |
| Identity | Persist source-alias to runtime-ID mappings. Distinguish source/semantic hashes, app identity/version and birth-event IDs. Parallel edges remain distinct; changing properties does not recreate an entity. |
| Roles | Separate definition, app-definition, and instance documents explicitly. Specify instantiate, resume, edit/update and export behavior. Re-importing a definition must not silently duplicate or overwrite an existing instance. |
| App resolution | Pin the app version/hash and bindings used for interpretation. Decide inline versus referenced app definitions and dependency closure. Unresolved/missing app dependencies must be reported; no network fetch merely from loading a file. |
| Authority | A definition is authoritative for authoring; an instance journal is authoritative for runtime facts. Derived graph displays are rebuildable. Decide a single EDN instance envelope or a declared bundle of `.edn` documents, with an atomic commit boundary; do not hide an authoritative JSON sidecar. |
| Editing | Define which authored fields can change during a run and which require a new definition revision. Invalid partial updates leave file, clock, projection and journal unchanged. Preserve comments/layout for localized edits; provide an explicit canonical export mode. |
| Transactions | Document single-namespace limits, config/data admission ordering, and whether a document can span namespaces. Stage and publish atomically or explicitly restrict the first profile; do not advertise whole-document atomicity by looping over namespace applies. |
| Concurrent operations | Revision/read-frontier checks plus exclusive writer ownership for claim/read-modify-write. Lock scope covers validation through durable replacement. Temp-file replacement alone is not concurrency control; separate Store handles need backend coordination. |
| History/restore | Export the complete supported event/config closure. Validate event encoding, identity and clock continuity through an explicit restore path; never replay old events as new live mutations. Define duplicate restore, conflicting restore, incomplete closure and partial-file refusal. |
| Process scope | State the supported BPMN profile and unsupported register. Dependency cycles and sequence-flow cycles have different meanings. Do not claim full BPMN conformance or implement a token model solely from this document. |
| Format transition | PIM EDN is the target native authoring format; `.edn` is the default extension and `.pim` may be an alias. Schema/vocabulary resolution is content-declared. JSON API envelopes and canonical internal event encoding need not change. List TOML/YAML entry points to replace, retain temporarily or remove after qualification; historical evidence remains unchanged. |

## Phase graph and work ownership

| Phase | Bead | Depends on | Deliverable |
| --- | --- | --- | --- |
| P0 | pim-pan.1 | — | Language/runtime contract and ADR compatibility decisions |
| P1 | pim-pan.2 | P0 | EDN reader, source model, compiler and diagnostics |
| P2 | pim-pan.3 | P1 | In-memory definition loading through existing PIM APIs |
| P3 | pim-pan.4 | P2 | Issue-plan operations and safe document-mode continuation |
| P4 | pim-pan.5 | P3 | Exact instance freeze/resume and backend parity |
| P5 | pim-pan.6 | P2 | App-definition representation and vocabulary resolution |
| P6 | pim-pan.7 | P3, P5 | Bounded process execution profile |
| P7 | pim-pan.8 | P4, P6 | Momotron adapter and behavioral parity |
| P8 | pim-pan.9 | P4, P5, P7, P7a | Integration qualification, documentation and format transition |
| P7a | pim-pan.10 | P5 (blocks P7, P8) | Split by controller: document API through Node/Python bindings |

Recommended first execution order is P0 → P1 → P2 → P3 → P4 → P5 → P6 → P7 → P8. The graph permits P5 earlier, but avoid concurrent writers to core/appspec files. Split a phase into additional beads when evidence requires it; record the dependency change here and in the log. Do not create duplicate owners for existing architecture investigations.

### P0 — Pin the language and runtime contracts

Read the evidence map and current relevant ADRs. Capture current core/app capabilities and known failures. Inventory Momotron plan/process fields and actual execution behavior. Resolve the contract table above, with a narrow first executable slice and a separate process profile. Map impacts to #9/#25/#28/#37/#38/#50 and current local beads; do not require closing every coarse investigation before using an accepted slice.

Deliver `contracts.md`, a format/version sketch, parser selection evidence, and a fixture/acceptance matrix. Reconcile journal authority and the deferred DSL verdict explicitly: declarative compilation is intended; new execution/rule semantics are separate decisions. Decide how the broader admission/views/commands/surface proposal affects this slice without silently accepting the whole proposal.

Acceptance: a fresh session can implement P1/P2 without inventing identity, role, atomicity or app-resolution semantics. At least one complete issue-plan example and one process-definition example have unambiguous lowering and expected results. P0 is contract work, not permission to introduce an unreviewed process engine.

### P1 — Parse and compile the document language

Prefer a focused Rust module/crate (candidate `crates/pim-document/`; final location decided in P0) shared by CLI and bindings. Separate source syntax, typed declarations, resolved graph input, and runtime mutation lowering. Retain source spans and enough trivia for localized edits. Reader extensions must not evaluate code.

Cover explicit edge aliases, nested values, namespace qualification, forward references, generic forms and app-specific forms. Produce deterministic diagnostics including file, line/column, alias and violated rule. Keep semantic canonicalization separate from formatting and runtime ID generation.

Acceptance: valid fixtures parse; malformed/unsupported input fails deterministically; duplicates and bad references are rejected; formatting-only changes preserve semantic equality; no-op read/write preserves source; nested payloads survive parse/print/parse. Test oversized/deep malformed input sufficiently to avoid panic/unbounded recursion. Do not build an unrelated general-purpose language framework.

### P2 — Load into the existing in-memory runtime

Use `Store<MemoryJournal>` and existing application/mutation APIs. Resolve complete declarations before committing, retaining stable source bindings. Use predicted IDs only within their supported no-intervening-write boundary. Readiness/labels/edge semantics must match the selected app, not assumptions embedded in syntax.

Stage complete loads or enforce the P0 single-namespace boundary. Preserve app stamps and configuration closure. Distinguish instantiate from resume/update in the public API even if only instantiate is delivered initially.

Acceptance: the sample epic/issues and property-bearing edges appear correctly through public queries; rejection leaves zero partial changes; source aliases resolve to the correct runtime identities; equivalent old-format and PIM EDN input produce equivalent app behavior without requiring equal birth IDs for independent instantiations. Repeat-load behavior is explicit and tested.

### P3 — Operate on an issue plan and continue safely

Expose a bounded validate/inspect/ready/claim/complete/edit surface through existing app dispatch and the CLI. Exact command names belong in P0; examples in this plan are not shipped CLI promises. Implement the instance EDN representation needed for close/reopen continuation, including history and alias mapping. Keep the authored definition stable unless a user explicitly edits it.

A mutation checks the current document revision and app rules, updates the journal, and commits the instance atomically under writer ownership. A failed operation must not partly rewrite source. Prefer deterministic small patches for existing property/status declarations, with canonical export as an explicit alternative.

Acceptance: load → ready(research) → claim → complete → ready(decide) → save → close → reopen resumes the same instance with unchanged IDs and history. Blocked/illegal transitions fail; two stale claimers cannot both succeed; stale source edits, invalid batch edits and interrupted writes do not corrupt the last committed document. No subprocess or agent launches from parse/import.

### P4 — Freeze and resume using durable journals

Persist the supported instance's original iotas, app/binding closure, aliases and continuation metadata into SQLite, then reopen and resume through the same operations. Do not regenerate creation events from final node snapshots. Specify restore into empty versus already-populated destinations and refuse unsupported conflicts. Audit production safe-open rules before constructing a backend.

Exercise current Git journal/replay as a parity consumer where the change touches shared serialization; do not require a new Git document-store feature unless scoped separately. Define crash boundaries and restore validation without weakening existing strict decoders or canonical event identity rules.

Acceptance: memory instance → SQLite → reopened instance → `.edn` export/reload preserves exact supported iotas, IDs, actors, references, app binding and readiness, with valid subsequent clock/replica behavior. Test duplicate restore, missing dependency/config closure, corrupted/unknown fields, partial import refusal, and preservation of an existing destination on error. A reusable definition export is explicitly different from an instance export.

### P5 — App definitions and vocabulary

Support EDN authoring of the selected existing AppSpec capabilities first. Application forms resolve to generic graph/mutation semantics; arbitrary new code is not admitted by a form name. Pin app revisions and serialize the app configuration required to reload a namespace.

Coordinate with `pim-gmi` / #50 and the draft AppSpec-as-graph proposal. Record whether this slice is only a new serialization of the existing AppSpec or includes an accepted graph-stored configuration contract. Admission/views/commands/surface, `_schema` bootstrap, canonical app graph hashing and a new rule evaluator must each retain explicit status; format work is not blanket approval to implement them.

Acceptance: PIM EDN and the retained TOML AppSpec fixture yield equivalent supported validation, commands and ready work. An instance reopens with the pinned app semantics. Unknown forms, unresolved app bindings and unsupported rules refuse instead of silently falling back. App-definition export retains all supported fields and identifies any nonrepresentable capability.

### P6 — Process definitions and execution instances

Use the accepted profile contract, consulting existing #37/#38/#40 owners. Initial candidate coverage is start/end events, tasks, exclusive routing, and the Momotron research example. Add parallel split/join, loops, timers, boundary events, compensation or messages only when their accepted semantics and evidence exist; list all unsupported constructs explicitly.

Implement definition/run/occurrence/attempt identities and transitions through the application/runtime layer. Process activation determines actionable work; Momotron remains the external executor. Track routing and results against the correct occurrence so retries or separate runs cannot overwrite one another. Preserve conditional atomicity and correlation requirements from the applicable contracts.

Acceptance: instantiate two runs from one definition with distinct execution identities; route accept/refine correctly and suppress the unselected branch; close/reopen mid-run and continue; capture failed/retried work without erasing prior attempts. Unsupported BPMN behavior receives an explicit diagnostic. If loop/join semantics are accepted in scope, include repeated-occurrence and synchronization tests; otherwise refusal is part of the profile, not an implied capability.

### P7 — Momotron integration

Work in the Momotron repository only after reading its instructions and establishing an isolated execution checkout. Extend the PIM Python binding or a deliberate JSON CLI adapter; select one semantic ownership path. Prefer reuse of the existing native binding for in-memory operations. A Python EDN reader is acceptable for editor tooling, not a second implementation of graph/app semantics.

Convert the two cited YAML examples into `.edn` fixtures, retaining originals as regression evidence. Map every relevant field: epics, dependencies, process invocation/parameters, executor, descriptions, checks/argv, outputs, rework and criteria. Preserve readiness, route decisions, artifacts and resume behavior. Keep agent/command execution in Momotron and report completion through PIM's application interface.

Acceptance: representative plan and process runs match current supported behavior; equivalent work becomes ready; process invocation and cross-run provenance remain distinguishable; binding/CLI error envelopes are usable; old YAML support is removed only according to the recorded transition decision. Any existing behavior that the selected process profile cannot represent is a recorded gap, not silently dropped data.

### P8 — Qualification and documentation

Run focused new tests and affected existing core, AppSpec, formula, CLI, Python/Node binding and Momotron suites. Run the applicable real-backend H0 checks using owned disposable state; preserve pre-existing expected failures and frozen evidence, and prove the intended tests actually executed. Re-run required checks on the exact integration tree before claiming delivery.

Review the implementation independently for identity/provenance loss, incorrect dependency direction, duplicate import, partial multi-namespace writes, stale claims, source corruption, and process-state conflation. Update `docs/overview/` with implemented versus proposed capabilities and a source map; record a no-change rationale at any earlier milestone that does not change user-visible explanation. New diagrams use Archify if needed; this plan requires no diagram artifact.

Publish language reference, command/binding examples, supported BPMN profile, document roles, freeze/resume semantics and format transition table. Remove/replace obsolete TOML/YAML production entry points only where parity is proven and scope is approved; retain historical evidence. No real beads/store migration or deletion is part of this plan.

Acceptance: one fresh-session walkthrough can author, validate, instantiate, operate, freeze, reopen and continue an issue plan and the supported process example; all material gaps are explicit. Close delivered beads only with evidence. Merge/push and cross-repository release remain subject to the operator's execution-session authority.

## Session execution and evidence protocol

Use one fresh acpx worker session for one bounded phase (or an explicitly split child bead). Carry context through repository artifacts, not conversation memory. The operator requires an **Opus 5.5 plan-controller launched through acpx**, which launches **Opus 5.5 workers through acpx** and actively supervises their turns synchronously. The interactive coordinator checks the controller asynchronously. The controller owns task selection and plan bookkeeping; workers must not race it on plan files or beads. Use isolated worktrees for concurrent implementation. Verify actual diffs and tests after a worker returns.

For every phase, record the baseline/revision, bead, worktree, files changed, decisions, actual test commands/results, residual gaps and next bead in `evidence/Pn.md` and a concise log entry. Commit plan/log/evidence bookkeeping as it changes. Do not turn this instruction into automatic source-code merge or push authority. When a worker cannot write primary-side bookkeeping, return the exact update for the coordinator to commit before the next session.

P0 controller launch (the named controller session was freshly created on 2026-11-15):

```sh
acpx --cwd /Users/james/workspace/dixson3/pim --model opus claude prompt \
  --session pim-edn-plan-controller \
  --file /Users/james/workspace/dixson3/pim/docs/plans/edn-native-pim/controller-prompt.md
```

The adapter advertises `opus` as **Opus 5.5**. Verify that mapping and selected model in session metadata before prompting the controller or a worker; no fallback to Astra/Codex or another model. The literal `opus-5-5` is not an accepted adapter ID. For a future controller, create a fresh named session with `--model opus claude sessions new --name <name>` before prompting it. [controller-prompt.md](controller-prompt.md) defines ownership and synchronous worker supervision; [session-prompt.md](session-prompt.md) supplies the substantive P0 worker brief. The interactive coordinator starts the controller detached and checks progress asynchronously. Existing permission policy applies; do not add `--approve-all` merely to suppress a policy failure.

For later phases, prepare a phase-specific worker prompt with the current bead, dependencies, contracts, evidence and authorized scope. Do not reuse the P0 prompt unchanged. If a phase spans multiple turns, use that worker's named persistent session deliberately; a new phase receives a fresh session and self-contained handoff. Keep execution logs outside tracked source unless they are selected evidence; avoid secrets in artifacts.

## Completion boundary

The first useful milestone is P3: a human-authored Lispy plan can be loaded, queried and updated, then reopened as the same instance. P4 adds durable backend freezing. P5/P6 establish app-definition and process scope; P7 demonstrates Momotron consumption. Full completion is P8, with all promised capabilities supported by evidence and unsupported behavior documented.

This plan does not promise full BPMN, arbitrary embedded code, a new query engine, or automatic execution of tasks merely because they appear in a graph. It redirects authoring and interchange toward the PIM EDN vocabulary while preserving PIM's journal and application boundaries.
