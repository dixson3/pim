//! Document mode (contracts.md C10.1–C10.4, C10.6, C8.4, C8.5, C7.4):
//! operations on one instance `.edn` file, and source edits of a
//! definition file.
//!
//! Every mutating operation, in this order:
//!
//! 1. take an exclusive advisory lock (`std::fs::File::lock` family) on the
//!    sibling `<name>.edn.lock` (never deleted); waiting longer than
//!    [`FileOptions::lock_timeout`] is `lock_unavailable`;
//! 2. remove temp files left by a crashed writer (only a lock holder writes
//!    them, so under the lock every one is stale), re-read the file and, if
//!    [`FileOptions::expected_frontier`] is given, compare it with the
//!    file's revision (`revision_conflict`);
//! 3. resume (fresh writer-session replica, C10.6);
//! 4. apply the operation through the app's dispatch;
//! 5. export;
//! 6. write a temp file in the same directory, fsync it, rename it over the
//!    file, fsync the directory;
//! 7. release the lock.
//!
//! A failing step leaves the file's bytes unchanged (C8.4): validation
//! happens in memory and the file is only replaced by a complete, fsynced
//! temp file. An operation that changes nothing writes nothing.
//!
//! Replacing a file is not concurrency control by itself (C10.4): a writer
//! that skips the lock is unsupported. Read-only operations read the file
//! without the lock; the atomic rename means they always see a complete
//! committed document.

use std::fs::{File, OpenOptions, TryLockError};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use pim_core::Error;
use pim_document::{AppCatalog, Code, Diagnostic, EditOp, EditOutcome};

use super::persist::{ResumeOptions, resume_doc};
use super::{DocumentError, Instance, InstantiateOptions, export_instance, instantiate};

/// Default lock wait.
pub const DEFAULT_LOCK_TIMEOUT: Duration = Duration::from_secs(10);

/// Options for a file operation.
#[derive(Clone, Debug)]
pub struct FileOptions {
    /// How long to wait for the lock before `lock_unavailable`.
    pub lock_timeout: Duration,
    /// If given, the file's revision (C10.2) must equal it
    /// (`revision_conflict` otherwise). For a source `edit`, the expected
    /// source sha256 (`stale_document` otherwise).
    pub expected_frontier: Option<String>,
    /// Fault-injection hook for crash tests: called with the temp path
    /// after the temp file is written and fsynced, before the rename.
    #[doc(hidden)]
    pub before_rename: Option<fn(&Path)>,
}

impl Default for FileOptions {
    fn default() -> Self {
        FileOptions {
            lock_timeout: DEFAULT_LOCK_TIMEOUT,
            expected_frontier: None,
            before_rename: None,
        }
    }
}

impl FileOptions {
    /// With an expected revision.
    pub fn expecting(mut self, frontier: impl Into<String>) -> FileOptions {
        self.expected_frontier = Some(frontier.into());
        self
    }
}

/// What a mutating file operation committed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Committed {
    /// The file's revision before the operation.
    pub previous_frontier: String,
    /// The file's revision after it (equal when nothing changed).
    pub frontier: String,
    /// True if the file was replaced.
    pub written: bool,
}

fn diag(code: Code, msg: impl Into<String>, file: &Path) -> DocumentError {
    DocumentError::Diagnostics(vec![
        Diagnostic::error(code, None, msg).with_file(file.display().to_string()),
    ])
}

fn file_name(path: &Path) -> Result<String, DocumentError> {
    path.file_name()
        .and_then(|n| n.to_str())
        .map(str::to_string)
        .ok_or_else(|| Error::InvalidArgs(format!("{}: not a file path", path.display())).into())
}

fn parent(path: &Path) -> PathBuf {
    match path.parent() {
        Some(p) if !p.as_os_str().is_empty() => p.to_path_buf(),
        _ => PathBuf::from("."),
    }
}

/// The canonical path of a document: symlinks and `..` resolved, so every
/// name of one file shares one lock file, one temp directory and one rename
/// target. A path that does not exist yet (a new instance file) keeps its
/// file name under its canonicalized directory.
pub fn canonical_path(path: &Path) -> Result<PathBuf, DocumentError> {
    if std::fs::symlink_metadata(path).is_ok()
        && let Ok(p) = std::fs::canonicalize(path)
    {
        return Ok(p);
    }
    let dir = std::fs::canonicalize(parent(path)).map_err(Error::Io)?;
    Ok(dir.join(file_name(path)?))
}

