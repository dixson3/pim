---
type: Evidence
okf_spec: OKF-PLAN
description: Independent read-only review of plan-006 design claims against runnable probes and baseline code (Issue 5.1).
---
# Independent review: plan-006 (Issue 5.1)

## Reviewer and independence

- **Reviewer:** a fresh sub-agent session, commissioned by the plan-006 coordinator. I did not write any plan-006 deliverable, probe or evidence file. I read the bundle for the first time in this session.
- **Read-only:** I modified, created and deleted no repository file, and made no commit or other git write. All scratch work ran under `mktemp -d` outside the checkout:
  - `/tmp/r51-review.*` held logs and a cargo target.
  - `/tmp/r51-mut.*` held a mutated copy of the probes.
  - Both were removed at the end.
- **Post-review checks:** `git status --short` is empty. Root `Cargo.lock` sha256 is `1dafbd410543093dddcd47596849c9701724cb22429da06501c1febd7e9e8145`, unchanged.
- **Commit reviewed:** `git rev-parse HEAD` = `eeaf9366accceebd9c3182446f74c1e416d10b30` (branch `plan-006-james-dixson-f3ddb6-execute`; execution start `e0d3abc`).

## Verdict

**APPROVE-WITH-CONCERNS.** Under the plan's rule, an unresolved high concern blocks delivery, so **C1 must be resolved (or explicitly deferred with operator visibility) before Issue 5.2 closes.**

What holds:
- **Reproducibility:** every target replays hermetically with the documented counts, and temporary directories are removed.
- **Negative controls:** all fail as specified.
- **Harness is not vacuous:** my own mutations made all four targets fail.
- **Production diff:** empty.
- **ADR status:** all three design documents are proposed, with no claimed acceptance.
- **Source anchors:** they match `e0d3abc`.
- **Provenance labels:** accurate.
- **Baseline assertions:** they really test the claimed behaviour. This includes F1 (stale incoming index), F4 (SQLite writes before refusing), tombstone satisfaction and core-closed precedence.
- **Honesty:** the edge-identity and compatibility documents are candid. They say I1 has no requirement violation and that no future reader exists.

What fails:
- **One lifecycle comparison claim is not robust.** The lifecycle model results depend on one AppSpec configuration (issue v1). When I bound issue v2 (`default_excluded = {archived, closed}`) instead:
  - Two A1-shared counterexamples and one A1-local counterexample disappear.
  - A3-shared and A3-local gain counterexamples.
  - This makes false, as stated, the ADR's claim that A2 and A3-static "differ on cost, not on any violated scenario" (OD-1: "Both 0 violations").
  - It also makes false the claim that "no single hide state works" for A1.

## Replays and controls

All runs were from the worktree root.

- **Fresh-temp mode:** `PIM_PROBES_TARGET_DIR` and `PIM_PROBE_NEGATIVE_CONTROL` unset.
- **Negative-control runs:** used an override target dir outside the checkout.

