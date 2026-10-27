---
type: Evidence
okf_spec: OKF-PLAN
description: 'Parent review requests changes at 0c97c17: retry authority blocker and five model/report fidelity gaps; frozen accounting verified, landing withheld.'
---
# Parent delivery review — PR-1

Reviewed execution commit: `0c97c17f15b101399fbf8907ca38462a9b99fe35`. Independent reviewer: `afeb03b3-2d1f-4dd`. Report below preserved verbatim. Reproduction commands and outputs are in `evidence/parent-review-reproductions.json` (bundle-root path).

Main session independently ran package validation (5,753 checks), 27 unit tests, recorded verification with required shipped smoke (106 checks/notes), both audits, fresh fingerprint and bundle-only scope checks: all passed. These mechanical passes do not discharge the semantic findings. Main also inspected retry/_run_phases and confirmed the absence of authority checks in the pending-phase loop. No landing or publication authorized. Separate landing dry-run blocker: untracked .archify review UI assets, left untouched.

## Verdict: request changes to the delivery package

The frozen tallies are defensible, but several broader model/report claims are not. These findings concern **design/probe fidelity**, not a requirement to implement production deletion or accept a proposal.

I read `evidence/independent-review.md`, inspected the implementations and recorded results, and ran narrowly targeted, in-memory counterexamples with `python -B`. I did **not** run the parent’s mechanical checks, modify files, use `bd`, commit, or land anything.

Paths below are relative to `docs/plans/plan-009-james-dixson-5e14fc/`, except `crates/...`.

### 1. High — retry bypasses mutation-time authority and can misreport unresolved partial deletion as applied

**Implementation:** `probes/model/pimmodel.py:577–610` (`_run_phases`, `retry`).

**Measured reproductions:**

- Start with frozen `S-F11-05`; delete `D` with `interrupt_after_phase=1`. Revoke write access to namespace `a`, then call `retry("del1")`.
  - Result: `outcome: applied`, `namespaces_written: ["a"]`, two records emitted, `e1` removed.
  - Actor’s current write set is only `["b"]`.
- Start with `S-F08-04`; perform its partial deletion, then retry.
  - Result: `outcome: applied`, `records: 0`, `noop: true`, although unauthorized `e1` remains live.
- After the interrupted deletion, create a fresh replica and `observe()` all recorded operations; retry.
  - Result: `refused`, `"unknown operation"`.

`retry` trusts the original phase list without rechecking authority. Unauthorized phases were omitted from that list, so retry also loses the distinction between completed and unresolved work. Operation bookkeeping exists only in `self.ops`; replay does not reconstruct it (`pimmodel.py:418,432–438`).

These contradict mutation-time authority in `capture/contracts.md §1` and the retry/safe-partial presentation in `design/deletion-adr.md:82–92`. The frozen scenario tests uninterrupted **in-memory retry**, not revocation between phases or restart recovery.

**Required disposition:** correct the model or explicitly narrow the claimed guarantees and document these counterexamples separately from frozen coverage.

### 2. Medium — C can change foreign readiness without a foreign write; the evaluator silently permits an extra release category

**Claims:** `design/decision-package.md:74–77`; ADR REC-04 and Consequences.

**Measured counterexample:** Take frozen `S-F02-03`, change only:

- `P` and `Z` to namespace `b`; keep `K` in `a`;
- actor write authority to `["b"]`;
- deletion of `P` to partial mode.

Result:

- Only `e2` (`P→Z`) is removed; only namespace `b` is written.
- Foreign parent edge `e1` (`K→P`) stays live.
- `K` becomes ready.
- The release evaluator returns **pass**, classifying the release as `"propagated"`.
- All eight assertions of this altered scenario pass.

`pimmodel.py:331–335` stops inheriting blockage once the deleted parent has no blockers. This directly refutes “C never” changes foreign readiness without a write there and the blanket claim that unremoved foreign edges keep dependents blocked.

There is also an oracle concession: `run_model.py:82–83` invents `"propagated"`, and `:293–294` adds it to every allowed-mechanism set. The frozen contract defines an exhaustive mechanism vocabulary and allows only completion or named removal. Propagation may be a defensible interpretation when traced to an authorized underlying removal, but it is not documented or verified that way here.

**Bound:** no recorded frozen release uses `"propagated"`; this does **not** invalidate the recorded 265 count. It invalidates the broader inference from that count.

