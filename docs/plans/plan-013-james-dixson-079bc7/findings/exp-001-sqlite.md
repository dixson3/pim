---
type: Finding
okf_spec: OKF-PLAN
description: SQLite adopts ambiguous stores and mutates unsupported ones; moving the version query alone misses absent-schema, duplicate-metadata and WAL sidecar hazards.
---
## Finding: Existing admission must be separate from new-store initialization

### Approach Tested

Read-only investigator `4625ebee-42a8-403` inspected complete #17/#18 snapshots, frozen compatibility probes/evidence, SQLite initialization/wrappers, app opening, CLI and facade constructors. Development source was published `0c3b247`. New probes and stores used owned `/tmp/pim-exp001.7AwNWp/`; retained probe source and output are in `assets/exp-001-sqlite/`. No repository implementation changed.

```bash
CARGO_TARGET_DIR=/tmp/pim-exp001.7AwNWp/target cargo run --offline --manifest-path /tmp/pim-exp001.7AwNWp/Cargo.toml
CARGO_TARGET_DIR=/tmp/pim-exp001.7AwNWp/target cargo test --locked --offline -p pim-sqlite --test journal --test shapes
CARGO_TARGET_DIR=/tmp/pim-exp001.7AwNWp/target cargo build --locked --offline -p pim-cli
TMPDIR=/tmp CARGO_NET_OFFLINE=true PIM_PROBES_TARGET_DIR=/tmp/pim-exp001.7AwNWp/compat-target bash docs/plans/plan-006-james-dixson-f3ddb6/probes/run.sh compatibility
uv run --offline /tmp/pim-exp001.7AwNWp/cli_probe.py
uv run --offline /tmp/pim-exp001.7AwNWp/readonly_probe.py
```

### Result

**measured:** SQLite journal tests 6/6 and shape tests 2/2 pass. Original compatibility suite 33/33 passes, including 13 model cases: this records baseline defects, not repaired safety. Unsupported renamed journal causes creation of journal/indexes before refusal; unsupported DELETE-mode DB becomes WAL; missing version row is stamped 1. Frozen hashes pass before/after; valid SQLite stream has 64 iotas with unchanged op text/DB bytes; seven real-backend projections agree with no replay/rebuild trigger effects.

**measured direct-core matrix:** absent path creates as expected; existing zero-byte, empty SQLite, foreign populated table, metadata-only version 1, missing version row, missing meta and current missing iota all succeed after adding schema/version. Unsupported 0/2/999, empty/01, NULL/BLOB/untyped-integer version and malformed meta refuse only after file changes. Conflicting duplicate version rows 1 then 999 succeed by reading first. Malformed iota already in WAL and non-SQLite bytes refuse without changes in those cases. Valid current DELETE-mode converts to WAL; current WAL succeeds unchanged. See retained `results.txt` for exact rows.

**measured CLI:** correct globals are `--json --store sqlite:<db> --namespace work`. Absent list exits 3/not_found unchanged; absent init creates DB/config. Existing zero-byte list succeeds and changes DB. Future-version list/init exits 1/internal_error but changes DB. Missing-version list/init succeeds and changes DB; init also adds local config. Valid frozen list succeeds unchanged. Initial commands accidentally used `--ns` and were argument errors, not successful verb tests; their retained output is explicitly secondary evidence. Some DBs still changed because CLI pre-resolution opens before final argument parsing (`crates/pim-cli/src/main.rs:216–249`).

**measured WAL probe using Python SQLite:** with base metadata 1 and committed WAL metadata 999, `mode=ro` reads 999 but creates `p.db-shm`, leaving directory unequal. `mode=ro&immutable=1` creates nothing but reads stale version 1. This is not yet a bundled-rusqlite measurement. Read-only and immutable are not interchangeable proof of correct no-write admission.

**inferred**, corroborated by direct-core matrix plus original probes/source: version-first alone is insufficient. Existing admission must reject missing/ambiguous metadata and malformed/missing required journal structures without repair. Creation must prove new-file ownership, not infer it from emptiness. App Existing must not fall through to CREATE-capable open after an existence test.

Source anchors: `crates/pim-sqlite/src/lib.rs:67–151` (DDL/open/version), `src/shape.rs:23–44` (constructors), `crates/pim-app/src/store.rs:399–440` (Existing/Create), `src/context.rs:47–60` and `src/init.rs:90–104,138–150` (open before config mutation); `crates/pim-node/src/facade.rs:41–49`, `src/facade/verbs.rs:140–161`; original `compatibility.rs:1631–1747`; H0 `crates/pim-regression/src/defects.rs:62–96`.

### Implications for Plan

Minimum repair is a production SQLite existing/new admission split, with app mode propagation, constructor/CLI/facade tests, no migration or automatic repair. Current valid stores retain identity, stored operation bytes, provenance, config and semantic projection. Refusal probes compare DB/sidecars, directory membership, schema/metadata and retained rows; failed init adds no config. Include missing-version and partial-schema cases, malformed value/storage types and duplicate/conflicting metadata, and explicit existing-only absence. Preserve H0 D17 semantic predicate and add explicit D18 rather than assuming D17 covers adoption.

A version row alone cannot establish current data. Conversely an exact whitelist prohibiting every extra schema object is not established policy: historical probe accepts an extra column. No general schema version redesign is needed.

### Recommendations

Define genuinely new as an atomically created path owned by this invocation, plus explicit in-memory construction; existing zero-byte/empty files are ambiguous and safely refused. Preserve existing error categories. Require refusal safety for WAL/rollback artifacts without claiming SQLite read-only flags suffice. Master must settle whether a conservative refusal of live/pending recovery sidecar states is acceptable for this bounded slice, or a separately designed stable committed-state inspection protocol is required. Do not silently introduce copying/replacing operator stores, checkpoints/recovery or locking architecture.

Unverified: no fix, actual facade runtime, concurrent creation/path swap/symlink, hot journal, permission failure or during-open sidecar tests; full H0 was not rerun here. The WAL flags experiment used Python SQLite only. These limitations are explicit, not universal safety certification.