| # | Command | Exit | CASES / result |
| :-- | :-- | :-: | :-- |
| 1 | `bash $B/probes/run.sh baseline` | 0 | `target-mode: fresh-temp …/pim-probes-target.r8TIm7`; `CASES baseline=50`; `run=50 passed=50 failed=0`; `probe-exit: 0` |
| 2 | `bash $B/probes/run.sh lifecycle_models` | 0 | `CASES lifecycle_models=272`; `passed=272 failed=0`; TALLY A1-shared 25/11/2, A1-local 28/5/5, A2-shared 37/0/1, A2-local 34/0/4, A3-shared 38/0/0, A3-local 35/0/3, A3lw-shared 35/3/0; `PERMUTATIONS folded=2974` |
| 3 | `bash $B/probes/run.sh edge_models` | 0 | `CASES edge_models=88`; `passed=88`; `PERMUTATIONS folded=31503` |
| 4 | `bash $B/probes/run.sh compatibility` | 0 | `CASES compatibility=33` (`compatibility-model=13`); `passed=33`; `TALLY-TOTAL declarations=53 satisfies=27 expected-violation=26`; `PERMUTATIONS folded=628` |
| 5 | Temp-dir check after 1–4 | — | No `pim-probes-target.*` or `pim-probe-store.*` dirs remain. Two empty `$TMPDIR/pim-probe-XXXX` dirs dated 15:24 predate my runs (16:2x). They come from the `lib.rs` fallback path, not `run.sh` (see C10) |
| 6 | `run.sh nosuch` | 2 | `error: unknown target 'nosuch'` + usage |
| 7 | `run.sh` (no arg) | 2 | `expected exactly one target argument, got 0` |
| 8 | `run.sh baseline extra` | 2 | `got 2` |
| 9 | `PIM_PROBES_TARGET_DIR=$PWD/tgt-review-nc run.sh baseline` | 3 | `is inside the git checkout`; directory not created |
| 10 | `PIM_PROBES_TARGET_DIR=$B/probes/target run.sh baseline` | 3 | Rejected; not created |
| 11 | `PIM_PROBE_NEGATIVE_CONTROL=1 … run.sh baseline` | 101 | `CASE NC-001 FAIL`; `CASES baseline=49`; `failed=1` |
| 12 | `… lifecycle_models` (NC=1) | 101 | `NC-001 FAIL`; `CASES lifecycle_models=271` |
| 13 | `… edge_models` (NC=1) | 101 | `NC-001 FAIL`; `CASES edge_models=87` |
| 14 | `… compatibility` (NC=1) | 101 | `NC-001 FAIL` + `NC-002 FAIL` (M1 Close→Excluded declared S, observed V); `CASES compatibility=31` |

### Mutation controls (my own, on a copy)

**Setup.** I copied `$B/probes` to `/tmp/r51-mut.*/docs/plans/x/probes`.
- `crates/` and `apps/` were symlinked to the worktree so the `../../../../` path dependencies and `include_str!` paths resolve.
- Root `Cargo.toml` and `Cargo.lock` were copied, not symlinked, so cargo could not write to the repo lock.
- I ran `cargo test --locked` with `CARGO_TARGET_DIR` and `PIM_PROBE_TMP` under the temp dir.

| Mutation | Target | Exit | Result |
| :-- | :-- | :-: | :-- |
| M-B: `ei004` `assert_eq!(into_k1.len(), 1)` → `0` | baseline | 101 | `CASE S-EI-004 FAIL … MUTATED`; `failed=1` |
| M-L1: S-LC-010 declared `VSSSSS` → `SSSSSS` (alone) | lifecycle_models | 101 | `S-LC-010[A1-shared] FAIL … declared satisfies observed expected-violation: LC-13 VIOLATED: hiding closed A re-blocked B (A status now Some("archived"))`; `failed=1` |
| M-L2: model `sat()` reads participation for every policy (`if !self.npart(t)`) | lifecycle_models | 101 | `failed=84` (every S-LC-003/004/005… row across all candidates). ORACLE-001 is unaffected. This shows the LC-13 checker is live |
| M-E: first `exp: "SSSSVV"` (S-EI-005) → `SSSSSS` | edge_models | 101 | `S-EI-005[I3-key]` and `[I3-map]` FAIL (`parallel assertions collapsed`); `failed=2` |
| M-C: flip last byte of `fixtures/legacy/legacy.db` | compatibility | 101 | `FIX-000` and `FIX-999 FAIL: legacy.db sha256 differs from manifest` |
| **X-1 (experiment):** `Rep::boot` binds issue **v2** instead of v1 (one line) | lifecycle_models | 101 | `failed=8`. See C1 |

Note: when M-L1 and M-L2 were combined, M-L2 masked M-L1, and S-LC-010[A1-shared] passed. That is why M-L1 was re-run alone.

## Diff checks

