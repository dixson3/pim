//! The PIM-owned safe-open envelope and crash-safe store publication.
//!
//! # Native directory layout
//!
//! A persistent store is a journal-authority store: a directory holding
//! `pim-journal-store.json` ([`JOURNAL_STORE_FILE`]), the command journal
//! (`journal/`) and the derived native materialization (`native/`). The
//! native materialization is itself a directory admitted by this module:
//!
//! ```text
//! <store>/native/
//!   pim-store.json     envelope: format/identity/native admission metadata
//!   graph.lbug         LadybugDB database file (derived graph)
//!   graph.lbug.wal     LadybugDB write-ahead log (present between checkpoints)
//! ```
//!
//! The envelope is **admission metadata, not an event authority**: it says
//! which format, schema, physical identity and native build the directory
//! holds, so that it can be judged *before* the native library is asked to
//! open it writable. The command journal is the only commit authority.
//!
//! # Retired format
//!
//! A `pim-store.json` whose format is [`RETIRED_ENVELOPE_FORMAT`] marks a
//! native-authoritative store (no command journal; events and graph in one
//! database). That format is retired: admission refuses it with
//! [`Error::RetiredFormat`] after reading the envelope only. Nothing
//! creates, opens, migrates or modifies such a store.
//!
//! # Supported-format policy (admission, [`inspect`])
//!
//! Everything below is decided by reading bytes, without asking the native
//! library to open, repair, migrate or initialise anything. A refusal leaves
//! every byte unchanged.
//!
//! 1. Absent path → [`Error::Absent`]. A symlinked store *root* is resolved
//!    to its canonical directory (reported; the owner runtime keys
//!    ownership on the canonical path).
//! 2. A regular file at the store path, including a bare LadybugDB file,
//!    yields [`Error::NotAStore`].
//! 3. A directory without an envelope → [`Error::NotAStore`] (empty or
//!    foreign directory).
//! 4. Envelope, database and WAL must be regular files, not symlinks
//!    ([`Error::BadComponent`]). The envelope is size-bounded and parsed
//!    strictly: the retired format → [`Error::RetiredFormat`]; another
//!    `format` → `NotAStore`; a newer envelope/schema
//!    version or unknown fields → [`Error::NewerFormat`]; an older schema
//!    (including the scaffold, version 0) → [`Error::UnsupportedFormat`]; a
//!    different native library source or storage version →
//!    [`Error::IncompatibleEngine`].
//! 5. The database file must be at least one 4 KiB page, page-aligned, and
//!    carry the LadybugDB magic `LBUG`, the pinned storage version and the
//!    native database id recorded in the envelope ([`Error::Corrupt`]
//!    otherwise). This matters: the native library treats a file without a
//!    readable header as a *new* database and would initialise it.
//!
//! 6. Native recovery artifacts (`graph.lbug.wal.checkpoint`,
//!    `graph.lbug.shadow`, checkpoint lock files) must be regular files; an
//!    interrupted recovery publication (`pim-recovery.json`) is refused
//!    with [`Error::RecoveryInterrupted`] (see [`crate::recovery`]).
//!
//! Only then is the database opened read-write, and its internal
//! `PimStoreMeta` (format, schema version, `store_uuid`, native identity)
//! must equal the envelope or the store is refused. No automatic forward or
//! backward migration exists.
//!
//! # Publication protocol ([`publish_new`])
//!
//! A new native directory is never built in place:
//!
//! 1. the destination must be absent (an existing file, directory — even an
//!    empty one — or symlink is refused unchanged);
//! 2. the store is created in a private staging directory next to the
//!    destination (`.<name>.pim-staging-<random>`): database created,
//!    schema + metadata committed in one native transaction, explicitly
//!    checkpointed and closed (no WAL left);
//! 3. the envelope is written to a temporary file, `fsync`ed and renamed
//!    into place inside the staging directory, which is then `fsync`ed;
//! 4. the staging directory is renamed onto the destination with an
//!    atomic **no-clobber** rename (`renamex_np(RENAME_EXCL)` on macOS,
//!    `renameat2(RENAME_NOREPLACE)` on Linux) and the parent is `fsync`ed.
//!
//! A crash before step 4 leaves only the staging directory (never an
//! admissible store at the destination); after step 4 the destination is a
//! complete store. Durability beyond this is the pinned engine's own WAL /
//! checkpoint contract; power-loss behaviour is not inferred from process
//! death.

