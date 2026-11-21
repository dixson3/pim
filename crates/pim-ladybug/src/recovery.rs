//! Recovery-pending admission (repair design D9).
//!
//! # The problem
//!
//! The pinned engine can leave a *valid* store **recovery-pending**: a
//! checkpoint that was interrupted (process death) or failed (for example
//! buffer-pool exhaustion after a durable `COMMIT`) leaves a frozen WAL
//! (`graph.lbug.wal.checkpoint`) and/or a shadow file (`graph.lbug.shadow`)
//! holding committed pages. The native engine refuses a **read-only** open
//! of such a store ("checkpoint recovery is pending") and completes recovery
//! only on a read-write open. Safe-open deliberately opens read-only first
//! (so a store whose metadata disagrees with its envelope is never opened
//! writable), so a recovery-pending store could not be opened at all and the
//! outcome of the commit that preceded the failure could not be resolved.
//!
//! # The protocol
//!
//! Detection is by file presence ([`recovery_pending`]), never by error
//! text. The authoritative store is never opened writable before its
//! recovered contents are validated:
//!
//! 1. **Exclusive ownership.** The caller has claimed the store in this
//!    process (open registry). Recovery then takes a POSIX whole-file write
//!    lock on `graph.lbug` (the same `fcntl` lock family the native engine
//!    uses), so another process that owns or opens the store excludes
//!    recovery and vice versa ([`Error::OwnedElsewhere`]). Under the owner
//!    runtime this nests inside the owner's lifetime lock.
//! 2. **Isolated recovery.** The database (read through the locked
//!    descriptor) and its WAL/frozen-WAL/shadow files are copied into a
//!    private staging directory inside the store
//!    (`.pim-recovery-<random>/`). Only the copy is opened read-write; the
//!    native engine replays it there.
//! 3. **Validation.** The recovered copy's `PimStoreMeta` must equal the
//!    envelope (format, schema, `store_uuid`, native source and storage
//!    version); the graph must equal a clean fold of the journal
//!    ([`crate::LadybugStore::verify`]); the copy is checkpointed and closed
//!    and must leave no WAL/shadow behind; its header must carry the pinned
//!    storage version and the envelope's native database id.
//!    **Any failure removes the staging directory: the store's bytes are
//!    unchanged** ([`Error::RecoveryRefused`]).
//! 4. **Publication** (roll-forward, crash-safe):
//!    a. the intent file `pim-recovery.json` (staging name, SHA-256 of the
//!    recovered database) is written temp+fsync+rename;
//!    b. the original WAL/frozen-WAL/shadow/checkpoint-lock files are
//!    renamed into `<staging>/originals/` and the original database is
//!    hard-linked there (its bytes are retained until publication ends);
//!    c. the recovered database is renamed over `graph.lbug` (atomic);
//!    d. the intent file is removed, then the staging directory.
//!
//! While the intent file exists, admission ([`crate::envelope::inspect`])
//! refuses every open with [`Error::RecoveryInterrupted`]; only a writable
//! open ([`crate::LadybugStore::open`]) completes the publication
//! ([`finish_publication`]) — the recovered copy was validated before the
//! intent was written, so finishing is always a roll-forward. A staging
//! directory without an intent (a crash before step 4a) is discarded.
//!
//! Events are never restamped and the WAL is never erased without being
//! replayed: the originals are retained until the validated replacement is
//! in place. Process death is not power loss; durability against power
//! cuts remains the pinned engine's WAL/fsync contract.

use std::ffi::OsString;
use std::fs;
use std::io::Write;
use std::os::unix::fs::FileExt;
use std::os::unix::io::AsRawFd;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::envelope::{self, Admitted, DATABASE_FILE};
use crate::error::{Error, Result};

