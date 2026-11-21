//! Historical SQLite journal (formerly the `pim-sqlite` crate), retained
//! **only** inside this non-published regression harness after plan
//! `ladybugdb-option-b` retired SQLite from every shipped crate.
//!
//! No production crate (CLI, `pim-app`, bindings, owner) links it: the
//! product refuses every SQLite store unchanged. It exists so that the H0
//! historical regression evidence (`*.main/sqlite/library/*` cells, the
//! D17/D18/D21 safe-open defects, exact-stream replay) and the native
//! parity oracle keep running against the exact reference behaviour they
//! were recorded with. It must not be re-exported to or depended on by a
//! shipped crate (`pim-regression` `defaults_retirement` checks this).
//!
//! What follows is the original crate documentation, unchanged.
//!
//! pim-sqlite: a durable [`Journal`] backed by SQLite.
//!
//! The journal is the source of truth; this crate stores every [`Iota`] in a
//! single `iota` table and replays them in `(lamport, replica)` order so a
//! [`pim_core::Store`] can rebuild its projection from disk.
//!
//! # Schema
//!
//! ```sql
//! CREATE TABLE iota (
//!     ns      TEXT    NOT NULL,   -- Namespace (partition key)
//!     lamport INTEGER NOT NULL,   -- Iota.lamport
//!     replica TEXT    NOT NULL,   -- Iota.replica
//!     at      INTEGER NOT NULL,   -- Iota.at (unix millis)
//!     target  TEXT    NOT NULL,   -- Iota.target as 64-char lowercase hex
//!     by      TEXT,               -- Iota.by, NULL when absent
//!     op      TEXT    NOT NULL,   -- Iota.op as serde_json (internally tagged)
//!     PRIMARY KEY (ns, lamport, replica)
//! );
//! CREATE INDEX iota_ns_target ON iota (ns, target);
//! CREATE TABLE meta (key TEXT PRIMARY KEY, value TEXT);  -- schema_version
//! ```
//!
//! # Column mapping
//!
//! | column    | Rust field       | encoding                                   |
//! |-----------|------------------|--------------------------------------------|
//! | `ns`      | `Iota::ns`       | plain text (`Namespace::as_str`)           |
//! | `lamport` | `Iota::lamport`  | integer (`u64` stored as SQLite `INTEGER`) |
//! | `replica` | `Iota::replica`  | plain text (`ReplicaId::as_str`)           |
//! | `at`      | `Iota::at`       | integer, unix milliseconds                 |
//! | `target`  | `Iota::target`   | lowercase hex via `NodeId::to_hex`         |
//! | `by`      | `Iota::by`       | plain text or `NULL`                       |
//! | `op`      | `Iota::op`       | JSON text via `serde_json::to_string`      |
//!
//! `lamport` is a `u64` in Rust and a signed 64-bit integer in SQLite; values
//! above `i64::MAX` are rejected as `Error::InvalidArgs`.
//!
//! Ordering: `replay` sorts by `(lamport, replica)` using SQLite's default
//! `BINARY` collation on `replica`, which compares UTF-8 bytes exactly like
//! `String`'s `Ord`, so the order matches [`pim_core::journal::sort_iotas`].
//!
//! # Error mapping
//!
//! * primary-key violation on append → [`Error::Conflict`]
//! * `SQLITE_BUSY` / `SQLITE_LOCKED` → [`Error::DbBusy`]
//! * everything else from rusqlite → [`Error::Internal`]
//! * JSON (de)serialisation failures → [`Error::Internal`]
//!
//! `append` runs in one transaction: a batch that fails part-way (for
//! example because it duplicates an existing `(ns, lamport, replica)` key)
//! leaves the table unchanged.
//!
//! # Write transactions and verbatim restore
//!
//! Two additive APIs (plan edn-native-pim P4; contracts.md C9.6, C10.5,
//! C11.2, C11.5) leave the schema and every existing path unchanged:
//!
//! * [`SqliteJournal::write_transaction`] runs a closure inside one
//!   `BEGIN IMMEDIATE` transaction with a [`WriteTx`] journal view, so a
//!   caller's catch-up replay → validate → append is serialized against
//!   every other handle on the same file and commits all-or-nothing.
//! * [`SqliteJournal::restore`] appends an already validated, ordered iota
//!   set for one or more namespaces **verbatim** (never re-stamped) in one
//!   such transaction, after comparing it with the destination
//!   ([`RestoreOutcome`]). Only an empty destination is written.

