---
type: Design
okf_spec: OKF-PLAN
description: Frozen scenario IDs crossing lifecycle policy axes with domain, existence, role and scope conditions, with evidence layer, probe target, invalid combinations and uncovered gaps.
---
# Scenario matrix (plan-006, Issue 1.1)

This matrix **freezes** the investigation's coverage (risk R8). Scenario IDs are stable. Later
issues may add an `S-…` ID only together with a recorded reason in their evidence file, and may
never renumber one. Requirement IDs (`LC-`, `EI-`, `CM-`) and anchors `A1…A29` are defined in
[grounding.md](grounding.md). Commit: `e0d3abc`.

## 1. Axes

**Policy axes (P):** P1 default list/search · P2 explicit-ID inspection · P3 normal traversal ·
P4 historical traversal · P5 readiness candidacy · P6 dependency satisfaction · P7 mutation
permission · P8 audit access.

**Conditions:**

- **Domain state:** task/epic open, in_progress, blocked, deferred, closed; gate open,
  closed/resolved; rule/guidance active, superseded, retired; claim proposed, contested,
  accepted, retracted; source and evidence open, closed.
- **Participation/existence (X):** X0 normal · X1 hidden/excluded (candidate only) ·
  X2 tombstoned · X3 missing target · X4 edge removed · X5 edge independently excluded
  (candidate only).
- **Roles (R):** R1 dependency (`blocks`, `derived-from`) · R2 blocker (`supports`, `refutes`) ·
  R3 parent (`parent-child`) · R4 children (`waits-for`) · R5 lineage (`supersedes`) ·
  R6 evidence/cites (`cites`, `elaborates`).
- **Scope (C):** C1 single app · C2 mixed-app · C3 cross-namespace · C4 tenant-restricted
  view · C5 unbound/raw namespace.

**Evidence layer:** `real` = baseline on unchanged pim over fresh SQLite/Git stores ·
`model` = isolated reference model (not production proof) · `both` · `doc` = document-only
analysis. **Probe targets:** `baseline`, `lifecycle_models`, `edge_models`, `compatibility`.

## 2. Policy-axis crossing (current behaviour vs candidate obligation)

Current behaviour is **source**-derived (anchors) and is measured by the cited scenarios.
X1 and X5 have no shipped primitive. Their cells state the candidate obligation or question.

| Condition | P1 list/search | P2 inspect | P3 normal traversal | P4 historical | P5 candidacy | P6 satisfaction | P7 mutation | P8 audit |
| :-- | :-- | :-- | :-- | :-- | :-- | :-- | :-- | :-- |
| X0 normal | included (A6) S-LC-012 | yes S-LC-011 | live edges S-LC-014 | journal only S-LC-040 | per status (A8) S-LC-001 | per done/gate (A9) S-LC-001 | per spec S-LC-022 | journal S-LC-040 |
| X1 excluded | excluded? LC-23 S-LC-012 | **must** (LC-14) S-LC-011 | question LC-23 S-LC-016 | **must** (LC-14) S-LC-013 | question LC-23 S-LC-005 | **must not satisfy** (LC-13) S-LC-005…010 | question LC-34 S-LC-039 | **must** (LC-35) S-LC-040 |
| X2 tombstoned | excluded (A6) S-LC-012 | full id only (A21) S-LC-011 | edges kept (A12) S-LC-017 | journal only S-LC-040 | never (A8) S-LC-003 | **satisfied** (A9) S-LC-003 | all rejected (A29) S-LC-039 | journal S-LC-040 |
| X3 missing target | n/a | not_found S-LC-004 | edge dangles S-LC-004 | n/a | n/a | **unsatisfied** (A9) S-LC-004 | new edge rejected (A14) S-EI-019 | edge in journal S-LC-040 |
| X4 edge removed | n/a | edge gone from node S-LC-014 | gone (A16) S-LC-014 | no API (A22) S-LC-014 | edge stops blocking S-LC-014 | edge stops blocking S-LC-014 | re-add = fresh id (A18) S-EI-002 | journal S-LC-040 |
| X5 edge excluded | n/a | **must** S-LC-015 | question LC-32 S-LC-015 | **must** S-LC-015 | question S-LC-015 | **must not satisfy** if blocking (LC-13) S-LC-015 | question EI-19 S-EI-014 | **must** S-LC-040 |

