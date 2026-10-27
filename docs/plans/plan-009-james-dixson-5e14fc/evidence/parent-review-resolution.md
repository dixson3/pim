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

| Quantity | Before PR-1 (`0c97c17`) | After (`dbc147d`) |
| :-- | :-- | :-- |
| Frozen assertions per candidate | 275 = 265 binding + 10 measurement | same |
| C | 265/265 binding, 10/10 measurement | same — every one of the 275 per-assertion outcomes is identical |
| L | 230 pass / 35 fail binding, 10/10 measurement | same — every outcome identical |
| INT-01-dependent C passes | 29 | 29 |
| INT-02-dependent frozen passes (new disclosure) | — | 0 (C) / 0 (L) |
| C0 supplemental | 245 / 2 / 18 not-run; 1 measurement fail | same |
| Model controls / shipped controls | 6/6, 3/3 detected | same |
| Bounded schedules | 1704, all converged | same |
| Shipped baseline | 45 tests; cells 25 / 8 / 2 / 1 | same |
| PR-1 supplemental regressions | — | **16/16** hold (`evidence/pr1-regressions.json`) |
| Validator / unit tests | 5753 checks / 27 tests | **5800 checks / 29 tests** |

## Dispositions

| # | Sev. | Disposition | Evidence |
| :-- | :-- | :-- | :-- |
| 1 | high | **Model corrected; guarantee retained and tested.** `_run_phases` re-derives remaining phases from the journal on every call. The deletion's edge manifest is recorded in its tombstone record, so retry never sweeps late edges. Write authority is re-checked for **each phase at mutation time**. Unauthorized work is reported as unresolved (`partial`, `unresolved_effects: true`) and never as `applied`/`noop`. `retry` reconstructs the operation from replayed records, so restart recovery no longer depends on in-memory `self.ops` (removed). | PR1-1a: revoked retry → `partial`, nothing written to `a`, `e1` live, X blocked. PR1-1b: partial-then-retry → `partial`, unresolved. PR1-1c: completes after a grant, by named removal. PR1-1d: a fresh replica resumes → `applied`. PR1-1e: a fresh replica without authority → `partial`. PR1-1f: late edge not swept. Frozen `S-F11-05`/`S-F08-04` unchanged. |
| 2 | medium | **Silent allowance removed; interpretation exposed.** The evaluator no longer adds `propagated` to any allowed set. Allowed mechanisms are exactly the frozen vocabulary. A parent-role release is traced causally to the parent's own lost blockers and takes their root mechanism, marked `via: parent-propagation` and `interpretation: INT-02` (proposed, unaccepted). Otherwise it is `propagated-unresolved`, which is never allowed. No frozen result depends on INT-02 (0/0). The altered S-F02-03 counterexample is preserved as **supplemental PR1-2a**. Blanket claims were corrected: ADR REC-04 (roles), the parent row, the Consequences row, and decision-package §4. C *can* change readiness in another namespace without a write there, by parent propagation of an authorized named removal. A dangling parent-role edge does not block (PR1-2b). AD-8 was not redefined; INT-02 is a decision request (D6). | PR1-2a: K ready, `e1` live, only `b` written, mechanism `named-edge-removal` via parent-propagation, passes the frozen-vocabulary check only under INT-02. PR1-2b. `comparison.json` → `int02_dependent_frozen_passes`. |
| 3 | medium | **Supported narrowly in the C model and tested.** `repair_dangling(edge, name)` is a named removal of a stored-live edge with a tombstoned endpoint. It is allowed even though its owner node is tombstoned, requires write authority over the owner namespace, and writes `reason: dangling-repair`. Generic `remove_edge` still refuses on a tombstoned owner. The ADR states that outgoing blocker-role repair needs this operation. | PR1-3a: generic remove refused, repair applied, X released by named removal. PR1-3b: without authority, refused and X stays blocked. |
| 4 | medium | **Implemented in the model and tested supplementally; tested and untested parts distinguished.** `preview(node, mode)` records the mode. Previews are registered at issue. `apply_preview` refuses unknown tokens and any preview not byte-identical to the issued one, then acts only on the issued node and mode. Docs state that this binding is a replica-side registry, not a cryptographic design, and is supplemental evidence; frozen F13 covers strict mode and staleness only. No claim of a shipped vulnerability (shipped pim has no preview API). | PR1-4a: edited node → refused, neither A nor B deleted. PR1-4b: edited mode refused. PR1-4c: forged token refused. PR1-4d: partial preview predicts `partial`, apply → `partial`. PR1-4e: strict → refused/refused. PR1-4f: documented limitation (restricted reader's preview predicts `applied` with `unknown_namespaces: true`; apply → `partial`, no disclosure). |
| 5 | medium | **Corrected.** ADR Context now says shipped pim has no operation-named / cause-bearing edge-removal record, and that `EdgeRemove{id}` does identify the edge by its birth-derived `EdgeId`. REC-12 cites `model.rs` `Op::EdgeRemove { id: EdgeId }`, `EdgeId` as the hash of the creating iota, `store.rs` `build_iota`, and `dag.rs` journaling `EdgeRemove { id }`; the missing piece is the cause. The `comparison.json` REC-12 text and the C contract's `unsupported_in_shipped` were corrected the same way. | `design/deletion-adr.md` Context, REC-12; `evidence/cascade.json` → `contract` |
| 6 | low | **Corrected.** "No altered-setup or supplemental run exists" now reads: supplemental results exist (C0, PR-1 regressions) and none counts toward frozen coverage. | `design/decision-package.md` §7 |

## Checks run by the main session (worktree, `dbc147d`)

| Command (from checkout root; `B` = bundle) | Exit | Key line |
| :-- | :-- | :-- |
| `bash B/probes/run.sh` (full, staged, sandboxed) | 0 | `shipped aggregate rc=0 model rc=0 comparison rc=0`; `verify-recorded: 110 ok/notes, 0 failures` |
| `uv run --no-project B/probes/validate_package.py --section all` | 0 | `5800 checks, 0 failures` |
| `uv run --no-project python -m unittest discover -s B/probes -p 'test_*.py'` | 0 | `Ran 29 tests … OK` |
| `uv run --no-project B/probes/model/pr1_regressions.py --bundle B --out /tmp/x` | 0 | 16 × `ok` |
| frozen C/L outcome diff against the first candidate run `fe4f533` | 0 | identical |
| `git diff 30052b3 HEAD -- crates Cargo.toml Cargo.lock apps` / `git diff 2c695f1 HEAD -- B/capture` | 0 | empty / empty |

## Remaining limitations

- All corrections are **model** behaviour; nothing is shipped.
- Restart recovery is modelled from replayed records in memory. It was not measured against SQLite or git journals.
- Token integrity is a registry model. Partial-mode preview under restricted visibility cannot predict foreign effects (PR1-4f).
- INT-01 and INT-02 need operator decisions. AD-8a stays recommended against.
- The bounded-schedule limits in `evidence/merge-history.json` still apply. PR-1 cases are single-replica or interleaving-specific, not schedule-enumerated.

## Fresh independent verification

(Recorded below after the review agent returns.)