use std::fs;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::error::{Error, Result};
use crate::native::{self, NativeIdentity};
use crate::schema;

/// Envelope file name inside a store directory.
pub const ENVELOPE_FILE: &str = "pim-store.json";
/// Database file name inside a store directory.
pub const DATABASE_FILE: &str = "graph.lbug";
/// Envelope format name of the retired native-authoritative store. Kept
/// only so admission can name the format it refuses
/// ([`Error::RetiredFormat`]); nothing writes it.
pub const RETIRED_ENVELOPE_FORMAT: &str = "pim-ladybug-store";
/// Envelope format name of the derived native materialization inside a
/// journal-authority store (`<store>/native/`): the only format admission
/// accepts.
pub const MATERIALIZED_ENVELOPE_FORMAT: &str = "pim-ladybug-materialized-store";
/// Top-level envelope of a journal-authority store.
pub const JOURNAL_STORE_FILE: &str = "pim-journal-store.json";
/// Format name of [`JOURNAL_STORE_FILE`].
pub const JOURNAL_STORE_FORMAT: &str = "pim-journal-store";
/// Supported [`JOURNAL_STORE_FILE`] version.
pub const JOURNAL_STORE_VERSION: u32 = 1;
/// Command-journal directory inside a journal-authority store.
pub const JOURNAL_DIR: &str = "journal";
/// Derived native materialization directory inside a journal-authority store.
pub const NATIVE_DIR: &str = "native";
/// Preserved failed native materializations (finite retention).
pub const NATIVE_EVIDENCE_DIR: &str = "native-evidence";

/// The top-level envelope of a journal-authority store. Admission
/// metadata only: the command journal under [`JOURNAL_DIR`] is the sole
/// commit authority; [`NATIVE_DIR`] is derived and disposable **only** for
/// this format and only while the complete journal is intact.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct JournalStoreEnvelope {
    /// [`JOURNAL_STORE_FORMAT`].
    pub format: String,
    /// [`JOURNAL_STORE_VERSION`].
    pub version: u32,
    /// Store identity (also the command journal's `store_id`).
    pub store_id: String,
    /// The command journal's UUID (bound; a foreign journal is refused).
    pub journal_id: String,
    /// Creation time, unix ms (informational).
    pub created_at_ms: i64,
}

/// Strictly read the top-level envelope of a journal-authority store;
/// `Ok(None)` when `dir` has none.
pub fn read_journal_store(dir: &Path) -> Result<Option<JournalStoreEnvelope>> {
    let p = dir.join(JOURNAL_STORE_FILE);
    if !regular_file(&p)? {
        return Ok(None);
    }
    let len = fs::metadata(&p).map_err(io(&p))?.len();
    if len > MAX_ENVELOPE_BYTES {
        return Err(Error::Corrupt {
            path: p,
            reason: format!("journal store envelope is {len} bytes"),
        });
    }
    let text = fs::read(&p).map_err(io(&p))?;
    let loose: serde_json::Value = serde_json::from_slice(&text).map_err(|e| Error::Corrupt {
        path: p.clone(),
        reason: format!("journal store envelope is not valid JSON: {e}"),
    })?;
    if loose.get("format").and_then(|v| v.as_str()) != Some(JOURNAL_STORE_FORMAT) {
        return Err(Error::NotAStore {
            path: dir.to_path_buf(),
            reason: format!("{JOURNAL_STORE_FILE} has another format"),
        });
    }
    match loose.get("version").and_then(serde_json::Value::as_u64) {
        Some(v) if v == u64::from(JOURNAL_STORE_VERSION) => {}
        Some(v) if v > u64::from(JOURNAL_STORE_VERSION) => {
            return Err(Error::NewerFormat {
                path: p,
                what: "journal store version",
                found: v.to_string(),
                supported: JOURNAL_STORE_VERSION.to_string(),
            });
        }
        other => {
            return Err(Error::UnsupportedFormat {
                path: p,
                reason: format!("journal store version {other:?}"),
            });
        }
    }
    serde_json::from_value(loose)
        .map(Some)
        .map_err(|e| Error::NewerFormat {
            path: p,
            what: "journal store envelope fields",
            found: e.to_string(),
            supported: format!("version {JOURNAL_STORE_VERSION}"),
        })
}

