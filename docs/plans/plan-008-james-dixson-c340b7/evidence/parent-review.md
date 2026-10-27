---
type: Review
okf_spec: OKF-PLAN
description: 'Parent delivery review of plan-008 at adf8f76 (2026-10-26) - finding PR-1 (V-rich did not demonstrate frozen S-12; the deferred-state run counted as frozen evidence) and its resolution: S-12 verdicts corrected, deferred run kept as supplemental, mechanical supplemental guard plus tests; then the focused confirmation (CONFIRMED-WITH-NOTES) and the resolution of its findings PF-1 (frozen S-53 exclusion not demonstrated by V-rich), PF-2 and PF-3.'
---
# Parent delivery review: plan-008

`<scratch-root>` means the host's system temporary directory, outside the git checkout. It
stands in for the literal path used on the execution host, as in the isolation record
(`evidence/isolation.md`).

## Provenance

- Reviewer: the parent (coordinating) session, reviewing delivery of the execution worktree at
  HEAD `adf8f76` on 2026-10-26. The review was read-only.
- The parent independently reran the delivery checks at `adf8f76`. Results:
  - `plan_manager.py audit`: PASS.
  - `validate_package.py`: every section PASS.
  - Python unittest: 36 tests PASS.
  - Five probe suites: 250 / 388 / 449 / 372 / 535 results (baseline / views_only /
    participation / classes / merge_history).
  - 81 negative controls PASS.
  - The diff is bundle-only.
- The correction below was applied by an issue agent under the execution brief
  (`references/execution-brief.md`). It touched bundle files only.

## Finding PR-1 (medium; confirmed by the parent by reading code and scenario)

**V-rich's frozen S-12 results were produced with an ungranted domain write, and the package
counted them as frozen-oracle passes.**

- `capture/scenarios.json` S-12 (about lines 835-872): the base is FX-ISSUE-A with **no**
  deferral delta. Its representation_freedom reads: "Report V as representing (a)/(b) as view
  definitions or as unsupported, without per-object writes."
- `probes/tests/views_only/rich.rs` `fn s12` (about lines 746-772 at `adf8f76`) did three things:
  1. It wrote `t2 = deferred` (by planner) **before** taking the journal fingerprint.
  2. It evaluated the uncoupled and coupled edge views.
  3. It emitted S-12.a/b/c as `pass` (`R-V-R-S12-a`, `-b`, `-c`).
- Independent review RV-1 (independent review (`evidence/independent-review.md`), finding RV-1
  and its Resolutions row) fixed only the cost text. It kept the frozen-oracle verdict.
- Consequences at `adf8f76`:
  - The decision package's "Frozen-oracle outcome by assertion" counted S-12.a/b/c as V-rich
    all-pass.
  - The ADR said V's case rests on "expressing every frozen consumer outcome without a
    per-object store".
  - Both overstate V-rich's coverage.

## Other parent conclusions (not changed by this correction)

- No high design or scope blocker.
- Elsewhere, the V implementation is soundly distinguished from shipped support. V-shipped
  (current-library) and V-rich (candidate-model) are kept apart.
- The rejection of universal classes must stay a semantic argument illustrated by fixtures, not
  a discriminating measurement. The current wording already says so and was not regressed.
- The AD-3 shared-curation requirement (is shared, state-independent per-object curation a
  consumer requirement?) stays an operator / #29 decision. Landing must not accept it
  implicitly.
- The other cost qualifications from the independent review (RV-2..RV-9) are materially
  addressed.

## Resolution

### Frozen S-12 for V-rich: can the original scenario be shown?

No. On unmodified FX-ISSUE-A, t2 is open and listed by both declared default views. The new
frozen result records this in `observed.detail`, together with an unchanged journal and
projection. Each way V-rich could hide exactly t2 is ruled out:

| Encoding | Why it is not admissible for S-12 |
| :-- | :-- |
| per-object hide state | excluded from views-only by the plan Approach and brief rule 4 |
| shared view whose predicate names t2's id | per-object participation disguised as a view (AD-2: a shared view must not enumerate record ids as a substitute for participation) |
| agent-local `id_in` narrowing | local configuration, not exclusion from *default* participation |
| domain deferral of t2 | a domain write S-12 does not grant (S-04, S-34 and S-48 grant it; S-12 does not) |

