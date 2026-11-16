# P7 worker prompt: Momotron integration with PIM EDN (pim-pan.8)

You are the **P7 implementation worker**, launched through acpx by the Opus plan-controller `pim-edn-plan-controller`. The controller supervises you synchronously, reviews your diff, runs its own checks and owns all bookkeeping.

## Repositories and isolation (read first)

### PIM

- Path: `/Users/james/workspace/dixson3/pim`, branch `main`.
- The P1–P6 and P7a source is uncommitted by design. Do not reset, stage or commit any of it. `.pi/` is unrelated; leave it alone.
- P7 may make small PIM changes only where the integration genuinely needs them, for example a binding convenience. Report each one separately.

### Momotron

- Path: `/Users/james/workspace/dixson3/momotron`. It has **no AGENTS.md**. Its instructions are `README.md`, `SPEC.md`, `docs/architecture.md` and `docs/handoff.md`; read them.
- The primary checkout, on `main` at `fdd1768`, holds **someone else's uncommitted work**: modified README, SPEC, `docs/architecture.md`, `docs/handoff.md` and `skills/momotron/scripts/momotron_lib/commands.py`, plus untracked docs. **Do not modify, stage, stash or reset anything in the primary Momotron checkout.**
- Create an **isolated worktree** and do all Momotron work there:

  ```sh
  git -C ~/workspace/dixson3/momotron worktree add -b pim-edn-p7 /Users/james/workspace/dixson3/momotron-pim-edn-p7 fdd1768
  ```

  Leave your changes there **uncommitted**, for operator review. Do not push, and do not merge.

### Momotron's stated design

"No Rust, no beads, no database. Python ≥ 3.12, PyYAML, `uv`."

- The PIM integration must therefore be an **optional backend**: an optional dependency or extra plus a configuration switch.
- The default YAML path must keep working unchanged.
- **B-9 (conservative default):** do not remove any YAML support.

## Authority and contracts

- `docs/plans/edn-native-pim/plan.md` P7.
- `contracts.md` §M: the Momotron inventory and the field mapping table.
- `decisions-P6.md`: the accepted bounded process profile.
- `evidence/P6.md`: the process runtime API and spelling.
- `evidence/P7a.md`: the binding API.
- **B-7 is resolved as the native binding path.** Momotron calls PIM through the Python binding (`pim.doc_*` / `pim.doc`, P7a and P6), not through a JSON CLI adapter. If the binding cannot be imported from Momotron's environment without heavy machinery, stop and report it before choosing another path.
- **Ownership:**
  - PIM owns graph and app semantics: readiness, process activation and routing, run, occurrence and attempt identity, and durable state.
  - Momotron remains the **executor**: it runs agents and commands and checks, then reports completion through PIM's app interface.
  - **No second implementation of graph or app semantics in Python.** A Python EDN reader is acceptable only for editor tooling.
- **#47:** never route data through the lossy low-level `Facade`.

## Deliverable

1. **EDN fixtures.**
   - Convert the two cited YAML examples into `.edn`:
     - `skills/momotron/processes/research/examples/plan-with-research.yaml`, an issue plan with a process invocation, plus its dependencies, executors, checks and criteria;
     - `skills/momotron/processes/research/process.yaml`, the research process.
   - Start from P0 F-01 and F-04, which already mirror them.
   - Keep the originals as regression evidence.
   - Map every relevant field listed in §M: epics, dependencies, process invocation and params, executor, descriptions, checks (including argv), outputs, rework and criteria.
   - Any field the bounded profile cannot represent is a **recorded gap** with an explicit diagnostic or note. It is never silently dropped. Known gaps: human approval `gate` steps, `subprocess`, planning-only features, and the review process semantics.
