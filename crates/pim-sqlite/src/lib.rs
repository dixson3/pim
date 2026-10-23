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

use std::path::Path;

use pim_core::ids::{ActorId, Namespace, NodeId, ReplicaId};
use pim_core::{Error, Iota, Journal, Op, Result};
use rusqlite::{Connection, ErrorCode, OpenFlags, OptionalExtension, params};

mod shape;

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
    /// Open (or create) a journal at `path`. File databases use WAL journal
    /// mode and `foreign_keys=ON`.
    pub fn open(path: impl AsRef<Path>) -> Result<Self> {
        let flags = OpenFlags::SQLITE_OPEN_READ_WRITE
            | OpenFlags::SQLITE_OPEN_CREATE
            | OpenFlags::SQLITE_OPEN_NO_MUTEX;
        let conn = Connection::open_with_flags(path, flags).map_err(map_err)?;
        conn.pragma_update(None, "journal_mode", "WAL")
            .map_err(map_err)?;
        Self::init(conn)
    }

    /// Open a fresh in-memory journal. Contents are lost on drop.
    pub fn in_memory() -> Result<Self> {
        let conn = Connection::open_in_memory().map_err(map_err)?;
        Self::init(conn)
    }

    fn init(conn: Connection) -> Result<Self> {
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
        {
            let mut stmt = tx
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
                let lamport = i64::try_from(iota.lamport).map_err(|_| {
                    Error::InvalidArgs(format!("lamport {} exceeds i64", iota.lamport))
                })?;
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
        }
        tx.commit().map_err(map_err)
    }

    fn replay(&self, ns: &Namespace) -> Result<Vec<Iota>> {
        let mut stmt = self
            .conn
            .prepare_cached(
                "SELECT lamport, replica, at, target, by, op FROM iota
                 WHERE ns = ?1 ORDER BY lamport, replica",
            )
            .map_err(map_err)?;
        let rows = stmt
            .query_map(params![ns.as_str()], |r| {
                Ok((
                    r.get::<_, i64>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, i64>(2)?,
                    r.get::<_, String>(3)?,
                    r.get::<_, Option<String>>(4)?,
                    r.get::<_, String>(5)?,
                ))
            })
            .map_err(map_err)?;
        let mut out = Vec::new();
        for row in rows {
            let (lamport, replica, at, target, by, op) = row.map_err(map_err)?;
            let lamport = u64::try_from(lamport)
                .map_err(|_| Error::Internal(format!("negative lamport {lamport}")))?;
            let target = NodeId::parse(&target)?;
            let op: Op = serde_json::from_str(&op)
                .map_err(|e| Error::Internal(format!("deserialize op: {e}")))?;
            out.push(Iota {
                lamport,
                replica: ReplicaId::new(replica),
                at,
                ns: ns.clone(),
                target,
                by: by.map(ActorId::new),
                op,
            });
        }
        Ok(out)
    }

    fn namespaces(&self) -> Result<Vec<Namespace>> {
        let mut stmt = self
            .conn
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
