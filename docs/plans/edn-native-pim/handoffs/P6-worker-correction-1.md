# P6 correction 1 (controller, after independent review)

The independent reviewer did **not** accept P6 as-is. There are four major findings. The reviewer's reproductions are in `/tmp/pim-edn-controller-3137c65e/P6/review/probe{1..4}`; you may read and run them, but do not edit them.

The controller has chosen the fix designs below. All of them stay within the accepted bounded profile. Ownership rules are unchanged: work in the foreground only, make no commits and leave the bookkeeping alone.

## 1. Major: gateway feeding a gateway (`process.rs:970-987, 1043-1044`)

- **Problem:** a gateway's route never reaches the next gateway.
- **Fix:** on a gateway complete, store `outputs = {"route": r, "candidates": [...]}` on the attempt, as Momotron's `gateway_route` does, so `proposed_route` finds it.
- **Tests:**
  - gateway→gateway routing (the reviewer's `gg.edn`);
  - gateway→gateway where the second gateway uses its own default.

## 2. Major: runs must pin their definition (`process.rs:430, 480-491`)

Use both of the following:

- **(a) Snapshot.** At `run start`, record on the `process-run` node a definition snapshot digest: sha256 of the canonical C12 graph for that process (elements, flows, outcomes, default, rework, executor/checks). Every later run operation recomputes the digest and compares it with the live graph. On mismatch, refuse with a **classified** error: envelope `conflict`, document code `process_definition_changed`, naming the run. It must never be `internal_error`. This matches Momotron's `workflow-changed`: an in-flight run never adopts a new workflow.
- **(b) Update guard.** `doc update` (and `update` in the API) refuses any change to a process's elements, flows or routing/rework/executor props while any run of that process is `running`. Use `conflict` with document code `process_definition_changed`. Updates are still allowed when no run is in progress.
- **Contract record:** add `process_definition_changed` to the §D code set. The controller will record the contract amendment.
- **Tests:** both reviewer cases (default change mid-run, additive element mid-run). Each must give a classified refusal and leave the instance state unchanged. Also test that an update after the run completes is allowed.

## 3. Major: generic-store `pim run` writes (`process.rs:897-950` via `builtins/process.rs`)

- **SQLite:** generic `pim run start|claim|complete|fail` must use the P4 `SqliteJournal::write_transaction` (`BEGIN IMMEDIATE`; catch-up replay, then validate, then append). Concurrent claimers must then get exactly one winner, and the loser gets `conflict`.
- **Git:** refuse `pim run` writes with `unsupported`, naming `pim doc --frozen` and SQLite as the supported paths. Read ops (`ready`/`show`) stay allowed.
- **Tests:** a real two-process concurrent `pim run claim` on a generic SQLite store, plus a concurrent-claim test in document mode and in `--frozen` mode.

## 4. Major: protect run nodes and edges

Add a `pim-app` guard that refuses generic `node create/update/rm`, `label` and `edge add/rm` writes that target `RUN_KINDS` nodes or create or remove `RUN_EDGES`, unless the write comes from the `process` builtin. Refuse with `appspec_violation` or `invalid_args` and a clear rule. Keep the existing `--raw` escape, and document it as the explicit bypass.

In addition, malformed run shapes found at load (two occurrences of one element, a missing occurrence, and similar) must give a **classified** error, not `internal_error`.

Tests: the reviewer's `probe1` cases.

## Minor findings

5. **Rework budget validation.** Add an `invalid_rework` rule to `pim-document` `process::check()`: `max_cycles` must be a non-negative integer. The check runs at compile time and again at run start. Test it.
6. **Duplicate element keys.** `definition()` must refuse two elements that share a key, with `ambiguous_alias`. `RUN:ELEMENT` must never pick arbitrarily. Test it.
7. **`implicit_parallel_split` anchor.** Anchor the diagnostic on the flow declared later in the source, and give the other flow as `related`.
8. **`scripts/doc-parity.sh`.** Use `${CARGO_TARGET_DIR:-$root/target}` for the `pim` binary path.

## Validation

Re-run all of the following and report exit statuses and counts:

- `cargo fmt --check` on the changed crates
- `cargo clippy --workspace --all-targets -- -D warnings`
- `cargo test -p pim-document -p pim-app -p pim-cli -p pim-node -p pim-py -p pim-sqlite -p pim-core`
- the Python tests
- `npm --prefix crates/pim-node run build`
- `scripts/doc-parity.sh` and `scripts/binding-parity.sh`
- `cargo build --workspace`
- `scripts/check-h0.sh all`, in the foreground, if you touch `pim-sqlite` or the generic write path in a way that affects stores

Be concise. List each fix with its tests, and any new error codes or rules.