Per-assertion verdicts for V-rich (`views_only`, case `S-12`):

| Assertion | Result id | Verdict | Rationale |
| :-- | :-- | :-- | :-- |
| S-12.a (incident edges unchanged when t2 is excluded without coupling) | `R-V-R-S12-a` | `unsupported`, by-design | Operation (a), "exclude t2 from default participation", cannot be expressed without per-object state. |
| S-12.b (incident edges change atomically with t2 under opt-in coupling) | `R-V-R-S12-b` | `unsupported`, by-design | The coupling predicate (`endpoints_visible`) is an expressible view definition, but there is no exclusion of t2 for it to couple to. |
| S-12.c (t4 blocked by t2 via d1 in (a) and (b)) | `R-V-R-S12-c` | `not-run` (note kind by-design) | The precondition operation cannot be performed, so readiness "in (a) and (b)" is not observable. Readiness independence of a hidden blocker is measured where the oracle grants a hiding mechanism (S-04.b). |

The oracle was **not** amended, and `capture/scenarios.json` and `capture/coverage.json` are
unchanged. F-04 x V-rich stays `tested`: every frozen assertion still has a non-supplemental
result.

### Supplemental evidence (kept, relabelled)

The deferred-state experiment is unchanged in substance. It now carries distinct ids and notes
that start `supplemental:`:

| Result id | Verdict | Shows |
| :-- | :-- | :-- |
| `R-V-R-S12-a-supp-deferred` | pass | uncoupled view on deferred t2: d1, r1 still selected; 0 writes in the window |
| `R-V-R-S12-b-supp-deferred` | pass | coupled view (`endpoints_visible`): d1, r1 deselected in one pure evaluation; 0 writes in the window; `detail.setup_domain_write` records the ungranted deferral |
| `R-V-R-S12-c-supp-deferred` | pass | t4 blocked by t2 via d1 under both views |

In each case the deferral is written **before** the journal fingerprint. The 0-write window
therefore proves only that the view evaluation itself writes nothing. These results show
edge-view coupling on already-deferred state and are not evidence for frozen S-12.

### Other suites checked

| Suite | S-12 results | Same pattern? |
| :-- | :-- | :-- |
| baseline | `R-B-S12-{a,b,c}`, all unsupported | no; there is no setup write |
| participation | P and D `R-PD-{P,D}-S12-*`, all pass | no; the exclusion (a P/D register write) *is* the scenario's operation and happens inside the measured window |
| classes | `R-C-R-S12-{a,b,c}`, all pass | no; this case uses base **P** (per-object exclusion is P's register), not V-rich, and C-derived is not-applicable for F-04 |
| merge_history | none (S-12 is not run there; V-rich has 85 results, none for S-12) | n/a |
| views_only V-shipped | `R-V-S-S12-{a,b,c}`, all unsupported | no |

The coordinator may want to look at two adjacent V-rich readings. Both are outside PR-1's S-12
scope and were left unchanged:

- S-05.b also hides t2 through a prior domain deferral. S-05's operation reads "every
  candidate: its exclusion operation on t2", and S-04's frozen representation_freedom defines
  V's own mechanism as domain deferral, so this reading is arguably granted.
- S-53.b reads V's "exclusion" of t7 as an agent-local narrowing (disclosed in the views_only
  README).

### Mechanical guard

The guard is implemented in `probes/collect.py` (run time) and `probes/validate_package.py`
(package). It needs no edit to the frozen `capture/evidence-schema.json`: the `-supp-` id
segment already matches its `result_id` pattern, and `note` is free text.

- **Identification.** A result is supplemental if its id has a `-supp-` segment (`-supp(-|$)`)
  **or** its note starts with `supplemental:`. Either marker counts, so the rule fails safe. Both
  markers must agree: a mismatch is an error in both scripts. This makes a supplemental result
  relabelled without one of its markers detectable. Stripping **both** markers is
  indistinguishable from a genuine result by markers alone. That residual is covered only by
  evidence-hash staleness against the committed evidence, code review and the frozen scenario
  text.