```text
$ git diff --stat e0d3abc -- crates apps Cargo.toml Cargo.lock rust-toolchain.toml scripts examples skills
(no output; rc=0)
$ git diff --stat e0d3abc -- docs/adr
(no output; rc=0)
$ git diff --stat e0d3abc -- crates/pim-py/schema
(no output)
$ git diff --name-only e0d3abc | grep -v '^docs/plans/plan-006-james-dixson-f3ddb6/'
(no output; 28 files changed, all under $B)
root Cargo.lock sha256 @HEAD = @e0d3abc = 1dafbd410543093dddcd47596849c9701724cb22429da06501c1febd7e9e8145
```

## Provenance, anchors and ADR status

**Source anchors.** I spot-checked these against `git show e0d3abc:<path>`. All match:

| Anchor | Code |
| :-- | :-- |
| A1 | `appspec.rs:562-570` `effective_status` |
| A4 | `node.rs:275-289` `status_ops` |
| A6 | `node.rs:364-392`, with `status_of` = `effective_status` at `node.rs:221` |
| A8, A9 | `readiness.rs:161-178` and `:204-216`: tombstoned ⇒ satisfied, missing ⇒ unsatisfied |
| A12 | `merge.rs:329-332` |
| A16, A17 | `merge.rs:198-208` (`insert_edge` never removes the old `edges_in` entry), `:138-162` |
| A18 | `store.rs:354-393` |
| A14 | `store.rs:432-480` |
| A29 | `store.rs:828` |
| A23 | `pim-sqlite/src/lib.rs:113-138`; `pim-core/src/lib.rs:48` |
| A24 | `pim-git/src/lib.rs:500-510` |
| A21 | `pim-app/src/store.rs:85-112` |
| A22 | `dag.rs:268-290` |
| A27 | `facade.rs:157-194` |
| ADR provisions | `0003:71-76`, `0004:87-102`, `0012:61-64`, `0012:234-241` |

Only A1 is off by one line (cited `561-570`, actual `562-570`).

**Baseline assertions match the evidence claims:**
- `lc003`: an open or deferred blocker that is tombstoned makes its dependents ready.
- `lc019` / `lc020`: core-closed precedence. A Set of `status=closed` fires no `on_close`.
- `ei004`: confirms F1. It also asserts fold-order dependence: `(stale1, stale2) == (1, 0)` and `assert_ne!(p1, p2)`. This is a real convergence defect for replayed or crafted journals.
- `cm002_sqlite_version` (b) and (c): asserts that `CREATE TABLE` and the `journal_mode` switch run before the refusal (F4).
- `ei017`: asserts that `cycles` is empty for a merged `blocks` cycle (F3).

**Labels (R1).**
- Every model output line is prefixed `MODEL`, and each target prints a "certify nothing" banner.
- No design or evidence document presents a model result as production proof. Grep found no prove/guarantee/certify claims beyond the explicit disclaimers.
- Inertness of external references holds "by construction". This is disclosed in edge-identity.md:104 and compatibility.md:396.

**ADR status.**
- `lifecycle-adr.md`, `edge-identity-adr.md` and `compatibility.md` all read `Status: proposed (NOT accepted …)` and each has an "Approval provenance" section.
- `policy-matrix.md` defers to the lifecycle ADR's proposed status.
- No text claims operator acceptance.
- The stable-instance preference is explicitly "not approval" (edge-identity-adr.md:45-55). Immutable endpoints are marked as a proposal (EI-17/ED-2).
- `docs/adr/` is unchanged.

**Ordering (R5).** Commits run 2.1 `c1abcec` → 2.2 `497cafa` → 3.1 `ff2f323` → 3.2 `29af3a0`, so edge identity followed the lifecycle ADR.
- Rejected identity candidates have published counterexample traces (edge-identity-adr.md:164-216).
- I1 is stated to have no requirement violation, so I2 is preferred on decision-question trade-offs, not requirements. That is an honest framing.

**Compatibility honesty.** The compatibility documents say "There is no actual future reader or writer" (compatibility.md:218, :28, :390). S-CM-012 is explicitly deferred to 5.2.

**Follow-ups (R9).** F1–F9 exist as open beads: `pim-jl8`, `pim-fqy`, `pim-pw6`, `pim-7mk`, `pim-2ir`, `pim-xcs`, `pim-iuj`, `pim-71s`, `pim-18x`.

