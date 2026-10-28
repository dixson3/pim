---
type: Decision
okf_spec: OKF-PLAN
status: proposed
description: 'Operator decision package for #24: what was measured (shipped vs model), C vs L per family, the AD-8 incompatibility of L, survivor-policy comparison, accounting of every cell, limitations and the decisions requested.'
---
# Decision package — #24 node deletion (proposed)

> **Subsequent operator reconciliation, 2026-10-28 UTC:** [Accepted decisions](operator-decisions.md) record acceptance of REC-01–REC-12 and INT-01/INT-02, with AD-8a rejected. Pending-choice language and conditional headlines below are retained as historical evidence. D4 restore rollout remains with #34; D5 app-specific policies remain explicitly assigned to #7/#29; production preview/apply enforcement is #35. No measured result changed and no implementation is authorized.

This package accompanies `design/deletion-adr.md` (proposed) and `design/impact-preview.md`
(proposed at delivery). At delivery it asked for decisions and recorded none; the subsequent scoped operator record linked above now supplies those decisions. The headline totals, the per-family table, the
shipped cell totals and the schedule counts are checked against `evidence/comparison.json` by
`probes/validate_package.py --section report`; other figures were cross-checked manually against
`evidence/*.json`.

## 1. Decisions requested of the operator

| # | Question | Recommendation | Default if unanswered |
| :-- | :-- | :-- | :-- |
| D1 | Accept the ADR's direction (candidate C semantics, REC-01–REC-12)? | accept | stays proposed; no implementation |
| D2 | Confirm **INT-01**: removals emitted by a previewed deletion operation, enumerated by birth identity and journaled per edge under the operation name, are "explicit, named, journaled" in AD-8's sense. | confirm | C's AD-8 compatibility stays conditional. If rejected, C fails OB-02 in 29 scenarios and **no modelled candidate satisfies the full frozen oracle**. The AD-8-strict packaging C0 (explicit removals first) is the candidate fallback, but it is supplemental and imperfect: 245 binding pass, 2 fail, 18 not-run, 1 measurement fail, and its combined-batch preview is untested |
| D3 | Accept amendment **AD-8a** (tombstone counts as removal of all incident edges), which L needs? | **do not accept** | L remains incompatible |
| D4 | Ship deletion irreversible first, or with cause-scoped restore? | irreversible first; restore later if needed | — |
| D5 | Which apps get a cancel state and/or a declared cascade rule? | none by default; per-app later | retain-all only |
| D6 | Confirm **INT-02**: a child released only because its (deleted) parent lost its own blockers takes the parent's root mechanism (named removal or completion), even across namespaces. | confirm (the same semantics shipped parent propagation has for completion) | parent-propagated releases stay interpretation-dependent; 0 frozen passes depend on it |

## 2. What was measured, by layer

| Layer | What | Result |
| :-- | :-- | :-- |
| **shipped** (pinned `30052b3`, disposable export, sandboxed) | 4 calibration selections (29 existing tests), EXP-001 scratch probe (3), 13 plan-009 probes | 45 passed, 0 failed. 36 oracle cells mapped: 25 pass, 8 fail, 2 unsupported, 1 not-run (the 8 failures are the tombstone-satisfaction release mechanism or unnamed removals). #14, #15, #16 and tombstone-satisfaction reproduced, not fixed. |
| **model** (bundle-local, not shipped) | 54 frozen scenarios × candidate C and candidate L; 275 assertions each (265 binding, 10 non-binding measurements) | C: 265/265 binding pass. L: 230/265; 35 failures = OB-02 ×34 + OB-09 ×1. 0 inconclusive, 0 unsupported, 0 not-run. |
| **control** | 6 model controls + 3 shipped controls | all detected (never counted as coverage) |
| concurrency (model) | 9 replica scenarios per candidate; 2 writers + duplicate delivery | C 1620 schedules (6 enumerated, 3 sampled at 240), L 84 (all enumerated); all converged; cold rebuild equal; 0 replay effects, 0 reference resolutions |
| preview (model) | 9 setups × 2 candidates + 5 F13 scenarios | deterministic, predicted = applied; stale-snapshot / stale-authority refusals; no disclosure |
| supplemental (altered setups, never frozen coverage) | C0: explicit standalone removals inserted before each delete; deletion refuses while live blocking edges remain | 245 binding pass, 2 fail, 18 not-run (preview-apply scenarios); 1 measurement fail (PM-06) |
| supplemental PR-1 regressions | 22 cases (18 regressions, 2 counterexamples, 2 documented limitations) replaying parent-review counterexamples plus fresh-review follow-ups: retry authority, restart recovery and superseded operations, cross-namespace parent propagation, dangling repair, token-bound preview and partial mode | 22/22 reproduce their recorded expectations (`evidence/pr1-regressions.json`) |
| amendments | — | none run; AD-8a is text only |