/// Write the top-level envelope durably (temp file, sync, rename, sync dir).
pub fn write_journal_store(dir: &Path, env: &JournalStoreEnvelope) -> Result<()> {
    let tmp = dir.join(format!("{JOURNAL_STORE_FILE}.tmp"));
    let target = dir.join(JOURNAL_STORE_FILE);
    let mut text = serde_json::to_vec_pretty(env).expect("envelope serializes");
    text.push(b'\n');
    {
        let mut f = fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&tmp)
            .map_err(io(&tmp))?;
        f.write_all(&text).map_err(io(&tmp))?;
        crate::command_journal::sync_file(&tmp).map_err(io(&tmp))?;
    }
    fs::rename(&tmp, &target).map_err(io(&target))?;
    crate::command_journal::sync_dir(dir).map_err(io(dir))
}
/// Supported envelope version.
pub const ENVELOPE_VERSION: u32 = 1;
/// Upper bound on envelope size read during admission.
pub const MAX_ENVELOPE_BYTES: u64 = 64 * 1024;
/// LadybugDB page size; the database header occupies the first page.
pub const PAGE_SIZE: u64 = 4096;
/// LadybugDB database file magic.
pub const LBUG_MAGIC: &[u8; 4] = b"LBUG";

/// The envelope (`pim-store.json`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Envelope {
    /// Always [`MATERIALIZED_ENVELOPE_FORMAT`].
    pub format: String,
    /// Envelope version ([`ENVELOPE_VERSION`]).
    pub envelope_version: u32,
    /// Store schema version ([`schema::STORE_SCHEMA_VERSION`]).
    pub schema_version: u32,
    /// Physical store identity (random, assigned at creation; never the
    /// journal/replica identity; copies need explicit re-initialisation).
    pub store_uuid: String,
    /// Native library source of the creating build.
    pub native_library_source: String,
    /// Native storage version of the database file.
    pub native_storage_version: u64,
    /// Native database id from the database file header (hex).
    pub native_database_id: String,
    /// Database file name inside the store directory.
    pub database_file: String,
    /// Creation time, unix ms (informational).
    pub created_at_ms: i64,
}

/// A store directory that passed byte-level admission.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Admitted {
    /// Path as given.
    pub path: PathBuf,
    /// Canonical store directory.
    pub canonical: PathBuf,
    /// Parsed envelope.
    pub envelope: Envelope,
    /// Database file path (canonical).
    pub database: PathBuf,
}

/// Header fields of a LadybugDB database file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DbHeader {
    pub storage_version: u64,
    pub database_id: String,
}

fn io(path: &Path) -> impl FnOnce(std::io::Error) -> Error + '_ {
    move |source| Error::Io {
        path: path.to_path_buf(),
        source,
    }
}

fn read_prefix(path: &Path, n: usize) -> Result<Vec<u8>> {
    let mut f = fs::File::open(path).map_err(io(path))?;
    let mut buf = Vec::with_capacity(n);
    Read::by_ref(&mut f)
        .take(n as u64)
        .read_to_end(&mut buf)
        .map_err(io(path))?;
    Ok(buf)
}

