---
type: Evidence
okf_spec: OKF-PLAN
description: 'H0_REPAIRS_VERIFIED_TOOLING_BLOCKER_REMAINS: bounded H1–H6 corrections independently verified at b1c6096; required pour fidelity still fails 3-versus-4 gate count.'
---
# Independent H0 correction review — verified, held before landing

## Disposition

**H0_REPAIRS_VERIFIED_TOOLING_BLOCKER_REMAINS.** This is not READY_TO_LAND, plan completion, a fidelity waiver, or general capability certification.

Reviewed code: **`b1c6096de6411b254a6da10e35eb512f98bb9120`**, branch `plan-012-james-dixson-d1af33-execute`, worktree `.worktrees/plan-012-james-dixson-d1af33`, original execution base `5145a63ea3999f41e9c441c55b6227aa1d24d8ec`. Worktree was clean. Review was performed personally by the planner, independently of the executor; no conflicted delegate verdict is counted.

Corpus digest: `7a0ec1f80b09af4d5ad5692897f653d3f5cb067e1087fa70df2c862fefad8e43`.
Manifest SHA-256: `0856bb971e84cfe665d25f4ccfa1c0440731b03ecde94b4e942018cf8ff52a31`.
Approved plan fingerprint remains fresh: `2dd5d32c657cac2a4b15027285cf62f1760181494fbd3b46aa6b143aa05d2db7`.

## Independent real run

`bash scripts/check-h0.sh all` passed from fresh build/store roots. The run was deliberately launched with an owned armed HOME/.gitconfig and GIT_OBJECT_DIRECTORY sentinel; both outside-hook and outside-object file counts remained zero.

| Observation | Result |
| :-- | :-- |
| Explicit cells | 103 |
| Mandatory evaluated | 92/92 |
| Expectation mismatches | 0 |
| Runtime negative controls | 21/21 detected |
| Semantic totals | 87 shipped-pass; 3 measured-defect; 3 accepted-unimplemented; 2 unsupported; 8 not-run |
| Original current-format safety certification | exit 1, correctly refusing D17/D21/D22 |
| Shipped adversarial report mutations | all 28 refused with exit 2 |
| Retained backend, CLI, facade, core/app/formula and harness selectors | passed; command receipts retained |

This bootstrap success does not turn the three owned safety defects, accepted-unimplemented targets or not-run native-runtime cells into correctness passes. Genuine positive certification and genuine complete nonconformance controls ran in report_contract: the former certifies exit 0; the latter stays exit 1, not setup/unusable exit 2. The deliberately altered oracle used for that negative is confined to a test-only corpus copy.

## H1–H6 dispositions

| Finding | Independent verification and disposition |
| :-- | :-- |
| H1 report/derived evidence | **Verified corrected for the approved contract.** Required assertion/evidence shape is derived from current canonical cell/fixture/stream/CLI program. Personally reran the unchanged round-2 transform script against this fresh real report: baseline exit 1, all seven malformed variants exit 2. Source review confirms canonical schedule/operation trace, complete step outcomes and expectations, stream digests/counts and label maps are checked before derived judgments. Earlier empty/invented/missing assertion counterexamples also remain refused in the full adversarial suite. |
| H2 isolation | **Verified corrected.** In addition to the hostile full run, personally repeated the exact direct backend_matrix binary entrypoint with suppression variables absent and an owned armed HOME. The same hook fired once in an unconfined positive-control push, but the test passed with zero outside writes. Library entrypoints require hermetic config; tests self-reexecute in a cleared child with owned HOME rather than mutating process environment unsafely. |
| H3 admission | **Verified retained.** Whole stream lossless/identity/label validation remains before scratch/store creation; no partial-survivor replay. The independent full manifest_contract suite includes the correctly re-pinned malformed-input and no-scratch tests. |
| H4 envelope and element validation | **Verified corrected.** Read the changed validator, normalizers, evidence rules and oracle generator. Every selected schema'd list element is checked before normalization; malformed elements cannot be silently filtered into empty/partial success. Personally forwarded actual CLI calls through seven adversarial reply proxies: exact ready=[{}], ready=[null], numeric ID, short ID, valid+id-less recall elements, null incoming-edge ID, and id-less namespace entry. Every bootstrap and certification returned exit 1 with zero setup errors. Valid empty/populated payload controls and the 26-case matrix passed. |
| H5 identity/spec evidence and oracle preservation | **Verified retained.** Applicable CLI node/edge/ref identities, label maps and effective app/spec checks remain. Independently ran and inspected the oracle mapping checker against 00187a9, 6066e4d and 424d0bb; no old predicate is unaccounted for. Restored G1 props=null and I1 schema-version predicates remain. Full cell specifications, fixture references and stream specifications are unchanged from the first submission. |
| H6 negative-control causality | **Verified retained.** Record-set controls still require the specifically introduced missing/duplicate reason on a usable subject; unrelated setup errors do not count as detection. Full report_contract and genuine positive controls passed. |

