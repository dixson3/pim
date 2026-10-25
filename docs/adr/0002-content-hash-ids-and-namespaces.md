# ADR 0002: Content-hash node ids, a display prefix for humans, and a namespace on every iota

**Status:** accepted
**Date:** 2026-10-20
**Plan:** plan-001-james-dixson-c3af0a (Issue 1.3)

## Context

Three identity questions had to be settled before the backends could be built:

1. **How is a node identified?** ybeads uses `<prefix>-<short>` with one prefix per database;
   git-work uses the SHA-256 of the node's first op, stored in full and displayed as a
   shortest-unique prefix; grite uses random 16-byte ids for issues and actors. The two
   candidates were a registry-allocated prefix id and a content hash of the create operation.
2. **Does the git backend's event id conflict with the node id?** exp-002 recommends borrowing
   grite's wire format verbatim, and grite keys each appended chunk by a BLAKE2b-256 of a
   canonical CBOR preimage. That is a second hash algorithm over a second object. The plan
   required this ADR to say why the two are not unified.
3. **How is tenancy expressed?** pim must support a central store serving many projects. Neither
   git-work ("Not a multi-tenant database") nor ybeads (one prefix per store) nor grite
   (per-project only, `find_git_dir()` first) addresses it.

The counter-argument on record: git-work's own earlier git-bug comparison argued *against*
hash ids on typeability grounds, then the project reversed to hash ids when its file-based ids
proved fragile. The reversal was taken as evidence that the typeability concern is real but is
solved at the display layer, not the identity layer.

## Decision

### (a) Node id = sha256 of the create iota; chunk id = BLAKE2b-256 of the grite preimage. They are different ids of different things and are not unified.

- **`NodeId`** (and likewise `EdgeId`, `RefId`) is the sha256 of the *canonical JSON* of the
  iota that creates the entity, with the id under derivation zeroed (`target` for `Create`,
  `edge.id` for `EdgeAdd`, `ref.id` for `RefAdd`) and the wall-clock `at` field **excluded**.
  Canonical JSON = recursively sorted keys, no whitespace, `serde_json` default escaping. The
  `"op"` tag inside the operation keeps the three id kinds from colliding, and `(lamport,
  replica)` being unique per journal means two creates never share an id. This is implemented
  in `Iota::content_id` / `derived_node_id` (`crates/pim-core/src/model.rs`).
- **Event/chunk id** in the git backend (Issue 2.2) is the BLAKE2b-256 of the grite canonical
  CBOR preimage of an *appended chunk* — a batch of iotas written as one commit on
  `refs/pim/<ns>/wal`. It identifies a unit of replication, not a node.
- **Why two hashes, two objects:**
  - They name different things. A node id must be stable for the lifetime of the node and is
    quoted by humans, formulas and edges. A chunk id names one append and exists so that
    push-rebase can diff local and remote chunk sets by id and re-append only the missing
    ones. A node has exactly one create iota but can appear in many chunks; a chunk can carry
    many nodes' iotas. Neither can be derived from the other.
  - They live in different layers. `NodeId` is core (backend-agnostic, defined over the
    pim JSON wire form, used identically by the sqlite backend). The chunk id is a property of
    the git backend's on-disk format and exists to stay byte-compatible with grite's tooling
    (`grite db verify`, `grite rebuild`) for verification. Changing grite's hash to sha256 would
    forfeit that compatibility; changing pim's node id to BLAKE2b-over-CBOR would couple the
    core to one backend's serialization.
  - Hash algorithm choice follows the object: sha256 is what git-work measured and what the
    sqlite backend can compute without a CBOR dependency; BLAKE2b is what grite's format
    specifies. Both are collision-resistant at 256 bits; the difference is interoperability,
    not strength.
- The sqlite backend has no chunk id. Its journal rows are keyed by `(ns, lamport, replica)`;
  `(ns, target)` is a **non-unique index**, not a node-id primary key. SQLite replication is
  not implemented; this row layout describes persistence, not a replication protocol.

### (b) The short human id is a display prefix of the node id, not a third scheme.

- `NodeId::short()` returns the first 12 lowercase hex characters (`SHORT_HEX_LEN = 12`,
  48 bits). The full 64-hex id is what is stored, serialized and hashed over; `Display` prints
  the full hex, `Debug` prints the short form.
