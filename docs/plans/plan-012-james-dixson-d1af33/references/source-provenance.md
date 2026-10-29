---
type: Reference
okf_spec: OKF-PLAN
description: 'Source copies preserve operator authority and historical context; baseline hashes protect 363 frozen plan-007/008/009 files.'
---
# Source provenance

Baseline: `098ee943080fa0f2a8e389e8b47dfdeaf9b13cad`, already committed/pushed before this planning item. Investigator worktrees additionally contained initial plan bookkeeping at `78c714ce2c87a6e97ca85703e36ef32e1af96e08`; production/test source comparison was empty.

| Local snapshot | Original repository path / source | Interpretation |
| :-- | :-- | :-- |
| operator-direction.md | docs/plans/plan-010-james-dixson-be6339/references/operator-direction.md | Recorded requirements and current no-migration phase policy, not an accepted BPMN architecture |
| execution-order.md | docs/plans/plan-010-james-dixson-be6339/execution-order.md | Recommended bounded order; not approval to execute the roadmap |
| accepted-plan-008.md | docs/plans/plan-008-james-dixson-c340b7/design/operator-decisions.md | Exact scoped acceptance of RQ-1 and AD-1–AD-8, not implementation authorization |
| accepted-plan-009.md | docs/plans/plan-009-james-dixson-5e14fc/design/operator-decisions.md | Exact scoped acceptance/rejection with D4/D5 and PR1-1j limits retained |
| upstream-27.md / upstream-36.md | GitHub dixson3/pim issues 27 and 36 | Full current bodies fetched during planning; historical text inside them is subordinate to current direction |
| defect-14.json through defect-22.json | GitHub dixson3/pim issues 14 through 22 | Full current title/body/state/labels/URL fetched read-only; all OPEN |
| frozen-source-hashes.json | All 363 tracked baseline files under plan-007/008/009 | SHA-256 preservation inventory; not a claim that any historical probe ran now |

The four Markdown source snapshots above were copied unchanged. Their internal relative links refer to their **original repository locations**, not this snapshot directory. The original bundles remain available there; do not edit their frozen files to fix links in a copied reference. Source-linked observations needed for this plan are summarized self-contained in the two findings and corpus contract. A cold executor must verify the original pinned files before translating an oracle; a missing source is not permission to invent expected behavior.

The Archify diagram is a proposed test architecture, not a claim about already-shipped harness components. New policy and corpus-profile files under design/ remain proposed until explicit operator acceptance.
