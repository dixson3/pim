//! Frozen instances (plan edn-native-pim P4; contracts.md C7.5, C9.6,
//! C10.5, C11.2–C11.5): an instance's journal restored **verbatim** into a
//! SQLite store, which is then its authority, and operated on through the
//! same app dispatch as a document instance.
//!
//! * [`restore`] runs the full C11.3 check order on an `:instance`
//!   document: steps 1–8 ([`pim_document::read_instance`]) and step 9
//!   (closure) never read the destination, so a bad document gets the same
//!   code whatever the destination holds and the destination is not even
//!   opened. Only then is step 10 (C11.5) evaluated, inside one restore
//!   transaction ([`SqliteJournal::restore`]):
//!   - an **existing** path must be admitted as a recognised current store
//!     by the existing safe-open rules ([`SqliteJournal::open_existing_waiting`]);
//!     `restore_conflict` and `destination_not_empty` leave it unchanged and
//!     `already_restored` writes nothing;
//!   - an **absent** path is never created half-way: the store is created
//!     (exclusive create) and filled under a sibling temporary name, closed,
//!     then published with a no-clobber `hard_link`. A crash leaves the
//!     path absent or fully restored. A concurrent restorer that loses the
//!     publish race compares against the winner's complete store and gets
//!     `already_restored` or the C11.5 refusal.
//! * [`freeze`] restores an in-memory [`Instance`] by way of its canonical
//!   export (so C11.6 representability is enforced, and the stored iotas
//!   are exactly the ones an instance file would hold); [`freeze_file`]
//!   restores an instance file read under its document lock. The source
//!   file is never written (C7.5).
//! * [`open_frozen`] reads a frozen store into a private memory projection
//!   (read-only use: `show`, `ready`, export). [`export_frozen`] and
//!   [`export_frozen_definition`] export it; the instance export is
//!   byte-identical to the document that was restored when nothing changed.
//! * [`with_frozen`] runs one operation under one SQLite write transaction
//!   (`BEGIN IMMEDIATE`, C10.5): catch-up replay of the whole store, the
//!   closure check, an optional revision check, the operation through
//!   [`Instance`] app dispatch (validation), then appending exactly the new
//!   iotas. Separate handles and processes therefore serialize; the second
//!   claimer sees the first claim. Every writer session has a fresh replica
//!   and the clock continues above the restored maximum (C4.7, C11.4).
//!
//! The source instance file stays byte-unchanged and is no longer
//! authoritative; writing both forks the instance (C7.5).

use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::time::Duration;

use pim_core::{Error, Journal, Namespace};
use pim_document::instance::{
    CONFIG_NS, InstanceDoc, InstanceHeader, Section, frontier, lineage_record,
};
use pim_document::{Code, Diagnostic};
use pim_sqlite::{RestoreOutcome, RestoreSection, SqliteJournal};

use super::file::{self, Committed};
use super::persist::{ResumeOptions, resume_doc};
use super::{DocumentError, Instance, export_definition, export_instance};

/// Default wait for another writer's SQLite write lock (`lock_unavailable`).
pub const DEFAULT_BUSY_TIMEOUT: Duration = Duration::from_secs(10);

/// What a restore did.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RestoreStatus {
    /// The destination was empty; the instance was written (C11.5 a).
    Restored,
    /// The destination already held exactly this instance; nothing was
    /// written (C11.5 c).
    AlreadyRestored,
}

impl RestoreStatus {
    /// `restored` / `already_restored`.
    pub fn as_str(self) -> &'static str {
        match self {
            RestoreStatus::Restored => "restored",
            RestoreStatus::AlreadyRestored => "already_restored",
        }
    }
}

/// The result of [`restore`] / [`freeze`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RestoreReport {
    /// Restored or already restored.
    pub status: RestoreStatus,
    /// Instance id (from the journal lineage record).
    pub instance_id: String,
    /// The user namespace.
    pub namespace: String,
    /// Events in the instance (all namespaces).
    pub events: usize,
    /// The instance revision (C10.2).
    pub frontier: String,
}