A model pass is **not shipped** behaviour. The shipped layer is a calibration subset and the status
quo, not a candidate.

## 3. Candidate C vs candidate L per family (binding assertions)

| Family | Scenarios executed (each) | C pass | L pass | L failed obligations |
| :-- | --: | :-- | :-- | :-- |
| F01 target state | 4 | 23/23 | 21/23 | OB-02 |
| F02 incident direction | 4 | 24/24 | 21/24 | OB-02 |
| F03 edge types | 2 | 13/13 | 12/13 | OB-02 |
| F04 parallel / self-loop | 3 | 14/14 | 12/14 | OB-02 |
| F05 topology | 4 | 21/21 | 17/21 | OB-02 |
| F06 cycles | 3 | 17/17 | 16/17 | OB-02 |
| F07 identity | 3 | 12/12 | 10/12 | OB-02 |
| F08 cross-namespace | 4 | 17/17 | 13/17 | OB-02 |
| F09 refs / replay | 1 | 6/6 | 5/6 | OB-02 |
| F10 non-task memory | 3 | 14/14 | 12/14 | OB-02 |
| F11 concurrency | 7 | 36/36 | 28/36 | OB-02, OB-09 |
| F12 restore | 5 | 21/21 | 17/21 | OB-02 |
| F13 preview | 5 | 21/21 | 20/21 | OB-02 |
| F14 survivors / walk | 6 | 26/26 | 26/26 | — |

Headline: C 265/265, L 230/265. INT-01-dependent passes: 29 — C's OB-02 release assertions in 29
scenarios hold only under INT-01 (counted when any observed release was emitted by a deletion
operation, including mixed cases).

Every mandatory family has at least one executed case for each candidate (F11: 7 ≥ 6).
L passes every other obligation: convergence, identity, non-disclosure, no fabricated completion,
restore without resurrection. Its single defect is the mechanism: dependents are released by a
derived endpoint tombstone, with no edge record.

**Hybrid:** none was frozen. The only variant run is the supplemental C0 (AD-8-strict packaging of
C without INT-01); no mixture with L was evaluated, since L's failures are its defining mechanism.

## 4. Trade-offs that remain real

- C writes more (mean 3.13, max 4 records per deletion vs 1) and needs write authority in every
  foreign namespace owning a removed blocking edge; strict mode refuses otherwise.
- For dependency, blocker and children roles, C leaves late, unauthorized or invisible incident
  edges **blocking**; `dangling` reports those within the reader's scope. A person or app must remove
  them explicitly. Parent-role edges have the propagation exception below and are not included in
  `dangling`. L releases through endpoint tombstones — the AD-8 violation.
- L changes readiness in foreign namespaces from the tombstone itself, with no write there (PM-03).
  C never does so from a tombstone alone. It can do so through parent-role propagation: a child in
  another namespace becomes ready when its deleted parent's own blocking edges are removed by name
  (INT-02, PR1-2a). This is the same propagation that completion has in shipped readiness.