## 3. Domain state × participation/existence

Cells name the scenario(s) covering the crossing. `inv:Gn` = invalid (section 6). `—` = deliberately
uncovered (section 7, rationale given).

| Domain state | X0 | X1 | X2 | X3 | X4 | X5 |
| :-- | :-- | :-- | :-- | :-- | :-- | :-- |
| task open | S-LC-001 | S-LC-005 | S-LC-003 | S-LC-004 | S-LC-014 | S-LC-015 |
| task in_progress | S-LC-002 | S-LC-005 | — U1 | — U1 | — U1 | — U1 |
| task blocked (status) | S-LC-002 | — U1 | — U1 | — U1 | — U1 | — U1 |
| task deferred | S-LC-001 | S-LC-005 | S-LC-003 | — U1 | — U1 | — U1 |
| task closed | S-LC-018 | S-LC-010 | S-LC-010 | — U1 | — U1 | — U1 |
| epic (any) | S-LC-007 | S-LC-007 | S-LC-042 | — U1 | — U1 | — U1 |
| gate open | S-LC-043 | S-LC-009 | S-LC-009 | — U1 | — U1 | — U1 |
| gate closed/resolved | S-LC-043 | S-LC-009 | — U1 | — U1 | — U1 | — U1 |
| rule/guidance active | S-LC-012 | S-LC-012 | S-LC-013 | — U1 | S-LC-013 | S-LC-013 |
| superseded | S-LC-013 | S-LC-013 | S-LC-013 | — U1 | S-LC-013 | S-LC-013 |
| retired | S-LC-012 | S-LC-012 | — U1 | — U1 | — U1 | — U1 |
| claim proposed/contested | S-LC-008 | S-LC-008 | S-LC-023 | S-LC-026 | S-LC-023 | S-LC-015 |
| claim accepted | S-LC-023 | S-LC-023 | — U1 | — U1 | — U1 | — U1 |
| claim retracted | S-LC-023 | S-LC-023 | — U1 | — U1 | — U1 | — U1 |
| source open/closed | S-LC-008 | S-LC-008 | — U1 | — U1 | — U1 | — U1 |
| evidence open | S-LC-008 | S-LC-008 | S-LC-008 | — U1 | S-LC-008 | S-LC-008 |
| evidence closed | S-LC-008 | S-LC-008 | — U1 | — U1 | — U1 | — U1 |
| guidance/claim core-closed | inv:G1 (bound); S-LC-022 (raw) | — | — | — | — | — |

## 4. Role × scope

| Role | C1 single | C2 mixed-app | C3 cross-ns | C4 tenant view | C5 unbound/raw |
| :-- | :-- | :-- | :-- | :-- | :-- |
| R1 dependency | S-LC-001, S-LC-003, S-LC-005 | S-LC-025 | S-LC-025 | S-LC-026 | S-LC-028 |
| R2 blocker | S-LC-008 | S-LC-025 | — U2 | S-LC-026 | S-LC-028 |
| R3 parent | S-LC-007 | — U2 | — U2 | — U2 | inv:G6 |
| R4 children | S-LC-006, S-LC-042 | — U2 | — U2 | — U2 | inv:G6 |
| R5 lineage | S-LC-013 | — U2 | — U2 | S-LC-027 | S-LC-028 |
| R6 cites/elaborates | S-LC-008, S-LC-013 | — U2 | S-EI-015 | S-LC-027 | S-LC-028 |

## 5. Scenarios

### 5.1 Lifecycle (S-LC)

