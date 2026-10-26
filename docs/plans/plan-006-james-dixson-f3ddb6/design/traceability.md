---
type: Design
okf_spec: OKF-PLAN
description: Bidirectional traceability for plan-006 (Issue 5.2) - every LC/EI/CM requirement to ADR clauses, scenarios, probe cases, result, decision and SC; every scenario back to requirements and disposition; every SC to issues and evidence; accepted-ADR provisions reused vs proposed partial supersession. Generated and verified by design/traceability_check.py.
---
# Traceability map (plan-006, Issue 5.2)

**Status:** proposed design artefact. The ADRs and contracts it maps are all `Status: proposed`
(NOT accepted). See [decision-package.md](decision-package.md) §2 for approval provenance.

Sources:

- requirement IDs: [grounding.md](grounding.md) §7;
- scenario IDs: [scenario-matrix.md](scenario-matrix.md) §5;
- clauses:
  - `lifecycle` = [lifecycle-adr.md](lifecycle-adr.md);
  - `policy` = [policy-matrix.md](policy-matrix.md);
  - `edge` = [edge-identity-adr.md](edge-identity-adr.md);
  - `compat` = [compatibility.md](compatibility.md);
- decision IDs: OD-n (lifecycle), ED-n (edge), CD-n (compat), PD-n
  ([decision-package.md](decision-package.md) §6.1);
