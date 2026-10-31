# Current-format inventory (H0 bootstrap)

**Status:** measured inventory of what current code recognizes, read from source at the pinned
commit `5145a63ea3999f41e9c441c55b6227aa1d24d8ec`. It describes current behavior. It does not
choose new semantics, and it does not certify that any input is admitted safely. The machine-readable pins,
with a SHA-256 for every source named here, are in
[`tests/regression/source-index.json`](../../tests/regression/source-index.json). The admission and reload
policy applied to these formats is in [current-format-contract.md](current-format-contract.md).

No store was opened and no active store was searched to produce this inventory. It is read from source text and
existing tests only. Every probe in this plan runs on scratch stores the runner owns.

## Versions are recognized separately

| Surface | Version marker | Where it is checked | Current behavior on mismatch |
| :-- | :-- | :-- | :-- |
| Envelope / on-disk schema | `pim_core::SCHEMA_VERSION = 1` | `pim-core/src/lib.rs` | Envelopes carry `schema_version: 1`. No reader negotiates. |
| SQLite journal | `meta` row `schema_version = "1"` (exactly one TEXT row) | `pim-sqlite/src/admission.rs` (existing files); `SqliteJournal::create_new` (new files only) | plan-013: an existing file is refused, unchanged, unless it has exactly one TEXT `"1"` version row, the minimum `meta`/`iota` structure and only decodable rows; nothing is created, stamped or converted first. Refusals are `Error::Internal` (unrecognised data) or `Error::Unsupported` (rollback journal, state changed during admission). Before plan-013: WAL conversion and DDL ran before the check (#17), and a missing row was stamped (#18). |
| SQLite op payload | JSON text of `Op` (serde, `"op"`-tagged) | shared `RawRow::decode` (admission and `replay`) | Unknown variants and (since plan-013) unknown typed **fields** are refused. Before plan-013 unknown fields were silently dropped, so the re-encoded iota could hash differently (#21). |
| Git WAL commit | `meta.json` `{format:"pim-wal", version:1, ns, count, chunk}` | `pim-git/src/lib.rs::read_wal_meta` | Refuses another format or version as `Error::Wal`. Sync fast-forward/create promotes refs **before** chunk validation (#19/#20). |
| Git chunk | magic `GRITECNK`, LE u16 version `1`, codec `cbor-v1`, canonical-CBOR payload. The file name is the BLAKE2b-256 of the payload | `decode_chunk` / `chunk_payload` | A bad magic, version or codec is refused. |
| Git snapshot | `refs/pim/<ns>/snapshots/<unix_ms>`; `meta.json` `{format:"pim-snapshot", version:1, wal_head, count}` plus `snapshot.cbor` | `replay_unsorted` | A newer format or version is **skipped**, as is a `wal_head` outside the chain. A current-version snapshot whose payload fails to decode is **fatal**, even though the WAL is intact (#22). |
| AppSpec | TOML `[app] name, version` plus kinds, label_sets, edge_types, readiness, transitions, commands | `pim-core/src/appspec.rs::AppSpec::from_toml` | Validation error. A spec is identified by the blake2b-256 of its document bytes (`pim-app/src/config.rs::spec_hash`). |
| `_config` codec | `settings.codec`, where only `"none"` is supported | `pim-app/src/config.rs::fold` | Refused with `unsupported` before anything else is read. |

These markers are independent. A version is never inferred from another one: a valid SQLite schema says nothing
about the AppSpec, and the reverse holds too.

## Identity (Iota)

`pim-core/src/model.rs`: an iota is `{lamport, replica, at, ns, target, by?, op}`. Its canonical bytes are JSON
with recursively sorted keys and no whitespace, **excluding `at`**. `NodeId`, `EdgeId` and `RefId` are the
SHA-256 of the canonical bytes of the creating iota, with the id being derived zeroed. Replay order is
`(lamport, replica)`.

Consequences for this corpus:

- A logical load with a fixed replica id and a fixed mutation order regenerates the same ids, because `at` is
  excluded. The corpus still records label→id mappings and never claims continuity with historical ids.
- Exact-stream replay must preserve `at`, `by`, `replica` and the embedded ids byte-for-byte. Comparing only
  normalized projections would hide #21.

## Backends and entry points

| Entry point | Path | Use in corpus |
| :-- | :-- | :-- |
| `SqliteJournal::open(path)` | `pim-sqlite` | Creates a file if absent. There is no separate "existing only" open, so admission of an existing file is not distinguished from creation. |
| `GitJournal::init_bare / open` | `pim-git` | Scratch bare repos. Writes only under `refs/pim/`. |
| `GitJournal::snapshot`, `sync`, `pull`, `push` | `pim-git` | Snapshot-plus-tail versus full-WAL, and the finite sync schedules. |
| `Store::open / rebuild / apply` | `pim-core` | Store reconstruction and transactional apply. |
| `pim_app::store::open_uri`, `Context::open/enter_user` | `pim-app` | Effective app/spec binding after reopen. `--store` must be explicit: without it, `.pim/pim.toml` discovery walks up from cwd and git discovery uses the enclosing repo. |
| `pim_app::appcmd::run_command` | `pim-app` | App commands such as `create`, `claim`, `remember` and `claim-fact`. |
| `pim` CLI `--json` | `pim-cli` | Envelope `{schema_version, ok, data|error}`. Exit codes: 2 `invalid_args`/`appspec_violation`, 3 `not_found`, 4 `conflict`, 5 environment, 1 other. The actor comes from `PIM_ACTOR`/`USER`. |
| `pim-node` `Pim` facade (Rust) | `pim-node/src/facade/verbs.rs` | Labelled `rust-facade`. The older `facade.rs::Facade` is SQLite-only. |
| Node addon / Python runtime | `pim-node/src/binding.rs`, `pim-py` | Inventoried as runtime cells. Not run by this profile. |

## Defect owners (#14–#22)

Every item stays an OPEN upstream defect. This plan repairs none of them. The provenance column says whether
the historical reproduction used valid-writer output or hand-injected input. A hand-injected input does not show
that ordinary writers produce it.

| Family | Issue | Historical probe (plan-006) | Input provenance | Status in H0 | Repair lane |
| :-- | :-- | :-- | :-- | :-- | :-- |
| D14 | #14 | `baseline.rs::ei004` | hand-built same-ID EdgeAdd replay | historical-measured / current-not-run | #28 stable-edge (H1) |
| D15 | #15 | `baseline.rs::lc045` | merge of valid replicas | historical-measured / current-not-run | readiness (#15/#16) |
| D16 | #16 | `baseline.rs::ei017` | merge of valid replicas | historical-measured / current-not-run | readiness (#15/#16) |
| D17 | #17 | `compatibility.rs::cm002_sqlite_version` | hand-injected version row | **fresh companion** | safe open (#17/#18/#21) |
| D18 | #18 | `compatibility.rs::cm002_sqlite_version` | hand-built unversioned file (H0: valid writer, then version row removed) | **fresh companion** (plan-013) | safe open |
| D19 | #19 | `cm003_sqlite_unknown_op`, `cm003_git_unknown`, `cm005_git_sync` | hand-injected undecodable data | historical-measured / current-not-run | admission/sync/recovery (#19/#20/#22) |
| D20 | #20 | `cm005_git_sync` | hand-injected newer WAL meta | historical-measured / current-not-run | admission/sync/recovery |
| D21 | #21 | `cm003_sqlite_unknown_field` | hand-injected unknown field | **fresh companion** | safe open |
| D22 | #22 | `cm004_git_versions` | hand-injected corrupt current snapshot | **fresh companion** | admission/sync/recovery |

The current source corroborates each failure path, as listed in the "on mismatch" column above. Corroboration
is not reproduction. Only D17, D21 and D22 are freshly measured in this plan. plan-013 added the live D18
companion and repaired #17, #18 and #21. D17, D18 and D21 now measure shipped-pass refusal without mutation;
D22 remains a measured defect.

## Frozen evidence

363 files under plan-007/008/009 are pinned by
`docs/plans/plan-012-james-dixson-d1af33/references/frozen-source-hashes.json`, whose own digest is in the
source index. They are historical evidence. Some of their "pass" records reproduce a defect: for example,
plan-008 S-93 reports `both_blocked: true, cycles_reported: 0`. None of them are copied, edited or treated as
current observations.

## Open questions found (not decided here)

- `SqliteJournal::open` has no existing-only mode. Distinguishing "initialize new" from "admit existing" (P1.1)
  therefore needs a backend change, owned by the safe-open lane.
- Binding resolution orders `_config` nodes by the wall-clock `created_at`. Ambiguity resolution after a merge
  is deterministic per replica set but depends on display timestamps. This is recorded, not changed.
