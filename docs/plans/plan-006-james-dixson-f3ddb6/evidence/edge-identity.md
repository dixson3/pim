---
type: Evidence
okf_spec: OKF-PLAN
description: Isolated reference models of edge-identity strategies I1 fresh / I2 stable instance (immutable and mutable endpoints) / I3 relation key, with whole-map and per-key payloads and the proposed A2 participation register, run on the same S-EI scenarios (88 cases, 31503 permutations); dispositions, counterexample traces, migration and cost analysis; model results only, no recommendation.
---
# Edge identity: reference-model evidence (plan-006 Issue 3.1, discharges SC4 in part)

> **MODEL RESULTS — not production proof.** Everything in sections 4–9 comes from isolated
> reference models in [probes/tests/edge_models.rs](https://github.com/dixson3/pim/blob/main/docs/plans/plan-006-james-dixson-f3ddb6/probes/tests/edge_models.rs). The models
> are pure Rust, self-contained in that file, and never call a pim write path. They add **no
> production operation and no public update API**. A model result is evidence about a *design*,
> not about shipped pim or a future client. Current production behaviour is in
> [baseline.md](baseline.md) and [compatibility-baseline.md](compatibility-baseline.md)
> (measured). This file makes **no recommendation**; the decision belongs to Issue 3.2's
> proposed ADR. The operator's preference for stable instance identity (I2) is a preference,
> not a decision ([decision-authority](https://github.com/dixson3/pim/blob/main/docs/plans/plan-006-james-dixson-f3ddb6/references/decision-authority.md) line 15; risk R5).

Labels: **measured** = output of the commands in section 2; **model** = a property of a reference
model (itself measured as model output); **source** = `path:line` at `e0d3abc`; **inferred**;
**decision question (DQ)**. Requirement IDs (`EI-`, `LC-`, `CM-`) and scenario IDs come from
[grounding.md](https://github.com/dixson3/pim/blob/main/docs/plans/plan-006-james-dixson-f3ddb6/design/grounding.md) and [scenario-matrix.md](https://github.com/dixson3/pim/blob/main/docs/plans/plan-006-james-dixson-f3ddb6/design/scenario-matrix.md);
policy names (P-SAT, P-NORMAL, P-HIST, PG-n, G-P1) and decision points (OD-n) from the proposed
[lifecycle-adr.md](https://github.com/dixson3/pim/blob/main/docs/plans/plan-006-james-dixson-f3ddb6/design/lifecycle-adr.md) and [policy-matrix.md](https://github.com/dixson3/pim/blob/main/docs/plans/plan-006-james-dixson-f3ddb6/design/policy-matrix.md).

## 1. Placement and inputs

- One file, `probes/tests/edge_models.rs`; nothing added to `probes/src/`. Shared harness used
  unchanged: `pim_plan006_probes::{Cases, negative_control}`. The lifecycle model was **not**
  imported. Its clock/LWW/permutation idioms (`Stamp`, `Lww`, `perms`, `converge`, declared
  S/V/N rows, `check`) were re-implemented in the same shape as
  [lifecycle_models.rs](https://github.com/dixson3/pim/blob/main/docs/plans/plan-006-james-dixson-f3ddb6/probes/tests/lifecycle_models.rs), as that file's evidence asked
  (lifecycle.md §1: "3.1 may copy or lift parts and must record that it did").
- **Lifecycle input (proposed A2, not accepted).** Every strategy carries the A2 participation
  register on nodes and on edges (keyed by the strategy's edge id) and applies the proposed
  policies: P-SAT (satisfaction never reads participation), P-NORMAL (present ∧ edge
  participates ∧ target live ∧ target participates), P-HIST/P-AUDIT (ignore participation),
  PG-2 (participation ops need a live `from`). OD-11 (edge participation under replacement or
  identity change) is the question these models feed; it is **not** decided here.
- `pim_core` is used only by `MIG-001`: it decodes the frozen iotas in
  `fixtures/legacy/ops.json` and `fixtures/baseline-ops.json` and re-derives their birth ids
  with `Iota::derived_edge_id` (`crates/pim-core/src/model.rs:276-278`, source).
- `[[test]] name = "edge_models"` was appended to [probes/Cargo.toml](https://github.com/dixson3/pim/blob/main/docs/plans/plan-006-james-dixson-f3ddb6/probes/Cargo.toml). No
  dependency was added (`serde_json`, `sha2`, `hex` were already present).

## 2. Runs (measured, 2026-10-25, branch `plan-006-james-dixson-f3ddb6-execute`)

| Run | Command (from worktree root) | Result |
| :-- | :-- | :-- |
| SC4, hermetic (22:55Z) | `test -s docs/plans/plan-006-james-dixson-f3ddb6/probes/run.sh && bash docs/plans/plan-006-james-dixson-f3ddb6/probes/run.sh edge_models` | exit 0, wall 15 s (cold `Finished ... in 11.63s`), `target-mode: fresh-temp …/pim-probes-target.3x3nbV`, **`CASES edge_models=88`**, `CASES-SUMMARY target=edge_models run=88 passed=88 failed=0`, **`PERMUTATIONS folded=31503`**, `DEREFS total=0`, `test result: ok`, `probe-exit: 0`. Afterwards both the store-tmp and the target dir were absent. CASE/MATRIX/TALLY lines identical to the shared-target run |
| Shared target | `PIM_PROBES_TARGET_DIR=/tmp/p6-probes-target bash docs/plans/plan-006-james-dixson-f3ddb6/probes/run.sh edge_models` | exit 0, `target-mode: override /private/tmp/p6-probes-target`, `CASES edge_models=88`, `probe-exit: 0` |
| Negative control | `PIM_PROBE_NEGATIVE_CONTROL=1 PIM_PROBES_TARGET_DIR=/tmp/p6-probes-target bash …/run.sh edge_models` | `CASE NC-001 FAIL`, `CASES edge_models=87`, `run=88 passed=87 failed=1`, `test result: FAILED`, `probe-exit: 101`, exit 101 |
| Declared-row control | Two properties (REPL-2, CIT-TY; section 5) were added to the scenario code **before** updating their declared rows | `S-EI-010[I2-mut-key] FAIL \| UNEXPECTED disposition: declared satisfies observed expected-violation …` and `S-EI-012[I2-mut-key] FAIL \| …`, `CASES edge_models=86`, `failed=2`, `probe-exit: 101`, exit 101. Rows then updated (`VVVSSS`→`VVVVSS`, `SSSSSS`→`SSSVSS`) and the run passed. An undeclared outcome fails the target |
| Unknown target | `bash …/run.sh nosuch` | exit 2 |
| Lint | `rustfmt --edition 2024 --check tests/edge_models.rs`; `CARGO_TARGET_DIR=/tmp/p6-probes-target cargo clippy --locked --offline --manifest-path probes/Cargo.toml --test edge_models` | fmt clean; 0 warnings |
| Locks | `shasum -a 256 probes/Cargo.lock Cargo.lock` | probe lock `df9e1379…01ea84` and root lock `1dafbd41…e8145`, both unchanged |

**Case count.** `CASES edge_models=88` = 78 scenario cases (13 S-EI scenarios × 6 candidates) +
9 extra cases (section 6) + `NC-001`. The target asserts `n > 0` and zero failures
(`src/lib.rs` `Cases::finish`).

**Pass rule.** Each case declares S (satisfies), V (expected counterexample) or N (unsupported
state, reason printed). A case passes iff the observed disposition equals the declared one. An
N case still runs its checks; any failed check turns it into V, which then fails as undeclared.
Any other mismatch or a panic in the harness is a **harness failure** and fails the target.

## 3. Model definitions (model)

### 3.1 Common substrate

- **Clock and registers.** Stamp = `(lamport, replica)`, ties broken by replica id (`rb` beats
  `ra`). Registers are LWW over `(stamp, value)`; tombstone and node `done` are monotone; the
  event log is a map keyed by stamp, so duplicate delivery is idempotent. Fold is total (no
  local validation; mirrors A15). Local validation mirrors A14: `from` and `to` exist and are
  not tombstoned, non-empty type, write-time blocking-cycle rejection (`blocks`: `from` waits on
  `to`; `supports`: `to` waits on `from`).
- **Per-namespace registers (EI-14).** An edge's mutable registers are stored per *writing*
  namespace; readout uses only the set of the edge's birth namespace. A foreign-namespace event
  (crafted; G5 guards only local writes) therefore never changes an edge, in any fold order.
- **Id verification at fold.** By default the fold ignores an `EdgeAdd` whose id is not the
  strategy's identity function of its content, and records an anomaly. Production replay does
  **not** verify ids (A15, EI-03); `VERIFY_IDS` is turned off in the S-EI-004 sub-checks and in
  the legacy-replace cases.
- **Birth selection.** Model default: the earliest birth of an id wins (crafted later same-ID
  adds cannot change endpoints). `LEGACY_REPLACE` switches to the production replay rule: the
  newest same-ID add replaces the edge wholesale (EI-03; `docs/adr/0004-first-class-edges.md:41-46`).
- **Indexes.** `out[node]` and `inn[node]` are maintained **incrementally** on every fold, like
  production: compute the edge's live `(from, to)` before and after the fold and move the entry.
  **After every single fold** (in every replica run and in every step of every permutation)
  `index_check` compares both indexes with a recomputation from the live edges, and compares
  readiness read *through the index* with readiness recomputed from live edges (EI-11). The
  `NAIVE_INDEX` variant keeps the old incoming entry on an endpoint change and clears only on
  removal, which is the shape of production `Projection::insert_edge`
  (`crates/pim-core/src/merge.rs:198-208`, source; baseline F1).
- **Readiness (model).** Dependency (`blocks`) reads `out`, Blocker (`supports`) reads `inn`,
  as production does. Satisfied = tombstoned (current LC-25) ∨ done; missing target =
  unsatisfied. **P-SAT: participation is never read.** `cycles` reports every member of a
  blocking cycle (model spec; production differs, baseline F2/F3).
- **Views.** Explicit-id inspection returns any born edge (any presence/participation);
  normal traversal = P-NORMAL; history = every edge ever born or retargeted with the node as
  endpoint; tenant view = fold only the allowed namespaces' events (an edge belongs to its
  `from` namespace).
- **Citations and refs.** `Cite{node, edge}` stores an edge id on a node, and `RefAdd` stores a
  locator string. Both are inert data; the model contains **no resolver**, so ADR 0013
  inertness holds by construction. The `DEREFS` counter (`total=0`) documents this; it is not
  a monitor of real network access.
- **Payload.** `map` = one whole-map LWW register (current edge semantics, EI-04). `key` = one
  LWW register per top-level key, value `None` = key removed, `Some("null")` = JSON null.

### 3.2 Strategies (candidates)

Same intent API for all: `assert_edge`, `update(patch)`, `retarget`, `retype`, `remove`,
`restore(payload?)`, `exclude/include` (A2), `cite`. Each strategy translates an intent into its
own ops.

| Candidate | Edge id | Ops (model) | update(patch) | Endpoint / type change | remove / restore | Participation key |
| :-- | :-- | :-- | :-- | :-- | :-- | :-- |
| **I1-fresh** | birth hash of the add event (EI-01 shape) | `EdgeAdd`, `EdgeRemove`, `EdgePart` (existing kinds + A2) | `EdgeRemove(old)` + `EdgeAdd(new id, patched map)`; copies the replacer's view of exclusion; needs a present edge | same replacement, new id | remove = presence false; restore = **new** `EdgeAdd` (new id) with the last payload | per id; a new id starts Included unless copied |
| **I2-imm-key / I2-imm-map** | birth hash, kept for life | + `EdgeRestore`, `EdgeSetKey` or `EdgeSetMap` | payload op on the same id | **not representable in place**; replacement = remove + new instance (new id) | presence register; restore keeps the id and does not touch payload (a different payload is a separate payload op) | per id; survives update, remove, restore |
| **I2-mut-key** | birth hash, kept for life | + `EdgeRetarget`, `EdgeRetype` (LWW `to` / `ty` registers) | payload op on the same id | in place, same id; LWW between concurrent changes | as I2-imm | per id; survives everything |
| **I3-key / I3-map** | `H(ns, from, type, to)` | `EdgeAdd` = one assertion of the key (adds an asserter, sets presence, writes payload), `EdgeRemove`, `EdgeSetKey`/`EdgeSetMap`, `EdgePart` | payload op on the key | endpoints/type ARE the identity: remove(old key) + assert(new key) | remove = presence false for **every** asserter; restore = re-assert the key with the restorer's payload | per relation key, shared by every asserter |

Merge rule: every register LWW by stamp; births are a set (earliest wins by default); index
maintained incrementally (section 3.1). `[I3-nsless-key]` (extra case) drops `ns` from the key.
The I2 payload and endpoint axes are independent in the model; `I2-mut-map` was not run as a
separate column because mutability only adds the `to`/`ty` registers (its payload behaviour is
I2-imm-map's).

## 4. Properties checked

**Candidate invariants** (grounding §7.2; a V here is a requirement counterexample):
EI-09 (independent parallel assertions stay distinct, citable, individually removable),
EI-10 (legacy EdgeIds never change), EI-11 (indexes agree with live edges after every event and
permutation), EI-12 (presence, payload and participation converge), EI-13 (a citation stays
resolvable for audit after removal or replacement), EI-14 (identity never crosses a tenant
handle), LC-13/P-SAT, LC-20, LC-21, LC-35, ADR 0013 inertness.

**Decision-question (DQ) properties.** These come from the scenario wording and EI-15…EI-20, which
are decision questions. A V here is a **trade-off data point**, not disqualification:

| Property | Statement | Source |
| :-- | :-- | :-- |
| EI-18(DQ) no lost update / no fork | concurrent edits to different keys end in ONE live assertion holding both | S-EI-007 text |
| EI-18 removal ≠ null | after `Del(a)` and `Set(c, null)`, `a` is absent and `c` is JSON null | S-EI-008, EI-18 |
| RS-0 | a sequential remove + restore re-presents the relation with its own last payload | S-EI-009 |
| RS-1(DQ) | two concurrent restores of one removed edge yield one live assertion | S-EI-009 |
| REPL-1(DQ) | two concurrent replacements of one assertion to the same new target do not fork it | S-EI-010 |
| REPL-2(DQ) | two concurrent replacements to **different** targets keep both intents | S-EI-010 |
| CIT-TY(DQ, EI-16) | a citation keeps resolving to the relation type it cited | S-EI-012 |
| PART-1 | a payload update (concurrent with exclusion) does not change participation (G-P1 analogue for edges) | S-EI-014, OD-11 |
| PART-2 (EI-09) | excluding one asserter's assertion does not hide another's | S-EI-014, EI-09 |
| EI-16/EI-09 attribution | a citation of one actor's assertion never resolves another actor's payload | S-EI-005, S-EI-006 |

REPL-2 and CIT-TY were added while drafting so that the DQ set was not one-sided toward identity
preservation (R5). The declared-row control in section 2 recorded that addition.

## 5. Scenario × strategy disposition table (all 19 S-EI IDs)

Columns: I1 = I1-fresh, I2ik = I2-imm-key, I2im = I2-imm-map, I2mk = I2-mut-key, I3k = I3-key,
I3m = I3-map. S/V/N = measured model output (`MATRIX` lines, verbatim). "—" = not run in
`edge_models`, reason given.

| Scenario | Topic (requirements) | I1 | I2ik | I2im | I2mk | I3k | I3m | Notes / reason |
| :-- | :-- | :-: | :-: | :-: | :-: | :-: | :-: | :-- |
| S-EI-001 | birth id from frozen bytes (EI-01, EI-10) | — | — | — | — | — | — | Layer real: measured in baseline and compatibility (S-CM-001). Strategy relation modelled by `MIG-001[I1/I2/I3]` = S / S / **V** (section 6) |
| S-EI-002 | `apply` derives a fresh id (EI-02) | — | — | — | — | — | — | Layer real (baseline). In every model, local writes derive the id (I1/I2 birth hash, I3 relation key); a supplied id is never trusted locally |
| S-EI-003 | replayed newer same-ID add restores and replaces wholesale (EI-03) | — | — | — | — | — | — | Layer real (baseline). Model analogue: `S-EI-004[legacy-replace …]` (production replay rule) and restore semantics in S-EI-009 |
| S-EI-004 | same-ID endpoint change: indexes after both fold orders (EI-05, EI-11) | N | N | N | S | N | N | N reason: the identity function commits to the endpoints, so a same-ID endpoint change is not a writable state; it was folded as a crafted replay event with id verification on (ignored, anomaly) and off (earliest birth wins). Both orders converge; no stale entry. I2-mut: legitimate in-place retarget, both orders consistent |
| S-EI-005 | two parallel `supports` E→K, different confidence; remove one (EI-09, EI-16) | S | S | S | S | **V** | **V** | I3: one key; one payload lost; removing or excluding alice's removes or hides bob's |
| S-EI-006 | citation after update / endpoint change / remove+restore / second asserter (EI-13, EI-16) | S | S | S | S | **V** | **V** | EI-13 holds everywhere (every handle stays inspectable). I3: the cited key resolves bob's later payload |
| S-EI-007 | concurrent edits of two props (EI-04, EI-18) | **V** | S | **V** | S | S | **V** | I1 forks into 2 live edges; whole-map loses one edit; per-key keeps both |
| S-EI-008 | key removal vs JSON null vs nested (EI-18) | S | S | S | S | S | S | Removal ≠ null in all. Nested sibling edits: **no** strategy keeps both (profile §8). Oracle with delete-as-null: V (`ORACLE-EI-004`) |
| S-EI-009 | update/remove race; restore ownership; concurrent restores (EI-12, EI-19) | **V** | S | S | S | S | S | I1: two concurrent restores create 2 live edges (RS-1) |
| S-EI-010 | concurrent replacement on two replicas (EI-09, EI-15) | **V** | **V** | **V** | **V** | S | S | I1/I2-imm fork on the same target (REPL-1); I2-mut drops one of two different targets by LWW (REPL-2); I3 dedupes same target and keeps different targets |
| S-EI-011 | endpoint change under permutations; immutable rejects in place (EI-11, EI-17) | S | S | S | S | S | S | Indexes consistent after every fold of 5040 (or 24) orderings incl. duplicate and stale. In-place retarget is rejected (not representable) for all but I2-mut. Oracle with naive index: V (`ORACLE-EI-002`) |
| S-EI-012 | type change blocking ↔ non-blocking; write-time and merged cycles (EI-17, EI-08) | S | S | S | **V** | S | S | All: readiness follows type, local cycle rejected, merged cycle reports both members. I2-mut: the citation of a `relates` edge now resolves as `blocks` (CIT-TY) |
| S-EI-013 | add concurrent with endpoint tombstone (EI-07, EI-20, CM-14) | S | S | S | S | S | S | Merge materializes the edge into tombstoned X; local add and restore into X are rejected; exclusion needs a live `from` (PG-2). Profile: I1 cannot even edit the payload of an edge into a tombstoned target |
| S-EI-014 | exclusion vs removal; restore; participation under update and multiple asserters (EI-15, EI-19, LC-32, OD-11) | **V** | S | S | S | **V** | **V** | I1: a concurrent payload update re-includes the excluded assertion (PART-1). I3: one actor's exclusion hides the other's (PART-2) |
| S-EI-015 | cross-namespace identity under tenant views; foreign writes; inert pointers (EI-14, LC-20, LC-21, R6) | S | S | S | S | S | S | Cross-ns edge allowed; same id/payload in tenant(work); id recomputable inside the tenant; foreign target unsatisfied; no foreign edge data in either tenant; crafted prov writes cannot change the work edge. `[I3-nsless-key]`: V |
| S-EI-016 | permutations with equal-clock tie, stale and duplicate (EI-11, EI-12) | S | S | S | S | S | S | 5040 (I1, 7 events) or 120 (5 events) orderings converge with index checks. Oracle with arrival-order registers: V (`ORACLE-EI-003`) |
| S-EI-017 | merged `blocks` cycle reported (EI-08) | — | — | — | — | — | — | Layer real (baseline; production F3: cycles **not** reported). Model analogue: S-EI-012 merged retype cycle (model reports both members) |
| S-EI-018 | Node facade placeholders, fresh id (EI-02, EI-06) | — | — | — | — | — | — | Layer real only: a production API surface (`pim-node` facade), no model analogue. Any strategy needs facade/binding changes (CM-13, Issue 4.2) |
| S-EI-019 | new edge into tombstoned target rejected; pre-existing kept (EI-07, LC-08) | — | — | — | — | — | — | Layer real (baseline). Model part asserted inside S-EI-013 for every strategy (local add rejected, pre-existing Y→X kept in `inn(X)`) |

**Coverage count.** All **19/19** S-EI IDs have a disposition or reason. **13** were run as model
cases × 6 strategies (S-EI-004…016). **6** are real-layer-only, with the reason and model analogue
given (001, 002, 003, 017, 018, 019). No scenario ID was added. Checked by script (measured,
2026-10-25): `19 S-EI ids dispositioned; 13 model-run rows match MATRIX; 6 real-only with reason`.

```sh
# from the plan bundle; RUN = saved stdout of run.sh edge_models
python3 - <<'EOF'
import re
m=set(re.findall(r'S-EI-\d{3}', open('design/scenario-matrix.md').read()))
txt=open('evidence/edge-identity.md').read().replace('**V**','V')
sec=txt.split('## 5.')[1].split('**Coverage count.**')[0]
rows=re.findall(r'^\| (S-EI-\d{3}) \| [^|]+\|((?: [SVN—] \|){6})', sec, re.M)
ids=[r[0] for r in rows]
assert len(ids)==len(set(ids)) and set(ids)==m
run=[r for r in rows if '—' not in r[1]]
mat={l.split()[1]: ''.join(l.split('|')[1].split()) for l in open(RUN) if l.startswith('MATRIX S-EI')}
assert all(''.join(c.strip() for c in x.split('|') if c.strip())==mat[i] for i,x in run)
EOF
```

**Tallies (measured):**

| Candidate | satisfies | expected-violation | not-applicable |
| :-- | --: | --: | --: |
| I1-fresh | 8 | 4 | 1 |
| I2-imm-key | 11 | 1 | 1 |
| I2-imm-map | 10 | 2 | 1 |
| I2-mut-key | 11 | 2 | 0 |
| I3-key | 9 | 3 | 1 |
| I3-map | 8 | 4 | 1 |

**Read the V's by kind, not by count.** Candidate-invariant violations: I3 on EI-09/EI-16
(S-EI-005, S-EI-006, S-EI-014 PART-2), I3 on EI-10 as formulated in `MIG-001[I3]` (legacy ids
resolve only through an alias table), and I3-nsless on EI-14. Every other V is a DQ property
(S-EI-007, -009, -010, -012, I1's S-EI-014 PART-1). The tally is not a ranking. Which DQ
properties matter is the operator's call (Issue 3.2).

## 6. Extra cases (measured model output)

| Case | Declared | Observed |
| :-- | :-- | :-- |
| `S-EI-004[legacy-replace naive-index] ORACLE-EI-001` | V | V. Production replay rule + production-shaped index. Order `[ra@4, ra@5]` (original add, then the newer same-ID add to K2): `EI-11 STALE incoming index {"K1": {e}, "K2": {e}} != live {"K2": {e}}`. The reverse order has no stale entry. **Model reproduction of baseline F1** (order dependence and stale `inn`) |
| `S-EI-004[legacy-replace fixed-index]` | S | S. Same replay rule, index repaired on endpoint change: both orders `inn(K1)={}`, K1 unblocked, 0 faults, converge. **F1 is an index-maintenance defect, independent of the identity strategy** (model; inferred for production) |
| `ORACLE-EI-002[I2-mut-key naive-index S-EI-011]` | V | V. `after ra@6 EdgeRetarget{to: B}: EI-11 STALE incoming index {"A": {e}, "B": {e}} != live {"B": {e}}`; replicas also differ after sync. An identity-preserving retarget makes F1 reachable from **local** writes unless the index is repaired |
| `ORACLE-EI-003[I2-imm-key arrival-order S-EI-016]` | V | V. `DIVERGENCE: order [ra@4,ra@5,rb@4,rb@5,rb@5] … vs order [ra@5,rb@4,ra@4,rb@5,rb@5]`. Convergence checker sensitivity |
| `ORACLE-EI-004[I2-imm-key delete-as-null S-EI-008]` | V | V. `after Del(a), Set(c,null): {"a":null,…,"c":null}`. Removal/null checker sensitivity |
| `S-EI-015[I3-nsless-key]` | V | V. A crafted earlier prov-namespace assertion of `(T, blocks, K)` gets the **same key** as work's edge: `x after crafted prov events: ns=prov payload={"note":"prov-overwrite"} excluded=true asserters={"mallory"}`. A namespace-free relation key lets a foreign namespace take over a work edge in the unrestricted projection (EI-14) |
| `MIG-001[I1]` | S | S. 8 frozen EdgeAdd birth ids (legacy 7 + baseline 1) re-derived by `pim_core`; identity = stored id for all 8; 2 frozen EdgeRemove; no new op needed to read |
| `MIG-001[I2]` | S | S. Same identity function as I1 for births. Update/restore/retarget need **new** ops (section 10) |
| `MIG-001[I3]` | V | V. `0/8 legacy EdgeIds equal their relation key`; legacy citations need an alias table or a second identity scheme. 0 relation groups hold >1 legacy edge, so nothing would collapse in these fixtures |
| `NC-001` | S | S (off by default; see section 2 for the forced failure) |

## 7. Counterexample traces (model)

Each trace is from the run output (`rN@L [ns] Op`). Ids are 12-hex model hashes.

1. **I3 S-EI-005 (multiplicity collapse).** `ra@5 [prov] EdgeAdd(43994474f463 E-supports->K
   {"confidence":0.9} by alice)`; `Cite(C1, 43994474f463)`; bob concurrently asserts the same
   relation with 0.4 and cites it. Result: `live E-supports->K = ["43994474f463"]`; both
   citations resolve `confidence 0.4`. Removing alice's assertion → `present=false K blockers {}`
   (bob's evidence is gone too). Excluding alice's → `default edges {}`.
2. **I3 S-EI-006 (citation attribution).** After alice's chain (update, retarget, remove,
   restore), bob re-asserts `E-supports->K` with 0.1. C's citation of alice's original key
   resolves `({"confidence": 0.1}, present=true, asserters {"alice","bob"})`.
3. **I1 S-EI-007 (fork).** `ra@4 EdgeRemove(2766606c028a)`; `ra@5 EdgeAdd(492c4890f62f …
   {"p":1,"q":0})`, plus rb's replacement `{"p":0,"q":2}` → two live assertions.
   **I2-imm-map / I3-map:** `EdgeSetMap {"p":1,"q":0}` vs `{"p":0,"q":2}` at equal lamport → rb
   wins → `{"p":0,"q":2}` (p edit lost; this is the measured current behaviour, baseline S-EI-007).
4. **I1 S-EI-009 (restore forks).** Removed e `{"v":1}`; ra restores with `{"v":10}`, rb with
   `{"v":20}` → `["b43597c2270b={"v":10}", "e7213da37c57={"v":20}"]`.
5. **I1 / I2-imm S-EI-010 REPL-1.** Both replicas move `T-blocks->A` to A2:
   `[("2b60cfd019f5","A2","blocks"), ("88131daf4175","A2","blocks")]`.
   **I2-mut REPL-2:** ra retargets to A2, rb to A3 at equal lamport → live targets `{"A3"}`; ra's
   intent is silently gone (still visible in history/audit).
6. **I2-mut S-EI-012 CIT-TY.** C cites `bba16f49f316` (a `relates` edge); `EdgeRetype → blocks`
   → the citation resolves as `blocks`. Handles `bba16f49f316 -> bba16f49f316 -> bba16f49f316`.
7. **I1 S-EI-014 PART-1.** ra excludes `40ae…`; rb concurrently updates it, which under I1 is
   `EdgeRemove(40ae…)` + `EdgeAdd(53bd…)` with rb's (Included) view of participation. Merged:
   `current assertion 53bd723c2711 excluded=false`. The exclusion is lost, depending on a race.
   **I3 PART-2:** bob asserts the same relation; alice's `EdgePart(82f4e3b86c4f, true)` hides
   bob's too.
8. **F1 shape** (`ORACLE-EI-001`, `ORACLE-EI-002`): see section 6.

## 8. Trade-off profiles (model observations, not dispositions)

From the `PROFILE` notes of the S cases and the V cases:

| Observation | I1 | I2-imm | I2-mut | I3 |
| :-- | :-- | :-- | :-- | :-- |
| Citation follows payload update (S-EI-006) | N (new id; old id = superseded assertion; no forward link) | Y | Y | Y |
| Citation follows endpoint change | N | N (new instance) | Y | N (new key) |
| Restore keeps the restored handle's id | N | Y | Y | Y |
| Distinct handles across update/retarget/remove/restore | 4 | 2 | 1 | 2 |
| Second identical assertion | new live edge (no dedupe) | new live edge | new live edge | deduped into the key |
| Remove vs concurrent update (S-EI-009a) | update **resurrects** under a new id (`{"v":2}` live); remover's intent lost | stays removed; payload register keeps `{"v":2}` | as I2-imm | as I2-imm |
| Concurrent restores, different payloads | two live edges | one; LWW payload (`{"v":20}`, rb wins tie) | as I2-imm | one; LWW payload |
| Concurrent retargets to different targets | 2 edges (A2, A3) | 2 edges | **1 edge (A3), LWW** | 2 keys (A2, A3) |
| Id across type change | new | new | kept (citation drift) | new key |
| Nested sibling edits `b.x`/`b.y` concurrent | fork, each keeps one | one lost (top-level key LWW) | one lost | one lost |
| Payload edit on edge into tombstoned target | **rejected** (replacement add hits A14) | allowed | allowed | allowed |
| Participation after remove + restore | copied by the restorer (best effort) | kept (same id) | kept | kept (key) |
| Participation scope | per assertion | per assertion | per assertion | **per relation, all asserters** |

No modelled strategy preserves concurrent edits to different subkeys of one nested value. A
per-path payload register would, but it was **not modelled** (its interaction with whole-key
removal is an open design question for Issue 3.2).

## 9. Permutation counts (measured)

`PERMUTATIONS folded=31503` over the whole run. This includes the partial folds of oracle cases,
which stop at the first counterexample. Per scenario (shared by the strategies unless shown):

| Scenario | Orderings per candidate |
| :-- | :-- |
| S-EI-004 | 2 + 2 (verify on/off; crafted) ; I2-mut 2 (retarget) |
| S-EI-005 | 24 (4 events) |
| S-EI-007 | I1 24 (4 events); others 2 |
| S-EI-008 | I1 24 (nested, 4 events); others 2 |
| S-EI-009 | remove-vs-update I1 6, others 2; concurrent restores I1 2, I2 24, I3 2 |
| S-EI-010 | I2-mut 2; others 24 |
| S-EI-011 | 5040 (7 events incl. duplicate and stale); I2-mut 24 (4 events) |
| S-EI-012 | I2-mut 2; others 24 |
| S-EI-013 | 2 |
| S-EI-014 | I1 6; others 2 |
| S-EI-016 | I1 5040 (7 events); others 120 (5 events: equal-clock tie on one key, stale, duplicate) |
| S-EI-006, S-EI-015 | sequential + two-replica sync, compared with `canon` equality; no permutation fold |

Every fold of every ordering ran `index_check`. All non-oracle orderings converged with zero
index faults.

## 10. Migration and cost analysis (inferred from the models plus cited source/measurements)

| Aspect | I1 fresh | I2 stable instance | I3 relation key |
| :-- | :-- | :-- | :-- |
| Legacy birth ids (`MIG-001`, measured over fixtures) | identity = stored id (8/8) | identity = stored id (8/8); births use the existing hash, creation iotas never rewritten | **0/8** match; needs an alias table (legacy id → key) or two identity schemes. Never rewrite creation iotas (EI-10, R3) |
| New journal ops | none (existing `EdgeAdd`/`EdgeRemove`) + A2's `EdgePart` | `EdgeRestore`, payload op(s) (`EdgeSetKey` and/or `EdgeSetMap`), and for the mutable variant `EdgeRetarget`/`EdgeRetype`, + `EdgePart` | assertion semantics for `EdgeAdd` (id = key, repeatable), payload op(s), + `EdgePart` |
| Can it ride existing ops? | yes | **no.** A same-ID `EdgeAdd` replays as a wholesale replace in current readers (EI-03, baseline S-EI-003), and with a changed endpoint it triggers F1. An additive field on `EdgeAdd` is dropped silently by current readers, and the decoded create no longer re-hashes to its id (F7, compatibility-baseline PW6) | partly. A key in the existing `id` field folds in current readers (replay accepts supplied ids, A15), but a second assertion is a same-ID add, so a current reader **replaces** the first asserter's payload wholesale (EI-03). Ids would not re-derive by the birth hash, so any verifier would flag them |
| Old reader on new ops | refuses replay for the whole store (closed `Op` enum; compatibility-baseline §6, CM-02) for any new op, including A2's `EdgePart` | same, for more ops | same |
| Index work | none beyond today (endpoints immutable; F1 unreachable from local writes, A18) | I2-imm: none. **I2-mut: index repair is mandatory** (ORACLE-EI-002 shows F1 becomes reachable from local writes) | none (endpoints are the key) |
| Multiplicity / citations | preserved; citations pin a superseded assertion after update | preserved; citations follow updates (and endpoint changes for I2-mut) | **collapsed** (EI-09/EI-16 counterexamples) unless asserters become part of the key, i.e. an assertion id, which is I2 |
| Tenant boundary | birth hash includes ns | same | **must include ns** (`[I3-nsless-key]` counterexample) |
| Participation (OD-11 input) | lost or race-dependent on update (PART-1) | stable per assertion | shared per relation (PART-2) |
| Public API | none added (plan boundary) | a future identity-preserving update API would be needed; not added | same |
| Facade / bindings (S-EI-018, CM-13) | unchanged semantics | new verbs + schema (Issue 4.2) | new verbs + id semantics |

**Reachability of F1 today (inferred, unchanged from baseline):** public `apply` never emits a
same-ID add (A18), so F1 needs a foreign or crafted journal. The `[legacy-replace fixed-index]`
case shows, in the model, that repairing the incoming index on endpoint change restores order
independence under the production replay rule.

## 11. Coverage notes and limitations

- **Model simplifications:**
  - one blocking type per role (`blocks` = dependency, `supports` = blocker), no AppSpec role
    tables, no kind restrictions;
  - node domain state reduced to open/done;
  - tombstone satisfaction fixed at the current rule (LC-25; OD-3 not varied here);
  - one actor per replica;
  - the I1 replacement copies the replacer's *view* of exclusion (best effort, so as not to
    straw-man I1);
  - payload values are canonical JSON strings.
- **Not modelled:**
  - an I3 variant with per-asserter sub-keys (that is an assertion id, i.e. converges on I2);
  - per-path payload registers;
  - `I2-mut-map` as a separate column (see §3.2);
  - personal (local) participation layer interactions (lifecycle `S-LC-037[A2-layered]` covers
    it for edges keyed by id; strategy-independent except that I3 keys it per relation);
  - lineage links from a superseded I1 id to its replacement;
  - real ExternalRef resolution or network monitoring (inertness is by construction).
- **N dispositions (5):** only S-EI-004 for the five strategies that cannot write a same-ID
  endpoint change. Their checks still ran and passed (both crafted-event folds converge, no
  stale entry).
- **Layer:** nothing here is measured on SQLite or Git. Current behaviour for S-EI-001…005,
  007, 010, 013, 015, 017–019 is in baseline.md (measured).

## 12. Production boundary (measured)

```text
$ git diff --stat e0d3abc -- crates apps Cargo.toml Cargo.lock rust-toolchain.toml scripts examples skills
(no output)
root Cargo.lock sha256: 1dafbd410543093dddcd47596849c9701724cb22429da06501c1febd7e9e8145 (unchanged)
probe Cargo.lock sha256: df9e137970be412bc411a198ac7ac182020d9b610597bedf42bc0a43ff01ea84 (unchanged)
```

No new production bug was found: the models exercise no production code. The model refines
existing follow-up **F1**: in the model, the stale-index effect is an index-maintenance defect
independent of the identity strategy, and an identity-preserving retarget (I2-mut) would make it
reachable from local writes. That is input to Issue 3.2 and to the lifecycle ADR's
implementation item 5. It is not a fix.

## 13. Reproduce

```sh
# from the worktree root
bash docs/plans/plan-006-james-dixson-f3ddb6/probes/run.sh edge_models
PIM_PROBE_NEGATIVE_CONTROL=1 bash docs/plans/plan-006-james-dixson-f3ddb6/probes/run.sh edge_models   # must exit nonzero
```
