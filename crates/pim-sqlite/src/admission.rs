//! Existing-store admission (plan-013 C1–C3, #17/#18; ESC-002, ESC-004).
//!
//! An existing file is recognised before any writable handle exists:
//!
//! 1. a rollback `-journal` is refused as an unsupported admission state:
//!    reading it would require hot-journal recovery (a write);
//! 2. with **no** sidecars the base file is the complete committed state and
//!    is inspected through an `immutable=1`, read-only, non-creating
//!    connection (no locks, nothing created);
//! 3. with `-wal` and/or `-shm` present (and no `-journal`) — a live
//!    writer, another open handle, or committed-but-unbackfilled WAL — the
//!    store is inspected ONLY through an ordinary `READ_ONLY`, non-creating
//!    connection inside one read transaction (the operator-approved tested
//!    subcase, ESC-004). That connection sees committed WAL content and
//!    cannot checkpoint, recover into or delete the main database or WAL;
//!    it may create or update the derived `-shm` index (and, only when no
//!    WAL existed, an empty `-wal`). `immutable` is never used when a WAL
//!    may hold committed data;
//! 4. inspection requires exactly one TEXT `schema_version` equal to the
//!    supported version, the minimum `meta` / `iota` structures and that
//!    every stored row decodes with the shared production decoder, across
//!    all namespaces;
//! 5. at the writable handoff the file identity is re-checked, a
//!    `-journal` is re-refused, the sidecar-free path additionally requires
//!    unchanged size/mtime and still no sidecars, and the version is re-read
//!    through the writable handle before any write.
//!
//! The given path is resolved first (symlinks followed): SQLite keeps its
//! sidecars next to the symlink target, so checking next to the link would
//! wrongly take step 2 while a committed WAL exists (plan-013 review fix).
//!
//! Nothing is created (beyond the derived SQLite coordination files of
//! step 3), stamped, converted, indexed, checkpointed or repaired on the
//! refusal path. This is not a universal cross-process admission
//! guarantee: hostile replacement or concurrent schema/version mutation
//! between inspection and handoff is out of scope.

use std::path::{Path, PathBuf};
use std::time::SystemTime;

use pim_core::{Error, Namespace, Result};
use rusqlite::{Connection, ErrorCode, OpenFlags};

use crate::{RawRow, SCHEMA_VERSION, map_err};

/// The file SQLite will actually use for an existing `path`: symlinks are
/// resolved, because SQLite keeps `-wal` / `-shm` / `-journal` next to the
/// symlink TARGET. Every check, the inspection connection and the writable
/// handle all use this one resolved path.
pub(crate) fn resolve_existing(path: &Path) -> Result<PathBuf> {
    std::fs::canonicalize(path).map_err(|e| match e.kind() {
        std::io::ErrorKind::NotFound => Error::NotFound(format!("store {}", path.display())),
        _ => e.into(),
    })
}

/// The resolved location for a NEW file at `path` (absent): the canonical
/// parent directory joined with the file name.
pub(crate) fn resolve_new(path: &Path) -> Result<PathBuf> {
    let name = path.file_name().ok_or_else(|| {
        Error::InvalidArgs(format!("store path {} has no file name", path.display()))
    })?;
    let parent = match path.parent() {
        Some(p) if !p.as_os_str().is_empty() => p,
        _ => Path::new("."),
    };
    Ok(std::fs::canonicalize(parent)?.join(name))
}

/// A new store is never created over orphan sidecars: SQLite would delete a
/// leftover `-wal` / `-journal` (possibly holding committed data) when it
/// first opens the new empty file.
pub(crate) fn refuse_orphan_sidecars(resolved: &Path) -> Result<()> {
    let found: Vec<&str> = ["-wal", "-shm", "-journal"]
        .into_iter()
        .filter(|s| exists(resolved, s))
        .collect();
    if found.is_empty() {
        return Ok(());
    }
    Err(Error::Unsupported(format!(
        "store {} does not exist but SQLite sidecar files do ({}); not creating over them, nothing was modified",
        resolved.display(),
        found.join(", ")
    )))
}

fn sidecar(path: &Path, suffix: &str) -> PathBuf {
    let mut s = path.as_os_str().to_owned();
    s.push(suffix);
    PathBuf::from(s)
}

fn exists(path: &Path, suffix: &str) -> bool {
    std::fs::symlink_metadata(sidecar(path, suffix)).is_ok()
}

fn has_wal_state(path: &Path) -> bool {
    exists(path, "-wal") || exists(path, "-shm")
}

fn refuse_rollback_journal(path: &Path) -> Result<()> {
    if !exists(path, "-journal") {
        return Ok(());
    }
    Err(Error::Unsupported(format!(
        "store {} has a rollback journal (-journal): pending recovery cannot be \
         admitted without writing; nothing was modified",
        path.display()
    )))
}

