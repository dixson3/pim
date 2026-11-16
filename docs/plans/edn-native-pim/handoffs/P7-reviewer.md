# P7 independent review: Momotron integration with PIM EDN (pim-pan.8)

You are an **independent, read-only reviewer**, launched through acpx by the plan controller. The implementation worker is idle.

## What to review

The changes in the Momotron worktree `/Users/james/workspace/dixson3/momotron-pim-edn-p7` (branch `pim-edn-p7`, based on `fdd1768`; see `git -C <worktree> status` and `git diff`):

- `momotron_lib/{pim_backend,pim_convert,verbs_pim}.py`;
- the changes to config, schema, cli and conftest;
- the `pyproject.toml` / `uv.lock` changes;
- the EDN fixtures;
- `tests/test_pim_{parity,backend,convert}.py`;
- `docs/pim-backend.md`.

PIM source was not changed in P7. Use these PIM references:

- `docs/plans/edn-native-pim/` — `plan.md` P7, `contracts.md` §M, `decisions-P6.md`, `evidence/P6.md`, `evidence/P7a.md`, `handoffs/P7-worker.md`.

## Rules

- Read-only in both repositories.
- **Never touch the primary Momotron checkout** at `~/workspace/dixson3/momotron`; it holds someone else's work.
- Put scratch files only under `/tmp/pim-edn-controller-3137c65e/P7/review/`.
- You may run the worktree's tests (`uv run pytest`, `MOMOTRON_PIM_REQUIRE=1 uv run pytest -m pim`) and the CLI on scratch copies. Use only `uv run` for Python.
- Do not launch agents.

## Challenge

1. **Ownership: no second implementation of PIM semantics in Python.**
   - Does any Python code compute readiness, activation, routing, skip or identity itself, instead of asking PIM?
   - Is the plan-task retry budget kept in Momotron a justified exception, and is it clearly documented?
   - Is the low-level #47 facade avoided?
2. **Parity is real.**
   - Do the parity tests compare meaningful observables, or only things that are trivially equal?
   - Are the routes (accept/refine/default), check gating, bounded retries and resume actually exercised against PIM?
   - Is the ready-order difference acceptable and documented?
3. **Field mapping and gaps.**
   - Is every §M field either mapped or reported as a gap?
   - Can any field be silently dropped by the converter or the backend?
4. **Durability and concurrency.**
   - Resume in document and frozen modes.
   - Orphan runs if a crash happens between `run-start` and recording `:invocation`.
   - Use of `expected_frontier`.
   - Behaviour of two concurrent Momotron workers.
5. **Isolation and defaults.**
   - The YAML default must be unchanged: the 390 existing tests pass, and the backend is off unless configured.
   - "No Rust" holds at runtime.
   - How the binding is located, and whether that is safe.
   - Nothing is published.
   - Nothing launches real agents in the tests.
6. **Error envelopes.** Are PIM's code, document_code, rule, diagnostics and exit_code surfaced usefully?

## Output

List findings, most severe first. For each finding give:

- severity: blocker, major, minor or nit;
- file:line;
- a reproduction;
- a suggested fix.

Then list what you confirmed, and end with a one-line verdict. Do not pad.
