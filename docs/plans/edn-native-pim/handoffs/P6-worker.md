# P6 worker prompt: bounded process execution (pim-pan.7)

You are the **P6 implementation worker**, launched through acpx by the Opus plan-controller `pim-edn-plan-controller`. The controller supervises you synchronously, reviews your diff, runs its own checks and owns all bookkeeping. Work in `/Users/james/workspace/dixson3/pim` (branch `main`), and read `AGENTS.md` first.

## Inherited working tree

The working tree is uncommitted by design. Do not reset, stage or commit any of it.

- It holds the P1–P5 and P7a source. See `evidence/P1.md` … `evidence/P5.md` and `evidence/P7a.md` for the exact APIs.
- `.pi/` is unrelated; leave it alone.
- Build on the tree. Fix earlier defects only if they block you, keep the fix minimal, and report it separately.

## Authority (operator decision, 2026-11-15)

`docs/plans/edn-native-pim/decisions-P6.md`: **Decision 1 = yes, Decision 2 = A**. The operator accepted these for this plan's bounded slice only. Implement **exactly** that profile:

1. **Ship `apps/process.toml`.**
   - Start from `fixtures/sketch/process-app.sketch.toml` (S-03).
   - Kinds: `process`, `start-event`, `end-event`, `task`, `exclusive-gateway`, plus the execution kinds below.
   - Edge types `sequence-flow` and `element-of` are **non-blocking**.
   - Add it to the embedded shipped catalog (`pim-document` `EMBEDDED_APPS` and the `pim-app` embedded apps), byte-equal to the file.
   - Follow the existing shipped-app conventions in `apps/*.toml` and ADR 0012.
2. **Identity (C12).** Each of the following is a graph node, linked as shown:

   | Node kind | Links |
   | :-- | :-- |
   | `process-run` | `instance-of` → the process node |
   | `occurrence` | `occurrence-of` → the element; `in-run` → the run |
   | `attempt` | `attempt-of` → the occurrence |

   - At most one occurrence per element per run, because the graph is acyclic.
   - Two runs never share occurrences.
   - A retry or rework is a new attempt and never overwrites an earlier one.
   - These run nodes and edges live in the same namespace as the definition. If you find a sound reason to separate them, report it.
3. **States and activation (Momotron `classify`/`settle`, contracts.md C12 and §M).**
   - **States:** pending, running, succeeded, failed, skipped, blocked.
   - **Classify:**
     - no predecessors → ready;
     - any broken predecessor flow → blocked;
     - any pending predecessor → wait;
     - all predecessor flows inactive → skipped;
     - otherwise → ready.
   - **Flow activity:** a flow is active when its source succeeded and, for a gateway source, its outcome equals the gateway's selection.
   - **Start/end events** auto-succeed when ready.
   - **Gateway routing:** take the predecessor's `outputs.route`; otherwise the gateway's `:default`; otherwise the route fails.
   - **Rework:** a failed attempt may be retried, up to `rework.max_cycles`. After that the occurrence is blocked.
   - **Run completion:** a run completes when every occurrence has succeeded or been skipped.
4. **Where activation lives.** Put activation in a `pim-app` application-layer module plus a `process` builtin, reached through the existing app dispatch.
   - Advancement is **journaled**: every transition is an ordinary mutation through app dispatch. Freeze, restore and resume therefore work unchanged in document mode and in the frozen SQLite mode.
   - **Do not change `pim-core`, and do not add a rule evaluator.**
   - Readiness, meaning dependency readiness, is a separate operation from process activation. Never present one as the other.
5. **Definition validation (C12 rules, at compile time, app layer).** These rules apply when a definition is loaded:
   - exactly one start event and one end event per process;
   - no flow into a start event, and no flow out of an end event;
   - every element is reachable from the start and can reach the end;
   - gateway outflows carry an `:outcome` drawn from the gateway's `:outcomes`, and other flows carry no outcome;
   - `:default` is one of the gateway's `:outcomes`;
   - the flow graph is acyclic; a cycle is `process_cycle_unsupported`;
   - a join that mixes branches is `ambiguous_join`;
   - every task has an `:executor`.

   Violations are reported as `invalid_process` with a `rule`. Everything in the C12 unsupported register is `unsupported_bpmn_construct`, which is never `unknown_form` and never silently dropped.
