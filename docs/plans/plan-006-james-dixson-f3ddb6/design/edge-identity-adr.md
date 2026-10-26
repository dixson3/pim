---
type: Design
okf_spec: OKF-PLAN
description: PROPOSED edge-identity ADR - an edge is an assertion instance with a stable birth-hash id (I2), immutable endpoints/type as a proposal, per-top-level-key payload registers, presence/restore and A2 participation keyed by EdgeId, F1 index repair as a precondition; I1/I3/I2-mutable kept as alternatives; every EI requirement traced; operator decisions ED-1..ED-13.
---
# Proposed ADR: an edge is an assertion instance with a stable birth identity

**Status:** proposed (NOT accepted; see "Approval provenance")
**Date:** 2026-10-25
**Plan:** plan-006-james-dixson-f3ddb6 (Issue 3.2; discharges SC1 and SC4 in part)
**Upstream:** dixson3/pim#7 (partial; stays open)
**Depends on:** [lifecycle-adr.md](lifecycle-adr.md) (proposed, not accepted)

Labels follow the plan's evidence discipline: **measured** (a probe on real pim, or the output of
a command run for this ADR), **model** (an isolated reference model; never production proof),
**source** (`path:line` at `e0d3abc`), **inferred**, **decision question**. Requirement IDs
(`EI-`, `LC-`, `CM-`) and anchors `A1…A29` are in [grounding.md](grounding.md); scenario IDs
are in [scenario-matrix.md](scenario-matrix.md); lifecycle policies (P-SAT, P-NORMAL, PG-n,
G-Pn) and decision points (OD-n) are in [lifecycle-adr.md](lifecycle-adr.md) and
[policy-matrix.md](policy-matrix.md).

Evidence:

