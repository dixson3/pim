//! Frozen instances (plan edn-native-pim P4; contracts.md C7.5, C9.6,
//! C10.5, C11.2–C11.5; plan `ladybugdb-option-b` step `app-documents`): an
//! instance's journal restored **verbatim** into a persistent LadybugDB
//! store, which is then its authority, and operated on through the same
//! app dispatch as a document instance.
//!
//! * [`restore`] runs the full C11.3 check order on an `:instance`
//!   document: steps 1–8 ([`pim_document::read_instance`]) and step 9
//!   (closure) never read the destination, so a bad document gets the same
//!   code whatever the destination holds and the destination is not even
//!   opened. Only then is step 10 (C11.5) evaluated:
//!   - an **absent** path is never created half-way: a new store is built
//!     and filled in a private staging directory, then published with the
//!     crash-safe no-clobber protocol. New frozen stores are
//!     journal-authority stores: the events become **one** import command
//!     of the Git command journal, then the derived native graph is
//!     materialized ([`pim_ladybug::LadybugStore::create_journal_from_events`]).
//!     Existing legacy native-authoritative frozen stores are still read and
//!     written in their own format and never converted. A crash leaves
//!     the path absent or fully restored. A concurrent restorer that loses
//!     the publication race compares against the winner's complete store
//!     and gets `already_restored` or the C11.5 refusal;
//!   - an **existing** path must be admitted as a current LadybugDB store
//!     by the safe-open rules ([`pim_ladybug::envelope::inspect`]), and is
//!     handled under the owner protocol's **exclusive maintenance** lock
//!     ([`pim_owner::owner::exclusive_maintenance`]: no owner can start or
//!     run meanwhile; a live owner is `lock_unavailable`). The destination
//!     is compared through a **read-only** native open: `restore_conflict`,
//!     `destination_not_empty` and `already_restored` never open it
//!     writable, so its bytes stay unchanged. Only an empty store is opened
//!     writable and filled in **one** native transaction (all or nothing);
//!   - an existing **SQLite** frozen store (the pre-LadybugDB format, now
//!     retired) is refused `unsupported` with guidance and left unchanged,
//!     by every frozen operation; it is never opened, converted or replaced.
//! * [`freeze`] restores an in-memory [`Instance`] by way of its canonical
//!   export (so C11.6 representability is enforced, and the stored events
//!   are exactly the ones an instance file would hold); [`freeze_file`]
//!   restores an instance file read under its document lock. The source
//!   file is never written (C7.5).
//! * [`open_frozen`] reads a frozen store (one consistent read-only export
//!   under the exclusive lock) into a private memory projection (read-only
//!   use: `show`, `ready`, export). [`export_frozen`] and
//!   [`export_frozen_definition`] export it; the instance export is
//!   byte-identical to the document that was restored when nothing changed.
//! * [`with_frozen`] runs one operation under the exclusive lock (the
//!   analogue of SQLite's `BEGIN IMMEDIATE`, C10.5): catch-up of the whole
//!   store, the closure check, an optional revision check, the operation
//!   through [`Instance`] app dispatch (validation), then importing exactly
//!   the new original events in one native transaction (never re-stamped;
//!   actors and the writer-session replica preserved). Separate handles and
//!   processes therefore serialize; the second claimer sees the first
//!   claim. Every writer session has a fresh replica and the clock
//!   continues above the restored maximum (C4.7, C11.4). An operation that
//!   writes nothing never opens the store writable.
//!
//! The source instance file stays byte-unchanged and is no longer
//! authoritative; writing both forks the instance (C7.5). Nothing here
//! writes the document after a freeze: there is no second authority.

use std::collections::BTreeMap;
use std::path::Path;
use std::time::Duration;

use pim_core::{Error, Iota, Journal, MemoryJournal, Namespace};
use pim_document::instance::{
    CONFIG_NS, InstanceDoc, InstanceHeader, Section, frontier, lineage_record,
};
use pim_document::{Code, Diagnostic};
use pim_ladybug::{EngineConfig, Export, LadybugStore};
use pim_owner::OwnerError;

