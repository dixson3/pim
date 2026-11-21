# semantic-parity: native materializer and real application query parity

Repo: `/Users/james/workspace/dixson3/pim-ladybugdb-option-b` (HEAD 1dcdd08 + captured baseline + baseline-native + core-boundary + ladybug-store; nothing committed).
Isolated diff for this task: `semantic-parity.patch` (12 files, +2539/−60; reverse-applies cleanly to the working tree; sha256 in `semantic-parity.patch.sha256`). Pre-task pim-app files were rebuilt from source + `core-boundary.patch`, and the rebuild was checked byte-for-byte against a pre-edit copy of `process.rs`.
Toolchain: rustc/cargo 1.100.0, aarch64-apple-darwin. Native engine: LadybugDB `release:LadybugDB/ladybug/v0.22.3`, storage 49, `lbug =0.22.3` (pinned by baseline-native; verified by every store constructor).

## What was added

**`crates/pim-regression/src/ladybug.rs`** (Ladybug loaders):
- `Driver` runs the fixture through the unchanged reference write path (pim-app `Context` on scratch SQLite). After **every command** (and after app binding), it imports that command's new original events into a real native `LadybugStore` as one import, i.e. one native transaction. It then compares:
  1. the complete reducer records (visible `Node` + hidden `NodeMergeState`) against the live reference projection, with visible and hidden differences reported separately;
  2. `observe_read` over the native `Session` (`GraphRead` only) against the historical `adapter::observe` of the reference;
  3. `observe_read` over the reference against `adapter::observe`, which proves the generic observer is a faithful twin and not a new oracle.
- `observe_read`: the historical observation over any `GraphRead`.
- `app_queries`: the real application reads over any `GraphRead`:
  - the folded `_config` view (specs, open/closed/ambiguous bindings, settings);
  - the effective binding per namespace;
  - the `readiness` builtin report (`--explain`);
  - every list-template app command (e.g. guidance `recall`, provenance `pending`), plus argument variants;
  - `node show` for every visible node;
  - process `run ready` / `run show` for every run.

  An application refusal is recorded as `{error: code}`. A storage failure (`internal_error`) is propagated as an error, never recorded as an answer.
- `fixture_query` / `fixture_queries` / `native_subset`: the fixture's declared queries, in the runner's result shape, answered from the native graph. The X1 subset copy is answered by a fresh native store holding the selected original events.
- `load_fixture`: builds the runner-shaped `live` observation on both sides (final state, checkpoint scopes, queries, `steps_unmet`, label map).
- Small additive harness changes: `adapter::verb` gains `label_rm` / `ref_rm`; `runner::unmet_steps` is now public.

**pim-app read paths, generic over `GraphRead`.** No semantic change: the same code now runs on the reference and the native session, and existing call sites compile unchanged.
- `process::{ready, show, load_run, load_run_read, find_run, find_occurrence, find_process, definition, read_definition, check_running_runs, …}`: the type parameter changed from `Store<J>` to `R: GraphRead`.
- `builtins::readiness::report` is now public and generic.
- `node::show_read` and `node::select_read` added. `select` and `select_read` share one filter predicate and one ordering function.
- `appcmd::run_list_read` added. `run` and `run_list_read` share `list_filter`.

**pim-ladybug (test-only, `fault-injection` feature):** `Fault::ReadFailureAfter(n)`. The first `n` native graph reads succeed and every later read fails with a genuine native error (`NoSuchPimTable` binder error). This lets a test sweep every read position of a multi-read query.

## Test target `crates/pim-regression/tests/ladybug_parity.rs` (5 tests, all hermetic re-exec)