- Model: [evidence/edge-identity.md](https://github.com/dixson3/pim/blob/main/docs/plans/plan-006-james-dixson-f3ddb6/evidence/edge-identity.md), produced by
  [probes/tests/edge_models.rs](https://github.com/dixson3/pim/blob/main/docs/plans/plan-006-james-dixson-f3ddb6/probes/tests/edge_models.rs) (`edge_models`: 88 cases,
  31503 permutations).
- Real: [evidence/baseline.md](https://github.com/dixson3/pim/blob/main/docs/plans/plan-006-james-dixson-f3ddb6/evidence/baseline.md) (`baseline`, 50 cases) and
  [evidence/compatibility-baseline.md](https://github.com/dixson3/pim/blob/main/docs/plans/plan-006-james-dixson-f3ddb6/evidence/compatibility-baseline.md)
  (`compatibility`, 20 cases).

**Model re-verified for this ADR (measured, 2026-10-25).** The command was
`PIM_PROBES_TARGET_DIR=/tmp/p6-probes-target bash docs/plans/plan-006-james-dixson-f3ddb6/probes/run.sh edge_models`.
It exited 0 and printed `CASES edge_models=88`, `CASES-SUMMARY target=edge_models run=88 passed=88 failed=0`,
`PERMUTATIONS folded=31503`, `DEREFS total=0` and `probe-exit: 0`. Every `MATRIX` and `TALLY`
line was identical to evidence/edge-identity.md §5. This ADR relies on no unmodelled variant, so
`edge_models.rs` was **not extended**. Unmodelled variants are marked unresolved (ED-n).

## Approval provenance

- **No operator acceptance of this ADR has occurred.** Its status is `proposed`, and it lives
  in the plan bundle (`design/`), not in `docs/adr/`. `docs/adr/` and its index are untouched.
- **Plan approval is not ADR acceptance.** The operator approved an *investigation* (plan
  Start Gate; [decision-authority](https://github.com/dixson3/pim/blob/main/docs/plans/plan-006-james-dixson-f3ddb6/references/decision-authority.md) lines 10–12, 19–21).
  That approval covers neither this recommendation nor any implementation.
- **The operator's stable-instance preference is recorded, and it is not approval.** Issue #7
  and the ADR 0004 audit clarification record that the operator is "leaning toward B, with the
  decision explicitly deferred until the lifecycle investigation is complete"
  (`docs/adr/0004-first-class-edges.md:95-97`; decision-authority line 15). This ADR also
  recommends stable instance identity (I2 ≈ ADR 0004 option B). That agreement does **not**
  make the recommendation accepted. Risk R5 asked that the preference not predetermine the
  design. For that reason every candidate ran on the same scenarios, and the DQ properties
  REPL-2 and CIT-TY, which count *against* identity preservation, were added (edge-identity.md
  §4).
- **Immutable endpoints/types are not approved** (decision-authority line 15). D4 below
  *proposes* immutability with reasons. It is a decision question (EI-17, ED-2), not an
  "approved restriction".
- The recommendation is the assistant's. Green model tests and shipped behaviour are not
  operator approval (decision-authority line 21; grounding §1).
- Acceptance, rejection or revision needs a separate operator decision after the plan's
  independent review (Issues 5.1–5.2). A rejection must not be turned into acceptance.

## Context

### Problem

ADR 0004 left three identity options open: A (fresh id per replacement), B (stable instance)
and C (relation key) (`docs/adr/0004-first-class-edges.md:87-102`). It asked for a definition
of whether an edge is a **relationship instance** or a **distinct evidence assertion** before
choosing (`0004:100-102`). Issue #7 adds participation (hide without remove) for edges. The
lifecycle ADR proposes an edge participation register keyed by `EdgeId` and defers its
behaviour under replacement to this ADR (OD-11).

### Relationship vs assertion-instance semantics

- **Relationship** = the fact "`from` —`ty`→ `to` holds" in namespace `ns`. There is at most one
  per `(ns, from, ty, to)`. Its identity is the relation key (option C / I3).
- **Assertion instance** = one actor's act of asserting a relationship, with its own payload
  (confidence, rationale, evidence type), citations and lifecycle. Several instances may assert
  the same relationship. Identity is the birth of the act (options A/B / I1/I2).

Current pim stores **assertion instances**. Two `supports` E→K edges with confidence 0.9 and
0.4 get distinct ids and are removed separately (S-EI-005, measured). The provenance app
depends on this: confidence is a per-assertion attribute (ADR 0004 `0004:64-65`;
`apps/provenance.toml` `supports`/`refutes`).

### Current behaviour (measured unless marked)

| # | Behaviour | Evidence |
| :-- | :-- | :-- |
| E1 | `EdgeId` = sha256 of the canonical `EdgeAdd` iota, with `edge.id` zeroed and `at` excluded. The 8 frozen ops (and the 36 legacy birth ids incl. 7 edges) re-derive byte-identically on SQLite and Git | S-EI-001, S-CM-001 (measured); A19 (source) |
| E2 | Public `apply` ignores a supplied id/`from` and derives a fresh id | S-EI-002, S-EI-018 (measured); A18 |
| E3 | Replay accepts supplied ids. A newer same-ID `EdgeAdd` restores presence and replaces props wholesale (`{w:1,note:x}` → `{w:2}`) | S-EI-003 (measured) |
| E4 | Edge props are one whole-map LWW register. Concurrent edits of `p` and `q` lose `p` | S-EI-007 (measured) |
| E5 | **F1: stale incoming index.** A replayed same-ID `EdgeAdd` with a changed `to` leaves `edges_in(old_to)` holding the edge. Readiness (Blocker role) still blocks the old target, and the projection depends on fold order | S-EI-004 (measured); baseline §8 F1; `crates/pim-core/src/merge.rs:198-208` (source) |
| E6 | Concurrent "replacement" (remove + fresh add) on two replicas gives two parallel edges | S-EI-010 (measured) |
| E7 | An edge into a tombstoned target is rejected locally and materialized by replay | S-EI-013, S-EI-019 (measured) |
| E8 | A cross-namespace edge has the same id and payload in the unrestricted and tenant views. The foreign tenant sees nothing | S-EI-015 (measured) |
| E9 | **F3:** a merged `blocks` cycle is not reported in `ReadinessReport::cycles`, contradicting `0004:66-69` | S-EI-017 (measured); baseline §8 F3 |
| E10 | `Op` is a closed tagged enum. An old reader refuses an unknown op at replay for the **whole store**, and silently drops unknown fields (F6, F7) | compatibility-baseline §6–7 (measured) |

So current behaviour is option A (I1). No identity-preserving update or restore exists (A13),
and edges have no participation.

## Lifecycle prerequisites

This ADR is written **on top of the proposed lifecycle ADR**. That ADR is not accepted, so
every clause below is conditional on the operator's lifecycle decisions:

| Lifecycle clause (proposed) | What this ADR assumes | If the operator decides otherwise |
| :-- | :-- | :-- |
| **A2 edge participation** (lifecycle D1 "Edge participation", D3 "Edge: one LWW participation register, keyed by the existing `EdgeId`") | D7 keys participation by the stable `EdgeId`. It survives payload update, remove and restore (S-EI-014, I2 S) | If edges get **no** participation (e.g. an A1-style outcome), D7 and the participation half of EI-19 drop out. Removal (presence) stays the only way to take an edge out of traversal, and it **releases waiters** (S-LC-015 A1 counterexample). D2–D6 are unaffected |
| **P-SAT: readiness never reads participation**, node or edge, either layer | Satisfaction reads edge *presence* and target state only (D7). Every model in edge_models applies P-SAT (edge-identity.md §1) | If P-SAT is rejected, edge exclusion would release waiters (lifecycle ORACLE-001 violates LC-13). This ADR would then need a separate guard; its identity clauses do not change |
| **PG-2**: participation ops need a live `from` | Same guard for payload and restore ops (D6, D12) | — |
| **OD-3 tombstone satisfaction** (current: a tombstoned unfinished blocker satisfies) | D12 keeps today's rule: an edge into a tombstoned target exists, is inspectable and is not followed by normal traversal (P-NORMAL). It counts as satisfied today | If OD-3 flips (tombstoned unfinished keeps blocking), edges into tombstoned targets block forever unless removed. `EdgeRemove` from a live `from` stays allowed (D12), so the waiter has a way out. Identity is unaffected. ED-11 becomes more urgent |
| **OD-11** (edge participation under replacement / identity-preserving update) | **Answered here as a proposal:** D7 and ED-9 | — |
| **OD-1: A2 (recommended) vs A3-static** | — | **If A3:** edges have no domain status, so A3's derivation is trivially *Included* for edges (lifecycle D4 "derivation trivially Included"). The A3 override register keyed by `EdgeId` with **static** precedence behaves exactly like the A2 register for edges. D7 holds unchanged with "override register" in place of "participation register". The node side changes: an edge's normal traversal (P-NORMAL: "target participates") then depends on the target's *derived* participation, so a spec rebind can change which edges are followed by default (S-LC-036, 1 node). History, audit, satisfaction and identity do not change. Temporal precedence (A3lw) is rejected in the lifecycle ADR, and D7 would inherit that rejection (PG-8). **Re-checked after the Issue 5.1 lifecycle revision (R5.1-C1/C9):** the new A3 counterexamples under issue v2 (S-LC-039, S-LC-032: restore clears a *node* override and the node reverts to derived-excluded) do not reach D7, because edge derivation is always Included, so clearing an edge override restores Included exactly like the A2 register. The node-side effect is larger than "1 node": under issue v2 every edge into a closed target leaves normal traversal by default (**inferred** from P-NORMAL; not run in edge_models). D7 and the identity clauses are unchanged; edge models still ran only under the A2 register and P-SAT (limitation owned by Issue 5.2) |

**Ordering (risk R5).** The lifecycle investigation completed first (lifecycle-adr "Lifecycle
investigation: complete"). The edge models were run with the proposed A2 register (Issue 3.1).

## Options compared

### Candidates (model; edge-identity.md §3.2)

| Candidate | Edge id | Endpoint/type change | Payload | Restore |
| :-- | :-- | :-- | :-- | :-- |
| **I1-fresh** (ADR 0004 A; current) | birth hash of each add | remove + add (new id) | any update = remove + add (new id) | new add, new id |
| **I2-imm** (B, immutable) `-key` / `-map` | birth hash, kept for life | remove + new instance (new id) | new payload op, same id: per-key or whole-map | presence op, same id |
| **I2-mut** (B, mutable) `-key` | birth hash, kept for life | in place: LWW `to`/`ty` registers | per-key | presence op |
| **I3** (C) `-key` / `-map` | `H(ns, from, ty, to)` | new key | payload op on the key | re-assert the key |
| I3-nsless (extra) | `H(from, ty, to)` | — | — | — |

### Same scenarios, all candidates (model, re-verified `MATRIX`)

S = satisfies, V = expected counterexample, N = not representable (reason in evidence §5).
**Bold V** = violation of a **candidate invariant** (a requirement). *Italic V* = a
counterexample to a **decision-question** property (a trade-off on an open question).

| Scenario (property) | I1 | I2-imm-key | I2-imm-map | I2-mut-key | I3-key | I3-map |
| :-- | :-: | :-: | :-: | :-: | :-: | :-: |
| S-EI-004 same-ID endpoint change, index (EI-05, EI-11) | N | N | N | S | N | N |
| S-EI-005 parallel assertions (EI-09, EI-16) | S | S | S | S | **V** | **V** |
| S-EI-006 citation stability/attribution (EI-13, EI-16) | S | S | S | S | **V** | **V** |
| S-EI-007 concurrent edits of two props (EI-18 DQ) | *V* | S | *V* | S | S | *V* |
| S-EI-008 key removal vs null, nested (EI-18) | S | S | S | S | S | S |
| S-EI-009 update/remove/restore races (EI-12, EI-19 DQ) | *V* | S | S | S | S | S |
| S-EI-010 concurrent replacement (EI-09, EI-15 DQ) | *V* | *V* | *V* | *V* | S | S |
| S-EI-011 endpoint change under permutations (EI-11, EI-17) | S | S | S | S | S | S |
| S-EI-012 type change, cycles, citation type (EI-17, EI-08) | S | S | S | *V* | S | S |
| S-EI-013 add vs endpoint tombstone (EI-07, EI-20) | S | S | S | S | S | S |
| S-EI-014 exclusion vs removal vs restore (EI-19, OD-11) | *V* | S | S | S | **V** | **V** |
| S-EI-015 cross-ns, tenant, inert pointers (EI-14) | S | S | S | S | S | S |
| S-EI-016 permutations, ties, stale, duplicates (EI-11, EI-12) | S | S | S | S | S | S |
| `MIG-001` legacy birth ids (EI-10) | S | S | S | S | **V** | **V** |
| `S-EI-015[I3-nsless-key]` (EI-14) | — | — | — | — | **V** | — |

`MIG-001` is run per strategy family (`MIG-001[I1]`, `[I2]`, `[I3]`). It is shown per column
for readability.

**The tally is not a ranking** (edge-identity.md §5). The table's rule is that a **bold V**
removes a candidate from consideration unless the operator relaxes the requirement, while an
*italic V* is a cost to weigh.

### Counterexamples by candidate (model traces, edge-identity.md §7)

- **I3 / I3-map: requirement violations, so it is rejected.**
  - *Multiplicity collapse (EI-09, EI-16):* alice (0.9) and bob (0.4) assert `E supports K`.
    The result is `live E-supports->K = ["43994474f463"]`, and both citations resolve
    `confidence 0.4`. Removing alice's assertion removes bob's support (`K blockers {}`).
    Excluding alice's hides bob's (`default edges {}`, PART-2).
  - *Citation drift (EI-16):* C's citation of alice's original key resolves bob's later
    payload `{"confidence": 0.1}` (S-EI-006).
  - *Legacy ids (EI-10):* `0/8 legacy EdgeIds equal their relation key` (MIG-001[I3]). An alias
    table or a second identity scheme would be needed.
  - *Namespace takeover (EI-14):* without `ns` in the key, a crafted earlier `prov` assertion
    of `(T, blocks, K)` gets the same key as `work`'s edge, giving
    `ns=prov payload={"note":"prov-overwrite"} excluded=true asserters={"mallory"}`
    (`S-EI-015[I3-nsless-key]`, re-verified).
  - Making the key per-asserter would turn it into an assertion id, which converges on I2. That
    variant is **not modelled** (edge-identity.md §11) and is not relied on.
- **I1-fresh (status quo): DQ trade-offs only, no requirement violation.**
  - *Forks:* concurrent edits of two props give two live edges (S-EI-007). Two concurrent
    restores give `["b43597c2270b={"v":10}", "e7213da37c57={"v":20}"]` (S-EI-009).
  - *Lost exclusion:* rb's concurrent update re-includes ra's excluded assertion
    (`current assertion 53bd723c2711 excluded=false`, PART-1).
  - *Resurrection:* a remove concurrent with an update ends with the update live under a new id
    (profile §8).
  - *No forward link:* a citation pins the superseded assertion after every update.
  - *Tombstoned target:* the payload of an edge into a tombstoned target cannot be edited,
    because the replacement add hits A14 (profile §8).
  - Upside: no new ops, beyond the lifecycle's participation op.
- **I2-imm-map: one DQ trade-off beyond I2-imm-key.** Whole-map payload loses one of two
  concurrent edits (`{"p":1,"q":0}` vs `{"p":0,"q":2}` gives `{"p":0,"q":2}`, S-EI-007). That
  is today's E4.
- **I2-imm-key: one DQ trade-off.** REPL-1: two replicas that concurrently replace `T-blocks->A`
  by `T-blocks->A2` end with two live assertions,
  `[("2b60cfd019f5","A2","blocks"), ("88131daf4175","A2","blocks")]` (re-verified). This is
  the same fork that I1 and current pim produce (E6).
- **I2-mut-key: two DQ trade-offs and a new index risk.**
  - *REPL-2:* ra retargets to A2 and rb to A3 at equal lamport. Live targets are `{"A3"}`, so
    ra's intent is silently dropped (re-verified).
  - *CIT-TY:* "C cited bba16f49f316 as `relates`; after retype it resolves as Some("blocks")"
    (re-verified).
  - *F1 from local writes:* with the production-shaped index,
    `after ra@6 EdgeRetarget{to: B}: EI-11 STALE incoming index {"A": {e}, "B": {e}}`
    (`ORACLE-EI-002`, re-verified). F1 would become reachable from **local writes** unless the
    index is repaired.

### Which properties no candidate meets (model)

- **Concurrent edits of different subkeys of one nested value.** No strategy keeps both
  (`nested-siblings-both-kept=N`, S-EI-008 profile, all six). A per-path register would, but it
  was **not modelled**.
- **REPL-1 and REPL-2 together.** Only I3 deduplicates concurrent same-target replacements, and
  it does so by violating EI-09. Every multiplicity-preserving strategy either forks (I1, I2-imm)
  or drops one intent (I2-mut).

## Decision (proposed)

Model an edge as an **assertion instance** with a **stable birth identity** (I2). Endpoints and
type are **immutable as a proposal**, and changing them creates a new instance. Payload merges
**per top-level key**. Presence (remove/restore) and participation (A2) are separate LWW
registers keyed by the same `EdgeId`, and readiness never reads participation. Repairing the
incoming index on endpoint change (F1) is a **precondition** of any implementation.

Clause IDs `D1…D12` are cited by the traceability table below.

### D1. Semantics: assertion instance, relationship as a derived view

- An edge is one assertion instance. Two assertions of the same `(ns, from, ty, to)` stay
  distinct, citable, separately removable and separately excludable (EI-09; S-EI-005,
  S-EI-014 PART-2: I2 S).
- A **relationship** is a derived grouping of live instances by `(ns, from, ty, to)`. It is
  available to queries (e.g. "is there any live `supports` E→K?") and is **never an identity**.
  Readiness already behaves this way: any unsatisfied present blocking instance blocks.
- Answers EI-16 as a proposal. The alternative (relationship identity, I3) is rejected below.

### D2. Creation hashes and birth identity

- `EdgeId` stays the birth hash: sha256 of the canonical `EdgeAdd` iota, with `edge.id` zeroed
  and `at` excluded (ADR 0002 `0002:30-38`; ADR 0004 `0004:29-32`; EI-01). The derivation does
  not change. Later payload, presence or participation ops never feed back into the id.
- Local `apply` always derives the id and never trusts a supplied one (EI-02, unchanged).
- **Creation iotas are never rewritten** or re-hashed (EI-10, CM-07, risk R3). Frozen legacy ids
  stay valid as they are. `MIG-001[I2]` re-derived all 8 frozen `EdgeAdd` birth ids (7 legacy
  + 1 baseline) with `pim_core` and found identity = stored id for all 8 (model over frozen
  fixtures; the fixtures themselves are measured, S-CM-001). No alias table and no second
  identity scheme are needed.
- New edge ops (D5–D7) **target** an existing `EdgeId` and are themselves ordinary iotas with
  their own iota hash. They are not birth events and create no id.
- Participation, payload or restore must **not** be encoded as additive fields on `EdgeAdd`.
  Old readers drop such fields silently, and the decoded create stops re-hashing to its id (F7;
  compatibility-baseline PW6; lifecycle PG-7).

### D3. References and citations

- A citation stores an `EdgeId` (in-graph data such as a node prop, or a future typed link). It
  resolves to the same instance after payload updates, removal, restore and participation
  changes (S-EI-006 profile: I2 "citation follows payload update: Y"; "restore keeps the
  restored handle's id: Y").
- After **replacement** (endpoint/type change, D4) the old id stays resolvable for inspection,
  history and audit (EI-13; S-EI-006 S for I2). It does not silently move to the new instance,
  and therefore never changes meaning (contrast I2-mut CIT-TY). A forward link from a replaced
  instance to its replacement is **not modelled** (ED-10).
- A citation is never an `ExternalRef` dereference. Resolving an `EdgeId` is an in-graph lookup
  inside the caller's tenant handle (ADR 0013 `0013:29-37`; S-EI-015 `DEREFS total=0`, which
  holds by construction in the model).

### D4. Mutability of endpoints and type (proposal; EI-17 stays an operator decision)

- **Proposed:** `from`, `to` and `ty` are immutable for an instance's life. A change is a
  **replacement**: one local batch that removes the old instance and adds a new instance (new
  birth id) carrying the payload and the replacer's view of participation (model `replace`;
  `probes/tests/edge_models.rs` fn `replace`). The batch re-runs write-time validation,
  including the blocking-cycle check (S-EI-012 S for I2-imm).
- **Why (model evidence):**
  1. *Citations keep their meaning.* With a mutable type, a citation of a `relates` edge
     resolves as `blocks` after a retype (CIT-TY, S-EI-012 I2-mut V). A citation of an
     assertion should not silently assert something else.
  2. *No silent intent loss.* With mutable endpoints, concurrent retargets to different targets
     keep one by LWW (REPL-2). Under replacement both intents survive as two instances (I2-imm
     different targets: `live {"A2", "A3"}`), which makes the conflict visible.
  3. *No new index hazard from local writes.* Mutable endpoints make F1 reachable from local
     writes (ORACLE-EI-002). Immutable endpoints keep local writes away from it (A18).
- **Cost (model evidence, recorded rather than hidden):**
  1. *REPL-1 fork:* concurrent same-target replacements produce two parallel instances
     (S-EI-010, I2-imm V; same as current E6).
  2. *Citations do not follow an endpoint change* (profile §8).
  3. *Handles across update/retarget/remove/restore:* 2, versus 1 for I2-mut.
- **Alternative kept open (ED-2):** I2-mut-key. It is admissible only with (a) the F1 index
  repair (D9, mandatory), (b) an accepted answer to CIT-TY, such as citations that record the
  type they cited, which is **not modelled**, and (c) the operator's acceptance of REPL-2 LWW
  loss.

### D5. Payload merge policy

- **Per top-level key LWW registers** (I2-imm-key). The birth `props` seed one register per key
  at the birth stamp. A payload op sets one key to a JSON value **or removes** it.
  - Concurrent edits of different keys both survive: `{"p":1,"q":2}`, S-EI-007 I2-imm-key S,
    2 orderings converge.
  - This proposes superseding ADR 0004 `0004:41-46` and `0004:72-73`, where edge props are
    LWW as a whole and per-field merge is node-only.
- **Key removal ≠ JSON null.** Removal makes the key absent; `null` is a stored value. After
  `Del(a)` and `Set(c, null)`, `a` is absent and `c` is `null` (S-EI-008 S, all strategies). A
  delete-as-null implementation is detected as a violation (`ORACLE-EI-004`).
- **Nested values are opaque at the top-level key.** A nested object is one value. Concurrent
  edits of `b.x` and `b.y` keep one of them (`nested-siblings-both-kept=N`, live
  `b={"x":1,"y":3}`, S-EI-008 profile). This is modelled and is the proposed contract.
  **Per-path registers are not modelled**, and their interaction with whole-key removal is
  open, so they are **unresolved (ED-5)**, not part of this recommendation.
- **No whole-map replace op is proposed.** I2-imm-map loses one of two concurrent edits
  (S-EI-007 V). A writer that wants a full replacement emits per-key set/remove ops in one
  batch. Whether to offer an explicit whole-map op, and how it would merge with per-key ops,
  is **ED-4** (a mixed whole-map + per-key register is not modelled).
- AppSpec-required edge props (ADR 0004 `0004:33-35`) are validated at local write on the
  resulting map. Replay stays unvalidated (ADR 0003 `0003:46-49`).

### D6. Removal, restoration and restore payload ownership

- **Presence** stays an LWW register `(stamp, present)` (ADR 0004 `0004:36-40`, reused).
  `EdgeRemove` sets it false (existing op). A new **restore** op sets it true for the **same**
  id (S-EI-014 profile `same-id=Y`). It is not a new `EdgeAdd` and not a same-ID `EdgeAdd`
  (E3/F1 hazard).
- **Restore payload ownership:** restore writes **presence only**. The payload registers keep
  their latest stamped values whether the edge is present or not. A restorer who wants a
  different payload emits payload ops in the same batch, and those merge per key like any edit
  (RS-0, S-EI-009 S).
- **Concurrent restores converge to one live instance**, with per-key LWW payload
  (`concurrent-restore winner: ["13a9e859995d={"v":20}"]`, 24 orderings converge;
  S-EI-009 I2-imm-key S). I1 forks here.
- **Remove vs concurrent update:** the instance stays removed, and the update lands in the
  payload register (`live=[] original-present=N original-payload={"v":2}`). An update never
  resurrects. A later restore shows the merged payload.
- **Guards (local write):** restore needs the edge to exist, its `from` live, and its `to`
  live and not tombstoned (mirrors A14; S-EI-013 "restore into X rejected"). Payload ops need
  the edge to exist and its `from` live (PG-2 analogue). Their status on edges into tombstoned
  targets is in D12 and ED-11.
- Removal, exclusion and tombstone stay distinct:
  - removal releases waiters;
  - exclusion does not (P-SAT);
  - a node tombstone is irreversible and not undone by edge restore (lifecycle G-P2).

### D7. Participation (exclusion) of edges: OD-11 answered as a proposal

- The A2 participation register is keyed by the stable `EdgeId`. It **survives** payload
  updates (PART-1: I2 S), removal and restore (`remove+restore: same-id=Y still-excluded=Y`)
  and concurrent updates (2 orderings converge). It is **per assertion**: excluding alice's
  instance never hides bob's (PART-2: I2 S).
- **P-SAT:** dependency satisfaction never reads edge or node participation. An excluded
  blocking edge still blocks (S-EI-014 `LC-13/P-SAT` check, all strategies). It stops blocking
  only when removed or when its target is done.
- P-NORMAL / P-HIST / P-AUDIT come from the lifecycle ADR unchanged. An excluded edge leaves
  default traversal and stays in history, inspection and audit (S-EI-014 `P-NORMAL/P-HIST`).
- **On replacement (D4)** the new instance starts with the participation the replacer sees on
  the old instance, written in the same batch (model `replace`). A concurrent exclusion of the
  *old* instance by another replica is not carried to the new instance. That is the analogue of
  I1's PART-1 loss, for replacements only. It is **not modelled for I2-imm**, so it is
  **unresolved (ED-9)**.

### D8. Conflict and merge policy for concurrent ops

- Every edge register (presence, each payload key, participation; under ED-2 also `to`/`ty`) is
  LWW by `(lamport, replica)`, with ties broken by replica id. Births form a set. Duplicate
  delivery is idempotent, and fold is total (no local validation at fold, A15).
- Order independence: an op folded before its birth applies once the birth arrives. All
  orderings converge with index checks after every fold:
  - S-EI-016: 120 orderings for I2 (5 events: equal-clock tie, stale, duplicate);
  - S-EI-011: 5040 orderings (7 events).
- Concurrent pairs (I2-imm-key, model):
  - update/update on different keys: both kept;
  - update/update on the same key: LWW;
  - remove/update: stays removed, payload absorbed;
  - remove/restore: LWW on presence;
  - restore/restore: one live;
  - exclude/update: exclusion kept;
  - replacement/replacement to the same target: **two instances** (REPL-1, ED-3);
  - replacement/replacement to different targets: two instances, both intents kept;
  - add/endpoint-tombstone: materializes (E7, unchanged).
- Edge ops whose namespace is not the edge's birth namespace are ignored at fold (D10).
- **Legacy same-ID `EdgeAdd` on replay.** Current readers replace wholesale (E3). The model's
  default rule is "earliest birth wins, id verified". How a future reader treats a legacy or
  crafted same-ID `EdgeAdd` is a **compatibility decision (ED-12)** for Issue 4.2. Either rule
  converges once F1 is repaired (`S-EI-004[legacy-replace fixed-index]` S).

### D9. Index consistency is a precondition

- **F1 (stale incoming index after a same-ID endpoint change) must be repaired before any
  variant ships that can change an edge's endpoints in the projection.** That includes I2-mut
  (local writes; `ORACLE-EI-002`) **and** the existing replay rule for same-ID `EdgeAdd`
  (foreign or crafted journals; S-EI-004 measured).
- The model shows the repair is identity-independent. Moving the incoming entry on endpoint
  change makes both fold orders converge with `inn(K1)={}`
  (`S-EI-004[legacy-replace fixed-index]` S). Under the recommended I2-imm, local writes never
  change endpoints (A18), so F1 is reachable only through replay. The repair is still required,
  because EI-11 (indexes agree after every permutation) is a candidate invariant.
- This is a production change. It is recorded as a follow-up and not made here.

### D10. Tenant, cross-namespace and ADR 0013 boundaries (preserved)

- The birth hash includes `ns` (ADR 0002 `0002:80-96`). An edge belongs to its `from`
  namespace. Every edge op targets the `from` node in that namespace (ADR 0004 `0004:36-37`,
  reused). Local writes already enforce this (G5).
- At fold, an edge op from another namespace never changes the edge. A crafted `prov` payload
  overwrite and exclusion of a `work` edge leave it unchanged, and `tenant(work)` is unaffected
  (S-EI-015 I2 S). No relation key exists, so no cross-namespace key takeover is possible
  (contrast `[I3-nsless-key]`).
- Cross-namespace edges stay unrestricted and source-spec validated (ADR 0012 `0012:104-110`;
  LC-21). The id is recomputable inside the tenant, a foreign target is missing and therefore
  unsatisfied (LC-20), and neither tenant sees the other's edge data (S-EI-015).
- No op, fold, rebuild or sync dereferences an `ExternalRef` or a citation (ADR 0013
  `0013:29-37`). Triggers stay local-only (ADR 0009 `0009:53-55`). Edge payload, restore and
  participation ops fire no `Close`/`GateResolved` (lifecycle G-P3).

### D11. Type changes and cycles

- Because type is immutable (D4), a blocking ↔ non-blocking change is a replacement and passes
  the write-time cycle check. Readiness follows the live instance's type. A merged cycle blocks
  both members (S-EI-012 I2-imm S, 24 orderings).
- The model reports every member of a merged cycle. Production does not report dependency-role
  cycles (F3, E9). That contradiction with ADR 0004 `0004:66-69` is a **separate** follow-up
  and is not superseded or resolved here.

### D12. Tombstoned endpoints (EI-20)

- Unchanged:
  - a local add or restore into a tombstoned target is rejected;
  - replay materializes a concurrent add (S-EI-013 S, all; E7);
  - pre-existing edges into a tombstoned node are kept (S-EI-019).
- Proposed: payload and participation ops on an existing edge whose `from` is live are allowed
  even if `to` is tombstoned (model: "payload edit on edge into tombstoned target: allowed"),
  and `EdgeRemove` stays allowed. Whether a payload edit is *desirable* there depends on OD-3
  and is **ED-11**.

## Rejected alternatives

| Alternative | Reason (model unless marked) |
| :-- | :-- |
| **I3 relation-key identity** (ADR 0004 C), with or without `ns` | Violates candidate invariants: EI-09/EI-16 (payload loss, cross-actor remove/hide, citation drift: S-EI-005, S-EI-006, S-EI-014), EI-10 (0/8 legacy ids match; alias table required) and, without `ns`, EI-14 (takeover). Its only advantages (REPL-1 dedupe, S-EI-010) are trade-offs on open questions |
| **I3 with per-asserter key** | Not modelled. By construction it is an assertion id, i.e. I2 with a different hash and without the legacy-id equality. No advantage identified |
| **Keep I1 fresh ids as the only contract** (status quo) | No requirement violation, so it stays a legitimate operator choice (ED-1). It is not recommended because of four DQ costs: forks on concurrent edits, restores and replacements (S-EI-007, -009, -010), race-dependent exclusion (PART-1), citations that never follow updates, and payload edits impossible on edges into tombstoned targets |
| **I2 with whole-map payload only** | Loses one of two concurrent edits (S-EI-007), i.e. today's E4. A whole-map op *in addition to* per-key ops is ED-4 |
| **Same-ID `EdgeAdd` as the update/restore op** (ride existing ops) | Current readers replace wholesale (E3), and an endpoint change triggers F1 (S-EI-004, measured). Rejected in evidence §10 |
| **Additive fields on `EdgeAdd`** for payload/participation/restore | Dropped silently by old readers, and ids stop re-hashing (F7, PW6, measured). Rejected (lifecycle PG-7) |
| **I2-mut as the default** | Not rejected outright; kept as ED-2. It is not recommended because of REPL-2, CIT-TY and F1 reachability from local writes (D4) |

## Implementation status

**Not implemented.** No production code, AppSpec, schema, journal or ADR-index change was made.
`git diff --stat e0d3abc -- crates apps Cargo.toml Cargo.lock rust-toolchain.toml scripts examples skills`
is empty (measured for this ADR's commit). Everything under "Decision" is a proposed future
contract. Required future work, for a separate implementation plan:

1. **New journal ops** (names provisional):
   - an edge payload op (`EdgeSetKey { id, key, value | removed }`);
   - an edge restore op (`EdgeRestore { id }`);
   - the lifecycle ADR's edge participation op;
   - under ED-2 only, `EdgeRetarget`/`EdgeRetype`.

   No change to `EdgeAdd`/`EdgeRemove` bytes.
2. **Version gate first.** `Op` is closed (`crates/pim-core/src/model.rs:100-102`). The first
   new op makes every old reader refuse replay **for the whole store** (E10; CM-02). Writers
   must not emit the new ops until a version/refusal policy exists. That policy is
   **Issue 4.2** (`design/compatibility.md`, CM-10), which will also specify legacy mapping:
   - legacy edges map to presence from the existing LWW and participation Included;
   - legacy props seed the per-key registers at the birth stamp, or at the latest same-ID add
     under ED-12;
   - no creation iota is rewritten.
3. **Follow-ups that gate or interact with this ADR** (recorded, not fixed):
   - **F1** index repair: precondition (D9; baseline §8).
   - **F3** dependency-role merged cycles not reported (D11; baseline §8).
   - **F4** SQLite open writes before refusing a newer DB. It must be fixed before a version
     bump can be refused cleanly (compatibility-baseline §10).
   - **F6** no fail-closed after replay failure; Git sync imports undecodable chunks. A new op
     would poison old replicas (compatibility-baseline §10).
   - **F7** unknown fields dropped and ids no longer re-hash. This is why D2 forbids additive
     fields (compatibility-baseline §10).
4. **Surfaces:** CLI `edge` verbs (update/restore/exclude), `edge list` default vs history,
   the Node facade (`parse_mutation` fills only `EdgeAdd`, A27, S-EI-018), and the Python
   generated models (CM-13; Issue 4.2/5.2). No public update API was added by this plan.
5. **Validation:** AppSpec-required edge props are checked on the post-patch map at local write
   (D5). The cycle check runs on replacement (D11).

## Consequences

- **Easier:**
  - provenance confidence can be revised without losing citations;
  - two independent supports stay two;
  - hiding an edge no longer requires removing it, and survives edits;
  - restores do not fork;
  - concurrent edits of different props both survive.
- **Harder:**
  - two or three new ops and a version gate before any writer emits them;
  - per-key payload registers in the projection;
  - an endpoint/type change is visible as a new instance, so callers must follow replacements;
  - concurrent same-target replacements still fork (ED-3).
- **Owed:** ED-1…ED-13 (operator), Issue 4.2 (migration and old-reader policy), follow-ups F1,
  F3, F4, F6, F7.

### Proposed partial supersession of accepted provisions (proposed only; `docs/adr/` untouched)

Anchors are from [grounding.md](grounding.md) §2.

| Accepted provision | Proposed change | Kind |
| :-- | :-- | :-- |
| ADR 0004 `EdgeId` = birth hash of `EdgeAdd` (`docs/adr/0004-first-class-edges.md:29-32`); ADR 0002 id derivation (`docs/adr/0002-content-hash-ids-and-namespaces.md:30-38`) | Unchanged, and becomes the *lifelong* instance id (D2) | reuse |
| ADR 0004 removal = tombstone of presence, `(stamp, present)` LWW (`0004:36-40`) | Adds an identity-preserving **restore** of presence (D6). Presence semantics unchanged | partial supersession (additive) |
| ADR 0004 "Edge props are LWW as a whole … not a public identity-preserving update or re-add API" (`0004:41-46`) | Adds identity-preserving per-key payload update and restore ops (D5, D6). How replay treats a same-ID `EdgeAdd` goes to Issue 4.2 (ED-12) | partial supersession |
| ADR 0004 "Edge `props` are not merged per field … model that as a node" (`0004:72-73`) | Per-top-level-key LWW on edges (D5). Nested values stay opaque | partial supersession |
| ADR 0004 audit clarification, options A/B/C, "No option is selected" (`0004:78-102`) | Recommends B (as I2-imm-key) and rejects C. **Selection still requires operator acceptance** | proposed resolution of an open question |
| ADR 0004 "Readiness now reports merged blocking cycles" (`0004:66-69`) | **Not** superseded. F3 contradicts it and needs a separate decision | none (recorded) |
| ADR 0004 structural rules (`0004:59-60`: non-empty `ty`, existing non-tombstoned `to`, `from` in namespace) | Reused for births and restores (D6, D12) | reuse |
| ADR 0002 namespaces and tenant isolation (`0002:80-96`) | Reused. Edge ops are bound to the birth namespace (D10) | reuse |
| ADR 0012 cross-namespace edges, source-spec validation (`docs/adr/0012-cli-surface-and-journal-bindings.md:104-110`) | Unchanged | reuse |
| ADR 0013 inert pointers (`docs/adr/0013-external-references-and-resolution-boundary.md:29-37`) | Citations and history never dereference (D3, D10) | reuse |
| `docs/architecture.md:81-84` "no public identity-preserving update/re-add API exists" | Would change after acceptance and implementation only | consequential edit |

## Unresolved decisions (operator decision list)

| ID | Question | Evidence | Proposed default |
| :-- | :-- | :-- | :-- |
| ED-1 | Identity strategy: I2 stable instance (recommended), I1 fresh (status quo), or I3 (rejected)? (EI-15, EI-16) | Options table; I3 bold V's | I2-imm-key |
| ED-2 | Endpoints/type mutable (I2-mut) or immutable? (EI-17; immutability **not** approved) | REPL-2, CIT-TY, ORACLE-EI-002 | Immutable, as a proposal |
| ED-3 | Accept the REPL-1 fork (two instances after concurrent same-target replacements) or add a dedupe/merge rule? | S-EI-010 (all multiplicity-preserving strategies fork or drop) | Accept; a dedupe rule is unmodelled |
| ED-4 | Offer a whole-map replace op in addition to per-key ops? Merge semantics of the mix | I2-imm-map V on S-EI-007; mix unmodelled | No whole-map op |
| ED-5 | Per-path (nested) payload registers, and their interaction with whole-key removal | Unmodelled; no strategy keeps nested sibling edits | Unresolved; top-level keys only |
| ED-6 | Key removal vs JSON null representation on the wire | S-EI-008 all S; ORACLE-EI-004 | Removal distinct from null |
| ED-7 | Restore payload ownership: presence-only restore plus optional same-batch payload ops (proposed), or restore carrying a payload? | S-EI-009 RS-0/RS-1 | Presence-only |
| ED-8 | Remove vs concurrent update: removal stands and the payload is absorbed (proposed), or update resurrects (I1 behaviour)? | S-EI-009 profile | Removal stands |
| ED-9 | Participation carry-over on replacement under a concurrent exclusion of the old instance (OD-11 remainder) | Unmodelled for I2-imm; I1 PART-1 analogue | Unresolved; same-batch copy of the replacer's view |
| ED-10 | Forward lineage link from a replaced instance to its replacement | Unmodelled | Unresolved |
| ED-11 | Payload/participation edits on edges into tombstoned targets; interaction with OD-3 | S-EI-013 profile | Allowed if `from` is live; revisit with OD-3 |
| ED-12 | Future-reader treatment of legacy or crafted same-ID `EdgeAdd` (wholesale replace vs earliest-birth + id verification) | S-EI-003 (measured), `S-EI-004[legacy-replace *]` | Issue 4.2 |
| ED-13 | Op names, the version gate and old-reader policy for the new ops | E10; compatibility-baseline §6–7 | Issue 4.2 |

## Items not modelled (and whether this ADR relies on them)

| Item | Relied on? | Treatment |
| :-- | :-- | :-- |
| Per-path payload registers | No | ED-5 unresolved |
| Per-asserter I3 key | No | Rejected by construction (converges on I2) |
| Mutable + whole-map (`I2-mut-map`) | No | Payload axis = I2-imm-map (evidence §3.2); not recommended |
| Mixed whole-map + per-key payload ops | No | ED-4 |
| Participation carry-over under a concurrent replacement race (I2-imm) | No | ED-9 |
| Replacement lineage link | No | ED-10 |
| Citation that records the cited type (CIT-TY mitigation for ED-2) | No | Prerequisite if ED-2 = mutable |
| Personal-layer interaction for edges | No | Lifecycle `S-LC-037[A2-layered]` covers ids. Strategy-independent under I2 |

`edge_models.rs` was therefore **not extended** (new `CASES` count: 0; total stays 88).

## Requirement traceability (every EI requirement)

| EI | Class | ADR clause | Evidence (scenario / case) or decision |
| :-- | :-- | :-- | :-- |
| EI-01 | baseline | D2 (birth hash unchanged) | S-EI-001, S-CM-001 (measured); MIG-001[I2] (model) |
| EI-02 | baseline | D2 (local apply derives id) | S-EI-002, S-EI-018 (measured) |
| EI-03 | baseline | D8 (legacy same-ID add rule), D6 (restore is a new op) | S-EI-003 (measured); `S-EI-004[legacy-replace fixed-index]` (model); decision **ED-12** |
| EI-04 | baseline | D5 (proposed per-key supersession) | S-EI-007 (measured E4; model I2-imm-key S) |
| EI-05 | baseline | D9 (F1 precondition) | S-EI-004 (measured, F1 confirmed); `ORACLE-EI-001`, `[legacy-replace fixed-index]` (model) |
| EI-06 | baseline | Implementation status 1, 4 (new ops; facade surfaces) | S-EI-018 (measured); decision **ED-13** |
| EI-07 | baseline | D12 | S-EI-013, S-EI-019 (measured); S-EI-013 (model, all S) |
| EI-08 | baseline | D11 | S-EI-012 (model); S-EI-017 (measured, F3) |
| EI-09 | candidate-invariant | D1 | S-EI-005 (measured; model I2 S), S-EI-014 PART-2 (model I2 S); S-EI-010 fork **ED-3** |
| EI-10 | candidate-invariant | D2 (never rewrite creation iotas; legacy ids valid) | MIG-001[I2] 8/8 (model over frozen fixtures); S-CM-001 (measured) |
| EI-11 | candidate-invariant | D9, D4 | S-EI-011, S-EI-016 (model, index check after every fold); `ORACLE-EI-002` (model) |
| EI-12 | candidate-invariant | D8 | S-EI-009, S-EI-016 (model I2 S) |
| EI-13 | candidate-invariant | D3 | S-EI-006 (model I2 S) |
| EI-14 | candidate-invariant | D10 | S-EI-015 (measured; model I2 S); `S-EI-015[I3-nsless-key]` (model V) |
| EI-15 | decision-question | D2/D4 recommend I2-imm | Options table; decision **ED-1** |
| EI-16 | decision-question | D1 (assertion instance) | S-EI-005, S-EI-006 (model); decision **ED-1** |
| EI-17 | decision-question | D4 (immutable, proposed) | S-EI-010, S-EI-011, S-EI-012 (model); decision **ED-2** |
| EI-18 | decision-question | D5 | S-EI-007, S-EI-008 (model); decisions **ED-4, ED-5, ED-6** |
| EI-19 | decision-question | D6, D7 | S-EI-009, S-EI-014 (model); decisions **ED-7, ED-8, ED-9** |
| EI-20 | decision-question | D12 | S-EI-013 (measured + model); decision **ED-11** (with lifecycle OD-3) |

**Coverage (measured by script, 2026-10-25):** 20 of 20 EI IDs in grounding.md appear in this
table, each with a clause and with evidence or an ED decision. Output: `EI ids in grounding: 20; in ADR table: 20; missing: []; extra: []`.

```sh
# from the plan bundle
python3 - <<'EOF'
import re
g=set(re.findall(r'^\| (EI-\d{2}) \|', open('design/grounding.md').read(), re.M))
t=open('design/edge-identity-adr.md').read().split('## Requirement traceability')[1]
rows=re.findall(r'^\| (EI-\d{2}) \| [^|]+\| ([^|]+)\| ([^|]+)\|', t, re.M)
ids=[r[0] for r in rows]
assert len(ids)==len(set(ids)) and all(r[1].strip() and r[2].strip() for r in rows)
print(f"EI ids in grounding: {len(g)}; in ADR table: {len(ids)}; missing: {sorted(g-set(ids))}; extra: {sorted(set(ids)-g)}")
assert set(ids)==g
EOF
```

## Evidence

| Claim | Source | Quote / result |
| :-- | :-- | :-- |
| Same-scenario matrix and tallies | [evidence/edge-identity.md](https://github.com/dixson3/pim/blob/main/docs/plans/plan-006-james-dixson-f3ddb6/evidence/edge-identity.md) §5; re-run for this ADR | `MATRIX S-EI-005 \| S S S S V V`; `TALLY I2-imm-key satisfies=11 expected-violation=1 not-applicable=1` (model, re-verified) |
| Which V's are requirement violations | evidence/edge-identity.md §5 | "Candidate-invariant violations: I3 on EI-09/EI-16 … I3 on EI-10 … and I3-nsless on EI-14. Every other V is a DQ property" (model) |
| Legacy ids under I3 | run output `MIG-001[I3]` | "0/8 legacy EdgeIds equal their relation key; legacy ids need an alias table or a second identity scheme" (model) |
| Legacy ids under I2 | run output `MIG-001[I2]` | "8 frozen EdgeAdd birth ids re-derived by pim_core (legacy 7 + baseline 1); identity = stored birth id for all 8" (model over frozen fixtures) |
| I2-mut makes F1 locally reachable | run output `ORACLE-EI-002` | "after ra@6 [work] EdgeRetarget { id: "8a06c15bb9d4", to: "B" }: EI-11 STALE incoming index {"A": {"8a06c15bb9d4"}, "B": {"8a06c15bb9d4"}}" (model) |
| F1 is real on production | [evidence/baseline.md](https://github.com/dixson3/pim/blob/main/docs/plans/plan-006-james-dixson-f3ddb6/evidence/baseline.md) §8 F1 | "`Projection::insert_edge` … never removes the entry from `edges_in[old_to]`" (measured) |
| Repair restores order independence | evidence/edge-identity.md §6 | "`S-EI-004[legacy-replace fixed-index]` … both orders `inn(K1)={}`, K1 unblocked, 0 faults, converge" (model) |
| CIT-TY under mutable type | run output `S-EI-012[I2-mut-key]` | "C cited bba16f49f316 as `relates`; after retype it resolves as Some("blocks")" (model) |
| REPL-2 under mutable endpoints | run output `S-EI-010[I2-mut-key]` | "replicas retargeted e to A2 and A3 concurrently; live targets {"A3"}" (model) |
| Per-key keeps both edits | run output `S-EI-007[I2-imm-key]` | "2 orderings converge; final ["{\"p\":1,\"q\":2}"]" (model) |
| Nested siblings lost everywhere | run output `S-EI-008[I2-imm-key]`; evidence §8 | "PROFILE nested-siblings-both-kept=N" (model) |
| Restore/participation keep id | run output `S-EI-014[I2-imm-key]` | "PROFILE remove+restore: same-id=Y still-excluded=Y" (model) |
| Old readers refuse new ops store-wide | [evidence/compatibility-baseline.md](https://github.com/dixson3/pim/blob/main/docs/plans/plan-006-james-dixson-f3ddb6/evidence/compatibility-baseline.md) §7 | "An old reader **refuses** an unknown op variant … the refusal covers the whole store" (measured) |
| Operator preference is not a decision | [references/decision-authority.md](https://github.com/dixson3/pim/blob/main/docs/plans/plan-006-james-dixson-f3ddb6/references/decision-authority.md) line 15 | "The issue records a preference for stable edge-instance identity. It is not a decision" (source) |
| Stable identity is ADR 0004 option B | `docs/adr/0004-first-class-edges.md:92`, `:95-98` | "B: Stable edge-instance identity … Keep endpoints/type immutable unless separately decided"; "leaning toward B" (source) |
