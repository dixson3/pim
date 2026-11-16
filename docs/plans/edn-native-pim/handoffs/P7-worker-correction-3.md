# P7 correction 3 (controller, after re-check 2)

Re-check 2 confirmed that takeover holds up against every race tried. The remaining problems concern CLI identity, plus one gap in crash recovery. The reviewer's repro scripts are `cli.sh`, `gw.py` and `race3.py` in `/tmp/pim-edn-controller-3137c65e/P7/review/`. You may read and run them; do not edit them. The usual rules still apply.

## Controller design for claimant identity

- **`pim run` (one long-lived process).** Keep the default claimant unique per process, as it is now.
- **`pim next` and `pim submit` (many separate invocations).**
  - Use a stable **session claimant**.
  - Resolve it in this order: `--claimant`, then the `MOMOTRON_CLAIMANT` environment variable, then a claimant generated once and saved per workspace in a gitignored local file such as `<ws>/.momotron-claimant`. Use the file name you think fits best, and document it.
  - This lets a single session's next → submit → next loop work without extra flags. Concurrent CLI workers on one workspace must set distinct `--claimant` or `MOMOTRON_CLAIMANT` values; state this clearly in the docs.
  - Include the effective claimant, and where it came from, in every reply.
- **Submit** (finding 2). `pim submit` uses the session claimant and never falls back to the packet's claimant. Submitting another worker's attempt must give `not-claimant`. The only exception is an explicit `--as-holder` flag, and when it is used the reply must report it prominently.

## Fixes

1. **Session claimant (finding 1).** Implement the design above. Replace `test_cli_drives_a_workspace` with a loop that never passes `--claimant`.
2. **Submit impersonation (finding 2).** Fix as described above, with tests.
3. **Gateway crash window (finding 3).** In `_advance_run`, when the claimant's running occurrence is an `exclusive-gateway`, call `run-complete` on it so PIM routes it. Never hand a gateway out as a task packet. Add the `gw.py` crash case as a test.
4. **Visible holders (finding 4).**
   - Each `in-progress` entry includes the step's assignee, the open attempt id, and when the step was claimed or how long it has been held.
   - Add a hint to pass `--claimant`, or to run `pim takeover` if the holder is gone.
5. **Losing process takeover (finding 5).** Before calling `run-fail`, verify holdership and the frontier, so that a takeover which is going to lose a race fails before it spends retry budget. If a race is still possible after that check, say plainly in the reply that the PIM attempt was failed but reassignment lost, and record the outcome. Document the residual.

## Report

Re-run the full suite (YAML-only must still be 390 tests), the PIM-required suite, and ruff. Report concisely.