## Traceability script (own)

The script parsed the requirement tables in grounding.md, the scenario rows in scenario-matrix.md, all `design/` and `evidence/` docs, and the CASE IDs from the four replay logs.

- **Requirements:** LC 35, EI 20, CM 14.
- **Scenarios:** 78 defined and 78 referenced. None is undefined.
- **Every defined scenario** appears in `evidence/*.md`.
- **Scenarios with no probe case:** only `S-CM-012` (disclosed as deferred to 5.2).
- **Edge ADR:** every EI and S-EI ID appears. **Compatibility contract:** every CM and S-CM ID appears.
- **Requirement IDs that appear nowhere outside grounding.md and scenario-matrix.md:** LC-02, LC-03, LC-11, LC-30.
- **LC IDs never cited by ID in lifecycle-adr.md or policy-matrix.md:** LC-01…LC-11, LC-17, LC-18, LC-20, LC-21, LC-29, LC-30, LC-31, LC-32. The lifecycle ADR dispositions every S-LC scenario (45 of 45, re-verified), but not every LC requirement.

## Concerns

**R5.1-C1 (high): lifecycle comparison results depend on one model AppSpec configuration, which makes stated claims false.**
- **Evidence (experiment X-1).** I bound issue **v2** (`default_excluded = {archived, closed}`; already defined in `spec()`, lifecycle_models.rs:348ff) instead of v1 in `Rep::boot`. This changed 8 declared dispositions:
  - S-LC-010[A1-shared] V→S and S-LC-019[A1-shared] V→S. Hiding a closed node is a no-op because it is already view-excluded.
  - S-LC-033[A1-local] V→S.
  - S-LC-032[A3-shared] S→V: `LC-18 VIOLATED: final false|Some("closed")`.
  - S-LC-039[A3-shared] and [A3-local] S→V: `LC-17 VIOLATED: restore after close: participates=false status=Some("closed")`. Under A3, restore clears the override and the node reverts to derived-excluded.
  - Matching A3lw changes.
  - TALLY moved to A1-shared 25/9/2 and A3-shared 36/2/0.
- **Why the default run looks clean.** Under issue v1 the A3 derivation rule hides only `archived`, a state only A1 uses. So in the `work` namespace A3 behaves like A2 by configuration, and its derivation is barely exercised.
- **Affected claims:**
  - lifecycle-adr.md "A2 and A3-static — no counterexample in either placement. They differ on cost, not on any violated scenario".
  - OD-1 "Both 0 violations".
  - "No single hide state works" (lifecycle-adr.md, Falsifying evidence, A1-shared). Under v2, one non-done `archived` state satisfies both S-LC-005 and S-LC-010; the real cost is that Close becomes default-hidden, an LC-16 tension noted only at evidence/lifecycle.md:366 for legacy data.
  - evidence/lifecycle.md §5–§6.
  - scenario-matrix.md §7 "HIGH-risk gaps: none identified". Per R8, this uncovered combination blocks review.
- **Remedy:**
  1. Add a declared spec-configuration sweep (at least issue v1 and v2, guidance v1 and v2) for all six candidates plus A3lw in `lifecycle_models`, with expected-disposition rows, and publish the counterexamples.
  2. Scope every "0 counterexample" and "no single hide state" claim to the configuration that produced it.
  3. Add the A3 restore-reverts-to-derived behaviour (S-LC-032/039 under derived exclusion of workflow states) to the OD-1 comparison. Either argue that LC-17 does not apply to A3's clear-override semantics or record it as an A3 counterexample.
  4. State the A1-v2 trade-off (Close ≡ default-hidden) as the actual reason against A1 for those rows.
  5. Add a U-row or scenario to scenario-matrix.md §7.
  6. Rerun the affected targets.