/// Publication intent file inside a store directory.
pub const INTENT_FILE: &str = "pim-recovery.json";
/// Prefix of a recovery staging directory inside a store directory.
pub const STAGING_PREFIX: &str = ".pim-recovery-";
/// Sub-directory of the staging directory retaining the original files.
const ORIGINALS: &str = "originals";

/// Native sibling files whose presence means checkpoint recovery is
/// pending (pinned v0.22.3 `StorageConstants`).
pub const PENDING_SUFFIXES: [&str; 2] = [".wal.checkpoint", ".shadow"];
/// Every native sibling file of the database that belongs to its
/// recovery state (moved aside on publication).
pub const ARTIFACT_SUFFIXES: [&str; 5] = [
    ".wal",
    ".wal.checkpoint",
    ".shadow",
    ".checkpoint.intent.lock",
    ".checkpoint.apply.lock",
];
/// Artifacts copied into the staging directory for replay (the lock files
/// are empty coordination files the engine re-creates).
const REPLAY_SUFFIXES: [&str; 3] = [".wal", ".wal.checkpoint", ".shadow"];

fn io(path: &Path) -> impl FnOnce(std::io::Error) -> Error + '_ {
    move |source| Error::Io {
        path: path.to_path_buf(),
        source,
    }
}

/// `<database><suffix>`.
pub fn sibling(database: &Path, suffix: &str) -> PathBuf {
    let mut s: OsString = database.as_os_str().to_owned();
    s.push(suffix);
    PathBuf::from(s)
}

fn exists_regular(path: &Path) -> Result<bool> {
    match fs::symlink_metadata(path) {
        Ok(m) if m.file_type().is_file() => Ok(true),
        Ok(_) => Err(Error::BadComponent {
            path: path.to_path_buf(),
        }),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(false),
        Err(e) => Err(io(path)(e)),
    }
}

/// True if the database at `database` has pending checkpoint recovery
/// (a frozen WAL or a shadow file exists). Decided by file presence only.
/// A symlinked or irregular artifact is refused ([`Error::BadComponent`]).
pub fn recovery_pending(database: &Path) -> Result<bool> {
    let mut pending = false;
    for s in PENDING_SUFFIXES {
        pending |= exists_regular(&sibling(database, s))?;
    }
    Ok(pending)
}

/// Require every native artifact next to `database` to be a regular file
/// (or absent).
pub fn check_artifacts(database: &Path) -> Result<()> {
    for s in ARTIFACT_SUFFIXES {
        exists_regular(&sibling(database, s))?;
    }
    Ok(())
}

// ---- locking ---------------------------------------------------------------------

/// A POSIX whole-file record lock held through `file` (released when the
/// descriptor closes). POSIX semantics: closing ANY descriptor of the same
/// file in this process releases it, so while a lock is held the file is
/// only read through this descriptor.
pub(crate) struct FileLock {
    file: fs::File,
    path: PathBuf,
}

impl FileLock {
    /// Lock `path` exclusively (`write = true`, excludes every other
    /// process's reader or writer) or shared. Never blocks; another
    /// process's lock yields [`Error::OwnedElsewhere`]. Opening for write
    /// never truncates or modifies bytes.
    pub(crate) fn acquire(path: &Path, write: bool) -> Result<Self> {
        let file = fs::OpenOptions::new()
            .read(true)
            .write(write)
            .open(path)
            .map_err(io(path))?;
        // SAFETY: zeroed flock is a valid "whole file from offset 0" request.
        let mut fl: libc::flock = unsafe { std::mem::zeroed() };
        fl.l_type = (if write { libc::F_WRLCK } else { libc::F_RDLCK }) as _;
        fl.l_whence = libc::SEEK_SET as _;
        // SAFETY: valid open descriptor and flock struct.
        let rc = unsafe { libc::fcntl(file.as_raw_fd(), libc::F_SETLK, &fl) };
        if rc == -1 {
            let err = std::io::Error::last_os_error();
            return Err(match err.raw_os_error() {
                Some(libc::EAGAIN) | Some(libc::EACCES) => Error::OwnedElsewhere {
                    path: path.to_path_buf(),
                },
                _ => Error::Io {
                    path: path.to_path_buf(),
                    source: err,
                },
            });
        }
        Ok(Self {
            file,
            path: path.to_path_buf(),
        })
    }