/// Parse a LadybugDB database header (magic, storage version, database id)
/// from file bytes. Layout (pinned v0.22.3, `database_header.cpp`): magic
/// `LBUG`, `u64` storage version, catalog range (2×`u32`), metadata range
/// (2×`u32`), 16-byte database id; little endian.
pub fn parse_db_header(bytes: &[u8]) -> Option<DbHeader> {
    if bytes.len() < 44 || &bytes[..4] != LBUG_MAGIC {
        return None;
    }
    let storage_version = u64::from_le_bytes(bytes[4..12].try_into().ok()?);
    Some(DbHeader {
        storage_version,
        database_id: hex::encode(&bytes[28..44]),
    })
}

/// Read and validate the database header of `path` against size rules.
pub fn read_db_header(path: &Path) -> Result<DbHeader> {
    let len = fs::metadata(path).map_err(io(path))?.len();
    if len < PAGE_SIZE || len % PAGE_SIZE != 0 {
        return Err(Error::Corrupt {
            path: path.to_path_buf(),
            reason: format!("database file is {len} bytes (truncated or not page-aligned)"),
        });
    }
    let bytes = read_prefix(path, PAGE_SIZE as usize)?;
    parse_db_header(&bytes).ok_or_else(|| Error::Corrupt {
        path: path.to_path_buf(),
        reason: "database header is missing or damaged (no LBUG magic)".into(),
    })
}

/// Require `path` to be a regular file that is not a symlink; `Ok(false)`
/// when absent.
fn regular_file(path: &Path) -> Result<bool> {
    match fs::symlink_metadata(path) {
        Ok(m) if m.file_type().is_file() => Ok(true),
        Ok(_) => Err(Error::BadComponent {
            path: path.to_path_buf(),
        }),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(false),
        Err(e) => Err(Error::Io {
            path: path.to_path_buf(),
            source: e,
        }),
    }
}

/// Byte-level admission of a persistent store. Never writes. See the
/// module docs for the policy.
pub fn inspect(path: &Path) -> Result<Admitted> {
    let meta = match fs::symlink_metadata(path) {
        Ok(m) => m,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            return Err(Error::Absent {
                path: path.to_path_buf(),
            });
        }
        Err(e) => return Err(io(path)(e)),
    };
    let canonical = if meta.file_type().is_symlink() {
        fs::canonicalize(path).map_err(|_| Error::NotAStore {
            path: path.to_path_buf(),
            reason: "dangling symlink".into(),
        })?
    } else {
        fs::canonicalize(path).map_err(io(path))?
    };
    let cmeta = fs::metadata(&canonical).map_err(io(&canonical))?;
    if cmeta.is_file() {
        let head = read_prefix(&canonical, LBUG_MAGIC.len())?;
        let reason = if head.starts_with(LBUG_MAGIC) {
            "a bare LadybugDB database file (no PIM envelope)".to_string()
        } else {
            "a regular file, not a store directory".to_string()
        };
        return Err(Error::NotAStore {
            path: path.to_path_buf(),
            reason,
        });
    }
    if !cmeta.is_dir() {
        return Err(Error::NotAStore {
            path: path.to_path_buf(),
            reason: "not a regular file or directory".into(),
        });
    }

    let env_path = canonical.join(ENVELOPE_FILE);
    if !regular_file(&env_path)? && regular_file(&canonical.join(JOURNAL_STORE_FILE))? {
        // A journal-authority store root: never opened, reinterpreted or
        // modified by the native-store admission.
        return Err(Error::JournalAuthorityStore {
            path: path.to_path_buf(),
        });
    }
    if !regular_file(&env_path)? {
        let empty = fs::read_dir(&canonical)
            .map_err(io(&canonical))?
            .next()
            .is_none();
        return Err(Error::NotAStore {
            path: path.to_path_buf(),
            reason: if empty {
                "empty directory".into()
            } else {
                format!("no {ENVELOPE_FILE} envelope (foreign directory)")
            },
        });
    }
    let env_len = fs::metadata(&env_path).map_err(io(&env_path))?.len();
    if env_len > MAX_ENVELOPE_BYTES {
        return Err(Error::Corrupt {
            path: env_path,
            reason: format!("envelope is {env_len} bytes (limit {MAX_ENVELOPE_BYTES})"),
        });
    }
    let text = fs::read(&env_path).map_err(io(&env_path))?;
    let envelope = parse_envelope(&env_path, &text)?;

    let lock = native::lock();
    if envelope.native_library_source != lock.library_source {
        return Err(Error::IncompatibleEngine {
            path: path.to_path_buf(),
            reason: format!(
                "store written by native library {}, this build links {}",
                envelope.native_library_source, lock.library_source
            ),
        });
    }
    if envelope.native_storage_version != lock.storage_version {
        return Err(if envelope.native_storage_version > lock.storage_version {
            Error::NewerFormat {
                path: path.to_path_buf(),
                what: "native storage version",
                found: envelope.native_storage_version.to_string(),
                supported: lock.storage_version.to_string(),
            }
        } else {
            Error::IncompatibleEngine {
                path: path.to_path_buf(),
                reason: format!(
                    "native storage version {} (this build: {})",
                    envelope.native_storage_version, lock.storage_version
                ),
            }
        });
    }
    if envelope.database_file != DATABASE_FILE {
        return Err(Error::UnsupportedFormat {
            path: path.to_path_buf(),
            reason: format!("unexpected database file name {:?}", envelope.database_file),
        });
    }

    let database = canonical.join(DATABASE_FILE);
    if !regular_file(&database)? {
        return Err(Error::Corrupt {
            path: database,
            reason: "database file is missing".into(),
        });
    }
    regular_file(&crate::engine::wal_path(&database))?;
    // Native recovery artifacts must be regular files too; an interrupted
    // recovery publication is refused here and completed only by a
    // writable open (`crate::recovery`).
    crate::recovery::check_artifacts(&database)?;
    if crate::recovery::read_intent(&canonical)?.is_some() {
        return Err(Error::RecoveryInterrupted { path: canonical });
    }
    let header = read_db_header(&database)?;
    if header.storage_version != lock.storage_version {
        return Err(Error::Corrupt {
            path: database,
            reason: format!(
                "database header storage version {} does not match envelope {}",
                header.storage_version, envelope.native_storage_version
            ),
        });
    }
    if header.database_id != envelope.native_database_id {
        return Err(Error::Corrupt {
            path: database,
            reason: "database file is not the one recorded in the envelope (database id mismatch)"
                .into(),
        });
    }
    Ok(Admitted {
        path: path.to_path_buf(),
        canonical,
        envelope,
        database,
    })
}