- **(a) Never counts.** Supplemental results are excluded from the following:
  - coverage completeness, in `collect.py check` and in validator `coverage` (`tested` cells,
    NB and question/requirement scenario evidence);
  - mandatory measurements: a listed supplemental id is an error, and `scenario_accept` ignores
    supplementals;
  - matrix `by_verdict` and `oracle_outcome`, and the totals' `by_verdict_semantic`.

  The comparison lists them per cell as `supplemental_result_ids` and in the totals as
  `supplemental_results`. The decision-package matrix label shows `+Ns`.
- **(b) Citations.** `[measured:]`, `[model:]`, `[gap:]` and `[control:]` reject a
  supplemental result. The new tag `[supplemental: R-...]` accepts **only** supplemental
  results. A `declared_costs` row citing a supplemental result must carry
  `"supplemental": true`, and the flag must match.
- **(c) Own result.** Every supplemental result's (candidate, assertion) must also have a
  non-supplemental result. Otherwise both scripts report an error.

New tests: 13 in `probes/test_validate_package.py`, for 49 tests in total. Classes
`TestSupplementalGuard` and `TestCollectSupplementalGuard` cover:

- the real F-04 x V-rich cell keeps supplementals out of the frozen accounting, and the S-12
  verdicts are unsupported, unsupported and not-run;
- a supplemental-only assertion fails coverage, with both the `tested` cell error and the
  "no non-supplemental result" error;
- citing a supplemental as `[model:]`, `[measured:]` or `[gap:]` fails;
- `[supplemental:]` on a frozen result fails, and on a supplemental result passes;
- a supplemental relabelled without its note marker is detected;
- a frozen id carrying a `supplemental:` note is detected;
- a supplemental listed in a mandatory measurement fails;
- a cost row citing a supplemental without the flag fails;
- the collector's `supplemental_errors` rejects a supplemental-only assertion and marker
  mismatches, and accepts a paired supplemental;
- the collector's and the validator's identification agree.

One existing test (`test_omitted_explanation`) now selects the first V-rich *unsupported*
explanation group, so that it keeps testing what its name says. The first V-rich group is now
the new F-04 not-run group.

Mandatory measurements: no `M-V-*` measurement and no `views_only` scenario list references
S-12 or `R-V-R-S12-*` (S-12 appears only in `M-P-NODE-EDGE-INDEPENDENT` and
`M-P-COUPLED-ATOMIC`, which cite P/D results). Nothing needed rewiring, and all measurements
remain satisfied (views_only 8/8).

### Document changes

- `design/decision-package.md`:
  - The matrix F-04 x V-rich cell is `8/2/1 +3s` (was `11/0/0`), and the legend explains `+Ns`.
  - Frozen-oracle outcome for V-rich: 207 assertions with a result, 181 all-pass, 25 with
    unsupported plus 1 not-run (was 207 / 184 / 23).
  - Kind table V-rich: by-design 16, total 30 (was 13 / 27), with 108 explanation groups.
  - Cost row "exclude a record with its incident edges", V-rich column: not offered for the
    frozen intent (gap), and supplemental only for 0-write coupling on already-deferred state.
  - The RV-1 note is marked superseded in part by PR-1.
- `design/lifecycle-adr.md`:
  - §3 gains the `[supplemental:]` tag.
  - §4 states that V-rich does not express per-object exclusion of an otherwise-visible open
    record, which frozen S-12 asks for.
  - The §5 total is 1,997 results, 3 of them supplemental and uncounted.
  - The §5.2 title no longer claims "every frozen outcome a consumer needs".
  - The §5.2 limit bullet adds S-12 and its trace to Q-05/Q-12 and R-12. R-12's readiness
    content is met by V-rich in S-04/S-07/S-08/S-09; the per-object exclusion itself is the
    Q-05/Q-12 question.
  - The §6 review paragraph removes "every frozen consumer outcome", adds PR-1, and keeps AD-3
    explicitly an operator / #29 decision that is not accepted by the ADR, plan completion or
    landing.
