# Plan-008 operator review input

The locally served review page writes `review-record.json` in this directory when the operator explicitly presses **Save review record to repo**. No record exists until that first save. Loading the page or changing a radio button alone does not write this file.

## Reconciliation recorded

On 2026-10-27 the operator requested “reconcile and commit”. All nine accepted items were reconciled. Current authority is repository path `docs/plans/plan-008-james-dixson-c340b7/design/operator-decisions.md`; [reconciliation.json](reconciliation.json) records the exact input hash and scope. Shared curation is required, activating the accepted AD-3 P-style app-opt-in direction. Implementation remains unauthorized.

The raw [review-record.json](review-record.json) is preserved unchanged. Its `repositoryApplied: false` is historical input metadata; the separate reconciliation receipt records application. Any subsequent draft with a different hash requires a new reconciliation—it does not silently change accepted decisions.

## Workflow handoff

When the operator asks to reconcile the review, read this JSON as input. It contains all nine review items: exact AD-1–AD-8 proposed clauses and the separately labeled RQ-1 shared-curation requirement question, with decisions and comments.

Check its `planId`, `sourceCommit`, `catalogFingerprint`, source hashes and full item statements against the committed catalog snapshot at `docs/plans/plan-008-james-dixson-c340b7/references/operator-review-catalog.json` before interpreting it. Status is one of `accept`, `reject`, `defer` or `unreviewed`. Preserve conditions and comments; rejecting a proposal does not select its opposite. Deferred/unreviewed items remain unresolved.

The saved input was an unapplied, self-reported operator review draft; subsequent authorization and reconciliation are recorded above. Saving alone never updates the ADR or automatically invokes yf-plan. The workflow must explicitly read and reconcile the record. Implementation authorization is still false.

Older shortened-text review choices must not be applied to the full clauses without re-review. The page can recover their comments with all choices reset to unreviewed.

## Review service

Start from the repository root:

```bash
uv run --no-project .archify/review-plan-008-20261027-083324/serve.py --port 54280
```

Use the printed localhost URL, then Save/Load. The server writes only the fixed review-record path, validates the catalog, refuses stale concurrent saves, and never commits. The page and source/test files are local artifacts, not part of the landed ADR.