6. **Momotron stays the external executor.** PIM decides which work is actionable and records the results that are reported to it. Nothing in PIM runs agents, commands or checks. C3.8 and O-09 still apply.
7. **Not in scope:**
   - parallel or inclusive gateways, loops, timers, messages, subprocesses or call activities, human approval gates;
   - any claim of BPMN conformance;
   - closing #25, #37, #38 or #40.

## Deliverable

- **The process app, plus a runtime module in `pim-app`.** Suggested operations (record the final spelling):
  - `run start <process-alias>` returns a run id and the initial actionable set;
  - `run ready <run>` returns the actionable occurrences;
  - `run claim`, `run complete <occurrence> {outputs, result}` and `run fail <occurrence> {reason}`, each acting on an attempt;
  - `run show <run>` returns the occurrence states, attempts and selections.
- **Surfaces.** Expose these through `pim doc` (document mode and `--frozen`) and through the P7a `doc()` binding entry point, so CLI, Node and Python agree. Extend `scripts/doc-parity.sh` with a process sequence.
- **F-04 now resolves under the shipped catalog.** It must lower to the matrix's 38 iotas, and its validation must pass. Update the P1/P2 tests that previously expected `app_unresolved` for F-04 and N-36..N-38. They now expect the C12 outcomes in `fixture-matrix.md`. Update the tests deliberately and explain each change.

## Tests (deterministic; assert exact states, codes and ids)

- **T1–T6 from `fixture-matrix.md`** (the F-04 "Proposed run traces", now `ready-P6`):
  - **T1 accept:** refine is skipped.
  - **T2 refine.**
  - **T3 default route.**
  - **T4 two runs:** run, occurrence and attempt ids are disjoint, and starting R2 leaves R1 unaffected.
  - **T5 retry:** two attempts, attempt 1 kept with its failure; a third failure blocks the occurrence.
  - **T6 resume:** close and reopen mid-run, in document mode **and** through an SQLite freeze, restore and `--frozen` continue. Ids and history must be the same, and so must the next actionable set.
- **N-36, N-37 and N-38** with the shipped catalog, each with its exact code and position.
- **Full validation-rule coverage:** one negative test per C12 rule, plus an unsupported-register sample.
- **Activation vs readiness:** activation never appears in the dependency `ready` output, and issue-app readiness is unchanged.
- **Concurrency:** two concurrent completions of the same occurrence attempt. Exactly one succeeds, and the other gets `conflict` or `revision_conflict`.
- **Parity:** CLI, Node and Python parity for one full trace.

## Validation (report exit statuses and counts)

- `cargo fmt --check` on the changed crates
- `cargo clippy --workspace --all-targets -- -D warnings`
- `cargo test -p pim-document -p pim-app -p pim-cli -p pim-node -p pim-py -p pim-sqlite -p pim-core`
- the Python tests (`uv run --with maturin --with pydantic --with pytest pytest crates/pim-py/tests`)
- `npm --prefix crates/pim-node run build`
- `scripts/doc-parity.sh` and `scripts/binding-parity.sh`
- `cargo build --workspace`

Run everything in the **foreground**, and never end your turn while a command you started is still running. If you change `pim-sqlite`, also run `scripts/check-h0.sh all` in the foreground.

## Ownership and prohibitions

- **You may edit:**
  - `apps/process.toml` (new);
  - `crates/pim-document/**`, `crates/pim-app/**`, `crates/pim-cli/**`;
  - `crates/pim-node/**`, `crates/pim-py/**` (surfaces only);
  - `scripts/doc-parity.sh`;
  - tests.
- **Do not edit:**
  - `pim-core`, `config_spec`, persistence formats, or the other `apps/*.toml`.
- **Do not:**
  - run `git add` or commit;
  - touch bookkeeping files;
  - launch agents;
  - touch Momotron (that is P7).

## Return format

1. Files changed.
2. Profile implementation summary: identity, states, routing, where the code lives.
3. API, CLI and binding spelling for P7.
4. Commands, with exit statuses and counts.
5. A coverage table for T1–T6, N-36..N-38, the C12 rules, concurrency and parity.
6. Interpretations, residual gaps and notes for P7. In particular, how Momotron should drive runs through the Python binding.
