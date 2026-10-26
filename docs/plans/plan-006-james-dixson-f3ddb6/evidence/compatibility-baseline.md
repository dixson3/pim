---
type: Evidence
okf_spec: OKF-PLAN
description: Frozen legacy fixtures (op bytes, birth ids, real SQLite DB and Git store) and the baseline-real compatibility cases (20) on current backends - equivalence, legacy-reader, unknown-op/field, version refusal timing and partial writes.
---
# Compatibility baseline (plan-006 Issue 4.1, discharges SC5 in part)

Scope: the **baseline-real** half of the `compatibility` probe target. Current reader and current
writer, real SQLite and Git backends, the pim-app verb layer (the CLI code path). Issue 4.2 adds
the candidate merge/migration **model** cases to the same file, below the marker
`// === CANDIDATE MODEL CASES (Issue 4.2) ===`. No case here models a candidate. No mapping of
legacy states is applied.

Labels: **measured** (command in section 4, case id given), **source** (path:line at `e0d3abc`),
**inferred**. Scenario and requirement ids come from
[scenario-matrix.md](https://github.com/dixson3/pim/blob/main/docs/plans/plan-006-james-dixson-f3ddb6/design/scenario-matrix.md) and [grounding.md](https://github.com/dixson3/pim/blob/main/docs/plans/plan-006-james-dixson-f3ddb6/design/grounding.md).
Production source is unchanged (section 9).

## 1. Artifacts

| Path | Role |
| :-- | :-- |
| [probes/tests/compatibility.rs](https://github.com/dixson3/pim/blob/main/docs/plans/plan-006-james-dixson-f3ddb6/probes/tests/compatibility.rs) | The `compatibility` target: legacy generator, freeze, 20 baseline-real cases, empty candidate-model section for Issue 4.2 |
| [probes/Cargo.toml](https://github.com/dixson3/pim/blob/main/docs/plans/plan-006-james-dixson-f3ddb6/probes/Cargo.toml) | Adds `[[test]] name = "compatibility"`. No new dependency; the probe `Cargo.lock` is unchanged |
| [probes/fixtures/legacy/manifest.json](https://github.com/dixson3/pim/blob/main/docs/plans/plan-006-james-dixson-f3ddb6/probes/fixtures/legacy/manifest.json) | sha256 and size of every fixture file, plus the freeze command |
| [probes/fixtures/legacy/ops.json](https://github.com/dixson3/pim/blob/main/docs/plans/plan-006-james-dixson-f3ddb6/probes/fixtures/legacy/ops.json) | 64 frozen iotas: canonical bytes, sha256, birth ids, journal JSON, SQLite op text, labels, handles, batches, Git event ids |
| [probes/fixtures/legacy/projection.json](https://github.com/dixson3/pim/blob/main/docs/plans/plan-006-james-dixson-f3ddb6/probes/fixtures/legacy/projection.json) | Frozen projection: node JSON plus effective status and incoming index, `_config` bindings and resolution, readiness of `work` and `prov` |
| [probes/fixtures/legacy/legacy.db](https://github.com/dixson3/pim/blob/main/docs/plans/plan-006-james-dixson-f3ddb6/probes/fixtures/legacy/legacy.db) | Real SQLite journal (schema_version 1, WAL mode, checkpointed, no `-wal` file) |
| [probes/fixtures/legacy/.gitignore](https://github.com/dixson3/pim/blob/main/docs/plans/plan-006-james-dixson-f3ddb6/probes/fixtures/legacy/.gitignore) | Negates the root `*.db` ignore and the global `*.gz` ignore, so both binary fixtures are committed. No ignore file outside this directory was changed |
| [probes/fixtures/legacy/legacy-git.tar.gz](https://github.com/dixson3/pim/blob/main/docs/plans/plan-006-james-dixson-f3ddb6/probes/fixtures/legacy/legacy-git.tar.gz) | Real bare Git store `legacy.git`: `refs/pim/<ns>/wal` chains of chunk commits, snapshot refs for `work` (mid-chain) and `rules` (at head) |

External tools used by the target: `git` (pim-git sync already shells out to it,
`crates/pim-git/src/sync.rs:33-36` **source**) and `tar` (the Git fixture is a tarball).

### Fixture handling rule

Tests never open a committed fixture in place. `fixture_db` copies `legacy.db` into the per-run
scratch dir. `fixture_git` copies the tarball there and extracts it there. Tampering only ever
touches those copies. Cases `FIX-000` (first) and `FIX-999` (last) re-check the sha256 of every
fixture file against the manifest.

## 2. Legacy fixture content

The generator drives the **shipped verbs** through pim-app (`init`, app commands `create`,
`close`, `reopen`, `resolve`, `remember`, `retire`, `claim-fact`, `support`, generic
`node create/update/rm`, `edge add/rm`, `label rm`, `ref add/rm`, `app bind`). Fixed inputs:
replica `legacy-r1`, actor `legacy-actor`. The four namespaces are `work` (issue),
`rules` (guidance), `prov` (provenance) and `_config`. `at` is wall-clock and display-only for
ids, so the fixture normalises it to `1767225600000 + lamport * 1000` (2026-01-01). The
normalised `at` is kept: `created_at` orders `_config` bindings
(`crates/pim-app/src/config.rs:19-24` **source**), so `at` is not semantically inert.

64 iotas, all 13 `Op` variants, 36 birth ids (node, edge and ref). Label counts
(`<ns>:<op>:<kind>[:detail]`):

| Namespace | Iotas (labels) |
| :-- | :-- |
| `work` (issue) | create task 5, epic 1, gate 1; edge_add blocks 3, parent-child 1; set status=in_progress 1; close task 2; set status=open 1 + reopen 1 (app `reopen`); edge_remove 1; label_add/remove epic 1/1; tombstone 1; set gate 1 + gate_resolve 1 + close gate 1 (`resolve`); ref_add 2; ref_remove 1 |
| `rules` (guidance) | create rule 2, guidance 1; label_add 3; edge_add supersedes 1; set status=superseded 1; set status=retired 1; comment 1 |
| `prov` (provenance) | create source 1, claim 3, evidence 1; label_add 1; edge_add cites 1, supports 1; set status=retracted 1; set status=accepted 1 |
| `_config` | create appspec 3, namespace 3, settings 1, binding 5; set settings 2; set binding active=false 2; close binding (reason `rebound`) 2 |

The `_config` part is ADR 0012 Close-as-inactive-binding (CM-11, S-CM-014). `work` is bound to
issue, rebound to provenance (`--force`), then rebound to issue. That leaves bindings
`bind_work_1` and `bind_work_2` closed with `active=false` and `bind_work_3` open and active.

Append batches (Git chunk = one `Store::apply`) are recovered from the generator's Git WAL commit
messages and frozen: `_config` 14 chunks, `prov` 7, `rules` 4, `work` 20 (45 chunks).
Selected frozen records (**measured**, `ops.json`):

| Label | lamport | canonical sha256 (prefix) | SQLite `op` text |
| :-- | :-- | :-- | :-- |
| work:close:task (t1) | 15 | `6968a7b8c5f89135` | `{"op":"close","reason":"done"}` |
| work:reopen:task (t1) | 17 | `f2f76596c3f21f5f` | `{"op":"reopen"}` |
| work:edge_remove:task | 20 | `7ebab22f03829034` | `{"op":"edge_remove","id":"d75fc4fe…"}` |
| work:tombstone:task (t5) | 24 | `2fc43797c010f868` | `{"op":"tombstone"}` |
| _config:close:binding | 60 | `2fb73e03de1c6608` | `{"op":"close","reason":"rebound"}` |

## 3. Setup and freeze (separate from runs; one-time)

Not part of `run.sh` (run.sh unsets `PIM_PROBE_FREEZE`). Run from the probes directory:

```sh
T=$(mktemp -d /tmp/pim-probe-freeze.XXXXXX)
PIM_PROBE_FREEZE=1 PIM_PROBE_TMP=$T CARGO_TARGET_DIR=/tmp/p6-probes-target-41 \
  cargo test --locked --offline --manifest-path Cargo.toml --test compatibility -- --nocapture
rm -rf "$T"
# CASE FREEZE baseline-real ok | FROZE .../probes/fixtures/legacy (64 iotas, 4 files)
# CASES compatibility=21  (FREEZE + the 20 normal cases, all ok)
```

In freeze mode the `FREEZE` case runs first: generate on Git, normalise, write the SQLite DB and
the Git store, tar it, then write `ops.json`, `projection.json` and `manifest.json`. All the
normal cases then run against the files it just wrote.

**Freeze determinism (measured).** Two consecutive freezes were compared file by file.
`ops.json`, `projection.json` and `legacy.db` were **byte-identical**. `legacy-git.tar.gz`
differed, because pim-git stamps commits with `Time::now_utc()`
(`crates/pim-git/src/lib.rs:387`, `sync.rs:257` **source**), snapshot ref names use `now_ms`
(`lib.rs:182-192`), and tar/gzip record mtimes. The op bytes and ids inside it are identical:
event ids are frozen in `ops.json` and are re-derived on every run (S-CM-006). The committed
fixture set is the second freeze.

### Fixture manifest (measured)

| File | sha256 | bytes |
| :-- | :-- | :-- |
| `ops.json` | `e2ff7eed8d7bd94989c30332ea27c7ae72f417ee665f295076146f7f157fb760` | 131015 |
| `projection.json` | `0b042d4d0a393dbd2c95bdf5daf5a1db6b5786d5cbc230f442c5f70d08a207b9` | 37190 |
| `legacy.db` | `b3da4985e4bdd3b9b23d03fba3ac442145ace5a93e7afa32b3d40b5885c58d07` | 65536 |
| `legacy-git.tar.gz` | `bf94d2d346333380fe23ff16323b272ac19cd420c871043cdda2d09a3cd02913` | 66554 |
| `manifest.json` (not self-listed) | `9aaa90eb390b3c927f1aecc8c91466fe2f966b2840d2407911616dab612e2cbd` | 945 |

## 4. Runs (measured, 2026-10-25)

| Run | Command (from worktree root) | Result |
| :-- | :-- | :-- |
| SC5, hermetic | `bash docs/plans/plan-006-james-dixson-f3ddb6/probes/run.sh compatibility` | exit 0, wall 16 s (cold build `Finished ... in 12.13s`), `target-mode: fresh-temp …/pim-probes-target.Jswfcp`, **`CASES compatibility=20`**, `CASES-SUMMARY target=compatibility run=20 passed=20 failed=0`, `test result: ok`, `probe-exit: 0`. Afterwards the store-tmp and target dirs were both absent |
| Shared target | `PIM_PROBES_TARGET_DIR=/tmp/p6-probes-target-41 bash …/run.sh compatibility` | `CASES compatibility=20`, `probe-exit: 0` |
| Other cwd | `cd /tmp && bash <worktree>/…/run.sh compatibility` | `CASES compatibility=20`, `probe-exit: 0` |
| Negative control | `PIM_PROBE_NEGATIVE_CONTROL=1 PIM_PROBES_TARGET_DIR=/tmp/p6-probes-target-41 bash …/run.sh compatibility` | `CASE NC-001 baseline-real FAIL`, `CASES compatibility=19`, `failed=1`, `test result: FAILED`, `probe-exit: 101` |
| Lint | `cargo clippy --locked --offline --manifest-path probes/Cargo.toml --test compatibility`; `rustfmt --edition 2024 --check tests/compatibility.rs` | 0 warnings; fmt clean. rustfmt was run on this file only, so the concurrently edited files were not touched |
| **Issue 5.1 review re-run** (after R5.1-C7: `cm002_sqlite_version` (a) now asserts db + `-wal` + `-shm` bytes unchanged), fresh-temp | `bash docs/plans/plan-006-james-dixson-f3ddb6/probes/run.sh compatibility` | exit 0, `target-mode: fresh-temp …/pim-probes-target.sQPY7U`, `CASES compatibility=33` (`compatibility-model=13`), `run=33 passed=33 failed=0`, `TALLY-TOTAL declarations=53 satisfies=27 expected-violation=26`, `PERMUTATIONS folded=628`, `probe-exit: 0`. S-CM-002 line: `db+-wal+-shm bytes unchanged (asserted; files present ["db"])` for versions 2 and 0 |
| Issue 5.1 negative control | `PIM_PROBE_NEGATIVE_CONTROL=1 PIM_PROBES_TARGET_DIR=/tmp/p6-probes-target bash …/run.sh compatibility` | `NC-001 FAIL` + `NC-002 FAIL`, `CASES compatibility=31`, `failed=2`, `probe-exit: 101` |

The target prints `CASES compatibility=<n>` and asserts `n > 0` with zero failures
(`src/lib.rs` `Cases::finish`). 20 cases: 17 scenario cases, 2 fixture-integrity cases
(`FIX-000` and `FIX-999`) and `HARNESS-001` (raw-injection self-check), all labelled
`baseline-real`, plus the `NC-001` negative control. The baseline target is unaffected
(`baseline.rs` is unchanged).

**HARNESS-001 (measured).** The probe injects raw Git chunks with a minimal canonical-CBOR
encoder and `git hash-object/mktree/commit-tree/update-ref`. That encoder reproduces
`pim_git::canonical_cbor` byte-for-byte for 64/64 fixture iotas. A raw commit of a valid chunk
is replayed by `GitJournal` with an identical iota and event id. Injected chunks therefore
differ from pim-written ones only where they are deliberately tampered.

## 5. Per-scenario results (all measured, layer real)

| Scenario | Case(s) | Measured result |
| :-- | :-- | :-- |
| S-CM-001 frozen bytes and ids | `S-CM-001[regen-git]`, `[regen-sqlite]` | Re-running the generator with current code on a fresh Git **and** a fresh SQLite store reproduces all 64 records byte-identically: canonical bytes, sha256, journal JSON, SQLite op text, all 36 birth ids recomputed from the stored iotas, handles and Git batches. All 13 Op variants and 35 required labels are present. Birth ids recomputed from the frozen records also match (EI-01, EI-10) |
| S-CM-001 legacy reader | `[read-sqlite]`, `[read-git]` | Copies of the frozen DB and Git store opened by current code replay exactly the frozen 64 iotas. SQLite op column text equals frozen. Git: 45 chunk event ids equal frozen; snapshots present in `rules` and `work`. The projection equals `projection.json` (nodes, effective status, incoming index, bindings, readiness). Reading changed no DB byte and wrote no Git ref |
| S-CM-001 state survival (CM-11 input) | `[semantics-sqlite]`, `[semantics-git]` | t1 Close then Reopen: core open, effective open, `closed_at` and `close_reason` cleared. t4: core closed with reason `shipped`. t2 `Set status`: core open, effective `in_progress`. t5 tombstoned: core status still `open`, outgoing edge kept, not a readiness candidate. Removed edge: absent from both indexes, journal holds add + remove. r1 superseded, r3 retired (with comment), k2 retracted, k3 accepted: all **core open**, props only. Gate: `gate_resolved_by` = 1. Removed path ref gone, url ref kept. `_config`: `1:closed:active=false`, `2:closed:active=false`, `3:open:active=true`; `work` resolves to bind_work_3, not ambiguous. Identical on SQLite and Git |
| S-CM-002 SQLite version | `S-CM-002[sqlite-version]` | See sections 6–7. `schema_version` 2 and 0 are refused at `SqliteJournal::open` with `[internal_error] unsupported schema_version N (expected 1)`; the main DB and its `-wal`/`-shm` sidecars were byte-identical in the plain case (asserted since Issue 5.1 R5.1-C7; previously only the main file was hashed and the result was printed, not asserted). **Partial writes before refusal** in two variants. A missing version row is silently adopted. An extra column is accepted |
| S-CM-003 unknown op / field (SQLite, Git) | `[sqlite-unknown-op]`, `[sqlite-unknown-field]`, `[git-unknown]` | Unknown variant `exclude`: refused at **replay**, not at open (sections 6–7). Unknown fields at op and iota level: **accepted and silently dropped**, never preserved |
| S-CM-004 Git versions | `S-CM-004[git-versions]` | Chunk header v2: replay refused `chunk: unsupported version 2`. WAL `meta.json` v2: replay **and** `event_ids` refused `unsupported wal commit format pim-wal/2`. Newest snapshot with meta v2 and a garbage payload: skipped, projection == frozen. Newest snapshot with meta v1 and an undecodable (unknown-op) payload: replay **fails**; no fallback to the intact WAL |
| S-CM-005 Git sync | `S-CM-005[git-sync]` | Sync transports the unknown-op chunk without decoding: push ok, fast-forward pull ok, diverged pull `Rebased{replayed:1}` ok (the rebase reads meta only). Refusal comes later, at `rebuild`/`Store::open`. A WAL-meta-v2 chunk: fast-forward pull ok, but a **diverged** pull is refused (`integrate` reads meta, `sync.rs:252-254` **source**) |
| S-CM-006 equivalence | `S-CM-006+S-CM-010` | 7 projections are equal and equal `projection.json`: SQLite cold rebuild, Git snapshot+WAL cold rebuild, Git full WAL (snapshot refs deleted), Git after sync to an empty store via a bare remote (all ns `Created`; snapshot refs are not transported, so B replays the full WAL), fresh SQLite and fresh Git re-append of the frozen batches, and a SQLite→Git ship (decode + re-encode). Fresh Git append and sync reproduce all 45 frozen chunk event ids (same bytes) |
| S-CM-010 no triggers / no refs | `S-CM-006+S-CM-010`, `[git-sync]` | `on_close` registered on cold SQLite, cold Git and synced stores: 0 dispatched across rebuild and sync. The path ref `/nonexistent/pim-legacy-ref.txt` survives replay as an inert pointer. In the sync case, a Close applied locally on a stale handle dispatches 1 (local apply only, consistent with ADR 0009). Network non-access for the URL ref is **inferred** from source (ADR 0013), not monitored |
| S-CM-011 CLI/JSON shapes | `S-CM-011` | pim-app `open(Existing)` on the legacy copy works. `node show` JSON keys: `created_at, edges_out, effective_status, id, kind, ns, props, status, tombstoned`; t2 `status=open`, `effective_status=in_progress`. Tombstoned t5 is shown by full id. `Envelope::success` keys: `data, ok, schema_version` (=1). DB bytes were unchanged after open + show + ready, and no `-wal` file was left |
| S-CM-013 looser journal, stricter spec | `S-CM-013` | Local `Set status=bogus` under the issue spec is rejected (`[appspec_violation] … unknown_status`). The same iota replayed, plus a core Close on a bound guidance rule, rebuilds with the specs attached: no rejection. t2 effective `bogus` (blocked, not ready); r2 core closed. Confirms ADR 0003 replay-is-total and CM-14 |
| S-CM-014 `_config` binding Close | `S-CM-014` | Base: active = [bind_work_3]. Replayed `Reopen(bind_work_1)` alone: still inactive (`active=false`). `Set active=true` on closed bind_work_2: still inactive. Both on bind_work_1: 2 active, `is_ambiguous=true`, winner bind_work_3 (greatest `(created_at,id)`). Binding activity is **core open AND `props.active`**: legacy Close is one of two required signals (CM-11 input) |
| S-CM-007, -008, -009 | none here | Model/doc scenarios. They belong to Issue 4.2 (candidate cases in the same file) |
| S-CM-012 | none here | The binding-parity recipe (Python/Node native surfaces) is Issue 5.2. Node `Facade::query` core-status filtering was measured in baseline S-LC-024 |
| S-LC-036 (compatibility real replay part) | `S-CM-013` | An old journal replays under a stricter spec without rejection. Rebinding and spec-version change of derived participation are model-only (4.2 / lifecycle_models) |

## 6. Refusal timing (measured)

"ok" = the call succeeds. "REFUSED" = it errors (code in brackets). The ns column refers to the
tampered namespace. Other namespaces are listed separately.

| Tamper (on a copy) | open handle | len / namespaces / event_ids | replay(tampered ns) | replay(other ns) | Store::open, warm rebuild | pim-app open | sync |
| :-- | :-- | :-- | :-- | :-- | :-- | :-- | :-- |
| SQLite `schema_version` = 2 or 0 | REFUSED `[internal_error]` | n/a | n/a | n/a | n/a | n/a (refused below) | n/a |
| SQLite unknown op variant (`exclude`) in `work` | ok | ok (len 65, 4 ns) | REFUSED `[internal_error] deserialize op: unknown variant` | ok (`rules` 10) | REFUSED; warm rebuild REFUSED, **previous projection kept** | REFUSED for the **whole store**, even with the poison only in `prov` | n/a |
| SQLite unknown op field / extra column | ok | ok | ok, field **dropped** | ok | ok | ok (not run for field) | n/a |
| Git chunk header v2 | ok | ok (`event_ids` 21) | REFUSED `[wal_error] chunk: unsupported version 2` | ok | REFUSED; `snapshot(work)` REFUSED | not run | not run |
| Git WAL `meta.json` v2 | ok | `event_ids` REFUSED | REFUSED `[wal_error] unsupported wal commit format pim-wal/2` | not run | REFUSED | not run | fast-forward ok; diverged REFUSED |
| Git snapshot meta v2 (newest) | ok | ok | ok (skipped, fallback) | ok | ok, == frozen | not run | snapshots not transported |
| Git snapshot meta v1, undecodable payload | ok | ok | REFUSED (no fallback) | not run | not run (follows replay) | not run | n/a |
| Git unknown op in a v1 chunk | ok | ok | REFUSED `[wal_error] unknown variant` | ok (38) | REFUSED | not run | push ok, fast-forward ok, diverged rebase ok; refused later at rebuild |
| Git unknown op/iota field in a v1 chunk | ok | ok | ok, fields **dropped** | ok | ok | not run | bytes preserved (opaque transport) |

Mechanism (**source**): `Op` is a closed, internally tagged serde enum without
`deny_unknown_fields` (`crates/pim-core/src/model.rs:100-102`). SQLite decodes `op` per row at
replay (`crates/pim-sqlite/src/lib.rs:240-241`). Git decodes chunks at replay and checks the
chunk version (`crates/pim-git/src/lib.rs:501-510`) and the meta version
(`lib.rs:281-290`). Version-mismatched snapshots `continue` (`lib.rs:323-332`). The snapshot
payload decode uses `?` (`lib.rs:334`). `Store::rebuild` assigns the projection only after
every namespace replays (`crates/pim-core/src/store.rs:252-264`).

## 7. Partial-write findings (measured)

| # | Finding | Case |
| :-- | :-- | :-- |
| PW1 | **SQLite writes before the version check.** `SqliteJournal::open` runs `PRAGMA journal_mode=WAL` (`pim-sqlite/src/lib.rs:99`) and `CREATE TABLE/INDEX IF NOT EXISTS` (`lib.rs:113`) before it reads `schema_version` (`lib.rs:114-136`). A version-2 DB whose `iota` table was renamed (a plausible future schema) gained `table:iota`, `index:iota_ns_target` and `index:sqlite_autoindex_iota_1` **before** being refused. A version-2 DB in `journal_mode=delete` was converted to `wal` before being refused. Only the plain tamper (tables intact, already WAL) left the bytes unchanged (main DB, `-wal` and `-shm`; asserted since Issue 5.1 R5.1-C7). So CM-09 ("refusal before any partial write") **does not hold** for SQLite today | `S-CM-002[sqlite-version]` |
| PW2 | **Silent adoption.** A DB without a `schema_version` row is opened and gets `schema_version=1` **written** (`lib.rs:122-128`), whatever its real layout | `S-CM-002[sqlite-version]` |
| PW3 | **Writes accepted after poison.** A `Store` opened before an unknown-op row arrived keeps appending (`apply` ok; journal length 65→66) although no fresh reader can replay the journal. The same holds in Git: after a fast-forward pull of a poisoned chunk, A's stale handle applied a Close on top of the poisoned chain. Its warm rebuild failed but kept serving the old projection | `[sqlite-unknown-op]`, `[git-sync]` |
| PW4 | **Sync imports before refusal.** Git sync moves the local WAL ref to include the unknown-op chunk (fast-forward and diverged rebase both). After that, `Store::open` of that replica fails permanently. No pim operation can remove the chunk; history is append-only | `[git-sync]` |
| PW5 | **Diverged sync against meta v2.** The pull is refused and the local WAL ref is unchanged, but 4 staging refs (`refs/pim-remote/<key>/…`) and the fetched objects are written first | `[git-sync]` |
| PW6 | **Lossy decode.** Unknown op and iota fields are dropped on decode. A cross-backend ship and `GitJournal::snapshot` re-encode without them. The WAL chunk blob keeps the bytes, so Git transport is opaque, but any decode-then-encode path loses data. A create carrying an unknown op field folds under its stored id, but its recomputed birth id differs (`a397ae7e…` stored vs `2371a9ee…` recomputed): an old reader can no longer verify such ids (CM-08) | `[sqlite-unknown-field]`, `[git-unknown]` |
| PW7 | Readers never wrote. Opening, replaying and folding the legacy copies changed no SQLite byte and no Git ref. pim-app `open(Existing)` plus read-only verbs left the DB bytes unchanged | `[read-*]`, `S-CM-011` |

**CM-10 baseline answer (measured).** An old reader **refuses** an unknown op variant. It refuses
at replay or rebuild, not at open, and the refusal covers the whole store. It **silently
ignores and drops** unknown fields: it neither refuses nor preserves them opaquely. Git sync
**preserves opaquely** in transport only.

## 8. Not measured

- **Old-binary / new-binary mixed versions.** There is no released older or newer pim binary.
  Every "new writer" here is a raw injection (SQLite row or Git chunk written by the probe).
  Mixed-binary behaviour is **inferred** from these injections. The reader × writer matrix
  (S-CM-009) is model/doc work for Issue 4.2.
- **Python / Node native surfaces** (legacy `PimStore`/`pim.Store`, the `Pim` facade, generated
  Python models). Covered later by the repository binding-parity recipe in Issue 5.2 (S-CM-012).
  The CLI binary was not built; pim-app is its in-process code path.
- **Candidate migration, additive defaults and mapping** (S-CM-007/008/009, CM-08/CM-11
  mappings): Issue 4.2, layer model.
- **Network non-access for URL refs** under rebuild/sync: **inferred** from source (ADR 0013).
  Only the path ref was checked.
- **Concurrent writers during a failed open** (lock contention, `DbBusy`), Git chunk **codec**
  tampering (`cbor-v1` → other), and packed or garbage-collected Git stores. The fixture uses
  loose objects as pim writes them.
- **Byte-identical Git container re-creation.** Not achievable with the current code: commit
  times and snapshot ref names are wall-clock (section 3). The op bytes inside are frozen and
  re-derived.

## 9. Production diff and locks (measured)

```text
$ git diff --stat e0d3abc -- crates apps Cargo.toml Cargo.lock rust-toolchain.toml scripts examples skills
(no output)
root Cargo.lock sha256 before: 1dafbd410543093dddcd47596849c9701724cb22429da06501c1febd7e9e8145
root Cargo.lock sha256 after:  1dafbd410543093dddcd47596849c9701724cb22429da06501c1febd7e9e8145
probes/Cargo.lock sha256 (unchanged): df9e137970be412bc411a198ac7ac182020d9b610597bedf42bc0a43ff01ea84
```

No dependency was added to `probes/Cargo.toml`. Only the `[[test]]` entry was appended.

## 10. Follow-up (not fixed)

Each item has a runnable reproducer in `probes/tests/compatibility.rs`. No production code was
changed. F1–F3 are in [baseline.md](baseline.md).

Follow-up beads (local tracker, cross-referenced per Issue 5.1 review R5.1-C8): F4 `pim-7mk`,
F5 `pim-2ir`, F6 `pim-xcs`, F7 `pim-iuj`, F8 `pim-71s`, F9 `pim-18x`.

- **F4: SQLite open mutates a DB it then refuses (PW1; bead `pim-7mk`).** Reproducer:
  `cm002_sqlite_version`.
  A pim that is older than the DB can create tables and switch the journal mode in a newer pim's
  DB before refusing it. This is a counterexample to CM-09 and to the S-CM-002 wording ("before
  any write"). A fix (check the version read-only before the pragma and DDL) is a production
  change. See ESCALATE in the report. *Issue 5.1 R5.1-C7 re-check (measured):* the plain
  tamper (a) now **asserts** that the main DB **and** its `-wal`/`-shm` sidecars are byte-identical
  before and after the refused open; it passes (files present before and after: `["db"]` only,
  no sidecar created). So F4 is confined to variants (b) and (c); no sidecar-only write was
  found.
- **F5: unversioned DB silently adopted as v1 (PW2; bead `pim-2ir`).** Reproducer: `cm002_sqlite_version` (d).
- **F6: no fail-closed on write after replay failure (PW3, PW4; bead `pim-xcs`).** Reproducers:
  `cm003_sqlite_unknown_op`, `cm005_git_sync`. `Store::apply` never re-validates journal
  decodability, and Git sync imports undecodable chunks. One poisoned namespace refuses
  `Store::open` and pim-app for the whole store.
- **F7: unknown fields silently dropped; decoded creates may not re-hash to their id (PW6;
  bead `pim-iuj`).**
  Reproducers: `cm003_sqlite_unknown_field`, `cm003_git_unknown`. Input to CM-08/CM-10 and to
  Issue 4.2's additive-field model (S-CM-007).
- **F8: inconsistent snapshot fallback (bead `pim-71s`).** A snapshot with a mismatched meta version is skipped.
  A v1 snapshot whose payload does not decode is fatal, although the WAL is intact
  (`crates/pim-git/src/lib.rs:323-334`). Reproducer: `cm004_git_versions` (d). The grounding text for CM-03
  ("snapshot mismatch falls back to replay") holds only for the meta version.
- **F9: sync asymmetry for a newer WAL meta (PW5; bead `pim-18x`).** Fast-forward transports it, but a diverged
  pull is refused. Reproducer: `cm005_git_sync`.
