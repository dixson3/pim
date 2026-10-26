---
type: Evidence
okf_spec: OKF-PLAN
description: Candidate merge/migration MODEL cases (13) added to the compatibility target beside the 20 baseline-real cases - calibration, additive defaults, future reader on legacy history, mapping variants, binding mapping, reader x writer matrix, version gate, unknown-op policy, reversible conflicts, ED-12 replay, triggers; runs, negative controls, matrix labels, limitations and follow-up test obligations.
---
# Compatibility candidate models (plan-006 Issue 4.2, discharges SC5 in part)

Scope: the **model** half of the `compatibility` probe target. The baseline-real half (20 cases,
real current backends) is unchanged and documented in
[compatibility-baseline.md](compatibility-baseline.md). The proposed contract these cases test is
[design/compatibility.md](https://github.com/dixson3/pim/blob/main/docs/plans/plan-006-james-dixson-f3ddb6/design/compatibility.md) (clauses C1–C13, decisions CD-1…CD-9).

Labels: **measured** = a command run for this issue (section 2). **model** = output of the
reference model in [probes/tests/compatibility.rs](https://github.com/dixson3/pim/blob/main/docs/plans/plan-006-james-dixson-f3ddb6/probes/tests/compatibility.rs) below the
marker `// === CANDIDATE MODEL CASES (Issue 4.2) ===`. A model result is never evidence about
production pim, and **no future pim reader or writer exists**: every "new reader"/"new writer"
below is the model.

## 1. What the model is

- **Inputs:** the frozen legacy iotas `fixtures/legacy/ops.json` (64 iotas, 13 Op variants,
  36 birth ids), read as JSON. The committed fixtures are only read; `FIX-000`/`FIX-999`
  re-check their sha256 around the run (baseline-real cases).
- **Readers:**
  - `Legacy`: today's closed `Op` enum (unknown tag ⇒ refuse the whole replay; unknown fields
    ignored).
  - `LegacySkip`: the rejected "ignore unknown ops" policy.
  - `Future(Compat)`: the proposed reader. It adds node participation, edge participation,
    `edge_set_key` (per-key payload, removal ≠ null) and `edge_restore`, and the proposed ED-12
    rule R-compat.
  - `Future(VerifyIgnore)`: the rejected ED-12 alternative.
- **Fold:** total (no local validation), order-independent (pending buffer for ops that precede
  their target's birth), LWW registers by `(lamport, replica)`, incrementally maintained incoming
  index (production shape, so F1 is visible), readiness tables of the shipped `issue` and
  `provenance` specs, `_config` binding resolution as in ADR 0012.
- **Local apply:** proposed guards (tombstoned target rejects; restore/add into a tombstoned
  target rejects), then fold; only here do Close/GateResolve dispatch a trigger.
- **Version-gate model:** a small open/apply/sync state machine (`GStore`, `g_open`). Policy
  `Today` reproduces the measured order of `SqliteJournal::open` (pragma, DDL, adopt, then check:
  F4/F5). `CheckFirst` is the proposal.
- **Declarations:** each case declares, per variant, `S` (property holds) or `V` (expected
  counterexample: a rejected option or today's measured shape). It prints
  `MODEL-DECL <case> | <variant> | expect=… observed=… | <reason>`. A mismatch fails the case.

**Calibration (CAL-001).** The model is checked against real artifacts before any candidate is
judged:

- the legacy-reader model reproduces the frozen **real** projection (`projection.json`: 27 nodes
  with props, labels, edges in/out, close data, refs, comments; 5 bindings and their resolution;
  `work` and `prov` readiness);
- model canonical text equals the frozen canonical bytes for 64/64 iotas;
- model birth ids equal both the frozen ids and real `pim_core` `derived_*_id()` for 36/36;
- the **real** `pim_core::Op` decoder refuses all 4 proposed op shapes with "unknown variant", and
  the model's legacy reader refuses the same 4;
- the real decoder drops an unknown op field on re-encode (F7 shape).

## 2. Runs (measured, 2026-10-25)

All commands from the worktree root.

| Run | Command | Result |
| :-- | :-- | :-- |
| SC5, hermetic fresh-temp | `bash docs/plans/plan-006-james-dixson-f3ddb6/probes/run.sh compatibility` | exit 0, wall 29 s (`Finished … in 20.13s`), `target-mode: fresh-temp …/pim-probes-target.PydsGQ`, **`CASES compatibility-model=13`**, **`CASES compatibility=33`**, `CASES-SUMMARY target=compatibility run=33 passed=33 failed=0`, `TALLY-TOTAL declarations=53 satisfies=27 expected-violation=26`, `PERMUTATIONS folded=628`, `test result: ok`, `probe-exit: 0`. Afterwards the target and store-tmp dirs were both absent |
| Shared target | `PIM_PROBES_TARGET_DIR=/tmp/p6-probes-target bash …/run.sh compatibility` | `CASES compatibility=33`, `probe-exit: 0` (identical TALLY lines) |
| Negative control | `PIM_PROBE_NEGATIVE_CONTROL=1 PIM_PROBES_TARGET_DIR=/tmp/p6-probes-target bash …/run.sh compatibility` | exit 101: `CASE NC-001 baseline-real FAIL`, `CASE NC-002 model FAIL \| … M1 Close->Excluded … declared S but observed V (Close equated with archive)`, `CASES compatibility-model=12`, `CASES compatibility=31`, `failed=2`, `test result: FAILED`, `probe-exit: 101` |
| Mutation check (not committed) | Temporarily made model satisfaction read participation (`if self.npart(x) == Part::Excluded` in `sat`), ran the shared-target command, then restored the file (`cmp` identical) | exit 101: `S-CM-009[reader-writer] model FAIL` (gated new writer: `t2 blocked=false`) and `CM-CF-001[participation-vs-close] model FAIL` (`P-SAT … declared S but observed V (t2 released)`); `failed=2`. The P-SAT checks are not vacuous |
| Regression | `PIM_PROBES_TARGET_DIR=/tmp/p6-probes-target bash …/run.sh baseline`, `… lifecycle_models`, `… edge_models` | `CASES baseline=50` exit 0; `CASES lifecycle_models=272`, `PERMUTATIONS folded=2974`, exit 0; `CASES edge_models=88`, `PERMUTATIONS folded=31503`, exit 0. All unchanged |
| Lint | `cargo clippy --locked --offline --manifest-path probes/Cargo.toml --test compatibility`; `rustfmt --edition 2024 --check tests/compatibility.rs` | 0 warnings; fmt clean |

**Case counts.** `CASES compatibility=33` = **20 baseline-real** (unchanged; includes `NC-001`)
+ **13 model** (printed separately as `CASES compatibility-model=13`; includes `NC-002`). The
baseline-real section of the file is byte-identical to Issue 4.1. The diff starts at the marker
comment, whose three placeholder lines and the empty `candidate_model_cases` body were replaced.
The driver `compatibility()` is unchanged.

## 3. Per-case results (model)

The `S/V` column counts declared-and-observed satisfactions / expected violations (`TALLY`).

| Case | Scenarios / reqs | S/V | Result (model) |
| :-- | :-- | :-- | :-- |
| `CAL-001` | all (calibration) | — | Section 1 calibration: legacy model == real projection; 64/64 bytes; 36/36 ids == pim_core; real decoder refuses the 4 proposed ops |
| `S-CM-007` | S-CM-007, CM-08 | 1/3 | Skip-absent default: 36/36 ids kept (S). Materialize-on-decode: 36/36 ids change (V). Rewriting creates with `props.participation`: **34/34 real pim_core birth ids change** (V). A new writer hashing an additive op field stores `40d8eab3…`, today's decoder recomputes `a2bb1cd4…` and drops the field (V; PW6/F7) |
| `S-CM-001+CM-07[future-reader]` | S-CM-001, S-CM-006, CM-07, CM-11 | 1/0 | Future reader (R-compat and R-verify) on legacy-only history == legacy model == real projection; 64/64 canonical sha256 and 36/36 ids unchanged; 0 iotas appended/rewritten; 0 explicit participation registers (27 nodes, 7 edges default Included); 4 closed nodes, 0 excluded; default list == today's live list (26); `ready_default == ready_all` (work, prov); 200 seeded delivery shuffles × 2 readers converge |
| `S-CM-008[mapping]` | S-CM-008, CM-11, LC-16 | 1/6 | M0 read-time defaults S. M1 Close→Excluded V: binding ×2, gate, task t4 leave the default list (26→22). M2 app states→Excluded V: superseded r1, retired r3, retracted k2 (OD-1 trade-off, not a domain error). M3 tombstone→hide V: t5 live again (26→27) and a local Set on t5 accepted. M4 removed edge→present+Excluded V: t3 `edges_out` / g `edges_in` regain it. M5 append Included iotas V: 64→98 iotas, today's reader refuses (`unknown variant participation`), projection unchanged. M6 rewrite creates V: 34/34 pim_core ids change |
| `S-CM-014[binding-mapping]` | S-CM-014, CM-11 | 1/2 | Excluding `bind_work_3` and including closed `bind_work_1`: `work` still resolves to `issue`, 1 active (S). Resolution reading participation: `work` unbound (`resolved -> null`) (V). Restore treated as Reopen: 2 active work bindings, ambiguous (V) |
| `S-CM-009[reader-writer]` | S-CM-009, CM-10 | 5/3 | Section 4 |
| `S-CM-002+S-CM-003+S-CM-005[version-gate]` (`CM-09[gate]`) | S-CM-002/003/005, CM-09, CM-01, CM-04 | 6/5 | G1 newer store (renamed table, delete mode): CheckFirst refuses with 0 writes (S); Today refuses after `pragma journal_mode=wal` + `create table/index` (V, F4). G2 unversioned non-empty: CheckFirst refuses (S); Today adopts (`insert schema_version=1`) (V, F5). G3 gated writer on format 1 refuses before write (S); ungated makes the journal unreadable to today's readers (V); upgrade then emit, and a today-max reader with check-first open refuses with 0 writes (S). G4 stale handle after poison: fail-closed refuses (S); Today accepts (journal len 66) (V, PW3/F6). G5 sync pull of a new-op chunk: validate-before-import moves nothing (S); Today moves the ref, writes 1 staging ref and the replica no longer opens (V, PW4/PW5) |
| `CM-10[unknown-op-policy]` | CM-10, S-CM-003, S-CM-005 | 2/1 | Refuse S. Ignore V: the skipping reader lists t1 (26 vs 25 default nodes); re-ship carries 64/65 iotas. Preserve-opaque read-only S (holds **by construction**) |
| `CM-CF-001[participation-vs-close]` | S-CM-008/009, LC-13, LC-18 | 3/1 | 120 orderings of exclude(ra@100), Close(rb@100), restore(ra@101), exclude(rc@101), duplicate Close → 1 final state: t1 core closed **and** Excluded (rc wins the 101 tie). Later Reopen keeps exclusion (G-P1) S. Exclusion alone keeps t2 blocked (P-SAT) S. Satisfaction reading participation releases t2 with no Close (V, LC-13) |
| `CM-CF-002[restore-vs-tombstone]` | S-CM-008, G-P2, G-P4, P-MUT, D12 | 4/1 | 54 orderings. Node restore vs Tombstone converges, tombstone kept (S); local participation op on a tombstoned node rejected while replay folds it (S); restore-as-undelete V. Edge restore vs EdgeRemove at equal clock + `edge_set_key` + edge exclusion converge: removed, payload `note=restored`, Excluded, same id (S). Edge restore vs Tombstone of its target: replay materializes, local restore rejected (S) |
| `CM-CF-003[ED-12-same-id-replay]` | ED-12, EI-03, EI-05, CM-07 | 1/2 | 54 orderings. Today's rule: 2 distinct states over 6 orderings, `inn(k1)` still holds the edge (V, F1). R-compat: 1 state over 24 orderings incl. a concurrent `edge_set_key`; `to=k2`, `confidence=0.9`, index moved, same meaning as today's reader (S). R-verify-ignore converges but yields `to=8a421c3c` (k1) vs today's `ffdc8ebd` (k2) on the same journal (V) |
| `S-CM-010[migration-triggers]` | S-CM-010, CM-12, LC-12 | 2/1 | Read-time migration + fold of legacy and 4 new ops: 0 dispatched (S). Control: local Close 1, local participation 0 (S). Migration by re-applying history through local apply: 6 events (5 Close + 1 GateResolve) (V). 1 live ref kept as an inert value; the model has no dereference primitive |
| `NC-002` | negative control | 0/1 | M1 declared V normally; declared S under `PIM_PROBE_NEGATIVE_CONTROL=1`, which fails the case (section 2) |

Totals (`TALLY-TOTAL`): 53 declarations, 27 S, 26 V, 0 mismatches. `PERMUTATIONS folded=628`
(120 + 54 + 54 orderings + 400 seeded shuffles).

## 4. Reader × writer matrix (S-CM-009)

Layer per cell: **measured** = real pim at `e0d3abc` on real SQLite/Git (Issue 4.1 cases).
**model** = this target. **unmeasured** = no executable evidence. There is **no actual future
reader or writer**; every "new" cell below is model-only. Real coverage is follow-up T1.

| Reader | Writer | Layer | Declared / observed | Result |
| :-- | :-- | :-- | :-- | :-- |
| old | old | **measured** (S-CM-001, S-CM-006) + model | S / S | Identity of bytes, ids and projection on both backends (measured); model readers agree |
| new | old | model | S / S | New reader projection == old reader on legacy + old-writer ops |
| old | new, gated | model (proposed check-first open) | S / S | Refused at open with 0 writes |
| old | new, gated | model of today's SQLite open order; measured analogue S-CM-002 (F4) | V / V | Refused **after** `pragma journal_mode=wal`, `create table/index` |
| old | new, gated (Git) | measured analogue only (S-CM-004 chunk v2, S-CM-005 sync) | — | Refused at replay; sync imports first (PW4). Not separately modelled |
| old | new, ungated | model; measured analogue S-CM-003/005 | V / V | Whole-store replay refusal **after** the write (`unknown variant participation`) |
| new | new, gated | model | S / S | New ops read; P-SAT holds (t2 still blocked by excluded t1); removed edge restored with the same id |
| new | new, ungated | model (fleet view) | V / V | New reader reads it; every unupgraded replica that syncs it is poisoned |
| new | newer (op unknown to the new reader) | model | S / S | Refused (C6) |
| old binary | new binary (real) | **unmeasured** | — | No newer pim binary exists (T1) |

The target prints these rows as `RWMATRIX reader=… writer=… layer=…` lines.

## 5. Per-scenario results

| Scenario | Real (Issue 4.1) | Model (this issue) | Disposition in design/compatibility.md |
| :-- | :-- | :-- | :-- |
| S-CM-001 | measured | `S-CM-001+CM-07`, `CAL-001` | covered |
| S-CM-002 | measured (F4) | `CM-09[gate]` G1/G2, `S-CM-009` | covered-with-decision |
| S-CM-003 | measured | `CAL-001`, `CM-10`, `CM-09[gate]` G3/G4 | covered |
| S-CM-004 | measured | — | covered-with-decision (CD-1) |
| S-CM-005 | measured | `CM-09[gate]` G5 | covered-with-decision (CD-5) |
| S-CM-006 | measured | 400 shuffles in `S-CM-001+CM-07` | covered |
| S-CM-007 | — | `S-CM-007` | covered |
| S-CM-008 | — | `S-CM-008`, `CM-CF-001`, `CM-CF-002` | covered |
| S-CM-009 | old/old measured | `S-CM-009` | covered (no future client: T1) |
| S-CM-010 | measured | `S-CM-010` | covered |
| S-CM-011 | measured | — | covered (surfaces C11) |
| S-CM-012 | baseline S-LC-024 only | — | deferred to Issue 5.2 (binding-parity recipe) |
| S-CM-013 | measured | `CM-CF-002` (replay total) | covered |
| S-CM-014 | measured | `S-CM-014` | covered-with-decision (CD-8) |

## 6. Limitations

- **Models are not products.** No case certifies a future pim. Calibration (`CAL-001`) ties the
  model's legacy reader to real artifacts. It does not tie the model's *future* reader to any code.
- The version-gate cases show that the proposed **ordering** refuses before writing. The `Today`
  policy reproduces the measured F4/F5 order. It does not re-run SQLite; that was measured in Issue
  4.1.
- Git-side gate behaviour (chunk v2 refused at replay, sync imports first) is **measured analogue
  only** (S-CM-004/005). Git capability negotiation (C7.7) is not modelled.
- `CM-10` preserve-opaque holds by construction. Per-namespace refusal (CD-3) is not modelled.
- Readiness covers the dependency, parent, blocker and children roles. The fixtures contain no
  `waits-for` edge, so the children role is not calibrated against real output.
- Model readers ignore unknown *fields* by construction (they read only known keys). The real drop
  behaviour is checked through the real decoder in `CAL-001` and `S-CM-007`.
- Edge-op namespace binding (edge D10) is implemented but not exercised here; `edge_models`
  covers it.
- The mutation check in section 2 was a one-off manual run, not part of the committed target.

## 7. Follow-up test obligations (for the implementation plan)

T1–T14 are defined in [design/compatibility.md](https://github.com/dixson3/pim/blob/main/docs/plans/plan-006-james-dixson-f3ddb6/design/compatibility.md) §C13. Summary:

- **T1:** real old-binary × new-binary matrix.
- **T2:** new reader over the frozen fixtures, byte/id/projection identity.
- **T3–T6:** F4, F5, F6/F9, F8 regression tests.
- **T7:** ED-12 R-compat with index checks.
- **T8:** no field added to any existing op.
- **T9:** zero triggers and dereferences during upgrade, migration, rebuild and sync.
- **T10–T11:** binding-parity and CLI consumers.
- **T12:** A3 AppSpec probe.
- **T13:** core-level gate on every surface.
- **T14:** fleet rollout procedure.

No new production bug was found by this issue. Every counterexample in the `V` rows is either a
rejected design option or a re-statement of the already-recorded F1, F4, F5, F6, F7 and F9.

## 8. Production diff and locks (measured)

```text
$ git diff --stat e0d3abc -- crates apps Cargo.toml Cargo.lock rust-toolchain.toml scripts examples skills
(no output)
root Cargo.lock sha256:        1dafbd410543093dddcd47596849c9701724cb22429da06501c1febd7e9e8145 (unchanged)
probes/Cargo.lock sha256:      df9e137970be412bc411a198ac7ac182020d9b610597bedf42bc0a43ff01ea84 (unchanged)
```

No dependency or `[[test]]` entry was added (`compatibility` already existed). The model imports
only `pim_core::model::canonical_json` beyond what the baseline section already uses.
