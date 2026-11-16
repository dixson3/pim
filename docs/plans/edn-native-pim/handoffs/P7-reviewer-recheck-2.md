# P7 reviewer re-check 2 (read-only)

The worker reports these changes:

- **Takeover command.** New `momotron pim takeover WS --step S --from OLD [--claimant NEW]`. It is frontier-checked.
  - **Plan task:** the takeover is one write. It marks the old attempt abandoned, reassigns the task and opens a new attempt.
  - **Process step:** the takeover calls `run-fail` with reason "abandoned", which spends retry budget. When the budget is exhausted, the step reports `blocked`.
- **`needs-takeover`.** `_next` now returns `needs-takeover` instead of resuming another worker's attempt.
- **Claimants.** The default claimant is unique per worker (`<user>@<host>:<pid>:<rand6>`). Explicit claimants are documented as needing to be unique.
- **Plan-task claims.** These now use PIM's issue-app `claim` first, then a separate frontier-checked attempt write. The assignee can recover the crash window between the two. A retry releases the assignee in the same write as the failure.

The controller verified:

- 447 passed;
- 53 PIM-backed tests passed in required mode;
- ruff is clean.

The rules are the same as before: read-only, and scratch files go only under `/tmp/pim-edn-controller-3137c65e/P7/review/`.

Re-run `reassign.py` and `race2.py`, adapted with distinct and with default claimants. Try to break:

- takeover: concurrent takeovers, and a takeover racing a late submit from OLD;
- the new claim-then-attempt window;
- the release-on-retry path.

Report only findings that remain or are new, each with severity, file:line and a repro. Then give a one-line verdict.
