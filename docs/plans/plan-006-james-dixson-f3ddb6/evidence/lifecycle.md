---
type: Evidence
okf_spec: OKF-PLAN
description: Isolated reference models of lifecycle alternatives A1/A2/A3 x shared/local placement run against 38 common S-LC scenarios (233 cases, 2236 permutations in Issue 2.1; extended by Issue 2.2 with an A3 later-wins variant and an A2 layered placement to 272 cases, 2974 permutations), with dispositions, counterexample traces and cost analysis; model results only.
---
# Lifecycle alternatives: reference-model evidence (plan-006 Issue 2.1, discharges SC3 in part)

> **MODEL RESULTS — these do not add production operations and do not certify production
> backends.** Everything in sections 3–6 comes from isolated reference models in
> [probes/tests/lifecycle_models.rs](../probes/tests/lifecycle_models.rs). The models are pure
> Rust, self-contained in that file, and never call a pim write path. A model result is
> evidence about a *design*, not about shipped pim or a future client. Current production
> behaviour is in [baseline.md](baseline.md) (measured). This file makes **no recommendation**.
> The decision belongs to Issue 2.2's proposed ADR.

Labels: **measured** = output of the run in section 2; **model** = a property of the reference
model (also measured, as model output); **source** = `path:line` at `e0d3abc`; **inferred**.
Scenario and requirement IDs come from [scenario-matrix.md](../design/scenario-matrix.md) and
[grounding.md](../design/grounding.md).

## 1. Placement of the model code

- Everything is in one file, `probes/tests/lifecycle_models.rs`. Nothing was added to
  `probes/src/`. Reason: Issue 3.1 (`edge_models`) compares edge-identity strategies, and those
  need their own edge state. Sharing this lifecycle model would couple 3.1 to choices made here.
  3.1 may copy or lift parts and must record that it did.
- Shared harness used unchanged: `pim_plan006_probes::{Cases, negative_control}`.
- `pim_core` is used **only** by case CAL-001. It parses the shipped `apps/*.toml` and asserts
  that the model specs match them. No other pim type or write path is involved.
- No new dependency. Probe `Cargo.lock` sha256 is unchanged:
  `df9e137970be412bc411a198ac7ac182020d9b610597bedf42bc0a43ff01ea84` (measured).

## 2. Run (measured, 2026-10-25T22:24Z, worktree at branch `plan-006-james-dixson-f3ddb6-execute`)

| Run | Command (from worktree root) | Result |
| :-- | :-- | :-- |
| SC3, hermetic | `test -s docs/plans/plan-006-james-dixson-f3ddb6/probes/run.sh && bash docs/plans/plan-006-james-dixson-f3ddb6/probes/run.sh lifecycle_models` | exit 0, wall 12 s (cold `Finished ... in 11.53s`), `target-mode: fresh-temp ...`, `CASES lifecycle_models=233`, `CASES-SUMMARY target=lifecycle_models run=233 passed=233 failed=0`, `PERMUTATIONS folded=2236`, `probe-exit: 0`; store-tmp and target dir absent after the run |
| Shared target | `PIM_PROBES_TARGET_DIR=/tmp/p6-probes-target bash .../run.sh lifecycle_models` | exit 0, `target-mode: override /private/tmp/p6-probes-target`, `CASES lifecycle_models=233`, `probe-exit: 0` |
| **Issue 2.2 re-run, hermetic** (2026-10-25T22:32Z, after the section 10 extension) | `bash docs/plans/plan-006-james-dixson-f3ddb6/probes/run.sh lifecycle_models` | exit 0, cold `Finished ... in 11.25s`, `target-mode: fresh-temp ...`, **`CASES lifecycle_models=272`**, `CASES-SUMMARY target=lifecycle_models run=272 passed=272 failed=0`, **`PERMUTATIONS folded=2974`**, `probe-exit: 0`; store-tmp absent after the run |
| Issue 2.2 re-run, shared target | `PIM_PROBES_TARGET_DIR=/tmp/p6-probes-target bash .../run.sh lifecycle_models` | exit 0, `target-mode: override /private/tmp/p6-probes-target`, `CASES lifecycle_models=272`, `probe-exit: 0` |
| Issue 2.2 negative control | `PIM_PROBE_NEGATIVE_CONTROL=1 PIM_PROBES_TARGET_DIR=/tmp/p6-probes-target bash .../run.sh lifecycle_models` | `CASE NC-001 FAIL`, `CASES lifecycle_models=271`, `run=272 passed=271 failed=1`, `probe-exit: 101`, exit 101 |
| Issue 2.2 declared-row control (incidental) | First draft of `A3LW_EXP` had the S-LC-038/S-LC-039 positions swapped | `S-LC-038[A3lw-shared] FAIL \| UNEXPECTED disposition: declared expected-violation observed satisfies`, `S-LC-039[A3lw-shared] FAIL \| ... declared satisfies observed expected-violation`, `failed=2`, `probe-exit: 101`. Corrected row then passed |
| Issue 2.2 lint | `rustfmt --edition 2024 --check tests/lifecycle_models.rs`; `cargo clippy --locked --offline --test lifecycle_models` | clean / 0 warnings |
| Negative control | `PIM_PROBE_NEGATIVE_CONTROL=1 PIM_PROBES_TARGET_DIR=/tmp/p6-probes-target bash .../run.sh lifecycle_models` | `CASE NC-001 FAIL`, `CASES lifecycle_models=232`, `failed=1`, `test result: FAILED`, `probe-exit: 101`, exit 101 |
| Unknown target | `bash .../run.sh nosuch` | exit 2 |
| Mutation control | Temporarily changed S-LC-010's declared row `VSSSSS` → `SSSSSS`, ran, then restored the file (sha256 prefix `6a155cf8db931ed4` before = after) | `CASE S-LC-010[A1-shared] FAIL \| UNEXPECTED disposition: declared satisfies observed expected-violation ...`, `failed=1`, exit 101. An undeclared outcome fails the target |
| Lint | `rustfmt --check --edition 2024 tests/lifecycle_models.rs`; `cargo clippy --locked --offline --test lifecycle_models` | clean / 0 warnings |