use std::path::Path;

use pim_core::ids::{ActorId, Namespace, NodeId, ReplicaId};
use pim_core::{Error, Iota, Journal, Op, Result};
use rusqlite::{Connection, ErrorCode, OptionalExtension, params};

mod admission;
mod restore;
mod shape;

pub use restore::{RestoreOutcome, RestoreSection, WriteTx};
pub use shape::{PROJECT_DB, SqliteTenant};

/// Schema version written to `meta.schema_version` on first open.
pub const SCHEMA_VERSION: u32 = pim_core::SCHEMA_VERSION;

const SCHEMA_SQL: &str = "\
CREATE TABLE IF NOT EXISTS iota (
    ns      TEXT    NOT NULL,
    lamport INTEGER NOT NULL,
    replica TEXT    NOT NULL,
    at      INTEGER NOT NULL,
    target  TEXT    NOT NULL,
    by      TEXT,
    op      TEXT    NOT NULL,
    PRIMARY KEY (ns, lamport, replica)
);
CREATE INDEX IF NOT EXISTS iota_ns_target ON iota (ns, target);
CREATE TABLE IF NOT EXISTS meta (
    key   TEXT PRIMARY KEY,
    value TEXT
);
";

/// SQLite-backed append-only iota log.
#[derive(Debug)]
pub struct SqliteJournal {
    conn: Connection,
}

impl SqliteJournal {
    /// Open the journal at `path`: an absent path is created exclusively by
    /// this call ([`SqliteJournal::create_new`]); an existing file is
    /// admitted only as a recognised current store
    /// ([`SqliteJournal::open_existing`]). An existing file is never
    /// initialised, stamped or repaired. File databases use WAL journal
    /// mode and `foreign_keys=ON`.
    pub fn open(path: impl AsRef<Path>) -> Result<Self> {
        let path = path.as_ref();
        match Self::create_exclusive(path)? {
            Some(created) => Ok(created),
            None => Self::open_existing(path),
        }
    }

    /// Create and initialise a new store at `path`, which must not exist.
    /// The path is acquired atomically (exclusive create), so a file that
    /// already exists — even an empty one, even one created concurrently —
    /// is never adopted, truncated or stamped: that is [`Error::Conflict`].
    /// The parent directory is not created. Orphan `-wal` / `-shm` /
    /// `-journal` files at an absent path are refused ([`Error::Unsupported`])
    /// rather than deleted by SQLite.
    pub fn create_new(path: impl AsRef<Path>) -> Result<Self> {
        let path = path.as_ref();
        Self::create_exclusive(path)?.ok_or_else(|| {
            Error::Conflict(format!(
                "store {} already exists; it is not created again",
                path.display()
            ))
        })
    }

    /// Exclusive creation; `Ok(None)` when the path already exists.
    fn create_exclusive(path: &Path) -> Result<Option<Self>> {
        if std::fs::symlink_metadata(path).is_ok() {
            return Ok(None);
        }
        // Where SQLite will keep the file and its sidecars.
        let resolved = admission::resolve_new(path)?;
        let path = resolved.as_path();
        admission::refuse_orphan_sidecars(path)?;
        let file = match std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(path)
        {
            Ok(f) => f,
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => return Ok(None),
            Err(e) => return Err(e.into()),
        };
        let owned = admission::FileState::of_handle(&file)?;
        drop(file);
        let result = (|| {
            let conn = admission::writable(path)?;
            // The path must still be the file this call created.
            admission::FileState::of_path(path)?.same_file(&owned, path)?;
            conn.pragma_update(None, "journal_mode", "WAL")
                .map_err(map_err)?;
            Self::init_new(conn)
        })();
        if result.is_err() {
            // Remove only the file this call created, never a replacement.
            if admission::FileState::of_path(path)
                .is_ok_and(|now| now.same_file(&owned, path).is_ok())
            {
                let _ = std::fs::remove_file(path);
            }
        }
        result.map(Some)
    }

