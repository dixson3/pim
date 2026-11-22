# 0020 — Versioned consumer contract

Momotron and other consumers drive PIM through the CLI or the Python binding. They need to verify, before instantiating anything, that the installed build offers the contract they were written against. Every submission must also be safe to retry after a lost acknowledgement or a crash. [Capabilities](../../crates/pim-app/src/capabilities.rs) · [Parity scenario](../contract/parity.scenario.json)

**Manifest.** `pim --json capabilities`, Python `pim.capabilities()` and Node `capabilities()` return the same document for one build. Tests compare the CLI output with the Python and Node results. The document contains:

- `format` (`pim-capabilities`).
- `contract`: `name` (`pim-plan-contract`), `version` and `compatible`.
- `build`: `pim_version`, `schema_version`, `source_revision` (the Git commit the build came from), `source_dirty` (the working tree differed from that commit; false when packaging sets `PIM_SOURCE_REVISION`) and `native` (the owner and engine identity).
- `backends`: `ladybug`, `ladybug-memory` and `offline`, with what each supports. The retired `git` backend is no longer listed.
- `apps`: the current hash of each shipped app and its historical hashes.
- `capabilities`: entries for `graph_mount`, `invoke`, `run_outcomes`, `run_cancel`, `repeat_rounds`, `guarded_close`, `attempt_identity`, `export_restore` and `offline_inspection`. Each entry has a `version` and its ADR.
- `sha256` over the canonical JSON of the rest.

`--require-contract N` and `--require NAME[@VERSION]` (Python `pim.require_contract(N, [...])`) fail with `contract_unsupported` (envelope `unsupported`) when the build does not offer them.

**Version policy.** The contract version is an integer. Adding a capability, an operation, a response field or an error code keeps the version and may raise that capability's own version. Removing or changing the meaning of anything in a published version requires a new contract version. A build lists every version it still serves in `compatible`. Consumers pin a contract version and the capabilities they use, never the pim version. This build implements contract version 1. Before contract 1 was first published, the plan pin and invocation attempts tightened two capabilities: `invoke` is version 2 (`--retry`, `--expect-attempt`, `attempt` in the key, `plan_mismatch`, `retry_not_allowed`) and `guarded_close` is version 2 (sealed plan, latest attempt decides). A consumer relying on them requires `invoke@2` and `guarded_close@2`.

**Attempt identity.** `run complete` and `run fail`, and `doc run-complete` and `doc run-fail`, take `--attempt ID`. Contract 1 requires it. They may also take `--result-sha256 H`, the sha256 of the canonical JSON of `{kind, outputs, result}` for complete or `{kind, reason}` for fail. Python provides `pim.result_digest`, and the value must match the submitted result or the call returns `result_digest_mismatch`. Each submission records the digest on its attempt and returns an `ack` containing `run`, `occurrence`, `element`, `attempt`, `n`, `kind` and `result_sha256`, plus `replayed`.

- When the identified attempt has already recorded the same digest, the call returns the same `ack` with `replayed: true` and writes nothing, even after the run completed.
- A different result for that attempt returns `result_conflict`.
- An attempt that a newer one superseded, or one settled without a submitted result (for example by `run cancel`), returns `stale_attempt`.
- An attempt the occurrence does not have returns `unknown_attempt`.

These refusals are envelope `conflict`, except `result_digest_mismatch`, which is `invalid_args`, and none of them writes. Submissions without `--attempt` remain a legacy path for existing callers. They still check the running attempt and record the digest, but they cannot be replayed. Python `Pim.run_complete` and `Pim.run_fail` always send an attempt.

**App revisions.** The process app is at revision 2. Its `run` help lists every operation. Revision 1 is kept in `apps/compat/process.v1.app.edn`, hash `c306a45c…`, as a **pin-only** entry of the embedded catalog: a document that pins its hash still resolves, while resolution by name alone selects revision 2. Stores already bound to revision 1 keep their stored spec, and mounting into them resolves to the bound revision. `apps/compat/*.toml` keep their historical hashes.

**Offline inspection.** `--store offline:PATH` opens a graph export file or a stopped store directory as a private, replayed, read-only store. It never starts or registers an owner, so it works while the original identity is registered elsewhere. Every read verb answers as the live store would, including run show, invocations, rounds and guard show. A command that writes returns `read_only` (envelope `unsupported`).

**Same-host recovery.** A store's physical identity (`store_uuid`) is registered with its location. A verbatim `graph import` copy keeps that identity, so it is refused with `duplicate_identity` while the original still holds it. This refusal prevents two writable copies from sharing an identity. A restore has three supported paths:

1. **Restore elsewhere.** Run the copy under owner state and runtime directories where the original is not registered, such as another host or a fresh registry. The copy answers the same queries.
2. **Fork.** `graph import FILE --fork` creates a new store from the original events with a fresh store and journal identity. Node and edge ids, actors, replicas and timestamps are preserved; command boundaries and receipts are not. It can serve next to the original.
3. **Takeover.** Stop and retire the original by removing or moving it away, then run `pim owner reconcile --store-dir COPY`, which binds the original identity to the copy. Reconcile refuses while the original location still holds the identity.

**Parity.** `docs/contract/parity.scenario.json` drives one store through the contract's flows:

- a capability check and a mount;
- two guarded owners with sealed hooks;
- a hook that ends in `exception` with its close refused;
- an attempt to bypass the failed hook with another plan, refused with `plan_mismatch`;
- an explicit `--retry --expect-attempt 2` of the hook in its sealed plan, replayed once to show that it returns the same run;
- rework by retry and a stale attempt;
- review rounds;
- two owner SIGKILLs, with the invocation key resumed and a lost acknowledgement replayed;
- a conflicting reply;
- a reopen and a new generation;
- guarded closes;
- provenance queries.

The CLI driver uses separate processes and the Python driver uses the `Pim` API. Both must reproduce `parity.expected.json`. The CLI test also checks that offline inspection of the export and of the stopped store, a restore under fresh owner directories, a fork and a takeover all answer the provenance queries identically to the live store.