These are bounded regression/hardening findings. They do not promise cryptographic report authenticity, universal coverage of every possible graph/API behavior, or production safety beyond the explicit profile. No new unsupported capabilities were implemented to make the matrix green.

## Exact remaining-counterexample closure

`h4-personal-proxy-matrix.json` preserves each proxy source, command, binary/report SHA-256 and output. `exact-idless-ready-report.json` is the complete report for the former false green.

The prior failure was bootstrap exit 0 when an actual CLI reply was altered to `ready.data.ready=[{}]`. On this commit it is **exit 1**, with both I1 CLI cells explicitly nonconforming rather than normalized into passing empty results. Seven independently generated proxy variants all behaved the same way: complete observed nonconformance, not hidden omission and not blanket setup failure. No production defect is inferred from these deliberately corrupted reply experiments.

## Preservation and repeatability

- All **363 frozen plan-007/008/009 files** match in both primary and execution checkout.
- Protected production crates, apps, ADRs, overview and plan paths have **zero code-branch diff** from the approved execution base. The only project-default policy change is the separately authorized primary-side retry configuration, not a production-code change.
- Original executor evidence rounds 1, 2 and 3 are unchanged against their respective recorded commits.
- Independently recomputed comparisons of executor run 1 versus run 2, and executor run 1 versus this planner run: **103/103 semantic outcomes/assertions and label maps agree**. Only the four previously explained observation digests differ: D17 scratch SQLite bytes, D22 Git commit IDs and two facade receipts with timings. Code/corpus identities match.
- The overview's existing no-change rationale remains appropriate to harness-only changes; no source pin was changed.

## Retry and task state

Actual resolver from the primary checkout reports **max-attempts=10, source=config.json**. This is the supported PIM project default in `.yf/plan/config.json`; the shared installed package fallback remains 3 and was not patched. Current metadata independently read:

- Issues 2.2, 4.1, 4.2: closed, `yf_attempts=3`.
- Issues 3.1, 3.2: closed, `yf_attempts=2`, unchanged.
- No consumed count was fabricated as 10 or reset.
- Real molecule `pim-mol-vp2` remains open and mapped to GitHub #46; reconcile gate `.6` and reconcile task `.7` remain open.
- Intake mirror `pim-w3p` is closed for the previously verified handoff only. GitHub #46 was independently read as OPEN.

## Unwaived tooling blocker and resumption boundary

Installed `pour_fidelity.py` was rerun and still exits **1**. Issue count/IDs, seven dependency edges and four epics match; **gate_count_match=false**, plan 3 versus bd 4. The extra counted object remains the bd-1.3.1 gate-typed Begin wrapper. `gate-consistency` passes, but that does not waive pour fidelity.

### Additional artifact-portability check is red

The final installed portability audit returned **fail**, preserved in `audit.json`. It treats three extensionless archived round-3 inputs as dangling references because their exact captured bytes contain historical absolute temporary paths:

- `evidence/round-3/counterexamples/h2-gitconfig-hooks/gitconfig`
- `evidence/round-3/counterexamples/h2-gitconfig-hooks/pre-push`
- `evidence/round-3/counterexamples/h4-null-payload-proxy/pim-proxy`

Source inspection locates the detector at installed plan_manager.py's dangling-reference scan: it scans `.md`, `.txt` and extensionless files, while honoring the declared fixture carve-outs. The installed OKF-EXTENSION.md already defines `assets/fixtures/**` for raw recorded inputs. These three captures are currently outside that carve-out. This is a packaging finding, not a new production/harness-code defect and not a claim that the old test input bytes should be rewritten.

Master was notified with a proposed **explicitly authorized byte-preserving relocation** into the existing fixture carve-out plus old-path/hash mapping. No relocation, byte rewrite, global exclusion patch or waiver has been performed; the earlier rounds remain unchanged. The status above verifies bounded code repairs only and must not be read as a clean artifact audit or landing authorization. This additional check remains red until its authorized disposition is verified.

The operator selected separate planning of the yf compatibility blocker in `dixson3/yoshiko-flow`, including its self-hosted bootstrap/deployment constraints. **Only the master starts that work and obtains its separate approval.** This planner has not started a tooling plan, deployed tools, changed H0 gate types/dependencies, merged or pushed implementation, or run apply.

Keep the H0 planning/execution tabs and worktrees idle for resumption. After the separately authorized tooling resolution, re-run the required fidelity/landing checks against the actual then-current state. Any implementation changes after this reviewed commit require appropriate re-verification; this report is not a blanket future clearance.
