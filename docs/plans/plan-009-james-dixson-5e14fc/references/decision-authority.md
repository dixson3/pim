---
type: Reference
okf_spec: OKF-PLAN
description: 'Accepted lifecycle clauses constrain #24: shared P-style opt-in curation, app-owned completion, and explicit journaled edge removal; deletion/cascade/restore policy remains undecided.'
---
# Decision authority and provenance

## Current authority order

1. The operator's request to plan #24 authorizes this planning activity, not implementation or the resulting deletion recommendation.
2. Plan-008 scoped operator acceptance at commit `30052b3`: verbatim snapshot `references/lifecycle-accepted.txt` and original input `references/lifecycle-review-record.json` (bundle-root paths). The saved JSON is historical input; the accepted document records subsequent reconciliation. Its nine accepted items are RQ-1 and AD-1–AD-8, not the entire investigation contract catalog.
3. The **Current operator decisions** section of `references/upstream-7.md` accepts stable birth-hash assertion-instance identity and distinguishes that direction from outstanding ED choices. Historical preference-only text later in that snapshot is superseded. Lifecycle wording that predates plan-008 is likewise superseded by item 2.
4. `references/upstream-24.md` specifies the questions and expected outputs. Incident-edge removal on node deletion is the preferred direction to investigate, not an accepted cascade algorithm.

The original accepted lifecycle document is published at [commit 30052b3](https://github.com/dixson3/pim/blob/30052b3/docs/plans/plan-008-james-dixson-c340b7/design/operator-decisions.md). Its raw text is preserved as `.txt` so relative links remain evidence of the original document rather than dangling links in this new bundle.

## Binding constraints

Participation, visibility, completion, existence and retention remain distinct. Views and P-style shared curation coexist. Independent exclusion never releases unfinished prerequisites. AD-8 requires completion or explicit, named, journaled edge removal to release a dependent; removal must not fabricate a success observation. Pure endpoint-derived suppression is therefore a constrained comparison, not an automatic policy selection. Any incompatibility requires rejection or an explicit proposed amendment, separately approved before adoption.

Stable edge identity and immutable endpoints/type constrain restoration, provenance and parallel assertions. Payload updates alone do not restore a removed edge. Cross-namespace edges and non-task/cyclic graphs remain supported domain cases. External-reference strings remain opaque and never cause replay to resolve remote content.

## Outstanding decisions

No deletion scope, multi-namespace atomic protocol, restore policy, cancellation policy, gate synthesis algorithm, graph-wide run owner or physical purge mechanism is accepted here. No active pim stores exist; no exhaustive legacy migration is required. Fixtures and real beads data remain protected.

## Upstream handoff boundaries

#24 is included. #7 is partially informed and remains open. #23 supplies completed investigation and scoped acceptance, not new work. #15/#16 are independent defect/regression inputs. #25/#8/#26 receive interfaces, not implementations. #27/#28/#29/#30 remain separate and cannot be closed by this plan. Plan-003 encryption remains scoping.
