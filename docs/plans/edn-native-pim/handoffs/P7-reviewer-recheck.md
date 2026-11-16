# P7 reviewer re-check (read-only)

The worker reports that findings 1–9 are fixed. Claimed changes:

- **Step ownership and invocation**
  - Ownership of a step goes to its PIM assignee.
  - `:invocation` is written as a read-modify-write under a frontier check. A conflicting invocation is adopted, and the losing run is recorded under `:abandoned_runs`.
  - `status` lists `orphan_runs`.
- **Concurrency on plan and run writes**
  - `expected_frontier` is passed on every plan and run write.
  - Claim, attempt and failure transitions each happen in a single write.
  - Submits from a worker that is not the claimant are refused with `not-claimant`.
- **Packets and adapters**
  - Packets now carry `description_asset`, `outcomes`, `allowed_operations`, `write_scope` and `permissions`.
  - Unsupported adapters produce `pim-gap` at init.
- **Init and binding**
  - `init` is atomic: it builds a temp sibling and then renames it.
  - The binding is loaded from an explicit site path without touching `sys.path`.
- **Tests:** a new `tests/test_pim_coordination.py` with 18 tests.

The controller verified the worktree: 438 passed, 44 PIM-backed in required mode, and ruff clean.

**Context.** Momotron `main` has since moved to `4b62f96`. The operator committed their pending documentation and CLI work. The P7 patch applies cleanly to it, with no file overlap. On the rebased tree, 395 tests pass plus the 44 PIM-backed tests. Its one failure, `tests/test_handoff.py::test_handoff_reports_revisions…`, already fails on `4b62f96` without P7.

**Rules (unchanged).** Read-only. Never touch the primary Momotron checkout. Scratch files go only under `/tmp/pim-edn-controller-3137c65e/P7/review/`.

**What to do.** Re-run `race.py` and `init_retry.py` in their intended adversarial form, adapting them in scratch where the API changed. Try to break the new coordination. Look for:

- a remaining interleaving that duplicates or loses work;
- a write that still lacks a frontier check;
- an ownership rule that can deadlock, for example an assignee who crashes forever, and whether that is documented;
- regressions in single-worker parity.

Report only remaining or new findings (severity, file:line, repro), then a one-line verdict.
