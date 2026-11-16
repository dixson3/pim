# P6 independent review: bounded process execution (pim-pan.7)

You are an **independent, read-only reviewer**, launched through acpx by the plan controller. The implementation worker is idle.

## What to review

The P6 changes in `/Users/james/workspace/dixson3/pim`:

- `apps/process.toml` and `crates/pim-cli/apps/process.toml`
- `crates/pim-document/src/process.rs`, plus the `vocab.rs` and `resolve.rs` changes
- `crates/pim-app/src/process.rs`, `builtins/process.rs`, `document/process.rs`, and the `doccmd.rs`, `init.rs` and `builtins/mod.rs` changes
- the `pim-node` and `pim-py` surfaces
- `scripts/doc-parity.sh`
- the tests in `pim-document/tests/process.rs`, `pim-app/tests/document_p6.rs`, `pim-cli/tests/process_cli.rs` and `pim-py/tests/test_process.py`

P1–P5 and P7a are already accepted; their evidence is in `evidence/`.

## Rules

- Read-only.
- Put scratch work only under `/tmp/pim-edn-controller-3137c65e/P6/review/`, with `CARGO_TARGET_DIR` set there.
- Running the tests, the built `pim` binary and the parity scripts is allowed.
- Do not launch agents.

## Authority

`docs/plans/edn-native-pim/decisions-P6.md` holds the operator's acceptance: Decision 1 = yes, Decision 2 = A, for the bounded slice only. That slice is:

- **Identity:** `process-run`, `occurrence` and `attempt` nodes, with `instance-of`, `occurrence-of`, `in-run` and `attempt-of` edges.
- **Activation:** follows Momotron's `classify`/`settle`.
- **Routing:** by `outputs.route`, then the gateway's `default`, otherwise fail.
- **Rework:** creates a new attempt, bounded by `max_cycles`.
- **Graph shape:** acyclic, with exclusive gateways only. Everything else is refused as `unsupported_bpmn_construct`.
- **Placement:** activation lives in `pim-app` and advancement is journaled. There is no `pim-core` change and no rule evaluator.
- **Execution:** Momotron remains the executor.

Further references: contracts.md C12 and §M; `fixture-matrix.md` (T1–T6, F-04, N-36..N-38); `handoffs/P6-worker.md`.

**Momotron reference behaviour** (read-only): `~/workspace/dixson3/momotron/skills/momotron/scripts/momotron_lib/graph.py` (`classify`, `edge_status`, `validate_graph`, `ambiguous-join`) and `runner.py` (`settle`, `ready_nodes`, controller rules around lines 1196–1240).

## Challenge

1. **Fidelity to Momotron and the accepted profile.**
   - Do `classify`, `skip` and `settle` match Momotron on adversarial graphs?
   - Cases to try: diamond joins after a gateway, nested gateways, a gateway feeding a gateway, a skipped branch rejoining, a route to an undeclared outcome, a missing route with and without a default.
   - Is the default rework budget (1) right?
   - Are gateway occurrences in the actionable set correct?
   - Are the extra refusal rules sound? In particular, `implicit_parallel_split`: does it refuse anything the accepted profile admits?
2. **Identity and history.**
   - Can two runs or two attempts collide or overwrite?
   - Is an attempt's failure preserved?
   - Is `RUN:ELEMENT` target resolution unambiguous?
   - Are run nodes protected from interference, both through generic verbs and through `doc update`?
3. **Atomicity, concurrency and resume.**
   - Is each operation one journaled apply?
   - Can concurrent completes, claims or fails double-advance?
   - Is resume through document mode and SQLite `--frozen` exact?
   - Does `doc update` mid-run fail safely?
4. **Separation.**
   - Activation never leaks into dependency readiness, and issue-app behaviour is unchanged.
   - Nothing executes: no subprocess, check or agent (C3.8).
   - No `pim-core` change.
5. **Acceptance.** Is any of the following missing or weakly asserted: T1–T6, N-36..N-38, the C12 rules, parity?
6. **Shipped app.** Is `apps/process.toml` sound as a fourth shipped app (`init --app process`, `SHIPPED`, the embedded catalog, byte equality)? Does any existing behaviour regress?

## Output

List findings, most severe first. For each finding give:

- severity: blocker, major, minor or nit;
- file:line;
- a reproduction;
- the clause it violates;
- a suggested fix.

Then list what you confirmed, and finish with a one-line verdict. Do not pad.