    /// Admit an existing store at `path` without creating, initialising,
    /// stamping, converting or repairing anything.
    ///
    /// Refused, leaving the main database and any existing WAL / rollback
    /// journal byte-for-byte as found:
    ///
    /// * the path does not exist ([`Error::NotFound`]) — nothing is created;
    /// * a rollback `-journal` is present: pending recovery cannot be read
    ///   without a write, so it is an unsupported admission state
    ///   ([`Error::Unsupported`]), not corruption;
    /// * the file is empty, not SQLite, lacks or has a malformed/ambiguous
    ///   `schema_version`, lacks the required `meta` / `iota` structures, or
    ///   holds a journal row (in any namespace) the shared production decoder
    ///   refuses ([`Error::Internal`]);
    /// * the file visibly changed between inspection and the writable
    ///   handoff ([`Error::Unsupported`]).
    ///
    /// A sidecar-free file is inspected through an immutable, no-create
    /// connection. A store with `-wal` / `-shm` (another open handle, a live
    /// writer or committed unbackfilled WAL) is inspected only through an
    /// ordinary read-only, no-create connection that sees committed WAL
    /// content; it may create or update the derived `-shm` index (and an
    /// empty `-wal` when none existed) but never writes the main database or
    /// an existing WAL. Only after every check passes is a writable handle
    /// opened and WAL mode enabled. Hostile concurrent replacement between
    /// the checks and the handoff is not detected in general.
    pub fn open_existing(path: impl AsRef<Path>) -> Result<Self> {
        // One resolved path for every check and both connections.
        let resolved = admission::resolve_existing(path.as_ref())?;
        let path = resolved.as_path();
        let admitted = admission::inspect(path)?;
        let conn = admission::writable(path)?;
        admission::confirm_handoff(path, &admitted, &conn)?;
        conn.pragma_update(None, "foreign_keys", "ON")
            .map_err(map_err)?;
        conn.pragma_update(None, "journal_mode", "WAL")
            .map_err(map_err)?;
        Ok(SqliteJournal { conn })
    }

    /// [`SqliteJournal::open_existing`], retried while it is refused **only**
    /// because another handle opened or wrote the store during admission
    /// (the "changed during admission" refusal, which modifies nothing), for
    /// at most `wait`. Every attempt applies the full admission rules from
    /// scratch; every other refusal is returned at once. For writers that
    /// expect other handles on the same file (C10.5).
    pub fn open_existing_waiting(
        path: impl AsRef<Path>,
        wait: std::time::Duration,
    ) -> Result<Self> {
        let path = path.as_ref();
        let deadline = std::time::Instant::now() + wait;
        let mut pause = std::time::Duration::from_millis(2);
        loop {
            // The same resolution `open_existing` performs, so the refusal
            // can be matched exactly against this store's own message.
            let resolved = admission::resolve_existing(path)?;
            match Self::open_existing(path) {
                Err(e)
                    if admission::is_admission_race(&e, &resolved)
                        && std::time::Instant::now() < deadline =>
                {
                    std::thread::sleep(pause);
                    pause = (pause * 2).min(std::time::Duration::from_millis(50));
                }
                other => return other,
            }
        }
    }

    /// Open a fresh in-memory journal. Contents are lost on drop.
    pub fn in_memory() -> Result<Self> {
        let conn = Connection::open_in_memory().map_err(map_err)?;
        Self::init_new(conn)
    }

    /// Initialise a store this process owns (new file or memory).
    fn init_new(conn: Connection) -> Result<Self> {
        conn.pragma_update(None, "foreign_keys", "ON")
            .map_err(map_err)?;
        conn.execute_batch(SCHEMA_SQL).map_err(map_err)?;
        let existing: Option<String> = conn
            .query_row(
                "SELECT value FROM meta WHERE key = 'schema_version'",
                [],
                |r| r.get(0),
            )
            .optional()
            .map_err(map_err)?;
        match existing {
            None => {
                conn.execute(
                    "INSERT INTO meta (key, value) VALUES ('schema_version', ?1)",
                    params![SCHEMA_VERSION.to_string()],
                )
                .map_err(map_err)?;
            }
            Some(v) if v == SCHEMA_VERSION.to_string() => {}
            Some(v) => {
                return Err(Error::Internal(format!(
                    "unsupported schema_version {v} (expected {SCHEMA_VERSION})"
                )));
            }
        }
        Ok(SqliteJournal { conn })
    }