use super::file::{self, Committed};
use super::persist::{ResumeOptions, resume_doc};
use super::{DocumentError, Instance, export_definition, export_instance};

/// Default wait for another writer (`lock_unavailable`).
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

pub(crate) fn one(code: Code, msg: impl Into<String>, at: &Path) -> DocumentError {
    DocumentError::Diagnostics(vec![
        Diagnostic::error(code, None, msg).with_file(at.display().to_string()),
    ])
}

/// Map a writer-lock wait onto the document code (§D: `db_busy`).
pub(crate) fn busy(e: Error, db: &Path) -> DocumentError {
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
pub(crate) fn doc_from(journal: &impl Journal, db: &Path) -> Result<InstanceDoc, DocumentError> {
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

pub(crate) fn attach(e: DocumentError, at: &Path) -> DocumentError {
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

// ---- destinations -----------------------------------------------------------

/// What a frozen-store path currently holds (decided from bytes only).
enum Dest {
    /// Nothing at the path.
    Absent,
    /// A pre-LadybugDB SQLite frozen store (retired: refused unchanged).
    Sqlite,
    /// Anything else: must be admitted as a LadybugDB store.
    Ladybug,
}

const SQLITE_MAGIC: &[u8; 16] = b"SQLite format 3\0";

fn dest_of(db: &Path) -> Dest {
    let Ok(meta) = std::fs::symlink_metadata(db) else {
        return Dest::Absent;
    };
    // Follow a symlink only to classify; admission re-checks it.
    let file = if meta.file_type().is_symlink() {
        std::fs::metadata(db).map(|m| m.is_file()).unwrap_or(false)
    } else {
        meta.is_file()
    };
    if file {
        let mut head = [0u8; 16];
        if let Ok(mut f) = std::fs::File::open(db)
            && std::io::Read::read_exact(&mut f, &mut head).is_ok()
            && &head == SQLITE_MAGIC
        {
            return Dest::Sqlite;
        }
    }
    Dest::Ladybug
}

/// The refusal for a retired SQLite frozen store at `db` (never opened).
fn retired_sqlite(db: &Path) -> DocumentError {
    Error::Unsupported(format!(
        "frozen store {} is a pre-LadybugDB SQLite store; SQLite is retired and the file is \
         unchanged. Export it with a pim release that still reads SQLite (`pim doc export \
         --frozen`) and restore the exported instance into a new frozen store (`pim doc \
         restore`)",
        db.display()
    ))
    .into()
}

fn engine() -> EngineConfig {
    EngineConfig::default()
}

/// Consistent original-event export of an admitted frozen store under the
/// exclusive lock. A journal-authority store (the format new frozen stores
/// are created in) is read from one captured head of its Git command
/// journal, never from the derived native graph; an existing legacy
/// native-authoritative frozen store keeps its read-only native export and
/// is never converted.
fn read_frozen_export(store: &Path) -> Result<Export, pim_ladybug::Error> {
    if LadybugStore::is_journal_store(store) {
        return LadybugStore::read_journal_export(store).map(|(e, _)| e);
    }
    LadybugStore::read_export(store, &engine())
}

/// Writable open of an admitted frozen store in its own format. A
/// journal-authority store's import is one atomic import command envelope
/// published to the journal before materialization.
fn open_frozen_live(store: &Path) -> Result<LadybugStore, pim_ladybug::Error> {
    if LadybugStore::is_journal_store(store) {
        return LadybugStore::open_journal(store, &engine());
    }
    LadybugStore::open(store, &engine())
}

/// Map a pim-ladybug error onto the document error envelope.
fn store_err(e: pim_ladybug::Error, db: &Path) -> DocumentError {
    busy(e.into(), db)
}

/// Map an owner-protocol error: a live owner, or a startup lock held past
/// the wait, is `lock_unavailable` (the store is in use; nothing changed).
fn owner_err(e: OwnerError, db: &Path) -> DocumentError {
    match e {
        OwnerError::AlreadyOwned { pid, .. } => one(
            Code::LockUnavailable,
            format!(
                "{} is served by a live owner (pid {}); stop it (`pim owner stop --store-dir \
                 {}`) before frozen-document operations",
                db.display(),
                pid.map_or_else(|| "?".to_string(), |p| p.to_string()),
                db.display()
            ),
            db,
        ),
        OwnerError::Timeout(m) | OwnerError::Busy(m) => one(
            Code::LockUnavailable,
            format!("{} is locked by another writer: {m}", db.display()),
            db,
        ),
        OwnerError::Store(e) => store_err(e, db),
        e => busy(e.into(), db),
    }
}

/// Run `f` on the admitted store directory under the owner protocol's
/// exclusive maintenance lock (startup + lifetime locks, bounded wait).
fn exclusive<T>(
    db: &Path,
    wait: Duration,
    f: impl FnOnce(&Path) -> Result<T, DocumentError>,
) -> Result<T, DocumentError> {
    let runtime = pim_owner::Runtime::from_env().map_err(|e| owner_err(e, db))?;
    let mut inner: Option<Result<T, DocumentError>> = None;
    pim_owner::owner::exclusive_maintenance(db, &runtime, wait, |paths| {
        inner = Some(f(&paths.store));
        Ok(())
    })
    .map_err(|e| owner_err(e, db))?;
    inner.expect("ran under the lock")
}

fn export_journal(export: &Export) -> Result<MemoryJournal, DocumentError> {
    let mut j = MemoryJournal::new();
    for (ns, iotas) in &export.namespaces {
        j.append(ns, iotas)?;
    }
    Ok(j)
}

// ---- restore ------------------------------------------------------------------

/// The C11.5 comparison of a destination with the restore set.
enum Outcome {
    Restored,
    AlreadyRestored,
    Conflict {
        ns: Namespace,
        lamport: u64,
        replica: String,
    },
    NotEmpty {
        iotas: usize,
    },
}

/// Canonical JSON of the **full** iota (`at` included): the content compared
/// for a shared stamp, the same bytes the instance trailer digest covers.
fn full_canonical(i: &Iota) -> Result<String, Error> {
    let v = serde_json::to_value(i).map_err(|e| Error::Internal(format!("serialize iota: {e}")))?;
    let mut s = String::new();
    pim_core::model::canonical_json(&v, &mut s);
    Ok(s)
}

type StampKey = (String, u64, String);

fn key(i: &Iota) -> StampKey {
    (
        i.ns.as_str().to_string(),
        i.lamport,
        i.replica.as_str().to_string(),
    )
}

/// C11.5 step 10 against a non-empty destination (in this order): a shared
/// stamp with different full canonical content → conflict; an identical
/// event set → already restored; otherwise not empty.
fn compare(dest: &[Iota], set: &[Iota]) -> Result<Outcome, Error> {
    let mut have: BTreeMap<StampKey, String> = BTreeMap::new();
    for i in dest {
        have.insert(key(i), full_canonical(i)?);
    }
    let mut want: BTreeMap<StampKey, String> = BTreeMap::new();
    for i in set {
        let c = full_canonical(i)?;
        if let Some(d) = have.get(&key(i))
            && *d != c
        {
            return Ok(Outcome::Conflict {
                ns: i.ns.clone(),
                lamport: i.lamport,
                replica: i.replica.as_str().to_string(),
            });
        }
        want.insert(key(i), c);
    }
    if want == have {
        Ok(Outcome::AlreadyRestored)
    } else {
        Ok(Outcome::NotEmpty { iotas: have.len() })
    }
}

/// Map an outcome onto the restore result (C11.5).
fn report(
    out: Outcome,
    db: &Path,
    doc: &InstanceDoc,
    namespace: String,
) -> Result<RestoreReport, DocumentError> {
    let status = match out {
        Outcome::Restored => RestoreStatus::Restored,
        Outcome::AlreadyRestored => RestoreStatus::AlreadyRestored,
        Outcome::Conflict {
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
        Outcome::NotEmpty { iotas } => {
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

/// Restore an `:instance` document into the LadybugDB store at `db`
/// (C11.2, C11.3 steps 1–10, C11.5). See the module docs. The destination
/// is an absent path (published without clobbering) or an existing store
/// admitted by safe-open; anything else is refused before any write.
pub fn restore(bytes: &[u8], db: &Path) -> Result<RestoreReport, DocumentError> {
    restore_with(bytes, db, || Ok(()))
}

/// [`restore`] with a fault-injection hook. For an absent destination it
/// runs after every event was imported into the staging store and before
/// publication; for an existing empty store, after the comparison and
/// before the writable open and native import. An `Err` (or a process
/// abort) there leaves the destination as it was.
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
    check_sections(&doc)?;
    let events: Vec<Iota> = doc
        .sections
        .iter()
        .flat_map(|s| s.iotas.iter().cloned())
        .collect();
    let mut hook = Some(before_commit);
    // Step 10.
    match dest_of(db) {
        Dest::Sqlite => return Err(retired_sqlite(db)),
        Dest::Absent => {
            let h = hook.take().expect("unused");
            match LadybugStore::create_journal_from_events(db, &engine(), &events, |_| {
                h().map_err(pim_ladybug::Error::Pim)
            }) {
                Ok(_) => return report(Outcome::Restored, db, &doc, namespace),
                // Lost the publication race: compare with the winner below.
                Err(pim_ladybug::Error::PathExists { .. }) => {}
                Err(e) => return Err(store_err(e, db)),
            }
        }
        Dest::Ladybug => {}
    }
    let out = exclusive(db, DEFAULT_BUSY_TIMEOUT, |store| {
        let export = read_frozen_export(store).map_err(|e| store_err(e, db))?;
        let have = export.events();
        if !have.is_empty() {
            return Ok(compare(&have, &events)?);
        }
        // Empty: the fault point, then the one writable open and one native
        // import transaction (all or nothing; native mid-commit crash
        // atomicity is the engine's WAL contract, covered by pim-ladybug's
        // recovery tests).
        if let Some(h) = hook.take() {
            h()?;
        }
        let live = open_frozen_live(store).map_err(|e| store_err(e, db))?;
        live.import_events(&events).map_err(|e| store_err(e, db))?;
        live.checkpoint().map_err(|e| store_err(e, db))?;
        Ok(Outcome::Restored)
    })?;
    report(out, db, &doc, namespace)
}

/// The set must be well-formed before it reaches the destination: each
/// namespace once, every event in its section's namespace, stamps strictly
/// increasing within a section (the backend's own guard; documents are
/// validated fully before).
fn check_sections(doc: &InstanceDoc) -> Result<(), DocumentError> {
    let mut seen = std::collections::BTreeSet::new();
    for s in &doc.sections {
        if !seen.insert(s.ns.clone()) {
            return Err(
                Error::InvalidArgs(format!("restore names namespace {} twice", s.ns)).into(),
            );
        }
        for (k, i) in s.iotas.iter().enumerate() {
            if i.ns.as_str() != s.ns {
                return Err(Error::InvalidArgs(format!(
                    "iota namespace {} does not match restore section {}",
                    i.ns, s.ns
                ))
                .into());
            }
            if k > 0 && s.iotas[k - 1].stamp() >= i.stamp() {
                return Err(Error::InvalidArgs(format!(
                    "restore section {} is not strictly ordered by (lamport, replica) at ({}, {})",
                    s.ns, i.lamport, i.replica
                ))
                .into());
            }
        }
    }
    Ok(())
}

/// Freeze an in-memory instance into the LadybugDB store at `db`:
/// [`restore`] of its canonical instance export (C11.6 representability
/// applies: `nonrepresentable_value` refuses before the store is opened).
pub fn freeze(inst: &Instance, db: &Path) -> Result<RestoreReport, DocumentError> {
    restore(&export_instance(inst)?, db)
}

/// Freeze an instance **file** into the LadybugDB store at `db`: the file
/// is read under its document lock (so no document-mode writer is
/// mid-commit) and never written (C7.5).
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

// ---- frozen store operations ---------------------------------------------------

/// The frozen store's instance document, read in one consistent read-only
/// export under the exclusive lock.
fn frozen_doc(db: &Path, wait: Duration) -> Result<InstanceDoc, DocumentError> {
    exclusive(db, wait, |store| {
        let export = read_frozen_export(store).map_err(|e| store_err(e, db))?;
        doc_from(&export_journal(&export)?, db)
    })
}

/// Open the frozen store at `db` (an existing store only) as a private
/// in-memory instance for read-only use. A writer session id is still
/// assigned (`opts.replica`), but nothing done to the returned instance is
/// written back; use [`with_frozen`] to change the store.
pub fn open_frozen(db: &Path, opts: &ResumeOptions) -> Result<Instance, DocumentError> {
    match dest_of(db) {
        Dest::Sqlite => Err(retired_sqlite(db)),
        Dest::Absent => Err(Error::NotFound(format!("frozen store {}", db.display())).into()),
        Dest::Ladybug => {
            let doc = frozen_doc(db, DEFAULT_BUSY_TIMEOUT)?;
            resume_doc(doc, opts).map_err(|e| attach(e, db))
        }
    }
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

/// Run a mutating operation `f` on the frozen store at `db` as one
/// serialized command (module docs). `f`'s error, or any later one, leaves
/// the store unchanged. Returns `f`'s result and what was committed.
pub fn with_frozen<T>(
    db: &Path,
    ropts: &ResumeOptions,
    fopts: &FrozenOptions,
    f: impl FnOnce(&mut Instance) -> Result<T, DocumentError>,
) -> Result<(T, Committed), DocumentError> {
    match dest_of(db) {
        Dest::Sqlite => return Err(retired_sqlite(db)),
        Dest::Absent => {
            return Err(Error::NotFound(format!("frozen store {}", db.display())).into());
        }
        Dest::Ladybug => {}
    }
    exclusive(db, fopts.busy_timeout, |store| {
        // Catch-up: the complete current store, under the exclusive lock.
        let export = read_frozen_export(store).map_err(|e| store_err(e, db))?;
        let before = export_journal(&export)?;
        let doc = doc_from(&before, db)?;
        let previous_frontier = doc.frontier.clone();
        if let Some(want) = &fopts.expected_frontier
            && *want != previous_frontier
        {
            return Err(one(
                Code::RevisionConflict,
                format!(
                    "{} is at revision {previous_frontier}, not the expected {want}",
                    db.display()
                ),
                db,
            ));
        }
        let mut inst = resume_doc(doc, ropts).map_err(|e| attach(e, db))?;
        // Validate and apply through the app dispatch (memory projection).
        let out = f(&mut inst)?;
        // Exactly the new original events, namespace by namespace.
        let after = inst.store().journal();
        let mut new: Vec<Iota> = Vec::new();
        for ns in after.namespaces()? {
            let old = before.replay(&ns).unwrap_or_default();
            let now = after.replay(&ns)?;
            if now.len() < old.len() || now[..old.len()] != old[..] {
                return Err(Error::Internal(format!(
                    "frozen operation rewrote history of `{ns}`; nothing written"
                ))
                .into());
            }
            new.extend_from_slice(&now[old.len()..]);
        }
        let written = !new.is_empty();
        if written {
            let live = open_frozen_live(store).map_err(|e| store_err(e, db))?;
            live.import_events(&new).map_err(|e| store_err(e, db))?;
            live.checkpoint().map_err(|e| store_err(e, db))?;
        }
        Ok((
            out,
            Committed {
                previous_frontier,
                frontier: inst.frontier(),
                written,
            },
        ))
    })
}
