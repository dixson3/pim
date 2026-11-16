# P6 reviewer re-check (read-only)

The worker reports that it addressed findings 1–8. The controller then added one requirement: completed runs must stay readable after an update. The claimed fixes are:

1. A gateway attempt now stores `outputs = {route, candidates}`, so a gateway can feed another gateway.
2. Each run records `definition_sha256` when it starts.
   - A write, or a read of a *running* run, whose live definition no longer matches that digest is refused with `conflict` / `process_definition_changed`.
   - `update` is refused while a run of the process is running.
   - A *completed* run can still be read after an update, and the read reports `definition_current: false`.
3. Generic SQLite `pim run` writes go through P4's `write_transaction`. Git refuses run writes.
4. `run_state_protected` stops generic writes to run nodes and edges. `--raw` remains the documented bypass. Malformed run shapes give `invalid_args` with a `malformed_run:` prefix.
5. A new `invalid_rework` rule.
6. A duplicate element key gives `ambiguous_alias`.
7. The `implicit_parallel_split` diagnostic is anchored on the later declaration, with `related` set.
8. `doc-parity.sh` respects `CARGO_TARGET_DIR`.

The controller verified 566 tests passing and clean clippy. The worker reports `check-h0.sh all` PASS and both parity scripts PASS.

Known residual: when the loser of a concurrent generic-store open hits the existing "store changed during admission" refusal, the error can surface as `unsupported` or as `invalid_args: unknown command "run"`.

**Rules (unchanged):** read-only, with scratch files only under `/tmp/pim-edn-controller-3137c65e/P6/review/`.

Re-run your probes 1–4 against the current tree, and try to break the new pinning and guard design. Questions to answer:

- Can a definition change slip past both the digest and the update guard? Consider, for example, generic verbs that edit element props mid-run, or a digest that omits a routing-relevant prop.
- Can the guard be bypassed other than through `--raw`?
- Is the generic SQLite write transaction sound?
- Does reading a completed run reconstruct its history faithfully?

Report only findings that remain or are new, each with severity, file:line and a reproduction. Then give a one-line verdict.