/// Identity and size/mtime of a file, for change detection.
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct FileState {
    #[cfg(unix)]
    dev: u64,
    #[cfg(unix)]
    ino: u64,
    len: u64,
    modified: Option<SystemTime>,
}

impl FileState {
    fn from_meta(m: &std::fs::Metadata) -> Self {
        #[cfg(unix)]
        use std::os::unix::fs::MetadataExt;
        FileState {
            #[cfg(unix)]
            dev: m.dev(),
            #[cfg(unix)]
            ino: m.ino(),
            len: m.len(),
            modified: m.modified().ok(),
        }
    }

    pub(crate) fn of_handle(f: &std::fs::File) -> Result<Self> {
        Ok(Self::from_meta(&f.metadata()?))
    }

    pub(crate) fn of_path(path: &Path) -> Result<Self> {
        Ok(Self::from_meta(&std::fs::metadata(path)?))
    }

    /// Same underlying file (identity only; content may differ).
    pub(crate) fn same_file(&self, other: &Self, path: &Path) -> Result<()> {
        #[cfg(unix)]
        let same = self.dev == other.dev && self.ino == other.ino;
        #[cfg(not(unix))]
        let same = true;
        if same { Ok(()) } else { Err(changed(path)) }
    }
}

/// Text that marks the admission-race refusal ([`changed`]).
const CHANGED_DURING_ADMISSION: &str = "changed during admission";

fn changed(path: &Path) -> Error {
    Error::Unsupported(format!(
        "store {} {CHANGED_DURING_ADMISSION}; refused without modification",
        path.display()
    ))
}

/// True exactly for the transient refusal [`changed`] raises for the
/// store at `resolved` (the path admission inspected): another handle
/// opened or wrote it between inspection and handoff. Nothing was
/// modified; a later attempt inspects the new state from scratch. The whole
/// message is compared, so a path that merely contains the phrase never
/// matches another refusal.
pub(crate) fn is_admission_race(e: &Error, resolved: &Path) -> bool {
    match (e, changed(resolved)) {
        (Error::Unsupported(m), Error::Unsupported(want)) => *m == want,
        _ => false,
    }
}

/// Which inspection path established the admission.
enum Via {
    /// Sidecar-free base file, immutable inspection.
    Stable,
    /// WAL/SHM state, ordinary read-only inspection (ESC-004 subcase).
    WalReadOnly,
}

/// What inspection established.
pub(crate) struct Admitted {
    state: FileState,
    via: Via,
}

/// Writable connection that never creates the file.
pub(crate) fn writable(path: &Path) -> Result<Connection> {
    Connection::open_with_flags(
        path,
        OpenFlags::SQLITE_OPEN_READ_WRITE | OpenFlags::SQLITE_OPEN_NO_MUTEX,
    )
    .map_err(map_err)
}

/// `file:` URI for `path` with `immutable=1` (read-only, no locks, no
/// sidecar creation). Only used when no sidecar exists.
fn immutable_uri(path: &Path) -> Result<String> {
    let abs = std::path::absolute(path)?;
    let s = abs
        .to_str()
        .ok_or_else(|| Error::InvalidArgs(format!("non-UTF-8 store path {}", abs.display())))?;
    let mut out = String::from("file:");
    for b in s.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'.' | b'_' | b'~' | b'/' => {
                out.push(b as char)
            }
            _ => out.push_str(&format!("%{b:02X}")),
        }
    }
    out.push_str("?immutable=1");
    Ok(out)
}

fn malformed(path: &Path, what: impl std::fmt::Display) -> Error {
    Error::Internal(format!(
        "store {} is not a recognised pim store ({what}); refused without modification",
        path.display()
    ))
}

/// A read-only connection that SQLite says needs a write (recovery,
/// read-only WAL without a usable index, ...) is an unsupported state.
fn read_only_error(path: &Path, e: rusqlite::Error) -> Error {
    match &e {
        rusqlite::Error::SqliteFailure(f, _)
            if matches!(
                f.code,
                ErrorCode::ReadOnly | ErrorCode::CannotOpen | ErrorCode::DatabaseBusy
            ) =>
        {
            Error::Unsupported(format!(
                "store {} cannot be read without writing ({e}); nothing was modified",
                path.display()
            ))
        }
        _ => malformed(path, e),
    }
}

