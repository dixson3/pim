---
type: Review
okf_spec: OKF-PLAN
description: Fresh independent adversarial review of the plan-007 capture package, with per-finding resolutions and re-run checks.
---
# Independent review (Issue 3.2)

**Reviewer:** a fresh general-purpose agent with no access to the producing session's context,
instructed to be adversarial and read-only (writes only under /tmp; bd only through the
package's confined harness). **Reviewed range:** `9f97cd5..83cec38` on
`plan-007-james-dixson-fe4b4c-execute` (base 9f97cd5 = approved plan on local main).
**Verdict:** APPROVE-WITH-FINDINGS, 1 high / 5 medium / 5 low. The report is reproduced verbatim
below; one host temp path was redacted for portability (marked `[redacted]`). Resolutions follow.

## Report (verbatim)

### plan-007 independent review (read-only, adversarial)

**Verdict: APPROVE-WITH-FINDINGS.** One HIGH finding (F1) must be resolved before delivery under SC6.

Reviewed: worktree branch `plan-007-james-dixson-fe4b4c-execute`, range `9f97cd5..83cec38` (6 commits). Pinned source: yoshiko-flow `8c97581e`.

#### Checks performed

| Check | Method | Result |
| :-- | :-- | :-- |
| Unit tests (performed) | `env -u VIRTUAL_ENV uv run --no-project python -m unittest discover -s probes -p 'test_*.py'` | exit 0, 39 tests OK |
| Validator (performed) | `validate_capture.py --section sources/contracts/baseline/all` | all exit 0. `all`: 0 errors, 3 warnings (R-02, R-05, R-11 measured-consistent while citing a scenario with unmatched checks) |
| Diff scope (performed) | `git diff --name-only 9f97cd5..HEAD` | 148 files, all under the plan bundle (capture 10, evidence 125, probes 13). No production change |
| External repo (performed) | `git -C yoshiko-flow rev-parse HEAD; status --porcelain` | `8c97581e…`, porcelain empty |
| Inventory completeness (performed) | Scripted scan of every tracked in-boundary file at the pin for a `bd` token vs `call-sites.json` paths | 1 file with a token and no rows: `.gitignore` (documented in source-scope.md) |
| Line-level spot-check (performed) | Regex for bd literals and wrappers in 11 code files, compared with row lines | 0 missed invocations. The only unmatched lines are wrapper `def` lines and Rust status helpers whose real calls are captured (e.g. `plan_manager.py:3865`, `preflight.rs:663`) |
| Adjudications (performed) | Read all 12 entries, which yield 20 `A-` rows. Read 24 `R11-historical` rows in context | Adjudications are sound. R11 mislabels current text as historical (F7) |
| Contract excerpts (performed) | Recomputed sha256 and searched the pinned file for each of the 128 excerpts | 128/128 hashes match and excerpts are present |
| Contract semantics (performed) | Read source for CC-A-03, A-13, A-16, A-17, A-21, A-29, B-06, B-08, B-12, B-24, C-17, C-21, D-01, D-21, D-22, D-25 | Contract rows are accurate. Synthesis errors found (F1, F3, F4) |
| Reproduction (performed) | Package harness, `--repeats 1`, 8 scenarios | Check vectors match retained evidence for all 8 |
| Normalization (performed) | Read `normalize`/`order_insensitive`, diffed retained repeats | 11/33 scenarios are exact-unstable but order-insensitively equal (array ordering). This is not carried into requirements (F6) |
| Non-beads basis (performed) | Compared NB-1..NB-6 with `apps/guidance.toml` and `apps/provenance.toml` | Mostly accurate. NB-4 misuses `elaborates` (F9) |
| Portability (performed) | Searched the bundle for host paths | Host temp path in check `actual` values (F10) |

#### Findings

| ID | Sev | Category | Finding | Evidence | Recommendation |
| :-- | :-- | :-- | :-- | :-- | :-- |
| F1 | high | baseline interpretation / tuning | Open epics in `ready` were reclassified as an "over-specified check" (revision R1). R-11/R-05 are labelled measured-consistent. The consumer's documented loop disagrees: it claims beads from `ready` under `${EPIC}` and ends only "when `bd ready` is empty", while container epics are closed only by the §6.4 cascade. An open child epic in `ready` contradicts that. The package's own definition of measured-consistent ("bd behaves as the consumer expects") does not hold. The validator warned and the warning was accepted. | yoshiko-flow `skills/yf-plan/agents/coordinator.md:49-51,265-268`; `interpretation.json` S-F5-01 ("must also expect epics in ready"); `scenarios.json` revisions R1; `requirements.md` "Validator warnings (accepted)" | Relabel R-11 (and R-05 where it applies) as measured-mixed. Record "open epics enter ready" as a measured divergence. Add a scenario with a child epic under a parent to confirm. |
| F2 | medium | baseline interpretation (omission) | S-F6-01: closing the `Begin:` wrapper **auto-closed the poured molecule root** with `close_reason: "all steps complete"`. This shows in all 3 runs (2 retained + repro). Interpretation, requirements and handoff are silent. yoshiko-flow says "No bead is ever auto-closed" and expects the §6.4 cascade to close the molecule. This is a substantive graph effect relevant to #23 (derived or automatic completion). | `raw/S-F6-01/run-{1,2}.json` `state_after`; `/tmp/p7-review/repro/raw/S-F6-01/run-1.json`; yoshiko-flow `skills/yf-plan/spec/phases.md:95`, `coordinator.md:36` | Add it to interpretation and to the measured divergences. Add a #23 question on automatic container completion. |
| F3 | medium | requirement strength (bd behavior as requirement) | R-08 "Close refuses nodes with open blockers" is **required**, and handoff item 4 says "yf-plan depends on this ordering". The source says the opposite: the consumer checks gate-before-close itself, and the bd refusal is a backstop that is not relied on. CC-D-22 calls a non-refusing close incidental. R-33 (deferral by `close -r` of blocked beads) also needs close *not* to refuse. | `consumer-contracts.json` CC-A-16 `incidental`; yoshiko-flow `plan_manager.py:6139-6152`; `requirements.json` R-08, R-33 | Downgrade R-08 to optional or convention. State that the requirement is the ordering the consumer enforces, not a bd refusal. Correct handoff item 4. |
| F4 | medium | baseline interpretation | S-F10-03 is labelled "diverges-from-consumer". The scenario's check (`error` key truthy) does not reflect the cited consumers. CC-D-01 (`beads_init.rs`) maps "no `.beads` and no doc" to `not_initialized`. CC-C-17 (hygiene) treats any non-zero status as unhappy. Neither is "keyed only on JSON". The divergence comes from the scenario design. | `beads_init.rs:155-165`; `beads_hygiene.py:190-202`; `interpretation.json` S-F10-03; `requirements.md` divergence #7 | Relabel as matches-consumer (CC-D-01) and remove it from the divergence list, or name a real consumer that would fail. |
| F5 | medium | env-conditioned measurements presented as version facts | (a) S-F1-04 "plain list does not truncate at 50" contradicts bd 1.3.1's own help (`--limit … (default 50…)`). The package does not mention this contradiction or explain it. The result may depend on the harness environment (`env -i`, `BD_NON_INTERACTIVE=1`, fresh HOME config). (b) S-F2-04: the refusal follows the help's stdin-is-not-a-TTY rule. The harness also forces `BD_NON_INTERACTIVE=1`. Neither condition is recorded with the result. | `evidence/bd-1.3.1-help/cmd-list--help.txt:39`, `cmd-close--help.txt:3-8`; `capture.py` `env()`; `requirements.md` divergences #3, #6; `handoff.md` "Version-specific" | Qualify both as "observed under harness env X". Note the help contradiction. Keep consumers' explicit limits as the requirement. |
| F6 | low | normalization / determinism | Array order in `list`/`show`/`dependencies` output differs between repeats in 11 scenarios (exact-unstable, order-insensitive-stable). The data is retained. Requirements and handoff never state that bd row order is unstable, or whether any consumer depends on order (e.g. `[0]` selection). | `run-summary.json`; S-F6-01 `wrap` dependency order swapped between runs | Add a note: ordering is not stable in 1.3.1 embedded mode, and state what consumers assume about order. |
| F7 | low | inventory dispositions | Rule R11 ("historical wording") marks current consumer text as historical because of words like "legacy"/"removed". Examples: hygiene restore (`skills/yf-beads-hygiene/SKILL.md:210`, `SPEC.md:54`), the current `bd close -r` tombstone in `UPSTREAM_TRACKING.md:18`, and the current coarse status check at `preflight.rs:823`. Contracts still cover these behaviors, so the impact is counting only. | `call-sites.json` R11 rows (24) | Adjudicate the R11 rows by hand, or list "R11 false positives" under known_gaps. |
| F8 | medium | isolation claim accuracy | isolation.md says a failed routing check raises "before any mutation". `init()` runs `bd metrics off` and `bd init` (both writes) **before** `verify_routing`. The docstring has the same inaccuracy. Safety is still provided by the kernel write-deny and `env -i`, which are in place before the first bd call. The claim is wrong, but the system is safe. Related limits: the network control tests TCP loopback only, not unix sockets. `REAL_HOME` comes from `Path.home()` (the HOME env var), so a parent with HOME overridden would retarget the read-deny and the base check. | `capture.py` `init()`, `REAL_HOME`; `isolation.md` §2; `test_capture.py` `test_failed_init_aborts…` asserts `["metrics","init"]` | Reword to "before any further command". Derive the real home from `pwd.getpwuid`. Add a unix-socket denial control or state it as a limit. |
| F9 | low | non-beads counterexample | NB-4 links guidance rule R2 to provenance claim C via `elaborates`. The shipped `elaborates` is guidance→rule within the guidance app. The cross-app edge is hypothetical but presented as grounded in the shipped AppSpecs. | `apps/guidance.toml:53-57`; `non-beads-scenarios.md` NB-4 | Mark the edge as hypothetical or use an unnamed cross-app edge. |
| F10 | low | portability | Check `actual` values are not normalized and contain a host temp path (`[redacted]/…/plan007-s-f6-03-…`). | `evidence/baseline/raw/S-F6-03/run-{1,2}.json:72`; `results.json:6468` | Apply `sb.normalize` to the `actual` values in checks. |
| F11 | low | overfitting | Some library-capability rows carry beads-specific shape: R-18 (the "Begin:" wrapper and gate structure), R-11 ("unclaimed, non-gate"). The notes hedge this, but the statements read as universal. | `requirements.json` R-11, R-18 | Split each into the general capability and the beads app policy. |

#### Reproduction

I ran `probes/run_scenarios.py --repeats 1 --only S-F6-01 S-F3-05 S-F1-04 S-F5-03 S-F2-02 S-F10-03 S-F2-04 S-F3-02` (exit 0) into `/tmp/p7-review/repro`.

- **Check vectors:** all 8 scenarios match both retained runs exactly. For example, S-F6-01 `[T,F,T,T,T,F,T]`, S-F1-04 `[T,F,T,T,T,T]`, S-F3-05 `[F,F]`.
- **Exact normalized transcript vs retained run-1:**
  - Identical for S-F3-05, S-F2-02, S-F10-03, S-F2-04, S-F3-02.
  - S-F6-01 and S-F1-04 differ only in array order (order-insensitive equal).
  - S-F5-03 is not even order-insensitively equal: the default `gate list` page returns a different set of 50. This supports the "unstable page" claim.
- **Key claims confirmed:**
  - The pour wrapper is `issue_type: gate` and is never in ready.
  - A blocked close is refused, with the stated message.
  - An uninitialized `status --json` exits 1 with empty stdout.
  - An id-less close is refused.
  - Epic→task and task→epic edges are both accepted.
  - The molecule auto-close (F2) also reproduced.

#### Not checked

- Installed-skill divergence hashes (`source-manifest.json` installed[]). I did not re-read operator home skill roots.
- The `web/` "duplicate" exclusion rationale. I did not compare it with the skill text.
- Contracts outside the 16 I sampled. Group-level `open_questions`.
- Scenarios not reproduced: 25 of 33. The 3 not-run scenarios (S-F4-03, S-F10-04, S-F10-05) are accepted as explicit unknowns. The S-F10-05 rationale (no bd behavior beyond per-call close) is plausible but unverified for multi-id `bd close a b c` partial failure.
- Seatbelt violation logs. I ran no process/IPC tracing beyond the package's own tests.
- #29/#31 upstream state (gh not run, per instructions).
- Side effect of the sanctioned unittest command: it (re)creates a gitignored `probes/__pycache__/` in the worktree. Nothing else was written outside `/tmp/p7-review/`.

## Resolutions

| Finding | Severity | Resolution | Evidence | Status |
| :-- | :-- | :-- | :-- | :-- |
| F1 | high | Accepted. "Open epics in ready" is now a measured divergence. R-11 and R-05 relabelled measured-mixed; R-11 split into general capability vs beads policy. New scenario S-F3-06 (revision R6) confirms containers in ready at every nesting level and finds `ready --parent` recursive. S-F5-01 verdict changed to diverges. The validator now derives divergence from interpretation verdicts and **rejects** (no longer warns about) a measured-consistent row citing a diverging scenario. | `capture/requirements.json` R-05, R-11; `evidence/baseline/raw/S-F3-06/`; `interpretation.json` S-F5-01, S-F3-06; `probes/validate_capture.py` check_requirements | resolved |
| F2 | medium | Accepted. Molecule auto-close (`all steps complete`) added to S-F6-01 interpretation, divergence list item 2, new R-35 and a #23 question (handoff 7a). S-F3-06 shows plain epics do not auto-close. | `requirements.md` divergences; `handoff.md` 7a; R-35 | resolved |
| F3 | medium | Accepted. R-08 downgraded to optional: the requirement is consumer-enforced ordering; bd refusal is a backstop. Handoff item 4 corrected. | R-08; `handoff.md` item 4 | resolved |
| F4 | medium | Accepted. S-F10-03 relabelled matches-consumer (revision R5); check retained and documented as mis-specified; removed from divergences; R-28 measured-consistent with the wedged case still unknown. | `scenarios.json` R5; `interpretation.json` S-F10-03; R-28 | resolved |
| F5 | medium | Accepted. S-F1-04 and S-F2-04 qualified as harness-environment observations; the help's 'default 50' contradiction is stated and left unexplained; consumers' explicit limits remain the requirement. Not re-measured with a TTY (the harness is non-interactive by design). | R-04, R-10; `requirements.md` items 5, 8; `handoff.md` Version-specific | resolved (qualified) |
| F6 | low | Accepted. New R-36 (no reliance on row order) with measured counts: 10 of 34 scenarios differ only in order, S-F5-03 in content. Whether every consumer avoids order dependence is stated as not established. | R-36; `results.json` per-scenario stability flags | resolved |
| F7 | low | Accepted as a documented scanner limit: R11 false positives listed in `call-sites.json` known_gaps with the reviewer's examples; counts only; behaviors covered by contracts. Rows not re-adjudicated. | `call-sites.json` known_gaps[7] | resolved (documented) |
| F8 | medium | Accepted. isolation.md and the capture.py docstring corrected: init writes precede the routing check and are confined by the kernel profile; routing check is defense in depth. Real home now from `pwd.getpwuid`. Unix-socket denial control added with a differential (profile minus network deny connects; full profile refuses). | `probes/capture.py`; `probes/test_capture.py::test_unix_socket_connect_is_denied`; `evidence/isolation.md` | resolved |
| F9 | low | Accepted. NB-4 now states the cross-app edge is hypothetical and that `elaborates` is guidance→rule within the guidance app. | `capture/non-beads-scenarios.md` NB-4 | resolved |
| F10 | low | Accepted. Runner normalizes check `actual` values and re-sanitizes retained raw files at summarize time; validator rejects `/Users/` or `/var/folders/` anywhere in raw files. | `probes/run_scenarios.py` HOST_SANDBOX_RX; `validate_capture.py` baseline | resolved |
| F11 | low | Accepted. R-18 and R-11 statements split into "general capability" and "beads app policy on top". | R-11, R-18 | resolved |

**Unresolved high findings at delivery: none** (pending the confirmation pass below).

## Post-resolution checks

Run 2026-10-25 from the worktree root after all resolutions:

| Check | Command | Result |
| :-- | :-- | :-- |
| Validator, every section | `uv run --no-project docs/plans/plan-007-james-dixson-fe4b4c/probes/validate_capture.py --section {sources,contracts,baseline,requirements,docs,all}` | exit 0, 0 errors, 0 warnings each |
| Negative controls | `uv run --no-project python -m unittest discover -s docs/plans/plan-007-james-dixson-fe4b4c/probes -p 'test_*.py'` | 40 tests OK (16 isolation, 24 validator) |
| Diff scope | `git diff --name-only 9f97cd5 -- . ':!docs/plans/plan-007-james-dixson-fe4b4c'` | 0 files outside the bundle |
| External source unchanged | `git -C <yoshiko-flow> rev-parse HEAD; status --porcelain` | `8c97581e…`, porcelain empty |