| ID | Description | Conditions | Requirements | Layer | Target |
| :-- | :-- | :-- | :-- | :-- | :-- |
| S-LC-001 | Deferred task A; B `blocks`→A. B blocked, A not a candidate; closing A releases B | task deferred/open, X0, R1, C1 | LC-04, LC-05 | both | baseline, lifecycle_models |
| S-LC-002 | in_progress / blocked-status blocker keeps dependent blocked and is not a candidate | task, X0, R1, C1 | LC-04 | both | baseline, lifecycle_models |
| S-LC-003 | Tombstoning unfinished blocker A releases B (current); candidates report their alternative | task open/deferred, X2, R1, C1 | LC-05, LC-07, LC-25 | both | baseline, lifecycle_models |
| S-LC-004 | Edge to a target absent from the projection (pre-create replay, foreign view) leaves the waiter blocked | X3, R1, C1/C4 | LC-05, LC-20 | both | baseline, lifecycle_models |
| S-LC-005 | Excluded unfinished dependency still blocks. Is the excluded node itself a candidate? | task open/in_progress/deferred, X1, R1 | LC-13, LC-23, LC-24 | model | lifecycle_models |
| S-LC-006 | Excluded unfinished child under `waits-for` still blocks the waiter | task, X1, R4 | LC-13 | model | lifecycle_models |
| S-LC-007 | Excluded blocked parent epic still propagates to child (parent role) | epic, X1, R3 | LC-13 | both | baseline (X0 part), lifecycle_models |
| S-LC-008 | Excluded open evidence `supports` claim keeps claim pending. Excluded source via `cites` affects nothing | evidence/source/claim, X1, R2/R6 | LC-13, LC-15 | both | baseline (X0/X2), lifecycle_models |
| S-LC-009 | Excluded unresolved gate still blocks. Exclusion is not a gate predicate | gate, X1/X2, R1 | LC-13, LC-34 | model | lifecycle_models |
| S-LC-010 | Excluded or tombstoned closed blocker remains satisfied (no regression) | task closed, X1/X2 | LC-13 | both | baseline, lifecycle_models |
| S-LC-011 | Explicit full-ID inspection returns tombstoned (current) and excluded (candidate) nodes. A prefix ignores tombstones | X1/X2, C1 | LC-08, LC-14 | both | baseline, lifecycle_models |
| S-LC-012 | Default list/search vs guidance `recall`: superseded/retired omitted by app view; `--status` vs `--open` | rule active/retired, X0/X1/X2 | LC-02, LC-14, LC-15, LC-24 | both | baseline, lifecycle_models |
| S-LC-013 | Historical traversal from active rule follows `supersedes` to superseded/retired/excluded ancestors | rule lineage, X0/X1/X2/X4/X5, R5 | LC-14, LC-15, LC-24 | both | baseline, lifecycle_models |
| S-LC-014 | `edge rm`: edge leaves `edges_out` and `edges_in` and stops blocking. The journal keeps it; no historical query API. Candidate historical view follows it | X4, R1 | LC-09 | both | baseline, lifecycle_models |
| S-LC-015 | Edge independently excluded with normal endpoints: default traversal, history, blocking effect | X5, R1/R2/R5 | LC-13, LC-32, LC-23 | model | lifecycle_models |
| S-LC-016 | Normal node with an edge into an excluded node: normal traversal and inference | X0→X1, R1/R6 | LC-23, LC-32 | model | lifecycle_models |
| S-LC-017 | Tombstoned node keeps outgoing and incoming edges in live indexes | X2, R1 | LC-08, LC-32 | real | baseline |
| S-LC-018 | Closed task with open `blocks` dependency: explain shows blocked=true, not a candidate | task closed, R1 | LC-06, LC-26 | both | baseline, lifecycle_models |
| S-LC-019 | Direct `Set status=closed`: core open, effective closed; `--closed` 0, `--status closed` 1; no Close event | task, C1 | LC-01, LC-02, LC-03, LC-27 | both | baseline, lifecycle_models |
| S-LC-020 | Core-closed node then `Set status=open`: effective stays closed (precedence) | task closed | LC-01, LC-27 | real | baseline |
| S-LC-021 | `reopen` sets initial status then Reopen; `status_ops` translation from closed | task closed | LC-03 | real | baseline |
| S-LC-022 | Bound guidance/claim reject generic close/reopen (`unknown_status`); `--raw` close succeeds and effective becomes closed | rule/claim, C1/C5 | LC-11, LC-30 | real | baseline |
| S-LC-023 | Retracted and accepted claims both satisfy `derived-from`/`supports`. Candidates keep the distinction app-declared | claim, X0/X1/X2, R1/R2 | LC-15 | both | baseline, lifecycle_models |
| S-LC-024 | Node facade `query({status})` filters core status; shared `node list --status` filters effective | task with props.status | LC-02, CM-13 | real | baseline |
| S-LC-025 | Issue task `blocks`→ provenance claim `accepted` in another namespace: unsatisfied under issue spec (source-spec interpretation) | C2/C3, R1 | LC-10, LC-21, LC-28 | both | baseline, lifecycle_models |
| S-LC-026 | Same cross-ns edge viewed through a tenant handle: target missing, waiter blocked, no foreign data exposed | C4, X3 | LC-20 | both | baseline, lifecycle_models |
| S-LC-027 | Tenant handle: inspection, historical traversal and audit never reach another tenant's nodes | C4, R5/R6 | LC-20, LC-35 | both | baseline, lifecycle_models |
| S-LC-028 | Unbound namespace: no `ready`; generic list shows all; raw/unbound default participation | C5 | LC-30 | both | baseline, lifecycle_models |
| S-LC-029 | Local Close fires `on_close`; exclusion/restore fire no Close; a closure arriving by sync + rebuild fires none | X0/X1 | LC-12, LC-19 | both | baseline, lifecycle_models |
| S-LC-030 | Cold rebuild (SQLite and Git) equals live projection with closed, tombstoned, removed-edge and ref-bearing nodes; no ref retrieval | X0/X2/X4 | LC-19 | both | baseline, lifecycle_models |
| S-LC-031 | Concurrent exclude and restore with equal lamport, replica tiebreak; all orders converge | X1 | LC-17, LC-18 | model | lifecycle_models |
| S-LC-032 | Duplicated and stale participation events under all permutations (n ≤ 5) converge | X1 | LC-18 | model | lifecycle_models |
| S-LC-033 | Concurrent exclude and Close: domain and participation outcomes independent | X1, task | LC-16, LC-18 | model | lifecycle_models |
| S-LC-034 | Concurrent tombstone and restore: tombstone stays monotone, or a candidate defines undelete | X1/X2 | LC-07, LC-33 | model | lifecycle_models |
| S-LC-035 | Concurrent Close/Reopen on two replicas, equal lamport: LWW by stamp | task | LC-18 | real | baseline |
| S-LC-036 | AppSpec version change or rebinding alters statuses/derived participation; old journal replays | X0/X1, C1 | LC-29 | both | lifecycle_models (model), compatibility (real replay) |
| S-LC-037 | Personal filter hides a node for one agent without a journal write; shared exclusion replicates | X1 | LC-22, LC-24 | model | lifecycle_models |
| S-LC-038 | Alternative 3: explicit override, later app status change, override cleared reverts to derived | X1 | LC-31, LC-24 | model | lifecycle_models |
| S-LC-039 | Mutation permission matrix on excluded (candidate) vs tombstoned (all rejected) nodes, including restore | X1/X2 | LC-07, LC-17, LC-34 | both | baseline, lifecycle_models |
| S-LC-040 | Authorized journal replay lists every iota for tombstoned, removed-edge and excluded objects; no deref | X0–X5 | LC-35 | both | baseline, lifecycle_models |
| S-LC-041 | No untombstone op exists (baseline). Candidate restore is distinct from undelete | X2 | LC-33 | both | baseline, lifecycle_models |
| S-LC-042 | `waits-for` waiter with one tombstoned unfinished child and one open child: tombstoned counted satisfied | epic/task, X2, R4 | LC-05, LC-25 | both | baseline, lifecycle_models |
| S-LC-043 | Gate never a candidate; open gate blocks; `resolve` (GateResolve) satisfies | gate, X0, R1 | LC-04 | real | baseline |
| S-LC-044 | Replay of a Set on a tombstoned node / edge into a tombstoned target from another replica materializes | X2 | LC-07, CM-14 | both | baseline, lifecycle_models |
| S-LC-045 | Merged blocking cycle reported in `cycles`; with an excluded node on the cycle | X0/X1, R1/R3 | LC-13, EI-08 | both | baseline, lifecycle_models |