/// Steps 1–4: recognise the store without writing it.
pub(crate) fn inspect(path: &Path) -> Result<Admitted> {
    let meta = match std::fs::metadata(path) {
        Ok(m) => m,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            return Err(Error::NotFound(format!("store {}", path.display())));
        }
        Err(e) => return Err(e.into()),
    };
    if !meta.is_file() {
        return Err(malformed(path, "not a regular file"));
    }
    refuse_rollback_journal(path)?;
    if meta.len() == 0 {
        // Ambiguous, not corrupt: possibly a store another process is
        // creating right now. Never adopted.
        return Err(Error::Unsupported(format!(
            "store {} is an empty file: ambiguous (not proof of an authorised new store, \
             possibly being created concurrently); not adopted, nothing was modified",
            path.display()
        )));
    }
    let before = FileState::from_meta(&meta);
    if has_wal_state(path) {
        // ESC-004 subcase: ordinary READ_ONLY, never CREATE, never immutable.
        {
            let conn = Connection::open_with_flags(
                path,
                OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX,
            )
            .map_err(|e| read_only_error(path, e))?;
            // One consistent snapshot for every check.
            conn.execute_batch("BEGIN DEFERRED")
                .map_err(|e| read_only_error(path, e))?;
            conn.query_row("SELECT count(*) FROM sqlite_schema", [], |_| Ok(()))
                .map_err(|e| read_only_error(path, e))?;
            let r = recognise(path, &conn);
            let _ = conn.execute_batch("COMMIT");
            r?;
        }
        refuse_rollback_journal(path)?;
        FileState::of_path(path)?.same_file(&before, path)?;
        return Ok(Admitted {
            state: before,
            via: Via::WalReadOnly,
        });
    }
    {
        let conn = Connection::open_with_flags(
            immutable_uri(path)?,
            OpenFlags::SQLITE_OPEN_READ_ONLY
                | OpenFlags::SQLITE_OPEN_URI
                | OpenFlags::SQLITE_OPEN_NO_MUTEX,
        )
        .map_err(|e| malformed(path, e))?;
        recognise(path, &conn)?;
    }
    // Anything appearing meanwhile (a WAL, a journal, a rewrite) refuses:
    // the immutable view may no longer be the committed state.
    if exists(path, "-wal") || exists(path, "-shm") || exists(path, "-journal") {
        return Err(changed(path));
    }
    if FileState::of_path(path)? != before {
        return Err(changed(path));
    }
    Ok(Admitted {
        state: before,
        via: Via::Stable,
    })
}

/// Step 5: the writable handle is on the inspected file and the version
/// still holds. Runs before any write.
pub(crate) fn confirm_handoff(path: &Path, admitted: &Admitted, conn: &Connection) -> Result<()> {
    refuse_rollback_journal(path)?;
    let now = FileState::of_path(path)?;
    now.same_file(&admitted.state, path)?;
    if let Via::Stable = admitted.via {
        // Nothing may have appeared or changed since the immutable view.
        if has_wal_state(path) || now != admitted.state {
            return Err(changed(path));
        }
    }
    let version = read_version(path, conn)?;
    if version != SCHEMA_VERSION.to_string() {
        return Err(changed(path));
    }
    Ok(())
}

/// Declared-type affinity class (SQLite §3.1 rules, the parts we need).
fn affinity(decl: &str) -> &'static str {
    let d = decl.to_ascii_uppercase();
    if d.contains("INT") {
        "INTEGER"
    } else if d.contains("CHAR") || d.contains("CLOB") || d.contains("TEXT") {
        "TEXT"
    } else {
        "OTHER"
    }
}

struct Column {
    name: String,
    decl: String,
    notnull: bool,
    default: bool,
    pk: i64,
}