/// The sibling lock file of `path`'s canonical path: `<name>.lock` (C10.1).
pub fn lock_path(path: &Path) -> Result<PathBuf, DocumentError> {
    let path = canonical_path(path)?;
    Ok(parent(&path).join(format!("{}.lock", file_name(&path)?)))
}

/// Temp-file prefix of [`write_new_atomic`]: never a match for
/// [`temp_prefix`], so [`clean_temps`] leaves it alone.
fn fmt_temp_prefix(path: &Path) -> Result<String, DocumentError> {
    Ok(format!(".{}.fmt-tmp-", file_name(path)?))
}

fn temp_prefix(path: &Path) -> Result<String, DocumentError> {
    Ok(format!(".{}.tmp-", file_name(path)?))
}

/// An exclusive advisory lock on a document's sibling lock file, released
/// on drop. The lock file itself is never deleted.
#[derive(Debug)]
pub struct DocLock {
    file: File,
}

impl Drop for DocLock {
    fn drop(&mut self) {
        let _ = self.file.unlock();
    }
}

/// Take the exclusive lock for `path`, waiting up to `timeout`.
pub fn lock(path: &Path, timeout: Duration) -> Result<DocLock, DocumentError> {
    let lp = lock_path(path)?;
    let file = OpenOptions::new()
        .create(true)
        .truncate(false)
        .read(true)
        .write(true)
        .open(&lp)
        .map_err(Error::Io)?;
    let start = Instant::now();
    loop {
        match file.try_lock() {
            Ok(()) => return Ok(DocLock { file }),
            Err(TryLockError::WouldBlock) if start.elapsed() < timeout => {
                std::thread::sleep(Duration::from_millis(5));
            }
            Err(TryLockError::WouldBlock) => {
                return Err(diag(
                    Code::LockUnavailable,
                    format!(
                        "{} is locked by another writer (waited {} ms)",
                        path.display(),
                        timeout.as_millis()
                    ),
                    path,
                ));
            }
            Err(TryLockError::Error(e)) => return Err(Error::Io(e).into()),
        }
    }
}

fn sync_dir(dir: &Path) -> Result<(), DocumentError> {
    #[cfg(unix)]
    File::open(dir)
        .and_then(|d| d.sync_all())
        .map_err(Error::Io)?;
    #[cfg(not(unix))]
    let _ = dir;
    Ok(())
}

/// Remove temp files a crashed writer left next to `path`. Call only while
/// holding the lock.
fn clean_temps(path: &Path) -> Result<(), DocumentError> {
    let prefix = temp_prefix(path)?;
    let Ok(entries) = std::fs::read_dir(parent(path)) else {
        return Ok(());
    };
    for e in entries.flatten() {
        if e.file_name()
            .to_str()
            .is_some_and(|n| n.starts_with(&prefix))
        {
            let _ = std::fs::remove_file(e.path());
        }
    }
    Ok(())
}

/// Write `bytes` to `path` atomically: temp file in the same directory,
/// fsync, rename, fsync the directory. Call only while holding the lock.
pub fn write_atomic(path: &Path, bytes: &[u8], opts: &FileOptions) -> Result<(), DocumentError> {
    let path = &canonical_path(path)?;
    let dir = parent(path);
    let mut rnd = [0u8; 8];
    getrandom::fill(&mut rnd).map_err(|e| Error::Internal(format!("temp name: {e}")))?;
    let tmp = dir.join(format!(
        "{}{}-{}",
        temp_prefix(path)?,
        std::process::id(),
        hex_of(&rnd)
    ));
    let mut f = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&tmp)
        .map_err(Error::Io)?;
    let written = f.write_all(bytes).and_then(|_| f.sync_all());
    drop(f);
    if let Err(e) = written {
        let _ = std::fs::remove_file(&tmp);
        return Err(Error::Io(e).into());
    }
    if let Some(hook) = opts.before_rename {
        hook(&tmp);
    }
    if let Err(e) = std::fs::rename(&tmp, path) {
        let _ = std::fs::remove_file(&tmp);
        return Err(Error::Io(e).into());
    }
    sync_dir(&dir)
}