    /// Schema version recorded in the `meta` table.
    pub fn schema_version(&self) -> Result<u32> {
        let v: String = self
            .conn
            .query_row(
                "SELECT value FROM meta WHERE key = 'schema_version'",
                [],
                |r| r.get(0),
            )
            .map_err(map_err)?;
        v.parse()
            .map_err(|e| Error::Internal(format!("bad schema_version {v:?}: {e}")))
    }

    /// Total number of iotas across all namespaces.
    pub fn len(&self) -> Result<usize> {
        let n: i64 = self
            .conn
            .query_row("SELECT COUNT(*) FROM iota", [], |r| r.get(0))
            .map_err(map_err)?;
        usize::try_from(n).map_err(|e| Error::Internal(e.to_string()))
    }

    /// True if nothing has been appended.
    pub fn is_empty(&self) -> Result<bool> {
        Ok(self.len()? == 0)
    }

    /// Borrow the underlying connection (for diagnostics and tests).
    pub fn connection(&self) -> &Connection {
        &self.conn
    }
}

impl Journal for SqliteJournal {
    fn append(&mut self, ns: &Namespace, iotas: &[Iota]) -> Result<()> {
        if iotas.is_empty() {
            return Ok(());
        }
        let tx = self.conn.transaction().map_err(map_err)?;
        insert_rows(&tx, ns, iotas)?;
        tx.commit().map_err(map_err)
    }

    /// One SQLite transaction for every section: a whole command's iotas
    /// across namespaces commit together or not at all.
    fn append_batch(&mut self, sections: &[(Namespace, Vec<Iota>)]) -> Result<()> {
        if sections.iter().all(|(_, v)| v.is_empty()) {
            return Ok(());
        }
        let tx = self.conn.transaction().map_err(map_err)?;
        for (ns, iotas) in sections {
            insert_rows(&tx, ns, iotas)?;
        }
        tx.commit().map_err(map_err)
    }

    fn replay(&self, ns: &Namespace) -> Result<Vec<Iota>> {
        replay_rows(&self.conn, ns)
    }

    fn namespaces(&self) -> Result<Vec<Namespace>> {
        namespace_rows(&self.conn)
    }
}

/// Insert `iotas` (all of namespace `ns`) on `conn`, inside a transaction
/// or savepoint the caller owns.
fn insert_rows(conn: &Connection, ns: &Namespace, iotas: &[Iota]) -> Result<()> {
    let mut stmt = conn
        .prepare_cached(
            "INSERT INTO iota (ns, lamport, replica, at, target, by, op)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
        )
        .map_err(map_err)?;
    for iota in iotas {
        if &iota.ns != ns {
            return Err(Error::InvalidArgs(format!(
                "iota namespace {} does not match journal namespace {ns}",
                iota.ns
            )));
        }
        let lamport = i64::try_from(iota.lamport)
            .map_err(|_| Error::InvalidArgs(format!("lamport {} exceeds i64", iota.lamport)))?;
        let op = serde_json::to_string(&iota.op)
            .map_err(|e| Error::Internal(format!("serialize op: {e}")))?;
        stmt.execute(params![
            ns.as_str(),
            lamport,
            iota.replica.as_str(),
            iota.at,
            iota.target.to_hex(),
            iota.by.as_ref().map(ActorId::as_str),
            op,
        ])
        .map_err(map_err)?;
    }
    Ok(())
}

/// Every iota of `ns` on `conn`, in `(lamport, replica)` order, through the
/// shared production decoder.
fn replay_rows(conn: &Connection, ns: &Namespace) -> Result<Vec<Iota>> {
    let mut stmt = conn
        .prepare_cached(
            "SELECT lamport, replica, at, target, by, op FROM iota
             WHERE ns = ?1 ORDER BY lamport, replica",
        )
        .map_err(map_err)?;
    let rows = stmt
        .query_map(params![ns.as_str()], RawRow::read)
        .map_err(map_err)?;
    let mut out = Vec::new();
    for row in rows {
        out.push(row.map_err(map_err)?.decode(ns.clone())?);
    }
    Ok(out)
}

