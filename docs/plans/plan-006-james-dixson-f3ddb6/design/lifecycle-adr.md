---
type: Design
okf_spec: OKF-PLAN
description: >-
  PROPOSED lifecycle ADR - an orthogonal, reversible, shared participation register on nodes and edges (A2) with an optional narrowing personal layer; readiness never reads participation; A3 static kept as an operator alternative; every S-LC scenario dispositioned. Revised after the Issue 5.1 review: all model claims scoped to the AppSpec configuration that produced them; A2 recommendation re-examined and retained.
---
# Proposed ADR: memory participation is an orthogonal, reversible register that readiness never reads

**Status:** proposed (NOT accepted; see "Approval provenance")
**Date:** 2026-10-25
**Plan:** plan-006-james-dixson-f3ddb6 (Issue 2.2; discharges SC1 and SC3 in part)
**Upstream:** dixson3/pim#7 (partial; stays open)
**Companion:** [policy-matrix.md](policy-matrix.md) (per-axis current vs proposed behaviour)

Labels follow the plan's evidence discipline: **measured** (baseline probe on real pim),
**model** (isolated reference model; never production proof), **source** (`path:line` at
`e0d3abc`), **inferred**, **decision question**. Requirement IDs (`LC-`, `EI-`, `CM-`) and
anchors `A1…A29` are in [grounding.md](grounding.md); scenario IDs in
[scenario-matrix.md](scenario-matrix.md). Model evidence:
[evidence/lifecycle.md](https://github.com/dixson3/pim/blob/main/docs/plans/plan-006-james-dixson-f3ddb6/evidence/lifecycle.md) (`lifecycle_models`, 1070 cases: the 272
Issue 2.x cases under configuration **i1g1** = issue v1 + guidance v1, plus a 798-case declared
spec-configuration sweep over i2g1/i1g2/i2g2, evidence/lifecycle.md §11). Real
evidence: [evidence/baseline.md](https://github.com/dixson3/pim/blob/main/docs/plans/plan-006-james-dixson-f3ddb6/evidence/baseline.md) (`baseline`, 50 cases) and
[evidence/compatibility-baseline.md](https://github.com/dixson3/pim/blob/main/docs/plans/plan-006-james-dixson-f3ddb6/evidence/compatibility-baseline.md) (`compatibility`,
20 cases).

## Approval provenance

- **No operator acceptance of this ADR has occurred.** Its status is `proposed`, and it lives in
  the plan bundle (`design/`), not in `docs/adr/`. The accepted ADR index
  (`docs/adr/README.md`) is untouched.
- **Plan approval is not ADR acceptance.** The operator approved an *investigation* (plan
  Start Gate; [decision-authority](https://github.com/dixson3/pim/blob/main/docs/plans/plan-006-james-dixson-f3ddb6/references/decision-authority.md) lines 10–12, 19–21).
  That approval covers neither this recommendation nor any implementation.
- The recommendation is the assistant's. Green model tests and shipped behaviour are not
  operator approval (decision-authority line 21; grounding §1).
- Operator inputs that this ADR treats as **inputs, not conclusions**:
  - "Excluded unfinished work still blocks" is the operator's *starting hypothesis*
    (decision-authority line 13). This ADR tests it (LC-13) and proposes it as a guard; it does
    not claim the operator has accepted the guard.
  - Stable edge-instance identity is a *preference* (line 15). This ADR does not decide edge
    identity (Issue 3.x).
  - A three-field lifecycle representation is **not approved** (line 15). This ADR proposes
    one added register, not a field triple, and argues it from evidence.
- Acceptance, rejection or revision requires a separate operator decision after the plan's
  independent review (Issues 5.1–5.2). A rejection must not be converted into acceptance.

## Revision after the independent review (Issue 5.1)

The independent review ([evidence/independent-review.md](https://github.com/dixson3/pim/blob/main/docs/plans/plan-006-james-dixson-f3ddb6/evidence/independent-review.md))
found that the model comparison depended on one AppSpec configuration (R5.1-C1, high). This
revision:

- **Scopes every model tally and "0 counterexample" claim** to the configuration that produced
  it. Unqualified tallies below are **i1g1** (issue v1 `default_excluded = {archived}`, guidance
  v1 `{retired}`). The sweep (evidence/lifecycle.md §11) adds issue v2 (`{archived, closed}`) and
  guidance v2 (`{retired, superseded}`).
- **Corrects two false statements.** "A2 and A3-static … differ on cost, not on any violated
  scenario" and OD-1 "Both 0 violations" hold for i1g1 and i1g2 only: under issue v2, A3 has
  expected counterexamples S-LC-039 (shared and local) and S-LC-032 (shared) — restore clears
  the override and the node reverts to derived-excluded. "No single hide state works" for A1
  holds for i1g1/i1g2 only: under issue v2 one `archived` state works for S-LC-005 and
  S-LC-010, at the price of Close ≡ default-hidden.
- **States that LC-13 under A2/A3 is definitional** (R5.1-C2) and **reframes A1's rejection**
  as a missing capability with an explicit operator decision point (R5.1-C3, OD-13).
- **The recommendation (A2) is retained**, and this is said plainly rather than protected: A2
  has 0 expected counterexamples in all four configurations, while A3's result depends on the
  bound spec. Two caveats limit what that shows: A2's invariance is **by construction** (the
  A2 model ignores `default_excluded`), and A3's new counterexamples rest on one reading of
  LC-17 that the operator may reject (OD-14). If the operator adopts the counterfactual reading
  of LC-17, A2 and A3-static are again separated by cost only, in every swept configuration.

## Context

### Problem (#7)

Issue #7 asks for memory that stays **followable and auditable** while optionally
**omitted from the normal/default/active flow**, without confusing that with an app's
open/closed workflow ([upstream-7.md](https://github.com/dixson3/pim/blob/main/docs/plans/plan-006-james-dixson-f3ddb6/references/upstream-7.md), "Purpose and operator
direction"). It names three concerns to separate: existence/deletion, default participation,
and domain state. It asks whether hiding affects readiness, whether visibility is shared or
personal, whether node and edge participation are independent, and how AppSpec versions,
cross-app queries and unbound namespaces interact (#7 "Open questions").

### Current behaviour (measured unless marked)

| # | Behaviour | Evidence |
| :-- | :-- | :-- |
| C1 | No participation primitive exists. `Op` has no exclude/restore/untombstone/edge-update variant; serde rejects `untombstone`, `restore`, `undelete`, `edge_update`, `exclude` | S-LC-041 (measured); A13 (source) |
| C2 | Two status sources with a precedence rule: core `closed` wins over `props.status`. A direct `Set status=closed` leaves core open (`--closed` = 0, `--status closed` = 1) and fires no Close event. After core Close, `Set status=open` leaves effective `closed` | S-LC-019, S-LC-020 (measured); A1 (source) |
| C3 | Deferred / in_progress / `blocked`-status blockers already block without being candidates | S-LC-001, S-LC-002 (measured) |
| C4 | **Tombstoning an unfinished blocker releases its dependents** (all readiness roles tested: dependency, children) | S-LC-003, S-LC-042 (measured); A9 |
| C5 | A missing / tenant-foreign target is unsatisfied | S-LC-004, S-LC-026 (measured) |
| C6 | Tombstoned nodes keep edges and are inspectable by full id only; prefixes ignore them | S-LC-011, S-LC-017 (measured) |
| C7 | `edge rm` removes the edge from both live indexes; only the journal keeps it; no historical-edge API | S-LC-013, S-LC-014 (measured); A22 |
| C8 | Guidance already approximates #7 with an **app view**: `recall` = `status = active`; generic `node list` shows superseded/retired | S-LC-012 (measured) |
| C9 | Accepted and retracted claims both satisfy readiness | S-LC-023 (measured); ADR 0012 `0012:234-241` |
| C10 | Mixed-app readiness uses the source namespace's spec: an issue task `blocks` an `accepted` claim stays blocked | S-LC-025 (measured) |
| C11 | Closed nodes still get blockers reported (closed-but-blocked) | S-LC-018 (measured) |
| C12 | The Node facade `query({status})` filters **core** status; shared `node list --status` filters **effective** status | S-LC-024 (measured) |
| C13 | Triggers fire only on local apply; sync + rebuild fire none | S-LC-029 (measured) |
| C14 | Replay is total: it materializes states local writes reject (Set on a tombstoned node; edge into a tombstoned target) | S-LC-044, S-EI-013 (measured) |
| C15 | Old readers refuse an unknown `Op` variant at replay/rebuild for the **whole store**, and silently drop unknown fields | S-CM-003, S-CM-005 (measured; compatibility-baseline §6–7) |

## Options compared

Six candidates ran on the **same 38 S-LC scenarios** (evidence/lifecycle.md §3–4). Placement:
*shared* journals the hide action; *local* keeps it in never-journaled agent config. **The
tallies in this table are for configuration i1g1 only**; the sweep table below gives every
configuration.

| Candidate | Definition (model) | S / V / N (of 38, i1g1) |
| :-- | :-- | :-- |
| A1-shared | App-only: hide = `SetStatus(hide_state)`; default view = status ∉ AppSpec `default_excluded` | 25 / **11** / 2 |
| A1-local | App-only, personal filter by *state* per namespace | 28 / **5** / 5 |
| A2-shared | Orthogonal LWW participation register on nodes and edges, journaled | 37 / 0 / 1 |
| A2-local | Same register as a personal per-id set | 34 / 0 / 4 |
| A3-shared | Participation derived from AppSpec status rule; explicit override register; **static** precedence override > derivation | 38 / 0 / 0 |
| A3-local | Same with personal overrides | 35 / 0 / 3 |
| A3lw-shared (Issue 2.2) | A3-shared with **temporal** precedence (later of override and derivation input wins) | 35 / **3** / 0 |
| A2-layered (Issue 2.2) | A2-shared plus a personal layer that can only narrow | 1 / 0 / 0 (dedicated case) |

N = not applicable with a recorded reason (local placements have no replicated events;
S-LC-038 has no override layer outside A3; A1 cannot represent raw namespaces).

**Spec-configuration sweep (model; evidence/lifecycle.md §11.3).** Expected counterexamples
(V) per configuration; i1g1 = the table above.

| Candidate | i1g1 | i2g1 (issue v2) | i1g2 (guidance v2) | i2g2 |
| :-- | :-: | :-: | :-: | :-: |
| A1-shared | 11 | 9 | 10 | 8 |
| A1-local | 5 | 4 | 5 | 4 |
| A2-shared / A2-local | 0 / 0 | 0 / 0 | 0 / 0 | 0 / 0 |
| A3-shared | 0 | **2** (S-LC-032, S-LC-039) | 0 | **2** |
| A3-local | 0 | **1** (S-LC-039) | 0 | **1** |
| A3lw-shared | 3 | 3 | 2 | 2 |

In the `g2` columns S-LC-036 is N for every candidate (configuration-inapplicable: no v1→v2
change left to test).

**What the LC-13 rows do and do not show (R5.1-C2).** The model's satisfaction function reads
participation only under the ORACLE-001 strawman policy. Under P-SAT, LC-13 for A2 and A3 is
therefore a **definitional consequence of P-SAT**, not evidence that either alternative is
better at it; any alternative whose hide does not write domain state passes by construction.
The discriminating evidence for LC-13 is the A1 rows (whose hide writes domain state),
`S-LC-005[A1d-shared]` and ORACLE-001 (A2 data under a participation-reading policy violates
LC-13). Production must earn the property separately (Implementation status, item 9).

### Falsifying evidence per alternative (model)

- **A1-shared — rejected as the participation mechanism, because A1 cannot provide per-node
  reversible exclusion independent of domain state** (R5.1-C3). Whether that capability is
  required at all is operator decision **OD-13**; the counterexamples below are the cost of
  *emulating* it with a hide state. 11 expected counterexamples under i1g1, 8–10 in the other
  configurations (evidence/lifecycle.md §5 traces 1–10, §11):
  - *No single hide state works — under i1g1 and i1g2.* If `archived` is not done, hiding a done
    blocker un-satisfies it (S-LC-010). If `archived` is done (variant A1d), hiding *unfinished*
    work releases dependents (S-LC-005[A1d-shared]). Avoiding both needs one hide state per
    domain state, i.e. an orthogonal dimension encoded in the vocabulary. **Under issue v2 the
    claim is false:** `closed` is itself default-excluded, so hiding a closed node is a no-op
    and one non-done `archived` state satisfies both S-LC-005 and S-LC-010 (likewise S-LC-019;
    and S-LC-013 under guidance v2). The actual reason against A1 in those rows is the
    **trade-off, not a counterexample**: Close ≡ default-hidden, so the default view can never
    show a closed node, a closed node cannot be hidden or shown independently of its domain
    state, and "un-hiding" it requires a domain Reopen. That is in tension with LC-16 (close is
    never equated with archive/hide) and is exactly the missing capability of OD-13.
  - *Hide overwrites domain state:* retirement/supersession/acceptance lost (S-LC-012, S-LC-013,
    S-LC-019, S-LC-023); mixed-app satisfaction regresses (S-LC-025).
  - *Hide is a workflow transition:* fires `status:*`, `close`/`reopen` triggers (S-LC-029).
  - *Lossy restore* (`in_progress` → `open`) and concurrent hide vs Close loses one of them
    (S-LC-031, S-LC-033).
  - *Hidden work is frozen* by the hide state's transition guard (S-LC-039).
  - *Edges cannot be hidden*; the only approximation, `EdgeRemove`, releases waiters (S-LC-015).
  - *Raw/unbound namespaces* have no vocabulary to hide with (S-LC-028 N).
  - These remaining counterexamples (012, 015, 023, 025, 029, 031, 033, 039 in i2g2) are all
    caused by the **per-node hide action** writing domain state.
- **A1-views-only — named option, not rejected by the model (R5.1-C3).** A1 *without* any
  generic per-node hide action: #7 is answered only by declarative domain views over domain
  state (`default_excluded`, `recall`-style app verbs). The hide-action counterexamples above
  would become N (capability absent), not V; this was **inferred** from the traces, not run as
  a separate candidate. Its evidence is the A1 columns under issue v2 (evidence/lifecycle.md
  §11.3): with `closed` view-excluded, LC-13 and S-LC-010/019 hold, and the cost is that
  default visibility is a pure function of domain state (LC-16 tension; no per-node
  exclusion, no edge exclusion, S-LC-015). It is the right choice **if** OD-13 is answered
  "domain views suffice".
- **A1-local — rejected as the participation mechanism.** 5 counterexamples under i1g1 (4 under
  issue v2, where S-LC-033 passes because a concurrent Close lands the node in a view-excluded
  state anyway): a state-granular filter collaterally hides unrelated nodes (S-LC-012,
  S-LC-016, 2 collateral nodes in S-LC-005), does not follow a node across state changes
  (S-LC-033 under i1g1/i1g2, S-LC-039), and cannot hide edges (S-LC-015). **Kept:** A1's *app views over domain state* (e.g. guidance `recall`) remain
  legitimate app verbs; they are domain queries, not participation (C8).
- **A3lw-shared (temporal precedence) — rejected.** 3 counterexamples under i1g1, 2–3 in the
  other configurations; S-LC-039 fails in every configuration (evidence/lifecycle.md §10.1,
  §11.3): any workflow move re-includes a hidden node (S-LC-039); a concurrent Close that wins
  the replica tiebreak re-includes it (S-LC-033); a later AppSpec rebind drops explicit hides
  and pins (S-LC-036).
- **A2 and A3-static — no counterexample in either placement under i1g1 and i1g2** (the
  configurations in which no state reached by ordinary work is derived-excluded). Under those
  configurations they differ on cost only (evidence/lifecycle.md §6.2). **Under issue v2 (i2g1,
  i2g2) A3-static has expected counterexamples** and A2 has none (evidence/lifecycle.md §11.4):
  - **S-LC-039[A3-shared], [A3-local]:** hide(A in_progress) → Close (permitted on a hidden
    node) → restore = clear override → A reverts to *derived* participation, and `closed` is
    derived-excluded: `participates=false status=closed`. The declared LC-17 check expects
    restore to re-include.
  - **S-LC-032[A3-shared]:** the same mechanism in the 720-ordering case. All orderings
    converge (LC-18 proper holds) on `false|closed`; the check fails on the same restore
    expectation.
  - **Does LC-17 apply to A3's clear-override semantics?** Two readings, not settled by the
    model (decision **OD-14**). *Counterfactual:* restore yields what the node would show had it
    never been hidden; a never-hidden closed node is also excluded under issue v2, so A3
    satisfies. *Re-include* (what the model checks, and A2's semantics): restore returns the node
    to the default view; A3 fails, and its only re-including verb (`pin` = include-override)
    is sticky against every later derivation and spec change (S-LC-036, S-LC-038). This ADR
    **records it as an A3 counterexample under the declared check** and states the reading as
    the operator's choice.

  Comparison (rows marked † are configuration-dependent):

  | Aspect | A2 | A3-static |
  | :-- | :-- | :-- |
  | AppSpec version change | No participation change (S-LC-036: 0 nodes) | Retroactive for non-overridden nodes (S-LC-036: 1 node); overrides sticky |
  | Legacy retired/superseded/retracted nodes | Stay in default lists unless explicit exclusion iotas are **appended**, or the app keeps its domain view (`recall`) | Excluded by derivation with no new iotas, *depending on the bound spec version* |
  | New journal ops | 2 (node, edge) | 2 (node, edge) |
  | AppSpec change | None | A derivation table; `AppSpec` is `deny_unknown_fields` (`crates/pim-core/src/appspec.rs:344-345`), so old readers would reject it (**inferred, unprobed**) |
  | Edges / raw ns | Supported | Supported (derivation trivially Included) |
  | † Restore after a workflow move into a derived-excluded state (issue v2) | Re-included (S-LC-039 S in every configuration) | Reverts to derived-excluded (S-LC-039, S-LC-032 V under i2g1/i2g2); re-including needs a sticky `pin` (OD-14) |
  | † Model results across the four swept configurations | 0 V in all (by construction: A2 ignores the spec's view rule) | 0 V under i1g1/i1g2; 2 (shared) / 1 (local) V under issue v2 |
  | Reasoning about "why is X hidden?" | One register | Register + bound spec version + status |

- **Placement.** Shared alone cannot express a personal view; local alone is not auditable or
  shared (S-LC-037, S-LC-040). The **layered** A2 (shared register + narrowing personal layer)
  satisfies LC-13, LC-14, LC-19, LC-22, LC-23 and LC-35 in the Issue 2.2 case
  `S-LC-037[A2-layered]` (evidence/lifecycle.md §10.2).

### Why A2 over A3-static (recommendation rationale; A3-static stays an operator option)

0. **Configuration robustness (added after Issue 5.1; model).** A2 has 0 expected
   counterexamples in every swept configuration. A3-static's result depends on the bound spec:
   as soon as a workflow state reached by ordinary work is derived-excluded (issue v2 hides
   `closed`, the natural A3 deployment for #7), "hide → close → restore" no longer re-includes
   (S-LC-039, S-LC-032). This strengthens the recommendation only under the re-include reading
   of LC-17 (OD-14), and A2's robustness is by construction, not an independent stress result.
1. **Decoupling.** A2's participation is independent of AppSpec versions (S-LC-036), so a spec
   rebind can never silently change what is hidden. A3 couples three inputs.
2. **Domain views already exist.** The legacy "retired/superseded should be out of the way"
   need is met today by app verbs over domain state (`recall`, C8). A2 does not need to absorb
   it.
3. **Smaller compatibility surface.** A2 adds ops only; A3 adds ops *and* an AppSpec schema
   change whose old-reader behaviour is unprobed.
4. **Cost of A2.** Legacy domain-retired material is not auto-excluded from generic lists. This
   is a real trade-off; it is operator decision **OD-1**.

## Decision (proposed)

Adopt an **orthogonal, reversible participation register** on nodes and edges (alternative
A2), replicated as shared journaled state, with an **optional agent-local personal layer that
can only narrow** the default view. Participation is a *view policy*: readiness candidacy may
use it; dependency satisfaction, explicit inspection, historical traversal and audit never do.

### D1. States and transition guards

| Dimension | Values | Transitions (local write) | Guard | Merge |
| :-- | :-- | :-- | :-- | :-- |
| Existence | live → tombstoned | Tombstone only; **no untombstone** | node live | monotone (unchanged, A12) |
| Node participation (new) | Included (default) ⇄ Excluded | `exclude(node)`, `restore(node)` at any domain state | node exists and is live (tombstoned → `conflict`, S-LC-039, S-LC-041) | LWW by `(lamport, replica)` stamp (S-LC-031, S-LC-032) |
| Edge participation (new) | Included (default) ⇄ Excluded | `exclude(edge)`, `restore(edge)` | edge exists; its `from` node live. Interaction with edge presence/replacement deferred to Issue 3.x (OD-11) | LWW |
| Personal layer (new, optional) | per-agent set of excluded node/edge ids | add/remove locally | none journaled | not replicated |
| Domain state | per AppSpec (unchanged) | per AppSpec transitions; **permitted on excluded nodes** (S-LC-039) | unchanged | unchanged |

Rules:

- **G-P1 (independence).** No participation transition changes domain state, and no domain
  transition changes participation (S-LC-033: concurrent exclude and Close both survive;
  S-LC-039: workflow moves keep the node excluded; S-LC-031: restore is lossless).
- **G-P2 (restore ≠ undelete ≠ Reopen).** `restore` only re-includes. It never undeletes a
  tombstone (S-LC-034, S-LC-041) and never reopens workflow.
- **G-P3 (no workflow events).** Participation transitions fire no `on_close`, `GateResolved`
  or `status:*` trigger (S-LC-029). Whether they emit a *new* event kind is **OD-7**.
- **G-P4 (replay is total).** As today (ADR 0003 `0003:46-49`), replay folds participation
  events even onto tombstoned targets (S-LC-044); local validation rejects them.
- **G-P5 (personal layer narrows only).** Default participation =
  shared Included ∧ ¬personally excluded. A personal entry cannot re-include a shared
  exclusion; a shared restore does not clear a personal exclusion (`S-LC-037[A2-layered]`).
  The personal layer is never journaled, never synced, never in audit (LC-22).

### D2. Query, inference and readiness policies

| Policy | Rule (proposed) | Evidence |
| :-- | :-- | :-- |
| **P-SAT (guard)** | **Dependency satisfaction never reads node or edge participation**, in either layer, for every role (dependency, blocker, parent, children) and gate. Hidden unfinished blockers keep blocking; hidden done blockers stay satisfied. Edge *presence* (`EdgeRemove`) is consulted; edge *participation* is not | S-LC-005…010, S-LC-015, S-LC-016, S-LC-025, S-LC-028, S-LC-042, S-LC-045 (model). **These A2/A3 rows are a definitional consequence of P-SAT** (the model's `sat()` takes no participation input), so they show the policy is consistent, not that it is earned (R5.1-C2). The discriminating evidence is the A1 rows, `S-LC-005[A1d-shared]` and ORACLE-001 (a policy that reads participation **breaks LC-13**). Production obligation: Implementation status item 9 |
| P-CAND | Readiness **candidacy** default = `ready_all` ∩ participating (`ready_default`); an explicit `--all`-style request returns `ready_all`. Blockers and `blocked` are computed identically either way | S-LC-005 (`ready_all=true, ready_default=false`), `S-LC-037[A2-layered]`; LC-23 is **OD-2** |
| P-EXPLAIN | Explanations list hidden blockers, flagged excluded; closed-but-blocked stays reported (not a candidate) | S-LC-016, S-LC-018; format **OD-6** |
| P-LIST | Default list/search: live ∧ participating. Domain filters (`--status`, app views such as `recall`) are separate and apply on top; an explicit status query ignores participation | S-LC-012, S-LC-019 |
| P-INSPECT | Full-id inspection returns any born node (tombstoned or excluded) and reports participation; prefix resolution never matches tombstoned nodes and does match excluded ones | S-LC-011 |
| P-NORMAL | Normal traversal follows an edge iff present ∧ edge participates ∧ target live ∧ target participates | S-LC-013, S-LC-015, S-LC-016 |
| P-HIST | Historical traversal follows every edge ever added (removed or excluded), to any born node, inside the caller's tenant handle; it never dereferences an `ExternalRef` | S-LC-013, S-LC-014, S-LC-027, S-LC-030 |
| P-AUDIT | Audit = every journaled event for an id, including participation events; no ref dereference; personal-layer actions are not journal events | S-LC-040, `S-LC-037[A2-layered]` |
| P-MUT | Excluded nodes accept every op a non-excluded node accepts. Tombstoned nodes reject all local ops including participation ops | S-LC-039 (model), S-LC-039 (measured: 12 ops + incoming edge rejected) |
| P-TENANT | Tenant handles: foreign targets are missing → unsatisfied, never satisfied; no inspection, traversal or history crosses tenants | S-LC-026, S-LC-027 |

### D3. Field placement and replication

- **Node:** one LWW participation register, default Included (absent ⇒ Included, so legacy
  nodes need no rewrite).
- **Edge:** one LWW participation register, keyed by the existing `EdgeId`. Justified because
  #7 asks for followable-but-excluded *relationships*, and A1 showed the only alternative
  (`EdgeRemove`) releases waiters (S-LC-015). Whether an edge's participation survives
  same-ID replacement or a future identity-preserving update is an **edge-identity question**
  (Issue 3.x; OD-11).
- **Replication:** shared registers are journaled ops and replicate like every iota; the
  personal layer is agent-local configuration outside the journal and outside `_config`
  (`_config` is journaled; ADR 0012 `0012:61-64`) — exact storage location is **OD-9**.
- **Not proposed:** a three-field lifecycle triple, a renamed status enum, participation as an
  additive field on existing ops (old readers drop unknown fields silently and re-hash
  differently: F7), or deriving participation from core `closed`.

### D4. AppSpec versions, overrides and unbound namespaces

- **Version change / rebinding:** no effect on participation (S-LC-036, A2: 0 nodes changed).
  App domain views (`recall`, `pending`) follow their spec as today.
- **Override clearing:** not applicable under A2 (there is no derivation to fall back to);
  `restore` sets Included. If the operator chooses A3 instead (OD-1), only **static**
  precedence is admissible (override > derivation > Included; clearing reverts to derived;
  S-LC-038), because temporal precedence has 3 counterexamples under i1g1 (§10.1; 2–3 in the
  other configurations, §11.3). Under A3, "clearing reverts to derived" also means that a node
  hidden, then moved into a derived-excluded state, stays excluded after restore (S-LC-039,
  S-LC-032 under issue v2; OD-14).
- **Unbound / raw namespaces:** participation is available and defaults to Included; generic
  lists honour it; there is still no `ready` verb (S-LC-028; ADR 0012 `0012:79-81`).

### D5. Deletion, erasure, retention, restoration and app deprecation are distinct

| Concept | Meaning under this proposal | Equals issue completion? |
| :-- | :-- | :-- |
| **Exclusion** (participation) | Reversible view policy; node/edge remains live, inspectable, followable, auditable | **No.** P-SAT: never satisfies |
| **Deletion** (tombstone) | Irreversible existence change (unchanged). Node kept in projection and journal. *Whether a tombstoned unfinished blocker still satisfies dependents is OD-3* (current: it does, C4) | Currently treated as satisfied (LC-25); proposed: operator decision |
| **Physical erasure** | Removing bytes from the journal. **No mechanism exists**; the journal is append-only and content-hashed (ADR 0001/0002). Out of scope (U6); needs its own ADR | No |
| **Retention** | Policy on how long journal/projection data is kept. Not defined by this ADR; tombstone and exclusion both retain everything | No |
| **Restoration** | `restore` = re-include (participation only). Not undelete (S-LC-041), not Reopen | No |
| **Reopen** | Domain workflow transition (unchanged; C2) | No (it un-completes) |
| **Guidance retire / supersede** | Domain state of a rule (`apps/guidance.toml`), plus a `supersedes` lineage edge. Not participation, not deletion | No (guidance has no readiness) |
| **Claim retract** | Domain assessment; provenance spec declares it `done` for readiness (C9) | Only by the app's declared `done_statuses`, never by core |

### D6. Closed-but-blocked explanation

Keep current semantics (S-LC-018, measured and model): a done node with unsatisfied blockers is
reported `blocked=true`, is never a candidate, and its blockers are listed (hidden ones
flagged). The proposal adds no state; the presentation label is OD-6.

## Implementation status

**Not implemented.** No production code, AppSpec, schema or journal changes were made
(`git diff --stat e0d3abc -- crates apps Cargo.toml Cargo.lock rust-toolchain.toml scripts examples skills`
is empty). Everything under "Decision" is a proposed future contract. Required future work, for
a separate implementation plan:

1. **Two new journal ops** (names provisional, e.g. `NodeParticipation`, `EdgeParticipation`).
   `Op` is a closed, internally tagged enum (`crates/pim-core/src/model.rs:100-102`), so an old
   reader **fails replay for the whole store** on the first new op (C15; S-CM-003, S-CM-005).
   A version-gating / refusal policy is required first — Issue 4.2 (`design/compatibility.md`,
   CM-10).
2. **Fail-closed and partial-write follow-ups** that a new op would exercise:
   F4 (SQLite open writes before refusing), F5 (unversioned DB adopted), F6 (no fail-closed
   after replay failure; Git sync imports undecodable chunks), F8 (snapshot fallback
   inconsistency), F9 (sync asymmetry on WAL meta) — compatibility-baseline §10.
3. **No additive fields on existing ops** for participation: unknown fields are silently dropped
   and decoded creates may not re-hash to their id (F7).
4. **Readiness changes:** only P-CAND (filter candidates) and P-EXPLAIN flags. P-SAT means the
   satisfaction function is unchanged. Merged-cycle reporting defects F2/F3 (baseline §8) are
   independent and remain follow-ups; S-LC-045 shows exclusion does not alter cycle blocking in
   the model.
5. **Edge participation** depends on edge identity: F1 (stale incoming index after same-ID
   endpoint replacement) must be resolved or ruled unreachable by Issue 3.x before an edge
   register keyed by `EdgeId` ships.
6. **Tombstone satisfaction (LC-25)** stays as is unless the operator decides OD-3; ADR 0009 D7
   pour-key reconcile tombstones duplicate roots (`0009:77-83`), so changing LC-25 needs a D7
   consequence analysis (U5).
7. **Surfaces:** CLI (`node list`, `ready`, `edge list`, `show`), node facade (`query` filters
   core status today, C12), Python models (generated schema) — CM-13, Issue 4.2 / 5.2.
8. **Legacy mapping:** default Included for all legacy nodes/edges; legacy Close is **never**
   mapped to Excluded (LC-16, CM-11; `_config` bindings use Close as "inactive", S-CM-014).
9. **Production-level P-SAT probe (added after Issue 5.1 review R5.1-C2).** The model's LC-13
   result for A2/A3 is definitional, so the implementation plan must carry a probe against the
   real readiness code asserting that **satisfaction ignores participation for every readiness
   role (dependency, blocker, parent, children) and every gate kind**, in both the shared
   register and the personal layer, for node and edge participation — each exercised by
   excluding an unfinished target (must still block) and a done target (must stay satisfied),
   plus a mutation control that wires participation into satisfaction and must fail.

## Consequences

- **Easier:** hiding no longer risks completing work (P-SAT); retirement, retraction and
  completion stay domain facts; edges become hideable without being removed; raw namespaces
  get the same participation as bound ones; spec upgrades never move hidden material.
- **Harder:** two new ops and a versioning story before any writer emits them; every query
  surface must pick default vs explicit semantics; legacy retired/superseded material stays in
  generic lists unless the operator chooses A3 (OD-1) or appends exclusions.
- **Owed:** OD-1…OD-14 below; Issue 3.x edge-identity interaction; Issue 4.2 compatibility.

### Proposed partial supersession of accepted ADR provisions (proposed only)

None of these is applied; `docs/adr/` is unchanged. Anchors from [grounding.md](grounding.md) §2.

| Accepted provision | Proposed change | Kind |
| :-- | :-- | :-- |
| ADR 0003 audit clarification: core status and `props.status` "are not yet independent persistence and workflow dimensions"; "does not approve new lifecycle primitives" (`docs/adr/0003-open-kind-and-appspec.md:71-76`) | Add **participation** as an independent dimension. Core open/closed precedence itself is **not** superseded here (OD-5) | partial supersession |
| ADR 0004 removal = tombstone of presence, `(stamp, present)` LWW (`docs/adr/0004-first-class-edges.md:36-40`) | Distinguish edge **participation** from **presence**; presence semantics unchanged | partial supersession (additive) |
| ADR 0002 "Live means not tombstoned, including closed and app-inactive nodes" (`docs/adr/0002-content-hash-ids-and-namespaces.md:67-75`) | Live also includes Excluded nodes; full-id resolution unchanged | reuse / clarification |
| ADR 0009 Close / GateResolved event definitions (`docs/adr/0009-gates-and-loops.md:29-31`); local-only triggers (`0009:53-55`) | Participation changes are not Close/GateResolved; triggers stay local-only | reuse |
| ADR 0012 provenance `[readiness]` (`docs/adr/0012-cli-surface-and-journal-bindings.md:234-241`) | Unchanged: done semantics stay app-declared (LC-15) | reuse |
| ADR 0012 cross-namespace edges, source-spec validation (`0012:104-110`), one spec per store (`0012:161`) | Unchanged; destination-spec readiness is OD-4 | reuse |
| ADR 0013 inert pointers (`docs/adr/0013-external-references-and-resolution-boundary.md:29-37`) | Historical traversal and audit never dereference | reuse |
| `docs/architecture.md:51-60` op list | Would gain two ops (after acceptance and implementation only) | consequential edit |
| ADR 0004 "Readiness now reports merged blocking cycles" (`0004:66-68`) | **Not** superseded by this ADR; baseline F3 shows it is contradicted by current code — a separate decision | none (recorded) |

## Unresolved choices / operator decision points

| ID | Question | Evidence available | Proposed default |
| :-- | :-- | :-- | :-- |
| OD-1 | A2 (recommended) or A3-static? (LC-24) | **Configuration-scoped** (evidence/lifecycle.md §11): both 0 violations under i1g1/i1g2; under issue v2 A3 has 2 (shared) / 1 (local) counterexamples (S-LC-039, S-LC-032: restore reverts to derived-excluded; OD-14), A2 none (by construction). Cost table above; A3 deny_unknown_fields impact **unprobed** | A2 |
| OD-2 | Is an excluded actionable node a default `ready` candidate? (LC-23) | Model reports both `ready_all` and `ready_default` | No (ready_default), with explicit `--all` |
| OD-3 | Should a tombstoned **unfinished** blocker keep satisfying dependents? (LC-25; D7 consequence) | Both settings modelled (S-LC-003, S-LC-009); current measured | Undecided; orthogonal to OD-1 |
| OD-4 | Mixed-app satisfaction: source spec (current) or destination spec? (LC-28) | S-LC-025 both interpretations; A2/A3 neutral | Undecided |
| OD-5 | Keep, change or decouple core-closed precedence over `props.status`? (LC-27) | S-LC-019, S-LC-020 (measured); not modelled | Out of this ADR; separate decision |
| OD-6 | Presentation of closed-but-blocked and hidden blockers (LC-26) | S-LC-016, S-LC-018 | Keep reporting; add flags |
| OD-7 | Op names; whether participation changes emit a (new) event; gate interface for #8 (LC-12, LC-34) | S-LC-029, S-LC-009 | No workflow events; #8 decides gates |
| OD-8 | Legacy mapping and old-reader policy (CM-10, CM-11) | compatibility-baseline §6–7 | Default Included; Close never mapped; Issue 4.2 |
| OD-9 | Offer the personal layer, and where it is stored | `S-LC-037[A2-layered]` | Offer; agent-local, outside the journal and `_config` |
| OD-10 | Physical erasure / retention policy (LC-33) | none (no mechanism; U6) | Separate ADR |
| OD-11 | Edge participation under same-ID replacement / identity-preserving update; F1 | Issue 3.x | Deferred to edge-identity ADR |
| OD-12 | Naming: Included/Excluded vs active/inactive (collides with guidance `active`) | #7 text | Included/Excluded |
| OD-13 | (R5.1-C3) Is **per-node reversible exclusion independent of domain state** a required capability, or do domain views suffice? Ties to LC-23 (does exclusion affect candidacy) and LC-24 (which alternative). "Domain views suffice" selects **A1-views-only**; "required" rules out every A1 form | A1 columns in all four configurations (evidence/lifecycle.md §11.3); C8 (`recall`) shows domain views already work today | Required (assistant recommendation, not a decision) |
| OD-14 | (R5.1-C1) Does LC-17 ("exclude→restore is lossless") mean *restore re-includes* or *restore yields the never-hidden counterfactual*? Decides whether S-LC-039/S-LC-032 under issue v2 count against A3 | S-LC-039, S-LC-032 `[A3-*@i2g1]`, `[A3-*@i2g2]` traces (evidence/lifecycle.md §11.4) | Re-includes (the model's reading; A2's semantics) |

## Scenario dispositions (all S-LC IDs)

Dispositions: **covered** = evidence exists and the proposed contract states the outcome;
**unresolved-decision** = evidence exists but the outcome is left to an operator decision point;
**out-of-scope** = deliberately not decided here, with reason. Layer: `real` (baseline /
compatibility, measured), `model` (lifecycle_models).

| Scenario | Disposition | Layer | Proposed outcome / reason |
| :-- | :-- | :-- | :-- |
| S-LC-001 | covered | real + model | Unchanged: deferred blocker blocks; Close releases |
| S-LC-002 | covered | real + model | Unchanged |
| S-LC-003 | unresolved-decision (OD-3) | real + model | Hide never releases (P-SAT); tombstone release is OD-3 |
| S-LC-004 | covered | real + model | Missing target unsatisfied, with hidden targets too |
| S-LC-005 | covered (candidacy default OD-2) | model | Hidden unfinished dependency blocks; excluded from default candidates |
| S-LC-006 | covered | model | Hidden child blocks (children role) |
| S-LC-007 | covered | real (X0) + model | Hidden blocked parent propagates |
| S-LC-008 | covered | real (X0/X2) + model | Hidden evidence keeps claim pending; `cites` inert |
| S-LC-009 | covered (gate predicates beyond default: out of scope, #8/U3) | model | Exclusion is not a gate predicate |
| S-LC-010 | covered | real + model | Hidden done blocker stays satisfied. (A1-shared satisfies only under issue v2, where Close ≡ default-hidden) |
| S-LC-011 | covered | real + model | P-INSPECT |
| S-LC-012 | covered | real + model | P-LIST; `recall` stays a domain view |
| S-LC-013 | covered | real + model | P-HIST follows lineage across exclusion and removal |
| S-LC-014 | covered | real + model | Removal unchanged; history follows removed edges |
| S-LC-015 | covered | model | Excluded blocking edge still blocks; leaves normal traversal |
| S-LC-016 | covered | model | P-NORMAL; explain flags hidden blockers |
| S-LC-017 | covered | real | Tombstoned node keeps edges (unchanged) |
| S-LC-018 | covered (format OD-6) | real + model | D6 |
| S-LC-019 | unresolved-decision (OD-5) | real + model | Participation independent of status (model S); core/props precedence is OD-5 |
| S-LC-020 | unresolved-decision (OD-5) | real | Precedence rule unchanged pending OD-5 |
| S-LC-021 | covered | real | `status_ops` / reopen unchanged |
| S-LC-022 | covered | real | Bound kinds keep rejecting generic close; raw unchanged; participation available on raw |
| S-LC-023 | covered | real + model | Accepted/retracted stay app-declared done; hiding changes nothing |
| S-LC-024 | out-of-scope (CM-13 binding/API migration surface; Issue 4.2 / 5.2) | real | Facade core-status filter recorded as a migration surface |
| S-LC-025 | unresolved-decision (OD-4) | real + model | Participation neutral under both interpretations |
| S-LC-026 | covered | real + model | P-TENANT |
| S-LC-027 | covered | real (R1) + model (R5/R6) | P-TENANT, P-HIST, P-AUDIT |
| S-LC-028 | covered | real + model | D4 unbound/raw |
| S-LC-029 | covered (new event kind OD-7) | real + model | G-P3 |
| S-LC-030 | covered | real + model | Rebuild = live; refs inert; personal layer untouched |
| S-LC-031 | covered | model | LWW, lossless restore |
| S-LC-032 | covered | model | 720 orderings converge (every configuration). Under issue v2, A3 converges on `false\|closed` (restore reverts to derived-excluded; OD-14) — an A3-only expected counterexample, not an A2 one |
| S-LC-033 | covered | model | G-P1 |
| S-LC-034 | covered | model | Tombstone monotone; restore ≠ undelete |
| S-LC-035 | covered | real | Close/Reopen LWW unchanged |
| S-LC-036 | covered | model + real (S-CM-013 replay) | D4: version change does not move participation; A3lw rejected. Configuration-inapplicable (N) when guidance v2 is bound at boot; the reverse rebind v2→v1 is not modelled (scenario-matrix U10) |
| S-LC-037 | covered | model | Shared + narrowing personal layer (G-P5) |
| S-LC-038 | covered (applies to OD-1 alternative A3 only) | model | Static precedence admissible; temporal rejected |
| S-LC-039 | covered | real (X2) + model | P-MUT. A2 satisfies in all four configurations; A3 fails the restore-after-close check under issue v2 (OD-14) |
| S-LC-040 | covered | real + model | P-AUDIT |
| S-LC-041 | covered (erasure: OD-10) | real + model | No untombstone; restore ≠ undelete |
| S-LC-042 | unresolved-decision (OD-3) | real + model | Hidden child blocks (covered); tombstoned child satisfaction is OD-3 |
| S-LC-043 | covered | real | Gate semantics unchanged (#8 out of scope) |
| S-LC-044 | covered | real + model | G-P4 |
| S-LC-045 | covered (production cycle-report defects F2/F3 are separate follow-ups) | real + model | Excluded cycle member still blocks and is reported (model) |

**Count (verified by script, see below):** 45 of 45 S-LC IDs in scenario-matrix.md are
dispositioned: 39 covered, 5 unresolved-decision, 1 out-of-scope, 0 missing. Script output
(measured, 2026-10-25): `45 Counter({'covered': 39, 'unresolved-decision': 5, 'out-of-scope': 1})`.

```sh
# from the plan bundle
python3 - <<'EOF'
import re
m=set(re.findall(r'S-LC-\d{3}', open('design/scenario-matrix.md').read()))
rows=re.findall(r'^\| (S-LC-\d{3}) \| (covered|unresolved-decision|out-of-scope)', open('design/lifecycle-adr.md').read(), re.M)
ids=[r[0] for r in rows]
assert len(ids)==len(set(ids)) and set(ids)==m, (m-set(ids), set(ids)-m)
from collections import Counter; print(len(m), Counter(r[1] for r in rows))
EOF
```

**Lifecycle investigation: complete** in the plan's sense — every S-LC scenario has an
explicit disposition above. "Complete" does not mean decided: OD-1…OD-14 remain operator
decisions, and this ADR remains `proposed`.

## Evidence

| Claim | Source | Quote / result |
| :-- | :-- | :-- |
| A1-shared fails 11, A2/A3 fail 0 — **configuration i1g1 only** | [evidence/lifecycle.md](https://github.com/dixson3/pim/blob/main/docs/plans/plan-006-james-dixson-f3ddb6/evidence/lifecycle.md) §4 "Tallies (measured, configuration i1g1)" | "A1-shared \| 25 \| 11 \| 2"; "A2-shared \| 37 \| 0 \| 1"; "A3-shared \| 38 \| 0 \| 0" (model) |
| Under issue v2 A3 has counterexamples; A2 has none in any configuration | evidence/lifecycle.md §11.3–11.4 | `TALLY A3-shared@i2g1 satisfies=36 expected-violation=2`; `S-LC-039[A3-shared@i2g1] … LC-17 VIOLATED: restore after close: participates=false status=Some("closed")`; `TALLY A2-shared@i2g2 satisfies=36 expected-violation=0` (model) |
| One hide state cannot work — **i1g1/i1g2 only** | evidence/lifecycle.md §5 trace 2 | "Under configuration i1g1 (and i1g2), with one hide state, A1 violates either S-LC-010 (hide state not done) or S-LC-005/LC-13 (hide state done)." (model) |
| P-SAT is what makes A2/A3 pass (definitional) | evidence/lifecycle.md §6.1 | "compliance comes from policy **P-SAT** … LC-13 under A2 and A3 is a **definitional consequence of P-SAT**" (model) |
| A2 is spec-version independent; A3 is not | evidence/lifecycle.md §6.2, §11.5 | "No effect (0 nodes)" vs "Retroactive for non-overridden nodes (1 node)"; "A3's verdict depends on the bound spec" (model) |
| Temporal A3 precedence fails | evidence/lifecycle.md §10.1, §11.3 | "`TALLY A3lw-shared satisfies=35 expected-violation=3`" (model) |
| Layered placement is sound | evidence/lifecycle.md §10.2 | `S-LC-037[A2-layered]` satisfies LC-13/14/19/22/23/35 (model) |
| Tombstone releases unfinished blockers today | [evidence/baseline.md](https://github.com/dixson3/pim/blob/main/docs/plans/plan-006-james-dixson-f3ddb6/evidence/baseline.md) line 135 | "Tombstoning an **unfinished** blocker (open or deferred) satisfies it: dependents ready." (measured) |
| Old readers refuse unknown ops store-wide | [evidence/compatibility-baseline.md](https://github.com/dixson3/pim/blob/main/docs/plans/plan-006-james-dixson-f3ddb6/evidence/compatibility-baseline.md) line 193 | "An old reader **refuses** an unknown op variant … the refusal covers the whole store." (measured) |
| AppSpec rejects unknown fields | `crates/pim-core/src/appspec.rs:344-345` | `#[serde(deny_unknown_fields)] pub struct AppSpec` (source; old-reader effect **inferred**) |
| Op is closed and tagged | `crates/pim-core/src/model.rs:100-102` | `#[serde(tag = "op", rename_all = "snake_case")] pub enum Op` (source) |