/// Create `path` with `bytes` atomically and **without clobbering**: a temp
/// file in the same directory is written and fsynced, then hard-linked to
/// `path` (which fails if anything exists there, even a dangling symlink),
/// then removed. No lock file is created and no temp file is left behind.
/// An existing `path` is `destination_not_empty` and is left untouched; a
/// missing parent directory is `not_found`, naming `path`.
///
/// The temp file uses its own prefix (`.<name>.fmt-tmp-`), distinct from the
/// instance writer's `.<name>.tmp-`, so [`clean_temps`] (run by instance
/// writers under their lock) never removes a file this writer is still
/// linking. The cost: if the process dies between creating the temp file
/// and removing it, a `.<name>.fmt-tmp-<pid>-<hex>` file is left in the
/// directory; nothing cleans it automatically (it is never the target, so
/// it is harmless and can be deleted by hand).
pub fn write_new_atomic(path: &Path, bytes: &[u8]) -> Result<(), DocumentError> {
    let exists = || {
        DocumentError::Diagnostics(vec![Diagnostic::error(
            Code::DestinationNotEmpty,
            None,
            format!("{} already exists", path.display()),
        )])
    };
    if std::fs::symlink_metadata(path).is_ok() {
        return Err(exists());
    }
    let dir = std::fs::canonicalize(parent(path)).map_err(|e| match e.kind() {
        std::io::ErrorKind::NotFound => DocumentError::from(Error::NotFound(format!(
            "{}: parent directory does not exist",
            path.display()
        ))),
        _ => Error::Io(e).into(),
    })?;
    let target = dir.join(file_name(path)?);
    let mut rnd = [0u8; 8];
    getrandom::fill(&mut rnd).map_err(|e| Error::Internal(format!("temp name: {e}")))?;
    let tmp = dir.join(format!(
        "{}{}-{}",
        fmt_temp_prefix(&target)?,
        std::process::id(),
        hex_of(&rnd)
    ));
    let mut f = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&tmp)
        .map_err(Error::Io)?;
    let written = f.write_all(bytes).and_then(|_| f.sync_all());
    drop(f);
    let linked = written.and_then(|_| std::fs::hard_link(&tmp, &target));
    let _ = std::fs::remove_file(&tmp);
    match linked {
        Ok(()) => sync_dir(&dir),
        Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => Err(exists()),
        Err(e) => Err(Error::Io(e).into()),
    }
}

fn hex_of(b: &[u8]) -> String {
    b.iter().map(|x| format!("{x:02x}")).collect()
}

pub(crate) fn read(path: &Path) -> Result<Vec<u8>, DocumentError> {
    match pim_document::read_document_path(path) {
        Ok(b) => Ok(b),
        Err(pim_document::envelope::PathError::Diagnostic(d)) => {
            Err(DocumentError::Diagnostics(vec![d]))
        }
        Err(pim_document::envelope::PathError::Io(e))
            if e.kind() == std::io::ErrorKind::NotFound =>
        {
            Err(Error::NotFound(format!("{}: no such document", path.display())).into())
        }
        Err(pim_document::envelope::PathError::Io(e)) => Err(Error::Io(e).into()),
    }
}

fn with_file(e: DocumentError, path: &Path) -> DocumentError {
    match e {
        DocumentError::Diagnostics(mut ds) => {
            for d in &mut ds {
                if d.file.is_none() {
                    d.file = Some(path.display().to_string());
                }
            }
            DocumentError::Diagnostics(ds)
        }
        other => other,
    }
}

/// Read and resume an instance file without locking (read-only use:
/// `validate`, `show`, `ready`, `export`). Nothing is ever written back.
pub fn open_instance(path: &Path, opts: &ResumeOptions) -> Result<Instance, DocumentError> {
    let bytes = read(path)?;
    super::resume(&bytes, opts).map_err(|e| with_file(e, path))
}

/// Instantiate a definition into a **new** instance file `out` (C5.4):
/// under `out`'s lock, an existing `out` is `destination_not_empty` and is
/// left unchanged. Returns the instance as written.
pub fn instantiate_file(
    definition: &[u8],
    catalog: &AppCatalog,
    opts: &InstantiateOptions,
    out: &Path,
    fopts: &FileOptions,
) -> Result<Instance, DocumentError> {
    pim_document::check_extension(out).map_err(|d| DocumentError::Diagnostics(vec![d]))?;
    let out = &canonical_path(out)?;
    let _lock = lock(out, fopts.lock_timeout)?;
    clean_temps(out)?;
    if out.exists() {
        return Err(diag(
            Code::DestinationNotEmpty,
            format!(
                "{} already exists; instantiate always creates a new instance file",
                out.display()
            ),
            out,
        ));
    }
    let inst = instantiate(definition, catalog, opts)?;
    let bytes = export_instance(&inst)?;
    write_atomic(out, &bytes, fopts)?;
    Ok(inst)
}