2. **Optional PIM backend in Momotron** (in the worktree), for example `momotron_lib/pim_backend.py` plus config and CLI wiring.
   - **Plan bundles authored in `.edn`:** validate through PIM, instantiate an instance file, and derive ready work from PIM's issue-app readiness.
   - **Process runs:** start a run through PIM's process runtime. Momotron's runner asks PIM for actionable occurrences, executes them with its existing executor and checks machinery, and reports results (`outputs.route`, success or failure) back through PIM. Retries and attempts are PIM attempts.
   - **Resume:** close and reopen, using document mode and/or a frozen SQLite store, and continue with the same ids.
   - **Provenance:** process invocation and cross-run provenance must stay distinguishable. A plan step that invokes a process links to its PIM run.
   - **Error envelopes:** surface the binding's `code`, `document_code`, `rule`, `diagnostics` and `exit_code` usefully in Momotron's own error reporting.
3. **Tests in Momotron** (pytest, in the worktree):
   - **Behavioural parity:** the same plan and process run under the YAML path and under the PIM-EDN backend. Equivalent work becomes ready in the same order. Routes behave the same (accept, refine, default), checks gate success, and retries are bounded.
   - Resume mid-run.
   - Error-envelope surfacing.
   - The default YAML suite is unchanged and still passes.
   - Run the whole suite: `uv sync && uv run pytest && uv run ruff check .`, plus the PIM-backed tests. Skip the PIM-backed tests cleanly when the binding is unavailable, but they **must run** in this environment.
4. **Binding build for Momotron.**
   - Document and script how the worktree's environment gets the locally built `pim` Python package: for example a uv path dependency or an extra pointing at `crates/pim-py`, built with the existing `uv run crates/pim-py/scripts/build_native.py`.
   - Nothing is published to PyPI.
5. **No agents or real external effects in tests.** Use Momotron's existing fake or test adapters. Do not launch real agent CLIs.

## Validation (report exit statuses and counts)

**Momotron worktree:**

- `uv sync`
- `uv run pytest` (full, with counts)
- `uv run ruff check .`
- the PIM-backed tests (show that they ran)

**PIM**, if you changed it:

- `cargo fmt --check` on the changed crates
- `cargo clippy --workspace --all-targets -- -D warnings`
- `cargo test` on the changed crates
- the Python binding tests
- `scripts/doc-parity.sh`

Run everything in the **foreground**. Never end your turn while a command you started is still running.

## Prohibitions

- **Do not:**
  - commit or push in either repository;
  - touch the primary Momotron checkout;
  - edit PIM bookkeeping (beads, plan, log, handoffs or evidence);
  - launch agents or acpx sessions;
  - publish.
- **Do not change** `pim-core` or the persistence formats.

## Return format

1. The worktree path and branch, and the files changed in each repository.
2. The integration design: ownership split, the call flow, and configuration.
3. The field mapping table with gaps.
4. Commands, with exit statuses and counts.
5. Parity and resume evidence.
6. Interpretations and residual gaps, plus notes for P8.

## Appendix: how Momotron should drive a PIM run (from the P6 worker; verify against the code)

1. Create the instance and start the run:

   ```python
   pim.doc_instantiate(definition, inst)
   run = pim.doc_run_start(inst, "<process-alias>")["result"]["run"]
   ```

2. Loop on `r = pim.doc_run_ready(inst, run)` until `r["completed"]` is true or `r["actionable"]` is empty.
3. Handle each entry `a` in `r["actionable"]`:
   1. Claim it: `c = pim.doc_run_claim(inst, a["occurrence"], by=worker)["result"]`.
   2. If `a["kind"] == "exclusive-gateway"`, complete it with no outputs: `pim.doc_run_complete(inst, a["occurrence"], attempt=c["attempt"])`.
   3. Otherwise run the executor described by `a["executor"]` with Momotron's machinery, then run the checks in `a["checks"]`.
   4. If the executor and checks pass, call `pim.doc_run_complete(..., attempt=c["attempt"], outputs={..., "route": ...}, result={...})`.
   5. If they fail, call `pim.doc_run_fail(..., attempt=c["attempt"], reason=...)`.
4. Use `expected_frontier=` for optimistic concurrency. Use `frozen=True` with a SQLite store.
5. Treat `PimError.code == "conflict"` (exit 4) as "someone else won the race".
6. Momotron must handle these itself, because PIM does not:
   - run parameters and `{param:…}` substitution;
   - human gates and subprocess expansion, which are outside the bounded profile and must be recorded as gaps.