Issue 2.1's CASES line was `CASES lifecycle_models=233`; after the Issue 2.2 extension
(section 10) it is **`CASES lifecycle_models=272`** = 233 + 38 `[A3lw-shared]` cases + 1
`S-LC-037[A2-layered]` case. The target asserts `n > 0`. Issue 2.1's 233 cases:

- 228 = 38 scenarios × 6 candidates;
- S-LC-005[A1d-shared] (the other A1 horn);
- ORACLE-001 and ORACLE-002 (checker sensitivity);
- CAL-001 (spec calibration);
- NC-001.

**Pass rule.** Each case declares an expected disposition: **S** satisfies, **V** expected
counterexample, **N** not-applicable with reason. A case passes iff the observed disposition
equals the declared one. Expected counterexamples print as `MODEL expected-violation` with the
violated requirement and a trace. Any other outcome, or a panic in the harness, fails the case
and the target.

## 3. Model definitions (model)

### 3.1 Common substrate

- **State.** One projection per replica:
  - nodes: `born (ns, kind)`, a domain `status` LWW register, monotone `tomb`, monotone gate
    `resolved`, and a set of inert ref locators;
  - edges: `born (ns, from, to, ty)` and a `present` LWW register;
  - per-namespace AppSpec binding: an LWW register `(app, version)`;
  - an event log keyed by stamp.
- **Simplification.** The model folds core `status` and `props.status` into one domain register.
  LC-01, LC-27 and the precedence rule are measured in the baseline and are not modelled.
- **Clock and merge rule.** Stamp = `(lamport, replica)`. Ties are broken by replica id
  (lexicographic, so `r2` beats `r1`). Every register is LWW over `(stamp, value)`. Tombstone and
  gate-resolved are monotone. The log is a map, so duplicate events are idempotent.
- **Fold.** Fold is total, with no validation (mirrors A15). It is order-independent by
  construction, and the permutation checks verify this.
- **Local validation** (mirrors A14/A29). A target must exist and not be tombstoned. Status values
  must be in the kind's vocabulary. Blocking cycles are rejected at write time. One extra rule
  applies: *a hide state exits only to the kind's initial status*. It models a conservative A1
  spec, and A2/A3 never enter hide states.
- **Triggers.** Triggers fire only on local apply: `status:*`, `close:*`, `reopen:*`,
  `gate_resolved:*`. Fold never emits.
- **Readiness** (mirrors A8–A10, model spec):
  - roles: Dependency, Blocker (incoming), Children (all parent-role children of `to`), and
    Parent (transitive fixpoint; a done parent passes nothing);
  - role is taken from the edge namespace's spec;
  - satisfaction = tombstoned (current LC-25, parameterised) ∨ status ∈ `done` ∨
    (gate kind ∧ resolved); a missing target is unsatisfied;
  - **P-SAT: satisfaction never consults participation.** Edge *presence* is consulted;
    edge *participation* is not;
  - `ready_all` = in-namespace, live, kind not excluded, actionable, not blocked.
    `ready_default` = `ready_all` ∩ default participation. Both are reported because LC-23
    (candidacy) is a decision question;
  - `cycles` reports every member of a blocking cycle (model spec). Production differs; see
    baseline F2/F3.
