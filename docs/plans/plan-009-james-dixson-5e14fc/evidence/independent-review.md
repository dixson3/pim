---
type: Review
okf_spec: OKF-PLAN
description: 'Independent semantic review of the plan-009 deletion package: two fresh reviewer passes (REJECT -> APPROVE-WITH-CONCERNS), verbatim concerns, dispositions and main-session verification. No unresolved high finding.'
---
# Independent review — plan-009 (#24 deletion investigation)

**Outcome:** no unresolved high-severity finding. Pass 1 (REJECT; two highs, R1–R2) was resolved;
pass 2 (APPROVE-WITH-CONCERNS) found no high-severity issue, and every pass-2 medium and low concern
has a disposition below. The ADR and impact-preview contract remain **proposed**; this review does not
accept them.

| Pass | Reviewer | Reviewed range (branch `plan-009-james-dixson-5e14fc-execute`) | Verdict |
| :-- | :-- | :-- | :-- |
| 1 | fresh general-purpose agent `ce1623e5-6072-457`, read-only | `7fd4065..8bdab60` | REJECT (R1, R2 high) |
| 2 | different fresh agent `d200abe0-5e1f-42e`, read-only | `7fd4065..db2cbed` | APPROVE-WITH-CONCERNS (no high) |
| — | main session verification of the pass-2 dispositions | `db2cbed..b30f5f7` | see section 4 |
| 3 | third fresh agent, scoped confirmation, read-only on the repository (clones under /tmp) | `7fd4065..345b35d` | APPROVE (two low notes, section 5) |

Both reviewers were told the plan's constraints, but had no authorship stake. Their reports are reproduced
**verbatim** below; only their heading levels were lowered so they nest in this file.

## 1. Pass 1 — verbatim

#### Verdict
**REJECT** until R1 and R2 are fixed. Both are mechanical and both are measured, and the semantic work underneath is mostly sound. The oracle was frozen before any candidate code (2c695f1). It was not changed afterwards, and the evaluator (`check`/`mechanism`) was not changed after the first candidate commit (fe4f533). The model reruns byte-identically. L fails only on the release mechanism, and the ADR stays "proposed". However, the committed evidence depends on log files that git ignores, and `run.sh` fails in a normal (non-worktree) checkout. So the SC2 command `bash …/run.sh --verify-recorded` fails on any fresh clone and on main after landing. Plan 3.3 requires "no unresolved high finding". The medium findings are about how C's AD-8 compatibility is presented (it rests almost entirely on INT-01), a missing AD-8-strict alternative, and an accounting claim the validator does not actually enforce.

#### Commands run
| command | exit | key output line |
| :-- | :-- | :-- |
| `git diff --stat 7fd4065..HEAD -- . ':!docs/plans/plan-009-…'` | 0 | empty |
| `git diff --stat 30052b3 HEAD -- crates Cargo.toml Cargo.lock apps` | 0 | empty |
| `git diff --stat 7fd4065..HEAD -- docs/plans ':!<B>'` | 0 | empty (no prior-plan evidence mutated) |
| `git diff --stat 2c695f1 HEAD -- B/capture` | 0 | empty (oracle untouched since freeze) |
| `bash B/probes/run.sh --verify-recorded` (worktree) | 0 | `verify-recorded: 106 ok/notes, 0 failures` (shipped B-01 smoke ran warm, 0.12 s) |
| same, in a fresh `git clone` at 8bdab60, run from repo root | 65 | `cd: ../../../.git/..: No such file or directory` / `sandbox-exec: empty subpath pattern` |
| same, fresh clone, run from inside the bundle dir | 1 | 8× `FAIL log evidence/logs/shipped-*.log present and unchanged`; `98 ok/notes, 8 failures` |
| `uv run --no-project B/probes/validate_package.py --section {coverage,evidence,report,all}` | 0 ×4 | `--section all: 5167 checks, 0 failures` (also 0 in the fresh clone) |
| `uv run --no-project python -m unittest discover -s B/probes -p 'test_*.py'` | 0 | `Ran 22 tests … OK` |
| `uv run --no-project B/probes/model/run_model.py --bundle B --out /tmp/review-model` | 0 | C 275/0, L 240/35. All 5 JSON files are byte-identical (`cmp`) to `evidence/` |
| /tmp copy of `run_model.py` with every `pol.name` check removed | 0 | identical outcomes for C and L (0 diffs) |
| /tmp copy with deletion-emitted removals classified separately (INT-01 rejected) | 0 | C: 247 pass / **28 fail (OB-02, 28 scenarios)**; L unchanged |
| /tmp clone: change the 265/265 figures in `decision-package.md` / `deletion-adr.md` to wrong numbers | 0 | `5167 checks, 0 failures`: the doc numbers are not validated |

