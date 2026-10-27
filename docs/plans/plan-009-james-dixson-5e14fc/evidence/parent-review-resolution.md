---
type: Review
okf_spec: OKF-PLAN
description: 'Dispositions of parent review PR-1 (reviewed 0c97c17): four model corrections, two documentation corrections, 16 supplemental regression cases, frozen counts unchanged; fresh independent verification recorded.'
---
# Parent review PR-1 — resolution record

The parent report and its reproductions are preserved on the primary checkout at commit `b2abc95`:
`evidence/parent-review.md` and `evidence/parent-review-reproductions.json`. They are not copied
here; read them with `git show b2abc95:docs/plans/plan-009-james-dixson-5e14fc/evidence/parent-review.md`.
Earlier reviews (`evidence/independent-review.md`) remain historical evidence and are unchanged.

**Scope of this correction.** The design/probe deliverable only. No production code, no frozen
input (`capture/*` hashes unchanged since `2c695f1`), no new accepted policy. INT-01, INT-02 and AD-8a
remain **unaccepted**. Every new case is **supplemental**: altered setups or constructed cases, with
their provenance, never counted toward frozen coverage.

## Frozen accounting (unchanged)

| Quantity | Before PR-1 (`0c97c17`) | After (`443e2c5`) |
| :-- | :-- | :-- |
| Frozen assertions per candidate | 275 = 265 binding + 10 measurement | same |
| C | 265/265 binding, 10/10 measurement | same — every one of the 275 per-assertion outcomes is identical |
| L | 230 pass / 35 fail binding, 10/10 measurement | same — every outcome identical |
| INT-01-dependent C passes | 29 | 29 |
| INT-02-dependent frozen passes (new disclosure) | — | 0 (C) / 0 (L); 0 INT-02 releases on every transition of every frozen run |
| C0 supplemental | 245 / 2 / 18 not-run; 1 measurement fail | same |
| Model controls / shipped controls | 6/6, 3/3 detected | same |
| Bounded schedules | 1704, all converged | same |
| Shipped baseline | 45 tests; cells 25 / 8 / 2 / 1 | same |
| PR-1 supplemental regressions | — | **20/20** hold (`evidence/pr1-regressions.json`) |
| Validator / unit tests | 5753 checks / 27 tests | **5808 checks / 29 tests** |

## Dispositions

