//! Physical schema.
//!
//! Two schemas live here:
//!
//! * the **scaffold** (`PimStoreMeta` only, schema version `0`) written by
//!   [`crate::Engine`] for native construction evidence. A scaffold store is
//!   NOT an admissible PIM store and [`crate::LadybugStore::open`] refuses it;
//! * the **product store schema** ([`STORE_SCHEMA_VERSION`]) written by
//!   [`crate::LadybugStore`]. It is generic: PIM node kinds, edge types,
//!   labels, property names and values are data, never tables or columns,
//!   so open app-defined kinds and properties need no DDL.
//!
//! # Product tables (schema version 1)
//!
//! All primary keys are PIM-owned stable identities. Native internal node /
//! relationship ids are never exported or used for identity. Composite
//! keys are the compact JSON array of their parts (unambiguous for any
//! string content), e.g. a property key is `["<node hex>","<field>"]`.
//!
//! Authority (the journal) and admission metadata:
//!
//! | table | primary key | contents |
//! |---|---|---|
//! | `PimStoreMeta` | `key` | format, schema version, physical `store_uuid`, native library source / crate / storage version |
//! | `PimNamespace` | `name` | per-namespace clock: highest committed lamport and event count |
//! | `PimEvent` | `key` = `[ns, lamport, replica]` | one ORIGINAL iota: `payload` is its exact canonical JSON (all fields incl. `at`, sorted keys); `ns`, `lamport` (UINT64, never narrowed), `replica`, `at`, `target`, `op` tag are indexed copies for queries; `commit_seq`/`ord` record which commit wrote it, in issue order |
//! | `PimCommit` | `seq` | one committed native transaction: kind (`command`/`import`/`rebuild`), request id, event count, published lamport, namespaces (first-write order), commit time |
//! | `PimRequest` | `id` | client mutation-batch receipt: payload `digest`, `commit_seq` and the committed `outcome` JSON |
//!
//! Event identity follows the existing journal rule (`(ns, lamport,
//! replica)` is unique). An identical event at an occupied key is an exact
//! duplicate (idempotent import); a *different* event at an occupied key is
//! refused as a conflict, never silently deduplicated.
//!
//! Rebuildable graph state (every row is derivable from `PimEvent` by the
//! Rust reducer [`pim_core::reduce`]; together they persist the complete
//! [`pim_core::NodeRecord`] — visible node AND hidden merge state):
//!
//! | table | primary key | contents |
//! |---|---|---|
//! | `PimNode` | `id` (hex) | `has_record` (false = adjacency anchor only), `ns`, `kind`, `status`, `created_*` (winning create stamp; NULL = skeleton, not visible), `created_at`, `closed_at`, `updated_at` (greatest event time folded into the node), `close_reason`, `tombstoned` (node tombstone), `status_*` (status winning stamp) |
//! | `PimProp` | `[node, field]` | `value` (canonical JSON text of the exact `serde_json::Value`; NULL = no value) and the per-field winning stamp |
//! | `PimLabel` | `[node, label]` | label membership: winning stamp and `live` (false = removed / membership tombstone) |
//! | `PimEdge` | `[owner, edge id]` | explicit PIM edge id, `from`/`to`/`type`/`props` (JSON), winning stamp, `live` (false = edge tombstone; kept as merge state). Distinct parallel assertions with identical endpoints and type are distinct rows |
//! | `PimRef` | `[node, ref id]` | external reference (`kind` JSON, `target`, `role`), winning stamp, `live` |
//! | `PimComment` | `[node, lamport, replica]` | comment stamp, `at`, `by`, `body` (dedup by stamp) |
//! | `PimGate` | `[node, lamport, replica]` | gate resolution stamp and resolver |
//!
//! Relationship tables (native adjacency; derived, never identity):
//! `HasProp`, `HasLabel`, `HasEdge`, `HasRef`, `HasComment`, `HasGate`
//! (`PimNode` → child row) and `EdgeTo` (`PimEdge` → target `PimNode`). An
//! edge's target that has no record yet gets an anchor `PimNode` row
//! (`has_record = false`) so incoming adjacency works for any target.
//!
//! Indexes: LadybugDB maintains a primary-key hash index on every node
//! table and CSR adjacency on every relationship table. Point lookups are
//! by primary key; outgoing edges, labels, props, refs, comments and gates
//! are adjacency from the node's primary key; **incoming** adjacency is
//! `EdgeTo` reversed from the target's primary key. Status, tombstones and
//! provenance (`by`, comments, refs) are columns reached from the node.
//! Namespace scans filter `PimNode.ns` and order by the primary key.
//!
//! Cross-namespace constraints: node ids are global (content hashes); a
//! node's namespace is a column. Write-time admission (Rust,
//! [`pim_core::admit`]) refuses mutations of a node through another
//! namespace; edges may point to nodes in other namespaces, exactly as in
//! the reference projection. Imported/replayed history is never re-admitted.

/// Format name recorded in every pim-ladybug store (metadata + envelope).
pub const FORMAT_NAME: &str = "pim-ladybug";

/// Scaffold schema version. `0` marks a pre-product scaffold that admission
/// refuses as a current PIM store.
pub const SCAFFOLD_SCHEMA_VERSION: u32 = 0;

/// Current product store schema version. Admission accepts exactly this
/// version; older and newer versions are refused unchanged (no automatic
/// migration).
pub const STORE_SCHEMA_VERSION: u32 = 2;

/// Metadata table name.
pub const META_TABLE: &str = "PimStoreMeta";

/// DDL for the scaffold.
pub const SCAFFOLD_DDL: &[&str] =
    &["CREATE NODE TABLE PimStoreMeta(key STRING, value STRING, PRIMARY KEY(key))"];