**R5.1-C2 (med): "excluded unfinished work still blocks" (LC-13) holds for A2/A3 by construction, not as an emergent result.**
- **Evidence.**
  - The model's shared `sat()` (lifecycle_models.rs:~1097-1115) reads participation only when `pol.naive`.
  - `live_edges()` filters edges by presence only.
  - So every candidate with P-SAT passes LC-13 by definition, and only A1, whose hide mutates status, can fail it.
  - My mutation M-L2 (participation-reading `sat`) failed 84 cases, which confirms the checker is sensitive. It also confirms that the A2/A3 "S" results measure the policy, not the alternative.
  - evidence/lifecycle.md:333-335 discloses this ("compliance comes from policy P-SAT … not …"). But lifecycle-adr.md's Options and D2 P-SAT rows present the A2/A3 passes as supporting evidence without saying they are tautological.
  - The same applies to edge_models, which applies P-SAT (edge-identity-adr.md Lifecycle prerequisites).
- **Affected:** lifecycle-adr.md (Options compared; D2 P-SAT evidence column); policy-matrix.md PG-1.
- **Remedy:**
  1. State explicitly in the ADR that LC-13 under A2/A3 is a definitional consequence of P-SAT. The only discriminating evidence is the A1 rows, A1d and ORACLE-001.
  2. Add an implementation-plan obligation: a production-level probe asserting that satisfaction ignores participation for every role and gate.

**R5.1-C3 (med): A1's rejection is partly an artefact of how A1 was modelled.**
- **Evidence.**
  - A1 is required to support a per-node `hide` action at any domain state (`Rep::hide`, `SetStatus(hide_state)`).
  - Several checks encode orthogonal semantics that A1 cannot have by definition. For example, s012 treats "hiding r5 changed its domain state" as an LC-15 violation; S-LC-031/033/039 test lossless, state-independent hide.
  - The plan defines A1 as "App-only domain state with declarative default views". A faithful A1 might offer no generic hide action and answer #7 with domain views only. The ADR already keeps those views (C8, "Kept").
  - X-1 shows two of the "inherent" A1 counterexamples are configuration-dependent.
- **Affected:** lifecycle-adr.md "A1-shared — rejected" / "A1-local — rejected"; evidence/lifecycle.md §5.
- **Remedy:**
  1. Reframe the rejection as: "A1 cannot provide per-node reversible exclusion independent of domain state."
  2. Make "is that capability required, or do domain views suffice?" an explicit operator decision point tied to LC-23/LC-24.
  3. Keep A1-as-views-only as a named option, with the A1-v2 results from C1.

**R5.1-C4 (med): LC requirement-level traceability is incomplete.**
- **Evidence:** my traceability script.
  - LC-02, LC-03, LC-11 and LC-30 appear in no design or evidence document other than grounding and scenario-matrix.
  - 19 LC IDs are not cited by ID in lifecycle-adr.md or policy-matrix.md, including the decision questions LC-29, LC-30, LC-31 and LC-32. D4 addresses unbound/raw namespaces (LC-30) but never cites the ID.
  - The SC1 verification wants every requirement mapped to evidence or an explicit unresolved decision.
- **Affected:** Issue 5.2 `design/traceability.md`; lifecycle-adr.md.
- **Remedy:** traceability.md must map every LC-01…LC-35 to an ADR clause, probe case and result, with LC-29/30/31/32 dispositioned by ID. Add an ID-level LC table to the lifecycle ADR, mirroring the edge ADR's EI table.

**R5.1-C5 (low): grounding.md still states current behaviour that the baseline contradicts.**
- **Evidence:**
  - EI-08 ("Blocking cycles … readiness reports them"; anchor `readiness.rs:38-42`) is classed baseline.
  - Measured S-EI-017 shows `cycles` is empty for merged `blocks` cycles (F3).
  - S-LC-045 shows only one node per parent cycle, and a child can be reported ready (F2).
  - baseline.md §8 reports this, but grounding.md was not annotated.
- **Remedy:** annotate EI-08 (and the readiness anchor) in grounding.md as "measured: contradicted (F2/F3, beads `pim-fqy`, `pim-pw6`)".