/// The namespaces holding at least one iota on `conn`, sorted.
fn namespace_rows(conn: &Connection) -> Result<Vec<Namespace>> {
    let mut stmt = conn
        .prepare_cached("SELECT DISTINCT ns FROM iota ORDER BY ns")
        .map_err(map_err)?;
    let rows = stmt
        .query_map([], |r| r.get::<_, String>(0))
        .map_err(map_err)?;
    let mut out = Vec::new();
    for row in rows {
        out.push(Namespace::new(row.map_err(map_err)?));
    }
    Ok(out)
}

/// One stored row before decoding: `(lamport, replica, at, target, by, op)`.
pub(crate) struct RawRow(i64, String, i64, String, Option<String>, String);

impl RawRow {
    /// Read the six columns starting at index 0.
    pub(crate) fn read(r: &rusqlite::Row<'_>) -> rusqlite::Result<Self> {
        Ok(RawRow(
            r.get(0)?,
            r.get(1)?,
            r.get(2)?,
            r.get(3)?,
            r.get(4)?,
            r.get(5)?,
        ))
    }

    /// The shared production decode of a stored row (used by replay AND by
    /// existing-store admission, so both apply the same closed shapes).
    pub(crate) fn decode(self, ns: Namespace) -> Result<Iota> {
        let RawRow(lamport, replica, at, target, by, op) = self;
        let lamport = u64::try_from(lamport)
            .map_err(|_| Error::Internal(format!("negative lamport {lamport}")))?;
        let target = NodeId::parse(&target)?;
        let op: Op = serde_json::from_str(&op)
            .map_err(|e| Error::Internal(format!("deserialize op: {e}")))?;
        Ok(Iota {
            lamport,
            replica: ReplicaId::new(replica),
            at,
            ns,
            target,
            by: by.map(ActorId::new),
            op,
        })
    }
}

/// Map a rusqlite error onto the core error type.
pub(crate) fn map_err(e: rusqlite::Error) -> Error {
    match &e {
        rusqlite::Error::SqliteFailure(f, _) => match f.code {
            ErrorCode::ConstraintViolation => Error::Conflict(format!("duplicate iota key: {e}")),
            ErrorCode::DatabaseBusy | ErrorCode::DatabaseLocked => Error::DbBusy(e.to_string()),
            _ => Error::Internal(e.to_string()),
        },
        _ => Error::Internal(e.to_string()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn iota(lamport: u64, replica: &str, ns: &str) -> Iota {
        Iota {
            lamport,
            replica: ReplicaId::new(replica),
            at: 7,
            ns: Namespace::new(ns),
            target: NodeId::ZERO,
            by: Some(ActorId::new("alice")),
            op: Op::Comment { body: "hi".into() },
        }
    }

    #[test]
    fn roundtrip_in_memory() {
        let mut j = SqliteJournal::in_memory().unwrap();
        assert!(j.is_empty().unwrap());
        assert_eq!(j.schema_version().unwrap(), SCHEMA_VERSION);
        let ns = Namespace::new("local");
        let items = vec![iota(1, "a", "local"), iota(2, "a", "local")];
        j.append(&ns, &items).unwrap();
        assert_eq!(j.replay(&ns).unwrap(), items);
        assert_eq!(j.len().unwrap(), 2);
    }

    #[test]
    fn namespace_mismatch_is_rejected() {
        let mut j = SqliteJournal::in_memory().unwrap();
        let err = j
            .append(&Namespace::new("a"), &[iota(1, "r", "b")])
            .unwrap_err();
        assert!(matches!(err, Error::InvalidArgs(_)));
        assert!(j.is_empty().unwrap());
    }

    #[test]
    fn duplicate_key_is_conflict() {
        let mut j = SqliteJournal::in_memory().unwrap();
        let ns = Namespace::new("local");
        j.append(&ns, &[iota(1, "a", "local")]).unwrap();
        let err = j.append(&ns, &[iota(1, "a", "local")]).unwrap_err();
        assert!(matches!(err, Error::Conflict(_)), "{err:?}");
    }
}