- **Mixed apps.** Interpretation `Source` (baseline, LC-10) or `Dest` (each target judged by
  its own namespace's spec, LC-28).
- **Queries:**
  - default list (live ∧ participates);
  - explicit status query (domain state, participation ignored);
  - full-id inspect (any born node, including tombstoned or excluded);
  - prefix inspect (tombstones never match; participation ignored);
  - normal traversal (present ∧ edge participates ∧ target live ∧ target participates);
  - historical traversal (every edge ever added, any presence or participation, to any born
    node);
  - audit (every journaled event touching an id).
- **Tenant view.** Fold only the allowed namespaces' events. An edge belongs to its `from`
  namespace.
- **AppSpecs** (calibrated by CAL-001 against `apps/*.toml`):
  - issue v1/v2/v3, guidance v1/v2, provenance v1;
  - A1 vocabulary extension: an `archived` hide state for issue and provenance kinds. Guidance
    uses its existing `retired`;
  - each spec has a declarative `default_excluded` state set:

    | Spec | `default_excluded` |
    | :-- | :-- |
    | issue v1 | `{archived}` |
    | issue v2 | `{archived, closed}` |
    | guidance v1 | `{retired}` |
    | guidance v2 | `{retired, superseded}` |
    | provenance v1 | `{archived, retracted}` |

  - issue v3 = A1d, where `archived` counts as **done**.

### 3.2 Alternatives × placements

**Placement rule.** AppSpec content (view and derivation rules) is always shared, because it is
bound and versioned per namespace. *Placement* decides where the **hide action** lands:

- **shared:** journaled; it replicates.
- **local:** agent-local view config, never journaled.

| Candidate | State added | hide(n) / restore(n) | Edge hide | Default participation of a node |
| :-- | :-- | :-- | :-- | :-- |
| A1-shared | none (AppSpec gains a hide state per kind) | `SetStatus(hide_state)` / `SetStatus(initial)` (journaled; no-op if already view-excluded in another state) | **not representable**; only approximation is `EdgeRemove` | status ∉ spec `default_excluded` |
| A1-local | local set of filtered states per ns | add / remove the node's **current state** to the personal filter | not representable | status ∉ `default_excluded` ∧ status ∉ personal filter |
| A2-shared | LWW `part` register on nodes and edges; new ops `NodePart`, `EdgePart` | `NodePart(excluded=true/false)` | `EdgePart` | `¬part` (spec-independent; ignores `default_excluded`) |
| A2-local | local node/edge exclusion sets | insert / remove | local set | `¬local` |
| A3-shared | LWW `ovr: Option<bool>` on nodes and edges; new ops `NodeOverride`, `EdgeOverride`; derivation rule = spec `default_excluded` | `NodeOverride(Some(true))` / `NodeOverride(None)` (clear). `pin` = `Some(false)` | `EdgeOverride` (edge derivation is always Included) | override if set, else derived from (spec version, status). **Precedence: override > derivation > Included (static, not temporal)** |
| A3-local | local override maps | insert / remove | local map | local override if set, else derived |

## 4. Disposition table (measured model output)

Columns: A1s = A1-shared, A1l = A1-local, A2s, A2l, A3s, A3l. S = satisfies, **V** = expected
counterexample, N = not-applicable. The table reproduces the run's `MATRIX` lines verbatim.

| Scenario | Topic (requirements) | A1s | A1l | A2s | A2l | A3s | A3l |
| :-- | :-- | :-: | :-: | :-: | :-: | :-: | :-: |
| S-LC-001 | deferred blocker, X0 calibration (LC-04/05) | S | S | S | S | S | S |
| S-LC-002 | in_progress / blocked-status blockers (LC-04) | S | S | S | S | S | S |
| S-LC-003 | tombstone releases (LC-25 both settings); hide ≠ tombstone (LC-16) | S | S | S | S | S | S |
| S-LC-004 | missing target; 6 orderings of create/hide/edge (LC-05/13/18) | S | S | S | S | S | S |
| S-LC-005 | excluded unfinished dependency still blocks (LC-13/23/24) | S | S | S | S | S | S |
| S-LC-006 | excluded unfinished child, children role (LC-13) | S | S | S | S | S | S |
| S-LC-007 | excluded blocked parent epic propagates (LC-13) | S | S | S | S | S | S |
| S-LC-008 | excluded evidence keeps claim pending; cites inert (LC-13) | S | S | S | S | S | S |
| S-LC-009 | excluded gate blocks; exclusion is not a predicate (LC-13/34) | S | S | S | S | S | S |
| S-LC-010 | excluded closed blocker stays satisfied (LC-13) | **V** | S | S | S | S | S |
| S-LC-011 | full-id / prefix inspection (LC-08/14) | S | S | S | S | S | S |
| S-LC-012 | default list vs recall; hide ≠ retirement (LC-15/24) | **V** | **V** | S | S | S | S |
| S-LC-013 | lineage history with X1/X2/X4/X5 (LC-14/15) | **V** | S | S | S | S | S |
| S-LC-014 | removed edge: history only (LC-09) | S | S | S | S | S | S |
| S-LC-015 | independently excluded edge R1/R2/R5 (LC-13/14/32) | **V** | **V** | S | S | S | S |
| S-LC-016 | normal node → excluded nodes (LC-23/32) | S | **V** | S | S | S | S |
| S-LC-018 | closed-but-blocked explanation, also hidden (LC-06/26) | S | S | S | S | S | S |
| S-LC-019 | domain query independent of participation (LC-16) | **V** | S | S | S | S | S |
| S-LC-023 | accepted/retracted stay satisfied and distinct (LC-13/15) | **V** | S | S | S | S | S |
| S-LC-025 | mixed app, source vs dest spec (LC-10/13/28) | **V** | S | S | S | S | S |
| S-LC-026 | tenant view: missing target, no leak (LC-20) | S | S | S | S | S | S |
| S-LC-027 | tenant inspection/history/audit, R1/R5/R6 (LC-20/21/35) | S | S | S | S | S | S |
| S-LC-028 | unbound/raw ns (LC-28/30) | N | N | S | S | S | S |
| S-LC-029 | triggers: hide/restore/sync fire nothing (LC-12/19) | **V** | S | S | S | S | S |
| S-LC-030 | cold rebuild = live; refs inert; local config untouched (LC-19/22) | S | S | S | S | S | S |
| S-LC-031 | equal-lamport exclude vs restore; lossless restore (LC-17/18) | **V** | N | S | N | S | N |
| S-LC-032 | duplicates/stale/equal-clock, 720 orderings (LC-18) | S | N | S | N | S | N |
| S-LC-033 | concurrent exclude vs Close (LC-16/18) | **V** | **V** | S | S | S | S |
| S-LC-034 | concurrent tombstone vs restore (LC-07/33) | S | S | S | S | S | S |
| S-LC-036 | AppSpec v1→v2 concurrent with hide (LC-29/31) | S | S | S | S | S | S |
| S-LC-037 | personal vs shared hide (LC-22) | S | S | S | S | S | S |
| S-LC-038 | override precedence and clearing (LC-31) | N | N | N | N | S | S |
| S-LC-039 | mutation permissions excluded vs tombstoned (LC-07/17/34) | **V** | **V** | S | S | S | S |
| S-LC-040 | audit of tombstoned/removed/excluded (LC-22/35) | S | S | S | S | S | S |
| S-LC-041 | restore is not undelete (LC-33) | S | S | S | S | S | S |
| S-LC-042 | waits-for: tombstoned/open/hidden children (LC-13/25) | S | S | S | S | S | S |
| S-LC-044 | remote hide materializes on tombstoned node (LC-07, CM-14) | S | N | S | N | S | N |
| S-LC-045 | merged cycle with an excluded member (EI-08, LC-13) | S | S | S | S | S | S |

**Tallies (measured):**

| Candidate | satisfies | expected-violation | not-applicable |
| :-- | --: | --: | --: |
| A1-shared | 25 | 11 | 2 |
| A1-local | 28 | 5 | 5 |
| A2-shared | 37 | 0 | 1 |
| A2-local | 34 | 0 | 4 |
| A3-shared | 38 | 0 | 0 |
| A3-local | 35 | 0 | 3 |

**Extra cases (measured):**

| Case | Declared | Observed |
| :-- | :-- | :-- |
| S-LC-005[A1d-shared] | V | V. A1 with `archived ∈ done`: all three hides release dependents |
| ORACLE-001[A2-shared naive] | V | V. Strawman "excluded satisfies" on A2 is caught by the LC-13 checker |
| ORACLE-002[arrival-order register] | V | V. An arrival-order register diverges, `{Some(false), Some(true)}`, while the LWW fold converges on the same events |
| CAL-001 | S | S. 27 kind/edge/readiness facts match `apps/*.toml` |
| NC-001 | S | S |

**N reasons:**

- S-LC-028 A1: "A1 cannot hide n1: no AppSpec vocabulary/view in its namespace (unbound/raw)".
- S-LC-031/032/044 local: "participation is never journaled or replicated, so no cross-replica
  participation events exist to order, duplicate or replay".
- S-LC-038 A1/A2: no derivation-plus-override layering.

**Permutations (measured).** `PERMUTATIONS folded=2236` over the whole run. Per scenario:

| Scenario | Orderings (shared placement) | Orderings (local placement) |
| :-- | :-- | :-- |
| S-LC-004 | 6 (3 events) | 2 |
| S-LC-031 | 4 (2 variants × 2) | — |
| S-LC-032 | 720 (6 events: duplicate, stale, concurrent close, equal-clock tie) | — |
| S-LC-033 | 2 + 2 | 1 + 1 |
| S-LC-034 | 2 | 1 |
| S-LC-036 | 2 | 1 |
| ORACLE-002 | 2 | 2 |

All shared-placement folds converged. None of the 38 scenarios produced a divergence.

## 5. Counterexample traces (model)

Each trace is from the run output (`rN@L [ns] Op`, `LOCAL` = personal config, never journaled).

1. **A1-shared S-LC-010 (hiding a done blocker un-satisfies it).** `r1@5 SetStatus(A=closed)` ;
   `r1@7 EdgeAdd(e1 B→A blocks)` ; hide(A) = `r1@12 SetStatus(A=archived)` → B blocked by
   `["A"]`. `archived` is not done, and the prior `closed` is overwritten.
2. **A1d-shared S-LC-005 (the other horn).** Bind issue v3, where `archived` is done;
   `EdgeAdd(e1 Bo→Ao)` ; hide(Ao) = `SetStatus(Ao=archived)` → Bo `blockers []`. Same for the
   in_progress and deferred blockers. **With one hide state, A1 violates either S-LC-010 (hide
   state not done) or S-LC-005/LC-13 (hide state done).** Avoiding both needs a hide state per
   (domain state × hidden). That is an orthogonal participation dimension encoded in the
   vocabulary.
3. **A1-shared S-LC-023 / S-LC-025 (assessment lost; mixed-app regression).**
   - S-LC-023: hide(K1 accepted) = `SetStatus(K1=archived)` → D1 `derived-from` K1 blocked;
     K3 `supports` D3 → D3 blocked.
   - S-LC-025: `r1@6 SetStatus(K=accepted)` ; `r1@7 EdgeAdd(e1 T→K blocks)` ;
     `r1@8 SetStatus(K=archived)`. Destination-spec satisfaction of T goes true→false.
     Source-spec stays false.
4. **A1-shared S-LC-012 / S-LC-013 (hide = retirement / supersession lost).**
   - S-LC-012: hide(r5 active) = `SetStatus(r5=retired)`. `status_query(active)` no longer
     contains r5.
   - S-LC-013: hide(old superseded) = `SetStatus(old=retired)`.
5. **A1-shared S-LC-019.** hide(D closed) → `status=archived`. D drops out of
   `status_query(closed)`.
6. **A1-shared S-LC-029 (hide is a workflow transition).** hide/restore of open B and closed C
   fired:
   - `status:B:open->archived`
   - `status:B:archived->open`
   - `status:C:closed->archived`
   - `reopen:C`
   - `status:C:archived->open`
7. **A1-shared S-LC-031 (equal-lamport race and lossy restore).** Base: `r1@5 SetStatus(A=in_progress)`,
   `r1@6 SetStatus(A=archived)`, synced to r2. The races then run at equal lamport, with r2
   winning ties:
   - restore@r1 (`SetStatus(A=open)`) vs re-hide@r2 (`SetStatus(A=archived)`) → `false|archived`;
   - hide@r1 vs restore@r2 → `true|open`. Wanted `true|in_progress`;
   - sequential hide→restore → `open`.

   The restore cannot recover `in_progress` without storing the prior state.
8. **A1-shared S-LC-033 (concurrent hide vs Close: one is lost).** Base A `in_progress`, synced.
   Wanted `closed|false` in both variants.
   - hide@r1 `SetStatus(A=archived)` vs close@r2 `SetStatus(A=closed)`, equal lamport → over
     both orderings `closed|participates=true` (the hide was lost).
   - Swapped (hide@r2) → `archived|false` (the closure was lost).
9. **A1-shared S-LC-039 (hidden work is frozen).** hide(A in_progress) → `archived` ;
   `SetStatus(A=blocked)` → rejected: `transition archived->blocked not declared (hide state
   exits only to initial)`. Close is also rejected. A restore then yields `open`.
10. **A1 (both) S-LC-015 (no edge participation).** `hide_edge` is not representable. The only
    approximation is `r1@14 EdgeRemove(e1)` / `r1@15 EdgeRemove(e2)`. W's blockers go
    `["T"]`→`[]`, and K is released. Lineage edge e3 stays historically followable (history
    includes removed edges).
11. **A1-local S-LC-012 / S-LC-016 (state-granular filter over-hides).**
    - S-LC-012: `LOCAL view-filter +state rules:active (for r5)` also hides r2. Default list =
      `{r1}`, recall = `{}`.
    - S-LC-016: `+state work:open (for X)` hides N itself. Default list = `{}`.
    - S-LC-005: the three hides collateral-hid 2 unrelated nodes.
12. **A1-local S-LC-033 / S-LC-039 (the filter does not follow the node).** `LOCAL view-filter
    +state work:in_progress (for A)` ; `r1@9 SetStatus(A=blocked)` → A reappears
    (participates=true). After a concurrent Close, A is `closed|true`.

**Where A2 and A3 differ (not violations).**

- **S-LC-036.** AppSpec guidance v1→v2 (v2 also hides `superseded`):
  - A2: `[]` nodes change participation;
  - A3: `["g1"]` changes; g3 is pinned by an include override, which wins;
  - A1: `["g1", "g3"]` change.
- **S-LC-032 final state.** A2/A3 end `participates=true, status=closed`. A1 ends
  `true, open`: the concurrent close@b+1 was overwritten by restore@b+3, because both live in
  the one status register. This is convergent but lossy.
- **S-LC-005 candidacy (LC-23).** Under A2/A3 a hidden *open* node is still in `ready_all`, but
  not in `ready_default`. Under A1-shared it is in neither, because `archived` is not
  actionable.
- **S-LC-040 audit.** Local placements leave no journal record of a personal hide, by design
  (LC-22).
- **S-LC-041 restore of a tombstoned node.**
  - Shared A2/A3: rejected (`conflict: A is tombstoned`).
  - A1-shared: a no-op, since A is not in the hide state.
  - Local: a personal no-op.

  In every case A stays tombstoned and nothing is journaled.

## 6. Analysis (no recommendation)

### 6.1 Operator hypothesis

**Invariant 1: excluded unfinished work still blocks (LC-13).**

- A2 and A3 meet it in both placements, for every readiness role:
  - Dependency (S-LC-005, S-LC-016);
  - Children (S-LC-006, S-LC-042);
  - Parent (S-LC-007);
  - Blocker / evidence (S-LC-008);
  - gate (S-LC-009);
  - mixed-app (S-LC-025), raw (S-LC-028), merged cycle (S-LC-045);
  - edge exclusion (S-LC-015).

  Candidacy and satisfaction are reported separately (`ready_all` vs `ready_default`). In the
  model, compliance comes from policy **P-SAT** (satisfaction never reads participation), not
  from the data structure. ORACLE-001 shows the same A2 data under a naive policy violates
  LC-13. **Any candidate's ADR must state P-SAT explicitly.**
- A1 cannot meet LC-13 together with S-LC-010 for nodes (traces 1–2). It cannot express edge
  exclusion without releasing waiters (trace 10).
- A1-local meets LC-13 for nodes, because it never changes domain state. It fails edge
  exclusion (trace 10).

**Invariant 2: explicit historical followability (LC-14, LC-35).**

- All six candidates meet it. Full-id inspection, historical traversal and audit read the
  journal and ignore participation (S-LC-011, S-LC-013, S-LC-014, S-LC-027, S-LC-040).
- Under A1, followability of an "excluded" lineage edge holds only because history includes
  *removed* edges (trace 10). Normal traversal then loses the edge, and it cannot be restored as
  the same edge (the edge-identity question; Issue 3.1).
- A1-shared fails LC-15 alongside: what is followed shows a rewritten domain state (traces 3–5).

**Domain distinctions (LC-15, LC-16).**

- Only A1-shared conflates hide with retirement, supersession, retraction or completion:
  S-LC-012, S-LC-013, S-LC-019, S-LC-023 and S-LC-029 all have expected violations.
- A2 and A3 leave domain state untouched in every scenario (S-LC-019, S-LC-023, S-LC-033,
  S-LC-039).

### 6.2 Cost comparison (inferred from the model plus the cited source)

| Aspect | A1 app-only | A2 orthogonal register | A3 derived + override |
| :-- | :-- | :-- | :-- |
| Stored fields | None new. AppSpec vocabulary grows one hide state per kind lacking one (issue, provenance), with transitions from every state | +1 LWW register per node and per edge | +1 LWW `Option<bool>` override per node and per edge, plus a derivation rule in AppSpec |
| New journal ops (shared) | None (uses Set status) | 2 (`NodePart`, `EdgePart`) | 2 (`NodeOverride`, `EdgeOverride`) |
| Old-reader impact (shared) | Statuses are data; old readers accept them. Hidden nodes show an extra state | Replay decodes a closed `Op` enum (`#[serde(tag = "op")]`, `crates/pim-core/src/model.rs:100-103`; CM-02), so an old reader **fails replay** of a journal containing the new op. Needs versioning / refusal policy (Issue 4.2) | Same as A2 for ops. Additionally `AppSpec` is `deny_unknown_fields` (`crates/pim-core/src/appspec.rs:344-345`), so an old reader would reject a spec with a new derivation table (**inferred**, not probed) |
| Replication | Domain status replicates; the hide *is* a workflow write (triggers, guards: traces 6, 9) | One extra register. No interaction with status (S-LC-033) | One extra register. Visible participation also changes when a replicated spec binding changes |
| AppSpec version change | Default view changes retroactively (S-LC-036: 2 nodes) | No effect (0 nodes). Status-based app views (recall) remain app verbs | Retroactive for non-overridden nodes (1 node). Overrides are sticky across versions (static precedence) |
| Legacy data / migration | No new state to map. But a legacy Close cannot be told apart from "hidden" if `closed` is view-excluded (issue v2) | Default Included for every legacy node and edge. Legacy retired/superseded nodes stay in default lists unless explicit `NodePart` iotas are *appended* (never rewritten) or apps keep status views | Legacy nodes get derived participation from their status with no new iotas. Behaviour depends on the bound spec version |
| Edges | Not representable | Supported | Supported (derivation trivial: = A2) |
| Raw / unbound ns | Not representable (S-LC-028 N) | Supported | Supported (derived = Included) |
| Local placement | Zero journal cost. But the filter is state-granular: collateral hiding (2 nodes in S-LC-005; S-LC-012, S-LC-016) and it does not follow a node across state changes (S-LC-033, S-LC-039) | Zero journal cost; per-id precise; not auditable or shared (S-LC-037, S-LC-040) | Zero journal cost for overrides; derivation still shared via AppSpec |

Shared vs local (LC-22), measured in every candidate:

- shared placement journals exactly one event per hide and replicates it;
- local placement journals nothing, and other agents are unaffected (S-LC-037);
- shared readiness (`blocked`) is identical across agents under either placement (S-LC-037).

The placements are not exclusive. A design could offer both.

### 6.3 Decision questions informed (for Issue 2.2, not decided here)

- **LC-23.** Should a hidden actionable node be a ready candidate? The models expose both
  `ready_all` and `ready_default`.
- **LC-24.** Which alternative. Evidence: A1 fails 11 shared scenarios. A2 and A3 fail none and
  differ on spec coupling and migration (section 6.2).
- **LC-25.** Tombstone satisfaction is orthogonal to the alternatives. S-LC-003 and S-LC-009
  ran both settings.
- **LC-29 / LC-31.** A3's static precedence (override > derivation) was tested. A temporal
  precedence (the latest of override and spec change wins) was **not** modelled in Issue 2.1.
  **Issue 2.2 added it** (section 10): it has 3 expected counterexamples.
- **LC-32.** Edge participation independent of node participation: supported by A2/A3 and
  exercised in S-LC-015 and S-LC-016.
- **LC-33.** No candidate needs untombstone. Restore never undeletes (S-LC-034, S-LC-041).

## 7. Coverage notes

- **Every scenario tagged `lifecycle_models` or `both` has 6 cases.** The 38 IDs are 001–016,
  018, 019, 023, 025–034, 036–042, 044 and 045.
- **Not run here (tagged `real`/`baseline` only):** S-LC-017, S-LC-020, S-LC-021, S-LC-022,
  S-LC-024, S-LC-035 and S-LC-043. They are measured in [baseline.md](baseline.md).
- **Partial coverage:**
  - S-LC-019 and S-LC-036 have only their model parts here. The core-vs-props precedence of
    S-LC-019 is baseline-only, and the real replay of S-LC-036 belongs to the `compatibility`
    target (Issue 4.x).
  - S-LC-007 and S-LC-008 X0/X2 parts are measured in the baseline. Here they are re-run as
    model calibration.
- **Model simplifications that limit what the results say:**
  - the single domain-status register (no core/props split);
  - no edge-type `from`/`to` kind restrictions;
  - transition tables not modelled (beyond the hide-state rule);
  - Children-role cycles detected through the parent node as proxy;
  - only the default gate predicate (U3);
  - triggers reduced to status, close, reopen and gate events.
- **No new scenario IDs were added.** Extra cases (A1d, ORACLE-001/002, CAL-001, NC-001) are
  harness or variant checks, not matrix scenarios.

## 8. Production boundary (measured)

```text
$ git diff --stat e0d3abc -- crates apps Cargo.toml Cargo.lock rust-toolchain.toml scripts examples skills
(no output)
root Cargo.lock sha256: 1dafbd410543093dddcd47596849c9701724cb22429da06501c1febd7e9e8145 (unchanged)
probe Cargo.lock sha256: df9e137970be412bc411a198ac7ac182020d9b610597bedf42bc0a43ff01ea84 (unchanged)
```

No production bug was found by this issue: models exercise no production code.

## 9. Reproduce

```sh
# from the worktree root
bash docs/plans/plan-006-james-dixson-f3ddb6/probes/run.sh lifecycle_models
PIM_PROBE_NEGATIVE_CONTROL=1 bash docs/plans/plan-006-james-dixson-f3ddb6/probes/run.sh lifecycle_models   # must exit nonzero
```

## 10. Issue 2.2 extension (model; added 2026-10-25T22:32Z)

Issue 2.2's proposed ADR ([design/lifecycle-adr.md](../design/lifecycle-adr.md)) needed two
claims that Issue 2.1 had not modelled. Both were added to
[probes/tests/lifecycle_models.rs](../probes/tests/lifecycle_models.rs) as declared-expectation
cases under the same pass rule (observed disposition must equal the declared one). No scenario
ID was added; the new cases re-run existing S-LC scenarios under a variant. Nothing in sections
3–6 changed: the 233 Issue 2.1 cases still pass with their original declarations.

### 10.1 A3 with temporal ("later wins") precedence — `[A3lw-shared]`, 38 cases

- **Variant.** A thread-local switch `A3_LATER_WINS` changes only A3-shared's `npart`: an
  explicit override (`Some(x)`) applies iff its stamp is greater than the latest *derivation
  input* stamp, i.e. `max(node status stamp, namespace binding stamp)`; otherwise the derived
  value applies. Clearing (`None`) always yields the derived value. All registers remain LWW, so
  the variant is still convergent (every permutation check in the 38 scenarios passed).
- **Run.** Every SCENS entry is re-run for A3-shared with the switch on. Declared row
  `A3LW_EXP` (constant in the file).
- **Result (measured model output).** `TALLY A3lw-shared satisfies=35 expected-violation=3
  not-applicable=0`; `MATRIX-A3LW` lines show **V** for exactly S-LC-033, S-LC-036 and
  S-LC-039. Traces:
  1. **S-LC-039 (a workflow move un-hides).** `r1@9 NodeOverride(A=Some(true))` ;
     `r1@10 SetStatus(A=blocked)` → `participates=true`; `r1@11 SetStatus(A=closed)` →
     `participates=true`. Violates LC-34 as modelled (an excluded node stays excluded across
     permitted workflow moves).
  2. **S-LC-033 (a concurrent Close un-hides).** hide@r1 vs close@r2 at equal lamport, r2 wins
     the tiebreak: `status|participates = closed|true` over both orderings (want
     `closed|false`). Convergent, but the exclusion is lost depending on a tiebreak.
  3. **S-LC-036 (a spec rebind drops explicit choices).** `r1@10 NodeOverride(g4=Some(true))`,
     `r1@11 NodeOverride(g3=Some(false))` (pin), `r1@12/13 NodeOverride(g2=Some(true))`, then
     `Bind guidance v2`@r2 later or tie-winning: g2 and g4 are back in the default list (LC-29
     "explicit hides survive the version change" violated) and the g3 pin no longer beats the v2
     derivation (LC-31).
- S-LC-038 **passes** under the variant: its sequence (hide, status change into an excluded
  state, clear, pin, clear) does not distinguish the two precedences. S-LC-039 is the
  distinguishing scenario.
- **Interpretation (inferred).** Temporal precedence makes an explicit exclusion a one-shot
  suggestion that any later status change or spec rebind silently overrides. Static precedence
  (Issue 2.1's A3) has no violation. Under A3, static precedence is therefore the only
  measured-sound variant.

### 10.2 A2 layered placement (shared register + personal filter) — `S-LC-037[A2-layered]`, 1 case

- **Variant.** A thread-local switch `A2_LAYERED` makes A2-shared's node and edge participation
  `¬shared_excluded ∧ ¬personally_excluded`, where the personal sets are the never-journaled
  `Local` sets. The personal layer can only narrow the default view.
- **Checks (all satisfied; declared S):**
  - LC-22: a personal hide writes nothing to the journal and narrows only the hider's view; a
    shared hide journals exactly one event and replicates;
  - LC-13 / P-SAT: B (blocked by shared-hidden A) and D (blocked by personally hidden C) stay
    blocked, and `blocked` is identical on both replicas;
  - LC-23: hidden A and C are in `ready_all` but not in the hider's `ready_default`; the other
    replica's `ready_default` still contains C;
  - independence: a shared restore of C does not clear the personal exclusion of C; removing
    a personal entry cannot re-include a shared exclusion;
  - a personally excluded *blocking edge* still blocks, normal traversal omits it, historical
    traversal and full-id inspection ignore both layers (LC-13, LC-14);
  - cold rebuild from the journal equals live and leaves the personal layer untouched (LC-19);
    `audit(C)` contains no personal hide (LC-35).

### 10.3 Still not modelled (stated as unresolved in the ADR)

- A3-local with temporal precedence (local overrides carry no stamps in the model).
- Interaction of edge participation with same-ID edge replacement or endpoint change: edge
  identity is Issue 3.x (`edge_models`).
- The A3 derivation table being rejected by an old reader because `AppSpec` is
  `deny_unknown_fields` (`crates/pim-core/src/appspec.rs:344-345`): still **inferred**, not probed.
