---
type: Evidence
okf_spec: OKF-PLAN
description: Corrections to stale counts reported during plan-007 execution, the scenario-count reconciliation and the portability repair.
---
# Execution corrections and reconciliation

Material corrections to figures reported during execution, kept beside the evidence so the
package states its own errata. Counts in the review record (`evidence/independent-review.md`)
are point-in-time and correct for when they were taken; they are not restated here.

## Scenario count reconciliation (to the current 37)

| When | Event | Total | Run | Not run |
| :-- | :-- | --: | --: | --: |
| Issue 1.3 close | registry as committed | 35 | 32 | 3 |
| Issue 2.2 | S-F3-05 added (revision R4) after the confounded R2 step | 36 | 33 | 3 |
| Issue 3.2 | S-F3-06 added (revision R6) after independent review F1/F2 | 37 | 34 | 3 |

Current state (`evidence/baseline/results.json` counts): 37 scenarios, 34 run twice, 3 not-run
(S-F4-03, S-F10-04, S-F10-05). Revisions R1-R7 are listed in `capture/scenarios.json`.

## Stale figures reported earlier

| Where reported | Stated | Correct at that time | Status |
| :-- | :-- | :-- | :-- |
| Close reason of bead `pim-mol-72i.1.4` (Issue 1.3) | "37 scenarios (34 run, 3 not-run)" | 35 (32 run, 3 not-run) | corrected by a comment on the bead during 2.2 |
| Epic 1 milestone notification to the parent pane | "37-scenario registry over F1-F10" | 35 scenarios | corrected here; notifications are not editable |
| `capture/requirements.json` R-36 first draft | "11 of 35 run scenarios" differ only in order | 10 of 34 (S-F5-03 differs in content) | corrected before the 3.2 commit |
| Issue 2.2 run summary | "with_divergence" 8, counted from unmatched checks | 9 scenarios with unmatched checks; 8 diverging by recorded verdict | results.json now reports both counts (confirmation finding 4) |

## Portability repair (after delivery audit)

The parent's run of the installed `plan_manager.py audit` on the execution worktree failed
`dangling-refs`. The scan treats `../` and absolute-path prefixes outside code spans in bundle
`.md`/`.txt` files as dangling references. The repair made no change to audit rules or
exclusions and no edit to captured output:

- **Narrative links** in `capture/handoff.md`, `capture/non-beads-scenarios.md`,
  `capture/requirements.md`, `capture/source-scope.md` and `evidence/isolation.md` that climbed
  with `../` are now bundle-root paths in code spans. The two pim AppSpec links are GitHub
  permalinks pinned to pushed `origin/main` `d0b17f0`, whose `apps/guidance.toml` and
  `apps/provenance.toml` blobs (`d3016a30`, `48fa9faf`) are identical to the execution base
  `9f97cd5`. Meaning is unchanged.
- **Captured help text:** the 51 `evidence/bd-1.3.1-help/*.txt` captures are now `*.md` verbatim
  wrappers (`probes/verbatim.py`). Each holds the original bytes inside a `text` fence, with the
  original sha256 in its header. That sha256 matched the pre-conversion file in all 51 cases, and
  `probes/test_verbatim.py` re-derives and re-checks them. The two captures that tripped the scan
  hold bd's own documentation examples (`/home/user/.beads-dolt/myproject` in `bd dolt --help`,
  `../other-repo` in `bd repo --help`). These are bd's text, not leaked host paths. The scanner
  reads the wrappers through the verifier, and `capture/call-sites.json` regenerated
  byte-identical, apart from one adjudication reason whose cited path moved from `.txt` to `.md`.
- The relocation to the audit's fixture carve-out (`assets/fixtures/**`) was considered and
  rejected: the yf-plan OKF extension forbids using it to silence a live bundle member.