### 5.2 Edge identity (S-EI)

| ID | Description | Conditions | Requirements | Layer | Target |
| :-- | :-- | :-- | :-- | :-- | :-- |
| S-EI-001 | Recompute EdgeId from frozen iota bytes (zeroed id, `at` excluded) | X0 | EI-01, EI-10 | real | baseline, compatibility |
| S-EI-002 | `apply` with supplied id/from yields fresh id and from = target | X0 | EI-02 | real | baseline |
| S-EI-003 | Replay newer same-ID `EdgeAdd` after remove: presence restored, props replaced wholesale | X4 | EI-03 | real | baseline |
| S-EI-004 | Replay same-ID `EdgeAdd` with changed `to`: inspect old/new `edges_in` (stale entry?) | X0 | EI-05, EI-11 | both | baseline, edge_models |
| S-EI-005 | Two parallel `supports` edges with the same `(from, type, to)` and different confidence; remove one | R2 | EI-09, EI-16 | both | baseline, edge_models |
| S-EI-006 | Citation of an edge id after replacement under A, update under B, and key collapse under C | R2/R6 | EI-13, EI-15, EI-16 | model | edge_models |
| S-EI-007 | Concurrent edits of two props: whole-map LWW loses one; per-property keeps both | X0 | EI-04, EI-18 | both | baseline, edge_models |
| S-EI-008 | Key removal vs JSON null vs nested value update | X0 | EI-18 | model | edge_models |
| S-EI-009 | update/remove, remove/restore and concurrent restores with different payloads (payload ownership) | X4/X5 | EI-12, EI-19 | model | edge_models |
| S-EI-010 | Concurrent replacement on two replicas: A yields parallel edges; B/C behaviour | R1/R2 | EI-09, EI-15 | both | baseline, edge_models |
| S-EI-011 | Endpoint change (if mutable) keeps both indexes consistent under permutations; immutable variant rejects | X0 | EI-11, EI-17 | model | edge_models |
| S-EI-012 | Type change blocking ↔ non-blocking: readiness and cycle-check consequences | R1→R6 | EI-17, EI-08 | model | edge_models |
| S-EI-013 | Edge add concurrent with endpoint tombstone: local reject vs replay materializes; each strategy | X2 | EI-07, EI-20, CM-14 | both | baseline, edge_models |
| S-EI-014 | Edge exclusion vs removal: B keeps id; A requires remove plus fresh add; restore semantics | X4/X5 | EI-15, EI-19, LC-32 | model | edge_models |
| S-EI-015 | Cross-namespace edge identity under unrestricted and tenant views; namespace-scoped relation key | C3/C4 | EI-14, LC-21 | both | baseline, edge_models |
| S-EI-016 | All permutations (n ≤ 5) incl. duplicates and equal-clock ties: final projection and indexes equal per strategy | X0/X4/X5 | EI-11, EI-12 | model | edge_models |
| S-EI-017 | Two replicas each add a non-cyclic `blocks` edge; the merge forms a cycle, reported by readiness | R1 | EI-08 | real | baseline |
| S-EI-018 | Node facade `parse_mutation` fills `EdgeAdd` placeholders; result has a fresh id | X0 | EI-02, EI-06 | real | baseline |
| S-EI-019 | New edge to tombstoned target rejected locally; pre-existing edge to it retained | X2/X3 | EI-07, LC-08 | real | baseline |

