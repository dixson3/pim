# P7 correction 1 (controller, after independent review)

The independent reviewer judged P7 **not ready**. There are two majors, both about multi-worker coordination. Repros are in `/tmp/pim-edn-controller-3137c65e/P7/review/` (`race.py`, `init_retry.py`); you may read and run them but must not edit them.

Ownership rules are unchanged:

- Work only in the Momotron worktree.
- Make no PIM source change. Fix this on the Momotron side, so the accepted P6 runtime is not reopened.
- Work in the foreground only.
- Make no commits.

## Controller design for the majors

1. **Process-step run start (finding 1).**
   - Only the actor that claimed the step may start its run. Read the claimant from PIM's `assignee`. Any other worker gets `in-progress`.
   - Write `:invocation` with `expected_frontier`. On conflict, re-read and adopt the recorded invocation instead of overwriting it.
   - If a worker discovers it started a run that lost the race, record that run as abandoned and surface it in `status` and `provenance`. Do not silently orphan it.
   - Add an interleaving test based on `race.py`.
2. **Plan-task takeover and attempt overwrite (finding 2).**
   - Pass `expected_frontier` on **every** plan `set`, `close` and `reopen`, and on `run-start`.
   - Act on an `in_progress` step only if this worker is the claimant.
   - `submit` refuses (`stale-attempt` or similar) when the submitter is not the attempt's claimant.
   - Make `_set_attempts` read-modify-write under a frontier check, retrying on conflict.
   - Fix the claim/attempt-write crash window so a retry cannot be reopened by another worker. For example, record the attempt with the claim in one write, or treat a claimed step with a failed last attempt as owned by its assignee.
   - Correct the "Concurrent claims rely on …" sentence in `docs/pim-backend.md`.
   - Add a two-workspace interleaving test, plus a crash-window test.

## Minors

3. **Packet fidelity.**
   - Load the `description_asset` text from `plan-assets/`, as `runner.py:489-490` does.
   - Carry `allowed_operations`, `write_scope`, `permissions`, `session`, `independent` and `outcomes` through, ideally by reusing the runner's helpers.
   - For `executor.adapter` values the PIM backend cannot honour (for example `acpx` or `command`), raise `pim-gap` at init.
   - List each of these in the gap table, and test it.
4. **Orphan runs.** `status` lists runs in a process instance that no step links to. Add a test.
5. **`pim init` atomicity.** Build into a temporary sibling directory and rename it into place, or clean up on failure, so that a retry after a failed init succeeds. Add a test using `init_retry.py`.
6. **Binding resolution.**
   - When `MOMOTRON_PIM_SITE` or `pim.site` is set, load from that path first, by explicit import from the path, without prepending to `sys.path`.
   - If an importable `pim` lacks the document API, fall back to the configured site instead of failing.
   - Record the resolved `__file__` in the `binding` output.
7. **Nits.**
   - Make the fixture's Rust build opt-in (`MOMOTRON_PIM_BUILD=1`).
   - `build_binding` must validate `(site/"pim").is_dir()`.
   - `pim_error` keeps the full `message` in `detail.pim`.

## Validation and report

Re-run the following and report exit statuses and counts:

- `uv run pytest` (full; the YAML-only count must still be 390)
- `MOMOTRON_PIM_REQUIRE=1 uv run pytest -m pim`
- `uv run ruff check .`

Keep the report concise.
