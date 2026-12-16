# 0020 — Versioned consumer contract

Momotron and other consumers drive PIM through the CLI or the Python binding. They need to verify, before instantiating anything, that the installed build offers the contract they were written against. Every submission must also be safe to retry after a lost acknowledgement or a crash. [Capabilities](../../crates/pim-app/src/capabilities.rs) · [Parity scenario](../contract/parity.scenario.json)

**Manifest.** `pim --json capabilities`, Python `pim.capabilities()` and Node `capabilities()` return the same document for one build. The Python test compares its result with the CLI output. The Node test compares the addon's manifest with the runtime's in-process and runs no JavaScript. The document contains:

- `format` (`pim-capabilities`).
- `contract`: `name` (`pim-plan-contract`), `version` and `compatible`.
- `build`: `pim_version`, `schema_version`, `source_revision` (the Git commit the build came from), `source_dirty` (the working tree differed from that commit; false when packaging sets `PIM_SOURCE_REVISION`) and `native` (the owner and engine identity).
- `backends`: `edn`, `ladybug`, `ladybug-memory` and `offline`. Each entry has `uri`, `writable`, `owner` and `runs`. The backend list is part of the contract, so removing a backend needs a new contract version. The list is what a full build serves; a build without the LadybugDB engine omits the Ladybug backends under the same version ([amendment](#amendment-2026-12-13-builds-without-the-ladybugdb-engine-issue-91)).
- `apps`: the current hash of each shipped app and its historical hashes.
- `capabilities`: entries for `graph_mount`, `invoke`, `run_outcomes`, `run_cancel`, `repeat_rounds`, `guarded_close`, `attempt_identity`, `export_restore` and `offline_inspection`. Each entry has a `version` and its ADR, and may carry descriptive fields such as `operations`, `errors` and `outcomes`.
- `sha256` over the canonical JSON of the rest.

`--require-contract N` and `--require NAME[@VERSION]` (Python `pim.require_contract(N, [...])`) fail with `contract_unsupported` (envelope `unsupported`) when the build does not offer them. `--require NAME` without a version means version 1 or later.

**Version policy.** The contract version is an integer. Adding a capability, an operation, a response field or an error code keeps the version and may raise that capability's own version. Removing or changing the meaning of anything in a published version requires a new contract version. A build lists every version it still serves in `compatible`. Consumers pin a contract version and the capabilities they use, never the pim version. This build implements version 3 with `compatible: [3]`. Version 3 changes implicit selection for new stores from Ladybug to EDN. Consumers pinned to 1 or 2 receive `contract_unsupported`. Before pinning 3, consumers that rely on Ladybug command receipts or owner operations should select `ladybug:DIR` explicitly. Contract 2 retired the `git` backend, `pim formula pour`, the Python method `Pim.satisfies_success`, and support for native-authoritative stores. Before contract 1 was first published, the plan pin and invocation attempts tightened two capabilities: `invoke` is version 2 (`--retry`, `--expect-attempt`, `attempt` in the key, `plan_mismatch`, `retry_not_allowed`) and `guarded_close` is version 2 (sealed plan, latest attempt decides). A consumer relying on them requires `invoke@2` and `guarded_close@2`.

**Attempt identity.** `run complete` and `run fail`, and `doc run-complete` and `doc run-fail`, take `--attempt ID`, which may be a unique prefix of the attempt id. The contract obliges a consumer to send it. The build does not enforce this, as the legacy path below shows. They may also take `--result-sha256 H`, the sha256 of the canonical JSON of `{kind, outputs, result}` for complete or `{kind, reason}` for fail. Python provides `pim.result_digest`, and the value must match the submitted result or the call returns `result_digest_mismatch`. Each submission records the digest on its attempt and returns an `ack` containing `run`, `occurrence`, `element`, `attempt`, `n`, `kind` and `result_sha256`, plus `replayed`.

After a lost acknowledgement, resubmit the same kind and payload against the original occurrence and attempt ID. If this is still the latest attempt and its recorded digest matches, PIM returns the original acknowledgement with `replayed: true` and writes nothing, even after the run ends. Submissions without an attempt ID use the legacy path. They can settle the running attempt but cannot replay its acknowledgement. Python `Pim.run_complete` and `Pim.run_fail` require an attempt ID.

**Amendment for issue #75 — structured settlement refusals.** A controller that branches on the reason requires `attempt_identity@2` under contract 3. The manifest lists the reasons in `capabilities.attempt_identity.contract_codes`. Read `error.details.contract_code` in CLI JSON or `PimError.details` in Python. Each refusal below leaves the run and attempt unchanged. The generic error code, exit status, message and any document diagnostics retain their existing meanings.

| `details.contract_code` | Generic code | What the controller can do |
| --- | --- | --- |
| `stale_attempt` | `conflict` | A newer attempt superseded this one, or it settled without a submitted result. This attempt is permanently closed. Inspect the run and use the current assignment for any further work. |
| `unknown_attempt` | `conflict` | The supplied ID or prefix does not uniquely identify an attempt on this occurrence. Stop this submission and verify the occurrence and full ID against the original claim before resubmitting. |
| `result_conflict` | `conflict` | The attempt already recorded a different result. Its recorded result is final. Inspect the attempt and reconcile the discrepancy. Only the original kind and payload can replay its acknowledgement while it remains the latest attempt. |
| `result_digest_mismatch` | `invalid_args` | The claimed digest differs from the submitted payload. Verify the intended payload and recompute its digest. A corrected submission can settle the same attempt if it is still running. |
| `output_contract_violation` | `invalid_args` | A completion supplied an output with the wrong declared type. Correct the output and recompute any supplied digest, then resubmit against the same active attempt. |
| `not_running` | `conflict` | The run has ended or the occurrence has no running attempt to settle. Inspect the run. An ended run is final. If the occurrence becomes ready, claim it before dispatching work and use that claim’s attempt ID. |

When the field is absent, handle the error through its ordinary code and details. An unrelated conflict, such as a duplicate claim, can have empty details.

**App revisions.** The process app is at revision 2. Its `run` help lists every operation. Revision 1 is kept in `apps/compat/process.v1.app.edn`, hash `c306a45c…`, as a **pin-only** entry of the embedded catalog: a document that pins its hash still resolves, while resolution by name alone selects revision 2. Stores already bound to revision 1 keep their stored spec, and mounting into them resolves to the bound revision. `apps/compat/*.toml` keep their historical hashes. `apps/compat/process.toml` is revision 1, and revision 2 has no TOML form.

**Offline inspection.** `--store offline:PATH` opens a graph export, an EDN store file or a Ladybug store directory as a private, replayed, read-only store. It never starts or registers an owner, so it works while the original identity is registered elsewhere. It does not check that the store is stopped. Read against a store whose owner is running, it shows whatever the journal held when it was read. Query verbs answer as the live store would, including run show, invocations, rounds and guard show. `graph export` is refused, because interchange needs a persistent store. A command that would write returns `read_only` (envelope `unsupported`), unless an earlier check on its arguments or on the run's state refuses it first.

**Same-host recovery.** A Ladybug store's physical identity (`store_uuid`) is registered with its location. A verbatim `graph import` copy keeps that identity, so the import succeeds and the copy is refused with `duplicate_identity` when it is first opened, while the original still holds the identity. This refusal prevents two writable copies from sharing an identity. A restore has three supported paths:

1. **Restore elsewhere.** Run the copy under owner state and runtime directories where the original is not registered, such as another host or a fresh registry. The copy answers the same queries.
2. **Fork.** `graph import FILE --fork` creates a new store from the original events with a fresh store and journal identity. Node and edge ids, actors, replicas and timestamps are preserved; command boundaries and receipts are not. It can serve next to the original. An existing destination is refused.
3. **Takeover.** Stop and retire the original by removing or moving it away, then run `pim owner reconcile --store-dir COPY`, which binds the original identity to the copy. Reconcile refuses while the original location still holds the identity.

**Parity.** `docs/contract/parity.scenario.json` drives one store through the contract's flows:

- a capability check and a mount;
- two guarded owners with sealed hooks;
- a hook that ends in `exception` with its close refused;
- an attempt to bypass the failed hook with another plan, refused with `plan_mismatch`;
- an explicit `--retry --expect-attempt 2` of the hook in its sealed plan, replayed once to show that it returns the same run;
- all six structured settlement refusals, unchanged run state, and corrected submissions on an active attempt;
- review rounds;
- two owner SIGKILLs, with the invocation key resumed and a lost acknowledgement replayed;
- a conflicting reply;
- a reopen and a new generation;
- guarded closes;
- provenance queries.

The CLI driver uses separate processes, and the Python and Node drivers use each binding's `Pim` API. All three exercise EDN and Ladybug. At each disconnect, EDN reopens the store file and Ladybug restarts the killed owner. Registry takeover applies to Ladybug. Each must reproduce `parity.expected.json`. Run the CLI driver with `cargo test -p pim-cli --test parity_cli`. The [Python test instructions](../../crates/pim-py/README.md#running-the-tests) cover `tests/test_parity.py`. Run the Node driver, `crates/pim-node/tests/parity.test.cjs`, with `npm --prefix crates/pim-node test` after `npm --prefix crates/pim-node run build:debug`; its setup builds `pim-owner` and stages it beside a copy of the addon for the Ladybug leg. The Python and Node tests also compare each binding's capability manifest with `pim --json capabilities` from a debug `pim` binary ([issue #55](https://github.com/dixson3/pim/issues/55)). The CLI test also checks that offline inspection of the export and of the stopped store, a restore under fresh owner directories, a fork and a takeover all answer the provenance queries identically to the live store.

## Amendment (2026-12-10): the `edn` backend and two backend fields

ADR 0021 adds a backend and two fields to the manifest. These additions shipped under contract 2. The later change to implicit store selection requires contract 3.

- `backends` gains `edn` (`uri: edn:PATH`, `writable: true`, `owner: false`, `runs: true`).
- Every backend entry gains two booleans. `receipts` says whether a committed write returns a command receipt. `graph_export` says whether `graph export` is served. A CLI test observes each value on the backend itself. The table includes the EDN export support added in issue #71.

| Backend | `receipts` | `graph_export` |
| --- | --- | --- |
| `ladybug` | true | true |
| `ladybug-memory` | true | false |
| `offline` | false | false |
| `edn` | false | true |

An `edn:` store has no command receipt and no request-identity replay. Idempotency recorded in graph state is unaffected: attempt identity and invocation keys work as on other backends. Importing a Ladybug export into a fresh `edn:` destination assigns a new store identity. Importing an EDN archive preserves its identity by default and accepts `--fork` for a new identity.

`compress` joins `batch` as a reserved generic verb name: an app that defines a command with either name is refused when it is imported or bound. No shipped or historical app defines one. Python and Node also expose batch, compression and the EDN options. `compress` accepts literals to replace with a marker in an `edn:` store. The contract version and the capability manifest do not change for it, and [ADR 0022](0022-removing-journal-values.md#what-a-recipient-can-verify) states what a consumer can verify from an archive before and after a compression or a redaction. `capabilities.export_restore.backends` and `capabilities.offline_inspection.backends` list the persistent source backends. `owner_reconcile_backends` in the export/restore entry identifies Ladybug as the backend with owner takeover. [Capabilities](../../crates/pim-app/src/capabilities.rs) · [Backend test](../../crates/pim-cli/tests/capabilities_cli.rs)

## Amendment (2026-12-13): builds without the LadybugDB engine (issue #91)

The backend list in `backends` is what a full build serves. A build compiled without the engine (`pim-embed` with `default-features = false`, ADR 0010) serves contract version 3 with `compatible: [3]`, the same as a full build, and omits the Ladybug backends:

- `backends` has `edn` and `offline` only; `ladybug` and `ladybug-memory` are absent.
- `capabilities.export_restore.backends` and `capabilities.offline_inspection.backends` list only `edn`. `owner_reconcile_backends` is empty, `owner reconcile` is not among the operations, and `stopped store directory` is not among the offline sources.
- `build.native` is `null`.

Every manifest now carries `build.features`, with `ladybug` true in a full build and false in a build without the engine. A consumer checks `backends` for the backend it needs instead of assuming the full list, and reads `build.features.ladybug` to learn which build it has. The CLI and both bindings are full builds.

Adding `build.features` changed the manifest digest of a full build. Built at one fixed source revision, the full build's manifest differs from the one before this change only in `build.features` and `sha256`. [Capabilities](../../crates/pim-app/src/capabilities.rs) · [Manifest test without the engine](../../crates/pim-app/tests/no_engine.rs)