**R5.1-C6 (low): CASES totals mix behavioural and non-behavioural cases; the negative control alone proves only exit propagation.**
- **Evidence:**
  - 20 model cases are declared not-applicable. Some return `Obs::Na` before any behaviour, e.g. `LOCAL_NO_REPLICATION`.
  - These count as passing cases in `CASES lifecycle_models=272` and `edge_models=88`.
  - NC-001 is a dedicated always-assert case, so it does not show that the other cases are non-vacuous. My mutations M-B, M-L1, M-E and M-C do show it.
- **Remedy:** in `evidence/validation.md`, report the S/V/N breakdown (the TALLY lines) beside CASES, and record at least one expectation-flip mutation control per target, like the ones above.

**R5.1-C7 (low): some case summaries claim things that are not asserted.**
- **Evidence:**
  - `lc040` prints "ref never resolved" but asserts only the journal op tags (baseline.rs:1343-1372).
  - `cm002_sqlite_version` (a) prints "file bytes unchanged=true" without asserting it. It also hashes only the main DB file, so a WAL sidecar write would be invisible. (The F4 partial-write claims in (b) and (c) are asserted.)
- **Remedy:** assert these properties, or remove them from the summaries. Include `-wal`/`-shm` in the byte check.

**R5.1-C8 (low): follow-up bead IDs are not cross-referenced.**
- **Evidence:** F1–F9 exist as beads (listed under Provenance). No bundle document cites them (grep for `pim-jl8` etc. is empty).
- **Remedy:** cite the bead IDs in baseline.md §8, compatibility-baseline.md §10 and the 5.2 decision package.

**R5.1-C9 (low): edge identity was evaluated only under the A2 register and P-SAT.**
- **Evidence:** edge_models embeds A2 participation. The A3 and "no edge participation" variants are argued only in prose (edge-identity-adr.md, Lifecycle prerequisites).
- **Remedy:** list these as "not modelled" in the decision package's limitations. If C1 changes the OD-1 framing, re-check D7.

**R5.1-C10 (low): the harness leaks temp directories outside `run.sh`.**
- **Evidence:**
  - `probe_tmp()` forgets a `tempfile` dir when `PIM_PROBE_TMP` is unset; this is documented as "Leaked on purpose".
  - Two empty `$TMPDIR/pim-probe-*` dirs from earlier non-wrapper runs remain.
  - `run.sh` runs clean up correctly.
- **Remedy:** document that bare `cargo test` leaks a temp dir, or clean it up at exit.

### Not concerns (checked and found sound)

- F4 SQLite write-before-refuse is real and asserted.
- F1 is real and also shows fold-order dependence.
- The compatibility future reader is clearly labelled as a model.
- Rejected edge candidates (I3, I3-nsless, I2-mut trade-offs) have published traces.
- Lifecycle→identity ordering held.
- Production code, `docs/adr` and the root lock are unchanged.

## Resolution (coordinator, not reviewer)

Written by the plan-006 coordinator after the review; everything above this heading is the
reviewer's text, unchanged (sha256 of the file before this section was appended:
`fd7becafbbb4e03e3ba748ba383257db823cec79f01fccc14544ad351eb4e525`, committed in `106c679`).
All changes are in commit `106c679` on branch `plan-006-james-dixson-f3ddb6-execute`; paths are
relative to the plan bundle. Production diff after the changes:
`git diff --stat e0d3abc -- crates apps Cargo.toml Cargo.lock rust-toolchain.toml scripts examples skills`
→ no output (rc 0); `docs/adr` and `crates/pim-py/schema` unchanged; root `Cargo.lock` sha256
`1dafbd41…8e8145` and probe `Cargo.lock` sha256 `df9e1379…01ea84` unchanged.

**Did the A2 recommendation survive?** Yes, and the ADR says so plainly together with its
limits: A2 has 0 expected counterexamples in all four swept configurations, A3-static gains
counterexamples under issue v2 (S-LC-039 shared/local, S-LC-032 shared) and A1-shared keeps
8–11. A2's invariance is **by construction** (the A2 model ignores the spec's view rule), and
the new A3 counterexamples depend on reading LC-17 as "restore re-includes" (new operator
decision OD-14). Under the other reading, A2 vs A3-static is again a cost-only choice.