- `evidence/comparison.json`:
  - Curated parts:
    - `explanation_texts["F-04|V-rich|by-design"]`;
    - V-rich `declared_costs`: the frozen-intent row is now "not offered", and a flagged
      supplemental 0-write row replaces the RV-1 0-write and declared 1-write rows;
    - the torn-state evidence row now points to the flagged supplemental;
    - a new counting rule for supplementals;
    - the V confidence text and a PR-1 uncertainty item.
  - Computed parts are regenerated by `--write-comparison`.
- `probes/tests/views_only/README.md`, `probes/README.md` (supplemental rule) and
  `assets/upstream-drafts/23.md` (PR-1 bullet; evidence 1,997 results; candidate-model counts
  1,349 / 135 / 1 plus 3 supplemental passes).
- `evidence/independent-review.md`: only a dated "superseded in part" note is appended. Its
  body and Resolutions are unchanged.

### Recommendation and uncertainty

The recommendation is **unchanged**, and the confidence levels are unchanged (V moderate; "no
shared participation register now" low-to-moderate). The uncertainty is now located more
precisely:

- V-rich does not demonstrate frozen S-12, and P does
  (`R-PD-P-S12-a`, `R-PD-P-S12-b`).
- The V-over-P margin narrows on assertion coverage as well as on cost and conflict exposure.
- V's case rests on the frozen outcomes traced to plan-007 consumer requirements, not on "every
  frozen outcome".
- The assertions V cannot express (S-12.a/b and the S-13/S-14 overrides) are the per-object
  Included/Excluded question of Q-05/Q-12 itself.
- Whether that is a consumer requirement is the AD-3 trigger. It remains an operator / #29
  decision.

### Counts after the correction

| Suite | Results | pass | unsupported | not-run |
| :-- | --: | --: | --: | --: |
| baseline | 250 | 138 | 96 | 16 |
| views_only | 391 (3 supplemental) | 291 (3 supplemental) | 99 | 1 |
| participation | 449 | 402 | 47 | 0 |
| classes | 372 | 348 | 24 | 0 |
| merge_history | 535 | 467 | 68 | 0 |

There is still no `fail` or `conflict` result. Negative controls: 17/17, 20/20, 21/21, 16/16
and 7/7 (81 in total).

## Verification

Run from the worktree root with `env -u VIRTUAL_ENV`. `BUNDLE` is this bundle's path.

| Command | Exit | Key output |
| :-- | --: | :-- |
| `PIM_PROBES_TARGET_DIR=<scratch-root>/pim-p8-target bash BUNDLE/probes/run.sh --capture views_only` (twice) | 0, 0 | 391 results; measurements 8/8; controls 20/20; the two captures are byte-identical |
| `uv run --no-project BUNDLE/probes/validate_package.py --write-comparison` | 0 | regenerated the computed keys; all sections ok |
| `PIM_PROBES_TARGET_DIR=<scratch-root>/pim-p8-target bash BUNDLE/probes/run.sh` | 0 | 1,997 results (250/391/449/372/535); 0 fail; measurements 10/10, 8/8, 8/8, 7/7, 9/9; controls 17/17, 20/20, 21/21, 16/16, 7/7; every evidence file up to date; checkout git status unchanged by the run |
| `uv run --no-project BUNDLE/probes/validate_package.py --section coverage` / `--section all` | 0 / 0 | every section ok |
| `uv run --no-project python -m unittest discover -s BUNDLE/probes -p 'test_*.py'` | 0 | 49 tests OK |
| `plan_manager.py audit BUNDLE` (installed yf-plan skill) | 0 | 0 fail; the same 6 doc-lint warnings as at `adf8f76` |
| `markdown_lint.py` on the 7 changed or new markdown files | 0 | clean |
| production paths, root `Cargo.toml`/`Cargo.lock` and plan-006/007 bundles vs `a2c2679` | - | no diff; the change is bundle-only |
| `git diff --quiet 10e1461 HEAD -- BUNDLE/capture/scenarios.json BUNDLE/capture/coverage.json` | 0 | the frozen oracle and coverage are unchanged |
| Focused independent confirmation of the PR-1 resolution | - | CONFIRMED-WITH-NOTES: PR-1 confirmed; finding PF-1 (same pattern in frozen S-53) found and resolved below, with PF-2 and PF-3 |

## Focused independent confirmation

A fresh focused confirmer reviewed the PR-1 correction at HEAD `50c9656`.

**Verdict: CONFIRMED-WITH-NOTES.** PR-1's S-12 resolution is confirmed.

The confirmer's measurements at `50c9656`:

- full `run.sh`: exit 0, with 250 / 391 / 449 / 372 / 535 results;
- `validate_package.py`: every section exit 0;
- Python unittest: 49 tests OK;
- `plan_manager.py audit`: exit 0;
- the diff is bundle-only.

Findings:

| Id | Severity | Finding and basis |
| :-- | :-- | :-- |
| PF-1 | medium | The PR-1 pattern also appears in frozen S-53. `probes/tests/views_only/rich.rs` `fn s53` (about lines 2838-2848 at `50c9656`) counted an agent-local `{"not":{"id_in":[t7]}}` narrowing as V's exclusion of t7, which yielded `R-V-R-S53-b` pass. S-53's operation reads "exclude t7 (candidates with exclusion)". S-13's representation_freedom forbids per-object view configuration as a stand-in, and S-12 establishes that V has no per-object exclusion. PR-1 itself rejects this encoding (`fn s12` rejected-encodings list; the encoding table above; ADR §4). |
| PF-2 | low | `R-V-R-S05-b` is legitimately granted: S-05 reads "its exclusion operation", and S-04 defines V's mechanism as domain deferral. But its note did not disclose that it relies on a prior deferral. |
| PF-3 | low | `probes/collect.py` excludes supplementals from `scenario_accept` (about lines 259-268), but no unit test covers that exclusion. |
| PF-4 | low | Accepted as disclosed; no action. |

## PF resolutions

The oracle was **not** amended. `capture/scenarios.json` and `capture/coverage.json` are
unchanged.

| Finding | Resolution |
| :-- | :-- |
| PF-1 | Same remedy as PR-1; see the per-assertion table below. |
| PF-2 | `R-V-R-S05-b` stays `pass`. Its note now discloses the prior domain deferral (t2 to deferred, by planner, before the fingerprint window) and why S-05 plus S-04's representation_freedom grant it. Its evidence content changed, so `views_only` was recaptured. |
| PF-3 | The mandatory-measurement check in `probes/collect.py` is factored into `measurement_missing()` with unchanged behaviour. Four new tests in `TestCollectSupplementalGuard` cover it: a supplemental pass does not satisfy `scenario_accept`; a note-only supplemental does not either; a frozen pass does; a listed supplemental id is rejected. Total 53 tests. |
| PF-4 | No action. |

Per-assertion verdicts for V-rich (`views_only`, case `S-53`):

| Assertion | Result id | Verdict | Rationale |
| :-- | :-- | :-- | :-- |
| S-53.a (t1 closed with reason is a listed completed record) | `R-V-R-S53-a` | `pass` (unchanged) | No exclusion is involved. |
| S-53.b (t7 excluded from default but open) | `R-V-R-S53-b` | `unsupported`, by-design (was pass) | "exclude t7" is scoped to candidates with exclusion, and V has none. On FX-ISSUE-A t7 is open and listed by POL-ISSUE-DEFAULT-1 and -2; `observed.detail` records this. An agent-local narrowing is configuration, not exclusion from default participation. |
| S-53.c (t9 tombstoned is absent from all live views) | `R-V-R-S53-c` | `pass` (unchanged) | No exclusion is involved. |
| S-53.d (the three are distinguishable) | `R-V-R-S53-d` | `unsupported`, by-design (was pass) | The pass depended on the narrowing supplying the excluded-but-open member. Without it there is no third member to distinguish. The honest remainder is recorded in `observed.detail`: close vs tombstone is distinguishable, and Close is not mapped to Tombstone. |

Supplemental results (the narrowing experiment, unchanged in substance; notes start
`supplemental:`; they never discharge S-53.b/d):

| Result id | Verdict | Shows |
| :-- | :-- | :-- |
| `R-V-R-S53-b-supp-local-narrowing` | pass | alice's local narrowing hides open t7, which stays listed in the record view |
| `R-V-R-S53-d-supp-local-narrowing` | pass | with that narrowing, t1, t7 and t9 have distinct explanations |

Other S-53 results and suites checked:

| Suite / candidate | S-53 results | Same pattern? |
| :-- | :-- | :-- |
| views_only V-shipped | `R-V-S-S53-b`, `-d` unsupported | Not counted as a pass, but labelled library-limitation ("needs a persisted agent-local view"), which embodies the rejected reading. Both are relabelled **by-design**. |
| baseline | `R-B-S53-b`, `-d` unsupported (library-limitation: no exclusion primitive) | no |
| participation | P and D, all pass | no; the exclusion is a P register write or a D override, the scenario's own operation |
| classes | C-derived and C-register, all pass | no; the case uses base **P** (`Base::P` Excluded register), not V-rich |
| merge_history | none (S-53 is not run there) | n/a |

Other agent-local narrowings in V-rich were checked and left unchanged:

- S-13.d/e and S-41: the frozen oracle asks for local narrowing.
- S-48: the frozen delta reads "t6 hidden from the default view by user choice".
- S-15.a: hides closed t3 through a view over domain state, not through narrowing.

No mandatory measurement references S-53 or S-05 V-rich results, and views_only stays 8/8.

### Document changes (PF)

- `design/decision-package.md`:
  - The matrix F-17 x V-rich cell is `11/4/0 +2s` (was `13/2/0`).
  - Frozen-oracle outcome for V-rich: 207 / 179 / 27, with 1 not-run (was 207 / 181 / 25).
  - Kind table: V-shipped 11 / 64 / 0 / 0 / 75 (was 9 / 66); V-rich 18 / 9 / 3 / 2 / 32 (was 16 / ... / 30). There are 110 explanation groups.
  - A PF-1 note is added under the cost-row notes, and the by-design reading and the status paragraph now include S-53.
- `design/lifecycle-adr.md`:
  - §4 adds S-53.b/d.
  - The §5 total is 1,999 results, 5 of them supplemental.
  - The §5.2 limit bullet adds S-53. It also no longer says that agent-local narrowing hides a record "for everyone". It traces R-07/R-15 (met by S-53.a/c) separately from the Q-08/Q-17 exclusion half.
  - The §6 paragraph adds PF-1, and P's S-53.b to the margin.
- `evidence/comparison.json`:
  - Curated parts:
    - new `explanation_texts` `F-17|V-rich|by-design` and `F-17|V-shipped|by-design`;
    - the V-rich "hide one record for everyone" cost note;
    - the V confidence text, a PF-1 uncertainty item, and V-shipped library-limitation 64.
  - Computed parts are regenerated.
- `probes/tests/views_only/README.md`:
  - counts are 393 results, 5 supplemental, V-shipped 64 / 11, and V-rich 185 + 5 / 26;
  - a new S-53 paragraph;
  - the S-05.b disclosure;
  - S-53.b is removed from the candidate-declared and V-shipped expressive-gap lists.
- `assets/upstream-drafts/23.md`: a PF-1 bullet; evidence 1,999 results; candidate-model counts
  1,347 / 137 / 1, plus 5 supplemental passes.

### Recommendation and uncertainty (PF)

The recommendation and confidence levels are **unchanged**. V's frozen-assertion margin over P
narrows by two more assertions, S-53.b/d. P passes all of S-53. S-53's consumer-requirement
content is still met by V-rich: R-07 (close with a reason) and R-15 (removal by tombstone),
through S-53.a/c and the close-vs-tombstone detail of S-53.d. The exclusion half traces to
the #23 question groups Q-08/Q-17, so V's case still rests on the frozen outcomes traced to
consumer requirements. The assertions V cannot express are now S-12.a/b, S-53.b/d and the
S-13/S-14 overrides. Whether shared per-object exclusion or curation is a consumer requirement
remains the AD-3 trigger: an operator / #29 decision.

### Counts after the PF correction

| Suite | Results | pass | unsupported | not-run |
| :-- | --: | --: | --: | --: |
| baseline | 250 | 138 | 96 | 16 |
| views_only | 393 (5 supplemental) | 291 (5 supplemental) | 101 | 1 |
| participation | 449 | 402 | 47 | 0 |
| classes | 372 | 348 | 24 | 0 |
| merge_history | 535 | 467 | 68 | 0 |

There is still no `fail` or `conflict` result. Negative controls: 17/17, 20/20, 21/21, 16/16
and 7/7 (81 in total).

### Verification (PF)

Run from the worktree root with `env -u VIRTUAL_ENV`.

| Command | Exit | Key output |
| :-- | --: | :-- |
| `PIM_PROBES_TARGET_DIR=<scratch-root>/pim-p8-target bash BUNDLE/probes/run.sh --capture views_only` (twice) | 0, 0 | 393 results; measurements 8/8; controls 20/20; the two captures are byte-identical |
| `uv run --no-project BUNDLE/probes/validate_package.py --write-comparison` | 0 | regenerated the computed keys; all sections ok |
| `PIM_PROBES_TARGET_DIR=<scratch-root>/pim-p8-target bash BUNDLE/probes/run.sh` | 0 | 1,999 results (250/393/449/372/535); 0 fail; measurements 10/10, 8/8, 8/8, 7/7, 9/9; controls 17/17, 20/20, 21/21, 16/16, 7/7; every evidence file up to date; checkout git status unchanged by the run |
| `uv run --no-project BUNDLE/probes/validate_package.py --section coverage` / `--section all` | 0 / 0 | every section ok |
| `uv run --no-project python -m unittest discover -s BUNDLE/probes -p 'test_*.py'` | 0 | 53 tests OK |
| `plan_manager.py audit BUNDLE` (installed yf-plan skill) | 0 | 0 fail |
| `markdown_lint.py` on the 5 changed markdown files | 0 | clean |
| `git diff --quiet 10e1461 HEAD -- BUNDLE/capture/scenarios.json BUNDLE/capture/coverage.json` | 0 | the frozen oracle and coverage are unchanged |
| production paths, root `Cargo.toml`/`Cargo.lock` and plan-006/007 bundles vs `a2c2679` | - | no diff; the change is bundle-only |
| Focused re-confirmation of the PF-1 resolution | CONFIRMED-WITH-NOTES | fresh read-only reviewer of `f1e2ee7`: S-53.b/d unsupported (by-design) sound, supplementals separated, S-05.b note-only change, PF-3 tests have teeth, frozen files unchanged, sweep of other V-rich narrowings/deferrals found no concrete defect; full run.sh 0 (250/393/449/372/535), validate all 0, 53 tests OK, audit 0, bundle-only; one low wording note CF-1 (below) |

## Focused re-confirmation and CF-1

A second fresh read-only reviewer examined only commit `f1e2ee7` (PF-1..PF-3 resolution) and returned **CONFIRMED-WITH-NOTES** with one low finding:

| ID | Severity | Basis | Finding | Resolution |
| :-- | :-- | :-- | :-- | :-- |
| CF-1 | low | frozen S-53 `notes` and op 1; `references/input-evidence.md` line 46 | R-15 was described as "removal by tombstone" met "through S-53.a/c"; the frozen S-53 note says R-15's "tombstone" is bd close-with-reason (S-53.a), not pim `Op::Tombstone` (S-53.c). True but imprecise. | Coordinator reworded ADR §5.2 and the `comparison.json` PF-1 uncertainty item: R-07/R-15 are met by S-53.a; S-53.c (existence removal) is distinct. The "Recommendation (PF)" paragraph above is kept as written for history; this row supersedes its R-15 wording. Doc-only; no evidence result changed. |