### 3. Medium — promised explicit repair is unavailable for late outgoing blocker edges

**Claim:** ADR REC-04, `design/deletion-adr.md:74–80`, says late edges remain blocking and can be released by a later explicit named removal.

**Implementation:** `pimmodel.py:489–498` refuses removal when the edge’s `from` node is tombstoned.

**Measured reproduction:** In the provenance app, create `D` and `X`, delete `D`, then deliver a late `supports` edge `D→X` using the model’s merged-add path.

- `X` is blocked by `D`; `dangling()` reports `X`.
- With full namespace authority, `remove_edge("late", "repair")` returns `("refused", [])`.

Thus the proposed repair works for incoming dependencies with live owners, but not this outgoing blocker-role case. Restoring the deleted owner first is materially different from the advertised repair, especially with “irreversible first” recommended.

### 4. Medium — preview testing does not exercise the complete advertised binding/mode contract

**Contract:** `design/impact-preview.md:17–18,34,45–65`.

**Implementation:** `pimmodel.py:660–732`.

- `preview()` always simulates strict mode and records `"mode": "strict"`.
- `apply_preview()` always invokes strict mode.
- The returned `token` is never validated by `apply_preview()`.

**Measured reproduction:** Create tasks `A` and `B`; preview deletion of `A`; change only the returned preview’s `operation.node` to `B`, leaving its token untouched; apply it. The model deletes `B` and returns `applied`.

This is not a claim of a shipped security vulnerability. It shows that the model measures snapshot/authority checks on a supplied preview object—not the full stated operation-bound `apply(token)` contract. Partial-mode preview also remains unexercised.

**Required disposition:** distinguish tested behavior from proposed-only behavior, or add supplemental evidence without changing frozen counts.

### 5. Medium — REC-12 incorrectly denies shipped birth identity

`design/deletion-adr.md:115–118` says shipped `EdgeRemove{id}` has neither operation cause nor birth identity. That is false.

Source evidence:

- `crates/pim-core/src/model.rs:132–135`: removal explicitly carries `id: EdgeId`.
- `model.rs:178–193`: `EdgeId` is the hash of the canonical creating iota.
- `crates/pim-core/src/store.rs:385–389`: `EdgeAdd` receives that content-derived ID.
- `crates/pim-app/src/dag.rs:258–263`: shipped removal resolves the selected edge and journals `EdgeRemove { id }`.

The missing feature is the **removal operation name/cause**, not identification of the edge or its birth. The package’s own `probes/aggregate_baseline.py:129–131` correctly explains the shipped assertion failure as inability to satisfy `removed_by: manual-1`.

“No named edge removal” in ADR Context is therefore ambiguous and should become “no operation-named/cause-bearing edge-removal record.” REC-12 needs an actual correction.

### 6. Low — accounting text still denies the supplemental run

`design/decision-package.md:111` says:

> No altered-setup or supplemental run exists…

That contradicts its own C0 sections and `cascade.json.supplemental`. Replace this with the narrower, true statement that **no supplemental results count toward frozen coverage**.

## Accounting and boundaries that hold

Independently counting the stored assertion rows:

- Frozen capture: **54 scenarios, 275 assertions = 265 binding + 10 nonbinding**. The ten are PM-06/PM-07 measurements, not dropped failures.
- C: **265 binding passes + 10 measurement passes**.
- L: **230 binding passes, 35 binding failures + 10 measurement passes**.
- **29** passing C assertions contain deletion-origin removals. The current ADR honestly identifies these as INT-01-dependent and states that rejecting INT-01 leaves no fully passing modelled candidate.
- C0 remains in supplemental results, outside frozen results; its **245/2/18** binding outcomes and measurement failure are disclosed.
- The recorded no-completion, restore-conflict, and bounded convergence evidence should remain described as those particular scenarios—not proof of restart recovery, every readiness role, or every authority transition.

The prior independent reviews resolved important reproducibility issues, but their approval does not resolve the semantic counterexamples above.

## Parent disposition

Request bounded correction within the approved design/probe scope, without changing frozen inputs or counting altered setups as frozen coverage. Correct model behavior where the claimed contract is retained; otherwise explicitly narrow guarantees and preserve counterexamples/unsupported cases. Findings 1–6 require individual dispositions and fresh independent verification before parent acceptance. Prior reviews and this rejection remain historical evidence. INT-01 and AD-8a remain unaccepted.