    /// SHA-256 (hex) of the locked file's bytes.
    fn sha256(&self) -> Result<String> {
        let mut h = Sha256::new();
        self.each_chunk(|c| {
            h.update(c);
            Ok(())
        })?;
        Ok(hex::encode(h.finalize()))
    }

    /// Copy the locked file's bytes to `dest` (created exclusively,
    /// fsynced) through the locked descriptor; returns its SHA-256.
    fn copy_to(&self, dest: &Path) -> Result<String> {
        let mut out = fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(dest)
            .map_err(io(dest))?;
        let mut h = Sha256::new();
        self.each_chunk(|c| {
            h.update(c);
            out.write_all(c).map_err(io(dest))
        })?;
        out.sync_all().map_err(io(dest))?;
        Ok(hex::encode(h.finalize()))
    }

    fn each_chunk(&self, mut f: impl FnMut(&[u8]) -> Result<()>) -> Result<()> {
        let mut buf = vec![0u8; 1 << 20];
        let mut off = 0u64;
        loop {
            let n = self.file.read_at(&mut buf, off).map_err(io(&self.path))?;
            if n == 0 {
                return Ok(());
            }
            f(&buf[..n])?;
            off += n as u64;
        }
    }
}

// ---- fault injection -------------------------------------------------------------

/// Test-only points inside recovery publication (feature
/// `fault-injection`): at the chosen point the process writes the marker
/// named by `PIM_LADYBUG_HANG_MARKER` and blocks forever, so a test can
/// kill it there.
#[cfg(feature = "fault-injection")]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RecoveryFault {
    /// Recovered and validated copy staged; no intent written.
    HangAfterStaged,
    /// Intent written; originals still in place.
    HangAfterIntent,
    /// Originals moved aside; recovered database not yet renamed in.
    HangAfterOriginalsMoved,
    /// Recovered database renamed in; intent not yet removed.
    HangAfterRenamed,
}

#[cfg(feature = "fault-injection")]
static FAULT: std::sync::Mutex<Option<RecoveryFault>> = std::sync::Mutex::new(None);

/// Inject (or clear) a process-wide recovery fault (test only).
#[cfg(feature = "fault-injection")]
pub fn set_recovery_fault(fault: Option<RecoveryFault>) {
    *FAULT.lock().unwrap_or_else(|p| p.into_inner()) = fault;
}

#[cfg(feature = "fault-injection")]
fn fault_point(at: RecoveryFault, name: &str) {
    if *FAULT.lock().unwrap_or_else(|p| p.into_inner()) == Some(at) {
        if let Some(marker) = std::env::var_os("PIM_LADYBUG_HANG_MARKER") {
            let _ = fs::write(&marker, name);
        }
        loop {
            std::thread::sleep(std::time::Duration::from_secs(3600));
        }
    }
}

#[cfg(not(feature = "fault-injection"))]
#[derive(Clone, Copy)]
enum RecoveryFault {
    HangAfterStaged,
    HangAfterIntent,
    HangAfterOriginalsMoved,
    HangAfterRenamed,
}

#[cfg(not(feature = "fault-injection"))]
fn fault_point(_: RecoveryFault, _: &str) {}

// ---- intent ----------------------------------------------------------------------

/// The publication intent (`pim-recovery.json`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Intent {
    /// Always 1.
    pub version: u32,
    /// Staging directory name inside the store directory.
    pub staging: String,
    /// SHA-256 (hex) of the validated recovered database.
    pub recovered_sha256: String,
    /// `store_uuid` of the envelope the copy was validated against.
    pub store_uuid: String,
}