### 5.3 Compatibility and migration (S-CM)

| ID | Description | Conditions | Requirements | Layer | Target |
| :-- | :-- | :-- | :-- | :-- | :-- |
| S-CM-001 | Frozen bytes and birth ids for every Op variant (incl. Close/Reopen, Tombstone, EdgeRemove, retired guidance, retracted claim, bindings) | all | CM-07, EI-01, EI-10 | real | compatibility |
| S-CM-002 | SQLite `schema_version` mismatch refused at open, before any write | — | CM-01, CM-09 | real | compatibility |
| S-CM-003 | SQLite row with an unknown op: replay error, refusal timing, partial state | — | CM-02, CM-09, CM-10 | real | compatibility |
| S-CM-004 | Git WAL meta mismatch errors; snapshot mismatch skipped and replay used; chunk version check | — | CM-03 | real | compatibility |
| S-CM-005 | Git sync transports a chunk with an unknown op; rebuild then fails | C1 | CM-02, CM-04, CM-10 | real | compatibility |
| S-CM-006 | SQLite and Git cold rebuilds of one fixture journal give equal projections | X0/X2/X4 | CM-07, LC-19 | real | compatibility |
| S-CM-007 | Candidate additive field with serde default: does recomputed birth id change? | — | CM-08 | model | compatibility |
| S-CM-008 | Legacy Close never maps to excluded/archived; legacy tombstone and removed-edge mapping | X2/X4 | CM-11, LC-16 | model + doc | compatibility |
| S-CM-009 | Old/new reader × writer matrix; no actual future client exists (recorded as such) | — | CM-10 | model + doc | compatibility |
| S-CM-010 | Rebuild, sync and candidate migration fire no triggers and resolve no refs | — | CM-12, LC-12 | both | compatibility |
| S-CM-011 | CLI `--json` envelope and node JSON (`status`, `effective_status`) frozen | — | CM-05 | real | compatibility |
| S-CM-012 | Node facade core-status query vs shared filter; generated Python schema fields; binding-parity recipe | — | CM-06, CM-13 | real | compatibility (recipe in 5.2) |
| S-CM-013 | Journal written under an older/looser spec replays under a stricter spec without rejection | C1 | CM-14, LC-29 | real | compatibility |
| S-CM-014 | `_config` binding deactivated by Close: resolution under rebind and candidate mapping | `_config` | CM-11 | both | compatibility |

