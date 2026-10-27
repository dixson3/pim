---
type: Reference
okf_spec: OKF-PLAN
description: 'Append-only log of amendments to the oracles frozen by Issue 1.1 in capture/scenarios.json; empty at freeze.'
---
# Oracle amendments

`capture/scenarios.json` was frozen by Issue 1.1 (`frozen: true`, `frozen_at_issue: "1.1"`)
before any candidate model was written. Expected outcomes may not be edited silently.

## Rule for adding an entry

1. An amendment is needed whenever a later issue changes any `oracle[].expect`, adds or removes
   an assertion, changes a fixture/policy/spec that an expectation depends on, or retargets a
   negative control.
2. Append one row per changed assertion to the table below **in the same commit** that edits
   `capture/scenarios.json`. Never delete or rewrite an earlier row; a reversal is a new row.
3. `old` and `new` quote the expectation text exactly. `reason` states the evidence (command +
   result, or source line) and whether the change corrects a mis-specified oracle (as plan-007
   did for S-F5-01/S-F10-03) or reflects a measured current-library fact. Changing an
   expectation because a favoured candidate fails it is not a valid reason.
4. Measured current-library results that contradict a calibration assertion are recorded as
   evidence first; the assertion is amended only if it mis-stated shipped behaviour, never to
   turn a candidate's fail into a pass.
5. The 3.2 validator treats any difference between the frozen oracle and this table's
   cumulative amendments as a failure.

## Amendments

| # | Scenario.assertion | Old expectation | New expectation | Reason (evidence) | Issue | Commit |
| --: | :-- | :-- | :-- | :-- | :-- | :-- |
