---
type: Evidence
okf_spec: OKF-PLAN
description: Final fresh read-only handoff review of plan-006's decision package, traceability and validation against 5.1's reviewed evidence (Issue 5.2).
---
# Final handoff review: plan-006 (Issue 5.2)

## Reviewer independence

- **Who I am.** A fresh sub-agent session, commissioned by the plan-006 coordinator.
  - I did not write any plan-006 deliverable, probe, evidence file or resolution text.
  - I am not the Issue 5.1 reviewer.
  - I read the bundle for the first time in this session.
- **Read-only.** I modified, created and deleted no repository file, and made no commit, push or other git write.
- **Scratch space.** All scratch work ran under `/tmp/fh-review.umoj9h`, outside the checkout. It held:
  - the probe logs;
  - a cargo target directory;
  - a mutated copy of `probes/`, with `crates/` and `apps/` symlinked and the root `Cargo.toml`/`Cargo.lock` copied.

  I removed the directory at the end (`ls -d` → no such file).
- **Read-only external queries.** `bd show <id> --json` for the nine follow-up beads, and `gh issue view 7`.
- **Post-review state.**
  - `git status --porcelain` in the worktree is empty, before and after.
  - Root `Cargo.lock` sha256 is `1dafbd410543093dddcd47596849c9701724cb22429da06501c1febd7e9e8145`, unchanged.
  - No `pim-probes-target.*` or `pim-probe-store.*` directories remain in `$TMPDIR`.

## Commit reviewed

`git rev-parse HEAD` = `e8f2bccba68d96b704a691535ea8bf418eb2ee86`.

- Branch: `plan-006-james-dixson-f3ddb6-execute`.
- Execution start: `e0d3abc`.
- 5.1 reviewed commit: `eeaf936`.
- 5.1 resolution: `106c679` and `9c6e10d`.
- 5.2: `e8f2bcc`.

## Verdict

**APPROVE-WITH-CONCERNS. SC6 may discharge.** There is no high or medium finding. The eight findings below are all **low**: wording, scoping and portability fixes that do not make any deliverable claim false, and none crosses a plan boundary. The coordinator may fix them before delivery or carry them as recorded errata. They do not block delivery.

What holds:

- **Probe reruns match the claimed counts exactly** (1070 / 50 / 33 / 88). The S/V/N breakdowns (919/75/74 and 60/22/5) and every per-candidate and sweep tally in validation.md §1.1 match.
- **The configuration sweep is not vacuous.** Two of my own mutations of it failed the target (1 and 18 failures).
- **Traceability counts reproduce independently.**
  - Requirements: 69 = LC 35 + EI 20 + CM 14.
  - Classes: baseline 27, candidate-invariant 21, decision-question 21.
  - Scenarios: 78 = S-LC 45 + S-EI 19 + S-CM 14.
  - Forward and reverse tables have no missing and no extra IDs.
  - Only S-CM-012 has no passing probe case, as disclosed.
  - `traceability_check.py check` passes on my logs, and it rejects a failing-run log.
- **Boundaries hold**, and the 5.1 reviewer's text is byte-intact (hash verified).
- **The post-5.1 changed claims are now true as scoped and are not overstated.** The A2 recommendation's dependence on the OD-14 reading and on A2's by-construction invariance is stated plainly in the ADR.

## Reruns and controls (mine)

All runs were from the worktree root, with `PIM_PROBES_TARGET_DIR` and `PIM_PROBE_NEGATIVE_CONTROL` unset, so every run used fresh-temp mode.