/// Run a mutating operation `f` on the instance file `path` (module docs,
/// steps 1–7). `f`'s error, or any later failure, leaves the file
/// unchanged. Returns `f`'s result and what was committed.
pub fn with_instance<T>(
    path: &Path,
    ropts: &ResumeOptions,
    fopts: &FileOptions,
    f: impl FnOnce(&mut Instance) -> Result<T, DocumentError>,
) -> Result<(T, Committed), DocumentError> {
    let path = &canonical_path(path)?;
    let _lock = lock(path, fopts.lock_timeout)?;
    clean_temps(path)?;
    let bytes = read(path)?;
    let doc = pim_document::read_instance(&bytes)
        .map_err(|d| with_file(DocumentError::Diagnostics(vec![d]), path))?;
    if let Some(want) = &fopts.expected_frontier
        && *want != doc.frontier
    {
        return Err(diag(
            Code::RevisionConflict,
            format!(
                "{} is at revision {}, not the expected {want}",
                path.display(),
                doc.frontier
            ),
            path,
        ));
    }
    let previous_frontier = doc.frontier.clone();
    let previous_header = doc.header.clone();
    let mut inst = resume_doc(doc, ropts).map_err(|e| with_file(e, path))?;
    let out = f(&mut inst)?;
    // Write from the change set, never from a byte comparison: a no-op on a
    // valid but non-canonical file leaves its bytes alone (explicit
    // `export` is the canonical rewrite).
    let record = super::persist::lineage_of(&inst.store)?;
    let written = inst.frontier() != previous_frontier
        || record.instance_id != previous_header.id
        || record.definition != previous_header.definition;
    if written {
        let new_bytes = export_instance(&inst)?;
        write_atomic(path, &new_bytes, fopts)?;
    }
    Ok((
        out,
        Committed {
            previous_frontier,
            frontier: inst.frontier(),
            written,
        },
    ))
}

/// Localized source edit of a definition file (C8.5, C7.4): under the
/// file's lock, re-read it, check `expected_sha256` (`stale_document`),
/// patch and verify ([`pim_document::edit_definition`]), then replace the
/// file atomically. On any error the file is unchanged.
pub fn edit_file(
    path: &Path,
    expected_sha256: Option<&str>,
    catalog: &AppCatalog,
    edits: &[EditOp],
    fopts: &FileOptions,
) -> Result<EditOutcome, DocumentError> {
    let path = &canonical_path(path)?;
    let _lock = lock(path, fopts.lock_timeout)?;
    clean_temps(path)?;
    let bytes = read(path)?;
    let outcome = pim_document::edit_definition(&bytes, expected_sha256, catalog, edits)
        .map_err(|ds| with_file(DocumentError::Diagnostics(ds), path))?;
    write_atomic(path, outcome.text.as_bytes(), fopts)?;
    Ok(outcome)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// An instance writer's `clean_temps` never removes the format
    /// writer's in-flight temp file.
    #[test]
    fn clean_temps_spares_the_format_writer() {
        let dir = tempfile::tempdir().unwrap();
        let target = dir.path().join("c.edn");
        let fmt_tmp = dir
            .path()
            .join(format!("{}1-ab", fmt_temp_prefix(&target).unwrap()));
        let inst_tmp = dir
            .path()
            .join(format!("{}1-ab", temp_prefix(&target).unwrap()));
        std::fs::write(&fmt_tmp, b"x").unwrap();
        std::fs::write(&inst_tmp, b"x").unwrap();
        clean_temps(&target).unwrap();
        assert!(fmt_tmp.exists());
        assert!(!inst_tmp.exists());
    }

    #[test]
    fn write_new_atomic_leaves_only_the_target() {
        let dir = tempfile::tempdir().unwrap();
        let target = dir.path().join("c.edn");
        write_new_atomic(&target, b"abc").unwrap();
        assert_eq!(std::fs::read(&target).unwrap(), b"abc");
        let names: Vec<_> = std::fs::read_dir(dir.path())
            .unwrap()
            .map(|e| e.unwrap().file_name())
            .collect();
        assert_eq!(names, ["c.edn"]);
        // Missing parent: not_found naming the path; nothing created.
        let missing = dir.path().join("nope").join("c.edn");
        let e = write_new_atomic(&missing, b"abc").unwrap_err();
        let DocumentError::Core(Error::NotFound(m)) = &e else {
            panic!("{e:?}")
        };
        assert_eq!(
            m,
            &format!("{}: parent directory does not exist", missing.display())
        );
        assert!(!dir.path().join("nope").exists());
    }
}