/// Options for [`with_frozen`].
#[derive(Clone, Debug)]
pub struct FrozenOptions {
    /// How long to wait for another writer before `lock_unavailable`.
    pub busy_timeout: Duration,
    /// If given, the store's revision must equal it (`revision_conflict`).
    pub expected_frontier: Option<String>,
}

impl Default for FrozenOptions {
    fn default() -> Self {
        FrozenOptions {
            busy_timeout: DEFAULT_BUSY_TIMEOUT,
            expected_frontier: None,
        }
    }
}

fn one(code: Code, msg: impl Into<String>, at: &Path) -> DocumentError {
    DocumentError::Diagnostics(vec![
        Diagnostic::error(code, None, msg).with_file(at.display().to_string()),
    ])
}

/// Map a SQLite lock wait onto the document code (§D: `db_busy`).
fn busy(e: Error, db: &Path) -> DocumentError {
    match e {
        Error::DbBusy(m) => one(
            Code::LockUnavailable,
            format!("{} is locked by another writer: {m}", db.display()),
            db,
        ),
        e => e.into(),
    }
}

fn sections_from(journal: &impl Journal) -> Result<Vec<Section>, Error> {
    let mut names = journal.namespaces()?;
    names.sort_by_key(|n| (n.as_str() != CONFIG_NS, n.as_str().to_string()));
    names
        .into_iter()
        .map(|ns| {
            Ok(Section {
                iotas: journal.replay(&ns)?,
                ns: ns.as_str().to_string(),
            })
        })
        .collect()
}

/// A frozen store's journal as an instance document (header = the journal's
/// lineage view). Integrity of the rows rests on the store's strict decode;
/// the closure is checked by [`resume_doc`].
fn doc_from(journal: &impl Journal, db: &Path) -> Result<InstanceDoc, DocumentError> {
    let sections = sections_from(journal)?;
    if sections.is_empty() {
        return Err(one(
            Code::IncompleteClosure,
            format!("{} holds no instance (the store is empty)", db.display()),
            db,
        ));
    }
    let config: &[pim_core::Iota] = sections
        .iter()
        .find(|s| s.ns == CONFIG_NS)
        .map_or(&[], |s| s.iotas.as_slice());
    let record = match lineage_record(config) {
        Ok(Some(r)) => r,
        Ok(None) => {
            return Err(one(
                Code::IncompleteClosure,
                format!("{} records no instance lineage", db.display()),
                db,
            ));
        }
        Err(m) => {
            return Err(one(
                Code::IncompleteClosure,
                format!("instance lineage: {m}"),
                db,
            ));
        }
    };
    let rev = frontier(sections.iter().map(|s| (s.ns.as_str(), s.iotas.as_slice())));
    Ok(InstanceDoc {
        header: InstanceHeader {
            id: record.instance_id,
            definition: record.definition,
            frontier: rev.clone(),
        },
        sections,
        frontier: rev,
        source_hash: String::new(),
    })
}

fn attach(e: DocumentError, at: &Path) -> DocumentError {
    match e {
        DocumentError::Diagnostics(mut ds) => {
            for d in &mut ds {
                if d.file.is_none() {
                    d.file = Some(at.display().to_string());
                }
            }
            DocumentError::Diagnostics(ds)
        }
        other => other,
    }
}

/// Restore an `:instance` document into the SQLite store at `db` (C11.2,
/// C11.3 steps 1–10, C11.5). See the module docs. The destination is a new
/// path (created exclusively) or an existing valid store; anything else is
/// refused by the safe-open rules before any write.
pub fn restore(bytes: &[u8], db: &Path) -> Result<RestoreReport, DocumentError> {
    restore_with(bytes, db, || Ok(()))
}