fn fsync_dir(dir: &Path) -> Result<()> {
    fs::File::open(dir)
        .and_then(|f| f.sync_all())
        .map_err(io(dir))
}

fn write_intent(store: &Path, intent: &Intent) -> Result<()> {
    let tmp = store.join(format!("{INTENT_FILE}.tmp"));
    let target = store.join(INTENT_FILE);
    let _ = fs::remove_file(&tmp);
    let mut text = serde_json::to_vec_pretty(intent).expect("intent serializes");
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
    fsync_dir(store)
}

/// Read a store's publication intent, if any (size-bounded, strict).
pub fn read_intent(store: &Path) -> Result<Option<Intent>> {
    let p = store.join(INTENT_FILE);
    if !exists_regular(&p)? {
        return Ok(None);
    }
    let len = fs::metadata(&p).map_err(io(&p))?.len();
    if len > envelope::MAX_ENVELOPE_BYTES {
        return Err(Error::Corrupt {
            path: p,
            reason: format!("recovery intent is {len} bytes"),
        });
    }
    let text = fs::read(&p).map_err(io(&p))?;
    let intent: Intent = serde_json::from_slice(&text).map_err(|e| Error::Corrupt {
        path: p.clone(),
        reason: format!("recovery intent is unreadable: {e}"),
    })?;
    if intent.version != 1
        || !intent.staging.starts_with(STAGING_PREFIX)
        || intent.staging.contains('/')
        || intent.recovered_sha256.len() != 64
    {
        return Err(Error::Corrupt {
            path: p,
            reason: "recovery intent is malformed".into(),
        });
    }
    Ok(Some(intent))
}

// ---- recovery --------------------------------------------------------------------

/// How the recovered copy is validated (supplied by the store module,
/// which owns the native open). Receives the staged database path; must
/// open it read-write (native replay), validate metadata and contents,
/// checkpoint and close it.
pub(crate) type Validate<'a> = &'a dyn Fn(&Path) -> Result<()>;

/// A recovered, validated, closed database copy.
struct Recovered {
    sha256: String,
    _lock: FileLock,
}

fn refused(admitted: &Admitted, e: Error) -> Error {
    match e {
        e @ (Error::RecoveryRefused { .. } | Error::OwnedElsewhere { .. }) => e,
        other => Error::RecoveryRefused {
            path: admitted.canonical.clone(),
            reason: other.to_string(),
        },
    }
}

/// Copy the locked original database plus its replay artifacts into
/// `staging`, replay and validate the copy there. The original is read
/// through `original` only.
fn recover_into(
    admitted: &Admitted,
    original: &FileLock,
    staging: &Path,
    validate: Validate<'_>,
) -> Result<Recovered> {
    let staged = staging.join(DATABASE_FILE);
    original.copy_to(&staged)?;
    for s in REPLAY_SUFFIXES {
        let from = sibling(&admitted.database, s);
        if exists_regular(&from)? {
            let to = sibling(&staged, s);
            fs::copy(&from, &to).map_err(io(&from))?;
            fs::File::open(&to)
                .and_then(|f| f.sync_all())
                .map_err(io(&to))?;
        }
    }
    validate(&staged).map_err(|e| refused(admitted, e))?;
    for s in ARTIFACT_SUFFIXES.iter().take(3) {
        let left = sibling(&staged, s);
        if exists_regular(&left)? {
            return Err(Error::RecoveryRefused {
                path: admitted.canonical.clone(),
                reason: format!(
                    "recovered copy still has {} after checkpoint and close",
                    left.display()
                ),
            });
        }
    }
    let header = envelope::read_db_header(&staged).map_err(|e| refused(admitted, e))?;
    let lock = crate::native::lock();
    if header.storage_version != lock.storage_version
        || header.database_id != admitted.envelope.native_database_id
    {
        return Err(Error::RecoveryRefused {
            path: admitted.canonical.clone(),
            reason: "recovered database header does not match the envelope".into(),
        });
    }
    // Lock the recovered inode before it is published (it becomes
    // `graph.lbug`); the native engine has closed it, so no other
    // descriptor of it is open in this process.
    let staged_lock = FileLock::acquire(&staged, true)?;
    let sha256 = staged_lock.sha256()?;
    Ok(Recovered {
        sha256,
        _lock: staged_lock,
    })
}