| Concern | Severity | Status | What changed (files, commit) | Evidence (commands + CASES) |
| :-- | :-- | :-- | :-- | :-- |
| R5.1-C1 | high | **resolved** | `probes/tests/lifecycle_models.rs`: `SPEC_CFG` thread-local read by `Rep::boot`; `s005` uses the configured issue version; `S-LC-036` is N (configuration-inapplicable) when guidance v2 is bound at boot; declared `CFG_SWEEP` rows for i2g1, i1g2, i2g2 × 38 scenarios × (6 candidates + A3lw); i1g1 rows untouched. `evidence/lifecycle.md` (scope banner, §2 run rows, §4/§5/§6 scope notes, new §11 with configuration tallies, 32 config-dependent cases, traces, interpretation). `design/lifecycle-adr.md` (new "Revision after the independent review" section; i1g1-scoped tallies + sweep table; "no single hide state" and "A2 and A3-static no counterexample" scoped; A3 restore-reverts-to-derived in the OD-1 comparison, recorded as an A3 counterexample under the declared LC-17 check with both readings argued → OD-14; A1-v2 trade-off Close ≡ default-hidden stated as the actual reason; evidence table re-anchored to sections). `design/policy-matrix.md` (configuration-scope note; PG-8 scoped; PG-10 A3 restore semantic). `design/scenario-matrix.md` §7 (U10 added with recorded reason; HIGH-risk addendum; no scenario ID added or renumbered). Commit `106c679` | `bash $B/probes/run.sh lifecycle_models` (fresh-temp) → exit 0, `CASES lifecycle_models=1070` (was 272), `run=1070 passed=1070 failed=0`, `PERMUTATIONS folded=11862`, `CFG-SWEEP i2g1 …=8`, `i1g2 …=8`, `i2g2 …=16`; the i2g1 differences equal the reviewer's X-1 set. TALLY A3-shared@i2g1 36/2/0, A3-local@i2g1 34/1/3, A1-shared@i2g1 27/9/2, A2-shared@i2g2 36/0/2. NC: `PIM_PROBE_NEGATIVE_CONTROL=1 … lifecycle_models` → `NC-001 FAIL`, `CASES=1069`, exit 101. Sweep mutation control (i2g1 S-LC-039 row `VVSSVV`→`VVSSSV`) → `S-LC-039[A3-shared@i2g1] FAIL`, exit 101, file restored |
| R5.1-C2 | med | **resolved** | `design/lifecycle-adr.md`: "What the LC-13 rows do and do not show" under Options; D2 P-SAT evidence cell states LC-13 under A2/A3 is a definitional consequence of P-SAT and names the discriminating evidence (A1 rows, `S-LC-005[A1d-shared]`, ORACLE-001); Implementation status item 9 (production-level probe: satisfaction ignores participation for every role and gate, both layers, node and edge, with a mutation control). `design/policy-matrix.md` PG-1. `evidence/lifecycle.md` §6.1. Commit `106c679` | Document change; the model is unchanged on this point. The reviewer's M-L2 (84 failures) is cited as the checker-liveness evidence |
| R5.1-C3 | med | **resolved** | `design/lifecycle-adr.md`: A1-shared rejection reframed as "A1 cannot provide per-node reversible exclusion independent of domain state"; new named option **A1-views-only** with the issue-v2 results; new OD-13 (is that capability required or do domain views suffice? tied to LC-23/LC-24). `evidence/lifecycle.md` §11.5. Commit `106c679` | A1 columns per configuration in evidence/lifecycle.md §11.3 (A1-shared V = 11 / 9 / 10 / 8). A1-views-only was **not** run as a separate candidate (inferred from traces; stated) |
| R5.1-C4 | med | **deferred-to-5.2** | — (LC requirement-level traceability belongs to Issue 5.2 `design/traceability.md`) | — |
| R5.1-C5 | low | **resolved** | `design/grounding.md`: EI-08 row and the ADR 0004 merged-cycle row annotated "measured: contradicted" (F2 `pim-fqy`, F3 `pim-pw6`), including the `readiness.rs:38-42` anchor; IDs unchanged. Commit `106c679` | Grounds: baseline S-EI-017 / S-LC-045 (`CASES baseline=50`, unchanged) |
| R5.1-C6 | low | **deferred-to-5.2** | — (S/V/N breakdown beside CASES and per-target mutation controls belong in Issue 5.2 `evidence/validation.md`). The lifecycle sweep's own mutation control is recorded in evidence/lifecycle.md §2 as input | — |
| R5.1-C7 | low | **resolved** | `probes/tests/baseline.rs` `lc040`: "ref never resolved" removed from the summary; now asserts the ref path does not exist and that replay succeeds anyway; summary says "dereference attempt not asserted". `probes/tests/compatibility.rs` `cm002_sqlite_version` (a): new `sqlite_file_set` hashes db, `-wal`, `-shm` (absent = None) and **asserts** equality before/after the refused open. `evidence/baseline.md` (S-LC-040 row), `evidence/compatibility-baseline.md` (S-CM-002 row, PW1, F4 note). Commit `106c679` | `run.sh baseline` (fresh-temp) → `CASES baseline=50`, exit 0. `run.sh compatibility` (fresh-temp) → `CASES compatibility=33` (`compatibility-model=13`), exit 0; S-CM-002 prints `db+-wal+-shm bytes unchanged (asserted; files present ["db"])` for versions 2 and 0. **Measured: the assertion passes** — no sidecar is written by the refused plain-tamper open, so F4 needs no amendment beyond scoping it to variants (b)/(c). NC: baseline `CASES=49` exit 101; compatibility `NC-001`+`NC-002 FAIL`, `CASES=31`, exit 101 |
| R5.1-C8 | low | **resolved** | `evidence/baseline.md` §8 cites F1 `pim-jl8`, F2 `pim-fqy`, F3 `pim-pw6`; `evidence/compatibility-baseline.md` §10 cites F4 `pim-7mk`, F5 `pim-2ir`, F6 `pim-xcs`, F7 `pim-iuj`, F8 `pim-71s`, F9 `pim-18x`. The 5.2 decision package must repeat them. Commit `106c679` | `grep -c 'pim-jl8\|pim-fqy\|pim-pw6' evidence/baseline.md` and the F4–F9 ids in compatibility-baseline.md (document change; no `bd` write) |
| R5.1-C9 | low | **deferred-to-5.2** (D7 re-checked) | `design/edge-identity-adr.md` OD-1 row: re-check note added. Result: the new A3 counterexamples (node override clear → derived-excluded) do not reach D7, because edge derivation is always Included, so clearing an edge override equals the A2 restore; D7 and the identity clauses are unchanged. The node-side effect under issue v2 (edges into closed targets leave normal traversal by default) is larger than "1 node" (**inferred**). Listing A3 / no-participation edge variants as "not modelled" stays with 5.2's limitations. Commit `106c679` | `run.sh edge_models` (fresh-temp, unchanged target) → `CASES edge_models=88`, `PERMUTATIONS folded=31503`, exit 0 |
| R5.1-C10 | low | **resolved** (documented, not changed) | `evidence/baseline.md` §1 run.sh decisions: bare `cargo test` without run.sh leaks `$TMPDIR/pim-probe-XXXXXX` (forgotten `tempfile` dir); not cleaned at exit because a `static` is never dropped and a binary may run several `#[test]`s sharing the root; use run.sh or remove by hand. The two pre-existing residue dirs were left in place (outside the checkout). Commit `106c679` | After the four fresh-temp runs: `ls -d $TMPDIR/pim-probes-target.* $TMPDIR/pim-probe-store.*` → none |

Additional checks after the changes: `rustfmt --edition 2024 --check tests/*.rs src/lib.rs`
clean; `cargo clippy --locked --offline --tests` 0 warnings; the lifecycle ADR disposition
script still reports `45 Counter({'covered': 39, 'unresolved-decision': 5, 'out-of-scope': 1})`.