Side effect: running the unittest/validator commands rewrites the existing, globally ignored `B/probes/__pycache__`. Nothing tracked changed.

#### Concerns
| ID | Severity | Basis | Concern | Recommended resolution |
| :-- | :-- | :-- | :-- | :-- |
| R1 | high | measured: fresh clone `--verify-recorded` → 8 FAIL; `git check-ignore` → `~/.gitignore_global:51:*.log` | The 8 `evidence/logs/shipped-*.log` files (plus `model-full.log`, `comparison.log`, `shipped-fetch.log`) are not committed. `baseline.json` pins their SHA-256, and `verify_recorded.py:~85` requires them to exist. SC2 therefore fails on any clean checkout and on main after landing. `isolation.md` ("logs are under `evidence/logs/`") points at files a reader cannot get, and the shipped full-run evidence is not durable. | Force-add the logs (`git add -f`), or add a bundle `.gitignore` negation such as `!evidence/logs/*.log`, then re-verify from a fresh clone. |
| R2 | high | measured: fresh clone, run from repo root → exit 65 | `run.sh:22` resolves `PRIMARY` by `cd`-ing to `git -C "$BUNDLE" rev-parse --git-common-dir`. Outside a worktree that path is relative to the bundle (`../../../.git`) but is resolved against the caller's cwd, so `PRIMARY` ends up empty and the sandbox profile is malformed. The SC2 command as written in the plan (run from the repo root) fails on the primary checkout. | Use `git -C "$BUNDLE" rev-parse --path-format=absolute --git-common-dir`, or `cd "$BUNDLE"` first. Add a test from a non-worktree clone. |
| R3 | medium | measured: INT-01-strict classifier → C fails OB-02 in 28 scenarios | The INT-01 question is flagged honestly (contracts.md §1, ADR REC-01, D2). The unqualified headline "C: 265/265 binding pass" (ADR Context; decision-package §2/§3) hides that C's AD-8 compatibility rests almost entirely on INT-01. If D2 is answered "no", C fails AD-8 in roughly as many scenarios as L. The table's "default if unanswered: C's compatibility stays conditional" understates this. | Report the number of passes that depend on INT-01 next to every C tally. State explicitly that if INT-01 is rejected, neither candidate is AD-8-compatible as modelled. |
| R4 | medium | inferred: ADR §Decision/Consequences; EXP-001 ("removal-before-tombstone works in a same-namespace batch") | An obvious AD-8-strict alternative was never named or dispositioned. The alternative: deletion refuses while live blocking edges remain, and the caller first removes them as separate explicit, named removals, then tombstones. It needs no INT-01. The ADR's "Hybrid: none… L's failures cannot be fixed by mixing" is an untested assertion. | Add this as a named alternative with its costs and dispositions (or a supplemental run, kept off the frozen counts). Soften the hybrid claim to "not evaluated". |
| R5 | medium | measured: validator passes with falsified numbers in the docs | `decision-package.md:10` says "Every number below is recomputed from `evidence/*.json` by `probes/validate_package.py --section all`". In fact the validator checks `comparison.json` tallies plus keyword presence in the markdown, and parses no numbers from the docs. I checked the current numbers by hand and they match (45 tests; 25/8/2/1 shipped cells; 214 trace rows 114/73/26/1; per-family table; 1620/84 schedules; 3.13/4 records). The verification claim is still false. | Either add number checks to the `report` section plus a mutation test, or reword to "numbers were cross-checked manually against `comparison.json`". |
| R6 | low | inferred: `run_model.py:36` (`dangling_report`: `if pol.name == "L"`), `mechanism` (`pol.name == "L"` twice); header at lines 8–9 says nothing may read candidate identity | The evaluator branches on candidate identity, contradicting its own rule. My candidate-neutral rerun gives identical outcomes, so no result is affected. | Make the classifier evidence-based (no removal record + tombstoned endpoint → derived), and record the neutrality check. |
| R7 | low | inferred: `run_model.py` `stranded_reported` uses the evaluator's own `dangling_report` | OB-10's "visibly reported" (18 assertions) is satisfied by a harness function, not by output the candidate produces. For L it passes vacuously. ADR REC-04 says survivors "appear in a `dangling` report" as if that were candidate behaviour. | State that the dangling report is a proposed query, model-computed, with no candidate API measured. Or make it part of C's contract responses. |
| R8 | low | measured: `merge-history.json` per_candidate | C has 3 scenarios sampled (240 of 5040 orders); L was enumerated exhaustively. The ADR Consequences row "9/9, 1620 orders vs 9/9, 84" omits this asymmetry (the decision package does state it). | Add "(3 sampled)" to the ADR row. |
| R9 | low | inferred: `verify_recorded.py` shipped() | On a cold cache, `--verify-recorded` exits 0 with the shipped smoke marked NOT-RUN in a note. This is explicit, but SC2's "a bounded smoke run pass" is then only met by the model smoke. | Mention this in the SC2 evidence, or have the reviewer run with `--require-shipped-smoke`. |
| R10 | low | inferred: ADR has no cycle section; plan 3.2 asks for "preview costs" | The ADR has no cycle (#15/#16) discussion beyond the handoffs (it is covered only by the F06 row and the preview list). Preview cost is not reported in `comparison.json`. | Add a short cycle paragraph (merged-cycle deletion under C) and a preview-cost line or an explicit "not measured". |
| R11 | low | inferred: `decision-package.md` §8 | The package cites `evidence/independent-review.md` and upstream drafts, which do not exist yet (Issue 3.3). | Make sure 3.3 creates them before delivery. |

#### Checked and found sound
- The oracle (`contracts.md`, `scenarios.json`, `coverage.json`, `build_capture.py`) was committed alone in 2c695f1, before any model code. Hashes verify, and `amendments`/`supplemental` are empty.
- INT-01 is explicitly flagged in the frozen `contracts.md` before any candidate run. AD-8a is labelled UNACCEPTED and is not counted toward the frozen oracle.
- All 35 L failures are `release_mechanisms` checks (34 OB-02 + 1 OB-09 on S-F11-05). L passes every other obligation, so it does not fail for any reason other than AD-8.
- The negative controls are real: tombstone satisfaction, last-writer-wins restore, completion-on-delete, order-dependent fold, leaky refusal, and an inverted expectation. Each one fails its target assertion. The shipped controls NC-B1, PC-B2 and NC-B3 are also detected.
- The shipped probes use only MemoryJournal and tempfile SQLite/git stores. Production crates are untouched and there are no changes outside the bundle. The sandbox self-test denies both writes and network. The shipped totals (10+11+6+2+3+11+1+1 = 45) match the logs.
- The shipped and model layers are kept apart. Unsupported and not-run shipped cells (2 and 1) are never counted as passes. The ADR and impact preview are "proposed" in both frontmatter and body.
- The survivor policies cover all four alternatives, none runs automatically, and canceled is kept distinct from completed. Replacement synchronization requires an explicit order, and walk scope reports `root-deleted` with no re-rooting. Handoffs to #25/#8/#26/#27/#28/#29 are interfaces only.
- The preview contract covers permission revocation with the graph unchanged (`stale-authority`), staleness checks, non-disclosure, and "unknown, not absent" for namespaces outside the actor's read scope.

## 2. Pass 1 — dispositions

| ID | Sev. | Disposition | Evidence |
| :-- | :-- | :-- | :-- |
| R1 | high | **resolved** — `evidence/logs/.gitignore` (`!*.log`) overrides the global ignore; 14 logs tracked | `d18279b`; fresh clone `--verify-recorded` exit 0 (pass 2 and main session) |
| R2 | high | **resolved** — `--path-format=absolute` plus physical paths (`cd -P`/`pwd -P`), with a guard that fails closed | `d18279b`, `926fb09`; fresh non-worktree clone verify and full mode exit 0 |
| R3 | medium | **resolved** — "INT-01-dependent passes: 29" is stated beside every C tally; ADR and package say that without INT-01 no modelled candidate satisfies the full oracle | `comparison.json` → `candidates.C.int01_dependency`; validator checks the figure |
| R4 | medium | **resolved** — supplemental C0 (explicit removals first) run on altered setups, kept off frozen coverage; hybrid claim narrowed to "not evaluated beyond C0" | `cascade.json` → `supplemental`, `supplemental_contract`; validator rejects supplemental-as-frozen |
| R5 | medium | **resolved** — claim narrowed; validator now checks headline totals, the family table, shipped cell totals, schedule counts, C0 figures and the #24 draft figures; mutation tests added | 27 unit tests |
| R6 | low | **resolved** — the evaluator decides mechanisms from records and state only; the preview keys on `derived_liveness` (V6). Frozen C/L **pass/fail outcomes are identical** before and after; `observed` gained a `removal_origin` key in 35 rows (commit `d18279b`'s "byte-identical" wording was inaccurate — see V5) | outcome diff against `fe4f533` |
| R7 | low | **resolved** — `dangling` is a candidate method (`Policy.dangling`, a proposed API); the ADR says it is model-computed, not measured in pim | `pimmodel.py`, ADR REC-04 |
| R8 | low | **resolved** — the ADR states "6 enumerated, 3 sampled at 240" | ADR *Consequences* |
| R9 | low | **resolved** — the cold-cache NOT-RUN behaviour is documented; the main-session final verification ran with `--require-shipped-smoke` | decision package §8; section 4 |
| R10 | low | **resolved** — ADR has a *Cycles* section; preview cost is recorded as not measured | ADR; `comparison.json` → `measurement_limits` |
| R11 | low | **resolved** — this file and `assets/upstream-drafts/{24,7}.md` (drafts only, unpublished) | `db2cbed` |

## 3. Pass 2 — verbatim

#### Verdict: APPROVE-WITH-CONCERNS

Every pass-1 finding R1–R10 is resolved or narrowed honestly. On a fresh clone the success-criterion commands pass: SC2 `--verify-recorded`, SC3 unittest and SC4 `--section all`. I re-ran the model stage and it reproduced the recorded model evidence byte-for-byte. The isolation boundary holds: nothing outside the bundle changed and production code is unchanged.

One new medium finding came out of measurement. The R1 fix (logs now committed) and the R2 fix (the runner finds the main checkout from any checkout) together break full mode in any checkout that is not a worktree. That includes the main checkout once this lands. Full mode then fails its own isolation check and overwrites the committed `baseline.json` with a failing one. No success criterion becomes false, because SC2 only requires the recorded full-run evidence plus verification. Two other medium findings are about how the supplemental C0 run is summarised:
- The decision package (D2) and the #24 draft present C0 as "the AD-8-strict fallback" without its measured failures and not-run counts.
- Under INT-01 rejection, no candidate fully satisfies the frozen oracle, and nothing says so outright.

#### Resolution verification

| Pass-1 ID | Status | Evidence |
| :-- | :-- | :-- |
| R1 | resolved for verify mode (see V1) | `evidence/logs/.gitignore` contains `!*.log`. `git check-ignore` returns 1. 14 log files are tracked. `--verify-recorded` in clone `/tmp/rv2` exits 0 with "106 ok/notes, 0 failures". |
| R2 | resolved for verify mode (see V1) | `run.sh:22` now uses `--path-format=absolute`. Running from `/tmp` (outside the repo) exits 0. |
| R3 | resolved; small wording error (V4) | `comparison.json` reports 29 INT-01-dependent passes out of 45 release assertions. My own count: 29 assertions in 29 scenarios, all OB-02. Pass-1 said 28. The 29 counts any deletion-emitted release, including S-F11-03 and S-F12-03, which mix deletion-emitted and standalone releases. That is the likely source of the off-by-one, but it is not stated anywhere. |
| R4 | resolved; summary gaps (V2) | The C0 results are flagged `counts_toward_frozen:false`. The validator rejects supplemental results inside frozen results (`validate_package.py`). C0 tally: binding 245 pass, 2 fail, 18 not-run; measurement 9 pass, 1 fail (A-S-F12-01-5, PM-06). The "hybrid" statement is now qualified. |
| R5 | resolved by narrowing the claim | Mutating "INT-01-dependent passes: 29" or "1620" is caught. Mutating C0 "245", L "OB-02 ×34", or anything in the upstream drafts is not caught. The decision package now says only some figures are validator-checked, so this is honest. |
| R6 | partially resolved | Pass/fail outcomes for C (275) and L (275) are identical to fe4f533 and 8bdab60. The `observed` field changed in 31 C and 4 L rows (new `removal_origin` key), so the commit message's "byte-identical" is wrong (V5). The evaluator has no name branch, but the candidate preview still branches on name (`pimmodel.py:678,696`). |
| R7 | resolved, minor residue | `Policy.dangling` is now a candidate method (`pimmodel.py:219`). Preview still computes "dangling" separately, via Readiness (`pimmodel.py:685`). |
| R8 | resolved | `deletion-adr.md:139` says "1620 orders (6 enumerated, 3 sampled at 240)". |
| R9 | resolved | With an empty cache, plain verify prints "NOT-RUN" and exits 0; with `--require-shipped-smoke` it fails 1 check and exits 1. With a warm cache, the B-01 smoke matches the recording. |
| R10 | resolved | ADR has a `## Cycles` section (line 144) and says "Preview cost was **not measured**" (line 141). |
| R11 | upstream drafts present | `assets/upstream-drafts/24.md` and `7.md` are marked "DRAFT ONLY. Not published", say nothing is accepted or implemented, and keep #7 and #29 open. `independent-review.md` is excluded from this review as instructed. |

#### New concerns

| ID | Severity | Basis | Concern | Recommended resolution |
| :-- | :-- | :-- | :-- | :-- |
| V1 | medium | measured; `run.sh:90-92` | In a checkout that is not a worktree, the main checkout is the same directory. Its status filter only excludes `.worktrees/`, so the now-tracked logs show as modified. Result: "isolation invariant violated", exit 1. The failed run has already overwritten the committed `baseline.json` (problems added, `repo_status_unchanged:false`), so `--verify-recorded` then fails 3 checks. Reproduced twice in a `/tmp` clone (30 s and 5 s). After landing, the bundle lives in main, a non-worktree checkout, so full mode would fail there. Separately, with `/tmp` symlink paths the bundle-relative path is computed wrongly (`run.sh:24`, logical vs physical path), so the checkout filter fails too. | Apply the evidence exclusion to the main-checkout status as well, or skip that status when it is the same checkout. Resolve paths with `pwd -P`. Write evidence to a temporary location and move it into place only on success. |
| V2 | medium | measured; `decision-package.md` D2, `upstream-drafts/24.md:24` | D2 and the #24 draft call C0 "the fallback" with no qualification. C0 fails OB-04 and OB-05 (binding) and PM-06 (measurement), and has 18 assertions not run: preview-apply scenarios S-F13-01..04 were never executed. So if INT-01 is rejected, no modelled candidate satisfies the frozen oracle, and the combined-batch preview the ADR says C0 needs is untested. The ADR (line 38) is accurate apart from the PM-06 omission. | Put the C0 counts (2 binding fail, 1 measurement fail, 18 not-run) and the untested combined preview into D2 and the draft. State plainly that no candidate fully passes without INT-01. |
| V3 | low | measured | The ADR and decision package say C0 has "2 fail" but omit its measurement failure (PM-06, restore expressiveness). | Add it to the text. |
| V4 | low | measured; `build_comparison.py` int01 text | "C would fail OB-02/OB-09 in 29 scenarios": all 29 dependent assertions are OB-02; none is OB-09. The 28 vs 29 difference from pass-1 is not reconciled anywhere in the bundle. | Say "OB-02", and define the count (any release emitted by the deletion operation, including mixed cases). |
| V5 | low | measured | Commit d18279b says C/L outcomes are "byte-identical", but `observed` changed in 35 rows. Only the pass/fail outcomes are identical. | Record the accurate statement in `independent-review.md`. |
| V6 | low | inferred; `pimmodel.py:678,696` | Preview behaviour is selected by candidate name. C0 and the controls silently inherit C's preview path. | Key it on a policy attribute. |
| V7 | low | measured | `baseline.json` `bundle_head` is 8bdab60, but the recorded run included uncommitted R1/R2 edits. Probe-source hashes mitigate this. | Note it, or re-run from a clean committed tree. |
| V8 | low | measured | The validator does not check the upstream drafts' figures (a 265→264 mutation passed), and it matches figures by substring. | Cover the drafts in `--section report`. |

Scope is clean: the diff outside the bundle is empty and the production-code diff against 30052b3 is 0 lines.

#### Commands run

| Command | Exit | Key line |
| :-- | :-- | :-- |
| `git diff --stat 7fd4065..db2cbed -- . ':!B'` | 0 | empty |
| `git diff 30052b3 db2cbed -- crates Cargo.toml Cargo.lock apps \| wc -l` | 0 | 0 |
| `git clone --branch …-execute … /tmp/rv2` | 0 | HEAD db2cbed |
| `bash B/probes/run.sh --verify-recorded` (clone root) | 0 | 106 ok/notes, 0 failures (0.38 s) |
| same with `--require-shipped-smoke` | 0 | 106 ok/notes, 0 failures |
| same run from `/tmp` (outside the repo) | 0 | 0 failures |
| `PLAN009_CACHE=/tmp/rv2-cold run.sh --verify-recorded` | 0 | note shipped smoke NOT-RUN |
| same with `--require-shipped-smoke` | 1 | FAIL shipped smoke NOT-RUN |
| `uv run --no-project B/probes/validate_package.py --section all` | 0 | 5744 checks, 0 failures |
| `uv run … unittest discover -s B/probes` | 0 | Ran 25 tests, OK |
| outcome diff of `cascade.json`/`liveness.json` vs fe4f533 and 8bdab60 | 0 | 0 outcome changes; observed diffs 31 C / 4 L |
| my own count of INT-01-dependent passes | 0 | 29 assertions / 29 scenarios, all OB-02 |
| validator mutations (C0 245→246, OB-02 ×34→×33, draft figures) | 0 | not detected |
| validator mutations (INT-01 29→28, 1620→1621) | 1 | detected |
| full mode, `/tmp/rv2full`, `PLAN009_CACHE=/tmp/rv2-cache` | 1 | problems=1, isolation invariant violated (30 s) |
| full mode re-run via `/private/tmp` | 1 | same failure (5 s); model JSONs unchanged (deterministic) |
| `--verify-recorded` after the failed full run | 1 | 3 failures (isolation, problems, comparison binding) |

All scratch work is under `/tmp`. Full mode used a private cache, so the author's `~/.cache/pim-plan009` was not touched by it.

## 4. Pass 2 — dispositions and main-session verification

| ID | Sev. | Disposition | Evidence |
| :-- | :-- | :-- | :-- |
| V1 | medium | **resolved** — full mode now writes only under `<cache>/stage`, measures checkout status before any bundle write, and publishes into `evidence/` only after every stage passes; physical paths throughout | `926fb09` itself contained an accidental SyntaxError in `build_comparison.py`; the staged full run failed closed ("recorded evidence … left untouched"), fixed in `2577502`; pass 3 reproduced the fail-closed path deliberately; fresh **non-worktree** clone: full mode exit 0, then `--verify-recorded` exit 0 |
| V2 | medium | **resolved** — D2, the ADR and the #24 draft state C0's counts (245 binding pass, 2 fail, 18 not-run, 1 measurement fail), that its combined-batch preview is untested, and that without INT-01 no modelled candidate satisfies the full frozen oracle | `926fb09`; validator checks the C0 figure |
| V3 | low | **resolved** — PM-06 measurement failure named in the ADR and package | `926fb09` |
| V4 | low | **resolved** — the count is defined (OB-02; any release emitted by a deletion operation, mixed cases included); reconciled with pass 1's 28, which used a stricter classifier that ignored mixed deletion/standalone releases | `comparison.json` → `int01_dependency.definition`; ADR |
| V5 | low | **recorded** — accurate statement: frozen C/L pass/fail outcomes are identical across `fe4f533`, `8bdab60` and `b30f5f7`; the `observed` payloads changed only by the added `removal_origin` key | outcome diff (main session) |
| V6 | low | **resolved** — preview branches on `Policy.derived_liveness`, not the candidate name | `926fb09` |
| V7 | low | **resolved** — evidence regenerated from the clean committed tree `2577502` (`baseline.json` → `bundle_head`) | `b30f5f7` |
| V8 | low | **resolved** — `--section report` checks the drafts' headline figures, that they are marked unpublished, and that they do not claim acceptance or implementation; mutation tests added | 27 unit tests |

Main-session verification at `b30f5f7` (worktree and a fresh non-worktree clone):

| Command (from the checkout root; `B` = bundle) | Exit | Key line |
| :-- | :-- | :-- |
| `bash B/probes/run.sh` (full, worktree, clean tree) | 0 | `shipped aggregate rc=0 model rc=0 comparison rc=0`; `verify-recorded: 106 ok/notes, 0 failures` |
| `bash B/probes/run.sh --verify-recorded --require-shipped-smoke` (fresh clone) | 0 | `106 ok/notes, 0 failures` (B-01 shipped smoke re-ran) |
| `bash B/probes/run.sh` (full, fresh non-worktree clone) | 0 | isolation unchanged; verify 0 failures |
| `uv run --no-project B/probes/validate_package.py --section all` | 0 | `5753 checks, 0 failures` |
| `uv run --no-project python -m unittest discover -s B/probes -p 'test_*.py'` | 0 | `OK` (27 tests) |
| `git diff --stat 7fd4065..HEAD -- . ':!B'` | 0 | empty — bundle-only change scope |
| `git diff 30052b3 HEAD -- crates Cargo.toml Cargo.lock apps` | 0 | empty — no production change |
| frozen outcome diff `cascade.json`/`liveness.json` vs the first candidate run `fe4f533` | 0 | 0 changes (C 275 pass; L 240 pass / 35 fail) |

**Challenged measurement repeated.** Pass 1 and pass 2 each re-ran the model stage independently and
reproduced the recorded model evidence. Pass 2 also re-ran full mode in a throwaway clone, which exposed
V1. The main session repeated full mode in the worktree and in a fresh clone after the V1 fix.

**Authority preserved.** The ADR, the impact preview and the decision package are `status: proposed`.
AD-8a is proposed-unaccepted and is not counted toward the oracle. INT-01 is flagged for operator
confirmation. Upstream text exists only as drafts. No real store, prior plan evidence, production crate
or installed `bd` was touched, and nothing was pushed or published.

## 5. Pass 3 — scoped confirmation (verbatim verdict and concerns)

> **APPROVE.** I re-measured every V1–V8 claim and each one holds. Full mode runs cleanly in a fresh
> clone that is not a worktree. A run with a failing stage exits non-zero and leaves the recorded
> evidence alone. The C0 figures in D2, the ADR and the #24 draft match `comparison.json`, and the
> INT-01 statement and definition are there. The unit tests and the validator pass, and nothing
> changed outside the bundle or in production code. As far as I can check, the review record copies
> the pass-1 and pass-2 wording faithfully. I found no high-severity issue against SC1–SC6. The two
> concerns below are low-severity wording issues in the review record, not defects in the evidence.

| ID | Severity | Concern (verbatim summary) | Disposition |
| :-- | :-- | :-- | :-- |
| P1 | low | The V1 disposition read as if the comparison stage at 926fb09 was broken on purpose; it was an accidental SyntaxError that the staged run caught. | **resolved** — V1 row reworded (this commit). |
| P2 | low | The verification range stopped at `b30f5f7`, while HEAD was `345b35d` (record, index and draft frontmatter only). | **resolved** — the pass-3 row covers `7fd4065..345b35d`. |
| note | — | `run.sh` uses one shared `<cache>/stage`, so two simultaneous full runs on the same cache could collide. | **accepted limitation** — run one full run at a time per cache, or set `PLAN009_CACHE`. |

Pass 3 commands (all exit as expected): full mode in a fresh non-worktree clone exits 0 (5.4 s, warm
cache) and changes only regenerated evidence; `--verify-recorded --require-shipped-smoke` exits 0; a
clone with a deliberate syntax error fails closed and leaves evidence untouched; `validate_package
--section all` reports 5753 checks and 0 failures; unittest runs 27 tests, OK; both scope diffs are empty.