| test | covers |
|---|---|
| `every_regression_fixture_has_native_parity_and_unchanged_verdicts` | **All 12 historical fixture families**: A8, A9, F1, I1, I2 (issue); G1, G2 (guidance); P1 (provenance); N1, P2 (unbound); X1 (issue×2, cross-namespace + subset copy); X2 (provenance+issue).<br>83 per-command comparisons: records, observation, twin.<br>The native-derived `live` observation (checkpoints and queries included) equals the reference's.<br>**88 oracle and derived assertions** are judged on the live and rebuild sqlite library cells. Verdicts on native match reference, and every reference verdict still matches its historical expectation.<br>The rebuild stage's reference journal fold equals a cold native import.<br>Then the shared checks: verify, verified rebuild (`previous_matched`), 3 cold shuffled/chunked/duplicated imports (records compared to the reference fold of the imported subset after every chunk), persistent create → close → reopen, native vs reference observation and app reads, and original events by stamp with exact payloads (no re-stamping). |
| `multi_replica_merged_history_matches_reference` | Two replicas (A: alice, B: bob, B preloaded with A's prefix) write concurrently through real pim-app commands and verbs across issue, guidance, provenance, generic and pin namespaces:<br>• issue: claim on one replica vs comment on the other; concurrent `blocks` and `parent-child` edges that form a **merged blocking cycle**;<br>• guidance: supersede vs retire;<br>• provenance: support vs refute;<br>• lifecycle: label rm vs re-add, edge rm + re-add, parallel identical edges, ref rm vs add, close vs tombstone, comments;<br>• typed values: 0.1, 5e-324, 0.30000000000000004, −0.0, f64::MAX, u64::MAX, i64::MIN, nested JSON with unicode/NUL;<br>• **concurrent app pins with lineage props** (issue vs guidance bound to `pinned`, resulting in an ambiguous binding).<br>Per-command parity holds on both replicas (40 comparisons). The 62-event union is checked for stamp uniqueness and order independence of the reference. Native chunked/duplicated import is compared after every chunk. Readiness cycles, ready and blocked sets are equal natively; app reads (incl. recall variants) are equal. A **new** cycle-closing `blocks` write is refused by native write admission with the same code as the reference, and native state is unchanged. Cold, persistent and rebuild checks as above. |
| `process_runs_match_reference_over_the_native_graph` | Process app plus an issue namespace in one store. A process definition with a gateway and a rework task is written via generic verbs. Run 1: claim → fail → rework claim → complete (outputs incl. 0.1 and route) → gateway → end, reaching `completed`. A refused extra claim leaves the journal unchanged. Run 2: running and claimed. Per-command parity (32 comparisons, 86 events). Native `run show` / `run ready` equal the reference projection **and** the real `pim run show/ready` via `Context`. Cold, persistent and rebuild checks. |
| `storage_read_failures_propagate_through_application_reads` | I1 and G1 loaded natively. A full read failure surfaces as `internal_error` from: config fold, readiness, the readiness builtin, node show, find_node, select, NodeIds, recall list, find_process, observe, app_queries and every fixture query. Then a **read-position sweep** (`ReadFailureAfter(n)` for every n) requires each path to return either the fault-free answer or the native failure, never a different answer. Read counts swept: app queries 10, observe 7, readiness builtin 4, readiness 3, node show 3, recall 2, others 1. A positive control runs after the fault is cleared. |
| `process_reads_propagate_storage_failures` | The same sweep over process reads: run show 22, run ready 22, load_run_read 20, definition 8, find_process 1, process app reads 72. |

**Mutation checks** (run during development, then reverted; byte equality with pre-mutation copies verified):
- Native `Session::incoming` drops `blocks` edges: the fixture test fails and the multi-replica test fails. The multi-replica test initially *missed* this, because its cold/persistent checks compared native to native; a native-vs-reference observation comparison was added.
- `Session::incoming` swallows read errors (`unwrap_or_default`): the process sweep fails (a different answer at read 5).
- The stored per-field winning stamp is not updated on SET: per-command hidden-merge-state mismatches are reported.
- The sweep also found a fail-open defect in this task's own harness: `app_queries` recorded `internal_error` as an application answer. It was fixed before acceptance; storage errors now propagate.

## Checks (receipts/)

| check | command | result |
|---|---|---|
| full-native-semantic-parity | `cargo test --locked -p pim-regression --test ladybug_parity` | **pass 5/5** `check-full-native-semantic-parity.log` |
| complete-core-oracle | `cargo test --locked -p pim-core` | **pass** (all targets) `check-complete-core-oracle.log` |
| parity summaries | direct hermetic children with `--nocapture` | `parity-summaries.log` (per-family events, records, comparisons and assertions; sweep counts) |
| workspace | `cargo test --locked --workspace --no-fail-fast` | 740 passed; 4 failures, all the `surface_smoke` `PIM_REGRESSION_PIM_BIN`/`_FACADE_RECEIPT` precondition (same triage as baseline, core-boundary and ladybug-store) `workspace-tests.log` |
| check-h0 all (supplies surface_smoke env) | `scripts/check-h0.sh all` | **PASS** `check-h0-all.log` |
| lint | `cargo clippy --locked --workspace --all-targets -- -D warnings`; `cargo fmt --all --check` | clean |

Historical corpus: `tests/regression/` and `docs/regression/` are byte-identical to the captured source (`diff -rq`). No fixture, oracle or expected outcome was edited. The new scenarios live only in the new test target.

## Overview disposition
No change to `docs/overview/`. This step adds parity tests and makes read-only pim-app paths generic. CLI, app and bindings are still not routed to Ladybug, and SQLite remains the shipped default, so the existing overview statements remain true.

## Residual risks / limits
- Writes in these scenarios come from the reference path (pim-app on SQLite); native receives their original events by import. App command **writes** through Ladybug sessions are app-documents' scope. Native session write admission is covered here only for cycle refusal, and in ladybug-store's `atomic_store`.
- The process scenario and the merged pins read through generic functions; `guard_generic` / `guarded_apply` (write guards) still take `Store<J>`.
- Readiness `cycles` reports parent-child cycles only (existing semantics); a merged `blocks` cycle appears as mutual blocking. Both are asserted.
- The read-failure sweep uses the test-only `ReadFailureAfter` fault (genuine native error, synthetic trigger position).
- Linux x86_64 not built or run; no 10k-node Ladybug performance measurement yet (scheduled for defaults-retirement).
- `app_queries` includes wall-clock fields unnormalized. That is valid only because both sides fold the same original events.