- L's read path costs 3 lookups per edge test vs 1 for C (model lookup counts, not wall time).
- L's restore is simpler but revives late edges added while deleted; C's restore is cause-scoped.

## 5. Survivor alternatives (none automatic)

| Alternative | Authorization | Measured outcome (chain split, C and L identical) |
| :-- | :-- | :-- |
| Retain all surviving components | none (default) | no status change; frontier `X`, `Y` |
| Operator-selected component cancellation | operator | refused without authorization; with it `W`, `X` → canceled; `W` stays blocked by `X` — canceled is not completed |
| App-specific cascade | app declaration + operator | refused where undeclared (shipped `issue` app) or unauthorized; declared: direct dependent `X` → canceled |
| Explicit replacement synchronization | operator with explicit node and order | refused without an explicit order (nothing inferred); with it a new open node `S1` and edges `X → S1 → Y` |

No policy completed any work (0 completions across all survivor runs). Cancel states and cascades
were tested on modelled app extensions (`issue-cancel`, `issue-cascade`), not shipped apps.

## 6. Distinctions preserved

- **No constraint is not completion.** OB-01 is asserted in every scenario; no deletion, restore or
  survivor step fabricated a completion in any C or L run.
- **Exclusion is not deletion.** Excluded unfinished work keeps blocking (S-F01-03/04, both
  candidates); deleting it releases dependents only by named removal under C.
- **Tombstone is not purge.** History, birth identities and removal names remain followable (#26).
- **Shipped vs proposed.** Restore, edge-payload update, named removal, deletion operation,
  preview, cancellation and multi-namespace apply are **not shipped** at `30052b3`.

## 7. Accounting

- Frozen oracle: 54 scenarios, 275 assertions, 6 controls; 214 trace rows (114 included, 73 not
  applicable, 26 deferred, 1 partial) covering every #24 question, RQ-1/AD-1–AD-8, ID-1, R-01–R-36,
  all 128 plan-007 consumer contracts, NB-1–NB-6 and handoff items; 19 pinned inputs re-verified.
- Shipped cells: 25 pass, 8 fail, 2 unsupported (restore; multi-namespace deletion), 1 not-run
  (effect counter does not exist in the shipped layer). No unsupported or not-run cell is counted as
  a pass anywhere.
- Supplemental results exist: the C0 variant on altered setups (`cascade.json` → `supplemental`)
  and 22 PR-1 supplemental cases (`evidence/pr1-regressions.json`). **None counts toward frozen
  coverage**; amendments counted toward the frozen oracle: 0.

## 8. Limits

- `run.sh --verify-recorded` reruns the shipped smoke (B-01) only when the disposable export is warm;
  on a cold cache it reports the shipped smoke as NOT-RUN and relies on the model smoke plus recorded
  evidence (`--require-shipped-smoke` makes that a failure).
- Retry concurrent with a restore on another replica (PR1-1j, documented limitation): the retry still
  removes the edge under the old operation name. After the merge the node is live and the dependent
  is released, and neither restore nor retry can undo that. AD-8 is formally met. No fix is proposed.
- Bounded schedules (two writers, ≤ 6 records enumerated, else 240 seeded orders): representative
  pairs, not a convergence proof. Uncovered combinations are listed in
  `evidence/merge-history.json` → `coverage.not_covered` and `capture/coverage.json` →
  `excluded_combinations`.
- Authority is a per-actor namespace model; no ACL or encryption claim (plan-003).
- Costs are record/lookup counts, not performance.
- Isolation relies on macOS `sandbox-exec` (`evidence/isolation.md`); without it the invariants are
  reported as not enforced.
- The independent review of this package is recorded in `evidence/independent-review.md`.

## 9. Handoffs

#25 walk ownership, #8 synchronization/gates, #26 retention/purge, #27 record formats, #28 edge
instances and #14 index repair, #29 conformance (stays open), #30 emulator, #15/#16 defects: see the
ADR's *Interfaces and handoffs*. #7 receives this design contribution and stays open.