/// Discard staging directories left by a crash before an intent existed.
fn discard_stale_staging(store: &Path, keep: Option<&str>) -> Result<()> {
    let mut removed = false;
    for e in fs::read_dir(store).map_err(io(store))? {
        let e = e.map_err(io(store))?;
        let name = e.file_name().to_string_lossy().into_owned();
        if name.starts_with(STAGING_PREFIX)
            && Some(name.as_str()) != keep
            && e.file_type().map_err(io(store))?.is_dir()
        {
            fs::remove_dir_all(e.path()).map_err(io(&e.path()))?;
            removed = true;
        }
    }
    if removed {
        fsync_dir(store)?;
    }
    Ok(())
}

/// Recover a recovery-pending admitted store in place (see the module
/// docs). The caller holds the store's in-process registration. On
/// refusal the store's bytes are unchanged. Returns `Ok(false)` when the
/// store turned out not to be pending under the lock.
pub(crate) fn recover_in_place(admitted: &Admitted, validate: Validate<'_>) -> Result<bool> {
    let store = &admitted.canonical;
    let original = FileLock::acquire(&admitted.database, true)?;
    if read_intent(store)?.is_some() {
        return Err(Error::RecoveryInterrupted {
            path: store.clone(),
        });
    }
    if !recovery_pending(&admitted.database)? {
        return Ok(false);
    }
    discard_stale_staging(store, None)?;
    let name = format!("{STAGING_PREFIX}{}", &envelope::random_id()?[..8]);
    let staging = store.join(&name);
    fs::create_dir(&staging).map_err(io(&staging))?;
    let recovered = match recover_into(admitted, &original, &staging, validate) {
        Ok(r) => r,
        Err(e) => {
            // Refusal: nothing of the attempt remains.
            let _ = fs::remove_dir_all(&staging);
            let _ = fsync_dir(store);
            return Err(e);
        }
    };
    fault_point(RecoveryFault::HangAfterStaged, "recovery-staged");
    let intent = Intent {
        version: 1,
        staging: name,
        recovered_sha256: recovered.sha256.clone(),
        store_uuid: admitted.envelope.store_uuid.clone(),
    };
    write_intent(store, &intent)?;
    fault_point(RecoveryFault::HangAfterIntent, "recovery-intent");
    finish(admitted, &intent, &original)?;
    drop(recovered);
    Ok(true)
}

/// Complete an interrupted publication of the store at canonical `store`
/// (roll forward). The caller holds the store's in-process registration.
pub(crate) fn finish_publication(store: &Path) -> Result<()> {
    let database = store.join(DATABASE_FILE);
    let current = FileLock::acquire(&database, true)?;
    let Some(intent) = read_intent(store)? else {
        return Ok(());
    };
    let staged = store.join(&intent.staging).join(DATABASE_FILE);
    let _staged_lock = if exists_regular(&staged)? {
        Some(FileLock::acquire(&staged, true)?)
    } else {
        None
    };
    let env_text = fs::read(store.join(envelope::ENVELOPE_FILE))
        .map_err(io(&store.join(envelope::ENVELOPE_FILE)))?;
    let env: envelope::Envelope =
        serde_json::from_slice(&env_text).map_err(|e| Error::Corrupt {
            path: store.join(envelope::ENVELOPE_FILE),
            reason: format!("envelope unreadable: {e}"),
        })?;
    if env.store_uuid != intent.store_uuid {
        return Err(Error::Corrupt {
            path: store.join(INTENT_FILE),
            reason: "recovery intent belongs to a different store".into(),
        });
    }
    let admitted = Admitted {
        path: store.to_path_buf(),
        canonical: store.to_path_buf(),
        envelope: env,
        database,
    };
    finish(&admitted, &intent, &current)
}

