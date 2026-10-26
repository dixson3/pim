---
type: Design
okf_spec: OKF-PLAN
description: Operator handoff for plan-006 (Issue 5.2) - PROPOSED lifecycle, edge-identity and compatibility recommendations, current vs modelled vs unmeasured behaviour, assumptions and limitations, every operator decision point (PD/OD/ED/CD), follow-up bugs F1-F9, and the scoped (not started) implementation remainder for #7.
---
# Decision package: memory lifecycle and edge identity (plan-006, Issue 5.2)

**Status:** proposed (NOT accepted). Nothing in this package is an accepted decision.
**Plan:** plan-006-james-dixson-f3ddb6, Issue 5.2 (discharges SC1 with
[traceability.md](traceability.md), and SC6 only after the final handoff review).
**Upstream:** dixson3/pim#7, resolved **partially**. #7 stays **OPEN**. No upstream write was
made.
**Evidence base:** commit `9c6e10d` on branch `plan-006-james-dixson-f3ddb6-execute`. Execution
started at `e0d3abc`. Every probe and validation result was re-run for this package
([evidence/validation.md](https://github.com/dixson3/pim/blob/main/docs/plans/plan-006-james-dixson-f3ddb6/evidence/validation.md)).

Labels: **measured** = a command run on real pim (shipped code at `e0d3abc`, unchanged).
**model** = an isolated reference model; never proof of production behaviour. **source** =
`path:line`. **inferred**. **decision** = open for the operator.

## Errata from the final handoff review (read first)

The final fresh review ([evidence/final-handoff-review.md](https://github.com/dixson3/pim/blob/main/docs/plans/plan-006-james-dixson-f3ddb6/evidence/final-handoff-review.md),
verdict APPROVE-WITH-CONCERNS, SC6 may discharge) found eight **low** issues. The design text
below is left exactly as reviewed; apply these corrections when reading it:

- **FH-1:** A1's remaining counterexamples come from the per-node hide writing domain state
  **plus the absence of edge exclusion** (S-LC-015). Not only the former.
- **FH-2:** every "A3 2/1 V under issue v2" count holds **only under the re-include reading of
  LC-17 (OD-14)**. The proposed OD-14 default equals A2's semantics. Under A2, a spec-level
  "closed is default-hidden" intent must be expressed as an app domain view.
- **FH-3:** probe output labels S-LC-032[A3-*@i2*] "LC-18 VIOLATED" although convergence holds.
  The failing property is the LC-17 restore expectation (see evidence/lifecycle.md §11.4).
- **FH-4:** "as the brief requires" in evidence/validation.md means the coordinator's Issue 5.2
  instructions. The post-commit boundary re-check is the final review's check at `e8f2bcc`.
- **FH-5:** the LC-level table lives in [traceability.md](traceability.md), not in the lifecycle ADR.
- **FH-6:** §2 should read "**Issue #7 records** a preference for stable edge-instance identity"
  (decision-authority line 15). It is not an operator decision.
- **FH-7:** "A3lw V on S-LC-033" (traceability LC-31, policy-matrix PG-8) applies only to i1g1.
  For the other configurations see evidence/lifecycle.md §11.3.
- **FH-8:** run `traceability_check.py check` **with `--logs`**. Without logs it skips the
  per-scenario case checks.

## 1. Summary

Issue #7 asks for memory that stays followable and auditable while it is left out of the
default flow, without being confused with app workflow. Nine issues of design-only work
(1.1–5.1) produced:

- three **proposed** contracts:
  - [lifecycle-adr.md](lifecycle-adr.md) (with [policy-matrix.md](policy-matrix.md));
  - [edge-identity-adr.md](edge-identity-adr.md);
  - [compatibility.md](compatibility.md);
- four reproducible probe targets: 1241 passing cases in total (baseline 50, lifecycle_models
  1070, edge_models 88, compatibility 33);
- an independent review ([evidence/independent-review.md](https://github.com/dixson3/pim/blob/main/docs/plans/plan-006-james-dixson-f3ddb6/evidence/independent-review.md)).
  Its one high concern (R5.1-C1) was resolved. C4, C6 and C9 were deferred to this issue and
  are discharged in [traceability.md](traceability.md),
  [evidence/validation.md](https://github.com/dixson3/pim/blob/main/docs/plans/plan-006-james-dixson-f3ddb6/evidence/validation.md) and §5 below.

The assistant recommends:

- an orthogonal, reversible **participation** register on nodes and edges, which readiness never
  reads;
- edges as **assertion instances** with a stable birth-hash id;
- a **read-time, write-nothing** migration behind an explicit **version gate**.

All three are recommendations only. Shipped behaviour is unchanged. Nine follow-up bugs (F1–F9)
were found and recorded, not fixed.

## 2. Approval provenance

- **No operator acceptance has occurred** for any proposed ADR or contract. Each one is
  `Status: proposed` and lives in this bundle's `design/`. `docs/adr/` and its index are
  unchanged (measured: `git diff --stat e0d3abc -- docs/adr` is empty).
- **Plan approval is not ADR acceptance.** The operator approved an *investigation* (Start
  Gate; [decision-authority](https://github.com/dixson3/pim/blob/main/docs/plans/plan-006-james-dixson-f3ddb6/references/decision-authority.md) lines 10–12 and 19–21).
- **The operator's preference is recorded; it is not approval.** The operator prefers stable
  edge-instance identity (decision-authority line 15; ADR 0004 `0004:95-98`). The edge ADR
  recommends the same thing (I2). That agreement does not make the recommendation accepted.
  Risk R5 was handled by running every identity strategy on the same scenarios, after the
  lifecycle investigation, and by adding properties that count against identity preservation
  (REPL-2, CIT-TY).
- **"Excluded unfinished work still blocks"** was the operator's *starting hypothesis*
  (decision-authority line 13). The ADR proposes it as guard P-SAT. Its model support is
  definitional (R5.1-C2, §5).
- **Not approved, and not assumed:**
  - a three-field lifecycle representation;
  - immutable edge endpoints/types (proposed in edge D4; decision ED-2).
- Green model tests, shipped behaviour and assistant recommendations are not operator approval.
  A rejection or a request for revision must not be converted into acceptance.

## 3. What is recommended (proposed)

| Area | Recommendation (proposed) | Alternatives kept open | Main evidence |
| :-- | :-- | :-- | :-- |
| Lifecycle | **A2**: an LWW participation register (Included/Excluded) on nodes and edges, journaled and shared, plus an optional agent-local personal layer that can only narrow (G-P5). Restore re-includes only. It is not undelete and not Reopen (G-P2). Participation fires no workflow trigger (G-P3) | A3-static (derived + override), OD-1. A1-views-only (domain views only, no per-node exclusion), OD-13 | lifecycle_models: 0 V for A2 in all 4 configurations (by construction); A3 2/1 V under issue v2; A1-shared 8–11 V (model) |
| Readiness | **P-SAT**: satisfaction never reads participation, for any role or gate. P-CAND: by default, excluded nodes are not candidates (`ready_all` vs `ready_default`) | OD-2 (candidacy), OD-3 (tombstone satisfaction) | A1 rows, A1d, ORACLE-001 (model); production probe owed (lifecycle Implementation status item 9) |
| Views | P-LIST, P-INSPECT, P-NORMAL, P-HIST, P-AUDIT, P-MUT and P-TENANT (lifecycle D2; [policy-matrix.md](policy-matrix.md)) | OD-6 (explanation format) | model plus measured current behaviour |
| Edge identity | **I2-imm-key**: an edge is an assertion instance. Its id is the birth hash, kept for life. Endpoints and type are immutable (proposal); a change is a replacement. Payload is a per-top-level-key LWW. Restore is presence-only. A2 participation is keyed by `EdgeId` (edge D1–D12) | I1 (status quo; no requirement violation), ED-1. I2-mut, ED-2. I3 is rejected (it violates EI-09/10/14/16) | edge_models 88 cases; MIG-001[I2] 8/8 legacy ids (model over frozen fixtures) |
| Index | **F1 repair is a precondition** (edge D9) | — | S-EI-004 (measured); `[legacy-replace fixed-index]` (model) |
| Compatibility | Migration writes **nothing**: every new register defaults by absence (C1). Close is never mapped to Excluded (C2, C3). Legacy same-ID `EdgeAdd` follows R-compat (C4). Meaningful new data travels only in new op variants (C5). Unknown ops are refused (C6). There is an explicit one-way version gate, plus fail-closed reader and sync fixes (C7) | CD-1…CD-9 | compatibility 33 cases (20 real + 13 model) |

Proposed partial supersession of accepted ADR provisions is listed in
[traceability.md §3](traceability.md#3-accepted-adr-provisions-reused-vs-proposed-partial-supersession).
None of these supersessions has been applied.

## 4. Current vs modelled vs unmeasured behaviour

### 4.1 Current behaviour (measured on real pim; unchanged)

| # | Behaviour | Evidence |
| :-- | :-- | :-- |
| M1 | No participation primitive exists. `Op` rejects `exclude`/`restore`/`untombstone`/`undelete`/`edge_update` | S-LC-041 |
| M2 | Core `closed` takes precedence over `props.status`. A direct `Set status=closed` leaves core open and fires no Close | S-LC-019, S-LC-020 |
| M3 | Tombstoning an **unfinished** blocker releases its dependents (dependency and children roles) | S-LC-003, S-LC-042 |
| M4 | A missing or tenant-foreign target is unsatisfied. Tenant views leak nothing | S-LC-004, S-LC-026, S-LC-027 |
| M5 | `edge rm` removes the edge from both live indexes. Only the journal keeps it; there is no history API | S-LC-014 |
| M6 | Guidance `recall` is already an app view over domain state | S-LC-012 |
| M7 | Accepted and retracted claims both satisfy readiness. Mixed-app readiness uses the source spec | S-LC-023, S-LC-025 |
| M8 | Node facade `query` filters **core** status. Shared `--status` filters effective status | S-LC-024 |
| M9 | Triggers fire on local apply only. Replay is total | S-LC-029, S-LC-044, S-CM-013 |
| M10 | Edge ids are birth hashes. Public apply derives a fresh id. Replay of a same-ID add replaces it wholesale. Edge props are whole-map LWW | S-EI-001…003, S-EI-007 |
| M11 | Legacy bytes, 36 birth ids and projections are identical on SQLite and Git. 7 rebuild paths are equal | S-CM-001, S-CM-006 |
| M12 | Old readers refuse an unknown op at replay, for the **whole store**, and silently drop unknown fields | S-CM-003, S-CM-005 |
| M13 | Defects F1–F9 (§7) | baseline §8, compatibility-baseline §10 |
| M14 | Workspace fmt, clippy (−D warnings) and test (297 passed, 1 ignored) pass, and binding parity passes (15 steps) in a disposable copy | evidence/validation.md §2–3 |

### 4.2 Modelled behaviour (model only; not production proof)

| # | Result | Scope / caveat |
| :-- | :-- | :-- |
| D1 | A2 meets every S-LC scenario in all four swept AppSpec configurations | By construction: the A2 model ignores `default_excluded` |
| D2 | LC-13 holds for A2 and A3 | Definitional consequence of P-SAT (R5.1-C2). The discriminating evidence is A1, A1d and ORACLE-001 |
| D3 | A3-static: 0 V under i1g1/i1g2; 2 (shared) / 1 (local) V under issue v2 (restore reverts to derived-excluded) | Depends on how LC-17 is read (OD-14) |
| D4 | A1-shared: 8–11 V caused by the per-node hide writing domain state. A1-local: 4–5 V | A1-views-only was **not run** as its own candidate (inferred) |
| D5 | A3 with temporal precedence: 2–3 V in every configuration | Rejected (PG-8) |
| D6 | I3 violates EI-09/10/14/16. I1 has DQ costs only. I2-imm-key has one DQ cost (REPL-1 fork) | Edge models ran only under A2 + P-SAT (§5) |
| D7 | Future reader on legacy history projects identically to today's reader (200 shuffles). The proposed version-gate *ordering* refuses before any write | The future reader is the model; **no future pim reader or writer exists** |

### 4.3 Unmeasured (no executable evidence)

- Any future pim binary: old-binary × new-binary on real backends (T1); capability negotiation
  for sync (C7.7).
- Network non-access for URL refs during rebuild/sync (inferred from source and ADR 0013).
- Effect of an A3 derivation table on today's `deny_unknown_fields` AppSpec parser (T12).
- Per-namespace refusal (CD-3); per-path payload registers (ED-5); participation carry-over under
  a concurrent replacement (ED-9); a replacement lineage link (ED-10).
- Python native tests beyond the binding-parity recipe. Legacy `PimStore`/`pim.Store` beyond
  source analysis (U7).
- R3/R4 roles across scopes C2–C4 (U2, document-only). Tenant views for R5/R6 edges (inferred).
- Timer/command/external gate predicates under exclusion (U3, #8). D7 pour-key reconcile under
  changed tombstone semantics (U5). Physical erasure (U6).

## 5. Assumptions and limitations

- **Models are not products.** No model result certifies production or a future client.
  `CAL-001` (lifecycle and compatibility) ties the models' *legacy* readers and specs to real
  artifacts. Nothing ties the models' *future* behaviour to code.
- **No future reader exists** (compatibility C8). Every "new reader/writer" cell is the model.
- **Configuration sweep scope (R5.1-C1).** Lifecycle results cover issue v1/v2 × guidance v1/v2,
  with provenance v1 only. These are not modelled:
  - the reverse rebind v2→v1;
  - mid-scenario rebinds other than S-LC-036;
  - configurations that derive-exclude `deferred`/`in_progress` (scenario-matrix U10).
- **By-construction invariants:**
  - A2's configuration invariance (the model ignores the view rule);
  - LC-13 under P-SAT (`sat()` takes no participation input);
  - ADR 0013 inertness (no resolver in any model; `DEREFS total=0` documents this and does not
    monitor anything);
  - the preserve-opaque unknown-op policy (CM-10).
- **Edge models (R5.1-C9).** Edge identity was evaluated **only under the A2 participation
  register and P-SAT**. The following variants are **argued in prose only** (edge-identity-adr
  "Lifecycle prerequisites"), **not modelled**:
  - A3 for edges (override register; derivation trivially Included);
  - "no edge participation" (an A1-style outcome, where removal is the only exit and releases
    waiters);
  - edges under a P-SAT rejection.

  D7 was re-checked against the revised OD-1 framing; its clauses were unchanged (inferred).
- **A1-views-only was not run** as a separate candidate (R5.1-C3). Its evidence is inferred from
  the A1 traces under issue v2.
- **The checker's sensitivity is shown by mutation.** NC-001 shows exit propagation only. The
  expectation-flip and assertion mutations show that the targets are not vacuous
  ([validation.md](https://github.com/dixson3/pim/blob/main/docs/plans/plan-006-james-dixson-f3ddb6/evidence/validation.md) §1.3). The sweep rows characterise measured
  behaviour; they are not a-priori predictions (lifecycle.md §11.2).
- **Model simplifications:**
  - one domain-status register (no core/props split);
  - only the default gate predicate;
  - one blocking type per role in edge_models;
  - tombstone satisfaction fixed to the current rule in edge_models;
  - the children role is not calibrated in the compatibility model.
- **Binding-parity scope.** The recipe covers the CLI and the Node/Python `Pim` mirrors over 15
  steps. It does not exercise legacy `PimStore`/`pim.Store` or facade `query`.
- **Environment.** macOS arm64, Rust 1.99.1 stable, Node 24.20.0, uv 0.13.3, Python 3.14.8
  (validation.md §0). Not run on Linux CI.

## 6. Operator decision points (all, consolidated)

### 6.1 Package-level decisions (PD)

These are introduced here to consolidate acceptance and rollout. They add no design claim.

| ID | Decision | Inputs | Assistant's proposed default |
| :-- | :-- | :-- | :-- |
| PD-1 | Accept, revise or reject the **lifecycle ADR** (including policy-matrix). Answers LC-24/29/30/31 together with OD-1/OD-13/OD-14 | §3, §4, lifecycle-adr | Accept A2 after operator review |
| PD-2 | Accept, revise or reject the **edge-identity ADR** (conditional on PD-1) | edge-identity-adr | Accept I2-imm-key |
| PD-3 | Accept, revise or reject the **compatibility contract** (conditional on PD-1/PD-2) | compatibility.md | Accept |
| PD-4 | **Rollout ordering (escalation).** Shipped readers *write before refusing*: SQLite open runs pragma and DDL first (F4, PW1); Git sync imports undecodable chunks (PW4) and writes staging refs (PW5). So already-shipped binaries cannot be protected by any marker alone. Require **upgrade every replica first, then upgrade any store** (C7.7; T14) | compatibility-baseline §7; compatibility C7 | Mandatory written procedure before any store upgrade |
| PD-5 | **Split the journal format version from the CLI envelope `schema_version` (escalation; = CD-2).** One constant `pim_core::SCHEMA_VERSION` serves the envelope, the SQLite on-disk version and Python `pim.SCHEMA_VERSION` (K10) | compatibility K10, C7.8 | Decouple before any format bump |
| PD-6 | **Version gate on the core write path (escalation; C7.2, T13).** Low-level native APIs (`PimStore`, `pim.Store`, facade `apply`) accept raw `Op` JSON. A CLI-only gate would let them poison a format-1 store. The gate must live in core `Store::apply` | compatibility C7.2, C11 | Enforce in core |
| PD-7 | Authorize a **follow-up implementation plan** (§8), and decide whether F1–F9 are fixed inside it or separately | §7, §8 | One plan; F1, F4, F5, F6 first |
| PD-8 | **Pending intake: upstream tracker.** No coarse upstream tracker issue exists for plan-006 (measured, read-only `gh issue list --repo dixson3/pim --state all`: issues #1–#12, none for plan-006; #7 OPEN). Creating one, and pushing F1–F9 or follow-on beads, needs operator authorization through `/yf-beads-upstream`. Not done | AGENTS.md "one coarse tracking issue per plan" | Operator to authorize at land time |

### 6.2 Lifecycle decisions (OD; [lifecycle-adr.md](lifecycle-adr.md))

| ID | Question | Proposed default |
| :-- | :-- | :-- |
| OD-1 | A2 or A3-static? (LC-24) | A2 |
| OD-2 | Is an excluded actionable node a default `ready` candidate? (LC-23) | No (`ready_default`), with an explicit `--all` |
| OD-3 | Does a tombstoned **unfinished** blocker keep satisfying dependents? (LC-25; affects ADR 0009 D7) | Undecided |
| OD-4 | Mixed-app satisfaction: source spec or destination spec? (LC-28) | Undecided |
| OD-5 | Keep, change or decouple core-closed precedence? (LC-27) | Separate decision |
| OD-6 | How are closed-but-blocked nodes and hidden blockers presented? (LC-26) | Keep reporting; add flags |
| OD-7 | Op names; a new event kind; the gate interface for #8 (LC-12, LC-34) | No workflow events; #8 decides gates |
| OD-8 | Legacy mapping and old-reader policy (CM-10, CM-11) | Default Included; Close never mapped (compatibility C1–C6) |
| OD-9 | Offer the personal layer? Where is it stored? | Offer; agent-local, outside the journal and `_config` |
| OD-10 | Physical erasure and retention (LC-33) | Separate ADR |
| OD-11 | Edge participation under replacement or update | Answered as a proposal by edge D7; remainder ED-9 |
| OD-12 | Naming: Included/Excluded vs active/inactive | Included/Excluded |
| OD-13 | Is per-node exclusion independent of domain state required, or do domain views suffice? | Required (assistant recommendation) |
| OD-14 | Does LC-17 mean *restore re-includes* or *restore yields the never-hidden counterfactual*? | Re-includes |

### 6.3 Edge-identity decisions (ED; [edge-identity-adr.md](edge-identity-adr.md))

| ID | Question | Proposed default |
| :-- | :-- | :-- |
| ED-1 | I2 (recommended), I1 (status quo) or I3 (rejected)? | I2-imm-key |
| ED-2 | Mutable or immutable endpoints/type? (immutability **not approved**) | Immutable, as a proposal |
| ED-3 | Accept the REPL-1 fork, or add a dedupe rule? | Accept |
| ED-4 | Offer a whole-map replace op as well as per-key ops? | No |
| ED-5 | Per-path nested payload registers? | Unresolved; top-level keys only |
| ED-6 | Key removal vs JSON null on the wire | Distinct |
| ED-7 | Restore payload ownership | Presence-only restore |
| ED-8 | Remove vs concurrent update | Removal stands; payload absorbed |
| ED-9 | Participation carry-over on replacement under a concurrent exclusion | Unresolved |
| ED-10 | A forward lineage link from a replaced instance | Unresolved |
| ED-11 | Payload/participation edits on edges into tombstoned targets (with OD-3) | Allowed if `from` is live |
| ED-12 | Future-reader treatment of a legacy or crafted same-ID `EdgeAdd` | R-compat (compatibility C4) |
| ED-13 | Op names, version gate, old-reader policy | compatibility C6–C7 |

### 6.4 Compatibility decisions (CD; [compatibility.md](compatibility.md))

| ID | Question | Proposed default |
| :-- | :-- | :-- |
| CD-1 | Git marker: chunk v2 only, or WAL meta / snapshot too? | Chunk v2 + snapshot version; WAL meta per the F9 fix |
| CD-2 | Decouple the journal version from the envelope version (see PD-5) | Decouple |
| CD-3 | Refusal scope: whole store or per namespace? | Whole store, until cross-namespace readiness is analysed |
| CD-4 | Offer a preserve-opaque read-only mode? | Not by default |
| CD-5 | Capability negotiation for sync | Advertise the maximum format; refuse to send newer chunks |
| CD-6 | Downgrade path | None (one-way) |
| CD-7 | R-compat or quarantine for endpoint-changing legacy replays | R-compat |
| CD-8 | May `_config` nodes carry participation? | Allowed; ignored by resolution |
| CD-9 | Node facade `query` default under P-LIST | Keep today's default; opt-in filter |

Count: 8 PD + 14 OD + 13 ED + 9 CD = **44 decision points**. Every decision-question requirement
cites at least one of them (verified by `design/traceability_check.py`).

## 7. Follow-up bugs (recorded, NOT fixed)

Each has a runnable reproducer in `probes/tests/`. Bead ids are from the local tracker, which the
Issue 5.1 reviewer confirmed. No bead was written by this issue.

| ID | Bead | Defect (measured) | Reproducer | Gates |
| :-- | :-- | :-- | :-- | :-- |
| F1 | `pim-jl8` | A same-ID `EdgeAdd` with a changed `to` leaves a stale `edges_in(old_to)` entry. Readiness still blocks the old target, and the fold is order-dependent | baseline `ei004` (S-EI-004) | Edge D9 precondition; LC-18/EI-11 |
| F2 | `pim-fqy` | Merged parent cycle: `cycles` lists 1 node per cycle, and a child can be reported ready depending on id order | baseline `lc045` (S-LC-045) | ADR 0004 / readiness doc contradiction |
| F3 | `pim-pw6` | A merged `blocks` cycle is not reported in `cycles` | baseline `ei017` (S-EI-017) | Contradicts ADR 0004 `0004:66-68` |
| F4 | `pim-7mk` | SQLite open runs a pragma and DDL in a newer DB before refusing it (variants b and c) | compatibility `cm002_sqlite_version` | PD-4; T3 |
| F5 | `pim-2ir` | An unversioned DB is silently adopted as v1 | `cm002_sqlite_version` (d) | T4 |
| F6 | `pim-xcs` | No fail-closed: a stale handle appends after poison; Git sync imports undecodable chunks | `cm003_sqlite_unknown_op`, `cm005_git_sync` | T5 |
| F7 | `pim-iuj` | Unknown fields are dropped silently; decoded creates may not re-hash to their id | `cm003_sqlite_unknown_field`, `cm003_git_unknown` | Compatibility C5; T8 |
| F8 | `pim-71s` | An undecodable v1 snapshot is fatal, while a meta-mismatched one is skipped | `cm004_git_versions` (d) | T6 |
| F9 | `pim-18x` | A newer WAL meta passes a fast-forward pull but is refused on a diverged pull, after staging refs are written | `cm005_git_sync` | CD-1; T5 |

## 8. Implementation remainder for #7 (scoped; NOT started)

This scope belongs to a separate, operator-authorized implementation plan (PD-7). Nothing here
was started. #7 stays open until that work lands.

### 8.1 Prerequisites (before any writer emits a new op)

1. Operator decisions PD-1…PD-3 (or recorded revisions). At minimum OD-1, OD-2, OD-3, OD-13,
   OD-14, ED-1, ED-2, CD-1, CD-2 (PD-5) and CD-6.
2. **F1 index repair** (edge D9). Moving `edges_in` on endpoint change is required by EI-11 even
   under I2-imm.
3. **Fail-closed versioning** (compatibility C7.3–C7.6):
   - read the version read-only before pragma/DDL (F4);
   - refuse unversioned non-empty DBs (F5);
   - refuse appends after a replay failure, and validate before importing on sync (F6, F9);
   - fall back to the WAL when a snapshot cannot be decoded (F8).
4. **Split the journal version from the envelope** (PD-5/CD-2) and put the **core
   `Store::apply` version gate** in place (PD-6).
5. A written **fleet rollout procedure**: upgrade every replica, then upgrade the store (PD-4).
6. Decide whether F2/F3 are fixed in code or the ADR 0004 text is corrected (a separate
   decision).

### 8.2 Implementation obligations

- **Lifecycle (lifecycle-adr Implementation status 1–9):**
  - two new ops (node and edge participation);
  - no additive fields;
  - P-CAND and P-EXPLAIN in readiness, with the satisfaction function unchanged;
  - edge participation keyed by `EdgeId` after F1;
  - tombstone satisfaction (LC-25) unchanged unless OD-3 changes it, which needs a D7 analysis;
  - CLI, facade and Python surfaces;
  - legacy default Included, Close never mapped;
  - the production-level P-SAT probe (item 9).
- **Edge identity (edge-identity-adr Implementation status 1–5):**
  - `EdgeSetKey` and `EdgeRestore` (and `EdgeRetarget`/`EdgeRetype` only if ED-2 is mutable);
  - no change to `EdgeAdd`/`EdgeRemove` bytes;
  - the gate first;
  - per-key payload registers seeded at the birth stamp;
  - post-patch validation of AppSpec-required props;
  - the cycle check on replacement.
- **Compatibility (C1–C12):**
  - read-time defaults, with no migration writes;
  - R-compat for same-ID `EdgeAdd`;
  - refuse unknown ops;
  - a one-way upgrade that writes only the format marker;
  - no trigger or dereference during migration, rebuild or sync;
  - additive output keys only;
  - regenerated Python schema/models (`crates/pim-py/schema/`, `gen_models.py`);
  - facade `query` default per CD-9.

### 8.3 Test obligations (compatibility C13)

| # | Obligation |
| :-- | :-- |
| T1 | Real old-binary × new-binary matrix on SQLite and Git, including sync both ways, using the frozen fixtures |
| T2 | New reader over `fixtures/legacy/*`: projection == `projection.json`, 64/64 bytes, 36/36 ids, 0 writes |
| T3 | F4: a format-2 DB opened by the gated reader stays byte-identical (every S-CM-002 tamper variant) |
| T4 | F5: an unversioned non-empty DB is refused |
| T5 | F6/F9: apply after a replay failure is refused; sync refuses undecodable or newer chunks before moving refs or writing staging refs |
| T6 | F8: an undecodable snapshot falls back to the WAL |
| T7 | ED-12 R-compat on real replay, with an index check after every permutation |
| T8 | No new field on any existing op; the `Op`/`Iota` schema diff adds variants only |
| T9 | Upgrade, migration, rebuild and sync dispatch 0 triggers and 0 dereferences (with a network monitor for URL refs) |
| T10 | Binding-parity recipe re-run with the new fields; Python round-trip; facade `query`/`parse_mutation` with the new ops |
| T11 | CLI JSON consumers (including the shipped `skills/` pim skill) tolerate the additive keys |
| T12 | If OD-1 = A3: today's reader against an AppSpec that has a derivation table |
| T13 | The gate is enforced in core `Store::apply` for every surface (CLI, facade, `PimStore`, `pim.Store`) |
| T14 | The mixed-version fleet rollout procedure is exercised end to end |

Additional obligations from this plan:

- **P-SAT production probe** (lifecycle item 9): every role and gate kind, both layers, node and
  edge, with a mutation control.
- **Re-run the scenario sets as real tests:** S-LC (excluded rows), S-EI (I2 rows) and S-CM
  model rows. These replace the model cells.
- **Regression tests for F2/F3** once they are decided.

### 8.4 Out of scope here and later

- #8 gate redesign and #9 portability.
- **plan-003 encryption, which remains scoping.**
- Resolver implementation (ADR 0013 boundary preserved).
- Skill changes.
- Physical erasure (OD-10).

## 9. Boundaries held by this plan (measured)

- No production change: `git diff --stat e0d3abc -- crates apps Cargo.toml Cargo.lock
  rust-toolchain.toml scripts examples skills` prints nothing. Root `Cargo.lock` sha256 is
  unchanged (`1dafbd41…8e8145`). `docs/adr` is unchanged ([validation.md](https://github.com/dixson3/pim/blob/main/docs/plans/plan-006-james-dixson-f3ddb6/evidence/validation.md) §4).
- No ADR is accepted (validation.md §5). No implementation was started. No push. No upstream or
  bead write.
- #7 stays **OPEN** with this remainder recorded. Closing it requires the implementation plan.
- SC6 discharges only after the fresh final handoff review
  (`evidence/final-handoff-review.md`, commissioned by the coordinator). This package does not
  claim that SC6 is discharged.