- probe cases: the `CASE` lines of the four fresh-temp runs recorded in
  [evidence/validation.md](https://github.com/dixson3/pim/blob/main/docs/plans/plan-006-james-dixson-f3ddb6/evidence/validation.md) §1.

## 1. How the map is built and verified

`design/traceability_check.py` is a stdlib-only Python script (run with `uv run --no-project`).
It reads the sources above and the saved stdout of `run.sh <target>` for the four targets. It
then:

1. **generates** every table in §4;
2. **verifies**, failing on any violation, that:
   - every LC/EI/CM requirement has exactly one forward row;
   - every clause token it cites occurs in the cited document;
   - every scenario a requirement cites is defined, and every requirement a scenario cites is
     defined;
   - every scenario has a disposition in the ADR/evidence tables;
   - every scenario has at least one passing probe `CASE`, or recorded validation evidence (only
     S-CM-012: the binding-parity recipe);
   - every baseline or candidate-invariant requirement reaches at least one passing probe case
     (or validation evidence);
   - every decision-question requirement cites at least one **defined** decision ID (OD/ED/CD/PD);
   - each probe log is a passing run with `CASES <t>=n`, n > 0;
3. in `check` mode, also asserts that the text between the `GENERATED` markers below is
   byte-identical to a fresh generation.

The hand-authored part is the LC clause mapping (`LC_MAP` in the script), which resolves
R5.1-C4. EI and CM rows are copied from the ADRs' own traceability tables. Everything else is
derived.

**Commands and output (measured, 2026-10-26).** Run from the plan bundle; probe logs come from
the runs in validation.md §1.

```text
$ uv run -q --no-project python design/traceability_check.py generate --logs /tmp/p6-val/probes > /tmp/p6-val/gen.md
requirements: LC 35/35, EI 20/20, CM 14/14; scenarios: S-LC 45, S-EI 19, S-CM 14 (with probe cases 77, validation-only 1); decision IDs known 44; errors 0
$ uv run -q --no-project python design/traceability_check.py check --logs /tmp/p6-val/probes ; echo rc=$?
requirements: LC 35/35, EI 20/20, CM 14/14; scenarios: S-LC 45, S-EI 19, S-CM 14 (with probe cases 77, validation-only 1); decision IDs known 44; errors 0
rc=0
```

| Count | Value |
| :-- | :-- |
| Requirements mapped (forward) | 69 of 69 (LC 35, EI 20, CM 14); **0 missing** |
| Scenarios mapped (reverse) | 78 of 78 (S-LC 45, S-EI 19, S-CM 14); **0 missing** |
| Scenarios with ≥1 passing probe case | 77; the remaining 1 (S-CM-012) is covered by the binding-parity validation run |
| Requirement classes | baseline 27 (LC 12, EI 8, CM 7), candidate-invariant 21 (LC 11, EI 6, CM 4), decision-question 21 (LC 12, EI 6, CM 3); every decision question cites a defined decision ID |
| Decision IDs defined | 44 (PD 8, OD 14, ED 13, CD 9) |
| Errors | 0 |

Without `--logs`, the script checks only the document-level properties, and probe counts come
out as `none`. So `check` without logs fails the generated-section comparison (measured:
`errors 1`). Re-run the four targets first (validation.md §1) and pass their stdout dir.

**Checker controls (measured, on a temporary copy of `design/` and `evidence/`, removed
afterwards; no repository file was edited):**

| Control | Mutation | Result |
| :-- | :-- | :-- |
| NC-T1 | Delete the `LC-30` entry from `LC_MAP` | rc 1: `ERROR LC-30: no LC_MAP entry` (and the generated section differs); `LC 34/35` |
| NC-T2 | Delete the `PD-1` row from decision-package.md | rc 1: 6 errors `LC-13/24/29/30/31/32: decision PD-1 is not defined in any decision table` |

## 2. R5.1-C4: LC requirements dispositioned by ID

The independent review found two gaps:

- LC-02, LC-03, LC-11 and LC-30 appeared in no design or evidence document other than grounding
  and the scenario matrix;
- 19 LC IDs, including the decision questions LC-29, LC-30, LC-31 and LC-32, were never cited
  by ID in the lifecycle ADR.

Table F1 (§4) maps all 35 by ID. The ones the review named:

| Req | Disposition (from F1) |
| :-- | :-- |
| LC-02 | Baseline, measured (S-LC-012/019/024). The facade `query` core-status default is CD-9 |
| LC-03 | Baseline, measured (S-LC-019/021). Unchanged by the proposal; precedence is OD-5 |
| LC-11 | Baseline, measured (S-LC-022). Unchanged; participation is also available on raw namespaces (lifecycle D4) |
| LC-29 | Decision question. Proposed answer: lifecycle D4 under A2 (no participation change on a version change). Decided with OD-1/OD-14/PD-1. The reverse rebind is not modelled (U10) |
| LC-30 | Decision question. Proposed answer: lifecycle D4 (participation available, default Included, still no `ready`). There is no dedicated OD; it is decided by PD-1 (acceptance of the lifecycle ADR) |
| LC-31 | Decision question. Not applicable under A2. Under A3 only static precedence is admissible (PG-8; S-LC-038). Decided with OD-1/OD-14/PD-1 |
| LC-32 | Decision question. Proposed answer: independent edge participation (lifecycle D3, edge D7; P-NORMAL for incident edges). Decided by OD-11 (proposed answer edge D7), ED-9, ED-11, PD-1, PD-2 |

The lifecycle ADR itself was **not** edited to add an ID-level LC table. This map is that table,
which keeps the reviewed ADR text unchanged for the final handoff review. The edge ADR and the
compatibility contract already carry their own EI and CM tables; F2 and F3 copy them.

## 3. Accepted-ADR provisions reused vs proposed partial supersession

Consolidated from [grounding.md](grounding.md) §2 and the three proposed documents'
supersession tables. **None of these is applied. `docs/adr/` is unchanged.** "Proposed partial
supersession" takes effect only on operator acceptance (PD-1…PD-3) plus implementation.

| Accepted provision | Disposition | Proposed by |
| :-- | :-- | :-- |
| ADR 0002 content-hash ids: sha256 of the zeroed creating iota, `at` excluded (`0002:30-38`) | **Reused.** It becomes the lifelong edge instance id. Creation iotas are never rewritten | edge D2; compat C1, C5 |
| ADR 0002 namespaces, tenant isolation, cross-namespace edges (`0002:80-96`) | **Reused.** Edge ops are bound to the birth namespace | edge D10; lifecycle P-TENANT |
| ADR 0002 "Live means not tombstoned, including closed and app-inactive" (`0002:67-75`) | **Reuse / clarification.** Live also includes Excluded nodes | lifecycle supersession table |
| ADR 0002 same ids on every backend (`0002:119-121`) | **Reused** (CM-07; measured S-CM-001/006) | compat C1 |
| ADR 0003 core knows only open/closed; AppSpec validates at apply only, replay total (`0003:32-37`, `0003:46-49`) | **Reused** (G-P4; compat C12) | lifecycle D1; compat C12 |
| ADR 0003 audit clarification: core status and `props.status` are not independent dimensions; no lifecycle primitive approved (`0003:71-76`) | **Proposed partial supersession**: participation is added as an independent dimension. Core-closed precedence itself is **not** superseded (OD-5) | lifecycle supersession table |
| ADR 0003 per-namespace AppSpec; stricter spec is lint, not replay (`0003:82-83`, `0003:89-91`) | **Reused** (LC-29; S-CM-013) | lifecycle D4 |
| ADR 0004 `EdgeId` = birth hash of `EdgeAdd` (`0004:29-32`) | **Reused** as the lifelong id | edge D2 |
| ADR 0004 removal = tombstone of presence, `(stamp, present)` LWW (`0004:36-40`) | **Proposed partial supersession (additive)**: participation is distinguished from presence (lifecycle); an identity-preserving restore is added (edge D6) | lifecycle, edge |
| ADR 0004 props LWW as a whole; same-ID add on replay not a public update API (`0004:41-46`) | **Proposed partial supersession**: per-key payload and restore ops. Replay of a same-ID add follows R-compat (ED-12) | edge D5, D6; compat C4 |
| ADR 0004 edge props not merged per field (`0004:72-73`) | **Proposed partial supersession**: per-top-level-key LWW | edge D5 |
| ADR 0004 audit clarification, options A/B/C, none selected (`0004:78-102`) | **Proposed resolution** of an open question: recommend B (I2-imm-key), reject C. Selection still needs PD-2 | edge ADR |
| ADR 0004 structural rules (`0004:59-60`) | **Reused** for births and restores | edge D6, D12 |
| ADR 0004 "readiness reports merged blocking cycles" (`0004:66-69`) | **Not superseded.** It is **contradicted by measurement** (F3; F2 for parent cycles), and needs a separate decision | grounding EI-08 annotation |
| ADR 0004 "edge removal does not delete history" (`0004:70-71`) | **Reused** (P-HIST, P-AUDIT) | lifecycle D2 |
| ADR 0009 Close/GateResolved event definitions; local-only triggers; rebuild fires none (`0009:29-31`, `0009:53-55`, `0009:99-100`) | **Reused**: participation and payload ops are not Close/GateResolved (G-P3; compat C10) | lifecycle, compat |
| ADR 0009 D7 pour-key reconcile tombstones duplicate roots (`0009:77-83`) | **Reused, unchanged**. A change to LC-25 (OD-3) needs a D7 consequence analysis (U5) | lifecycle Implementation status 6 |
| ADR 0012 active binding = open binding node; rebinding closes (`0012:61-64`) | **Reused**: Close = inactive binding is never mapped to Excluded; resolution ignores participation (CD-8) | compat C3 |
| ADR 0012 unbound/raw namespaces (`0012:79-81`, `0012:93-95`) | **Reused**: participation is available there (LC-30) | lifecycle D4 |
| ADR 0012 cross-namespace edges, source-spec validation; one spec per store (`0012:104-110`, `0012:161`) | **Reused**. Destination-spec readiness is OD-4 | lifecycle, edge D10 |
| ADR 0012 provenance `[readiness]` (accepted and retracted done) (`0012:234-241`) | **Reused**: done stays app-declared (LC-15) | lifecycle D5 |
| ADR 0012 bindings mirror payload; legacy `PimStore`/`pim.Store` retained (`0012:294-302`) | **Reused**. The version gate must cover them (PD-6, T13) | compat C7.2, C11 |
| ADR 0013 pointer-only references; no fetch during apply/fold/rebuild/sync (`0013:29-37`, `0013:42-48`, `0013:55-57`) | **Reused**: history, audit and citations never dereference | lifecycle P-HIST/P-AUDIT; edge D3, D10; compat C10 |
| `docs/architecture.md:51-60` op list; `:81-84` "no identity-preserving edge update" | **Consequential edit** after acceptance and implementation only | lifecycle, edge |

## 4. Generated tables

The tables between the markers are script output. Do not hand-edit; regenerate.

<!-- GENERATED:BEGIN -->
### F1. Lifecycle requirements (LC-01…LC-35)

| Req | Class | ADR clause(s) | Scenarios | Probe cases (target count) | Result | Disposition / decision | SC |
| :-- | :-- | :-- | :-- | :-- | :-- | :-- | :-- |
| LC-01 | baseline | lifecycle C2; lifecycle OD-5 | S-LC-019, S-LC-020 | baseline 2, lifecycle_models 28 | measured: core `closed` wins; Set status=open after Close leaves effective closed | evidence; any change is OD-5 | SC1, SC2, SC3 |
| LC-02 | baseline | lifecycle C12; lifecycle P-LIST; compat C11; compat CD-9 | S-LC-012, S-LC-019, S-LC-024 | baseline 3, lifecycle_models 56 | measured: `--status` = effective, `--open/--closed` and facade `query` = core, tombstones omitted | evidence; facade default is CD-9 | SC1, SC2, SC3, SC5 |
| LC-03 | baseline | lifecycle C2; lifecycle S-LC-021; lifecycle OD-5 | S-LC-019, S-LC-021 | baseline 2, lifecycle_models 28 | measured: closed->Close, from core-closed->Set+Reopen, else Set; reopen sets initial status; direct Set status=closed fires no Close | evidence; unchanged by the proposal | SC1, SC2, SC3 |
| LC-04 | baseline | lifecycle C3; lifecycle P-CAND | S-LC-001, S-LC-002, S-LC-043 | baseline 4, lifecycle_models 56 | measured S-LC-001/002/043; model: unchanged in every candidate | evidence | SC1, SC2, SC3 |
| LC-05 | baseline | lifecycle C4; lifecycle C5; lifecycle P-SAT; lifecycle D5 | S-LC-001, S-LC-003, S-LC-004, S-LC-042 | baseline 6, lifecycle_models 112 | measured: tombstoned satisfies, missing unsatisfied; model both tombstone settings | evidence; tombstone part is OD-3 | SC1, SC2, SC3 |
| LC-06 | baseline | lifecycle C11; lifecycle D6; lifecycle P-EXPLAIN | S-LC-018 | baseline 1, lifecycle_models 28 | measured S-LC-018 blocked=true, not a candidate; model S in all 6 candidates | evidence; presentation is OD-6 | SC1, SC2, SC3 |
| LC-07 | baseline | lifecycle D1; lifecycle G-P2; lifecycle G-P4; lifecycle P-MUT; policy PG-2 | S-LC-003, S-LC-034, S-LC-039, S-LC-044 | baseline 4, lifecycle_models 112 | measured: 12 local ops + incoming edge rejected (`conflict`); replay materializes; no untombstone op | evidence; erasure is OD-10 | SC1, SC2, SC3 |
| LC-08 | baseline | lifecycle C6; lifecycle P-INSPECT; edge D12 | S-LC-011, S-LC-017, S-EI-019 | baseline 3, lifecycle_models 28 | measured: full-id inspection of tombstoned nodes; edges and index entries kept | evidence | SC1, SC2, SC3, SC4 |
| LC-09 | baseline | lifecycle C7; lifecycle P-HIST; edge D6 | S-LC-014 | baseline 2, lifecycle_models 28 | measured: removed edge leaves both indexes; journal keeps it; model history follows it | evidence | SC1, SC2, SC3, SC4 |
| LC-10 | baseline | lifecycle C10; lifecycle OD-4; policy C2 | S-LC-025 | baseline 1, lifecycle_models 28 | measured S-LC-025: issue spec interprets the prov target (blocked) | evidence; destination-spec alternative is OD-4 | SC1, SC2, SC3 |
| LC-11 | baseline | lifecycle C1; lifecycle S-LC-022; lifecycle D4 | S-LC-022 | baseline 1 | measured S-LC-022: bound rule close -> `unknown_status`; `--raw` close ok | evidence; unchanged by the proposal | SC1, SC2, SC3 |
| LC-12 | baseline | lifecycle C13; lifecycle G-P3; compat C10 | S-LC-029, S-CM-010 | baseline 1, lifecycle_models 28, compatibility 2 | measured: local Close 1 trigger, sync+rebuild 0; model: participation fires none | evidence; new event kind is OD-7 | SC1, SC2, SC3, SC5 |
| LC-13 | candidate-invariant | lifecycle P-SAT; policy PG-1; lifecycle ORACLE-001 | S-LC-005, S-LC-010, S-LC-045, S-LC-015 | baseline 2, lifecycle_models 113 | model: A2/A3 S in every configuration (definitional under P-SAT, R5.1-C2); A1-shared V (S-LC-010@i1g1), A1d V, ORACLE-001 V; production probe owed (lifecycle Implementation status item 9) | evidence (model); acceptance PD-1 | SC1, SC2, SC3 |
| LC-14 | candidate-invariant | lifecycle P-INSPECT; lifecycle P-HIST | S-LC-011, S-LC-012, S-LC-013 | baseline 3, lifecycle_models 84 | measured (X2) + model S in all 6 candidates | evidence | SC1, SC2, SC3 |
| LC-15 | candidate-invariant | lifecycle D5; lifecycle C8; lifecycle C9 | S-LC-008, S-LC-013, S-LC-023, S-LC-012 | baseline 4, lifecycle_models 112 | measured S-LC-023 accepted and retracted both done; model A1-shared V (hide overwrites domain state) | evidence | SC1, SC2, SC3 |
| LC-16 | candidate-invariant | lifecycle G-P1; lifecycle D5; compat C2; policy PG-6 | S-LC-033, S-CM-008 | lifecycle_models 28, compatibility 1 | model S-LC-033 A2/A3 S, A1 V; S-CM-008 M1 Close->Excluded V | evidence | SC1, SC3, SC5 |
| LC-17 | candidate-invariant | lifecycle G-P1; lifecycle G-P2; lifecycle OD-14 | S-LC-031, S-LC-039 | baseline 1, lifecycle_models 56 | model: A2 S in all 4 configurations; A3 V under issue v2 (S-LC-039, restore reverts to derived) | evidence; reading of LC-17 is OD-14 | SC1, SC2, SC3 |
| LC-18 | candidate-invariant | lifecycle D1 | S-LC-031, S-LC-032, S-LC-033, S-LC-035 | baseline 1, lifecycle_models 84 | model: 720 orderings converge (S-LC-032); measured Close/Reopen equal-lamport LWW (S-LC-035) | evidence | SC1, SC2, SC3 |
| LC-19 | candidate-invariant | lifecycle P-AUDIT; compat C10; compat K7 | S-LC-029, S-LC-030, S-CM-006 | baseline 3, lifecycle_models 56, compatibility 1 | measured: 7 cold-rebuild projections equal, 0 triggers; URL non-access inferred | evidence | SC1, SC2, SC3, SC5 |
| LC-20 | candidate-invariant | lifecycle P-TENANT | S-LC-004, S-LC-026, S-LC-027 | baseline 3, lifecycle_models 84 | measured S-LC-026/027 (R1; R5/R6 inferred) + model S | evidence | SC1, SC2, SC3 |
| LC-21 | candidate-invariant | policy C3; edge D10 | S-LC-025, S-EI-015 | baseline 2, lifecycle_models 28, edge_models 7 | measured S-LC-025, S-EI-015 (same id in both views) | evidence | SC1, SC2, SC3, SC4 |
| LC-22 | candidate-invariant | lifecycle G-P5; lifecycle D3 | S-LC-037 | lifecycle_models 29 | model S-LC-037 all candidates + `S-LC-037[A2-layered]` | evidence; storage location is OD-9 | SC1, SC3 |
| LC-23 | decision-question | lifecycle P-CAND | S-LC-005, S-LC-015, S-LC-016 | lifecycle_models 85 | model reports `ready_all` vs `ready_default` | decision OD-2, OD-13 | SC1, SC3 |
| LC-24 | decision-question | lifecycle Decision (proposed); lifecycle OD-1; lifecycle OD-13; lifecycle A1-views-only | S-LC-005, S-LC-012, S-LC-013, S-LC-037, S-LC-038 | baseline 2, lifecycle_models 142 | model: 1070 cases, 4 configurations (A2 0 V everywhere, A3 2/1 V under issue v2, A1-shared 8-11 V) | decision OD-1, OD-13, PD-1 | SC1, SC2, SC3 |
| LC-25 | decision-question | lifecycle D5; lifecycle OD-3 | S-LC-003, S-LC-042 | baseline 3, lifecycle_models 56 | measured: tombstoned unfinished blocker releases dependents; model both settings | decision OD-3 | SC1, SC2, SC3 |
| LC-26 | decision-question | lifecycle D6; lifecycle P-EXPLAIN | S-LC-018 | baseline 1, lifecycle_models 28 | measured + model S-LC-018 | decision OD-6 | SC1, SC2, SC3 |
| LC-27 | decision-question | lifecycle OD-5 | S-LC-019, S-LC-020 | baseline 2, lifecycle_models 28 | measured S-LC-019/020; not modelled | decision OD-5 | SC1, SC2, SC3 |
| LC-28 | decision-question | lifecycle OD-4; policy C2 | S-LC-025 | baseline 1, lifecycle_models 28 | measured source-spec; model both interpretations, participation neutral | decision OD-4 | SC1, SC2, SC3 |
| LC-29 | decision-question | lifecycle D4; compat C12; lifecycle OD-14 | S-LC-036, S-CM-013 | lifecycle_models 28, compatibility 1 | model: A2 0 nodes change, A3 1 node, A3lw V; reverse rebind v2->v1 not modelled (U10); measured S-CM-013 replay total | proposed answer lifecycle D4 under A2; decision OD-1, OD-14, PD-1 | SC1, SC3, SC5 |
| LC-30 | decision-question | lifecycle D4; policy C5 | S-LC-022, S-LC-028 | baseline 2, lifecycle_models 28 | measured S-LC-022/028 (no `ready`, raw writes unvalidated); model A2/A3 S, A1 N | proposed answer lifecycle D4 (participation available, default Included, still no `ready`); no dedicated OD: decided by PD-1 | SC1, SC2, SC3 |
| LC-31 | decision-question | lifecycle D4; policy PG-8; policy PG-10 | S-LC-038 | lifecycle_models 28 | model S-LC-038: A3 static S; A3lw V on S-LC-033/036/039 | n/a under A2; decision OD-1, OD-14, PD-1 | SC1, SC3 |
| LC-32 | decision-question | lifecycle D3; lifecycle P-NORMAL; edge D7; edge D12 | S-LC-015, S-LC-016, S-LC-017, S-EI-014 | baseline 1, lifecycle_models 56, edge_models 6 | model S-LC-015/016 A2/A3 S, A1 V; measured S-LC-017; edge model S-EI-014 I2 S | decision OD-11 (proposed answer edge D7), ED-9, ED-11, PD-1, PD-2 | SC1, SC2, SC3, SC4 |
| LC-33 | decision-question | lifecycle D5; lifecycle G-P2; lifecycle OD-10 | S-LC-034, S-LC-041 | baseline 1, lifecycle_models 56 | measured S-LC-041 (no untombstone); model S-LC-034 | decision OD-10 | SC1, SC2, SC3 |
| LC-34 | decision-question | lifecycle P-MUT; lifecycle OD-7 | S-LC-009, S-LC-039 | baseline 1, lifecycle_models 56 | model S-LC-039 A2 S, A1 V; S-LC-009 exclusion is not a gate predicate | decision OD-7 (gate interface to #8) | SC1, SC2, SC3 |
| LC-35 | candidate-invariant | lifecycle P-AUDIT | S-LC-027, S-LC-040 | baseline 2, lifecycle_models 56 | measured S-LC-040 + model S | evidence | SC1, SC2, SC3 |

### F2. Edge-identity requirements (EI-01…EI-20)

Clause and evidence/decision cells are copied from the edge-identity-adr.md traceability table (prefix `edge`).

| Req | Class | ADR clause(s) | Scenarios | Probe cases (target count) | Evidence or decision (from the ADR) | SC |
| :-- | :-- | :-- | :-- | :-- | :-- | :-- |
| EI-01 | baseline | edge D2 (birth hash unchanged) | S-EI-001, S-CM-001 | baseline 1, compatibility 7 | S-EI-001, S-CM-001 (measured); MIG-001[I2] (model) | SC1, SC2, SC4, SC5 |
| EI-02 | baseline | edge D2 (local apply derives id) | S-EI-002, S-EI-018 | baseline 2 | S-EI-002, S-EI-018 (measured) | SC1, SC2, SC4 |
| EI-03 | baseline | edge D8 (legacy same-ID add rule), D6 (restore is a new op) | S-EI-003 | baseline 1 | S-EI-003 (measured); `S-EI-004[legacy-replace fixed-index]` (model); decision **ED-12** | SC1, SC2, SC4 |
| EI-04 | baseline | edge D5 (proposed per-key supersession) | S-EI-007 | baseline 1, edge_models 6 | S-EI-007 (measured E4; model I2-imm-key S) | SC1, SC2, SC4 |
| EI-05 | baseline | edge D9 (F1 precondition) | S-EI-004 | baseline 1, edge_models 8 | S-EI-004 (measured, F1 confirmed); `ORACLE-EI-001`, `[legacy-replace fixed-index]` (model) | SC1, SC2, SC4 |
| EI-06 | baseline | edge Implementation status 1, 4 (new ops; facade surfaces) | S-EI-018 | baseline 1 | S-EI-018 (measured); decision **ED-13** | SC1, SC2, SC4 |
| EI-07 | baseline | edge D12 | S-EI-013, S-EI-019 | baseline 2, edge_models 6 | S-EI-013, S-EI-019 (measured); S-EI-013 (model, all S) | SC1, SC2, SC4 |
| EI-08 | baseline (partly contradicted, measured) | edge D11 | S-EI-017, S-LC-045, S-EI-012 | baseline 2, lifecycle_models 28, edge_models 6 | S-EI-012 (model); S-EI-017 (measured, F3) | SC1, SC2, SC3, SC4 |
| EI-09 | candidate-invariant | edge D1 | S-EI-005, S-EI-010 | baseline 2, edge_models 12 | S-EI-005 (measured; model I2 S), S-EI-014 PART-2 (model I2 S); S-EI-010 fork **ED-3** | SC1, SC2, SC4 |
| EI-10 | candidate-invariant | edge D2 (never rewrite creation iotas; legacy ids valid) | S-EI-001, S-CM-001 | baseline 1, compatibility 7 | MIG-001[I2] 8/8 (model over frozen fixtures); S-CM-001 (measured) | SC1, SC2, SC4, SC5 |
| EI-11 | candidate-invariant | edge D9, D4 | S-EI-004, S-EI-011, S-EI-016 | baseline 1, edge_models 20 | S-EI-011, S-EI-016 (model, index check after every fold); `ORACLE-EI-002` (model) | SC1, SC2, SC4 |
| EI-12 | candidate-invariant | edge D8 | S-EI-009, S-EI-016 | edge_models 12 | S-EI-009, S-EI-016 (model I2 S) | SC1, SC4 |
| EI-13 | candidate-invariant | edge D3 | S-EI-006 | edge_models 6 | S-EI-006 (model I2 S) | SC1, SC4 |
| EI-14 | candidate-invariant | edge D10 | S-EI-015 | baseline 1, edge_models 7 | S-EI-015 (measured; model I2 S); `S-EI-015[I3-nsless-key]` (model V) | SC1, SC2, SC4 |
| EI-15 | decision-question | edge D2/D4 recommend I2-imm | S-EI-006, S-EI-010, S-EI-014 | baseline 1, edge_models 18 | Options table; decision **ED-1** | SC1, SC2, SC4 |
| EI-16 | decision-question | edge D1 (assertion instance) | S-EI-005, S-EI-006 | baseline 1, edge_models 12 | S-EI-005, S-EI-006 (model); decision **ED-1** | SC1, SC2, SC4 |
| EI-17 | decision-question | edge D4 (immutable, proposed) | S-EI-011, S-EI-012 | edge_models 12 | S-EI-010, S-EI-011, S-EI-012 (model); decision **ED-2** | SC1, SC4 |
| EI-18 | decision-question | edge D5 | S-EI-007, S-EI-008 | baseline 1, edge_models 12 | S-EI-007, S-EI-008 (model); decisions **ED-4, ED-5, ED-6** | SC1, SC2, SC4 |
| EI-19 | decision-question | edge D6, D7 | S-EI-009, S-EI-014 | edge_models 12 | S-EI-009, S-EI-014 (model); decisions **ED-7, ED-8, ED-9** | SC1, SC4 |
| EI-20 | decision-question | edge D12 | S-EI-013 | baseline 1, edge_models 6 | S-EI-013 (measured + model); decision **ED-11** (with lifecycle OD-3) | SC1, SC2, SC4 |

### F3. Compatibility requirements (CM-01…CM-14)

Clause and evidence/decision cells are copied from the compatibility.md traceability table (prefix `compat`).

| Req | Class | ADR clause(s) | Scenarios | Probe cases (target count) | Evidence or decision (from the ADR) | SC |
| :-- | :-- | :-- | :-- | :-- | :-- | :-- |
| CM-01 | baseline | compat C7 (marker table), C7.3 | S-CM-002 | compatibility 2 | S-CM-002 (measured: refused at open); F4 counterexample to "before any write"; model `CM-09` G1 | SC1, SC5 |
| CM-02 | baseline | compat C6 | S-CM-003, S-CM-005 | compatibility 6 | S-CM-003, S-CM-005 (measured); `CAL-001` real decode refuses all 4 proposed ops (model calibration) | SC1, SC5 |
| CM-03 | baseline | compat C7 (marker table), C7.6 | S-CM-004 | compatibility 1 | S-CM-004 (measured); F8 recorded; CD-1 | SC1, SC5 |
| CM-04 | baseline | compat C7.5, C7.7 | S-CM-005 | compatibility 2 | S-CM-005 (measured: opaque transport, PW4); model `CM-09` G5; CD-5 | SC1, SC5 |
| CM-05 | baseline | compat C11 (envelope, node JSON) | S-CM-011 | compatibility 1 | S-CM-011 (measured); CD-2 (K10 source) | SC1, SC5 |
| CM-06 | baseline | compat C11 (facade, legacy native, Python models) | S-CM-012 | none | S-LC-024 (measured, baseline); source rows in C11; S-CM-012 recipe deferred to Issue 5.2 | SC1, SC5, SC6 |
| CM-07 | candidate-invariant | compat C1, C4 | S-CM-001, S-CM-006 | compatibility 8 | S-CM-001, S-CM-006 (measured); model `S-CM-001+CM-07[future-reader]`, `CM-CF-003`; T1, T2 | SC1, SC5 |
| CM-08 | candidate-invariant | compat C5 | S-CM-007 | compatibility 1 | model `S-CM-007` (calibrated with real pim_core); PW6 (measured) | SC1, SC5 |
| CM-09 | candidate-invariant | compat C7.3–C7.5 | S-CM-002, S-CM-003 | compatibility 6 | S-CM-002, S-CM-003, S-CM-005 (measured: does **not** hold today, F4/F6/F9); model `CM-09` G1–G5; T3–T5 | SC1, SC5 |
| CM-10 | decision-question | compat C6 | S-CM-003, S-CM-005, S-CM-009 | compatibility 7 | Proposed: refuse; model `CM-10` (ignore V); CD-3, CD-4 | SC1, SC5 |
| CM-11 | decision-question | compat C2, C3 | S-CM-008, S-CM-014 | compatibility 3 | Proposed mapping: none (read-time defaults); model `S-CM-008`, `S-CM-014`; measured S-CM-014; OD-1, OD-8, CD-8 | SC1, SC5 |
| CM-12 | candidate-invariant | compat C10 | S-CM-010 | compatibility 2 | S-CM-006+S-CM-010 (measured); model `S-CM-010`; T9 | SC1, SC5 |
| CM-13 | decision-question | compat C11 | S-LC-024, S-CM-012 | baseline 1 | Source analysis; CD-2, CD-9; T10, T11, T13; recipe in Issue 5.2 | SC1, SC2, SC5, SC6 |
| CM-14 | baseline | compat C12 | S-LC-044, S-EI-013, S-CM-013 | baseline 2, lifecycle_models 28, edge_models 6, compatibility 1 | S-CM-013 (measured); model `CM-CF-002` (G-P4) | SC1, SC2, SC3, SC4, SC5 |

### R1. Scenarios → requirements, cases, disposition

| Scenario | Requirements | Layer | Matrix target(s) | Probe cases (target count) | Disposition | SC |
| :-- | :-- | :-- | :-- | :-- | :-- | :-- |
| S-CM-001 | CM-07, EI-01, EI-10 | real | compatibility | compatibility 7 | covered | SC1, SC5 |
| S-CM-002 | CM-01, CM-09 | real | compatibility | compatibility 2 | covered-with-decision | SC1, SC5 |
| S-CM-003 | CM-02, CM-09, CM-10 | real | compatibility | compatibility 4 | covered | SC1, SC5 |
| S-CM-004 | CM-03 | real | compatibility | compatibility 1 | covered-with-decision | SC1, SC5 |
| S-CM-005 | CM-02, CM-04, CM-10 | real | compatibility | compatibility 2 | covered-with-decision | SC1, SC5 |
| S-CM-006 | CM-07, LC-19 | real | compatibility | compatibility 1 | covered | SC1, SC5 |
| S-CM-007 | CM-08 | model | compatibility | compatibility 1 | covered | SC1, SC5 |
| S-CM-008 | CM-11, LC-16 | model + doc | compatibility | compatibility 1 | covered | SC1, SC5 |
| S-CM-009 | CM-10 | model + doc | compatibility | compatibility 1 | covered | SC1, SC5 |
| S-CM-010 | CM-12, LC-12 | both | compatibility | compatibility 2 | covered | SC1, SC5 |
| S-CM-011 | CM-05 | real | compatibility | compatibility 1 | covered | SC1, SC5 |
| S-CM-012 | CM-06, CM-13 | real | compatibility (recipe in 5.2) | none; binding-parity recipe (evidence/validation.md §3) | deferred to Issue 5.2 by compatibility.md; recipe run in 5.2: PASS (15 steps identical; covers the `Pim` facade/bindings, not legacy `PimStore`/`pim.Store` or the facade `query` default) | SC1, SC6 |
| S-CM-013 | CM-14, LC-29 | real | compatibility | compatibility 1 | covered | SC1, SC5 |
| S-CM-014 | CM-11 | both | compatibility | compatibility 2 | covered-with-decision | SC1, SC5 |
| S-EI-001 | EI-01, EI-10 | real | baseline, compatibility | baseline 1 | real-only (model analogue in evidence §5) | SC1, SC2 |
| S-EI-002 | EI-02 | real | baseline | baseline 1 | real-only (model analogue in evidence §5) | SC1, SC2 |
| S-EI-003 | EI-03 | real | baseline | baseline 1 | real-only (model analogue in evidence §5) | SC1, SC2 |
| S-EI-004 | EI-05, EI-11 | both | baseline, edge_models | baseline 1, edge_models 8 | model I1/I2ik/I2im/I2mk/I3k/I3m = N/N/N/S/N/N | SC1, SC2, SC4 |
| S-EI-005 | EI-09, EI-16 | both | baseline, edge_models | baseline 1, edge_models 6 | model I1/I2ik/I2im/I2mk/I3k/I3m = S/S/S/S/V/V | SC1, SC2, SC4 |
| S-EI-006 | EI-13, EI-15, EI-16 | model | edge_models | edge_models 6 | model I1/I2ik/I2im/I2mk/I3k/I3m = S/S/S/S/V/V | SC1, SC4 |
| S-EI-007 | EI-04, EI-18 | both | baseline, edge_models | baseline 1, edge_models 6 | model I1/I2ik/I2im/I2mk/I3k/I3m = V/S/V/S/S/V | SC1, SC2, SC4 |
| S-EI-008 | EI-18 | model | edge_models | edge_models 6 | model I1/I2ik/I2im/I2mk/I3k/I3m = S/S/S/S/S/S | SC1, SC4 |
| S-EI-009 | EI-12, EI-19 | model | edge_models | edge_models 6 | model I1/I2ik/I2im/I2mk/I3k/I3m = V/S/S/S/S/S | SC1, SC4 |
| S-EI-010 | EI-09, EI-15 | both | baseline, edge_models | baseline 1, edge_models 6 | model I1/I2ik/I2im/I2mk/I3k/I3m = V/V/V/V/S/S | SC1, SC2, SC4 |
| S-EI-011 | EI-11, EI-17 | model | edge_models | edge_models 6 | model I1/I2ik/I2im/I2mk/I3k/I3m = S/S/S/S/S/S | SC1, SC4 |
| S-EI-012 | EI-17, EI-08 | model | edge_models | edge_models 6 | model I1/I2ik/I2im/I2mk/I3k/I3m = S/S/S/V/S/S | SC1, SC4 |
| S-EI-013 | EI-07, EI-20, CM-14 | both | baseline, edge_models | baseline 1, edge_models 6 | model I1/I2ik/I2im/I2mk/I3k/I3m = S/S/S/S/S/S | SC1, SC2, SC4 |
| S-EI-014 | EI-15, EI-19, LC-32 | model | edge_models | edge_models 6 | model I1/I2ik/I2im/I2mk/I3k/I3m = V/S/S/S/V/V | SC1, SC4 |
| S-EI-015 | EI-14, LC-21 | both | baseline, edge_models | baseline 1, edge_models 7 | model I1/I2ik/I2im/I2mk/I3k/I3m = S/S/S/S/S/S | SC1, SC2, SC4 |
| S-EI-016 | EI-11, EI-12 | model | edge_models | edge_models 6 | model I1/I2ik/I2im/I2mk/I3k/I3m = S/S/S/S/S/S | SC1, SC4 |
| S-EI-017 | EI-08 | real | baseline | baseline 1 | real-only (model analogue in evidence §5) | SC1, SC2 |
| S-EI-018 | EI-02, EI-06 | real | baseline | baseline 1 | real-only (model analogue in evidence §5) | SC1, SC2 |
| S-EI-019 | EI-07, LC-08 | real | baseline | baseline 1 | real-only (model analogue in evidence §5) | SC1, SC2 |
| S-LC-001 | LC-04, LC-05 | both | baseline, lifecycle_models | baseline 2, lifecycle_models 28 | covered | SC1, SC2, SC3 |
| S-LC-002 | LC-04 | both | baseline, lifecycle_models | baseline 1, lifecycle_models 28 | covered | SC1, SC2, SC3 |
| S-LC-003 | LC-05, LC-07, LC-25 | both | baseline, lifecycle_models | baseline 2, lifecycle_models 28 | unresolved-decision (OD-3) | SC1, SC2, SC3 |
| S-LC-004 | LC-05, LC-20 | both | baseline, lifecycle_models | baseline 1, lifecycle_models 28 | covered | SC1, SC2, SC3 |
| S-LC-005 | LC-13, LC-23, LC-24 | model | lifecycle_models | lifecycle_models 29 | covered (candidacy default OD-2) | SC1, SC3 |
| S-LC-006 | LC-13 | model | lifecycle_models | lifecycle_models 28 | covered | SC1, SC3 |
| S-LC-007 | LC-13 | both | baseline (X0 part), lifecycle_models | baseline 1, lifecycle_models 28 | covered | SC1, SC2, SC3 |
| S-LC-008 | LC-13, LC-15 | both | baseline (X0/X2), lifecycle_models | baseline 1, lifecycle_models 28 | covered | SC1, SC2, SC3 |
| S-LC-009 | LC-13, LC-34 | model | lifecycle_models | lifecycle_models 28 | covered (gate predicates beyond default: out of scope, #8/U3) | SC1, SC3 |
| S-LC-010 | LC-13 | both | baseline, lifecycle_models | baseline 1, lifecycle_models 28 | covered | SC1, SC2, SC3 |
| S-LC-011 | LC-08, LC-14 | both | baseline, lifecycle_models | baseline 1, lifecycle_models 28 | covered | SC1, SC2, SC3 |
| S-LC-012 | LC-02, LC-14, LC-15, LC-24 | both | baseline, lifecycle_models | baseline 1, lifecycle_models 28 | covered | SC1, SC2, SC3 |
| S-LC-013 | LC-14, LC-15, LC-24 | both | baseline, lifecycle_models | baseline 1, lifecycle_models 28 | covered | SC1, SC2, SC3 |
| S-LC-014 | LC-09 | both | baseline, lifecycle_models | baseline 2, lifecycle_models 28 | covered | SC1, SC2, SC3 |
| S-LC-015 | LC-13, LC-32, LC-23 | model | lifecycle_models | lifecycle_models 28 | covered | SC1, SC3 |
| S-LC-016 | LC-23, LC-32 | model | lifecycle_models | lifecycle_models 28 | covered | SC1, SC3 |
| S-LC-017 | LC-08, LC-32 | real | baseline | baseline 1 | covered | SC1, SC2 |
| S-LC-018 | LC-06, LC-26 | both | baseline, lifecycle_models | baseline 1, lifecycle_models 28 | covered (format OD-6) | SC1, SC2, SC3 |
| S-LC-019 | LC-01, LC-02, LC-03, LC-27 | both | baseline, lifecycle_models | baseline 1, lifecycle_models 28 | unresolved-decision (OD-5) | SC1, SC2, SC3 |
| S-LC-020 | LC-01, LC-27 | real | baseline | baseline 1 | unresolved-decision (OD-5) | SC1, SC2 |
| S-LC-021 | LC-03 | real | baseline | baseline 1 | covered | SC1, SC2 |
| S-LC-022 | LC-11, LC-30 | real | baseline | baseline 1 | covered | SC1, SC2 |
| S-LC-023 | LC-15 | both | baseline, lifecycle_models | baseline 1, lifecycle_models 28 | covered | SC1, SC2, SC3 |
| S-LC-024 | LC-02, CM-13 | real | baseline | baseline 1 | out-of-scope (CM-13 binding/API migration surface; Issue 4.2 / 5.2) | SC1, SC2 |
| S-LC-025 | LC-10, LC-21, LC-28 | both | baseline, lifecycle_models | baseline 1, lifecycle_models 28 | unresolved-decision (OD-4) | SC1, SC2, SC3 |
| S-LC-026 | LC-20 | both | baseline, lifecycle_models | baseline 1, lifecycle_models 28 | covered | SC1, SC2, SC3 |
| S-LC-027 | LC-20, LC-35 | both | baseline, lifecycle_models | baseline 1, lifecycle_models 28 | covered | SC1, SC2, SC3 |
| S-LC-028 | LC-30 | both | baseline, lifecycle_models | baseline 1, lifecycle_models 28 | covered | SC1, SC2, SC3 |
| S-LC-029 | LC-12, LC-19 | both | baseline, lifecycle_models | baseline 1, lifecycle_models 28 | covered (new event kind OD-7) | SC1, SC2, SC3 |
| S-LC-030 | LC-19 | both | baseline, lifecycle_models | baseline 2, lifecycle_models 28 | covered | SC1, SC2, SC3 |
| S-LC-031 | LC-17, LC-18 | model | lifecycle_models | lifecycle_models 28 | covered | SC1, SC3 |
| S-LC-032 | LC-18 | model | lifecycle_models | lifecycle_models 28 | covered | SC1, SC3 |
| S-LC-033 | LC-16, LC-18 | model | lifecycle_models | lifecycle_models 28 | covered | SC1, SC3 |
| S-LC-034 | LC-07, LC-33 | model | lifecycle_models | lifecycle_models 28 | covered | SC1, SC3 |
| S-LC-035 | LC-18 | real | baseline | baseline 1 | covered | SC1, SC2 |
| S-LC-036 | LC-29 | both | lifecycle_models (model), compatibility (real replay) | lifecycle_models 28 | covered | SC1, SC3 |
| S-LC-037 | LC-22, LC-24 | model | lifecycle_models | lifecycle_models 29 | covered | SC1, SC3 |
| S-LC-038 | LC-31, LC-24 | model | lifecycle_models | lifecycle_models 28 | covered (applies to OD-1 alternative A3 only) | SC1, SC3 |
| S-LC-039 | LC-07, LC-17, LC-34 | both | baseline, lifecycle_models | baseline 1, lifecycle_models 28 | covered | SC1, SC2, SC3 |
| S-LC-040 | LC-35 | both | baseline, lifecycle_models | baseline 1, lifecycle_models 28 | covered | SC1, SC2, SC3 |
| S-LC-041 | LC-33 | both | baseline, lifecycle_models | baseline 1, lifecycle_models 28 | covered (erasure: OD-10) | SC1, SC2, SC3 |
| S-LC-042 | LC-05, LC-25 | both | baseline, lifecycle_models | baseline 1, lifecycle_models 28 | unresolved-decision (OD-3) | SC1, SC2, SC3 |
| S-LC-043 | LC-04 | real | baseline | baseline 1 | covered | SC1, SC2 |
| S-LC-044 | LC-07, CM-14 | both | baseline, lifecycle_models | baseline 1, lifecycle_models 28 | covered | SC1, SC2, SC3 |
| S-LC-045 | LC-13, EI-08 | both | baseline, lifecycle_models | baseline 1, lifecycle_models 28 | covered (production cycle-report defects F2/F3 are separate follow-ups) | SC1, SC2, SC3 |

### R2. Success criteria → issues and evidence

| SC | Discharged by (plan) | Evidence | Status |
| :-- | :-- | :-- | :-- |
| SC1 | 1.1, 2.2, 3.2, 5.2 | design/grounding.md, lifecycle-adr.md, edge-identity-adr.md, compatibility.md, traceability.md (this map) | evidence complete; pending operator decision (proposals only) |
| SC2 | 1.2 | evidence/baseline.md; `run.sh baseline` (evidence/validation.md §1) | PASS |
| SC3 | 2.1, 2.2 | evidence/lifecycle.md; `run.sh lifecycle_models` | PASS |
| SC4 | 3.1, 3.2 | evidence/edge-identity.md; `run.sh edge_models` | PASS |
| SC5 | 4.1, 4.2 | evidence/compatibility-baseline.md, evidence/compatibility.md; `run.sh compatibility` | PASS |
| SC6 | 5.1, 5.2 | evidence/independent-review.md, evidence/validation.md, design/decision-package.md, evidence/final-handoff-review.md (not yet written) | pending final handoff review |
<!-- GENERATED:END -->