/// [`restore`] with a fault-injection hook run inside the restore
/// transaction after every iota is appended, before the commit.
#[doc(hidden)]
pub fn restore_with(
    bytes: &[u8],
    db: &Path,
    before_commit: impl FnOnce() -> pim_core::Result<()>,
) -> Result<RestoreReport, DocumentError> {
    // Steps 1–8: document-local.
    let doc =
        pim_document::read_instance(bytes).map_err(|d| DocumentError::Diagnostics(vec![d]))?;
    // Step 9: closure (on a private memory copy; nothing is kept).
    let probe = resume_doc(doc.clone(), &ResumeOptions::new("restore"))?;
    let namespace = probe.namespace().to_string();
    drop(probe);
    let sections: Vec<RestoreSection> = doc
        .sections
        .iter()
        .map(|s| RestoreSection {
            ns: Namespace::new(s.ns.as_str()),
            iotas: s.iotas.clone(),
        })
        .collect();
    // Step 10. An absent destination is built under a sibling temporary
    // name and published without clobbering (`publish_new`), so a crash
    // leaves the final path absent or fully restored, and a concurrent
    // restorer that loses the publish race compares against the winner's
    // complete store below.
    let mut before_commit = Some(before_commit);
    if std::fs::symlink_metadata(db).is_err() {
        let hook = before_commit.take().expect("unused");
        if let Some(out) = publish_new(db, &sections, hook)? {
            return report(out, db, &doc, namespace);
        }
        // Lost the publish race: the path now holds the winner's store.
    }
    clean_published_temps(db);
    // The existing safe-open path for an existing file.
    let mut journal = SqliteJournal::open_existing_waiting(db, DEFAULT_BUSY_TIMEOUT)?;
    journal.set_busy_timeout(DEFAULT_BUSY_TIMEOUT)?;
    let out = journal
        .restore_with(&sections, || match before_commit.take() {
            Some(h) => h(),
            None => Ok(()),
        })
        .map_err(|e| busy(e, db))?;
    report(out, db, &doc, namespace)
}

/// Map a backend outcome onto the restore result (C11.5).
fn report(
    out: RestoreOutcome,
    db: &Path,
    doc: &InstanceDoc,
    namespace: String,
) -> Result<RestoreReport, DocumentError> {
    let status = match out {
        RestoreOutcome::Restored { .. } => RestoreStatus::Restored,
        RestoreOutcome::AlreadyRestored => RestoreStatus::AlreadyRestored,
        RestoreOutcome::Conflict {
            ns,
            lamport,
            replica,
        } => {
            return Err(one(
                Code::RestoreConflict,
                format!(
                    "{} already holds event ({lamport}, {replica}) of `{ns}` with different \
                     content; the store is unchanged",
                    db.display()
                ),
                db,
            ));
        }
        RestoreOutcome::NotEmpty { iotas } => {
            return Err(one(
                Code::DestinationNotEmpty,
                format!(
                    "{} already holds {iotas} other event(s); restore writes only into an empty \
                     store (merge is not supported); the store is unchanged",
                    db.display()
                ),
                db,
            ));
        }
    };
    Ok(RestoreReport {
        status,
        instance_id: doc.header.id.clone(),
        namespace,
        events: doc.event_count(),
        frontier: doc.frontier.clone(),
    })
}

const TEMP_TAG: &str = ".restore-";

/// `.<name>.restore-` : the prefix of a destination's temporary names.
fn temp_prefix(db: &Path) -> Result<(PathBuf, String), DocumentError> {
    let name = db
        .file_name()
        .and_then(|n| n.to_str())
        .ok_or_else(|| Error::InvalidArgs(format!("{}: not a file path", db.display())))?;
    let parent = match db.parent() {
        Some(p) if !p.as_os_str().is_empty() => p.to_path_buf(),
        _ => PathBuf::from("."),
    };
    Ok((parent, format!(".{name}{TEMP_TAG}")))
}

fn remove_with_sidecars(p: &Path) {
    for suffix in ["", "-wal", "-shm", "-journal"] {
        let mut s = p.as_os_str().to_owned();
        s.push(suffix);
        let _ = std::fs::remove_file(PathBuf::from(s));
    }
}

fn has_sidecars(p: &Path) -> bool {
    ["-wal", "-shm", "-journal"].iter().any(|suffix| {
        let mut s = p.as_os_str().to_owned();
        s.push(suffix);
        std::fs::symlink_metadata(PathBuf::from(s)).is_ok()
    })
}

#[cfg(unix)]
fn same_inode(a: &std::fs::Metadata, b: &std::fs::Metadata) -> bool {
    use std::os::unix::fs::MetadataExt;
    a.dev() == b.dev() && a.ino() == b.ino()
}