fn parse_envelope(path: &Path, text: &[u8]) -> Result<Envelope> {
    let loose: serde_json::Value = serde_json::from_slice(text).map_err(|e| Error::Corrupt {
        path: path.to_path_buf(),
        reason: format!("envelope is not valid JSON: {e}"),
    })?;
    let format = loose.get("format").and_then(|v| v.as_str());
    if format == Some(RETIRED_ENVELOPE_FORMAT) {
        return Err(Error::RetiredFormat {
            path: path.parent().unwrap_or(path).to_path_buf(),
            format: RETIRED_ENVELOPE_FORMAT.into(),
        });
    }
    if format != Some(MATERIALIZED_ENVELOPE_FORMAT) {
        return Err(Error::NotAStore {
            path: path.to_path_buf(),
            reason: format!(
                "envelope format {format:?}, expected {MATERIALIZED_ENVELOPE_FORMAT:?}"
            ),
        });
    }
    let version = |k: &str| loose.get(k).and_then(serde_json::Value::as_u64);
    match version("envelope_version") {
        Some(v) if v == u64::from(ENVELOPE_VERSION) => {}
        Some(v) if v > u64::from(ENVELOPE_VERSION) => {
            return Err(Error::NewerFormat {
                path: path.to_path_buf(),
                what: "envelope version",
                found: v.to_string(),
                supported: ENVELOPE_VERSION.to_string(),
            });
        }
        other => {
            return Err(Error::UnsupportedFormat {
                path: path.to_path_buf(),
                reason: format!("envelope version {other:?}"),
            });
        }
    }
    match version("schema_version") {
        Some(v) if v == u64::from(schema::STORE_SCHEMA_VERSION) => {}
        Some(v) if v > u64::from(schema::STORE_SCHEMA_VERSION) => {
            return Err(Error::NewerFormat {
                path: path.to_path_buf(),
                what: "store schema version",
                found: v.to_string(),
                supported: schema::STORE_SCHEMA_VERSION.to_string(),
            });
        }
        other => {
            return Err(Error::UnsupportedFormat {
                path: path.to_path_buf(),
                reason: format!(
                    "store schema version {other:?} (supported: {}; no automatic migration)",
                    schema::STORE_SCHEMA_VERSION
                ),
            });
        }
    }
    serde_json::from_value(loose).map_err(|e| Error::NewerFormat {
        path: path.to_path_buf(),
        what: "envelope fields",
        found: e.to_string(),
        supported: format!("envelope version {ENVELOPE_VERSION}"),
    })
}

