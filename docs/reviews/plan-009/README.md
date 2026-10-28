# Plan-009 operator review input

The local review page writes `review-record.json` here only when the operator presses **Save review record to repo**. Opening the page, selecting a radio button, or browser-local autosave does not write the repository record.

## Review scope

Fifteen independently reviewable items:

- `REC-01` through `REC-12`: the full proposed deletion ADR recommendations, including all qualifications and limitations.
- `INT-01`: whether deletion-emitted, individually named removals count as explicit removals under accepted AD-8.
- `INT-02`: whether parent-propagated release inherits its underlying named-removal/completion mechanism.
- `AD-8a`: the separate proposed amendment allowing a node tombstone itself to count as removal of every incident edge. The investigation recommends against it; no choice is preselected.

No blanket ADR vote replaces these choices. A partial review is valid. Rejecting a statement does not automatically choose an alternative. Shipping restore (D4) and selecting app-specific cancellation/cascade policies (D5) are not silently decided by accepting optionality; record a preference or follow-up in comments.

## Reconciled decisions — 2026-10-28 UTC

The operator authorized reconciliation and commit: INT-01/INT-02 and REC-01–REC-12 are accepted; AD-8a is rejected. Current authority is repository path `docs/plans/plan-009-james-dixson-5e14fc/design/operator-decisions.md`. [reconciliation.json](reconciliation.json) binds this action to the exact input hash; the raw [review-record.json](review-record.json) remains unchanged.

The input's `repositoryApplied: false` describes its saved draft state; the separate receipt records subsequent application. Implementation remains unauthorized. #34 tracks safe reversible restore and D4 rollout; #35 tracks production preview/apply enforcement. D5 app policies are explicitly assigned to existing #7/#29. Other existing owners are retained rather than duplicated.

A later save or different input hash does not silently alter accepted decisions. The original page is pinned to pre-reconciliation source text; regeneration/re-review is needed before saving a new version against changed sources.

## Workflow handoff

Read the JSON explicitly when the operator asks to reconcile it. Validate its source revision, hashes, catalog fingerprint, all fifteen unique IDs and complete statements against the committed catalog snapshot at `docs/plans/plan-009-james-dixson-5e14fc/references/operator-review-catalog.json`. The builder pins the source files at generation time; a changed source requires a new review version, not an unchecked import.

Saving is **not** reconciliation, a commit, ADR acceptance or implementation authorization. The raw record has `recordType: operator-review-draft`, `repositoryApplied: false` and `implementationAuthorized: false`. Archive the exact input and catalog when authorized to reconcile; record acceptance separately rather than rewriting the original evidence.

C's 265/265 binding headline includes 29 passes whose INT-01 condition is now confirmed by the operator; this does not establish production correctness. INT-02 has zero frozen dependencies. Supplemental cases do not count toward frozen coverage. The unseen concurrent retry/restore race remains unresolved and must not be represented as fixed or implementation-ready by a review save.

## Local service

From the repository root:

```bash
uv run --no-project .archify/review-plan-009-20261027-171154/serve.py --port 54281
```

Use the printed loopback URL. The server validates inputs, source hashes and revision before atomic replacement, and refuses cross-origin access, symlink targets and stale-tab overwrites. Download/import remains available without the service. Plan-008's record is a separate path and cannot be imported as a plan-009 review.
