---
type: Review
okf_spec: OKF-PLAN
description: 'Independent read-only semantic review of plan-008 at d03c799 - verdict APPROVE-WITH-CONCERNS (no high findings; five medium fairness/overclaim findings in the ADR and decision package to resolve before acceptance).'
---
# Independent semantic review: plan-008

Reviewer: a fresh, read-only reviewer agent. It did not write any part of plan-008 or this bundle and was not part of its execution. It changed no file. It deleted only the gitignored `probes/__pycache__/` created by its own unittest run, as instructed. It ran no bd, gh, herdr or git write command and opened no real store. Builds and scratch stores were under `/tmp`.

The coordinator (main session) wrote this file from the reviewer's returned text without changing the review body. The resolution record is appended after the review under "Resolutions".

## Reviewed revision

- HEAD: `d03c799a906c46a55765796caef62198507d2e4e` (branch `plan-008-james-dixson-c340b7-execute`).
- `git log --oneline main..HEAD` (9 commits): `d03c799`, `9967249`, `71ae0bf`, `1ef0020`, `e16cbef`, `9e2a271`, `29c3f67`, `10e1461`, `2e66678`, `e868f74` (the last is the execution brief; `main..HEAD` excludes the merge-base).
- `main` is now `141f266`, not `1caa5e6`. `HEAD..main` holds three bookkeeping commits (`ca0d2b8`, `534ac7a`, `141f266`) that touch only the bundle's `plan.md` and `log.md`. `git merge-base main HEAD` = `1caa5e6`, so the three-dot range is unaffected.
- `git diff --name-only main...HEAD`: 62 paths, all under `docs/plans/plan-008-james-dixson-c340b7/`. Filtering out that prefix leaves nothing (`grep -v` exit 1).
- `git diff --stat 1caa5e6 HEAD -- crates apps Cargo.toml Cargo.lock docs/plans/plan-006-james-dixson-f3ddb6 docs/plans/plan-007*` is empty: production files, the root manifest and lock, and plan-006/007 are untouched. `a2c2679:crates` = `1caa5e6:crates` = `2793bf2e…`, so the ADR's pin holds.

## Verdict

**APPROVE-WITH-CONCERNS.** The measurements are real. Current-library results call shipped pim APIs and observe what they claim, and every source-level claim I checked is correct. I found no fake measurement and no conclusion that the evidence contradicts.

Five medium findings (RV-1..RV-5) are about fairness and overclaim in the ADR and decision package. Three tilt the comparison toward V-rich. The other two overstate the C-register "tears" result and present the universality census as a measurement. None of them reverses a recommendation, but the confidence statements and two cost-table rows should be corrected before operator acceptance.

## Measurements

| Command | Exit | Note |
| :-- | --: | :-- |
| `git status --short` (before) | 0 | empty |
| `PIM_PROBES_TARGET_DIR=/tmp/pim-p8-review-target bash BUNDLE/probes/run.sh` | 0 | 5 suites; 1,993 results (250/387/449/372/535); 0 fail; mandatory measurements 10/10, 8/8, 8/8, 7/7, 9/9; negative controls 17/17, 20/20, 21/21, 16/16, 7/7; every evidence file "up to date (hashes match)"; "checkout git status unchanged by the run" |
| `env -u VIRTUAL_ENV uv run --no-project BUNDLE/probes/validate_package.py --section all` | 0 | coverage, evidence, comparison and report all ok |
| `env -u VIRTUAL_ENV uv run --no-project python -m unittest discover -s BUNDLE/probes -p 'test_*.py'` | 0 | 36 tests OK; `__pycache__` removed afterwards |
| `PIM_PROBE_NEGATIVE_CONTROL=NC-12-1 cargo test --test baseline` (direct) | 101 | exactly 1 fail: R-B-S38-a (expected `hidden:["la"]`, observed `[]`) |
| `PIM_PROBE_NEGATIVE_CONTROL=NC-14-1 cargo test --test views_only` (direct) | 101 | exactly 1 fail: R-V-R-S42-c |
| `PIM_PROBE_NEGATIVE_CONTROL=NC-16-1 cargo test --test classes` (direct) | 101 | 2 fails: R-C-D-S49-a and R-C-R-S49-a (flipped to `class:"done"`, observed `null`) |
| `PIM_PROBE_NEGATIVE_CONTROL=NC-09-2 cargo test --test merge_history` (direct) | 101 | 6 fails: R-H-{B,V,P,D,CD,CR}-S26-c (flipped to `effects:1`, observed 0) |
| `git status --short` (after) | 0 | empty |