**Counts:** S-LC 45, S-EI 19, S-CM 14 (78 scenarios).

## 6. Invalid combinations and their guards

| ID | Combination | Guard (source) | Still exercised by |
| :-- | :-- | :-- | :-- |
| G1 | Bound guidance/claim kind in core `closed` via local write | `check_status_change` `unknown_status` (`crates/pim-core/src/appspec.rs:655-665`); kinds lack `closed` (`apps/guidance.toml:23,29`; `apps/provenance.toml:41`) | S-LC-022 (raw path is valid) |
| G2 | Gate, source or evidence as a readiness candidate | `exclude_kinds` (`apps/issue.toml:83`; `apps/provenance.toml:97`); `readiness.rs:165-167` | S-LC-043, S-LC-008 |
| G3 | Local mutation of a tombstoned node, or a new edge into one | `crates/pim-core/src/store.rs:442-447`, `:463-467` | S-LC-039, S-EI-019; replay path S-LC-044 |
| G4 | Local blocking cycle | `store.rs:469-477` | S-EI-017 (merge path) |
| G5 | Edge whose `from` is outside the write namespace | `store.rs:435-440` | S-LC-025 (valid direction) |
| G6 | Readiness on unbound or guidance namespace | builtin not enabled (ADR 0012 `0012:221-223`); guidance has no `ready` command | S-LC-028 |
| G7 | Tenant handle append/replay of a foreign namespace | `crates/pim-sqlite/src/shape.rs:95-125`; `crates/pim-git/src/shape.rs:113-143` | S-LC-026, S-LC-027 |
| G8 | Illegal app transitions (e.g. deferred→in_progress, retracted→accepted) | `apps/issue.toml:101-104`; `apps/provenance.toml:114-117`; `appspec.rs:666-671` | not a lifecycle axis; spec behaviour unchanged |
| G9 | `supersedes`/`cites`/`elaborates` contributing to readiness | non-blocking, no role (`apps/guidance.toml:47-56`; `apps/provenance.toml:82-85`) | P5/P6 = n/a for R5/R6 |
| G10 | `_config` used as a user namespace | ADR 0012 `0012:72-73` | none needed |