| # | Command | Exit | CASES / result |
| :-- | :-- | :-: | :-- |
| 1 | `bash $B/probes/run.sh lifecycle_models` | 0 | `target-mode: fresh-temp …/pim-probes-target.iC16Lk`; `CASES lifecycle_models=1070`; `run=1070 passed=1070 failed=0`; `PERMUTATIONS folded=11862`; `CFG-SWEEP i2g1 …=8`, `i1g2 …=8`, `i2g2 …=16`. I counted **919 S / 75 V / 74 N** from the `CASE … MODEL` lines (+ CAL-001 + NC-001 = 1070). All 28 TALLY lines equal validation.md §1.1 and lifecycle.md §11.3 |
| 2 | `bash $B/probes/run.sh baseline` | 0 | `CASES baseline=50`; `run=50 passed=50 failed=0` |
| 3 | `bash $B/probes/run.sh compatibility` | 0 | `CASES compatibility=33` (`compatibility-model=13`); `passed=33`; `TALLY-TOTAL declarations=53 satisfies=27 expected-violation=26`; `PERMUTATIONS folded=628` |
| 4 | `bash $B/probes/run.sh edge_models` | 0 | `CASES edge_models=88`; `passed=88`; `PERMUTATIONS folded=31503`; `DEREFS total=0`; I counted **60 S / 22 V / 5 N**. Tallies: I1 8/4/1, I2-imm-key 11/1/1, I2-imm-map 10/2/1, I2-mut-key 11/2/0, I3-key 9/3/1, I3-map 8/4/1 |
| 5 | Temp check after 1–4 | — | No `pim-probes-target.*` or `pim-probe-store.*` dirs remain; `git status` unchanged |
| M1 | Mutated copy: i2g2 row `("S-LC-032", "SNSNVN", 'V')` → `"SNSNSN"` (second occurrence only; expectation flip in the new sweep) | 101 | `CASE S-LC-032[A3-shared@i2g2] FAIL \| UNEXPECTED disposition: declared satisfies observed expected-violation …`; `run=1070 passed=1069 failed=1` |
| M2 | Mutated copy: `Rep::boot` ignores the configuration (`let (iv, gv) = spec_cfg();` → `(1u32, 1u32)`; a semantic mutation) | 101 | `run=1070 passed=1052 failed=18`. Examples: `S-LC-010[A1-shared@i2g1]`, `S-LC-019[A1-shared@i2g1]`, `S-LC-032[A3-shared@i2g1]`, `S-LC-039[A3-shared@i2g1]` and `[A3-local@i2g1]` FAIL. This shows the sweep really binds the swept specs. Without it the declared rows would fail, not pass vacuously. Copy restored, and `diff -r` against the pristine copy was identical |
| T1 | `uv run $B/design/traceability_check.py --help` | 0 | usage `{generate,check} [--logs LOGS]` |
| T2 | `uv run -q --no-project python design/traceability_check.py check --logs <my four logs>` | 0 | `requirements: LC 35/35, EI 20/20, CM 14/14; scenarios: S-LC 45, S-EI 19, S-CM 14 (with probe cases 77, validation-only 1); decision IDs known 44; errors 0` |
| T3 | Same, `--logs /tmp/p6-val/probes` (5.2's logs) | 0 | Identical output |
| T4 | Same, without `--logs` | 1 | `errors 1` (generated section differs; probe cases 0), as traceability.md §1 discloses |
| T5 | Same, with `lifecycle_models.log` replaced by 5.2's NC log | 1 | `AssertionError: lifecycle_models: not a passing run`. The checker rejects failing runs |
| T6 | Own script over grounding.md, scenario-matrix.md, the GENERATED tables and my logs | — | 69 requirements; 78 scenarios; forward and reverse sets equal (no missing, no extra); class counts as above; the only scenario without a passing case is `S-CM-012` |
| T7 | Hash of independent-review.md up to `## Resolution (coordinator` (minus the final newline) | — | `fd7becaf…4e525`. This equals the hash the resolution section records, so the reviewer text is unchanged |

**Workspace and binding parity.** I did not rerun them; nothing looked wrong. I cross-checked the 5.2 artefacts in `/tmp/p6-val/`:

- `provenance.txt`: archive of `9c6e10d`; `CARGO_TARGET_DIR=unset`; lock before = after = `1dafbd41…`; `cleanup_rc=0 exists_after=no`.
- `test.log`: 44 `test result` lines summing to **297 passed, 0 failed, 1 ignored**.
- `parity.log`: `parity: PASS (15 steps identical …)`.
- `results.txt`: fmt, clippy, test and parity all rc 0.

The archive copy `tmp.zk5wjYRV70`, `/tmp/p6-mut.*` and `/tmp/p6-probes-target-mut` no longer exist. `/tmp/p6-probes-target` is retained, as validation.md §1.4 states.

Validation ran on `9c6e10d`, not HEAD. That is sound: `e8f2bcc` adds only bundle documents, `traceability_check.py` and `index.md`, so the production tree is identical.

## Boundary checks (at `e8f2bcc`)

```text
$ git diff --stat e0d3abc -- crates apps Cargo.toml Cargo.lock rust-toolchain.toml scripts examples skills
(no output; rc=0)
$ git diff --stat e0d3abc -- docs/adr            -> (no output)
$ git diff --stat e0d3abc -- crates/pim-py/schema -> (no output)
$ git diff --name-only e0d3abc | grep -v '^docs/plans/plan-006-james-dixson-f3ddb6/' -> (no output)
root Cargo.lock sha256 @HEAD = @e0d3abc = 1dafbd410543093dddcd47596849c9701724cb22429da06501c1febd7e9e8145
probe Cargo.lock sha256 @HEAD = @eeaf936 = df9e137970be412bc411a198ac7ac182020d9b610597bedf42bc0a43ff01ea84
git rev-parse @{u} -> "fatal: no upstream configured"; git branch -r | grep plan-006 -> (none)
```

- **Status lines.**
  - lifecycle-adr, edge-identity-adr and compatibility are `Status: proposed (NOT accepted …)`.
  - decision-package is `proposed (NOT accepted)`.
  - traceability is a "proposed design artefact".
  - policy-matrix defers to the lifecycle ADR's "(**Status: proposed**, not accepted)" (line 8).
  - `grep -rniE 'status: *accepted'` over `design/` returns nothing.
  - An acceptance-language grep over `design/` and `evidence/` finds only negations, or unrelated uses ("any kind is accepted").
- **No acceptance claimed.** Decision-package §2 states that plan approval is not ADR acceptance and that green model tests are not approval.
- **#7.** `gh issue view 7` shows **OPEN**. The decision package says "#7 stays **OPEN**" and gives a scoped implementation remainder in §8, marked "NOT started".
- **No implementation started.** The production diff is empty.
- **No push or upstream write is claimed.** Decision-package §9 says "No push. No upstream or bead write". PD-8 leaves creating a tracker issue to the operator through `/yf-beads-upstream`.
- **Follow-up bugs.** F1–F9 are listed in decision-package §7 with bead ids. `bd show` confirms all nine exist and are open: `pim-jl8`, `pim-fqy`, `pim-pw6`, `pim-7mk`, `pim-2ir`, `pim-xcs`, `pim-iuj`, `pim-71s`, `pim-18x`.
- **Operator decision points** are consolidated in decision-package §6: PD 8 + OD 14 + ED 13 + CD 9 = 44, which equals the checker's "decision IDs known 44".
- **Limitations.** Decision-package §5 includes R5.1-C9: edge identity was evaluated only under A2 + P-SAT. The A3-edge, no-edge-participation and P-SAT-rejection variants are listed as "not modelled".
- **Encryption.** "plan-003 encryption, which remains scoping" appears in §8.4.
- **SC summary** (validation.md §7 and traceability R2):
  - SC2–SC5 are PASS on exit-0 runs, which I reproduced.
  - SC1 is "evidence complete; pending operator decision".
  - SC6 is "Pending final handoff review".

  This is honest. Neither document claims SC6 is discharged.

## Semantic review of the post-5.1 changed claims (`git diff eeaf936 9c6e10d -- $B`)

1. **Configuration-scoped lifecycle claims (lifecycle-adr Revision, Options, Falsifying evidence, OD-1).** True as scoped.
   - Every "0 counterexample" and "no single hide state" claim now carries its configuration (i1g1/i1g2, or explicitly false under issue v2).
   - The sweep table (A1-shared 11/9/10/8, A1-local 5/4/5/4, A2 0 everywhere, A3-shared 0/2/0/2, A3-local 0/1/0/1, A3lw 3/3/2/2) equals my TALLY lines.
   - The disclosure that the sweep rows were declared after observation (lifecycle.md §11.2: first declared equal to i1g1, 32 failures inspected, then pinned) is candid, and correctly frames the sweep as characterisation, not prediction.
2. **A3 restore reverts to derived (S-LC-039, S-LC-032 under issue v2).** True.
   - The model's `npart` for A3 returns `derived(n)` when the override is cleared. My M2 shows these rows depend on the bound spec.
   - lifecycle.md §11.4 trace 2 discloses that the S-LC-032 check text is labelled `LC-18` while convergence holds (see FH-3).
3. **Does the A2 recommendation follow honestly?** Yes, with the caveats the ADR states.
   - The ADR does not use the sweep to strengthen A2 beyond what it shows. Rationale item 0 and §11.5 both say A2's invariance is **by construction**: `npart` for A2 never reads `default_excluded`, which I confirmed in the source.
   - They also say A3's new V results exist only under the re-include reading of LC-17.
   - The cost-based rationale (decoupling from AppSpec versions, `deny_unknown_fields` impact, domain views already existing) is independent of the sweep and unchanged.
4. **OD-14 / LC-17 framing.** Fair overall, with one weakness (FH-2).
   - The ADR presents both readings and says "This ADR records it as an A3 counterexample under the declared check and states the reading as the operator's choice".
   - However, LC-17's grounding text ("exclude→restore is lossless and leaves domain state untouched") reads at least as naturally as the counterfactual reading, under which A3 satisfies.
   - The proposed default ("Re-includes") is exactly the recommended alternative's semantics.
   - Several summary cells repeat "A3 2/1 V under issue v2" without the reading qualifier.
5. **OD-13 / A1-views-only.** Fair. It is a named option, honestly marked "not run as a separate candidate (inferred)".
   - The A1 rejection is reframed as a missing capability.
   - One overgeneralisation: the claim that the remaining A1 V results are "all caused by the per-node hide action writing domain state" includes S-LC-015. My log shows S-LC-015's A1 violation is `excluding blocking edge e1 released W`, which is caused by the absence of edge exclusion, not by a domain-state write (FH-1).
6. **P-SAT definitional statement (ADR D2, PG-1, decision-package D2).** True and adequately scoped.
   - The model's `sat()` takes no participation input under the default policy.
   - The discriminating evidence is correctly named (A1 rows, A1d, ORACLE-001).
   - A production probe with a mutation control is an explicit implementation obligation (ADR item 9; decision-package §8.3).
7. **PG-8 / PG-10 (policy-matrix).**
   - PG-8 is correctly scoped: 3 V under i1g1, 2–3 elsewhere, and S-LC-039 fails in all four configurations, which matches A3lw V at S-LC-039 in every sweep.
   - PG-10 is an accurate description of the recorded semantic.
   - PG-8's and traceability LC-31's evidence lists still name S-LC-033, which is i1g1-specific (FH-7).
8. **Scenario-matrix §7 U10.** Accurate. It adds no scenario ID or renumbering, records the residual uncovered sub-dimensions, and supersedes "HIGH-risk gaps: none" with an explicit addendum.
9. **grounding.md EI-08 annotation.** Accurate against baseline S-EI-017 and S-LC-045, both of which pass in my run. The IDs are unchanged.
10. **edge-identity-adr OD-1/D7 note.** Sound: edge derivation is trivially Included under A3, so clearing an edge override equals A2's restore. The node-side traversal effect is correctly labelled **inferred**, not run.
11. **lifecycle.md §11.** Matches the run output. The interpretation section is labelled inferred.
12. **baseline.rs `lc040`; compatibility.rs `cm002` (a).** Both now assert what their summaries print.
    - `lc040`: "dereference attempt not asserted"; the nonexistent ref path is asserted.
    - `cm002` (a): db + `-wal` + `-shm` hashes are asserted equal.
    - My run prints `db+-wal+-shm bytes unchanged (asserted; files present ["db"])`.

## 5.1 concern discharge

| Concern | 5.1 status | Discharged now? | Evidence (checked by me) |
| :-- | :-- | :-- | :-- |
| R5.1-C1 (high) | resolved | **Yes** | Sweep rerun (1070), M1/M2 controls, claims scoped (semantic review 1–4). Residual wording issues are FH-2 and FH-7 (low) |
| R5.1-C2 (med) | resolved | **Yes** | ADR "What the LC-13 rows do and do not show", D2 P-SAT cell, PG-1, item 9 |
| R5.1-C3 (med) | resolved | **Yes**, with FH-1 | A1 rejection reframed; A1-views-only; OD-13 |
| R5.1-C4 (med) | deferred to 5.2 | **Yes** | traceability.md F1 maps LC-01…LC-35 by ID with clauses, cases, result and decision. LC-02/03/11/29/30/31/32 are dispositioned in §2. Checker passes (T2) and negative controls are recorded. The reviewer's secondary remedy (an ID-level LC table inside the lifecycle ADR) was deliberately not applied; traceability.md §2 discloses why. Acceptable (see FH-5) |
| R5.1-C5 (low) | resolved | **Yes** | grounding.md EI-08 and ADR 0004 rows annotated |
| R5.1-C6 (low) | deferred to 5.2 | **Yes** | validation.md §1.1 S/V/N beside CASES (I reproduced the counts); §1.2 states that NC proves exit propagation only; §1.3 has one mutation per target plus a pristine control, and cites the earlier controls. My M1/M2 add sweep-specific controls |
| R5.1-C7 (low) | resolved | **Yes** | Semantic review item 12 |
| R5.1-C8 (low) | resolved | **Yes** | Bead ids are cited in baseline.md §8, compatibility-baseline.md §10 and decision-package §7; all nine exist and are open |
| R5.1-C9 (low) | deferred to 5.2 (D7 re-checked) | **Yes** | Decision-package §5 "Edge models (R5.1-C9)" lists the unmodelled variants |
| R5.1-C10 (low) | resolved (documented) | **Yes** | baseline.md §1 documents the leak; run.sh runs leave no residue (my check 5) |

## Findings

**FH-1 (low): "all caused by the per-node hide action writing domain state" overgeneralises.**
- **Evidence:** in my rerun, `CASE S-LC-015[A1-shared@i2g2] … LC-13 VIOLATED: excluding blocking edge e1 released W` (and the same for A1-local). This violation comes from A1 having no edge exclusion, so `EdgeRemove` releases waiters. No domain-state write is involved.
- **Affected:**
  - lifecycle-adr.md A1-shared bullet ("These remaining counterexamples (012, 015, …) are all caused by the per-node hide action writing domain state");
  - evidence/lifecycle.md §11.5;
  - decision-package §4.2 D4 ("8–11 V caused by the per-node hide writing domain state").
- **Remedy:** say "caused by the per-node hide writing domain state, plus the absence of edge exclusion (S-LC-015)". The A1-views-only cost list already names S-LC-015 correctly.

**FH-2 (low): OD-14 summary cells present A3's issue-v2 V counts without the reading qualifier; the default reading coincides with A2's semantics.**
- **Evidence:**
  - LC-17's text (grounding.md: "exclude→restore is lossless and leaves domain state untouched") is satisfied by A3 under the counterfactual reading. The ADR concedes this.
  - The A2 "0 V" under issue v2 arises because A2 never applies the spec's `closed` exclusion at all (`npart` for A2 ignores `derived`). A user who configured issue v2 would see closed nodes in A2's default participation view unless a separate domain view hides them.
  - The ADR text is honest: Revision, rationale item 0 and the OD-1 row all say "only under the re-include reading" and "by construction".
  - But these cells state the bare counts:
    - decision-package §3 Lifecycle "A3 2/1 V under issue v2";
    - the bold sweep-table cells in lifecycle-adr.md;
    - traceability LC-24 "A3 2/1 V under issue v2".
- **Affected:** decision-package §3; lifecycle-adr.md sweep table; traceability.md F1 LC-24/LC-17.
- **Remedy:**
  - Add "(re-include reading of LC-17, OD-14)" to those cells.
  - In the OD-14 row, note that the proposed default equals A2's semantics, and that under A2 a spec-level "closed is default-hidden" intent must be expressed as an app domain view.

**FH-3 (low): the probe labels S-LC-032[A3-*@i2*] as "LC-18 VIOLATED" although convergence holds.**
- **Evidence:** my M1 output reads `S-LC-032[A3-shared@i2g2] … LC-18 VIOLATED: final false|Some("closed")`. lifecycle.md §11.4 trace 2 discloses that the label is wrong and that convergence holds, but the raw log, which validation and traceability consume, says LC-18.
- **Affected:** `probes/tests/lifecycle_models.rs` `s032` check text; traceability.md F1 LC-18 row (silent on this).
- **Remedy:** note it in the traceability LC-18 row now, and relabel the check (LC-17 restore expectation) in a future probe revision, with a rerun.

**FH-4 (low): validation.md refers to material outside the bundle.**
- **Evidence:** §2 says "as the brief requires" (three times). §4 says "Re-checked after the commit (see the report)". Neither the brief nor the report is in the bundle, and the plan requires cold-reader portability.
- **Affected:** evidence/validation.md §2, §4.
- **Remedy:** state the requirement inline ("the coordinator's Issue 5.2 instructions required …"). Cite this review's boundary checks at `e8f2bcc` as the post-commit re-check.

**FH-5 (low, accepted deviation): the lifecycle ADR has no ID-level LC table.**
- **Evidence:** the R5.1-C4 remedy asked for both traceability.md mapping and an ADR table. traceability.md §2 explains that the map serves as the table, so the reviewed ADR text stays unchanged.
- **Affected:** lifecycle-adr.md.
- **Remedy:** none required for delivery. Optionally link traceability.md F1 from the ADR's Evidence section.

**FH-6 (low): the preference attribution is stronger than the cited line.**
- **Evidence:** decision-package §2 says "The operator prefers stable edge-instance identity (decision-authority line 15)". Line 15 reads "The issue records a preference for stable edge-instance identity. It is not a decision".
- **Affected:** decision-package.md §2.
- **Remedy:** "Issue #7 records a preference …", matching the source wording.

**FH-7 (low): two A3lw evidence cells are i1g1-specific but unscoped.**
- **Evidence:** traceability F1 LC-31 says "A3lw V on S-LC-033/036/039", and policy-matrix PG-8 cites S-LC-033. Under issue v2 the A3lw V set is 032/036/039 (i2g1) and 032/039 (i2g2); S-LC-033 is then S (lifecycle.md §11.3, my TALLY).
- **Affected:** traceability.md (LC_MAP LC-31 in `traceability_check.py`, then regenerate); policy-matrix.md PG-8 evidence cell.
- **Remedy:** append "(i1g1; see lifecycle.md §11.3 for the other configurations)".

**FH-8 (low, informational): checker behaviour without logs.**
- **Evidence:** without `--logs`, the per-scenario "≥1 passing case" checks are skipped ("with probe cases 0"). Only the generated-section mismatch errors. The checks are Python `assert`s, which are disabled under `python -O`. traceability.md §1 documents the first point.
- **Affected:** design/traceability_check.py.
- **Remedy:** none needed for delivery. Optionally make `--logs` required for `check` and replace the `assert`s with explicit error accounting.

No unresolved high finding exists, so **SC6 may discharge** on this review together with the other SC6 inputs: independent-review.md, validation.md and decision-package.md.

## Resolution (coordinator, not reviewer)

Written by the plan-006 coordinator. Everything above this heading is the reviewer's final message,
unchanged. The sha256 of that text with its trailing newline is
`c6999f2a37a3dca5c66986df0d97ebd0a3064b84f531f724c792f250dd2f6a54`.

All eight findings are low, and the reviewer states that SC6 may discharge. The coordinator chose
**not** to edit the reviewed design or evidence text after the final review, because a changed
claim would have to return to independent review. Instead every finding is carried as an
**erratum**. Each one is listed at the top of `design/decision-package.md`
("Errata from the final handoff review") with the reviewer's remedy, so the operator reads the
corrections before the package itself. The errata only narrow or re-attribute claims; none
adds a new claim.

| Finding | Severity | Status |
| :-- | :-- | :-- |
| FH-1 | low | erratum (decision-package) |
| FH-2 | low | erratum (decision-package) |
| FH-3 | low | erratum; relabelling the probe check is an implementation-plan or next-revision item |
| FH-4 | low | erratum (decision-package) |
| FH-5 | low | accepted deviation (reviewer: no remedy required) |
| FH-6 | low | erratum (decision-package) |
| FH-7 | low | erratum (decision-package) |
| FH-8 | low | erratum (informational) |
