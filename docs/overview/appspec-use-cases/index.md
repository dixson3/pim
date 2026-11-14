---
title: "Qualifying AppSpec across four applications"
author: James Dixson
date: 2026-11-07
---

# Qualifying AppSpec across four applications

**Design proposal, not an implemented AppSpec schema or a BPMN/OWL conformance claim.** This qualification extends [AppSpec v2 / issue #50](https://github.com/dixson3/pim/issues/50) and the [YAML introduction](../appspec-yaml/index.md). It uses the existing [architecture roadmap](../../plans/plan-010-james-dixson-be6339/roadmap.md); it does not approve implementation or amend an ADR. The three downloadable YAML sketches are deliberately non-loadable proposals.

The proposed **journal for accepted writes, graph for derived reads** split works for a beads work-alike, a bounded process executor, an ontology/knowledge tracker, and a guidance system. The qualification is conditional: the graph must identify the history and definitions it represents; commands must validate against that same history; external actions must have a durable handoff. A graph query that says something is ready is not itself a claim, a reservation, or an execution grant.

The investigation finds additional **execution and evaluator contracts**, but does not yet establish a need for a BPMN-specific core journal operation. Most application facts can use existing node/property/edge operations. Calling their serialization “ordinary ops” does not supply atomicity, unique consumption, lease fencing, or replay-safe external effects.

## 1. Shared contract: write history, derive answers

![Journal, graph hydration, admission, queries and external effects with explicit consistency boundaries.](diagrams/journal.svg "The proposed execution boundary; all durable domain changes return through admission.")

[Open full-size diagram](diagrams/journal.svg) · [Mermaid source](diagrams/journal.mmd)

A write command resolves a pinned app definition, binds typed arguments, reads at frontier **H**, expands an operation batch, and checks admission over the pre-state and proposed post-state. The durable commit must either append the complete batch conditional on H, or refuse/retry without a partial write. After success, the response carries the committed frontier; a subsequent query may request at least that frontier. A cache whose frontier is older cannot silently validate a current write.

H is an opaque consistency token, not necessarily one integer: a merged replica journal can require a set of heads or an equivalent causal frontier. Per-store serialization prevents competing writes at one authority; it does not give disconnected replicas global uniqueness. Exclusive process advancement and reservations require a designated authority, a coordination protocol, or explicit rejection of offline execution. A deterministic merge winner cannot undo an action already executed twice.

Hydration has two stages: fold journal operations into the base graph, then evaluate application rules into derived relations. Neither stage performs shell commands, network requests, implicit foreign-store resolution, or journal writes. An inferred fact is disposable; an explicit decision to accept that fact is a new journaled command with evidence. A local checkpoint is usable only when its history frontier, app hash, evaluator version and projection parameters match. Otherwise rebuild it.

### Four responsibilities, with rules in two places

| Responsibility | Input and result | Required boundary |
| :-- | :-- | :-- |
| Admission | Proposed batch + pre/post graph → accept or refusal reasons | Enforce on every applicable mutation path, including library/generic writes, not just a named CLI command. |
| Views and queries | Base facts + pinned rules + explicit parameters → rows, explanations and completeness | Pure, deterministic derivation; reads never advance a process or silently repair data. |
| Rules | Admission predicates and view derivations share typed relations | Distinguish “refuse this change” from “report this condition”; a rule is not automatically both. |
| Commands | Arguments + consistent read set → bounded batch or query | Typed binding, atomic expansion, retry identity, authority checks and explicit effects. |
| Surface | CLI/API input and output mapping | No private lifecycle, scheduler truth, ID allocation database, or policy engine. |

The four AppSpec sections remain `admission`, `views`, `commands`, and `surface`; **rules are not a fifth peer section**. Pure predicates can be shared, but their enforcement role is explicit. For example, reject an unsupported transition locally; report a dependency cycle imported by merge instead of making all history unreadable.

### Readiness, availability and authority

Use separate result fields, not one universal boolean. For each predicate, distinguish `yes`, `no`, and `unknown`, with reason/evidence references. `unknown` includes an unreadable prerequisite, unavailable app definition, incomplete projection or unsupported evaluator capability. Negation-as-failure is sound only over a declared complete relation at the chosen frontier. Do not infer “unblocked” merely because permission filtering hid the blocker.

| Question | Meaning | Example |
| :-- | :-- | :-- |
| Readiness | Does the app's semantic prerequisite predicate hold? | Both branches of this particular process occurrence completed. |
| Availability | Are the required records, inputs and execution resources usable in the stated scope? | The graph is complete, the artifact exists, and a worker slot is unreserved. |
| Authority | May this actor perform this operation under the applicable policy? | The reviewer is entitled to approve this run. |
| Claimability | Can a conditional commit reserve the work now? | An eligible actor wins a compare-and-append claim. |

For work execution, `dispatchable = ready AND available AND authorized AND unclaimed`, evaluated conservatively when any input is unknown. This is still an advisory read until the claim commits. For a claim in a knowledge app, “ready” may mean ready for review; for guidance, relevance and applicability are better query names. Do not force all apps through task readiness.

Query results should carry `{frontier, app_hash, evaluator, parameters, completeness, rows, explanations}`. Private data may require opaque “unavailable prerequisite” reasons rather than disclosure of inaccessible IDs. Time-sensitive queries take explicit `as_of`; a durable transition based on time records its observation. Replay must not substitute the machine's current clock.

### Qualification of the primitive set

| Candidate contract | Why needed | Placement and recommendation |
| :-- | :-- | :-- |
| Typed values, cardinality and scoped predicates | Confidence ranges, required scope, one run binding, typed arguments | Extend admission declarations; cannot be supplied by a display adapter. |
| Pre-state, post-state and transition context | Acceptance guards, supersession, simultaneous token consumption/creation | Generic admission interface. Specify per-op versus whole-batch constraints. |
| Atomic conditional batch + command deduplication | Retried create/claim/advance must not duplicate facts or consume twice | Generic command/store contract; journal encoding remains undecided. |
| Pinned read frontier and app/evaluator identity | Rebuild, stale-cache detection, repeatable decisions and cross-app checks | Generic projection/query contract. Foreign snapshots require explicit provenance. |
| Finite recursion, stratified negation and typed aggregates | Dependency closure, superclass traversal, counts and best evidence | Evaluator capability profile with termination/resource limits and deterministic ordering. |
| SCC diagnostics and explanation support | Merged cycles, conflicting guidance, inferred classifications | Derived diagnostics; shared evaluators may implement SCC as a library relation. |
| Event identity, correlation and unique consumption | Timer/message duplicates and competing process transitions | Generic command semantics over app records, with an execution authority. |
| Claim/fence and durable effect intent/receipt | Host retry after a crash and stale workers | Shared execution protocol for apps needing effects; ordinary records alone are insufficient. |
| Explicit external observation | Availability, foreign completion, source fetch, time | Host adapter submits journaled evidence; never I/O in replay or rule evaluation. |
| Canonical document import and capability negotiation | Unknown rule features must not be silently ignored | `compile_document` plus versioned compiler/evaluator contracts; byte hash and semantic hash differ. |
| Explainable, versioned policy selection | Guidance priority, mapping disagreement, app-specific completion | App-level rules and persisted decision evidence, not global core truth. |

**Recommendation:** keep the journal operation vocabulary small, but replace “`compile_document` is the only additional primitive” with “it is the additional document compiler; command, consistency, evaluator and optional effect protocols still require contracts.” Do not add universal `BpmnAdvance`, `InferTruth`, or `ApplyGuidance` journal op variants on this evidence.

## 2. Beads work-alike

The compatibility target is [gastownhall/beads](https://github.com/gastownhall/beads). The existing [plan-007 consumer capture](../../plans/plan-007-james-dixson-fe4b4c/plan.md) and [#29](https://github.com/dixson3/pim/issues/29) define the starting conformance work; this chapter does not claim parity with every current upstream verb.

![Issue lifecycle, dependencies, claims and derived readiness.](diagrams/beads.svg "A work query is followed by an atomic claim; hiding or deleting a prerequisite does not prove completion.")

[Open full-size diagram](diagrams/beads.svg) · [Mermaid source](diagrams/beads.mmd)

An issue app owns issue types, priorities, statuses, dependency interpretation, parent roll-up and supported gate/formula behavior. The surface owns `bd`-like names, flags, short/dotted identifiers and JSON envelopes. The [existing beads YAML proposal](../../proposals/appspec-as-graph-journal-write-view-read.md#beads-emulator-app-beadsyaml) is the AppSpec starting point.

| AppSpec concern | Proposed qualification |
| :-- | :-- |
| Admission | Valid issue/edge kinds and transitions; no local blocking cycle; command-specific force-close policy; atomic ID and claim assignment. |
| Query | `ready`, `blocked`, `show`, `list`, `tree`, gate state and conflict diagnostics at an identified frontier. |
| Rules | `satisfied` belongs to the prerequisite's applicable app contract; issue dependency direction is dependent → prerequisite. Hidden/excluded does not mean satisfied. |
| Commands | `create`, `update`, `close`, `reopen`, `dep add/remove`, `claim`, `release`, formula pour and supported gate operations; compound writes are atomic. |
| Surface | Exact supported CLI/JSON subset, error codes, pagination/order and explicit unsupported verbs. |

A task A waiting for B remains blocked if B is hidden, excluded or tombstoned without an authorized dependency release. Closing B under its app's successful-completion contract may unblock A. An explicit edge removal can release the dependency without falsely recording B as successful. Completion, cancellation, deletion and release remain distinct.

Two workers can both read A as ready. Exactly one conditional claim should succeed at the execution authority. A second invocation with the same command key returns the original result; it does not create a second claim. After offline merge, conflicting claims are visible and execution is held pending resolution. Short-ID collisions also need a declared allocation/conflict policy; hashing a display string is not that policy.

**Primitive verdict:** existing domain records cover most work tracking. Gaps are generic transactional claim/deduplication semantics, scoped completeness and ID allocation, plus a declared formula/gate profile. Differential tests against a pinned `bd` release are still required; no live beads data should be used as a disposable fixture.

## 3. BPMN / process executor

[Proposed process AppSpec](specs/process.yaml). This is a candidate **P0 process profile**, not a complete BPMN implementation. Standards inventory and conformance remain owned by [#37](https://github.com/dixson3/pim/issues/37); core factoring by [#38](https://github.com/dixson3/pim/issues/38); execution by [#40](https://github.com/dixson3/pim/issues/40).

P0 proposes explicit start/end, work steps, exclusive choice, structured parallel split/join, correlated receive and observed timer events. Loops create new occurrences; retries create new attempts. Inclusive/event-based gateways, arbitrary unstructured joins, multi-instance activities, boundary-event interruption, compensation, transactions and full XML interchange are unsupported until individually specified. A loader must reject unsupported constructs, not flatten them into ordinary dependencies.

![Definition, run, activation, occurrence, attempt, event and host-effect identities.](diagrams/process.svg "A structured fork/join is scoped to one run and activation; effects cross an explicit host boundary.")

[Open full-size diagram](diagrams/process.svg) · [Mermaid source](diagrams/process.mmd)

### Identity and execution

Keep `definition_version`, `run`, `activation`, `occurrence`, `attempt`, `event`, and `effect_intent` distinct. An activation is a proposed identity for one traversal of a structured fork/join region; it prevents one iteration's completion from satisfying another iteration's join. This is a candidate factoring, not a selected universal token model. Token-node, edge-marking and event-fold alternatives still need comparison under #38.

The definition is immutable within a run; a later definition version cannot reinterpret that run silently. Sequence-flow cycles are valid for loops. Acyclicity is a policy of the issue dependency relation, not a global graph invariant.

| AppSpec concern | Proposed qualification |
| :-- | :-- |
| Admission | Validate definition profile, occurrence membership, correlation scope and allowed transitions; compare expected state; atomically consume an event/activation and produce successors. |
| Query | Enabled transitions, waiting reasons, active attempts, pending effects, run outcome and unresolved conflicts. |
| Rules | Join over the expected branch set for one activation; exclusive choice requires exactly one selected outcome or a defined default; missing inputs yield unknown. |
| Commands | Import definition, start run, observe event, advance, claim work, record result, cancel under a named policy and retry into a new attempt. |
| Surface | Process IDs and business inputs; no implicit shell evaluation of expressions or effect execution during a query. |

### Worked trace and crash boundary

Start run R from definition D7 with command key K1. Advancing occurrence O1 creates parallel activation A1 and child occurrences O2/O3 in one commit. O2 completes; the join stays waiting for O3. O3 completes; one conditional `advance` consumes A1's complete branch set and creates O4. A repeated K1 returns R; a repeated advance key returns the same O4. A later loop iteration uses A2 and fresh occurrences, so O2/O3 cannot satisfy its join.

For host work, `claim` creates an attempt and an effect intent with a stable idempotency key and fencing epoch. A dispatcher performs the action outside the journal and submits a receipt through admission. Replay only reconstructs intent and receipt. If the process crashes after the host action but before its receipt, retry with the same key where the host supports deduplication; otherwise enter an uncertain/reconciliation state. There is no general exactly-once guarantee across a local journal and an arbitrary external service. A fencing epoch is useful only if the receiver actually enforces it.

A timer observation records the relevant deadline, observed time and clock authority. A message records source identity and a correlation key scoped to the run/subscription. Competing consumers need an atomic reservation/consumption decision. A `now()` predicate or a cached `ready` row cannot perform either job.

Run completion is an explicit app predicate over expected scopes and terminal outcomes. An empty ready set can mean waiting, failed, unavailable or deadlocked; it does not mean success. Cancellation is a recorded policy decision; compensation would be new forward work, not graph restore.

**Primitive verdict:** the strongest new requirement is an optional durable execution protocol: conditional consumption/advancement, event correlation, command deduplication and effect intent/receipt handling. These can be modeled using ordinary records, but must be enforced by shared command/runtime contracts. A scheduler and host adapters remain outside pure graph hydration.

## 4. Ontology mapper / knowledge tracker

[Proposed knowledge AppSpec](specs/knowledge.yaml). The app extends the shipped provenance vocabulary with concepts, entities, assertion instances, mappings and review decisions. [ADR 0011](../../adr/0011-dsl-and-ontology-verdicts.md) currently keeps RDF/OWL/SHACL/SPARQL as an optional export; this proposal does not make OWL validation part of core admission or claim an implemented reasoner.

![Evidence-backed assertions and mappings feed a derived knowledge view and explicit review decisions.](diagrams/knowledge.svg "Assertions remain separate from derived classifications and explicit acceptance decisions.")

[Open full-size diagram](diagrams/knowledge.svg) · [Mermaid source](diagrams/knowledge.mmd)

An assertion instance has subject, predicate, object, source, assertion identity and provenance. A mapping says how one source vocabulary relates to another; it can be exact, narrower, broader or related without globally merging identities. Two independent assertions about the same triple retain separate evidence and confidence. Retraction changes current participation of the assertion; it does not erase its provenance.

| AppSpec concern | Proposed qualification |
| :-- | :-- |
| Admission | Typed references and confidence range; required source pointer; legal mapping relation; immutable assertion endpoints; explicit acceptance/retraction transitions. |
| Query | Asserted facts, inferred classifications, mapping candidates, conflicts, evidence trails and claims ready for review. |
| Rules | Bounded/finite superclass closure, declared inference profile, strongest support/refutation and source lineage; no closed-world negation over an open-world knowledge relation. |
| Commands | Observe source, assert, propose mapping, accept/reject mapping, retract assertion and record review decision. |
| Surface | Search and mapping review; optional RDF export; visible distinction between asserted, inferred, accepted and contested. |

A source may assert “Alice is an engineer”; a taxonomy may imply “engineer is a person”. The graph can derive “Alice is a person” with a derivation path. It must not append that inference as an independent observation. If another source contests the first assertion, retain both and derive the conflict. New refuting evidence should be admitted even when it challenges an accepted claim; expose `contested` as a view and require a new command to revise the recorded decision. Otherwise an acceptance guard can accidentally prohibit learning contrary evidence, a gap already identified in [ADR 0007](../../adr/0007-appspec-rule-layer.md).

Open-world semantics matter: no recorded `is_a(Alice, Engineer)` is not proof that Alice is not an engineer. Use explicit negative assertions where the profile supports them; use closed-world negation only for bounded administrative relations, such as “this review has no recorded decision.” An exact-match mapping is a reviewed correspondence, not permission to union arbitrary identifiers or infer full OWL equivalence.

Confidence aggregation is application policy, not probability theory supplied by `max`. The example chooses maximum direct support and refutation separately; repeated copies of one source must not inflate confidence. More advanced inference, source dependence and uncertainty require explicit profiles. Availability reports whether the required source observations and schema versions are present; fetches occur outside queries and their results are journaled.

**Primitive verdict:** typed values, assertion identity, provenance/explanations, profile-scoped recursion and deterministic aggregates are needed. No universal “truth” operation or mandatory OWL engine is justified. Knowledge cycles may be valid; disallow only the particular relation patterns the app contract forbids.

## 5. Guidance system

[Proposed guidance AppSpec](specs/guidance.yaml). The app records advice and binding policies with explicit scope, provenance, priority, validity and revision relationships. It answers “which guidance applies here, and why?” It should not pretend that finding a relevant instruction executes or enforces it.

![Context selects candidate guidance, reports conflicts and records a versioned decision.](diagrams/guidance.svg "Retrieval, policy resolution and authorized action are distinct steps.")

[Open full-size diagram](diagrams/guidance.svg) · [Mermaid source](diagrams/guidance.mmd)

| AppSpec concern | Proposed qualification |
| :-- | :-- |
| Admission | Require a typed scope and source; constrain policy class and validity interval; same-kind supersession; prevent supersession cycles within the declared revision relation. |
| Query | Applicable guidance for a supplied context/as-of time, precedence explanation, conflicts, stale decisions and supersession history. |
| Rules | Match explicit scope; compare declared authority/priority/specificity; retain incomparable conflicts; distinguish mandatory policy from recommendations. |
| Commands | Publish, propose replacement, supersede atomically, retire, evaluate and record decision/acknowledgement. |
| Surface | Show selected and conflicting guidance with sources; never treat arbitrary remembered text as trusted executable code. |

For a repository action, context might contain actor role, repository, operation, environment and `as_of`. Retrieve applicable published rules. A project-specific rule can outrank a general recommendation only if the declared policy permits that ordering. A mandatory deny cannot be defeated merely because a lower-authority allow is more specific or newer. Incomparable allow/deny rules produce `conflict`, not an arbitrary last-writer winner.

Publishing a replacement and marking the previous revision superseded must be one batch. Ordinary late-arriving replicas can still expose competing successors; derive ambiguity and require a resolving decision. The guidance text, scope, authority class and provenance need a pinned revision; a recorded acknowledgement references the exact selected revision set and evaluation context. Replaying it cannot silently re-evaluate against today's guidance.

An enforcement adapter consumes a versioned policy decision and independently checks actor capability at execution time. AppSpec enablement and guidance relevance do not confer access rights. Policy lookup is pure; any action returns to the command/admission path. Expiration is evaluated using the supplied `as_of`; auditable decisions preserve that parameter.

**Primitive verdict:** scope matching, ordered policy resolution, explicit conflicts, explainability and durable decision references are the main needs. Most are app rules. Generic command atomicity and version-pinned evaluation are shared with the other apps; no new core “guidance” operation is needed.

## 6. Proposed AppSpec notation and missing contracts

The three `.yaml` files preserve the four-section split. Their `proposal` header and `x-*` keys explicitly mark additions being qualified; they are not valid inputs to the current CLI. `x-contract` describes a command semantically rather than pretending a macro already compiles. Rule strings are pseudocode with named derived relations; they are not executable Datalog or a claim that all builtins exist.

A future compiler must resolve every relation and helper, type-check arguments and output bindings, reject unsafe negation and unsupported features, and bound graph expansion. It must define whether constraints are checked after each operation or only at the batch boundary: atomic guidance replacement can be valid as a whole while an intermediate state is invalid. Application invariants should normally inspect the proposed final state; operation integrity and transition checks still inspect each operation's pre-state. This distinction needs ADR review against the current scratch-projection batch behavior.

The proposed base relation catalog also needs to distinguish **current** from **historical** information. `op_at(node, time)` is ambiguous when a node has many operations. Use operation identity for journal events and explicit subject links; define `latest` with a total causal/tie-break order and scope, never wall-clock alone. Historical/as-of queries require history-aware projection or replay to a named frontier; a current graph alone cannot answer them.

Additional contracts required before import/execution include capability manifests, canonical hashes, reserved relation names, schema/app version binding, data types, null/missing/unknown distinctions, aggregate empty-set behavior, stable sort/pagination, query bounds, redacted diagnostics, and stale-result errors. Persisting a rule's text in `_config` does not make the evaluator portable across Rust, Cozo, RDF/SPARQL and other engines.

### ADR compatibility register

| Existing authority | Relationship to this proposal | Review needed |
| :-- | :-- | :-- |
| [ADR 0001](../../adr/0001-journal-is-truth.md) | Journal truth and rebuildable projections are preserved. | Conditional multiwriter batch commit and crash durability need concrete backend evidence; logical `Store::apply` batching is not proof of a distributed transaction. |
| [ADR 0003](../../adr/0003-open-kind-and-appspec.md), [ADR 0012](../../adr/0012-cli-surface-and-journal-bindings.md) | Declarative apps and surfaced commands are retained. | v2 graph definitions, YAML import, typed command macros and mandatory admission routing need amendment. |
| [ADR 0005](../../adr/0005-queries-in-rust-no-duckdb.md), [ADR 0007](../../adr/0007-appspec-rule-layer.md), [ADR 0011](../../adr/0011-dsl-and-ontology-verdicts.md) | Pure views fit journal truth. | Runtime text rules and a selectable evaluator are proposals that alter the current Rust/compiled-rule direction; do not imply acceptance. |
| [ADR 0009](../../adr/0009-gates-and-loops.md) | No effects on replay remains required. | Durable effect intents/receipts strengthen the current local callback model; compensation and full BPMN remain unsupported. |
| [ADR 0013](../../adr/0013-external-references-and-resolution-boundary.md) | References remain inert on replay. | Host-fetched snapshots need provenance, freshness and access contracts, without implicit network resolution. |
| [Plan-008](../../plans/plan-008-james-dixson-c340b7/plan.md), [plan-009](../../plans/plan-009-james-dixson-5e14fc/plan.md) | App completion, participation separation and no tombstone-only release are preserved. | Proposed readiness must follow accepted operator decisions, not reproduce known implementation defects as policy. |

## 7. Acceptance scenarios for real hydration

These are **specified tests, not executed results**. Each must run against real SQLite and Git adapters where the feature is supported, with incremental/reopened/rebuilt views compared at the same frontier, app hash and parameters. A refused or unsupported feature is not a passing implementation of it.

| Scenario | Expected oracle |
| :-- | :-- |
| Cache discarded | Rebuilt base and derived facts equal incremental facts; provenance survives. |
| Stale projection at H, journal at H+1 | Command refreshes/retries or refuses; it cannot commit using stale admission. |
| Crash during compound command | Reopen shows the entire committed batch or none; never a partial successor graph. |
| Two claims against the same frontier | One authority accepts one claim; the loser receives conflict; offline conflicts hold execution. |
| Same request retried after lost response | Same result identities; no duplicate run, event consumption, mapping or decision. |
| Merged dependency cycle | Hydration succeeds with explicit diagnostics; affected work is not dispatched. |
| Hidden/excluded/deleted prerequisite | No automatic successful completion or dependency release. |
| Missing foreign app or inaccessible prerequisite | Unknown/unavailable with appropriately redacted reasons; not ready by absence. |
| Parallel join with one unfinished branch | Join remains waiting even if no task is currently ready. |
| Loop iteration 2 | Iteration 1 receipts cannot satisfy iteration 2's branch membership. |
| Duplicate event or timer observation | One scoped consumption; no second successor occurrence. |
| Host success, crash before receipt | Retry via supported idempotency or explicit uncertain/reconcile state; replay executes zero effects. |
| Ontology support retracted | Derived classifications retract/recompute; historic assertions and decisions remain inspectable. |
| Contrary evidence after acceptance | Evidence is admitted; conflict/contested view changes without rewriting the old decision. |
| Two guidance rules are incomparable | Explicit conflict; no hidden last-writer policy selection. |
| Guidance replacement or expiry | New evaluation uses supplied version/time; historic decision retains its original selection. |
| Unsupported rule/BPMN capability | Import or execution refuses explicitly; no silent approximation. |

The next acceptance decision is about these contracts and the P0 boundary, not about choosing a graph database. After that, use the existing H0 corpus and scoped hydration sequence for one vertical slice per app. Benchmark projection rebuild and bounded query costs only after the semantic oracles are fixed.

## Sources and scope

This is a repository-grounded design qualification, reviewed on 2026-11-07. Issue history was read for [#50](https://github.com/dixson3/pim/issues/50), [#38](https://github.com/dixson3/pim/issues/38), [#25](https://github.com/dixson3/pim/issues/25), and [#8](https://github.com/dixson3/pim/issues/8), alongside the proposal, ADRs and roadmap linked above. No new standards study or upstream beads runtime comparison was performed. BPMN conformance, full OWL semantics, engine portability and crash/concurrency guarantees remain unverified implementation obligations.

The diagrams use Mermaid, selected from the requested Mermaid/Pikchr/d2 choices for its flow and sequence vocabulary. SVGs are pre-rendered local assets: no CDN or online renderer is needed. Each SVG has its own explicit background and foreground colors, so the host page's dark/light theme cannot make its text disappear. The HTML reader uses a pale off-white blog layout with dark text, while the SVG diagrams retain white backgrounds. Both stay light regardless of the system theme. Embedded JavaScript provides reading progress, chapter navigation and an expandable diagram viewer with zoom controls; full-size diagram links remain available without JavaScript.