- **Collision-extension rule:** when a CLI or binding renders ids for humans it prints the
  12-hex prefix; if two live nodes in the same namespace share a 12-hex prefix the renderer
  extends *both* to the shortest length that disambiguates them. Resolution of a user-typed id
  accepts a 12–64-character hexadecimal id/prefix that uniquely identifies a live node in
  the namespace. Invalid length/text or ambiguity returns `invalid_args`; a valid prefix
  with no match returns `not_found`. Here **live means not tombstoned**, including closed
  and app-inactive nodes; filtering a list does not change its collision set. Tombstones
  render and resolve by full id for inspection. This matches git-work's
  "shortest-unique-prefix display" and git's own abbreviation behaviour.
- beads-style human ids (`bd-xxxx`, `<proto>.<step>`) are **not** a third identity. A
  formula's `id_mapping` (Issue 4.x) maps step names to `NodeId`s at pour time; the step name
  is a label on the node, not an alternative key.

### (c) `namespace` is on every iota and is the multi-tenant dimension.

- `Iota.ns: Namespace` is mandatory; default `"local"` for a project-local store.
- Journals and projections are partitioned by namespace: `Journal::append(ns, ..)`,
  `Journal::replay(ns)`, `Journal::namespaces()`, `Store::nodes(ns)`. The
  `namespaces_partition_nodes` test asserts the partition.
- `ns` is part of the hashed canonical form, so the same create replayed into two namespaces
  yields two distinct `NodeId`s. The original cross-namespace-edge prohibition is
  **superseded by [ADR 0012](0012-cli-surface-and-journal-bindings.md)**: the source must
  belong to the write namespace, but the destination may be in another namespace visible
  in the store's projection. The source spec validates the edge type, both endpoint kinds
  and required edge props; the destination namespace's own spec is not consulted.
- Backend mapping: sqlite carries a `namespace` column on every table; the git backend uses a
  per-namespace ref prefix `refs/pim/<ns>/{wal,snapshots}` in one (possibly bare) repository.
  Isolation is enforced by `SqliteTenant` / `TenantJournal`: a tenant-scoped handle cannot
  read or append another tenant's namespace (ADR 0006). Cross-namespace edges on an
  unrestricted store do not bypass those handle boundaries.
- This is **new ground**. No reviewed note or codebase models a tenant dimension; the design
  is uncorroborated by prior art and Issue 2.3's isolation test is its first measurement.

## Audit clarification (2026-10-25)

The namespace wording is reconciled with ADR 0012, not a new tenancy decision. Evidence:
`crates/pim-core/src/store.rs` (`validate`, `validate_appspec`),
`crates/pim-core/src/appspec.rs` (`check_edge_add`), and `crates/pim-sqlite/src/lib.rs`
(`SCHEMA_SQL`, composite primary key and target index). The hash and minimum-length /
collision-extension decisions are unchanged; short-id implementation details are clarified
above. The original prior-art evidence below remains historical.

The accepted short-node-id contract is now implemented in `pim-app::store::find_node` and
`NodeIds`, shared by the human renderers. Full machine IDs and core `NodeId::short()` remain
unchanged. Formula attachment preserves cross-namespace full-ID targets; abbreviated targets
resolve within the selected namespace. The deterministic collision fixtures below exercise
this without brute-forcing hashes.

## Consequences

- No prefix registry is needed for a central store; two replicas or two tenants creating
  nodes concurrently cannot collide (exp-001: "dedup-safe across replicas and tenants").
- Node identity is independent of wall-clock time and of the backend, so the same iota stream
  produces the same ids in sqlite and git (a precondition for ADR 0001's rebuild-equivalence
  test).
- Humans type 12 hex characters by default. This is longer than `bd-a1b2` but is
  deterministic; the collision-extension rule keeps it unambiguous as stores grow.
- The git backend carries two hash algorithms (`sha2` in core, `blake2` in `pim-git`). That
  is a dependency cost accepted for grite compatibility; if Issue 2.2 abandons grite
  compatibility this ADR should be revisited.
- Every ID-bearing API (CLI `--json`, napi, pyo3) returns the full hex and may *also* return
  the short form; it must never return only the short form in machine output.
- Open risk R3 (plan): per-namespace refs in a bare repo have no prior art. The fallback shape
  is central sqlite with a namespace column.

## Evidence

