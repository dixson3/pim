---
type: Finding
okf_spec: OKF-PLAN
description: Creation hashing, replay validation gaps and multiple wire surfaces require independent compatibility probes.
---
# EXP-002: Replay and identity compatibility

## Finding: What must the design-and-probes plan measure?

### Approach Tested

A read-only investigator inspected model/iota, merge, store, SQLite/git, CLI/shared app and native facade code, tests and relevant ADRs at `301d7b9` (production baseline `60e5caa`). It ran `cargo test --locked --offline -p pim-core --lib` with an isolated temporary CARGO_TARGET_DIR. No repository files were modified.

### Result

- **measured:** core-library test command exited 0: `54 passed; 0 failed; 0 ignored`. Other test targets below were identified, not executed.
- **measured (source inspection):** `crates/pim-core/src/model.rs:176–284` hashes canonical JSON, excludes `at`, zeroes the identity being derived, and includes namespace, clock, replica, actor and operation. Adding serialized creation defaults can change recomputed IDs; preserving stored IDs alone is insufficient.
- **measured (source inspection):** `store.rs:354–392` overwrites supplied EdgeAdd source/ID and derives a fresh identity. `merge.rs:195–220,333–352` instead accepts supplied IDs on replay, replaces the whole edge on newer add and removes current indexes on removal. `model.rs:102–166` offers no public edge-update/restore operation.
- **measured (source inspection):** node properties have independent stamps and LWW/Union/Max policies; edge payload/presence share a per-edge stamp (`merge.rs:65–79,278–352`). Whole-map replacement and per-property mutation need different conflict contracts.
- **measured (source inspection):** local apply validates a scratch projection before append; rebuild folds directly (`store.rs:252–329`). Tombstoned-node writes/additions are locally rejected (`442–468`) but fold does not repeat these checks. Tombstone is monotone; Close/Reopen is a separate LWW register (`merge.rs:306–332`).
- **measured (source inspection):** core schema version is 1; SQLite rejects mismatches and decodes the closed Op enum (`crates/pim-sqlite/src/lib.rs:113–138,211–250`). Git separately versions chunks, WAL and snapshots, with snapshots holding iotas (`crates/pim-git/src/lib.rs:9–19,44–51,281–346`).
- **inferred:** old binaries may transport unknown operations but fail rebuild. Corroborated by sync integrating existing chunk trees without folding (`crates/pim-git/src/sync.rs:176–238`) and replay decoding the closed Op enum. Mixed-version execution remains unmeasured.
- **measured (source inspection):** unrestricted cross-namespace edges are supported and validated by the source AppSpec (`store.rs:397–475`; `appspec.rs:714–748`). Tenant wrappers restrict replay/append/namespaces (SQLite `shape.rs:95–125`, Git `shape.rs:132–143`). Existing foreign-node tests do not settle already-recorded cross-namespace edges viewed through a restricted projection.
- **measured (source inspection):** CLI has edge add/rm/list (`crates/pim-app/src/dag.rs:39–46,222–299`); Node legacy facade accepts core operations and fills EdgeAdd placeholders (`crates/pim-node/src/facade.rs:159–194`), and filters core status (`140–149`). Python retains low-level APIs plus generated schema/Pydantic artifacts. Shared high-level verbs are not the whole compatibility surface.
- **inferred:** same-ID replay with a changed destination may leave stale incoming indexes. Corroborated by replacement inserting the new incoming entry without removing the old (`merge.rs:195–206`) and `edges_in` resolving by owner/ID (`138–145`). No reproducer ran; this is a probe question, not a confirmed bug or authorization to mutate endpoints.

### Implications for Plan

Freeze exact old-operation bytes and SQLite/Git WAL/snapshot fixtures, including bindings and all app states. Compare canonical bytes/IDs, query/history/readiness and trigger behavior; never silently map Close to archive. Separate current/current real-backend tests from candidate model results. Compare old/new readers and writers, unknown operations, additive fields, version refusal and native model surfaces; a simulated future client is not an actual released client.

Enumerate arrival orders, equal-clock replica tie-breaks, duplicates, stale and pre-creation events. Include remove/update/restore, concurrent restores/replacements, endpoint tombstone versus edge add, and participation versus unfinished blockers. Define restore payload ownership, missing keys versus JSON null, nested values and map/per-property conflicts.

Lifecycle conclusions precede edge-identity selection. Compare fresh replacement, stable instance and relation-key identity against parallel assertions, citations, migration and tenancy. Replay remains free of external resolution and side effects; triggers remain local-write-only. No production operation is added in this plan.

### Recommendations

Existing baseline commands, not all executed during planning:

```sh
cargo test -p pim-core --lib
cargo test -p pim-core --test appspec
cargo test -p pim-core --test readiness
cargo test -p pim-sqlite --test journal --test shapes
cargo test -p pim-git --test journal --test shapes --test sync
cargo test -p pim-cli --test dag_cli --test node_cli
cargo test -p pim-node --test roundtrip --test verbs_roundtrip --test app_verbs
```

Python native tests require an installed matching extension; do not treat a bare pytest invocation as sufficient setup. Record its actual build recipe during execution.

Existing anchors: core `store.rs:654,673` rebuild/shuffle convergence; `merge.rs:555–607` indexes/cycles/stale add; `tests/readiness.rs:378,456` merged cycles/tombstoned blockers; SQLite `tests/journal.rs:22,86,111,208` replay/atomicity/versioning; Git `tests/journal.rs:39,176` and `tests/sync.rs:67,205` snapshots/sync/dedup; CLI `tests/dag_cli.rs:67,103,130` source-spec/cross-namespace edges. These are baseline coverage, not proof of future restore or compatibility semantics.