fn finish(admitted: &Admitted, intent: &Intent, current: &FileLock) -> Result<()> {
    let store = &admitted.canonical;
    let db = &admitted.database;
    let staging = store.join(&intent.staging);
    let originals = staging.join(ORIGINALS);
    let staged = staging.join(DATABASE_FILE);
    if exists_regular(&staged)? {
        if !originals.is_dir() {
            fs::create_dir(&originals).map_err(io(&originals))?;
        }
        for s in ARTIFACT_SUFFIXES {
            let from = sibling(db, s);
            if exists_regular(&from)? {
                let name = from.file_name().expect("artifact has a name");
                fs::rename(&from, originals.join(name)).map_err(io(&from))?;
            }
        }
        let kept = originals.join(DATABASE_FILE);
        if !exists_regular(&kept)? {
            fs::hard_link(db, &kept).map_err(io(&kept))?;
        }
        fsync_dir(&originals)?;
        fsync_dir(store)?;
        fault_point(
            RecoveryFault::HangAfterOriginalsMoved,
            "recovery-originals-moved",
        );
        fs::rename(&staged, db).map_err(io(db))?;
        fsync_dir(store)?;
        fault_point(RecoveryFault::HangAfterRenamed, "recovery-renamed");
    } else {
        // Already renamed in: the live database must be the validated copy.
        let sha = current.sha256()?;
        if sha != intent.recovered_sha256 {
            return Err(Error::Corrupt {
                path: db.clone(),
                reason: "database does not match the recovery intent; publication cannot be \
                         completed (originals are retained in the staging directory)"
                    .into(),
            });
        }
        for s in ARTIFACT_SUFFIXES.iter().take(3) {
            if exists_regular(&sibling(db, s))? {
                return Err(Error::Corrupt {
                    path: sibling(db, s),
                    reason: "unexpected recovery artifact after publication".into(),
                });
            }
        }
    }
    let intent_path = store.join(INTENT_FILE);
    fs::remove_file(&intent_path).map_err(io(&intent_path))?;
    fsync_dir(store)?;
    if staging.is_dir() {
        fs::remove_dir_all(&staging).map_err(io(&staging))?;
    }
    discard_stale_staging(store, None)?;
    fsync_dir(store)
}

/// A private recovered copy of a recovery-pending store, outside the store
/// directory (removed on drop). Used by read-only export: nothing is
/// published and the store's bytes are never modified.
pub(crate) struct PrivateCopy {
    dir: PathBuf,
    /// The recovered database file.
    pub(crate) database: PathBuf,
}

impl Drop for PrivateCopy {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.dir);
    }
}

/// Recover a private copy of `admitted` (shared lock on the original while
/// copying; excludes every writer, never modifies the store).
pub(crate) fn private_copy(admitted: &Admitted, validate: Validate<'_>) -> Result<PrivateCopy> {
    let dir = std::env::temp_dir().join(format!(
        "pim-recovery-export-{}",
        &envelope::random_id()?[..12]
    ));
    fs::create_dir(&dir).map_err(io(&dir))?;
    let copy = PrivateCopy {
        database: dir.join(DATABASE_FILE),
        dir,
    };
    {
        let original = FileLock::acquire(&admitted.database, false)?;
        original.copy_to(&copy.database)?;
        for s in REPLAY_SUFFIXES {
            let from = sibling(&admitted.database, s);
            if exists_regular(&from)? {
                fs::copy(&from, sibling(&copy.database, s)).map_err(io(&from))?;
            }
        }
    }
    validate(&copy.database).map_err(|e| refused(admitted, e))?;
    Ok(copy)
}
