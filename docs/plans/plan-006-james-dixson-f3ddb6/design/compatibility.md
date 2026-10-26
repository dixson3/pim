---
type: Design
okf_spec: OKF-PLAN
description: PROPOSED compatibility and migration contract for the proposed lifecycle (A2 participation) and edge-identity (I2) ADRs - read-time non-destructive defaults, legacy mapping, ED-12 same-ID replay rule, version gate and fail-closed proposals, old/new reader x writer matrix, unknown-op and additive-field policy, trigger side effects, binding/API/schema surfaces; every CM requirement and S-CM scenario dispositioned.
---
# Proposed compatibility and migration contract

**Status:** proposed (NOT accepted; not implemented)
**Date:** 2026-10-25
**Plan:** plan-006-james-dixson-f3ddb6 (Issue 4.2; discharges SC5 in part)
**Upstream:** dixson3/pim#7 (partial; stays open)
**Depends on:** [lifecycle-adr.md](lifecycle-adr.md) and [edge-identity-adr.md](edge-identity-adr.md)
(both proposed, not accepted). Every clause below is conditional on those decisions.

Labels: **measured** (real pim on real backends; [evidence/compatibility-baseline.md](https://github.com/dixson3/pim/blob/main/docs/plans/plan-006-james-dixson-f3ddb6/evidence/compatibility-baseline.md),
`compatibility` baseline-real cases), **model** (the isolated reference model in
[probes/tests/compatibility.rs](https://github.com/dixson3/pim/blob/main/docs/plans/plan-006-james-dixson-f3ddb6/probes/tests/compatibility.rs), section
`CANDIDATE MODEL CASES (Issue 4.2)`; results in [evidence/compatibility.md](https://github.com/dixson3/pim/blob/main/docs/plans/plan-006-james-dixson-f3ddb6/evidence/compatibility.md)),
**source** (`path:line` at `e0d3abc`), **inferred**, **decision question** (CD-n here; OD-n
lifecycle; ED-n edge identity). Requirement and scenario IDs: [grounding.md](grounding.md),
[scenario-matrix.md](scenario-matrix.md).

## Approval provenance

- No operator acceptance of this contract has occurred. It lives in the plan bundle. `docs/adr/`,
  shipped schemas, AppSpecs and production code are untouched.
- The recommendations are the assistant's. Green model cases are not approval, and they cannot
  certify a future reader: **no future pim reader or writer exists**. The "future reader" in the
  evidence is the reference model.
- Follow-ups F4–F9 (compatibility-baseline §10) are recorded bugs and proposals. Nothing here
  fixes them.

## Context: what today's code does (measured unless marked)

| # | Behaviour | Evidence |
| :-- | :-- | :-- |
| K1 | All 64 frozen legacy iotas (13 Op variants, 36 birth ids) regenerate byte-identically and replay to the frozen projection on SQLite and Git | S-CM-001, S-CM-006 |
| K2 | `Op` is a closed, internally tagged enum without `deny_unknown_fields` (`crates/pim-core/src/model.rs:100-102`, source). An unknown variant is refused at **replay**, not at open, and the refusal covers the **whole store** (`Store::open`, pim-app) | S-CM-003, S-CM-005 |
| K3 | Unknown op/iota fields are **silently dropped**. A create that hashed such a field no longer re-hashes to its id (PW6, F7) | S-CM-003[sqlite-unknown-field] |
| K4 | SQLite runs `PRAGMA journal_mode=WAL` and DDL **before** checking `schema_version` (PW1, F4) and adopts an unversioned DB as v1 (PW2, F5) | S-CM-002 |
| K5 | A handle opened before a poisoned row/chunk keeps appending (PW3); Git sync imports undecodable chunks before anything refuses them (PW4); diverged sync against WAL meta v2 writes staging refs first (PW5) (F6, F9) | S-CM-003, S-CM-005 |
| K6 | Git checks the chunk version and the WAL meta format at replay; a version-mismatched snapshot is skipped, an undecodable v1 snapshot is fatal (F8) | S-CM-004 |
| K7 | Rebuild and sync fire no trigger; only local apply does; refs stay inert | S-CM-006+S-CM-010 |
| K8 | `_config` binding activity = core open **and** `props.active`; legacy Close is one of two required signals | S-CM-014 |
| K9 | Replay is total: a journal written under a looser spec replays under a stricter spec without rejection | S-CM-013 |
| K10 | One constant, `pim_core::SCHEMA_VERSION = 1` (`crates/pim-core/src/lib.rs:47-48`, documented as "Version of the JSON envelope / on-disk schema"), is both the CLI envelope `schema_version` (`crates/pim-app/src/envelope.rs:43`) and the SQLite on-disk version (`crates/pim-sqlite/src/lib.rs:65`), and is exported to Python (`crates/pim-py/src/lib.rs:307`) | source |

## C1. Non-destructive read-time defaults (no migration writes)

Proposed: migrating a legacy store to the proposed contracts **writes nothing**. Every proposed
register has a default that is the meaning of *absence*:

| Proposed register | Default for a legacy entity | Never |
| :-- | :-- | :-- |
| Node participation (lifecycle D1/D3) | absent ⇒ **Included** | derived from core status, `props.status`, kind or tombstone |
| Edge participation (lifecycle D3, edge D7) | absent ⇒ **Included**, keyed by the existing `EdgeId` | derived from presence |
| Edge presence (ADR 0004, unchanged) | today's `(stamp, present)` LWW from `EdgeAdd`/`EdgeRemove` | reinterpreted as participation |
| Edge payload (edge D5, per top-level key) | each key of the birth `props` seeded at the birth stamp; a legacy same-ID add per C4 | rewritten into new iotas |
| Node identity / edge identity | the stored birth id (EI-01, EI-10) | recomputed with new fields |

- **Creation iotas are never rewritten, re-hashed or re-encoded** (EI-10, CM-07, risk R3). The
  model re-derives all 36 birth ids and all 64 canonical hashes unchanged under the future reader
  and appends 0 iotas (model `S-CM-001+CM-07[future-reader]`).
- **No materialized defaults.** Appending "Included" iotas for every legacy entity (variant M5)
  adds 34 iotas, changes chunks/event ids, gains nothing (projection unchanged) and makes the
  store unreadable to today's readers (model `S-CM-008` M5: V).
- Legacy-only history under the future reader projects **identically** to today's reader and to
  the frozen real projection, including default lists (live = default, 26 nodes) and readiness
  (`ready_default == ready_all`), under 200 seeded delivery orders (model). This is the CM-07
  obligation; the real proof is a follow-up test (T2).

## C2. Mapping of legacy states (CM-11)

| Legacy fact | Proposed meaning under the new contracts | Rejected mapping and why (model `S-CM-008`) |
| :-- | :-- | :-- |
| Close / Reopen (core open/closed LWW) | Unchanged domain/core fact. Participation Included. A closed node stays in default lists, inspection and history exactly as today | **M1 Close → Excluded**: equates Close with archive (LC-16); 4 legacy nodes (t4, gate g, 2 `_config` bindings) leave the default list, 26 → 22 |
| Tombstone | Unchanged irreversible existence change; not hidden-but-live; restore never undeletes (G-P2) | **M3 tombstone → hide**: t5 becomes live again and accepts local writes |
| `EdgeRemove` (presence false) | Unchanged removal; releases waiters as today; historical traversal still follows it (P-HIST). Participation Included | **M4 removed → present+Excluded**: removal silently reinterpreted; edges return to indexes and, under P-SAT, would block again |
| App states: guidance `superseded`/`retired`, claim `retracted`/`accepted` | Unchanged domain state (`props.status`), still read by app views (`recall`) and app `done_statuses` (LC-15). Participation Included | **M2 → Excluded** (A3-style derivation): changes the default view of legacy history (3 nodes). Not a domain error; it is the OD-1 trade-off and is only admissible if the operator chooses A3 |
| Gate resolution | Unchanged | — |
| Labels, comments, refs | Unchanged; refs stay inert pointers | — |

Under A2 (recommended, OD-1) legacy retired/superseded material stays in generic default lists
unless someone **appends** explicit exclusions later (local writes with ordinary new iotas,
never a migration). The operator decides whether that cost is acceptable (OD-1).

## C3. `_config` bindings (CM-11, S-CM-014)

- Binding activity stays **core open ∧ `props.active`** (ADR 0012 `0012:61-64`; K8). Legacy Close
  keeps meaning "inactive binding". It is never mapped to Excluded.
- Binding resolution **never reads participation**. Excluding the active `bind_work_3` (e.g. to
  hide it from a generic list) leaves `work` resolved to `issue`; a variant that reads
  participation unbinds `work` (model `S-CM-014`: V).
- Participation restore is never Reopen and never reactivation. Treating it as such makes 2 work
  bindings active (ambiguous) (model: V).
- Whether `_config` nodes may carry participation at all is **CD-8** (proposed: allowed, ignored
  by resolution, so hiding config clutter cannot change behaviour).

## C4. Legacy and crafted same-ID `EdgeAdd` on replay (ED-12)

Today's reader replaces a newer same-ID add wholesale and leaves the old target's incoming index
stale (E3, F1, measured S-EI-003/S-EI-004). The shipped local writer never emits one (EI-02).

| Rule | Model result (`CM-CF-003`, 54 orderings) | Disposition |
| :-- | :-- | :-- |
| Today (wholesale, stale index) | 2 distinct final states over 6 orderings; `inn(k1)` still holds the edge after the replace | V — today's F1 |
| **R-compat (proposed)** | 1 state over 24 orderings incl. a concurrent per-key `edge_set_key`; same endpoints/presence/payload as today's reader in birth-first order; index moved | S |
| R-verify-ignore (drop adds whose recomputed birth id ≠ id) | Converges, but the same journal yields `to=k1` under the future reader and `to=k2` under today's reader | V — cross-reader disagreement on legacy history (CM-07) |

Proposed R-compat:

1. A same-ID `EdgeAdd` is folded with today's **meaning**: the newest add's endpoints/type win by
   stamp, presence is set true at its stamp, and its `props` replace the payload wholesale.
2. "Wholesale" is expressed in the per-key model as a **clear stamp**: payload keys stamped below
   the newest wholesale add are hidden; keys in that add are set at its stamp. This keeps per-key
   LWW convergent with later `edge_set_key` ops.
3. The incoming index **moves** on endpoint change (F1 repair; edge D9 precondition).
4. New writers **must not** emit same-ID `EdgeAdd` (edge D6); restore and payload edits use the new
   ops. So R-compat only ever applies to legacy or crafted history.

Endpoint immutability (edge D4/ED-2) is a local-write guard. R-compat lets replayed legacy
history move endpoints because the alternative contradicts today's readers on the same bytes.
Whether to quarantine such edges instead is **CD-7**.

## C5. Additive fields policy (CM-08)

- **No proposed register is an additive field on an existing op or on `Iota`.** Participation,
  payload and restore are new op variants (lifecycle D3, edge D2).
- Reason (model `S-CM-007`, calibrated against real `pim_core`):
  - materializing a default on decode and re-hashing changes 36/36 recomputed birth ids;
  - rewriting creation iotas with a `props.participation` changes 34/34 real `pim_core` birth ids;
  - a new writer that hashes an additive op field produces id `40d8eab3…`, but today's decoder
    drops the field and recomputes `a2bb1cd4…` (PW6/F7, real decode).
- The only admissible additive-field shape is **absent-means-default and never serialized when
  absent** (`skip_serializing_if`), so legacy bytes and ids are untouched (model: 36/36 S). Even
  then, today's readers drop a *present* field silently (K3), so any additive field with meaning
  needs the version gate (C7) as well. Proposed rule: **meaningful new data travels only in new op
  variants behind the gate.**
- Output-only additive JSON keys (CLI/node JSON, e.g. a `participation` key on `node show`) are a
  separate surface; see C11.

## C6. Unknown operations (CM-10)

| Policy toward an op newer than the reader | Model (`CM-10`) | Disposition |
| :-- | :-- | :-- |
| **Refuse** (fail closed, today's behaviour) | no divergence, no write | **proposed** default |
| Ignore / skip | silent divergence: the skipping reader lists t1 (26 vs 25 default nodes); decode+re-encode ships 64/65 iotas, the op is lost | rejected |
| Preserve opaque, read-only, flagged incomplete | no silent divergence, bytes kept on re-ship, writes refused (S **by construction** in the model) | alternative, **CD-4** |

- Under the version gate (C7), a reader should never meet an unknown op inside a format it claims
  to support. A decode failure inside a supported format is therefore treated as **corruption**
  and refused.
- Today the refusal is store-wide (K2). Whether a future reader refuses **per namespace** (other
  namespaces stay readable) is **CD-3**. Namespace scoping is attractive for availability, but
  cross-namespace edges (ADR 0012 `0012:104-110`) make readiness of other namespaces depend on the
  poisoned one, so it needs its own analysis.

## C7. Version gate for the new ops (ED-13)

### Where the gate lives

Today's readers check exactly these markers (measured, K4/K6; source):

| Backend | Marker today | Checked by today's reader | Proposed use |
| :-- | :-- | :-- | :-- |
| SQLite | `meta.schema_version` = `pim_core::SCHEMA_VERSION` (1) | at `SqliteJournal::open`, **after** pragma + DDL (F4) | bump to **2** on upgrade |
| Git chunk | header `CHUNK_VERSION` = 1 (`crates/pim-git/src/lib.rs:46`, `:507`) | at replay of the namespace | write every post-upgrade chunk as **v2** |
| Git WAL commit meta | `pim-wal` / `FORMAT_VERSION` = 1 (`lib.rs:50-52`, `:284`) | at replay, `event_ids`, diverged sync | **CD-1**: bump too, or keep v1 |
| Git snapshot meta | same `FORMAT_VERSION` (`lib.rs:323`) | skipped on mismatch | bump with the format |
| `_config` settings / feature flag | none | not checked (unknown settings props are ordinary props, **inferred**) | **not a gate** for today's readers; at most operator-visible metadata |

A config flag or capability record alone cannot protect today's readers, because they never look
at it; they would meet the new op and refuse at replay anyway (K2). The gate must use a marker
that today's readers already check.

### Proposed mechanism

1. **Explicit, one-way store upgrade** (operator opt-in): it writes only the format marker
   (SQLite `schema_version = 2`; Git: subsequent chunks v2). It rewrites no iota. Downgrade is not
   offered (CD-6).
2. **Writers are gated:** a writer refuses to emit any new op on a format-1 store, before writing
   anything (model `CM-09` G3: S; ungated: V, the format-1 journal becomes unreadable to today's
   readers). The gate is enforced in core `Store::apply`, not only in the CLI, because the low-level
   native APIs (`PimStore`, `pim.Store`, facade `apply`) accept raw `Op` JSON (C11).
3. **Readers fail closed before any write:** the version is read **read-only before** any pragma,
   DDL or adoption (proposal for F4); an unversioned non-empty DB is refused, not adopted
   (proposal for F5) (model G1/G2: proposed S, today's order V).
4. **Fail closed after a replay failure:** a handle that cannot replay its journal tail refuses
   further appends (proposal for F6/PW3; model G4).
5. **Sync validates before import:** incoming chunks are checked for format/decodability against
   the local maximum **before** moving the WAL ref or writing staging refs (proposal for F6/PW4,
   F9/PW5; model G5).
6. **Snapshot fallback:** an undecodable snapshot falls back to the WAL like a version-mismatched
   one (proposal for F8).
7. **Capability negotiation for sync (proposal, unmodelled):** new versions advertise their
   maximum format and refuse to push a v2 chunk to a peer that cannot read it. Today's binaries do
   not take part, so the residual risk is **operational**: every replica must be upgraded before
   any store is upgraded (rollout ordering, T14).
8. **Decouple the envelope version (CD-2).** Because of K10, bumping `pim_core::SCHEMA_VERSION`
   for the journal would also change the CLI envelope `schema_version` and Python
   `pim.SCHEMA_VERSION`. Proposed: a separate journal-format constant; the envelope version
   changes only for envelope changes.

### What today's readers do with a gated store (measured analogues; model)

| Today's reader meets | Result | Write before refusal? |
| :-- | :-- | :-- |
| SQLite `schema_version = 2` | refused at open (measured) | plain tamper: none; renamed table / delete-mode: **yes** (F4, measured). Unfixable for shipped binaries |
| Git chunk v2 | refused at replay of that namespace; `Store::open` and pim-app refuse the store (measured) | reading writes nothing (PW7); **sync imports** the chunk first (PW4) |
| Git WAL meta v2 (if CD-1 bumps it) | refused at replay and `event_ids`; ff pull transports, diverged pull refused after staging refs (F9) | staging refs (PW5) |

So the proposed gate makes shipped readers refuse, but not always **before** a write. The
residual cases (F4 on SQLite, PW4/PW5 on Git sync) are recorded risks that only the rollout
procedure can mitigate for already-shipped binaries.

## C8. Old/new reader × writer matrix (S-CM-009)

**There is no actual future reader or writer.** "new" = the reference model; "old" = shipped pim
at `e0d3abc`. Only old/old is measured.

| Reader \ Writer | Old writer (legacy ops) | New writer, gated (store upgraded first) | New writer, ungated (new ops in a format-1 journal) |
| :-- | :-- | :-- | :-- |
| **Old reader** | **measured**: byte/id/projection identity on SQLite and Git (S-CM-001, S-CM-006); model reproduces it | **model + measured analogue**: proposed check-first open refuses with 0 writes (S); today's SQLite open order refuses **after** pragma/DDL (V, F4); Git: refused at replay, sync imports first (PW4) | **model + measured analogue**: refuses replay of the whole store **after** the write (V; S-CM-003/005; F6) |
| **New reader** | **model**: identical projection to the old reader (S) | **model**: reads new ops; P-SAT holds (t2 still blocked by excluded t1); removed edge restored with the same id (S) | **model**: reads it, but every unupgraded replica that syncs it is poisoned (V, fleet view) |
| New reader × newer writer (an op it does not know) | — | — | **model**: refuse (S), per C6 |

Follow-up obligation: T1 replaces every "model" cell with a real old-binary/new-binary run.

## C9. Reversible conflicts after migration (model)

| Conflict | Model case | Result |
| :-- | :-- | :-- |
| Node exclude/restore vs concurrent Close, equal clocks, duplicate | `CM-CF-001` (120 orderings) | 1 final state: core closed **and** Excluded; a later Reopen keeps the exclusion (G-P1); exclusion alone never releases t2 (P-SAT, S); a reader whose satisfaction reads participation releases t2 (V, LC-13) |
| Node restore vs Tombstone | `CM-CF-002` | converges; tombstone wins existence; restore ≠ undelete (V if it undeletes); local participation op on a tombstoned node rejected, replay folds it (P-MUT, G-P4) |
| Edge restore vs `EdgeRemove` (equal clock) + `edge_set_key` + edge exclusion | `CM-CF-002` | converges; LWW presence (removed), payload key kept, exclusion kept, same id |
| Edge restore vs Tombstone of its target | `CM-CF-002` | replay materializes (presence true into a tombstoned target), local restore rejected (edge D12, E7) |
| Same-ID replay vs per-key edit | `CM-CF-003` | C4 |

54 + 54 + 120 orderings plus 400 seeded legacy-history shuffles (628 folded in total).

## C10. Triggers and references (CM-12)

- Migration under C1 writes nothing and therefore fires nothing. Folding legacy and new ops fires
  0 workflow events (model `S-CM-010`; measured K7 for legacy).
- Participation, payload and restore ops dispatch no `Close`/`GateResolved` even on local apply
  (G-P3; model control: local Close 1, local participation 0).
- **Rejected:** "migrating" by re-applying history through the local-apply path fires 6 events
  (5 Close + 1 GateResolve) (model: V). Any implementation-time migration tool must go through the
  journal/fold path, never `Store::apply` of historical iotas.
- No migration, fold, rebuild or sync step dereferences an `ExternalRef` (ADR 0013). Measured for
  the path ref (K7); network non-access is **inferred**; the model has no dereference primitive.

## C11. Binding, API and schema migration surfaces (CM-05, CM-06, CM-13)

Nothing below was modified. Each row is what an implementation plan would need.

| Surface | Today (source / measured) | Needed under the proposed contracts | Compatibility rule |
| :-- | :-- | :-- | :-- |
| CLI `--json` envelope | `{schema_version:1, ok, data}` (`crates/pim-app/src/envelope.rs:1-4`, measured S-CM-011) | Unchanged shape | Additive `data` keys do not bump the envelope; decouple from the journal version (CD-2) |
| Node JSON (`node show/list`) | keys `created_at, edges_out, effective_status, id, kind, ns, props, status, tombstoned` (measured S-CM-011) | Add `participation` (`included`/`excluded`), and on edges `participation` (+ presence for history views) | Additive keys only; `status`/`effective_status` keep their meaning (OD-5) |
| CLI verbs | `node list`, `ready`, `edge list`, `show` | `exclude`/`restore` (node, edge), `edge update`/`edge restore`, `--all` (P-CAND/P-LIST), `edge list --history` (P-HIST) | Default list/ready semantics change only for stores that contain exclusions; a legacy store renders identically (C1) |
| Node native facade `Pim::query` | filters **core** `status` and hides tombstoned (`crates/pim-node/src/facade.rs:118`, `:140-143`); differs from shared `--status` (effective) (measured S-LC-024) | A participation filter; a decision whether the default applies P-LIST | **CD-9**: keep today's default (all live) for the facade until a facade major version; opt-in `participation` key |
| Node facade `parse_mutation` | fills zero placeholders for `edge_add`/`ref_add` `id` and `from` only (`facade.rs:172-186`) | New edge ops carry a **real** existing `EdgeId`; must not be zero-filled | Gate applies to low-level apply (C7.2) |
| Legacy `PimStore` (Node), `pim.Store` (Python) low-level ops | accept raw `Op` JSON (ADR 0012 `0012:294-302`; `crates/pim-node/src/lib.rs:18-40`) | Gain new variants automatically when `Op` changes | Must hit the core gate; otherwise a low-level caller can poison a format-1 store |
| Python generated schema `crates/pim-py/schema/pim-model.schema.json` | `$defs`: Node, Edge, ids, Comment, ExternalRef, Stamp (no `Op`/`Iota`); Node has no participation | Regenerate (`crates/pim-py/scripts/gen_models.py`); add participation (and per-key payload/presence if exposed) | `tests/test_roundtrip.py::test_schema_is_current` will fail until regenerated (source, gen_models.py:16-17) |
| Pydantic models `crates/pim-py/python/pim/models.py` | `Node`/`Edge` use default `extra` (ignore): `ConfigDict(populate_by_name=True)` (`models.py:147-149`, `:204-206`) | New fields in the model | Old Python clients **silently ignore** new keys (inferred from pydantic defaults): safe for reading, lossy for round-trips — same shape as K3 |
| `pim.SCHEMA_VERSION` (Python) | = `pim_core::SCHEMA_VERSION` (`crates/pim-py/src/lib.rs:307`) | Follows CD-2 | Do not bump for journal-only changes |
| AppSpec | `deny_unknown_fields` (`crates/pim-core/src/appspec.rs:344-345`) | **None under A2.** Under A3 (OD-1) a derivation table: today's readers would reject the spec (inferred, unprobed) | Probe before choosing A3 (T12) |

## C12. Replay validation and stricter specs (CM-14)

- Replay stays **total** under the future reader (G-P4, edge D8). A journal written under an older
  or looser spec, or containing participation ops on now-tombstoned targets, folds without
  rejection (measured K9 for legacy; model `CM-CF-002`).
- Validation stays a local-write concern. A future "audit" verb may *report* states local writes
  would reject; it must not refuse replay.

## C13. Follow-up test obligations for the implementation plan

| # | Obligation | Replaces |
| :-- | :-- | :-- |
| T1 | Real old-binary × new-binary matrix on SQLite and Git, incl. sync both ways, using the frozen fixtures | every "model" cell of C8 |
| T2 | New reader over `fixtures/legacy/{ops.json, legacy.db, legacy-git.tar.gz}`: projection == `projection.json`, 64/64 bytes, 36/36 ids, 0 writes | model `S-CM-001+CM-07` |
| T3 | F4: a format-2 DB opened by the gated reader leaves the file byte-identical (all `S-CM-002` tamper variants) | model G1 |
| T4 | F5: unversioned non-empty DB refused | model G2 |
| T5 | F6: apply after an observed replay failure refused; sync refuses undecodable/newer chunks before moving refs or writing staging refs (F9) | model G4/G5 |
| T6 | F8: undecodable snapshot falls back to the WAL | — |
| T7 | ED-12 R-compat on real replay, incl. index check after every permutation (F1 repaired) | model `CM-CF-003` |
| T8 | No new field on any existing op; schema diff of `Op`/`Iota` serialization is variant-additive only | model `S-CM-007` |
| T9 | Upgrade, migration, rebuild and sync dispatch 0 triggers and 0 dereferences (with a network monitor for URL refs) | model `S-CM-010` |
| T10 | Binding-parity recipe (Issue 5.2) re-run with the new fields; Python round-trip; Node facade `query`/`parse_mutation` with new ops | C11 |
| T11 | CLI JSON consumers (incl. the shipped `skills/` pim skill) tolerate the additive keys | C11 |
| T12 | If OD-1 = A3: today's reader against an AppSpec with a derivation table | C11 AppSpec row |
| T13 | Gate enforced in core `Store::apply` for every surface (CLI, facade, `PimStore`, `pim.Store`) | C7.2 |
| T14 | Mixed-version fleet rollout procedure (upgrade all replicas, then the store) exercised end to end | C7.7 |

## Decision questions (this contract)

| ID | Question | Proposed default |
| :-- | :-- | :-- |
| CD-1 | Git marker: chunk v2 only, or also WAL meta / snapshot `FORMAT_VERSION`? (meta v2 makes today's diverged sync write staging refs, F9) | chunk v2 + snapshot version; WAL meta per F9 fix |
| CD-2 | Decouple the journal format version from the envelope `SCHEMA_VERSION` (K10) | Decouple |
| CD-3 | Refusal scope for an undecodable namespace: store-wide (today) or per namespace | Store-wide until cross-namespace readiness is analysed |
| CD-4 | Offer preserve-opaque read-only mode as an alternative to refusal | Not by default |
| CD-5 | Capability negotiation mechanism for sync | Advertised max format; refuse to send newer chunks |
| CD-6 | Downgrade path after upgrade | None (one-way) |
| CD-7 | ED-12: R-compat (proposed) vs quarantine of endpoint-changing legacy replays | R-compat |
| CD-8 | May `_config` nodes carry participation? | Allowed, ignored by resolution |
| CD-9 | Node facade `query` default under P-LIST | Keep today's default; opt-in filter |

Lifecycle OD-1 (A2 vs A3), OD-8 (legacy mapping; answered here as a proposal) and edge ED-12/ED-13
(answered here as proposals: C4, C7) remain operator decisions.

## Requirement traceability (every CM requirement)

| CM | Class | Clause | Evidence or decision |
| :-- | :-- | :-- | :-- |
| CM-01 | baseline | C7 (marker table), C7.3 | S-CM-002 (measured: refused at open); F4 counterexample to "before any write"; model `CM-09` G1 |
| CM-02 | baseline | C6 | S-CM-003, S-CM-005 (measured); `CAL-001` real decode refuses all 4 proposed ops (model calibration) |
| CM-03 | baseline | C7 (marker table), C7.6 | S-CM-004 (measured); F8 recorded; CD-1 |
| CM-04 | baseline | C7.5, C7.7 | S-CM-005 (measured: opaque transport, PW4); model `CM-09` G5; CD-5 |
| CM-05 | baseline | C11 (envelope, node JSON) | S-CM-011 (measured); CD-2 (K10 source) |
| CM-06 | baseline | C11 (facade, legacy native, Python models) | S-LC-024 (measured, baseline); source rows in C11; S-CM-012 recipe deferred to Issue 5.2 |
| CM-07 | candidate-invariant | C1, C4 | S-CM-001, S-CM-006 (measured); model `S-CM-001+CM-07[future-reader]`, `CM-CF-003`; T1, T2 |
| CM-08 | candidate-invariant | C5 | model `S-CM-007` (calibrated with real pim_core); PW6 (measured) |
| CM-09 | candidate-invariant | C7.3–C7.5 | S-CM-002, S-CM-003, S-CM-005 (measured: does **not** hold today, F4/F6/F9); model `CM-09` G1–G5; T3–T5 |
| CM-10 | decision-question | C6 | Proposed: refuse; model `CM-10` (ignore V); CD-3, CD-4 |
| CM-11 | decision-question | C2, C3 | Proposed mapping: none (read-time defaults); model `S-CM-008`, `S-CM-014`; measured S-CM-014; OD-1, OD-8, CD-8 |
| CM-12 | candidate-invariant | C10 | S-CM-006+S-CM-010 (measured); model `S-CM-010`; T9 |
| CM-13 | decision-question | C11 | Source analysis; CD-2, CD-9; T10, T11, T13; recipe in Issue 5.2 |
| CM-14 | baseline | C12 | S-CM-013 (measured); model `CM-CF-002` (G-P4) |

**Coverage (measured by script, 2026-10-25):** `CM ids in grounding: 14; in table: 14; missing: []; extra: []`.

```sh
# from the plan bundle
python3 - <<'EOF'
import re
g=set(re.findall(r'^\| (CM-\d{2}) \|', open('design/grounding.md').read(), re.M))
t=open('design/compatibility.md').read().split('\n## Requirement traceability')[1].split('\n## Scenario dispositions')[0]
rows=re.findall(r'^\| (CM-\d{2}) \| [^|]+\| ([^|]+)\| ([^|]+)\|', t, re.M)
ids=[r[0] for r in rows]
assert len(ids)==len(set(ids)) and all(r[1].strip() and r[2].strip() for r in rows)
print(f"CM ids in grounding: {len(g)}; in table: {len(ids)}; missing: {sorted(g-set(ids))}; extra: {sorted(set(ids)-g)}")
assert set(ids)==g
EOF
```

## Scenario dispositions (every S-CM scenario)

Dispositions: **covered** (evidence exists and this contract states the outcome),
**covered-with-decision** (evidence exists; the outcome depends on a CD/OD/ED decision),
**deferred** (assigned to a later plan issue, with reason).

| Scenario | Disposition | Layer | Outcome / reason |
| :-- | :-- | :-- | :-- |
| S-CM-001 | covered | real + model | Legacy bytes/ids frozen and identical under today's reader (measured) and the future reader (model); C1 |
| S-CM-002 | covered-with-decision | real + model | Refused at open today but after writes (F4); proposed check-first (C7.3); CD-2 |
| S-CM-003 | covered | real + model | Unknown op refused store-wide (measured); policy refuse (C6); fields: C5 |
| S-CM-004 | covered-with-decision | real | Git markers as measured; marker choice CD-1; F8 proposal C7.6 |
| S-CM-005 | covered-with-decision | real + model | Sync imports before refusal (measured); validate-before-import (C7.5); CD-5 |
| S-CM-006 | covered | real + model | 7 real projections equal (measured); 400 model shuffles converge |
| S-CM-007 | covered | model | Additive defaults change ids unless absent-and-unserialized; new data only in new ops (C5) |
| S-CM-008 | covered | model + doc | Close never mapped; tombstone, removal, app states unchanged; M1–M6 rejected (C2) |
| S-CM-009 | covered | model + doc | Matrix C8; old/old measured, the rest model; no future client exists; T1 |
| S-CM-010 | covered | real + model | 0 triggers/derefs; local-apply migration rejected (C10) |
| S-CM-011 | covered | real + doc | Envelope/node JSON frozen (measured); additive keys only (C11) |
| S-CM-012 | deferred | real (Issue 5.2) | Binding-parity recipe runs in Issue 5.2; surface analysis in C11; facade status filter measured in S-LC-024 |
| S-CM-013 | covered | real + model | Replay stays total (C12) |
| S-CM-014 | covered-with-decision | real + model | Close = inactive binding preserved; resolution ignores participation (C3); CD-8 |

**Count (measured by script, 2026-10-25):** `14 Counter({'covered': 9, 'covered-with-decision': 4, 'deferred': 1})`.

```sh
# from the plan bundle
python3 - <<'EOF'
import re
from collections import Counter
m=set(re.findall(r'S-CM-\d{3}', open('design/scenario-matrix.md').read()))
t=open('design/compatibility.md').read().split('\n## Scenario dispositions')[1]
rows=re.findall(r'^\| (S-CM-\d{3}) \| (covered-with-decision|covered|deferred) \|', t, re.M)
ids=[r[0] for r in rows]
assert len(ids)==len(set(ids)) and set(ids)==m, (m-set(ids), set(ids)-m)
print(len(m), Counter(r[1] for r in rows))
EOF
```

## Limitations

- **Model, not product.** The future reader is a reference fold over JSON iotas. It is calibrated
  against the frozen real projection, real `pim_core` birth hashing and the real `Op` decoder
  (`CAL-001`), but it is not pim. No cell marked "model" is evidence about a future binary.
- The version-gate model (`CM-09`) is a small state machine of the open/apply/sync paths shaped by
  the measured F4–F9 behaviour. It shows the proposed *ordering* refuses before writes; it does not
  show any implementation does.
- The preserve-opaque alternative (`CM-10`) holds by construction in the model.
- Capability negotiation (C7.7), per-namespace refusal (CD-3) and A3's AppSpec impact (T12) are
  not modelled.
- The model's readiness implements the dependency, parent, blocker and children roles of the
  shipped specs and matches the frozen real readiness for `work` and `prov`. The fixtures contain
  no `waits-for` (children) edge, so that role is implemented but not calibrated.
- The model does not exercise edge-op namespace binding (edge D10); `edge_models` covers it.
