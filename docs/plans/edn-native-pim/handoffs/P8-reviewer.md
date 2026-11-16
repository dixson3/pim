# P8 final integrated review: PIM EDN delivery (pim-pan.9)

You are an **independent, read-only reviewer**, launched through acpx by the plan controller. No worker is active. Review the **integrated result** of the whole plan, not a single phase:

- **PIM:** the uncommitted working tree in `/Users/james/workspace/dixson3/pim`, compared with baseline `d60bacc` (`git diff d60bacc`, plus the untracked files under `crates/`, `apps/process.toml`, `scripts/doc-parity.sh` and `docs/pim-edn/`), together with the P8 overview and documentation changes.
- **Momotron:** the worktree `/Users/james/workspace/dixson3/momotron-pim-edn-p7` (branch `pim-edn-p7`).

Plan, contracts and evidence are in `docs/plans/edn-native-pim/` (`plan.md` P8, `contracts.md` with its Amendments, `decisions-P6.md`, and `evidence/P0.md` through `P7.md` and `P7a.md`).

## Rules

- Read-only in both repositories.
- Never touch the primary Momotron checkout.
- Put scratch files only under `/tmp/pim-edn-controller-3137c65e/P8/review/`, and set `CARGO_TARGET_DIR` there for any build.
- You may run tests and the built binaries on scratch copies.
- Use `uv run` for any Python.
- Do not launch agents.

## Challenge

These are the plan's P8 review targets, applied across phase boundaries.

1. **Identity and provenance loss.** Follow an end-to-end trace: author an EDN plan, instantiate it, operate on it, freeze it to SQLite, restore it, resume it, continue it, and export it again. At each step, check whether ids, `at`, `by`, lamports, alias carriers, lineage or run history change or are lost. Include a process run in the trace.
2. **Dependency direction.** Check the direction of the `depends-on`, `contains` and `parent-child` edges, and check flow direction against readiness and activation.
3. **Duplicate import.** Check repeated instantiate, restore, `app-import` and `run-start`.
4. **Partial multi-namespace writes.** Check whether `_config` and the user namespace are ever committed separately, including across `update`, freeze and restore.
5. **Stale claims.** Check document mode, frozen mode, generic SQLite and Momotron workers.
6. **Source corruption.** Check `edit`, document writes and crash windows.
7. **Process-state conflation.** Check that readiness and activation are kept apart, that runs, occurrences and attempts are distinct, and that definition pinning holds.
8. **Documentation accuracy.** Check `docs/pim-edn/*`, the overview change and `skills/pim/SKILL.md`:
   - Do the examples actually run and produce the shown output?
   - Is every implemented, accepted or proposed status accurate, including "implemented in reviewed working tree, uncommitted"?
   - Is any known limit missing from `limits.md`?
9. **Boundaries.**
   - No `pim-core` change.
   - The persistence-format changes are limited to the documented B-10 `float_roundtrip` decode fix.
   - No publication.
   - The primary Momotron checkout is untouched.

## Output

List findings, most severe first. For each finding give:

- severity: blocker, major, minor or nit;
- repository and file:line;
- a reproduction;
- a suggested fix.

Then list what you confirmed, and end with a one-line verdict on whether the plan's P8 acceptance is met. Do not pad.