#[cfg(not(unix))]
fn same_inode(_: &std::fs::Metadata, _: &std::fs::Metadata) -> bool {
    false
}

/// Remove temporary names left by a restorer that crashed **after**
/// publishing: only names that are the very same file as `db` (a second
/// hard link to the published store). A temporary name that is not `db`
/// may belong to a restorer still running; it is never touched.
fn clean_published_temps(db: &Path) {
    let Ok((parent, prefix)) = temp_prefix(db) else {
        return;
    };
    let Ok(target) = std::fs::metadata(db) else {
        return;
    };
    let Ok(entries) = std::fs::read_dir(&parent) else {
        return;
    };
    for e in entries.flatten() {
        let name = e.file_name();
        let Some(n) = name.to_str() else { continue };
        if !n.starts_with(&prefix) || !n.ends_with(".tmp") {
            continue;
        }
        let p = parent.join(n);
        if std::fs::symlink_metadata(&p).is_ok_and(|m| m.is_file() && same_inode(&m, &target))
            && !has_sidecars(&p)
        {
            let _ = std::fs::remove_file(&p);
        }
    }
}

/// Restore into a **new** store at the absent path `db`, atomically:
///
/// 1. create a store under a fresh sibling name `.<name>.restore-<uuid>.tmp`
///    (the existing exclusive-create path) and restore into it; the hook
///    runs inside that transaction;
/// 2. close it and require that no WAL / SHM / rollback sidecar remains
///    (everything is in the main file);
/// 3. publish with `hard_link(temp, db)`, which never replaces an existing
///    name, fsync the directory, then remove the temporary name.
///
/// Any failure before step 3 removes the temporary store; the final path
/// was never created. `Ok(None)`: another restorer published `db` first
/// (the temporary store is removed and the caller compares against the
/// winner's complete store). A crash leaves `db` absent (plus a stale
/// temporary name, which is not cleaned automatically because it cannot be
/// told apart from a running restorer) or fully restored (plus, at worst,
/// a second link to it, removed by [`clean_published_temps`]).
fn publish_new(
    db: &Path,
    sections: &[RestoreSection],
    before_commit: impl FnOnce() -> pim_core::Result<()>,
) -> Result<Option<RestoreOutcome>, DocumentError> {
    let (parent, prefix) = temp_prefix(db)?;
    let tmp = parent.join(format!("{prefix}{}.tmp", super::new_uuid_v4()?));
    let built = (|| -> Result<RestoreOutcome, DocumentError> {
        let mut j = SqliteJournal::create_new(&tmp)?;
        j.set_busy_timeout(DEFAULT_BUSY_TIMEOUT)?;
        let out = j
            .restore_with(sections, before_commit)
            .map_err(|e| busy(e, db))?;
        drop(j);
        if has_sidecars(&tmp) {
            return Err(Error::Internal(format!(
                "{}: SQLite sidecars remained after close; not published",
                tmp.display()
            ))
            .into());
        }
        Ok(out)
    })();
    let out = match built {
        Ok(out) => out,
        Err(e) => {
            remove_with_sidecars(&tmp);
            return Err(e);
        }
    };
    let linked = std::fs::hard_link(&tmp, db);
    let _ = std::fs::remove_file(&tmp);
    match linked {
        Ok(()) => {
            if let Ok(d) = std::fs::File::open(&parent) {
                let _ = d.sync_all();
            }
            Ok(Some(out))
        }
        Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => Ok(None),
        Err(e) => Err(Error::Io(e).into()),
    }
}

/// Freeze an in-memory instance into the SQLite store at `db`: [`restore`]
/// of its canonical instance export (C11.6 representability applies:
/// `nonrepresentable_value` refuses before the store is opened).
pub fn freeze(inst: &Instance, db: &Path) -> Result<RestoreReport, DocumentError> {
    restore(&export_instance(inst)?, db)
}