## 7. Deliberately uncovered combinations

| ID | Gap | Risk | Rationale |
| :-- | :-- | :-- | :-- |
| U1 | Full domain-state × X cartesian product (cells marked `— U1`) | low | Readiness and views depend on the done/actionable/gate classification, not on each status name. Each class (actionable, unfinished-not-actionable, done, gate, excluded kind) is covered for X0–X5 in at least one row. Models parameterise by class |
| U2 | Every role × every scope (cells marked `— U2`) | med | Scope effects come from spec selection (A11) and visibility (A26), and they are role-independent. R1 and R2 cover C2–C4. Parent/children cross-ns stay doc-only in the lifecycle ADR |
| U3 | Timer/command/external gate predicates under exclusion | med | #8 out of scope. Only the default predicate and exclusion-is-not-a-predicate (S-LC-009) are tested |
| U4 | Label, comment and RefAdd/RefRemove participation | low | Not on any readiness path. Refs only asserted inert (S-LC-030, S-CM-010) |
| U5 | Formula pour / D7 pour-key reconcile under changed tombstone semantics | med | D7 is owed and unimplemented (ADR 0009 `0009:75-83`). LC-25 records the consequence (doc) |
| U6 | Physical erasure / retention enforcement | med | Decision question LC-33. No erasure mechanism exists to measure |
| U7 | Python native tests beyond the binding-parity recipe; Node legacy `PimStore` beyond `query` | med | Recipe runs in Issue 5.2. S-CM-012 covers the status-filter divergence |
| U8 | Multi-writer central-store concurrency (D4); SPARQL/RDF (D13); encryption codec | low | Deferred elsewhere or out of scope |
| U9 | Ontology-style apps beyond the three shipped specs | low | No shipped spec; runtime AppSpecs exercised via S-LC-036 |
| U10 | **AppSpec configuration dimension** of model results (added after Issue 5.1 review R5.1-C1; no scenario ID added or renumbered). Covered now: every `lifecycle_models` scenario × all candidates + A3lw under issue v1/v2 × guidance v1/v2 (declared rows `CFG_SWEEP`, lifecycle.md §11). Still uncovered: provenance spec variants (one model version), the reverse guidance rebind v2→v1 (S-LC-036 is N when v2 is bound at boot), mid-scenario rebinds other than S-LC-036, and configurations where other workflow states (`deferred`, `in_progress`) are derived-excluded | med (was **high** and uncovered: it changed A1/A3 dispositions) | Recorded reason for the addition: the reviewer showed (X-1) that binding issue v2 flips 8 declared dispositions, so the configuration is an axis of the comparison, not a fixed background. It is modelled as a configuration suffix on existing scenario IDs (`S-LC-NNN[cand@cfg]`) rather than new scenarios, because the scenarios themselves are unchanged |

**HIGH-risk gaps:** none identified. High risks R1–R4, R6 and R7 map to covered scenarios:
R2 → S-LC-005…010, S-LC-042; R3 → S-CM-001, S-CM-007; R4 → S-LC-044, S-EI-013;
R6 → S-LC-026, S-LC-027, S-EI-015, S-LC-040; R1 → layer labels on every row; R7 → not a
scenario (document review). If a later issue or reviewer finds an uncovered HIGH-risk
combination, it **blocks review** (plan R8) until a scenario is added with a recorded reason.

**Issue 5.1 addendum.** The independent review found one such combination: the AppSpec
configuration under which `lifecycle_models` ran (R5.1-C1, high). It is now covered by the
declared spec-configuration sweep and recorded as **U10** above (residual risk med); the
statement "HIGH-risk gaps: none identified" was true of the scenario list but not of the
model configuration, and is superseded by this addendum.
