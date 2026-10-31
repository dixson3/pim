//! Existing-store admission (plan-013 C1–C3, #17/#18).
//!
//! An existing file is recognised before any writable handle exists:
//!
//! 1. sidecar-bearing input (`-wal`, `-shm`, `-journal`) is refused as an
//!    unsupported admission state — the bundled SQLite cannot read it
//!    coherently without a write (read-only connections touch SHM and can
//!    create a WAL; writable ones checkpoint or recover);
//! 2. the sidecar-free base file is inspected through an `immutable=1`,
//!    read-only, non-creating connection. With no sidecars present the base
//!    file is the complete committed state, so `immutable` here cannot
//!    ignore a committed WAL — a WAL, if one appears, is refused at step 4;
//! 3. inspection requires exactly one TEXT `schema_version` equal to the
//!    supported version, the minimum `meta` / `iota` structures and that
//!    every stored row decodes with the shared production decoder, across
//!    all namespaces;
//! 4. the file identity and the absence of sidecars are re-checked before
//!    and after the writable open, and the version is re-read through the
//!    writable handle before any write.
//!
//! Nothing is created, stamped, converted, indexed or repaired on the
//! refusal path. Hostile replacement between the checks is out of scope.

use std::path::{Path, PathBuf};
use std::time::SystemTime;

use pim_core::{Error, Namespace, Result};
use rusqlite::{Connection, OpenFlags};

use crate::{RawRow, SCHEMA_VERSION, map_err};

/// Sidecar suffixes that make admission unsupported.
const SIDECARS: [&str; 3] = ["-wal", "-shm", "-journal"];

fn sidecar(path: &Path, suffix: &str) -> PathBuf {
    let mut s = path.as_os_str().to_owned();
    s.push(suffix);
    PathBuf::from(s)
}

fn present_sidecars(path: &Path) -> Vec<&'static str> {
    SIDECARS
        .iter()
        .copied()
        .filter(|s| std::fs::symlink_metadata(sidecar(path, s)).is_ok())
        .collect()
}

fn refuse_sidecars(path: &Path) -> Result<()> {
    let found = present_sidecars(path);
    if found.is_empty() {
        return Ok(());
    }
    Err(Error::Unsupported(format!(
        "store {} has SQLite sidecar state ({}): live, unbackfilled or \
         pending-recovery state cannot be admitted without writing; nothing \
         was modified. Close other users of the store and retry",
        path.display(),
        found.join(", ")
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
        if same {
            Ok(())
        } else {
            Err(changed(path))
        }
    }
}

fn changed(path: &Path) -> Error {
    Error::Unsupported(format!(
        "store {} changed during admission; refused without modification",
        path.display()
    ))
}

/// What inspection established.
pub(crate) struct Admitted {
    state: FileState,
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
/// sidecar creation).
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

/// Step 1–3: recognise the sidecar-free base file without writing.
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
    refuse_sidecars(path)?;
    if meta.len() == 0 {
        return Err(malformed(
            path,
            "empty file: ambiguous, not proof of an authorised new store",
        ));
    }
    let before = FileState::from_meta(&meta);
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
    refuse_sidecars(path)?;
    if FileState::of_path(path)? != before {
        return Err(changed(path));
    }
    Ok(Admitted { state: before })
}

/// Step 4: the writable handle is on the inspected, unchanged file and the
/// version still holds. Runs before any write.
pub(crate) fn confirm_handoff(path: &Path, admitted: &Admitted, conn: &Connection) -> Result<()> {
    refuse_sidecars(path)?;
    if FileState::of_path(path)? != admitted.state {
        return Err(changed(path));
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
    let kind: Option<String> = conn
        .query_row(
            "SELECT type FROM sqlite_schema WHERE name = ?1 AND type IN ('table','view')",
            [table],
            |r| r.get(0),
        )
        .map(Some)
        .or_else(|e| match e {
            rusqlite::Error::QueryReturnedNoRows => Ok(None),
            e => Err(e),
        })
        .map_err(|e| malformed(path, e))?;
    match kind.as_deref() {
        Some("table") => {}
        Some(k) => return Err(malformed(path, format!("`{table}` is a {k}, not a table"))),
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
            return Err(malformed(path, format!("`{table}.{name}` nullability differs")));
        }
        if c.pk != *pk {
            return Err(malformed(path, format!("`{table}` primary key differs at `{name}`")));
        }
    }
    for c in &cols {
        let known = want.iter().any(|(n, ..)| c.name.eq_ignore_ascii_case(n));
        if known {
            continue;
        }
        if c.pk != 0 {
            return Err(malformed(path, format!("`{table}` primary key has extra column `{}`", c.name)));
        }
        // Extra columns are harmless unless they break named-column inserts.
        if c.notnull && !c.default {
            return Err(malformed(
                path,
                format!("extra column `{table}.{}` is NOT NULL without a default", c.name),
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
        [(_, t)] => Err(malformed(path, format!("schema_version stored as {t}, not text"))),
        _ => Err(malformed(path, format!("{} schema_version rows", rows.len()))),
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