fn columns(path: &Path, conn: &Connection, table: &str) -> Result<Vec<Column>> {
    let kind: Option<(String, Option<String>)> = conn
        .query_row(
            "SELECT type, sql FROM sqlite_schema WHERE name = ?1 AND type IN ('table','view')",
            [table],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .map(Some)
        .or_else(|e| match e {
            rusqlite::Error::QueryReturnedNoRows => Ok(None),
            e => Err(e),
        })
        .map_err(|e| malformed(path, e))?;
    match kind {
        Some((k, sql)) if k == "table" => {
            let virt = sql.is_some_and(|q| {
                q.trim_start()
                    .to_ascii_uppercase()
                    .starts_with("CREATE VIRTUAL")
            });
            if virt {
                return Err(malformed(
                    path,
                    format!("`{table}` is a virtual table, not an ordinary table"),
                ));
            }
        }
        Some((k, _)) => return Err(malformed(path, format!("`{table}` is a {k}, not a table"))),
        None => return Err(malformed(path, format!("missing required table `{table}`"))),
    }
    let mut stmt = conn
        .prepare(&format!("PRAGMA table_info(\"{table}\")"))
        .map_err(|e| malformed(path, e))?;
    let rows = stmt
        .query_map([], |r| {
            Ok(Column {
                name: r.get(1)?,
                decl: r.get::<_, Option<String>>(2)?.unwrap_or_default(),
                notnull: r.get::<_, i64>(3)? != 0,
                default: r.get::<_, Option<rusqlite::types::Value>>(4)?.is_some(),
                pk: r.get(5)?,
            })
        })
        .map_err(|e| malformed(path, e))?;
    rows.collect::<rusqlite::Result<Vec<_>>>()
        .map_err(|e| malformed(path, e))
}

/// `(name, affinity, required NOT NULL, primary-key position or 0)`.
type Want = (&'static str, &'static str, Option<bool>, i64);

fn check_table(path: &Path, conn: &Connection, table: &str, want: &[Want]) -> Result<()> {
    let cols = columns(path, conn, table)?;
    for (name, aff, notnull, pk) in want {
        let c = cols
            .iter()
            .find(|c| c.name.eq_ignore_ascii_case(name))
            .ok_or_else(|| malformed(path, format!("`{table}.{name}` is missing")))?;
        if affinity(&c.decl) != *aff {
            return Err(malformed(
                path,
                format!("`{table}.{name}` is declared {:?}, expected {aff}", c.decl),
            ));
        }
        if notnull.is_some_and(|nn| c.notnull != nn) {
            return Err(malformed(
                path,
                format!("`{table}.{name}` nullability differs"),
            ));
        }
        if c.pk != *pk {
            return Err(malformed(
                path,
                format!("`{table}` primary key differs at `{name}`"),
            ));
        }
    }
    for c in &cols {
        let known = want.iter().any(|(n, ..)| c.name.eq_ignore_ascii_case(n));
        if known {
            continue;
        }
        if c.pk != 0 {
            return Err(malformed(
                path,
                format!("`{table}` primary key has extra column `{}`", c.name),
            ));
        }
        // Extra columns are harmless unless they break named-column inserts.
        if c.notnull && !c.default {
            return Err(malformed(
                path,
                format!(
                    "extra column `{table}.{}` is NOT NULL without a default",
                    c.name
                ),
            ));
        }
    }
    Ok(())
}

fn read_version(path: &Path, conn: &Connection) -> Result<String> {
    let mut stmt = conn
        .prepare("SELECT value, typeof(value) FROM meta WHERE key = 'schema_version'")
        .map_err(|e| malformed(path, e))?;
    let rows: Vec<(rusqlite::types::Value, String)> = stmt
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))
        .map_err(|e| malformed(path, e))?
        .collect::<rusqlite::Result<_>>()
        .map_err(|e| malformed(path, e))?;
    match rows.as_slice() {
        [] => Err(malformed(path, "missing schema_version")),
        [(rusqlite::types::Value::Text(v), t)] if t == "text" => Ok(v.clone()),
        [(_, t)] => Err(malformed(
            path,
            format!("schema_version stored as {t}, not text"),
        )),
        _ => Err(malformed(
            path,
            format!("{} schema_version rows", rows.len()),
        )),
    }
}

fn recognise(path: &Path, conn: &Connection) -> Result<()> {
    check_table(
        path,
        conn,
        "meta",
        &[("key", "TEXT", None, 1), ("value", "TEXT", None, 0)],
    )?;
    let v = read_version(path, conn)?;
    if v != SCHEMA_VERSION.to_string() {
        return Err(malformed(
            path,
            format!("unsupported schema_version {v:?} (expected {SCHEMA_VERSION:?})"),
        ));
    }
    check_table(
        path,
        conn,
        "iota",
        &[
            ("ns", "TEXT", Some(true), 1),
            ("lamport", "INTEGER", Some(true), 2),
            ("replica", "TEXT", Some(true), 3),
            ("at", "INTEGER", Some(true), 0),
            ("target", "TEXT", Some(true), 0),
            ("by", "TEXT", Some(false), 0),
            ("op", "TEXT", Some(true), 0),
        ],
    )?;
    // Every stored row, in every namespace, through the shared decoder.
    let mut stmt = conn
        .prepare("SELECT lamport, replica, at, target, by, op, ns FROM iota")
        .map_err(|e| malformed(path, e))?;
    let mut rows = stmt.query([]).map_err(|e| malformed(path, e))?;
    while let Some(r) = rows.next().map_err(|e| malformed(path, e))? {
        let ns: String = r.get(6).map_err(|e| malformed(path, e))?;
        RawRow::read(r)
            .map_err(|e| malformed(path, e))?
            .decode(Namespace::new(ns.clone()))
            .map_err(|e| malformed(path, format!("journal row in namespace {ns:?}: {e}")))?;
    }
    Ok(())
}