/// 128 random bits as lowercase hex (UUID-v4 shaped), from the OS RNG.
pub fn random_id() -> Result<String> {
    let path = Path::new("/dev/urandom");
    let bytes = read_prefix(path, 16)?;
    if bytes.len() != 16 {
        return Err(Error::Io {
            path: path.to_path_buf(),
            source: std::io::Error::other("short read"),
        });
    }
    let mut b: [u8; 16] = bytes.try_into().expect("16 bytes");
    b[6] = (b[6] & 0x0f) | 0x40;
    b[8] = (b[8] & 0x3f) | 0x80;
    let h = hex::encode(b);
    Ok(format!(
        "{}-{}-{}-{}-{}",
        &h[0..8],
        &h[8..12],
        &h[12..16],
        &h[16..20],
        &h[20..32]
    ))
}

/// Whether `dir` holds the envelope of a retired native-authoritative
/// store ([`RETIRED_ENVELOPE_FORMAT`]) at its top level. Reads the envelope
/// file only (size-bounded); never writes. An unreadable, oversized or
/// unparseable envelope is `false`.
pub fn is_retired_store(dir: &Path) -> bool {
    let p = dir.join(ENVELOPE_FILE);
    match fs::symlink_metadata(&p) {
        Ok(m) if m.file_type().is_file() && m.len() <= MAX_ENVELOPE_BYTES => {}
        _ => return false,
    }
    fs::read(&p)
        .ok()
        .and_then(|text| serde_json::from_slice::<serde_json::Value>(&text).ok())
        .is_some_and(|v| v.get("format").and_then(|f| f.as_str()) == Some(RETIRED_ENVELOPE_FORMAT))
}

/// Build the envelope ([`MATERIALIZED_ENVELOPE_FORMAT`]) for a freshly
/// created native database.
pub fn new_envelope(
    store_uuid: &str,
    identity: &NativeIdentity,
    header: &DbHeader,
    created_at_ms: i64,
) -> Envelope {
    Envelope {
        format: MATERIALIZED_ENVELOPE_FORMAT.into(),
        envelope_version: ENVELOPE_VERSION,
        schema_version: schema::STORE_SCHEMA_VERSION,
        store_uuid: store_uuid.into(),
        native_library_source: identity.library_source.clone(),
        native_storage_version: identity.storage_version,
        native_database_id: header.database_id.clone(),
        database_file: DATABASE_FILE.into(),
        created_at_ms,
    }
}

fn fsync_dir(dir: &Path) -> Result<()> {
    fs::File::open(dir)
        .and_then(|f| f.sync_all())
        .map_err(io(dir))
}

/// Write `envelope` into `dir` crash-safely (temp file, fsync, rename,
/// fsync dir).
pub fn write_envelope(dir: &Path, envelope: &Envelope) -> Result<()> {
    let tmp = dir.join(format!("{ENVELOPE_FILE}.tmp"));
    let target = dir.join(ENVELOPE_FILE);
    let mut text = serde_json::to_vec_pretty(envelope).expect("envelope serializes");
    text.push(b'\n');
    {
        let mut f = fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&tmp)
            .map_err(io(&tmp))?;
        f.write_all(&text).map_err(io(&tmp))?;
        f.sync_all().map_err(io(&tmp))?;
    }
    fs::rename(&tmp, &target).map_err(io(&target))?;
    fsync_dir(dir)
}