| # | Sev. | Disposition | Evidence |
| :-- | :-- | :-- | :-- |
| 1 | high | **Model corrected; guarantee retained and tested.** `_run_phases` re-derives remaining phases from the journal on every call. The deletion's edge manifest is recorded in its tombstone record, so retry never sweeps late edges. Write authority is re-checked for **each phase at mutation time**. Unauthorized work is reported as unresolved (`partial`, `unresolved_effects: true`) and never as `applied`/`noop`. `retry` reconstructs the operation from replayed records, so restart recovery no longer depends on in-memory `self.ops` (removed). | PR1-1a: revoked retry → `partial`, nothing written to `a`, `e1` live, X blocked. PR1-1b: partial-then-retry → `partial`, unresolved. PR1-1c: completes after a grant, by named removal. PR1-1d: a fresh replica resumes → `applied`. PR1-1e: a fresh replica without authority → `partial`. PR1-1f: late edge not swept. Frozen `S-F11-05`/`S-F08-04` unchanged. |
| 2 | medium | **Silent allowance removed; interpretation exposed.** The evaluator no longer adds `propagated` to any allowed set. Allowed mechanisms are exactly the frozen vocabulary. A parent-role release is traced causally to the parent's own lost blockers and takes their root mechanism, marked `via: parent-propagation` and `interpretation: INT-02` (proposed, unaccepted). Otherwise it is `propagated-unresolved`, which is never allowed. No frozen result depends on INT-02 (0/0). The altered S-F02-03 counterexample is preserved as **supplemental PR1-2a**. Blanket claims were corrected: ADR REC-04 (roles), the parent row, the Consequences row, and decision-package §4. C *can* change readiness in another namespace without a write there, by parent propagation of an authorized named removal. A dangling parent-role edge does not block (PR1-2b). AD-8 was not redefined; INT-02 is a decision request (D6). | PR1-2a: K ready, `e1` live, only `b` written, mechanism `named-edge-removal` via parent-propagation, passes the frozen-vocabulary check only under INT-02. PR1-2b. `comparison.json` → `int02_dependent_frozen_passes`. |
| 3 | medium | **Supported narrowly in the C model and tested.** `repair_dangling(edge, name)` is a named removal of a stored-live edge with a tombstoned endpoint. It is allowed even though its owner node is tombstoned, requires write authority over the owner namespace, and writes `reason: dangling-repair`. Generic `remove_edge` still refuses on a tombstoned owner. The ADR states that outgoing blocker-role repair needs this operation. | PR1-3a: generic remove refused, repair applied, X released by named removal. PR1-3b: without authority, refused and X stays blocked. |
| 4 | medium | **Implemented in the model and tested supplementally; tested and untested parts distinguished.** `preview(node, mode)` records the mode. Previews are registered at issue. `apply_preview` refuses unknown tokens and any preview not byte-identical to the issued one, then acts only on the issued node and mode. Docs state that this binding is a replica-side registry, not a cryptographic design, and is supplemental evidence; frozen F13 covers strict mode and staleness only. No claim of a shipped vulnerability (shipped pim has no preview API). | PR1-4a: edited node → refused, neither A nor B deleted. PR1-4b: edited mode refused. PR1-4c: forged token refused. PR1-4d: partial preview predicts `partial`, apply → `partial`. PR1-4e: strict → refused/refused. PR1-4f: documented limitation (restricted reader's preview predicts `applied` with `unknown_namespaces: true`; apply → `partial`, no disclosure). |
| 5 | medium | **Corrected.** ADR Context now says shipped pim has no operation-named / cause-bearing edge-removal record, and that `EdgeRemove{id}` does identify the edge by its birth-derived `EdgeId`. REC-12 cites `model.rs` `Op::EdgeRemove { id: EdgeId }`, `EdgeId` as the hash of the creating iota, `store.rs` `build_iota`, and `dag.rs` journaling `EdgeRemove { id }`; the missing piece is the cause. The `comparison.json` REC-12 text and the C contract's `unsupported_in_shipped` were corrected the same way. | `design/deletion-adr.md` Context, REC-12; `evidence/cascade.json` → `contract` |
| 6 | low | **Corrected.** "No altered-setup or supplemental run exists" now reads: supplemental results exist (C0, PR-1 regressions) and none counts toward frozen coverage. | `design/decision-package.md` §7 |

## Checks run by the main session (worktree, `443e2c5`)

| Command (from checkout root; `B` = bundle) | Exit | Key line |
| :-- | :-- | :-- |
| `bash B/probes/run.sh` (full, staged, sandboxed) | 0 | `shipped aggregate rc=0 model rc=0 comparison rc=0`; `verify-recorded: 110 ok/notes, 0 failures` |
| `uv run --no-project B/probes/validate_package.py --section all` | 0 | `5808 checks, 0 failures` |
| `uv run --no-project python -m unittest discover -s B/probes -p 'test_*.py'` | 0 | `Ran 29 tests … OK` |
| `uv run --no-project B/probes/model/pr1_regressions.py --bundle B --out /tmp/x` | 0 | 20 × `ok` |
| frozen C/L outcome diff against the first candidate run `fe4f533` | 0 | identical |
| `git diff 30052b3 HEAD -- crates Cargo.toml Cargo.lock apps` / `git diff 2c695f1 HEAD -- B/capture` | 0 | empty / empty |

## Remaining limitations

- All corrections are **model** behaviour; nothing is shipped.
- Restart recovery is modelled from replayed records in memory. It was not measured against SQLite or git journals.
- Token integrity is a registry model. Partial-mode preview under restricted visibility cannot predict foreign effects (PR1-4f).
- INT-01 and INT-02 need operator decisions. AD-8a stays recommended against.
- The bounded-schedule limits in `evidence/merge-history.json` still apply. PR-1 cases are single-replica or interleaving-specific, not schedule-enumerated.

## Fresh independent verification

### Review A — fresh agent `53f2fc49-9f6c-42e`, read-only, reviewed `0c97c17..320c907` (verbatim)

#### Verdict — REJECT

This is a narrow rejection. All six PR-1 findings are fixed in code, evidence and docs, and every binding constraint holds. Frozen C/L per-assertion outcomes are byte-identical to fe4f533: hash 8da9e2b340 for C and 71816fe83a for L at fe4f533, 0c97c17 and 320c907. Tallies are 275 = 265 + 10; C 265/265; L 230/35; INT-01-dependent 29; C0 245/2/18. INT-02 is 0/0, and I confirmed it independently by scanning every transition of every frozen scenario: no parent-propagation release and no `propagated-unresolved`/`other` release. The capture, production and mechanical checks are listed under Commands run.

The rejection is for one problem the fix itself introduced (N1). Retry now rebuilds the operation from the journal, but nothing checks that the operation was later reversed. So `retry` of a deletion that completed and was then restored **deletes the restored node again** and re-removes its restored edge under the cancelled operation's name. That edge removal releases the dependent X. At 0c97c17 the same retry was a no-op. This is an unrequested deletion, and the PR-1 regressions do not cover it. It should be fixed with one supplemental regression before parent acceptance. Everything else can be approved.

#### PR-1 counterexample replay

| finding | old result (JSON) | new result (320c907) | resolved? |
| :-- | :-- | :-- | :-- |
| Revoked retry (S-F11-05) | `applied`, wrote `a`, e1 removed | `partial`, `records:0`, `unresolved_effects:true`, e1 live | yes |
| Partial retry (S-F08-04) | `applied`, `noop:true`, e1 live | `partial`, `unresolved_effects:true`, e1 live | yes |
| Cold-replica retry | `refused` "unknown operation" | `applied`, wrote `a`, 2 records; with no authority → `partial` (PR1-1e) | yes |
| Late parent readiness (S-F02-03, late K→P) | K ready, dangling [K] | unchanged (K ready, dangling [K]); now documented as a parent-role exception (REC-04, PR1-2b) | disclosed, not changed |
| Altered S-F02-03, cross-namespace parent | released as `propagated` (silently allowed), 8/8 pass | released as `named-edge-removal`, origin `deletion-op`, `via: parent-propagation`, `interpretation: INT-02`; 8/8 pass; e1 live | yes: disclosed and unaccepted |
| Late outgoing `supports` repair | `remove_edge` → refused | `remove_edge` still refused; `repair_dangling` → applied (`reason: dangling-repair`), X ready, dangling [] | yes |
| Token-edited preview apply | `applied`, B deleted | `refused` "preview does not match the issued token"; neither A nor B deleted | yes |

#### Disposition verification

| # | status | evidence |
| :-- | :-- | :-- |
| 1 | true, with regression N1 | `pimmodel.py` `_run_phases` checks `can_write` on every phase on every call. `complete` is computed from journal state, so pending or unauthorized work reports `partial`. `self.ops` is removed. `find_op` rebuilds the operation from the tombstone record. Edge cases I tried: home revoked after the home phase → only `a` written (correct); revoke then retry → `partial`. There is no `grant` API, so "authority partially restored" could only be exercised through the PR1-1c path. N1 and N2 still hold. |
| 2 | true | `run_model.py` uses the frozen allowed set with no `| {"propagated"}`. Parent releases are traced causally (`ALLOWED_ROOTS`); otherwise they become `propagated-unresolved`, which is never allowed. `comparison.json` has `int02_dependent_frozen_passes {cascade:0, liveness:0}` and INT-02 is `proposed-unaccepted`. One caveat: that count covers only `release_mechanisms` observations (N4), though my all-transition scan also found 0. |
| 3 | true, with scope caveat N3 | `repair_dangling` refuses a non-dangling edge, an already-removed edge, and an edge without owner authority (all measured). |
| 4 | true | Previews are registered at issue; edited node, edited mode and forged token are all refused. With a valid token, a snapshot change → `stale-snapshot`, an authority change → `stale-authority`, and reuse → `stale-snapshot`. `impact-preview.md` marks the registry as a model mechanism and as supplemental evidence, and limitation 4f is disclosed. |
| 5 | true | ADR Context and REC-12 now say `EdgeRemove{id}` carries the birth-derived `EdgeId` and lacks a cause. `cascade.json` contract `unsupported_in_shipped` is corrected. |
| 6 | true | `decision-package.md:116`: "Supplemental results exist…" and none counts toward frozen coverage. |
| Blanket claims | corrected | grep finds no "no named edge removal", "neither birth", "no supplemental run exists", or "all unremoved edges keep blocking". "C never" now reads "never from a tombstone alone", plus the INT-02 propagation case (`decision-package.md:80`, ADR table row). |
| Tested vs proposed | honest | REC-05 and REC-09 cite PR1 cases as supplemental; F13 is described as strict-mode and staleness coverage only; ADR status is proposed; INT-01, INT-02 and AD-8a are unaccepted. |

#### New concerns

| ID | severity | basis | concern | recommended resolution |
| :-- | :-- | :-- | :-- | :-- |
| N1 | high | measured. `/tmp/pr1rev/attack4.py`; `pimmodel.py` `find_op`/`_remaining`/`_run_phases` | `delete D del1` (complete) → `restore D del1` (e1 restored) → `retry del1` re-tombstones D, removes e1 under cause `del1` and releases X. It writes `b` and `a` and returns `partial` with `unresolved_effects:false`, which is also a misreport. At 0c97c17 the same sequence was a no-op. Variant: delete interrupted → restore → retry also re-deletes the live node. Retry does not check that the op's tombstone is the node's current tombstone. | Retry should refuse or no-op when a `node_restore` for the op (or a later tombstone) follows the op's tombstone. Add a supplemental PR1 regression for retry after restore. |
| N2 | medium | measured (also at 0c97c17) | delete del1 (interrupted) → restore del1 → delete del2 (interrupted) → `retry del1` finishes del2's pending phase and journals the e1 removal under cause `del1`. `retry del2` then reports `applied`/noop, and `restore D del2` cannot restore e1. The journaled operation name is wrong, which matters for AD-8 (journaled named removal) and for cause-scoped restore. | Same guard as N1: only the active tombstone's op may be resumed. Test this case too. |
| N3 | low | measured. `attack3.py`; `pimmodel.py` `repair_dangling` | `repair_dangling` removes a retained lineage edge (`discovered-from`) whose owner is tombstoned. The ADR scopes it to blocking roles and REC-07 says lineage edges are retained. | Restrict it to blocking roles (`pol.roles.get(type)`), or document the broader scope. |
| N4 | low | inferred. `build_comparison.py` int02 counter | `int02_dependent_frozen_passes` counts only results whose observed value has `releases`. A readiness-only assertion that depended on parent propagation would not be counted. My scan of all transitions found 0, so today's value is correct. | Count INT-02 from all transitions, or state the narrower method. |
| N5 | low | measured. `attack.py` case A | `delete(..., interrupt_after_phase=0)` returns `partial` with `pending_phases:2` but writes nothing. Retry then refuses with "unknown operation", so the op cannot be resumed. | Report it as `not-started`/`refused`, or journal an operation-start record. |

#### Commands run

| command | exit | key line |
| :-- | :-- | :-- |
| `replay.py` (all 7 PR-1 reproductions; same bundle path, worktree code) | 0 | table above |
| `int02scan.py` (all frozen scenarios, all transitions, C and L) | 0 | INT-02 releases: [], unresolved/other: 0 |
| `attack.py` / `attack2.py` / `attack3.py` / `attack4.py` (+ `old_attack4.py` against the 0c97c17 model) | 0 | N1–N5; old model gives `noop:true`, `D tomb False` |
| outcome hash compare of cascade/liveness at fe4f533, 0c97c17, 320c907 | 0 | identical: 8da9e2b340 / 71816fe83a |
| `git diff 2c695f1 320c907 -- B/capture` ; `git diff 30052b3 320c907 -- crates Cargo.toml Cargo.lock apps` | 0 | empty / empty |
| `bash B/probes/run.sh --verify-recorded --require-shipped-smoke` (worktree) | 0 | `verify-recorded: 110 ok/notes, 0 failures` |
| `uv run --no-project B/probes/validate_package.py --section all` | 0 | `5800 checks, 0 failures` |
| `uv run --no-project python -B -m unittest discover -s B/probes -p 'test_*.py'` | 0 | `Ran 29 tests … OK` |
| `PLAN009_CACHE=/tmp/pr1rev/cache bash B/probes/run.sh` (fresh `/tmp/pr1rev/clone` @320c907) | 0 | `baseline: … passed=45 failed=0 … problems=0`; `shipped aggregate rc=0 model rc=0 comparison rc=0`; `110 ok/notes, 0 failures` |
| `run.sh --verify-recorded --require-shipped-smoke` (clone, after full run) | 0 | `110 ok/notes, 0 failures`; cascade, liveness and pr1-regressions identical to committed; other diffs are only timestamps, `bundle_head`, timings and log hashes |
| `git status --short` (worktree, after all runs) | 0 | clean |

Full mode used a copy-on-write copy of `~/.cache/pim-plan009` under `/tmp/pr1rev/cache`. The worktree-side verify used the default `~/.cache` smoke cache, which is outside the repository.

### Review A — dispositions (fixed in `692ff50`, evidence `443e2c5`)

| ID | Sev. | Disposition | Evidence |
| :-- | :-- | :-- | :-- |
| N1 | high | **resolved** — `find_op` returns the operation as active only when its tombstone is the node's current winning tombstone/restore record; `retry` of a superseded operation is refused and writes nothing | supplemental PR1-1g: delete → restore → retry → `refused`, D live, `e1` live, 0 records |
| N2 | medium | **resolved** — same guard; the active operation completes under its own name | PR1-1h: `retry del1` → `refused`; `retry del2` → `applied`; `e1` causes `[del2]` |
| N3 | low | **resolved** — `repair_dangling` is limited to blocking-role edges; ADR REC-04 states the scope | PR1-3c: lineage `e3` → `refused`, stays live |
| N4 | low | **resolved** — `comparison.json` → `int02_releases_all_transitions` counts INT-02 over every transition of every frozen run (C 0, L 0) | `run_model.py` per-run `int02_releases_all_transitions` |
| N5 | low | **resolved** — interruption before the first phase returns `not-started` with nothing journaled; retry correctly has nothing to resume | PR1-1i |