## Findings

| ID | Severity | Basis | Finding | Recommended resolution |
| :-- | :-- | :-- | :-- | :-- |
| RV-1 | medium | measured: `probes/tests/views_only/rich.rs:746-772`; R-V-R-S12-b; `design/decision-package.md:80`; `design/lifecycle-adr.md:84` | **V-rich hides t2 in S-12 with a domain deferral the oracle doesn't provide for.** The probe writes `update("t2","deferred",by planner)` before taking its journal fingerprint, then reports `writes: 0`. S-12's frozen fixture has no deferral delta (S-04, S-34 and S-48 do), and its representation_freedom says "without per-object writes". The cost row "exclude a record with its incident edges: V-rich 0" therefore leaves out the one write V needed to hide t2, while P's "3" includes its exclusion. The ADR's flat "V never writes a lifecycle or per-object field to hide a record" is overstated given this pattern. | Restate the V-rich cost as "1 domain transition (not hide-only) + 0 for coupling", or "not offered". Qualify the ADR §4 sentence to say V hides unfinished records only through oracle-permitted domain state (S-04 representation_freedom) or agent-local `id_in` narrowing. |
| RV-2 | medium | measured: `participation/scen_*` R-PD-{P,D}-S29-a-decision-conflict exist; no V-rich equivalent (only R-V-R-S29-a/b/c, R-H-V-S29-*); `merge_history/conflicts.rs:97-113`; `decision-package.md:85`; `lifecycle-adr.md:155` | **P/D are charged with a hazard V shares but was never tested for.** P/D get a "silent LWW loser" variant for two concurrent decisions on one object. V-rich's shared view definition (AD-2) is one journaled `def` prop that also merges by per-field LWW, but no test makes two concurrent `vdef_set` calls on the same view. The decision package lists V-rich's torn/dangling exposure as "none" and the ADR presents silent override as a P-specific cost. | Add the same-view concurrent-redefinition case for V-rich, or disclose that AD-2 view definitions carry the same silent-LWW hazard. Update the cost row and ADR §5.3 to match. |
| RV-3 | medium | measured: R-PD-D-S39-b (`participation/scen_b.rs:842`) vs R-V-R-S39-b and R-H-D-S39-b (pass); `lifecycle-adr.md:171`; `decision-package.md:85` | **D is charged with a modelling choice V-rich was spared.** V-rich gets an app-status-only interpretation (`Interp::AppStatus`), so its views don't depend on the core register. The D model derives from library `effective_status`, so R-PD-D-S39-b records that D "reads the core close register". That is a property of this D implementation, not of D. Under the LS-3 write contract, R-H-D-S39-b shows D works without any core Close. The ADR (§5.4) and the cost table still count it against D. | Drop R-PD-D-S39-b from D's costs or relabel it a model-implementation choice; cite R-H-D-S39-b alongside it. |
| RV-4 | medium | measured: `classes/scen_b.rs:216-220`; R-C-R-S28-a-torn and R-H-CR-S28-a detail ("status converges by core-close precedence"); `lifecycle-adr.md:192`; `capture/contracts.md` MG-5 | **The C-register tear depends on core-close precedence, which AD-6 removes.** The measured tear happens because status converges by MG-2 (core Close outranks `props.status`) while the register converges by per-field LWW. If status were app state only, as the ADR proposes (LS-3/AD-6), each status+register batch is contiguous and both fields would pick the same LWW winner, so this pair would probably not tear. The ADR says "the register tears under concurrent locally-consistent transitions" without that condition. Rejecting C-register still stands on R-C-R-S30-b (register vs state), R-C-R-S22-b-drift (bypass by shipped verbs) and R-C-R-S32-c-migration. | State that the S-28 tear is conditional on MG-2, and rest the C-register rejection mainly on the drift, migration and redundancy evidence. |
| RV-5 | medium | measured: `classes/scen_b.rs:1572-1603` (census); `classes/c_derived.rs:68-71` (CM-U); `lifecycle-adr.md:177` | **"Universality is rejected by measurement" overstates the census.** The census counts records that the frozen class table CM-1 leaves unmapped, so it reproduces the table by construction. The forced variant applies a probe-authored table (CM-U: superseded becomes done). The rejection is sound, but it rests on a semantic argument (NB-1/NB-2/NB-3: superseded is not completed, re-assessment re-crosses) illustrated on fixtures, not a discriminating measurement. A universal taxonomy with a "not-applicable" class was not considered. | Reword to "counterexamples on the frozen fixtures show…". Note that a universal class with an n/a member reduces to optional classes. |
| RV-6 | low | measured: `history.rs:1373-1385` (S-58.c `claims_exactly_once` literal); `baseline.rs:2338-2343` (S-36.d `separate_apis: true` literal); `history.rs:755-758` (S-35.e `cutoff`/`wall_clock_used` literals); `rich.rs:2312-2331` (S-42.f counts the probe's own clauses); `conflicts.rs:569-575` (`retry_linked_to_intent: false` literal); `classes/scen_b.rs:211-215` (R-C-D-S28-a-torn `invalid_*: false` literals) | **Some fields are by-construction literals reported as measurements.** Each listed result has one or more literal fields; the other fields in each are genuinely observed, and only R-H-B-S58-c, R-B-S36-d and R-V-R-S42-f are cited. The views_only README lists some by-construction cells but not S-42.f, S-58.c or S-36.d. | Label these fields by-construction in their notes, or drop them from the compared value. |
| RV-7 | low | measured: `src/lib.rs:213-306` (`Suite::emit` flips the expected value only) | **Negative controls only prove a comparison isn't vacuous.** They flip the expectation, as the plan specified, so they show the comparison runs. They cannot catch a literal observation. Behaviour sensitivity is shown separately: non-zero effect counts (R-H-B-S58-a = 1, R-H-B-S32-e = 1, R-H-B-S28-d close = 1) prove the counting sink is live, so zero-effect results aren't vacuous. | Say in the probes README that controls guard the comparison, not observation sensitivity. Optionally add one behaviour-mutating control. |
| RV-8 | low | measured: `participation/scen_a.rs:603-619`; `lifecycle-adr.md:157` | **P's cross-namespace refusal follows from the model's own design.** P is refused (R-PD-P-S12-b-atomic) because the model stores edge decisions on the from-node. Shipped `Store::apply` is single-namespace, which is a real limit, but the cost is partly that design choice. MG-7 discloses this; ADR §5.3 doesn't. | Tag it as a cost of the representation, given the missing edge-level Set (MG-7/MG-9). |
| RV-9 | low | inferred: `evidence/isolation.md` header "at HEAD 10e1461"; `lifecycle-adr.md:263` | **Two stale statements.** `isolation.md` is an Issue 1.2 snapshot: its runs table records the pending-suite exit 1 and it has no final-HEAD entry. My checks confirm its claims still hold at d03c799. ADR §6 still says "the independent review … has not yet run". | Add a final-HEAD line to isolation.md. Update ADR §6 to cite this review. |

## 1. Fairness to views-only (R1)

- **No hidden participation in V-rich.**
  - The model is pure functions over a projection snapshot (`views_only/model.rs`; no `Op`/`apply`).
  - Shared view definitions in `vdefs` never use `id_in` (`rich.rs:1249-1265, 1495-1502, 1590-1604, 1756-1778`).
  - `id_in` hiding appears only in agent-local files, and the code scans the journal to confirm they never get there (S-13.e, S-41.c).
  - Shared per-object override is honestly reported as unsupported by design (S-13.a-c, S-14).
- **The exception is RV-1.** S-12 hides t2 with a deferral the oracle doesn't provide for there. S-04, S-34 and S-48 do grant the deferral in frozen form. That grant is a frozen concession to V (the plan-006 A1 pattern under a "domain reason" label); it is disclosed, not hidden.
- **V-shipped `unsupported` cells are real library limits.** Checked: `ListArgs` (`crates/pim-app/src/node.rs:162-185`) has kind, status, labels-all, stamp, open/closed and limit, with no negation, edge predicate or id exclusion. Negation is rejected (S-42.a). There is no history API or diagnostics surface.
- **Oracles.** I found no edited oracle: `oracle-amendments.md` is empty and the validator enforces that. Candidate-declared expectations are disclosed in the suite READMEs. The asymmetries in RV-2 and RV-3 come from candidate-side additions and model choices, not the frozen oracles, and they favour V.
- **Is the recommendation supported?** Rejecting universal classes, the single I/A/E axis and C-register is well supported (after RV-4 and RV-5 rewording). "V as visibility" is supported by the model. "Not D" rests on its mapping layer, the hazards it inherits from P, and redundancy with V-rich. That stays reasonable after RV-3 but loses one argument. The ADR's moderate and low-to-moderate confidence statements are appropriate. RV-1 and RV-2 slightly overstate V's advantage over P on cost and conflict exposure.

## 2. Layer integrity (R2)

- I read the code behind 23 results (table below). Current-library results call shipped APIs: `NodeCommand::{Close,Reopen,Rm}`, `w.app(...)` (app verbs through pim-app), `ListArgs`, `readiness_with`, `SqliteJournal::schema_version`, `GitJournal::append`, `run_edge_in(EdgeRm)`, `Store::rebuild`, and real two-replica SQLite/git exchange.
- Candidate-model results run on real scratch stores, with readiness from the shipped `readiness_with`.
- By-construction fields are listed in RV-6.
- The ADR keeps the layers apart: §3 tags, §6 "All V-rich/P/D/C passes are candidate-model; none ships today", and `[candidate-model:]` tags on LS-2/LS-3/LS-5. I found no candidate-model pass described as shipped capability.

## 3. Source-backed claims

| Claim | Verdict | Source |
| :-- | :-- | :-- |
| Core Close takes precedence over `props.status` in `effective_status` | true | `crates/pim-core/src/appspec.rs:562-570` |
| The issue `close` verb writes only core Close | true | `apps/issue.toml:178-187` (`set = {status="closed"}`) → `appcmd.rs:170` → `node.rs:277-283` returns `vec![Op::Close]` |
| `Store::apply` batches within one namespace | true | `store.rs:277` (`apply(&mut self, ns: &Namespace, …)`) |
| `app bind` dispatches a Close effect | true when a binding already exists (a rebind) and an `on_close` trigger is registered | `config.rs:546-569` (`retire_binding` → `Op::Close{"rebound"}`) |
| `set_appspec` is not journaled | true | `store.rs:202-215` (in-memory only) |
| Only Close and GateResolved events exist | true | `trigger.rs:58-63, 167-185` |
| No operation identity | true | iota fields; `ApplyReport` counts only |
| `GitJournal::append` accepts duplicates | true | `pim-git/src/lib.rs:402-` (no presence check); measured R-H-B-S26-a-git |
| Equal lamport ties go to replica id | true | `model.rs:14-22` (derived `Ord` on `(lamport, replica)`); `merge.rs:227` |
| `rebuild` dispatches nothing | true | `store.rs:252-264`; `trigger.rs:17-19` |
| Concurrent binds resolve by wall clock | true | `config.rs:20-22, 912` |

No false claims found. Overstatements are listed in RV-1 to RV-5.

## 4. Universality and Active (R3)

- **The counterexamples are real.**
  - Guidance has no progress semantics: superseded r1 stays recallable (R-B-S02-a); claim re-assessment re-crosses as a normal path (R-C-D-S50-a); retracted is not done (R-C-D-S35-c).
- **The single-axis argument is logically sound.** S-48.f measures (class, visibility) pairs and encodes them on one Included/Active/Excluded axis (`classes/scen_b.rs:1310-1448`). A hidden in-progress t6 needs both Excluded and Active, which one axis cannot hold. The hypothetical I/A/E register (`:1454-1497`) is disclosed as hypothetical and written through the real `Store::apply`.
- **Conclusion.** The evidence justifies rejecting universal classes and the single axis, with the wording fix in RV-5.

## 5. Merge, history and events (R5/R6)

- **Arrival orders.** Both orders are exercised: observers are fed `[a,b]` and `[b,a]`, plus one git fork per order (`conflicts.rs:430-470`).
- **Duplicate vs retry.** Duplicates are re-appended through the real `Journal::append`, on SQLite (`conflicts.rs:310-366`) and on git (`:368-411`). The SQLite journal key returns `conflict`; git accepts the raw duplicate. A distinct retry produces new stamps (S-27.a).
- **Zero-effect replay.** Rebuild, fold and sync run with a live counting sink, which is proven live by non-zero counts elsewhere (R-H-B-S58-a = 1, R-H-B-S32-e = 1).
- **Logical cutoffs.** S-35.e-merge compares a lamport prefix with the observed stamp-set prefix after merging a concurrent equal-lamport write, using real folds (`history.rs:763-795`).
- **Pinned spec interpretation.** Taken from the `_config` prefix (SB-PIN).
- **No exactly-once claim.** EV-5 and S-58.c state at-most-once. "No wall clock" in S-35.e is a by-construction field (RV-6).
- **Non-exhaustiveness** is stated (contracts §8).

## 6. Negative controls

I ran NC-12-1, NC-14-1, NC-16-1 and NC-09-2 directly. Each exited 101, and its only `fail` results were the flipped assertions, tagged with the control id (Measurements table). `run.sh` verified all 81 controls. Limitation: see RV-7.

## 7. Scope and isolation (SC6, R4)

- **Bundle-only diff confirmed** (Reviewed revision). Production files, the root `Cargo.lock` and plan-006/007 are unchanged. `git status` was unchanged by every run.
- **No real-store access in code.** No `.beads`, `HOME` or `Command::new` references. Every store lives under `probe_tmp()`/`scratch()` (`src/lib.rs:31-60`). The plan-006 fixtures are hashed but never opened (R-H-B-S38-e-plan006).
- **`isolation.md` is accurate but dated** (RV-9).
- **Downstream issues are interface obligations only.** #24, #25, #8, #26, #27 and #28 appear only as obligations (`decision-package.md` handoffs; `contracts.md` §6). #29 and #30 are deferred.
- **Statuses.** The ADR says `status: proposed` in both frontmatter and body and says plan completion does not accept it. #7 and #29 are stated OPEN.

## 8. Commands run

See the Measurements table. All exits were as expected: run.sh 0, validator 0, unittest 0, direct controls 101, git status empty before and after.

## Sampled results

| Result id | Layer | Verdict | Code location | Confirmed? |
| :-- | :-- | :-- | :-- | :-- |
| R-B-S38-d | current-library | pass | `baseline.rs:2403-2488` | yes: shipped close/reopen/app close and `show().effective_status` |
| R-B-S38-a | current-library | pass | `baseline.rs:2454` | yes; NC-12-1 flips it |
| R-B-S39-a | current-library | unsupported | `baseline.rs:2490-2499` | yes: last op is `Close` (matches `node.rs:277-283`) |
| R-B-S36-d | current-library | pass | `baseline.rs:2333-2343` | partly: schema_version and app_hash real; `separate_apis` literal (RV-6) |
| R-B-S02-a | current-library | pass | `baseline.rs:734-749` | yes: shipped `recall` verb |
| R-B-S05-a | current-library | pass | `baseline.rs:913-930` | yes: `NodeCommand::Rm`, then readiness |
| R-B-S56-a | current-library | pass | `baseline.rs:3105-3120` | yes: rebuild with live sink |
| R-V-S-S41-c | current-library | pass | `views_only/shipped.rs:1314-1357` | yes: journal length before and after |
| R-V-S-S42-a | current-library | unsupported | `views_only/shipped.rs:1382` | yes: `ListArgs` has no negation |
| R-H-B-S25-a | current-library | pass | `merge_history/conflicts.rs:430-447` | yes: both orders plus git |
| R-H-B-S25-a-retry | current-library | pass | `merge_history/conflicts.rs:451-462` | yes |
| R-H-B-S26-a-git | current-library | pass | `merge_history/conflicts.rs:368-399` | yes: raw `GitJournal::append` |
| R-H-B-S27-a-opid | current-library | unsupported | `merge_history/conflicts.rs:552-575` | partly: field scan real; `retry_linked_to_intent` literal |
| R-H-B-S58-c | current-library | pass | `merge_history/history.rs:1373-1385` | partly: string gated on measured counts; `claims_exactly_once` literal |
| R-H-B-S32-e | current-library | unsupported | `baseline.rs:2114`; `history.rs:546` | yes: effects = 1 measured |
| R-H-V-S35-e-merge | candidate-model | pass | `merge_history/history.rs:763-795` | yes: real folds, observed vs lamport prefix |
| R-V-R-S12-b | candidate-model | pass | `views_only/rich.rs:746-772` | yes, but relies on a deferral written before the measurement window (RV-1) |
| R-V-R-S13-e | candidate-model | pass | `views_only/rich.rs:779-803` | yes: local file plus journal scan |
| R-V-R-S42-f | candidate-model | pass | `views_only/rich.rs:2312-2331` | counts the probe's own clauses (RV-6) |
| R-PD-P-S12-b-atomic | candidate-model | pass | `participation/scen_a.rs:603-619` | yes: real `Store::apply` refusal (RV-8) |
| R-PD-D-S39-b | candidate-model | unsupported | `participation/scen_b.rs:842` | real, but a model choice (RV-3) |
| R-C-D-S49-b-universal-census | candidate-model | pass | `classes/scen_b.rs:1572-1603` | reproduces frozen CM-1 (RV-5) |
| R-C-R-S48-f-single-axis-register | candidate-model | pass | `classes/scen_b.rs:1454-1497` | yes: hypothetical register via real apply, disclosed |
| R-C-R-S28-a-torn | candidate-model | pass | `classes/scen_b.rs:216-220` | yes; conditional on MG-2 (RV-4) |

## Resolutions

Appended by the Issue 3.3 resolution agent. The review body above is unchanged. Paths are
relative to the bundle.

| Finding | Severity | Resolution | Evidence (file / result ids / commands) | Status |
| :-- | :-- | :-- | :-- | :-- |
| RV-1 | medium | The V-rich cost row for "exclude a record with its incident edges" now reads "1 domain transition (not hide-only; declared) + 0 for coupling". In `comparison.json` the observed 0-write row is relabelled as coupling-only, and a declared 1-write row is added for the t2 deferral. ADR §4 is qualified: V hides an unfinished record only through oracle-permitted domain state (S-04) or agent-local `id_in` narrowing, and S-12's zero writes exclude the hide. The views_only README discloses that `s12` writes the deferral before its fingerprint. The oracle is **not** amended: S-12's representation_freedom does not grant the deferral, and amending it would favour V. The verdict is kept and its reading corrected. | `design/decision-package.md` cost table + RV notes; `design/lifecycle-adr.md` §4; `evidence/comparison.json` `declared_costs.V-rich`; `probes/tests/views_only/README.md`; R-V-R-S12-b, R-V-R-S13-a | resolved |
| RV-2 | medium | Added a measured test: V-rich same-view concurrent redefinition. Two replicas `vdef_set` the shared view `work` (alice: include closed; bob: include gates), and observers receive them in both orders. Observed: the LWW winner is bob in both orders, both redefinitions are in history, the losing definition is in no node property of the converged projection, effects = 0, and no conflict is surfaced. This is the same silent-LWW hazard as P/D. The finding is disclosed in ADR §5.3 (not P-specific), AD-2 (concurrent redefinitions must be surfaced) and §11, in the cost table torn/dangling row, in `declared_costs.V-rich.torn_state_exposure` and in contracts MG-4. Only views_only was recaptured; it was run twice more in check mode with identical hashes, and `comparison.json` was regenerated with `--write-comparison`. | new result **R-V-R-S29-a-vdef-conflict** (candidate-model, pass; `probes/tests/views_only/rich.rs` `s29_vdef_conflict`); `evidence/views-only.json` 387 -> 388 results; cited as `[model: R-V-R-S29-a-vdef-conflict]` | resolved |
| RV-3 | medium | R-PD-D-S39-b is relabelled a model-implementation choice: `d_model` derives from the library effective status, whereas V-rich got `Interp::AppStatus`. R-H-D-S39-b is cited alongside it (D works with 0 core Close under LS-3). It is removed from D's torn/dangling cost cell and no longer counted against D in ADR §5.4. | ADR §5.4; decision package cost table + RV-3 note; `comparison.json` `declared_costs.D`; `probes/tests/participation/README.md`; R-PD-D-S39-b, R-H-D-S39-b | resolved |
| RV-4 | medium | The S-28 C-register tear is now stated as conditional on MG-2 core-close precedence. The C-register rejection rests mainly on R-C-R-S30-b, R-C-R-S22-b-drift, R-C-R-S32-c-migration and redundancy with the derived table. | ADR §5.5 and §6 confidence; decision package cost table + RV-4 note; `capture/contracts.md` MG-5; `comparison.json` `declared_costs.C-register`; classes and merge_history READMEs | resolved |
| RV-5 | medium | "Rejected by measurement" is reworded to "counterexamples on the frozen fixtures show…". The text now notes that the census reproduces CM-1 by construction, that CM-U is probe-authored, that the rejection is a semantic NB-1/NB-2/NB-3 argument, and that a universal taxonomy with an n/a member reduces to optional classes. | ADR §5.5 and §6; decision package Counterexamples; `probes/tests/classes/README.md`; `comparison.json` `recommendation.confidence`; R-C-D-S49-b-universal-census | resolved |
| RV-6 | low | Documentation only; no evidence changed. The by-construction literal fields are labelled: S-58.c `claims_exactly_once`, S-35.e `cutoff`/`wall_clock_used` and S-27.a-opid `retry_linked_to_intent` (merge_history README); S-42.f `app_declared_filters` (views_only README); R-C-D-S28-a-torn `invalid_*` (classes README); R-B-S36-d `separate_apis` (probes README). The ADR citations were re-based on measured results. S-42 switchability now cites R-V-R-S42-b..e and S-42.f is cited only for zero writes. At-most-once now cites R-H-B-S58-a/b with S58-c. Version dimensions now cite R-B-S36-a..d, with the literal flagged. No cited claim had to be withdrawn. | READMEs listed; ADR §5.2, §5.6, §10 | resolved |
| RV-7 | low | `probes/README.md` now states that negative controls guard the comparison, not observation sensitivity. It cites the live-sink non-zero results: R-H-B-S58-a `effect_calls: 1`, R-H-B-S32-e `effects: 1` and R-H-B-S28-d `local_effects.a.close: 1`. The optional behaviour-mutating control was skipped (not trivial in the current harness). | `probes/README.md` "Negative controls" | resolved (optional control not added) |
| RV-8 | low | ADR §5.3 tags P's cross-namespace refusal as partly a representation cost: the edge decision is hosted on the from-node because there is no edge-level Set (MG-7/MG-9). The same tag is in the cost table and `declared_costs.P`. | ADR §5.3; decision package cost table; R-PD-P-S12-b-atomic | resolved |
| RV-9 | low | Appended a final-HEAD section to `evidence/isolation.md`, re-verified at `f89c7f9`. ADR §6 now cites this review instead of "not yet run", and `comparison.json` `recommendation.uncertainty` was updated to match. | `evidence/isolation.md` "Final-HEAD re-verification"; ADR §6 | resolved |

**Recommendation and confidence after resolution.** No recommendation changed, and the
confidence levels are unchanged. The uncertainty text now states three things:

- RV-1/RV-2 narrow V's cost and conflict-exposure margin over P.
- The universality rejection rests on counterexamples and a semantic argument, not a
  discriminating measurement.
- The C-register rejection does not rest on the MG-2-conditional tear.

AD-2 now requires concurrent shared-view redefinitions to be surfaced, as AD-3 already did
for decisions. `status: proposed` is unchanged.

### Post-resolution verification

Run from the worktree root at `f89c7f9`, with `BUNDLE=docs/plans/plan-008-james-dixson-c340b7`.

| Command | Exit | Note |
| :-- | --: | :-- |
| `env -u VIRTUAL_ENV PIM_PROBES_TARGET_DIR=/tmp/pim-p8-target bash BUNDLE/probes/run.sh --capture views_only` | 0 | 388 results (V-rich 212, V-shipped 176); 0 fail; 8/8 measurements; 20/20 controls; wrote `evidence/views-only.json` (pre-commit; captured twice, the second after a note-text edit) |
| `env -u VIRTUAL_ENV PIM_PROBES_TARGET_DIR=/tmp/pim-p8-target bash BUNDLE/probes/run.sh --only views_only` (x2) | 0, 0 | determinism: both "evidence up to date (388 hashes match)" |
| `env -u VIRTUAL_ENV uv run --no-project BUNDLE/probes/validate_package.py --write-comparison` | 1 | wrote `comparison.json`; the only error was the hand-maintained matrix cell F-09 x V-rich (67/3/0 -> 68/3/0), then corrected |
| `env -u VIRTUAL_ENV PIM_PROBES_TARGET_DIR=/tmp/pim-p8-target bash BUNDLE/probes/run.sh` (no args) | 0 | 1,994 results (250/388/449/372/535); 0 fail; measurements 10/10, 8/8, 8/8, 7/7, 9/9; controls 17/17, 20/20, 21/21, 16/16, 7/7; all evidence up to date; checkout git status unchanged |
| SC1 `env -u VIRTUAL_ENV uv run --no-project BUNDLE/probes/validate_package.py --section coverage` | 0 | `[coverage] ok` |
| SC3 `env -u VIRTUAL_ENV uv run --no-project python -m unittest discover -s BUNDLE/probes -p 'test_*.py'` | 0 | 36 tests OK; `BUNDLE/probes/__pycache__` deleted afterwards |
| SC4 `env -u VIRTUAL_ENV uv run --no-project BUNDLE/probes/validate_package.py --section all` | 0 | coverage, evidence, comparison, report ok (the validator does not scan this review file) |
| `uv run --no-project ~/.agents/skills/yf-markdown-lint/scripts/markdown_lint.py` on the ADR, decision package, `assets/upstream-drafts/23.md`, probes READMEs, contracts, this file, isolation.md | 0 | clean |
| `git diff --stat a2c2679 HEAD -- crates apps Cargo.toml Cargo.lock` | 0 | empty |
| `git status --short` | 0 | empty after commit |

### Revision record

- Reviewed revision: `d03c799a906c46a55765796caef62198507d2e4e`. The review record itself was
  committed at `58ebef9`.
- Resolution commits:
  - `f89c7f9` (substantive resolutions, new probe variant, recaptured views_only evidence,
    regenerated comparison, #23 draft).
  - A following record-only commit appending this section and the isolation final-HEAD section.
  - Range: `d03c799..HEAD`.
- `git diff --name-only d03c799..HEAD` (bundle-only), at `f89c7f9`; the record commit adds
  `evidence/isolation.md`:
  - `assets/upstream-drafts/23.md`
  - `capture/contracts.md`
  - `design/decision-package.md`
  - `design/lifecycle-adr.md`
  - `evidence/comparison.json`
  - `evidence/independent-review.md`
  - `evidence/views-only.json`
  - `probes/README.md`
  - `probes/tests/classes/README.md`
  - `probes/tests/merge_history/README.md`
  - `probes/tests/participation/README.md`
  - `probes/tests/views_only/README.md`
  - `probes/tests/views_only/rich.rs`
  - each prefixed `docs/plans/plan-008-james-dixson-c340b7/`
- `git diff --name-only main...HEAD | grep -v '^docs/plans/plan-008-james-dixson-c340b7/'`: no
  output (grep exit 1). Production files, the root `Cargo.toml`/`Cargo.lock` and plan-006/007
  are unchanged.
- Oracles: `capture/scenarios.json` unchanged and `capture/oracle-amendments.md` still empty.
- #7 and #29 remain OPEN. The ADR stays proposed. Reconciliation and publication of #23 happen
  only under a separately authorized landing.

### Coordinator post-resolution portability repair

After the resolution commits, the coordinator's delivery check `plan_manager.py audit` failed `dangling-refs` (exit 1). The causes were `../` relative links in `design/decision-package.md` and `design/lifecycle-adr.md`, and literal system-temp paths in `evidence/isolation.md`. The repair was mechanical and changed no meaning. Each relative link `[text](../path)` became `text (`path`)`, a code-span path from the bundle root. In `isolation.md`, every literal system-temp path became `<scratch-root>`, defined once at the top of the file. No evidence JSON, probe code, oracle or audit rule changed. Afterwards `plan_manager.py audit` exited 0 (0 fail, plus 6 doc-lint warnings that the untouched plan-007 bundle reproduces identically). `validate_package.py --section all` exited 0, unittest passed 36 tests, and markdown lint was clean.

### Superseded in part by parent review PR-1 (2026-10-26)

The RV-1 resolution above kept V-rich's frozen S-12 verdicts. The parent delivery review
(finding PR-1) superseded that part: frozen S-12 is now unsupported / not-run for V-rich, and
the deferred-state run is kept only as supplemental evidence. See the parent review
(`evidence/parent-review.md`). The body and Resolutions above are unchanged.
