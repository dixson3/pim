# P7 correction 2 (controller, after the re-check)

The re-check confirmed that the original races are fixed. It found two new majors and two minors. The repros are `reassign.py` and `race2.py` in `/tmp/pim-edn-controller-3137c65e/P7/review/`; you may read and run them but not edit them. The same rules apply as before: work only in the worktree, change no PIM source, work only in the foreground, and do not commit.

1. **Major: recovering from a crashed assignee.**
   - Add an explicit, operator-invoked `momotron pim takeover STEP --from OLD [--claimant NEW]` (CLI plus a `Workspace` method). It is frontier-checked.
   - **Plan task:** a single frontier-checked write marks OLD's open attempt `abandoned` (keep it, with `abandoned_by`/`reason`), sets `assignee=NEW`, and opens a new attempt for NEW. NEW can then submit.
   - **Process step:** call `run-fail` on OLD's running PIM attempt with reason `abandoned: takeover by NEW`, then reassign the step. PIM has no release verb (a P6 residual), so this spends one unit of the PIM retry budget. Document that. If the budget is exhausted, the occurrence becomes `blocked`, and the response must say so clearly.
   - **`_next` must not resume** an open attempt whose claimant differs from the current assignee. It reports `needs-takeover` (naming OLD) instead.
   - Correct the recovery procedure in `docs/pim-backend.md`.
   - Add tests: plan-task takeover then submit; process-step takeover then continue; takeover refused when OLD is not the holder; a stale frontier.
2. **Major: claimant identity.**
   - The default claimant must be unique per worker process: for example `<user>@<host>:<pid>:<random6>`, generated once per process or Workspace.
   - An explicit `--claimant` overrides the default.
   - Document that explicit claimants must be unique per concurrent worker. Include the effective claimant in `next` and `run` output.
   - Add a test: two default-claimant workspaces or processes never receive the same work (based on `race2.py` R3 and R4).
3. **Minor: plan tasks should use PIM's `claim` verb.**
   - Claim plan tasks with PIM's issue-app `claim` (`doc_claim`, frontier-checked), so app rules apply.
   - Write the attempt record afterwards as a separate frontier-checked `set`.
   - The crash window (claimed but no attempt yet) must be recoverable by the assignee on resume, which recreates the attempt. Test that window.
4. **Nit.** Reword the `run-start` frontier claim in the docs: uniqueness comes from the assignee check plus the invocation record.

Re-run the full suite (`uv run pytest`; YAML-only must still be 390), `MOMOTRON_PIM_REQUIRE=1 uv run pytest -m pim`, and `uv run ruff check .`. Report concisely.