/// Freeze an instance **file** into the SQLite store at `db`: the file is
/// read under its document lock (so no document-mode writer is mid-commit)
/// and never written (C7.5).
pub fn freeze_file(
    path: &Path,
    db: &Path,
    lock_timeout: Duration,
) -> Result<RestoreReport, DocumentError> {
    let path = &file::canonical_path(path)?;
    let _lock = file::lock(path, lock_timeout)?;
    let bytes = file::read(path)?;
    restore(&bytes, db).map_err(|e| attach(e, path))
}

/// Open the frozen store at `db` (an existing store only) as a private
/// in-memory instance for read-only use. A writer session id is still
/// assigned (`opts.replica`), but nothing done to the returned instance is
/// written back; use [`with_frozen`] to change the store.
pub fn open_frozen(db: &Path, opts: &ResumeOptions) -> Result<Instance, DocumentError> {
    let journal = SqliteJournal::open_existing_waiting(db, DEFAULT_BUSY_TIMEOUT)?;
    let doc = doc_from(&journal, db)?;
    resume_doc(doc, opts).map_err(|e| attach(e, db))
}

/// The canonical instance export of the frozen store at `db` (C11.1).
pub fn export_frozen(db: &Path) -> Result<Vec<u8>, DocumentError> {
    export_instance(&open_frozen(db, &ResumeOptions::new("export"))?)
}

/// A reusable `:definition` snapshot of the frozen store at `db` (no
/// history, no ids; distinct from [`export_frozen`]).
pub fn export_frozen_definition(db: &Path) -> Result<Vec<u8>, DocumentError> {
    export_definition(&open_frozen(db, &ResumeOptions::new("export"))?)
}

/// Run a mutating operation `f` on the frozen store at `db` under one
/// SQLite write transaction (module docs). `f`'s error, or any later one,
/// rolls everything back. Returns `f`'s result and what was committed.
pub fn with_frozen<T>(
    db: &Path,
    ropts: &ResumeOptions,
    fopts: &FrozenOptions,
    f: impl FnOnce(&mut Instance) -> Result<T, DocumentError>,
) -> Result<(T, Committed), DocumentError> {
    let mut journal = SqliteJournal::open_existing_waiting(db, fopts.busy_timeout)?;
    journal.set_busy_timeout(fopts.busy_timeout)?;
    // The closure's own error type cannot cross `write_transaction`; it is
    // parked here and a sentinel core error rolls the transaction back.
    let failure: RefCell<Option<DocumentError>> = RefCell::new(None);
    let fail = |e: DocumentError| {
        *failure.borrow_mut() = Some(e);
        Error::Internal("frozen operation failed; rolled back".into())
    };
    let res = journal.write_transaction(|tx| {
        // Catch-up replay under the write lock.
        let doc = doc_from(&*tx, db).map_err(fail)?;
        let previous_frontier = doc.frontier.clone();
        if let Some(want) = &fopts.expected_frontier
            && *want != previous_frontier
        {
            return Err(fail(one(
                Code::RevisionConflict,
                format!(
                    "{} is at revision {previous_frontier}, not the expected {want}",
                    db.display()
                ),
                db,
            )));
        }
        let mut inst = resume_doc(doc, ropts)
            .map_err(|e| attach(e, db))
            .map_err(fail)?;
        let before = inst.store().journal().clone();
        // Validate and apply through the app dispatch (memory projection).
        let out = f(&mut inst).map_err(fail)?;
        // Append exactly the new iotas, namespace by namespace.
        let after = inst.store().journal();
        for ns in after.namespaces()? {
            let old = before.replay(&ns)?;
            let new = after.replay(&ns)?;
            if new.len() < old.len() || new[..old.len()] != old[..] {
                return Err(Error::Internal(format!(
                    "frozen operation rewrote history of `{ns}`; rolled back"
                )));
            }
            tx.append(&ns, &new[old.len()..])?;
        }
        let written = tx.appended() > 0;
        Ok((
            out,
            Committed {
                previous_frontier,
                frontier: inst.frontier(),
                written,
            },
        ))
    });
    match res {
        Ok(v) => Ok(v),
        Err(e) => match failure.into_inner() {
            Some(doc_err) => Err(doc_err),
            None => Err(busy(e, db)),
        },
    }
}