| Claim | Source | Quote |
| :-- | :-- | :-- |
| Short-node-id contract implemented (2026-10-25) | [short_node_ids.rs](../../crates/pim-app/tests/short_node_ids.rs); `cargo test --workspace` | Nine deterministic tests cover minimum length, ambiguity, namespace collision sets, filtered output, tombstones, full JSON IDs, and formula attachment; workspace run passed (297 tests, one benchmark ignored). |
| git-work's id scheme | [exp-001 §1 ID scheme row](../plans/plan-001-james-dixson-c3af0a/findings/exp-001-prior-art-synthesis.md) line 30 | "**SHA-256 of first op**, full hash stored, shortest-unique-prefix display — GUARDRAIL.md:32" |
| ybeads' id scheme | [exp-001 §1 ID scheme row](../plans/plan-001-james-dixson-c3af0a/findings/exp-001-prior-art-synthesis.md) line 30 | "`<prefix>-<short>`, collision-free, human-quotable — SPEC.md:246-250" |
| Recommendation and the counter-argument considered | [exp-001 §2 ID scheme](../plans/plan-001-james-dixson-c3af0a/findings/exp-001-prior-art-synthesis.md) line 38 | "git-work's own earlier analysis argued against hash IDs for typeability (**measured** git-bug-comparison.md:67-69), then reversed when files vanished. **Recommend content-hash of the create iota** (dedup-safe across replicas and tenants, no prefix registry for the central store) with display abbreviation; a `namespace` field carries the human prefix. Inferred; corroborated by GUARDRAIL.md:32 reasoning." |
| grite's chunk/event id and random entity ids | [exp-002 §A object layout](../plans/plan-001-james-dixson-c3af0a/findings/exp-002-beads-grite-source.md) line 23 | "Chunk = `GRITECNK` header + canonical CBOR array of events (`docs/git-wal.md`). Event key = `event_id` = BLAKE2b-256 of a canonical CBOR preimage; issue/actor ids are random 16 bytes." |
| Why the chunk id exists (push-rebase by id diff) | [exp-002 §A concurrency](../plans/plan-001-james-dixson-c3af0a/findings/exp-002-beads-grite-source.md) line 25 | "On non-fast-forward push, `push_with_rebase` (`sync.rs:205-270`) reads local events, pulls (ref now = remote head), diffs by `event_id`, re-appends the unique events on top, pushes again. History is never rewritten" |
| Borrow the content-addressed chunk id verbatim | [exp-002 §E](../plans/plan-001-james-dixson-c3af0a/findings/exp-002-beads-grite-source.md) line 82 | "Content-addressed event id over canonical CBOR — borrow verbatim — dedupe-by-id is what makes grite's rebase trivial" |
| Keep grite wire format for tooling verification | [exp-002 Recommendations](../plans/plan-001-james-dixson-c3af0a/findings/exp-002-beads-grite-source.md) line 110 | "Adopt grite's wire format (CBOR chunk, BLAKE2b event id, `meta.json`) verbatim so the git backend is portable to grite's tooling for verification." |
| Short human ids are a usability concern, handled as display | [exp-002 §E](../plans/plan-001-james-dixson-c3af0a/findings/exp-002-beads-grite-source.md) line 88 | "beads' short human ids (`bd-xxxx`, `<proto>.<step>`) are better for agents to type; use both" — *interpreted here as: full hash is identity, short form is display.* |
| Multi-tenant is new ground | [exp-001 §2 multi-tenant](../plans/plan-001-james-dixson-c3af0a/findings/exp-001-prior-art-synthesis.md) line 41 | "git-work explicitly 'not a multi-tenant database' (GUARDRAIL.md:107); ybeads one prefix per store. Neither addressed the central store; **this is new ground** — `namespace` must be on every iota, and the git-object backend needs ref-namespace per tenant. Uncorroborated." |
| grite is per-project only | [exp-002 §A multi-repo](../plans/plan-001-james-dixson-c3af0a/findings/exp-002-beads-grite-source.md) line 26 | "none. `Context::resolve` always calls `find_git_dir()` first … `GRITE_HOME`/`--data-dir` only relocate the *actor cache*, not the WAL. Per-project only." |
| Per-namespace ref prefix is inferred | [exp-002 Implications](../plans/plan-001-james-dixson-c3af0a/findings/exp-002-beads-grite-source.md) line 103 | *inferred* "a per-project ref namespace `refs/pim/<project>/wal` in a central bare repo would reuse the same code; uncorroborated." |
| Implemented hashing rule | `crates/pim-core/src/model.rs` (`Iota` docs, `content_id`), `crates/pim-core/src/ids.rs` (`SHORT_HEX_LEN = 12`, `short()`) | "the iota is converted to JSON with the `at` field **excluded** … the id being derived is replaced by the all-zero id … object keys are sorted (recursively), there is no whitespace"; tests `canonical_form_is_sorted_and_excludes_at`, `node_id_ignores_target_but_depends_on_content`, `namespaces_partition_nodes`. |