/// Synchronize a directory's entries under the same barrier.
pub use crate::command_journal::sync_dir;
/// Synchronize a file's data under the platform durability barrier of the
/// command journal (macOS `F_FULLFSYNC`, Linux `fsync`).
pub use crate::command_journal::sync_file;

/// Atomic no-clobber rename of `from` onto absent `to`.
pub fn rename_noclobber(from: &Path, to: &Path) -> Result<()> {
    use std::ffi::CString;
    use std::os::unix::ffi::OsStrExt;
    let cf = CString::new(from.as_os_str().as_bytes()).map_err(|_| Error::Io {
        path: from.to_path_buf(),
        source: std::io::Error::other("path contains NUL"),
    })?;
    let ct = CString::new(to.as_os_str().as_bytes()).map_err(|_| Error::Io {
        path: to.to_path_buf(),
        source: std::io::Error::other("path contains NUL"),
    })?;
    #[cfg(target_os = "macos")]
    // SAFETY: valid NUL-terminated paths; renamex_np has no other preconditions.
    let rc = unsafe { libc::renamex_np(cf.as_ptr(), ct.as_ptr(), libc::RENAME_EXCL) };
    #[cfg(target_os = "linux")]
    // SAFETY: valid NUL-terminated paths relative to AT_FDCWD.
    let rc = unsafe {
        libc::renameat2(
            libc::AT_FDCWD,
            cf.as_ptr(),
            libc::AT_FDCWD,
            ct.as_ptr(),
            libc::RENAME_NOREPLACE,
        )
    };
    #[cfg(not(any(target_os = "macos", target_os = "linux")))]
    let rc: i32 = {
        let _ = (&cf, &ct);
        return Err(Error::UnsupportedPlatform {
            target: native::BUILD_TARGET.into(),
            supported: native::lock().targets.keys().cloned().collect(),
        });
    };
    if rc == 0 {
        Ok(())
    } else {
        let err = std::io::Error::last_os_error();
        if err.kind() == std::io::ErrorKind::AlreadyExists {
            Err(Error::PathExists {
                path: to.to_path_buf(),
            })
        } else {
            Err(Error::Io {
                path: to.to_path_buf(),
                source: err,
            })
        }
    }
}

/// Publish a new store at absent `dest`: `build` populates the staging
/// directory (database closed and checkpointed on return) and returns the
/// envelope to publish; the staging directory is then renamed onto `dest`
/// without clobbering. On any failure the staging directory is removed and
/// `dest` is untouched.
pub fn publish_new(dest: &Path, build: impl FnOnce(&Path) -> Result<Envelope>) -> Result<()> {
    if fs::symlink_metadata(dest).is_ok() {
        return Err(Error::PathExists {
            path: dest.to_path_buf(),
        });
    }
    let name = dest.file_name().ok_or_else(|| Error::Io {
        path: dest.to_path_buf(),
        source: std::io::Error::other("store path has no file name"),
    })?;
    let parent = match dest.parent() {
        Some(p) if !p.as_os_str().is_empty() => p.to_path_buf(),
        _ => PathBuf::from("."),
    };
    if !parent.is_dir() {
        return Err(Error::Io {
            path: parent,
            source: std::io::Error::new(std::io::ErrorKind::NotFound, "parent is not a directory"),
        });
    }
    let staging = parent.join(format!(
        ".{}.pim-staging-{}",
        name.to_string_lossy(),
        &random_id()?[..8]
    ));
    fs::create_dir(&staging).map_err(io(&staging))?;
    let result = (|| {
        let envelope = build(&staging)?;
        write_envelope(&staging, &envelope)?;
        rename_noclobber(&staging, dest)?;
        fsync_dir(&parent)
    })();
    if result.is_err() && fs::symlink_metadata(&staging).is_ok() {
        let _ = fs::remove_dir_all(&staging);
    }
    result
}