/// DDL for the product store schema, in creation order.
pub const STORE_DDL: &[&str] = &[
    "CREATE NODE TABLE PimStoreMeta(key STRING, value STRING, PRIMARY KEY(key))",
    "CREATE NODE TABLE PimNamespace(name STRING, max_lamport UINT64, events UINT64, PRIMARY KEY(name))",
    "CREATE NODE TABLE PimEvent(key STRING, ns STRING, lamport UINT64, replica STRING, at INT64, \
     target STRING, op STRING, payload STRING, commit_seq UINT64, ord UINT64, PRIMARY KEY(key))",
    "CREATE NODE TABLE PimCommit(seq UINT64, kind STRING, request_id STRING, events UINT64, \
     lamport UINT64, namespaces STRING, committed_at INT64, PRIMARY KEY(seq))",
    "CREATE NODE TABLE PimRequest(id STRING, digest STRING, commit_seq UINT64, outcome STRING, \
     PRIMARY KEY(id))",
    "CREATE NODE TABLE PimNode(id STRING, has_record BOOL, ns STRING, kind STRING, status STRING, \
     created_lamport UINT64, created_replica STRING, created_at INT64, closed_at INT64, \
     updated_at INT64, close_reason STRING, tombstoned BOOL, status_lamport UINT64, status_replica STRING, \
     PRIMARY KEY(id))",
    "CREATE NODE TABLE PimProp(key STRING, field STRING, value STRING, lamport UINT64, \
     replica STRING, PRIMARY KEY(key))",
    "CREATE NODE TABLE PimLabel(key STRING, label STRING, lamport UINT64, replica STRING, \
     live BOOL, PRIMARY KEY(key))",
    "CREATE NODE TABLE PimEdge(key STRING, id STRING, owner STRING, from_id STRING, to_id STRING, \
     type STRING, props STRING, lamport UINT64, replica STRING, live BOOL, PRIMARY KEY(key))",
    "CREATE NODE TABLE PimRef(key STRING, id STRING, kind STRING, target STRING, role STRING, \
     lamport UINT64, replica STRING, live BOOL, PRIMARY KEY(key))",
    "CREATE NODE TABLE PimComment(key STRING, lamport UINT64, replica STRING, at INT64, \
     by STRING, body STRING, PRIMARY KEY(key))",
    "CREATE NODE TABLE PimGate(key STRING, lamport UINT64, replica STRING, by STRING, \
     PRIMARY KEY(key))",
    "CREATE REL TABLE HasProp(FROM PimNode TO PimProp)",
    "CREATE REL TABLE HasLabel(FROM PimNode TO PimLabel)",
    "CREATE REL TABLE HasEdge(FROM PimNode TO PimEdge)",
    "CREATE REL TABLE EdgeTo(FROM PimEdge TO PimNode)",
    "CREATE REL TABLE HasRef(FROM PimNode TO PimRef)",
    "CREATE REL TABLE HasComment(FROM PimNode TO PimComment)",
    "CREATE REL TABLE HasGate(FROM PimNode TO PimGate)",
];

/// Format name recorded in the **materialized** native store of a
/// journal-authority store (metadata). Distinct from [`FORMAT_NAME`], which
/// the retired native-authoritative store format recorded and which a
/// process-local memory store still records, so the two can never be
/// mistaken for one another, even if an envelope is edited.
pub const MATERIALIZED_FORMAT_NAME: &str = "pim-ladybug-materialized";

/// Extra DDL of a materialized native store (after [`STORE_DDL`]):
/// `PimApplied` records every journal command applied natively, keyed by
/// its journal sequence. Together with the `applied_*` metadata keys it is
/// the applied-head receipt, written in the same native transaction as the
/// graph rows, derived events, clocks and request index of the command.
pub const MATERIALIZED_DDL: &[&str] = &[
    "CREATE NODE TABLE PimApplied(seq UINT64, head STRING, command_id STRING, kind STRING, \
     request_key STRING, events UINT64, lamport UINT64, PRIMARY KEY(seq))",
];

/// Graph (rebuildable) node tables, children first: the order a verified
/// rebuild clears them in.
pub const GRAPH_TABLES: &[&str] = &[
    "PimProp",
    "PimLabel",
    "PimEdge",
    "PimRef",
    "PimComment",
    "PimGate",
    "PimNode",
];

/// Metadata keys.
pub mod keys {
    pub const FORMAT: &str = "format";
    pub const SCHEMA_VERSION: &str = "schema_version";
    pub const STORE_UUID: &str = "store_uuid";
    pub const NATIVE_LIBRARY_SOURCE: &str = "native_library_source";
    pub const NATIVE_CRATE_VERSION: &str = "native_crate_version";
    pub const NATIVE_STORAGE_VERSION: &str = "native_storage_version";
    /// Materialized stores: `journal`.
    pub const AUTHORITY: &str = "authority";
    /// Materialized stores: the command journal's UUID.
    pub const JOURNAL_ID: &str = "journal_id";
    /// Materialized stores: the journal's store identity.
    pub const JOURNAL_STORE_ID: &str = "journal_store_id";
    /// Materialized stores: materializer schema of the native rows.
    pub const MATERIALIZER_SCHEMA: &str = "materializer_schema";
    /// Applied-head receipt: journal sequence of the last applied command.
    pub const APPLIED_SEQUENCE: &str = "applied_sequence";
    /// Applied-head receipt: root id of the last applied command.
    pub const APPLIED_HEAD: &str = "applied_head";
    /// Applied-head receipt: store-wide lamport after the applied command
    /// (includes clock-only advances not visible in event maxima).
    pub const APPLIED_LAMPORT: &str = "applied_lamport";
}
