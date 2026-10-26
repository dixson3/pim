---
type: Design
okf_spec: OKF-PLAN
description: Policy matrix for the PROPOSED lifecycle ADR - eight policy axes x domain/participation/existence conditions x roles and scopes, current (measured) vs proposed behaviour traced to S-LC/S-EI IDs, invalid combinations with guards, and closed-but-blocked explanation.
---
# Lifecycle policy matrix (plan-006 Issue 2.2, companion to the proposed ADR)

This matrix belongs to [lifecycle-adr.md](lifecycle-adr.md) (**Status: proposed**, not
accepted). "Current" cells are **measured** on real pim ([baseline.md](https://github.com/dixson3/pim/blob/main/docs/plans/plan-006-james-dixson-f3ddb6/evidence/baseline.md),
[compatibility-baseline.md](https://github.com/dixson3/pim/blob/main/docs/plans/plan-006-james-dixson-f3ddb6/evidence/compatibility-baseline.md)) unless marked *source*.
"Proposed" cells describe the recommended future contract (A2: orthogonal participation register
with an optional narrowing personal layer). They are backed by **model** results
([lifecycle.md](https://github.com/dixson3/pim/blob/main/docs/plans/plan-006-james-dixson-f3ddb6/evidence/lifecycle.md)), never by production. Nothing here is implemented.
Scenario IDs come from [scenario-matrix.md](scenario-matrix.md); policy names (P-SAT, P-CAND, …)
and decision points (OD-n) from the ADR.

**Configuration scope (Issue 5.1 review R5.1-C1).** Model results cited here were produced under
AppSpec configuration i1g1 (issue v1, guidance v1) and re-run under i2g1, i1g2 and i2g2
([lifecycle.md](https://github.com/dixson3/pim/blob/main/docs/plans/plan-006-james-dixson-f3ddb6/evidence/lifecycle.md) §11). Every **proposed (A2)** cell below holds in all
four configurations (A2 ignores the spec's view rule, so this is by construction). Statements
about the A3 alternative are configuration-dependent: under issue v2, A3's restore after a
workflow move into `closed` leaves the node excluded (S-LC-039, S-LC-032; ADR OD-14).

## 1. Legend

- **Axes:** P1 default list/search · P2 explicit-ID inspection · P3 normal traversal ·
  P4 historical traversal · P5 readiness candidacy · P6 dependency satisfaction ·
  P7 mutation permission · P8 audit access.
- **Domain classes** (U1 in the scenario matrix: behaviour depends on the class, not the name):
  - **act** actionable: task/epic `open`; claim `proposed`/`contested`;
  - **unf** unfinished, not actionable: task `in_progress`/`blocked`/`deferred`; evidence/source
    `open`;
  - **done**: task `closed`; claim `accepted`/`retracted`; evidence/source `closed`;
  - **gate**: gate open / resolved (GateResolve or Close);
  - **gdn**: guidance `active`/`superseded`/`retired` (no readiness).
- **Participation / existence:** X0 normal · X1 node excluded (proposed only) · X1p node
  personally excluded (proposed only) · X2 tombstoned · X3 missing target · X4 edge removed ·
  X5 edge excluded (proposed only).
- **Roles:** R1 dependency (`blocks`, `derived-from`) · R2 blocker (`supports`, `refutes`) ·
  R3 parent (`parent-child`) · R4 children (`waits-for`) · R5 lineage (`supersedes`) ·
  R6 cites/elaborates.
- **Scopes:** C1 single app · C2 mixed-app · C3 cross-namespace · C4 tenant view ·
  C5 unbound/raw.

## 2. Node conditions × axes

| Axis | Condition | Current (measured) | Proposed | Scenarios |
| :-- | :-- | :-- | :-- | :-- |
| P1 list | X0 any class | Included; `--status` = effective, `--open/--closed` = core | Included; domain filters unchanged and orthogonal | S-LC-012, S-LC-019 |
| P1 list | X0 gdn superseded/retired | Included in `node list`; omitted by `recall` (app view) | Same: retirement is domain state; `recall` stays the domain view (OD-1 trade-off) | S-LC-012, S-LC-036 |
| P1 list | X1 / X1p | n/a (no primitive) | Omitted from default; explicit status query and `--all`-style query include it | S-LC-012, S-LC-019, S-LC-037 |
| P1 list | X2 | Omitted | Omitted (unchanged) | S-LC-012 |
| P2 inspect | X0 / X1 | Full id and unique prefix resolve | Same; participation reported; prefix matches excluded nodes | S-LC-011 |
| P2 inspect | X2 | Full id resolves (`tombstoned: true`); prefix → `not_found` | Unchanged | S-LC-011 |
| P2 inspect | X3 | `not_found` | Unchanged | S-LC-004 |
| P3 normal | X0 | Live edges (`edges_out`/`edges_in`) | Present ∧ edge participates ∧ target live ∧ target participates | S-LC-013, S-LC-016 |
| P3 normal | X1 target | n/a | Not followed by default | S-LC-016 |
| P3 normal | X2 target | Edges kept in live indexes; followed | **Change:** not followed by normal traversal (target not live); still followed historically (model rule) | S-LC-017, S-LC-013 |
| P4 history | any | No API; journal only | Every edge ever added, any presence/participation, to any born node, inside the tenant handle; no ref dereference | S-LC-013, S-LC-014, S-LC-027, S-LC-030 |
| P5 candidacy | X0 act | Candidate iff not blocked | Unchanged | S-LC-001 |
| P5 candidacy | X0 unf / done / gate | Never candidate (status / `exclude_kinds`) | Unchanged | S-LC-002, S-LC-018, S-LC-043 |
| P5 candidacy | X1 act | n/a | In `ready_all`, **not** in default `ready` (P-CAND; OD-2) | S-LC-005 |
| P5 candidacy | X1p act | n/a | Omitted only from the hider's default; other agents unaffected | S-LC-037 |
| P5 candidacy | X2 | Never candidate | Unchanged | S-LC-003 |
| P6 satisfaction (as target) | X0 act / unf | Unsatisfied | Unchanged | S-LC-001, S-LC-002 |
| P6 satisfaction | X0 done | Satisfied (app `done_statuses`, incl. claim `retracted`) | Unchanged; app-declared (LC-15) | S-LC-010, S-LC-023 |
| P6 satisfaction | X0 gate | Satisfied iff GateResolve or Close | Unchanged | S-LC-043 |
| P6 satisfaction | X1 / X1p any class | n/a | **Same as X0** (P-SAT): hidden unfinished blocks, hidden done satisfied, hidden gate blocks until resolved | S-LC-005…010, S-LC-042, ORACLE-001 |
| P6 satisfaction | X2 unfinished | **Satisfied** (tombstone releases) | Unchanged pending **OD-3** (LC-25) | S-LC-003, S-LC-042 |
| P6 satisfaction | X2 done | Satisfied | Unchanged | S-LC-010 |
| P6 satisfaction | X3 | Unsatisfied | Unchanged | S-LC-004, S-LC-026 |
| P7 mutation | X0 / X1 | Per AppSpec | Same for X1 (all domain ops permitted; exclusion survives them) | S-LC-039 |
| P7 mutation | X1 participation ops | n/a | exclude/restore permitted on any live node; restore lossless | S-LC-031, S-LC-039 |
| P7 mutation | X2 | All 12 local ops + new incoming edge → `conflict`; replay materializes anyway | Unchanged; participation ops also rejected locally, materialized by replay | S-LC-039, S-LC-041, S-LC-044 |
| P8 audit | any (incl. X2) | Journal replay lists every iota; refs not resolved | Same plus participation events; personal layer never journaled | S-LC-040, S-LC-037 |

## 3. Edge conditions × axes

| Axis | Condition | Current (measured) | Proposed | Scenarios |
| :-- | :-- | :-- | :-- | :-- |
| P1/P2 | X4 removed | Gone from node JSON / `edge list` | Unchanged; visible via P4/P8 | S-LC-014 |
| P1/P2 | X5 excluded | n/a | Omitted from default `edge list`; shown by explicit history (P4) and audit (P8). Full-id *edge* inspection is not modelled (**inferred**: same rule as P2 for nodes) | S-LC-015 |
| P3 normal | X4 | Not followed | Unchanged | S-LC-014 |
| P3 normal | X5 | n/a | Not followed | S-LC-015 |
| P4 history | X4 / X5 | No API (journal only) | Followed | S-LC-013, S-LC-014, S-LC-015 |
| P5/P6 | X4 blocking edge | Stops blocking | Unchanged (presence is consulted) | S-LC-014 |
| P5/P6 | X5 blocking edge | n/a | **Still blocks** (P-SAT: edge participation never consulted) | S-LC-015, S-LC-037 |
| P5/P6 | edge into X1 / X2 / X3 target | X2: satisfied; X3: unsatisfied | X1 as X0 (P-SAT); X2 per OD-3; X3 unchanged | S-LC-016, S-LC-003, S-LC-004 |
| P7 | X4 | Re-add = fresh id (strategy A) | Unchanged; identity is Issue 3.x | S-EI-002 |
| P7 | X5 | n/a | exclude/restore on an existing edge whose `from` is live; interaction with replacement **OD-11** | S-LC-015, S-EI-014 |
| P8 | X4 / X5 | Journal | Journal (incl. participation events) | S-LC-040 |

## 4. Role × condition for dependency satisfaction (P6) and candidacy effect (P5)

"blocks" = the waiter is blocked by the target. Proposed column applies P-SAT; current column
where X1/X5 have no primitive reads "n/a".

| Role | X0 unfinished | X0 done | X1 unfinished (proposed) | X1 done (proposed) | X2 unfinished | X3 | X4 edge | X5 edge (proposed) | Scenarios |
| :-- | :-- | :-- | :-- | :-- | :-- | :-- | :-- | :-- | :-- |
| R1 dependency | blocks | satisfied | blocks | satisfied | satisfied (current) / OD-3 | blocks | released | blocks | S-LC-001, S-LC-003, S-LC-004, S-LC-005, S-LC-010, S-LC-014, S-LC-015 |
| R2 blocker | blocks | satisfied | blocks | satisfied | satisfied / OD-3 | blocks | released | blocks | S-LC-008, S-LC-015, S-LC-023 |
| R3 parent | propagates | passes nothing | propagates | passes nothing | satisfied / OD-3 | — U1 | released | blocks | S-LC-007, S-LC-045 |
| R4 children | blocks | satisfied | blocks | satisfied | satisfied / OD-3 | — U1 | released | blocks | S-LC-006, S-LC-042 |
| R5 lineage | no readiness role (G9) | — | — | — | — | — | — | — | S-LC-013 |
| R6 cites | no readiness role (G9) | — | — | — | — | — | — | — | S-LC-008 |
| gate (R1 target) | blocks until resolved | satisfied | blocks until resolved (exclusion is not a predicate) | satisfied | satisfied / OD-3 | blocks | released | blocks | S-LC-009, S-LC-043 |

Candidacy (P5) of the *waiter* is unaffected by the target's participation; only the waiter's
own participation filters the default `ready` list (P-CAND).

## 5. Scopes × axes

| Scope | Current (measured) | Proposed | Scenarios |
| :-- | :-- | :-- | :-- |
| C2 mixed-app | Source namespace's spec interprets every target (`accepted` claim does not satisfy an issue `blocks`) | Unchanged; participation neutral under source **and** destination interpretation; choice is OD-4 | S-LC-025 |
| C3 cross-namespace | Edges allowed, source-spec validated; same id across views | Unchanged; participation registers live with the node/edge's own namespace (edge: `from` namespace) | S-LC-025, S-EI-015 |
| C4 tenant view | Foreign target missing → unsatisfied; no inspection, traversal or journal access across tenants | Unchanged for every axis incl. P4 history and P8 audit; participation of foreign nodes is invisible | S-LC-026, S-LC-027 |
| C5 unbound/raw | No `ready`; generic list shows all; any kind accepted; no status injected | Participation available, default Included; P1 honours it; still no `ready` | S-LC-028, S-LC-022 |
| Personal (agent-local) | n/a | Narrows P1/P3/P5-default for one agent only; P2, P4, P6, P8 ignore it | S-LC-037 |

## 6. Invalid combinations and guards

Existing guards G1–G10 are defined in [scenario-matrix.md](scenario-matrix.md) §6 and are
**retained unchanged** by the proposal. New proposed guards:

| ID | Combination | Proposed guard | Evidence |
| :-- | :-- | :-- | :-- |
| PG-1 | Exclusion treated as satisfaction (any role, gate or layer) | P-SAT: satisfaction function takes no participation input | ORACLE-001 (violates LC-13), S-LC-005…010. **R5.1-C2:** for A2/A3 the S-LC-005…010 passes are a *definitional consequence* of P-SAT (the model's satisfaction takes no participation input); only the A1 rows, `S-LC-005[A1d-shared]` and ORACLE-001 discriminate. The guard must be earned in production by the ADR's Implementation-status item 9 probe (satisfaction ignores participation for every role and gate, with a mutation control) |
| PG-2 | Exclude/restore of a tombstoned node or an edge whose `from` is tombstoned (local) | `conflict`, transactional, journal unchanged (replay remains total: G-P4) | S-LC-039, S-LC-041, S-LC-044 |
| PG-3 | Restore used as undelete or as Reopen | `restore` writes only the participation register | S-LC-034, S-LC-041, S-LC-031 |
| PG-4 | Participation change emitting Close/GateResolved/status triggers | None emitted (G-P3) | S-LC-029 |
| PG-5 | Personal layer re-including a shared exclusion, or being journaled/synced | Personal layer can only narrow; never in the journal or `_config` | `S-LC-037[A2-layered]` |
| PG-6 | Legacy Close (incl. `_config` binding Close) mapped to Excluded | Forbidden: Close stays domain/binding semantics; legacy default Included | S-CM-014, LC-16, CM-11 |
| PG-7 | Participation encoded as an additive field on an existing op | Forbidden: unknown fields are dropped and may break id re-hashing (F7) | S-CM-003 (compatibility-baseline PW6) |
| PG-8 | (A3 alternative only) temporal override precedence | Forbidden: 3 counterexamples under i1g1 (2–3 in the other configurations; S-LC-039 in all four) | S-LC-033, S-LC-036, S-LC-039 `[A3lw-shared]`; lifecycle.md §11.3 |
| PG-10 | (A3 alternative only) restore = clear override after a workflow move into a derived-excluded state | Not a guard but a recorded semantic: the node stays excluded after restore. Admissible only if the operator adopts the counterfactual reading of LC-17 (ADR OD-14); otherwise A3 needs a re-including restore verb distinct from the sticky `pin` | S-LC-039 `[A3-shared@i2g1]`, `[A3-local@i2g1]`, S-LC-032 `[A3-shared@i2g1]` (and `@i2g2`) |
| PG-9 | Domain transition denied because a node is excluded | Forbidden (G-P1): exclusion never adds transition guards | S-LC-039 (A1 counterexample) |

## 7. Closed-but-blocked explanation

- **Current (measured, S-LC-018):** a `closed` task with an open `blocks` dependency reports
  `status closed`, `blocked=true`, `ready=false`, and lists its blockers.
- **Proposed:** unchanged semantics; the explanation also lists hidden blockers flagged
  `excluded` (S-LC-016 model: "explain lists hidden X as blocker, flagged excluded"), and a
  hidden done-but-blocked node is reported the same way (S-LC-018 model, all six candidates S).
  It never becomes a candidate and is never auto-reopened. The presentation label
  ("done-but-blocked") is **OD-6**.
- **Merged cycles:** the model reports every member of a merged blocking cycle and an excluded
  member still blocks (S-LC-045). Current production reports only some members of parent-role
  cycles and none of dependency-role cycles (baseline F2, F3) — recorded follow-ups, not changed
  by this proposal.

## 8. Coverage note

Every S-LC scenario's disposition is in the ADR's "Scenario dispositions" table (45/45). Cells
marked "— U1" follow the scenario matrix's documented class-based coverage rule. Roles R3/R4
across scopes C2–C4 remain document-only (U2), as recorded in the scenario matrix §7.
