//! [`LadybugStore`]: the authoritative journal and the rebuildable graph in
//! one LadybugDB database, committed together in one native transaction.
//!
//! # Publication boundary
//!
//! A [`Session`] is one client's request context on a store: its own
//! connection, writer replica, app spec / blocking edge types and
//! transaction. A complete application command runs as one
//! [`Transactional`] transaction:
//!
//! * `begin` takes the store's **writer lock** (write admission is
//!   serialized per store, not globally; other stores are unaffected; the
//!   wait is bounded and ends in `db_busy`, never a deadlock; readers are
//!   never blocked) and
//!   catches up to the current committed state: the session clock observes
//!   the highest committed lamport, so clock allocation, event construction,
//!   admission and reduction all run against current committed state.
//! * Between `begin` and `commit`, every `apply` is admitted
//!   ([`pim_core::admit`]) and reduced ([`pim_core::reduce`]) into a
//!   transaction-owned overlay of the touched [`NodeRecord`]s only (never a
//!   full graph copy), layered over committed native reads. A rejected batch
//!   restores the overlay exactly. Savepoints snapshot the overlay.
//! * `commit` writes, in **one native write transaction**: the original
//!   events (identity-checked), namespace clocks, the changed graph rows of
//!   every touched record (visible state AND hidden merge state, native
//!   adjacency), the commit record and the request receipt. Only after the
//!   native `COMMIT` succeeds is anything published (the session's
//!   committed clock). On a rejected write, a native statement error (which
//!   may already have aborted the native transaction) or a rollback, nothing
//!   becomes visible and the original error is returned unchanged.
//! * A failing native `COMMIT` statement is reported as
//!   [`Error::CommitOutcomeUnknown`], distinct from a rejected write; the
//!   request status ([`Session::request_status`]) or a retry with the same
//!   request id resolves it.
//!
//! Reads outside a transaction run in a native read-only transaction, so a
//! multi-statement read (a whole record) is one consistent snapshot even
//! while another session commits.
//!
//! There is no permanent Rust [`pim_core::Projection`] on this path: reads
//! are served from native tables. A transient projection exists only inside
//! [`LadybugStore::rebuild`] / [`LadybugStore::verify`] (built from the
//! journal, compared, dropped).
//!
//! Triggers ([`pim_core::trigger`]) are not dispatched by Ladybug sessions
//! (they remain a reference-`Store` feature); front-end routing is a later
//! plan step.

use std::cell::{Cell, RefCell};
use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};
use std::time::{SystemTime, UNIX_EPOCH};

use lbug::{Connection, Database, SystemConfig};
use pim_core::merge::Materializer;
use pim_core::model::{Edge, Node};
use pim_core::{
    AppSpec, ApplyReport, Clock, CommitReport, EdgeId, GraphRead, Iota, MergeTable, Mutation,
    Namespace, NodeId, NodeRecord, Projection, ReplicaId, SavepointId, Transactional, reduce,
};

use crate::codec;
use crate::engine::{EngineConfig, wal_path};
use crate::envelope::{self, Admitted, Envelope};
use crate::error::{Error, Result};
use crate::native::{self, NativeIdentity};
use crate::recovery;
use crate::repo::{CommitRow, OpCounts, Repo, RequestRow, STATEMENT_CACHE_ENTRIES, StatementCache};
use crate::schema::{self, keys};

mod authority;
pub use authority::{
    AUTHORITY_BACKUP_FORMAT, AUTHORITY_BACKUP_VERSION, AuthorityBackup, BackupCommand,
    MaintenanceReport, MaintenanceSpec, MaintenanceStatus, Materialization, NativeRebuildReport,
    RestoreAuthorityReport, SnapshotHeads,
};

/// Bytes one staged event contributes to the command working set: the
/// length of its canonical JSON (the size it carries into the envelope).
fn iota_bytes(i: &Iota) -> usize {
    serde_json::to_vec(i).map(|v| v.len()).unwrap_or(usize::MAX)
}

fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| i64::try_from(d.as_millis()).unwrap_or(i64::MAX))
        .unwrap_or(0)
}

/// Default bound on waiting for a store's writer lock.
pub const DEFAULT_WRITER_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(30);

/// Canonical store paths open in this process: one Database object per
/// canonical store (the native file lock only excludes other processes).
fn open_registry() -> &'static Mutex<HashSet<PathBuf>> {
    static REG: OnceLock<Mutex<HashSet<PathBuf>>> = OnceLock::new();
    REG.get_or_init(|| Mutex::new(HashSet::new()))
}

struct Registration(PathBuf);

impl Registration {
    fn claim(path: &Path) -> Result<Self> {
        let mut reg = open_registry().lock().unwrap_or_else(|p| p.into_inner());
        if !reg.insert(path.to_path_buf()) {
            return Err(Error::AlreadyOpen {
                path: path.to_path_buf(),
            });
        }
        Ok(Registration(path.to_path_buf()))
    }
}

impl Drop for Registration {
    fn drop(&mut self) {
        let mut reg = open_registry().lock().unwrap_or_else(|p| p.into_inner());
        reg.remove(&self.0);
    }
}

/// Where a store lives.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Location {
    /// Process-local; discarded when the store is dropped. No envelope, no
    /// cross-process durability.
    Memory,
    /// A persistent store directory (canonical path).
    Persistent(PathBuf),
}

/// Test-only fault points (feature `fault-injection`).
#[cfg(feature = "fault-injection")]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fault {
    /// Inside the commit's native transaction, after the events and graph
    /// rows were written, execute a genuinely failing native statement
    /// (duplicate primary key), which aborts the native transaction.
    NativeStatementAfterWrites,
    /// Report the native COMMIT as failed after it actually succeeded (a
    /// lost acknowledgement): the caller sees `CommitOutcomeUnknown`.
    LostCommitAck,
    /// Every native graph read fails with a genuine native error.
    ReadFailure,
    /// The first `n` native graph reads after injection succeed; every
    /// later one fails with a genuine native error (sweeps every read
    /// position of a multi-read query).
    ReadFailureAfter(u64),
    /// Inside the commit's native write transaction, after every row was
    /// written but before the native `COMMIT`: create the marker file named
    /// by `PIM_LADYBUG_HANG_MARKER` (if set) and block forever. Used by
    /// crash-recovery tests that kill the process mid-commit.
    HangBeforeCommit,
    /// After the native `COMMIT` succeeded but before the caller is
    /// acknowledged: create the marker and block forever.
    HangAfterCommit,
    /// Journal-authority stores: after the command journal durably
    /// published a command and before its native materialization begins,
    /// create the marker and block forever (process death between
    /// authority publication and native application).
    HangAfterPublish,
}

/// Test-only: announce a hang point and block forever.
#[cfg(feature = "fault-injection")]
fn hang_here(point: &str) -> ! {
    if let Some(marker) = std::env::var_os("PIM_LADYBUG_HANG_MARKER") {
        let _ = std::fs::write(&marker, point);
    }
    loop {
        std::thread::sleep(std::time::Duration::from_secs(3600));
    }
}

/// A committed request receipt, returned for an exact retry.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RequestReceipt {
    /// Client request id.
    pub id: String,
    /// Digest of the request payload.
    pub digest: String,
    /// Commit that recorded it.
    pub commit_seq: u64,
    /// The committed outcome.
    pub outcome: serde_json::Value,
    /// Journal-authority stores: the complete durable command receipt
    /// (journal, command identity, head, request identity, frozen result).
    pub receipt: Option<Box<pim_core::authority::CommandReceipt>>,
}

/// Status of a client request id.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RequestStatus {
    /// No commit recorded this request id.
    Unknown,
    /// Committed with this receipt.
    Committed(RequestReceipt),
}

/// Result of a request-scoped command ([`Session::run_request`]).
// One value per request; the committed report now carries the durable
// receipt inline. Boxing would only complicate callers.
#[allow(clippy::large_enum_variant)]
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RequestOutcome {
    /// Executed and committed now.
    Committed {
        report: CommitReport,
        outcome: serde_json::Value,
    },
    /// The same request (same id and digest) had already committed; its
    /// stored outcome is returned and nothing was executed or written.
    Replayed(RequestReceipt),
}

/// Result of [`LadybugStore::import_events`].
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ImportReport {
    /// Events newly stored.
    pub imported: usize,
    /// Exact duplicates of already stored (or earlier in the batch) events.
    pub duplicates: usize,
}

/// Result of [`LadybugStore::rebuild`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RebuildReport {
    /// Events replayed.
    pub events: usize,
    /// Records written.
    pub records: usize,
    /// True if the previous graph state already equalled the rebuild.
    pub previous_matched: bool,
}

/// Result of [`LadybugStore::verify`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct VerifyReport {
    /// Events replayed.
    pub events: usize,
    /// Records compared.
    pub records: usize,
    /// Ids whose stored record differs from the journal fold (or exists on
    /// one side only). Empty = consistent.
    pub mismatched: Vec<NodeId>,
}

/// A consistent export: every original event, taken in one read-only
/// native transaction.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Export {
    /// Physical store identity of the source.
    pub store_uuid: String,
    /// Per-namespace original events in replay order (namespaces sorted).
    pub namespaces: Vec<(Namespace, Vec<Iota>)>,
    /// Highest committed lamport at export time.
    pub lamport: u64,
}

impl Export {
    /// Every exported event as one list (namespace order, then replay order).
    pub fn events(&self) -> Vec<Iota> {
        self.namespaces
            .iter()
            .flat_map(|(_, v)| v.iter().cloned())
            .collect()
    }

    /// The export as a reference [`pim_core::MemoryJournal`].
    pub fn to_memory_journal(&self) -> Result<pim_core::MemoryJournal> {
        use pim_core::Journal;
        let mut j = pim_core::MemoryJournal::new();
        for (ns, iotas) in &self.namespaces {
            j.append(ns, iotas)?;
        }
        Ok(j)
    }
}

/// The per-store writer lock. Unlike a `MutexGuard`, its guard is an
/// ordinary token (`Send`): a session holding an open transaction may be
/// moved between threads (language bindings release their interpreter
/// lock around calls), and the guard is released from whichever thread
/// drops it. Waits are always bounded.
#[derive(Debug, Default)]
struct WriterLock {
    held: Mutex<bool>,
    freed: std::sync::Condvar,
}

impl WriterLock {
    fn acquire(&self, timeout: std::time::Duration) -> Option<WriterGuard<'_>> {
        let deadline = std::time::Instant::now() + timeout;
        let mut held = self.held.lock().unwrap_or_else(|p| p.into_inner());
        while *held {
            let now = std::time::Instant::now();
            if now >= deadline {
                return None;
            }
            held = self
                .freed
                .wait_timeout(held, deadline - now)
                .unwrap_or_else(|p| p.into_inner())
                .0;
        }
        *held = true;
        Some(WriterGuard { lock: self })
    }
}

/// Holding the store's writer lock (released on drop).
#[derive(Debug)]
struct WriterGuard<'a> {
    lock: &'a WriterLock,
}

impl Drop for WriterGuard<'_> {
    fn drop(&mut self) {
        *self.lock.held.lock().unwrap_or_else(|p| p.into_inner()) = false;
        self.lock.freed.notify_one();
    }
}

/// The LadybugDB-backed PIM store. One Database object; any number of
/// [`Session`]s (connections) on it.
pub struct LadybugStore {
    // Field order matters: the Database must close before the registration
    // is released.
    db: Database,
    location: Location,
    envelope: Option<Envelope>,
    store_uuid: String,
    identity: NativeIdentity,
    policy: MergeTable,
    writer: WriterLock,
    writer_timeout: Mutex<std::time::Duration>,
    /// Journal-authority stores: the authoritative command journal. `None`
    /// for legacy native-authoritative stores.
    authority: Option<authority::Authority>,
    _registration: Option<Registration>,
    #[cfg(feature = "fault-injection")]
    fault: Mutex<Option<Fault>>,
    #[cfg(feature = "fault-injection")]
    reads: std::sync::atomic::AtomicU64,
}

impl std::fmt::Debug for LadybugStore {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("LadybugStore")
            .field("location", &self.location)
            .field("store_uuid", &self.store_uuid)
            .finish_non_exhaustive()
    }
}

fn system(config: &EngineConfig) -> SystemConfig {
    SystemConfig::default()
        .buffer_pool_size(config.buffer_pool_bytes)
        .max_num_threads(config.max_threads)
        .max_db_size(config.max_db_bytes)
        .checkpoint_threshold(i64::try_from(config.checkpoint_threshold_bytes).unwrap_or(i64::MAX))
        .throw_on_wal_replay_failure(true)
        .enable_checksums(true)
        .enable_multi_writes(false)
}

/// Run `f` in one native write transaction; on error roll back if still
/// active and return the ORIGINAL error (a failed statement may already
/// have aborted the transaction and switched the connection back to
/// auto-commit, so `f` must stop at its first error — every repo call
/// does).
fn write_txn<T>(repo: &Repo<'_, '_>, f: impl FnOnce(&Repo<'_, '_>) -> Result<T>) -> Result<T> {
    repo.control("BEGIN TRANSACTION")?;
    match f(repo) {
        Ok(v) => match repo.control("COMMIT") {
            Ok(()) => Ok(v),
            Err(e) => {
                let _ = repo.control("ROLLBACK");
                Err(Error::CommitOutcomeUnknown {
                    request_id: None,
                    cause: e.to_string(),
                })
            }
        },
        Err(e) => {
            let _ = repo.control("ROLLBACK");
            Err(e)
        }
    }
}

/// The database's `PimStoreMeta` must equal the envelope.
fn check_meta(meta: &BTreeMap<String, String>, env: &Envelope, database: &Path) -> Result<()> {
    let format = if env.format == envelope::MATERIALIZED_ENVELOPE_FORMAT {
        schema::MATERIALIZED_FORMAT_NAME
    } else {
        schema::FORMAT_NAME
    };
    let want = [
        (keys::FORMAT, format.to_string()),
        (
            keys::SCHEMA_VERSION,
            schema::STORE_SCHEMA_VERSION.to_string(),
        ),
        (keys::STORE_UUID, env.store_uuid.clone()),
        (
            keys::NATIVE_LIBRARY_SOURCE,
            env.native_library_source.clone(),
        ),
        (
            keys::NATIVE_STORAGE_VERSION,
            env.native_storage_version.to_string(),
        ),
    ];
    for (k, v) in want {
        if meta.get(k) != Some(&v) {
            return Err(Error::Corrupt {
                path: database.to_path_buf(),
                reason: format!(
                    "database metadata {k}={:?} does not match envelope {v:?}",
                    meta.get(k)
                ),
            });
        }
    }
    Ok(())
}

/// Validate an isolated recovered copy (design D9): open it read-write so
/// the native engine replays its frozen WAL / shadow pages, require its
/// metadata to equal the envelope and (when `policy` is given) its graph to
/// equal a clean fold of its journal, then checkpoint and close it. Only
/// ever called on a private staging copy, never on the authoritative file.
fn validate_recovered(
    staged: &Path,
    config: &EngineConfig,
    env: &Envelope,
    policy: Option<&MergeTable>,
) -> Result<()> {
    let identity = native::verify_linked()?;
    let db = Database::new(staged, system(config))?;
    let tmp = LadybugStore {
        db,
        location: Location::Persistent(staged.parent().unwrap_or(staged).to_path_buf()),
        envelope: None,
        store_uuid: env.store_uuid.clone(),
        identity,
        policy: policy.cloned().unwrap_or_default(),
        writer: WriterLock::default(),
        writer_timeout: Mutex::new(DEFAULT_WRITER_TIMEOUT),
        authority: None,
        _registration: None,
        #[cfg(feature = "fault-injection")]
        fault: Mutex::new(None),
        #[cfg(feature = "fault-injection")]
        reads: std::sync::atomic::AtomicU64::new(0),
    };
    check_meta(&tmp.metadata()?, env, staged)?;
    if policy.is_some() {
        let v = tmp.verify()?;
        if !v.mismatched.is_empty() {
            return Err(Error::Corrupt {
                path: staged.to_path_buf(),
                reason: format!(
                    "recovered graph diverges from its journal for {} records",
                    v.mismatched.len()
                ),
            });
        }
    }
    Connection::new(&tmp.db)?.query("CHECKPOINT")?;
    Ok(())
}

/// Run `f` in one native read-only transaction (a consistent snapshot).
fn read_txn<T>(repo: &Repo<'_, '_>, f: impl FnOnce(&Repo<'_, '_>) -> Result<T>) -> Result<T> {
    repo.control("BEGIN TRANSACTION READ ONLY")?;
    let r = f(repo);
    let end = repo.control("COMMIT");
    let v = r?;
    end?;
    Ok(v)
}

impl LadybugStore {
    // ---- construction ----------------------------------------------------

    /// A new process-local in-memory store.
    pub fn memory(config: &EngineConfig) -> Result<Self> {
        Self::memory_with_policy(config, MergeTable::new())
    }

    /// A new in-memory store with a merge table.
    pub fn memory_with_policy(config: &EngineConfig, policy: MergeTable) -> Result<Self> {
        let identity = native::verify_linked()?;
        let db = Database::in_memory(system(config))?;
        let store_uuid = envelope::random_id()?;
        init_schema(&db, &store_uuid, &identity)?;
        Ok(Self {
            db,
            location: Location::Memory,
            envelope: None,
            store_uuid,
            identity,
            policy,
            writer: WriterLock::default(),
            writer_timeout: Mutex::new(DEFAULT_WRITER_TIMEOUT),
            authority: None,
            _registration: None,
            #[cfg(feature = "fault-injection")]
            fault: Mutex::new(None),
            #[cfg(feature = "fault-injection")]
            reads: std::sync::atomic::AtomicU64::new(0),
        })
    }

    /// Create and publish a new persistent store at absent `path` (see
    /// [`crate::envelope`] for the crash-safe publication protocol), then
    /// open it through admission.
    pub fn create(path: impl AsRef<Path>, config: &EngineConfig) -> Result<Self> {
        Self::create_with_policy(path, config, MergeTable::new())
    }

    /// [`LadybugStore::create`] with a merge table.
    pub fn create_with_policy(
        path: impl AsRef<Path>,
        config: &EngineConfig,
        policy: MergeTable,
    ) -> Result<Self> {
        let path = path.as_ref();
        let identity = native::verify_linked()?;
        envelope::publish_new(path, |staging| {
            let db_path = staging.join(envelope::DATABASE_FILE);
            let store_uuid = envelope::random_id()?;
            {
                let db = Database::new(&db_path, system(config))?;
                init_schema(&db, &store_uuid, &identity)?;
                Connection::new(&db)?.query("CHECKPOINT")?;
            }
            if wal_path(&db_path).exists() {
                return Err(Error::Corrupt {
                    path: wal_path(&db_path),
                    reason: "WAL left after checkpoint and close during creation".into(),
                });
            }
            let header = envelope::read_db_header(&db_path)?;
            Ok(envelope::new_envelope(
                &store_uuid,
                &identity,
                &header,
                now_ms(),
            ))
        })?;
        Self::open_with_policy(path, config, policy)
    }

    /// Open an existing persistent store through safe-open admission
    /// ([`envelope::inspect`]); every refusal leaves the bytes unchanged.
    pub fn open(path: impl AsRef<Path>, config: &EngineConfig) -> Result<Self> {
        Self::open_with_policy(path, config, MergeTable::new())
    }

    /// [`LadybugStore::open`] with a merge table.
    pub fn open_with_policy(
        path: impl AsRef<Path>,
        config: &EngineConfig,
        policy: MergeTable,
    ) -> Result<Self> {
        Self::open_native_store(path.as_ref(), config, policy, envelope::ENVELOPE_FORMAT)
    }

    /// Open a native store directory whose envelope format must be `want`
    /// ([`envelope::ENVELOPE_FORMAT`] for legacy native-authoritative
    /// stores, [`envelope::MATERIALIZED_ENVELOPE_FORMAT`] for the derived
    /// materialization of a journal-authority store). The authority model
    /// is checked from bytes before any recovery or writable open.
    fn open_native_store(
        path: &Path,
        config: &EngineConfig,
        policy: MergeTable,
        want: &str,
    ) -> Result<Self> {
        let identity = native::verify_linked()?;
        // Admission. An interrupted recovery publication is completed
        // (roll-forward) under this process's registration and the
        // recovery's exclusive file lock, then the store is re-admitted.
        let (mut admitted, registration): (Admitted, Registration) = match envelope::inspect(path) {
            Err(Error::RecoveryInterrupted { path: canonical }) => {
                let registration = Registration::claim(&canonical)?;
                recovery::finish_publication(&canonical)?;
                let admitted = envelope::inspect(path)?;
                if admitted.canonical != canonical {
                    return Err(Error::Corrupt {
                        path: canonical,
                        reason: "store path changed during recovery publication".into(),
                    });
                }
                (admitted, registration)
            }
            r => {
                let admitted = r?;
                let registration = Registration::claim(&admitted.canonical)?;
                (admitted, registration)
            }
        };
        if admitted.envelope.format != want {
            return Err(Error::WrongAuthority {
                path: path.to_path_buf(),
                reason: if want == envelope::ENVELOPE_FORMAT {
                    "this is the derived native materialization of a journal-authority store; \
                     it is never opened as a native-authoritative store"
                        .into()
                } else {
                    "this is a legacy native-authoritative store; it is never adopted, \
                     migrated or reinterpreted as a journal materialization"
                        .into()
                },
            });
        }
        // A recovery-pending store (frozen WAL / shadow file present, by
        // file presence) cannot be opened read-only by the native engine.
        // Recover an isolated copy, validate it against the envelope and
        // the journal, and publish it (design D9, `crate::recovery`). A
        // refusal leaves every byte unchanged.
        if recovery::recovery_pending(&admitted.database)? {
            let env = admitted.envelope.clone();
            recovery::recover_in_place(&admitted, &|staged: &Path| {
                validate_recovered(staged, config, &env, Some(&policy))
            })?;
            let again = envelope::inspect(path)?;
            if again.canonical != admitted.canonical {
                return Err(Error::Corrupt {
                    path: admitted.canonical.clone(),
                    reason: "store path changed during recovery".into(),
                });
            }
            admitted = again;
        }
        // Check the database's own metadata through a READ-ONLY native open
        // first, so a store whose content disagrees with its envelope is
        // refused without ever being opened writable.
        let meta = {
            let ro = Database::new(&admitted.database, system(config).read_only(true))?;
            let conn = Connection::new(&ro)?;
            read_txn(&Repo::new(&conn), |r| r.metadata()).map_err(|e| Error::Corrupt {
                path: admitted.database.clone(),
                reason: format!("database metadata unreadable: {e}"),
            })?
        };
        let env = &admitted.envelope;
        check_meta(&meta, env, &admitted.database)?;
        let db = Database::new(&admitted.database, system(config))?;
        Ok(Self {
            db,
            location: Location::Persistent(admitted.canonical.clone()),
            store_uuid: env.store_uuid.clone(),
            envelope: Some(admitted.envelope),
            identity,
            policy,
            writer: WriterLock::default(),
            writer_timeout: Mutex::new(DEFAULT_WRITER_TIMEOUT),
            authority: None,
            _registration: Some(registration),
            #[cfg(feature = "fault-injection")]
            fault: Mutex::new(None),
            #[cfg(feature = "fault-injection")]
            reads: std::sync::atomic::AtomicU64::new(0),
        })
    }

    /// Create and publish a new persistent store at absent `path` that
    /// already holds `iotas` (original events, imported unchanged — see
    /// [`LadybugStore::import_events`]). The store is built and filled in a
    /// private staging directory and published with the crash-safe
    /// no-clobber protocol ([`envelope::publish_new`]): a failure (or a
    /// crash) at any point leaves `path` absent; success publishes the
    /// complete store at once. A path that appears meanwhile is never
    /// clobbered ([`Error::PathExists`]).
    ///
    /// `before_publish` runs after the import committed inside the staging
    /// store and before publication (test fault point); its error aborts
    /// the publication.
    pub fn create_from_events(
        path: impl AsRef<Path>,
        config: &EngineConfig,
        iotas: &[Iota],
        before_publish: impl FnOnce(&LadybugStore) -> Result<()>,
    ) -> Result<ImportReport> {
        let path = path.as_ref();
        let identity = native::verify_linked()?;
        let mut report = None;
        envelope::publish_new(path, |staging| {
            let db_path = staging.join(envelope::DATABASE_FILE);
            let store_uuid = envelope::random_id()?;
            {
                let db = Database::new(&db_path, system(config))?;
                init_schema(&db, &store_uuid, &identity)?;
                let tmp = LadybugStore {
                    db,
                    location: Location::Persistent(staging.to_path_buf()),
                    envelope: None,
                    store_uuid: store_uuid.clone(),
                    identity: identity.clone(),
                    policy: MergeTable::new(),
                    writer: WriterLock::default(),
                    writer_timeout: Mutex::new(DEFAULT_WRITER_TIMEOUT),
                    authority: None,
                    _registration: None,
                    #[cfg(feature = "fault-injection")]
                    fault: Mutex::new(None),
                    #[cfg(feature = "fault-injection")]
                    reads: std::sync::atomic::AtomicU64::new(0),
                };
                report = Some(tmp.import_events(iotas)?);
                before_publish(&tmp)?;
                Connection::new(&tmp.db)?.query("CHECKPOINT")?;
            }
            if wal_path(&db_path).exists() {
                return Err(Error::Corrupt {
                    path: wal_path(&db_path),
                    reason: "WAL left after checkpoint and close during creation".into(),
                });
            }
            let header = envelope::read_db_header(&db_path)?;
            Ok(envelope::new_envelope(
                &store_uuid,
                &identity,
                &header,
                now_ms(),
            ))
        })?;
        Ok(report.unwrap_or_default())
    }

    /// A consistent export of the existing persistent store at `path`
    /// read through a **read-only** native open after safe-open admission
    /// ([`envelope::inspect`] and the database-metadata check). Never opens
    /// the database writable and never modifies its bytes. The caller must
    /// hold the store's exclusive lifetime lock (no owner running): a
    /// read-only object is not a coherent view of a store with a live
    /// writer.
    pub fn read_export(path: impl AsRef<Path>, config: &EngineConfig) -> Result<Export> {
        native::verify_linked()?;
        let admitted: Admitted = envelope::inspect(path.as_ref())?;
        if admitted.envelope.format != envelope::ENVELOPE_FORMAT {
            return Err(Error::WrongAuthority {
                path: path.as_ref().to_path_buf(),
                reason: "a derived journal materialization is not an event export source; \
                         export from the command journal"
                    .into(),
            });
        }
        let _registration = Registration::claim(&admitted.canonical)?;
        // A recovery-pending store is exported from a private recovered
        // copy outside the store (validated metadata); the store's bytes
        // are never modified and nothing is published.
        let private = if recovery::recovery_pending(&admitted.database)? {
            let env = admitted.envelope.clone();
            Some(recovery::private_copy(&admitted, &|staged: &Path| {
                validate_recovered(staged, config, &env, None)
            })?)
        } else {
            None
        };
        let source = private
            .as_ref()
            .map_or(admitted.database.clone(), |p| p.database.clone());
        let ro = Database::new(&source, system(config).read_only(true))?;
        let conn = Connection::new(&ro)?;
        let (meta, events, lamport) = read_txn(&Repo::new(&conn), |r| {
            Ok((r.metadata()?, r.events(None)?, r.committed_lamport()?))
        })?;
        let env = &admitted.envelope;
        for (k, v) in [
            (keys::FORMAT, schema::FORMAT_NAME.to_string()),
            (keys::STORE_UUID, env.store_uuid.clone()),
        ] {
            if meta.get(k) != Some(&v) {
                return Err(Error::Corrupt {
                    path: admitted.database.clone(),
                    reason: format!(
                        "database metadata {k}={:?} does not match envelope {v:?}",
                        meta.get(k)
                    ),
                });
            }
        }
        let mut by_ns: BTreeMap<Namespace, Vec<Iota>> = BTreeMap::new();
        for iota in events {
            by_ns.entry(iota.ns.clone()).or_default().push(iota);
        }
        Ok(Export {
            store_uuid: env.store_uuid.clone(),
            namespaces: by_ns.into_iter().collect(),
            lamport,
        })
    }

    // ---- accessors ---------------------------------------------------------

    /// Where the store lives.
    pub fn location(&self) -> &Location {
        &self.location
    }

    /// Physical store identity.
    pub fn store_uuid(&self) -> &str {
        &self.store_uuid
    }

    /// The admitted envelope (persistent stores).
    pub fn envelope(&self) -> Option<&Envelope> {
        self.envelope.as_ref()
    }

    /// Verified native identity.
    pub fn identity(&self) -> &NativeIdentity {
        &self.identity
    }

    /// The merge table.
    pub fn policy(&self) -> &MergeTable {
        &self.policy
    }

    /// A new client session with its own connection and writer replica.
    pub fn session(&self, replica: ReplicaId) -> Result<Session<'_>> {
        Ok(Session {
            store: self,
            conn: Connection::new(&self.db)?,
            replica,
            appspec: None,
            blocking: BTreeSet::from(["blocks".to_string()]),
            txn: None,
            cache: RefCell::new(StatementCache::new(STATEMENT_CACHE_ENTRIES)),
            snapshot: Cell::new(false),
            last_outcome: None,
        })
    }

    /// Inject (or clear) a test fault.
    #[cfg(feature = "fault-injection")]
    pub fn inject_fault(&self, fault: Option<Fault>) {
        let mut f = self.fault.lock().unwrap_or_else(|p| p.into_inner());
        self.reads.store(0, std::sync::atomic::Ordering::SeqCst);
        *f = fault;
    }

    #[cfg(feature = "fault-injection")]
    fn fault(&self) -> Option<Fault> {
        *self.fault.lock().unwrap_or_else(|p| p.into_inner())
    }

    /// Bound how long write admission waits for the store's writer lock
    /// before failing with `db_busy` (default [`DEFAULT_WRITER_TIMEOUT`]).
    pub fn set_writer_timeout(&self, timeout: std::time::Duration) {
        *self
            .writer_timeout
            .lock()
            .unwrap_or_else(|p| p.into_inner()) = timeout;
    }

    /// Acquire the per-store writer lock, waiting at most the writer
    /// timeout. A bounded wait (never an unbounded block) also turns
    /// same-thread re-entry — e.g. a second session beginning while this
    /// thread's first session is mid-command — into `db_busy` instead of a
    /// deadlock.
    fn lock_writer(&self) -> Result<WriterGuard<'_>> {
        let timeout = *self
            .writer_timeout
            .lock()
            .unwrap_or_else(|p| p.into_inner());
        self.writer.acquire(timeout).ok_or_else(|| {
            Error::Pim(pim_core::Error::DbBusy(format!(
                "store {} has an active writer (waited {timeout:?})",
                self.store_uuid
            )))
        })
    }

    /// Checkpoint the WAL into the database file (orderly shutdown). Takes
    /// the writer lock (bounded) so no command is mid-commit.
    pub fn checkpoint(&self) -> Result<()> {
        let _w = self.lock_writer()?;
        let conn = Connection::new(&self.db)?;
        Repo::new(&conn).control("CHECKPOINT")
    }

    fn read<T>(&self, f: impl FnOnce(&Repo<'_, '_>) -> Result<T>) -> Result<T> {
        let conn = Connection::new(&self.db)?;
        read_txn(&Repo::new(&conn), f)
    }

    // ---- journal access ----------------------------------------------------

    /// Store metadata rows.
    pub fn metadata(&self) -> Result<BTreeMap<String, String>> {
        self.read(|r| r.metadata())
    }

    /// Namespaces with at least one event, sorted.
    pub fn namespaces(&self) -> Result<Vec<Namespace>> {
        Ok(self
            .read(|r| r.namespaces())?
            .into_iter()
            .filter(|n| n.events > 0)
            .map(|n| n.name)
            .collect())
    }

    /// Per-namespace clock rows `(namespace, max lamport, events)`.
    pub fn namespace_clocks(&self) -> Result<Vec<(Namespace, u64, u64)>> {
        Ok(self
            .read(|r| r.namespaces())?
            .into_iter()
            .map(|n| (n.name, n.max_lamport, n.events))
            .collect())
    }

    /// Highest committed lamport.
    pub fn committed_lamport(&self) -> Result<u64> {
        self.read(|r| r.committed_lamport())
    }

    /// Original events of `ns` in replay order.
    pub fn replay(&self, ns: &Namespace) -> Result<Vec<Iota>> {
        if self.authority.is_some() {
            return self.journal_replay(Some(ns));
        }
        self.read(|r| r.events(Some(ns)))
    }

    /// Commit records, oldest first.
    pub fn commits(&self) -> Result<Vec<CommitRow>> {
        self.read(|r| r.commits())
    }

    /// Every stored record (skeletons included), in id order. Diagnostic /
    /// parity access: application reads use [`GraphRead`].
    pub fn records(&self) -> Result<BTreeMap<NodeId, NodeRecord>> {
        self.read(|r| r.records(None))
    }

    /// Consistent export of every original event (one read-only native
    /// transaction).
    pub fn export(&self) -> Result<Export> {
        if self.authority.is_some() {
            return self.journal_export();
        }
        let (events, lamport) = self.read(|r| Ok((r.events(None)?, r.committed_lamport()?)))?;
        let mut by_ns: BTreeMap<Namespace, Vec<Iota>> = BTreeMap::new();
        for iota in events {
            by_ns.entry(iota.ns.clone()).or_default().push(iota);
        }
        Ok(Export {
            store_uuid: self.store_uuid.clone(),
            namespaces: by_ns.into_iter().collect(),
            lamport,
        })
    }

    /// Import original events unchanged (no re-stamping, no new-mutation
    /// admission: merged history may hold states such as a blocking cycle
    /// that a local write would refuse). Exact duplicates are skipped; a
    /// different event at an occupied `(ns, lamport, replica)` refuses the
    /// whole import. Events, graph rows, namespace clocks and the commit
    /// record are written in one native transaction.
    pub fn import_events(&self, iotas: &[Iota]) -> Result<ImportReport> {
        if self.authority.is_some() {
            return self.journal_import(iotas);
        }
        let _w = self.lock_writer()?;
        let conn = Connection::new(&self.db)?;
        let repo = Repo::new(&conn);
        let mut report = ImportReport::default();
        let mut batch: BTreeMap<String, &Iota> = BTreeMap::new();
        let mut fresh: Vec<Iota> = Vec::new();
        read_txn(&repo, |r| {
            for iota in iotas {
                let key = codec::event_key(iota);
                let payload = codec::event_payload(iota);
                if let Some(prev) = batch.get(&key) {
                    if codec::event_payload(prev) == payload {
                        report.duplicates += 1;
                        continue;
                    }
                    return Err(conflicting_event(&key));
                }
                match r.event_payload(&key)? {
                    Some(stored) if stored == payload => {
                        report.duplicates += 1;
                        batch.insert(key, iota);
                    }
                    Some(_) => return Err(conflicting_event(&key)),
                    None => {
                        batch.insert(key, iota);
                        fresh.push(iota.clone());
                    }
                }
            }
            Ok(())
        })?;
        if fresh.is_empty() {
            return Ok(report);
        }
        let mut work = Overlay::default();
        for iota in &fresh {
            work.fold(&repo, iota, &self.policy, true)?;
        }
        self.persist(&repo, &work, &fresh, "import", None)?;
        report.imported = fresh.len();
        Ok(report)
    }

    /// Verify the stored graph against a clean fold of the journal (visible
    /// AND hidden merge state). Read-only.
    pub fn verify(&self) -> Result<VerifyReport> {
        if self.authority.is_some() {
            return self.journal_verify();
        }
        let (events, stored) = self.read(|r| Ok((r.events(None)?, r.records(None)?)))?;
        let candidate = fold_all(&events, &self.policy);
        Ok(VerifyReport {
            events: events.len(),
            records: candidate.len(),
            mismatched: diff_records(&stored, &candidate),
        })
    }

    /// Verified rebuild of the disposable graph from the journal, under the
    /// writer lock (exclusive within this owner). The original events are
    /// read, never rewritten; the candidate is written and re-read inside
    /// the same native transaction and must equal the fold before the
    /// transaction commits — otherwise nothing changes.
    pub fn rebuild(&self) -> Result<RebuildReport> {
        if let Some(a) = &self.authority {
            return Err(Error::WrongAuthority {
                path: a.root().unwrap_or_else(|| PathBuf::from("<memory>")),
                reason: "in-place graph rebuild is not offered for journal-authority stores; \
                         use LadybugStore::rebuild_native (isolated candidate from the journal)"
                    .into(),
            });
        }
        let _w = self.lock_writer()?;
        let conn = Connection::new(&self.db)?;
        let repo = Repo::new(&conn);
        let (events, previous) = read_txn(&repo, |r| Ok((r.events(None)?, r.records(None)?)))?;
        let candidate = fold_all(&events, &self.policy);
        let previous_matched = diff_records(&previous, &candidate).is_empty();
        let event_count = events.len() as u64;
        write_txn(&repo, |r| {
            r.clear_graph()?;
            for rec in candidate.values() {
                r.upsert_record(None, rec)?;
            }
            let written = r.records(None)?;
            let bad = diff_records(&written, &candidate);
            if !bad.is_empty() {
                return Err(Error::Corrupt {
                    path: PathBuf::from("<graph>"),
                    reason: format!(
                        "rebuild candidate failed verification for {} records",
                        bad.len()
                    ),
                });
            }
            if r.event_count()? != event_count {
                return Err(Error::Conflict("journal changed during rebuild".into()));
            }
            let seq = r.next_commit_seq()?;
            r.insert_commit(&CommitRow {
                seq,
                kind: "rebuild".into(),
                request_id: None,
                events: 0,
                lamport: r.committed_lamport()?,
                namespaces: vec![],
                committed_at: now_ms(),
            })
        })?;
        Ok(RebuildReport {
            events: events.len(),
            records: candidate.len(),
            previous_matched,
        })
    }

    /// Write one commit: events + namespace clocks + touched records +
    /// commit record (+ request receipt) in one native transaction.
    fn persist(
        &self,
        repo: &Repo<'_, '_>,
        work: &Overlay,
        events: &[Iota],
        kind: &str,
        request: Option<(&str, &str, &serde_json::Value)>,
    ) -> Result<(u64, Vec<Namespace>)> {
        let mut order: Vec<Namespace> = Vec::new();
        for iota in events {
            if !order.contains(&iota.ns) {
                order.push(iota.ns.clone());
            }
        }
        let result = write_txn(repo, |r| {
            if let Some((id, digest, _)) = request
                && let Some(prev) = r.request(id)?
            {
                return Err(if prev.digest == digest {
                    Error::Conflict(format!("request {id} already committed"))
                } else {
                    request_reused(id)
                });
            }
            let seq = r.next_commit_seq()?;
            let mut clocks: BTreeMap<Namespace, (u64, u64)> = BTreeMap::new();
            for (ord, iota) in events.iter().enumerate() {
                let key = codec::event_key(iota);
                if r.event_payload(&key)?.is_some() {
                    // Local writes never reuse a stamp; imports filtered
                    // duplicates beforehand. An occupied key here is a
                    // conflicting event and is refused, never deduplicated.
                    return Err(conflicting_event(&key));
                }
                r.insert_event(iota, seq, ord as u64)?;
                let c = clocks.entry(iota.ns.clone()).or_insert((0, 0));
                c.0 = c.0.max(iota.lamport);
                c.1 += 1;
            }
            r.bump_namespaces(&clocks)?;
            for d in work.records.values() {
                r.upsert_record(d.base.as_ref(), &d.cur)?;
            }
            #[cfg(feature = "fault-injection")]
            if self.fault() == Some(Fault::NativeStatementAfterWrites) {
                // A genuine native failure: duplicate primary key.
                r.put_meta(keys::FORMAT, "duplicate")?;
            }
            let lamport = r.committed_lamport()?;
            r.insert_commit(&CommitRow {
                seq,
                kind: kind.into(),
                request_id: request.map(|(id, _, _)| id.to_string()),
                events: events.len() as u64,
                lamport,
                namespaces: order.clone(),
                committed_at: now_ms(),
            })?;
            if let Some((id, digest, outcome)) = request {
                r.insert_request(&RequestRow {
                    id: id.into(),
                    digest: digest.into(),
                    commit_seq: seq,
                    outcome: outcome.clone(),
                })?;
            }
            #[cfg(feature = "fault-injection")]
            if self.fault() == Some(Fault::HangBeforeCommit) {
                hang_here("before-commit");
            }
            Ok(seq)
        });
        let seq = result.map_err(|e| match e {
            Error::CommitOutcomeUnknown { cause, .. } => Error::CommitOutcomeUnknown {
                request_id: request.map(|(id, _, _)| id.to_string()),
                cause,
            },
            e => e,
        })?;
        #[cfg(feature = "fault-injection")]
        if self.fault() == Some(Fault::HangAfterCommit) {
            hang_here("after-commit");
        }
        #[cfg(feature = "fault-injection")]
        if self.fault() == Some(Fault::LostCommitAck) {
            return Err(Error::CommitOutcomeUnknown {
                request_id: request.map(|(id, _, _)| id.to_string()),
                cause: "injected lost acknowledgement".into(),
            });
        }
        Ok((seq, order))
    }
}

fn conflicting_event(key: &str) -> Error {
    Error::Conflict(format!(
        "a different event already occupies journal identity {key}"
    ))
}

fn request_reused(id: &str) -> Error {
    Error::Conflict(format!(
        "request id {id} was already committed with different content"
    ))
}

fn init_schema(db: &Database, store_uuid: &str, identity: &NativeIdentity) -> Result<()> {
    let conn = Connection::new(db)?;
    let repo = Repo::new(&conn);
    for ddl in schema::STORE_DDL {
        repo.control(ddl)?;
    }
    write_txn(&repo, |r| {
        for (k, v) in [
            (keys::FORMAT, schema::FORMAT_NAME.to_string()),
            (
                keys::SCHEMA_VERSION,
                schema::STORE_SCHEMA_VERSION.to_string(),
            ),
            (keys::STORE_UUID, store_uuid.to_string()),
            (keys::NATIVE_LIBRARY_SOURCE, identity.library_source.clone()),
            (keys::NATIVE_CRATE_VERSION, identity.crate_version.clone()),
            (
                keys::NATIVE_STORAGE_VERSION,
                identity.storage_version.to_string(),
            ),
        ] {
            r.put_meta(k, &v)?;
        }
        Ok(())
    })
}

/// Fold events with the reference reducer into a transient record map.
fn fold_all(events: &[Iota], policy: &MergeTable) -> BTreeMap<NodeId, NodeRecord> {
    let mut p = Projection::new();
    for iota in events {
        p.fold(iota, policy);
    }
    p.records().map(|r| (r.node.id, r.clone())).collect()
}

fn diff_records(a: &BTreeMap<NodeId, NodeRecord>, b: &BTreeMap<NodeId, NodeRecord>) -> Vec<NodeId> {
    let ids: BTreeSet<&NodeId> = a.keys().chain(b.keys()).collect();
    ids.into_iter()
        .filter(|id| a.get(id) != b.get(id))
        .copied()
        .collect()
}

// ---- transaction overlay ----------------------------------------------------

#[derive(Clone, Debug)]
struct Dirty {
    /// Stored record when first touched (None = no record yet).
    base: Option<NodeRecord>,
    /// Working record.
    cur: NodeRecord,
}

/// Transaction-owned working state: only the records this command touched.
#[derive(Clone, Debug, Default)]
struct Overlay {
    records: BTreeMap<NodeId, Dirty>,
}

impl Overlay {
    /// Reduce `iota` into its target's record, loading it from native
    /// storage on first touch. `in_read_txn`: wrap the load in a read-only
    /// transaction (false when already inside one).
    fn fold(
        &mut self,
        repo: &Repo<'_, '_>,
        iota: &Iota,
        policy: &MergeTable,
        in_read_txn: bool,
    ) -> Result<()> {
        if let std::collections::btree_map::Entry::Vacant(slot) = self.records.entry(iota.target) {
            let base = if in_read_txn {
                read_txn(repo, |r| r.record(&iota.target))?
            } else {
                repo.record(&iota.target)?
            };
            let cur = base
                .clone()
                .unwrap_or_else(|| NodeRecord::skeleton(iota.target, iota.ns.clone()));
            slot.insert(Dirty { base, cur });
        }
        let d = self.records.get_mut(&iota.target).expect("inserted above");
        // Adjacency changes are derived when the record is persisted
        // (EdgeTo rows follow the record's live edges).
        let _ = reduce(&mut d.cur, iota, policy);
        Ok(())
    }
}

struct Mark {
    overlay: Overlay,
    clock: Clock,
    pending: usize,
}

struct Txn<'s> {
    _writer: WriterGuard<'s>,
    /// Journal-authority stores: the held writer lease and the admitted
    /// parent (authority head = native applied head at `begin`).
    journal: Option<authority::JournalTxn>,
    base_clock: Clock,
    clock: Clock,
    overlay: Overlay,
    pending: Vec<Iota>,
    savepoints: Vec<Mark>,
}

/// One client's request context on a [`LadybugStore`]: own connection,
/// writer replica, app spec and transaction.
pub struct Session<'s> {
    store: &'s LadybugStore,
    conn: Connection<'s>,
    replica: ReplicaId,
    appspec: Option<AppSpec>,
    blocking: BTreeSet<String>,
    txn: Option<Txn<'s>>,
    /// Prepared statements for this session's connection lifetime
    /// (bounded LRU, design D1).
    cache: RefCell<StatementCache>,
    /// A read-only snapshot opened by [`GraphRead::read_snapshot`] is
    /// active: native reads run inside it instead of opening their own.
    snapshot: Cell<bool>,
    /// Journal-authority stores: the structured outcome of the last
    /// published command of this session.
    last_outcome: Option<pim_core::authority::CommandOutcome>,
}

impl<'s> Session<'s> {
    /// The store.
    pub fn store(&self) -> &'s LadybugStore {
        self.store
    }

    /// This session's writer replica.
    pub fn replica(&self) -> &ReplicaId {
        &self.replica
    }

    /// Attach, replace or detach the app spec (per-request validation
    /// context, not transactional state). Detaching restores the default
    /// blocking edge types (`{"blocks"}`).
    pub fn set_appspec(&mut self, spec: Option<AppSpec>) {
        match spec {
            Some(spec) => {
                self.blocking = spec.blocking_edge_types();
                self.appspec = Some(spec);
            }
            None => {
                self.blocking = BTreeSet::from(["blocks".to_string()]);
                self.appspec = None;
            }
        }
    }

    /// The attached app spec.
    pub fn appspec(&self) -> Option<&AppSpec> {
        self.appspec.as_ref()
    }

    /// Replace the blocking edge types.
    pub fn set_blocking_edge_types(&mut self, types: BTreeSet<String>) {
        self.blocking = types;
    }

    fn repo(&self) -> Repo<'_, 's> {
        Repo::shared(&self.conn, &self.cache)
    }

    /// Native operation counters of this session (prepares, executions,
    /// read transactions, cached statements). Instrumentation only.
    pub fn op_counts(&self) -> OpCounts {
        self.cache.borrow().counts()
    }

    /// Change this session's statement-cache bound (default
    /// [`STATEMENT_CACHE_ENTRIES`]); evicts down to it.
    pub fn set_statement_cache_entries(&self, entries: usize) {
        self.cache.borrow_mut().set_capacity(entries);
    }

    #[cfg(feature = "fault-injection")]
    fn read_fault(&self) -> Result<()> {
        let fail = match self.store.fault() {
            Some(Fault::ReadFailure) => true,
            Some(Fault::ReadFailureAfter(n)) => {
                self.store
                    .reads
                    .fetch_add(1, std::sync::atomic::Ordering::SeqCst)
                    >= n
            }
            _ => false,
        };
        if fail {
            // A genuine native error (unknown table), not a synthetic one.
            self.repo()
                .run("MATCH (x:NoSuchPimTable) RETURN x", vec![])?;
        }
        Ok(())
    }

    #[cfg(not(feature = "fault-injection"))]
    fn read_fault(&self) -> Result<()> {
        Ok(())
    }

    /// A consistent native read: inside the active snapshot when one is
    /// open, else its own read-only transaction.
    fn native<T>(&self, f: impl FnOnce(&Repo<'_, '_>) -> Result<T>) -> Result<T> {
        self.read_fault()?;
        let repo = self.repo();
        if self.snapshot.get() {
            return f(&repo);
        }
        // Journal-authority stores: capture the authority head at call
        // acceptance, then require the applied marker read inside the same
        // native snapshot to be at (or past) it.
        let want = self.fresh_target()?;
        repo.note_read_txn();
        match want {
            None => read_txn(&repo, f),
            Some(want) => read_txn(&repo, |r| {
                authority::check_fresh(r, &want)?;
                f(r)
            }),
        }
    }

    /// True while reads can use the bulk native forms (no write
    /// transaction overlay to merge).
    fn plain(&self) -> bool {
        self.txn.is_none()
    }

    /// Working clock: inside a transaction the transaction's clock;
    /// otherwise this replica's clock caught up to the committed lamport.
    pub fn clock(&self) -> Result<Clock> {
        match &self.txn {
            Some(t) => Ok(t.clock.clone()),
            None => self.committed_clock(),
        }
    }

    /// The published (committed) clock, even inside a transaction.
    pub fn committed_clock(&self) -> Result<Clock> {
        match &self.txn {
            Some(t) => Ok(t.base_clock.clone()),
            None => {
                let mut c = Clock::new(self.replica.clone());
                if self.store.authority.is_some() {
                    c.observe(self.native(authority::applied_lamport)?);
                } else {
                    c.observe(self.native(|r| r.committed_lamport())?);
                }
                Ok(c)
            }
        }
    }

    /// Iotas written by the active transaction, not yet committed.
    pub fn pending(&self) -> &[Iota] {
        self.txn.as_ref().map_or(&[], |t| &t.pending)
    }

    /// Status of a client request id (committed receipt or unknown).
    pub fn request_status(&self, id: &str) -> Result<RequestStatus> {
        if self.store.authority.is_some() {
            return self.store.journal_request_status(id);
        }
        Ok(match self.native(|r| r.request(id))? {
            None => RequestStatus::Unknown,
            Some(r) => RequestStatus::Committed(RequestReceipt {
                id: r.id,
                digest: r.digest,
                commit_seq: r.commit_seq,
                outcome: r.outcome,
                receipt: None,
            }),
        })
    }

    /// Apply `muts` in `ns`: build events from this session's clock and
    /// replica, admit each against the working state, reduce. Outside a
    /// transaction this is an implicit single-batch command. A rejected
    /// batch changes nothing.
    pub fn apply(&mut self, ns: &Namespace, muts: Vec<Mutation>) -> pim_core::Result<ApplyReport> {
        if self.txn.is_none() {
            // Implicit command: keep its durable commit report.
            let (mut report, commit) = self.transaction_report(|s| s.apply(ns, muts))?;
            report.commit = commit;
            return Ok(report);
        }
        let saved = {
            let t = self.txn.as_ref().expect("checked");
            (t.overlay.clone(), t.clock.clone(), t.pending.len())
        };
        let result = self.stage(ns, muts);
        if result.is_err() {
            let t = self.txn.as_mut().expect("checked");
            t.overlay = saved.0;
            t.clock = saved.1;
            t.pending.truncate(saved.2);
        }
        result
    }

    fn stage(&mut self, ns: &Namespace, muts: Vec<Mutation>) -> pim_core::Result<ApplyReport> {
        use pim_core::authority::{
            MAX_COMMAND_MUTATIONS, MAX_COMMAND_WORKING_SET_BYTES, command_too_large,
        };
        let mut report = ApplyReport::default();
        // Journal-authority command bound (performance budget
        // `command_working_set_limits`): checked before any event of this
        // batch is staged, so a rejection leaves journal, graph, clocks and
        // receipts unchanged (`apply` restores the transaction state).
        let bounded = self.txn.as_ref().is_some_and(|t| t.journal.is_some());
        let mut staged_bytes = 0usize;
        if bounded {
            let t = self.txn.as_ref().expect("in transaction");
            let total = t.pending.len() + muts.len();
            if total > MAX_COMMAND_MUTATIONS {
                return Err(command_too_large(format!(
                    "command has {total} mutations; at most {MAX_COMMAND_MUTATIONS} are \
                     supported in one command"
                )));
            }
            staged_bytes = t.pending.iter().map(iota_bytes).sum();
        }
        for mut m in muts {
            if let Some(spec) = &self.appspec {
                spec.prepare_op(&mut m.op);
            }
            let iota = {
                let t = self.txn.as_mut().expect("in transaction");
                pim_core::build_iota(ns, &mut t.clock, m, now_ms())?
            };
            pim_core::admit(&*self, &self.blocking, self.appspec.as_ref(), ns, &iota)?;
            if iota.op.is_create() {
                report.created.push(iota.target);
            }
            self.read_fault()?;
            let repo = Repo::shared(&self.conn, &self.cache);
            let policy = &self.store.policy;
            let t = self.txn.as_mut().expect("in transaction");
            if bounded {
                staged_bytes += iota_bytes(&iota);
                if staged_bytes > MAX_COMMAND_WORKING_SET_BYTES {
                    return Err(command_too_large(format!(
                        "command working set exceeds {MAX_COMMAND_WORKING_SET_BYTES} bytes of \
                         staged events"
                    )));
                }
            }
            t.overlay.fold(&repo, &iota, policy, true)?;
            t.pending.push(iota);
            report.iotas += 1;
        }
        Ok(report)
    }

    /// Predict the ids [`Session::apply`] would assign to the creates in
    /// `muts`, given it is the next write of this session's transaction.
    pub fn predict_create_ids(
        &self,
        ns: &Namespace,
        muts: &[Mutation],
    ) -> pim_core::Result<Vec<NodeId>> {
        let mut clock = self.clock()?;
        let mut ids = Vec::new();
        for m in muts {
            let mut m = m.clone();
            if let Some(spec) = &self.appspec {
                spec.prepare_op(&mut m.op);
            }
            let iota = pim_core::build_iota(ns, &mut clock, m, 0)?;
            if iota.op.is_create() {
                ids.push(iota.target);
            }
        }
        Ok(ids)
    }

    /// Commit with an optional request receipt `(id, digest, outcome)`.
    /// Returns the pim-ladybug error so callers can tell
    /// [`Error::CommitOutcomeUnknown`] from a rejected write.
    pub fn commit_with(
        &mut self,
        request: Option<(&str, &str, &serde_json::Value)>,
    ) -> Result<CommitReport> {
        let t = self.txn.take().ok_or_else(|| {
            Error::Pim(pim_core::Error::Internal("no transaction is active".into()))
        })?;
        if self.store.authority.is_some() {
            return self.commit_journal(t, request);
        }
        if t.pending.is_empty() && request.is_none() {
            return Ok(CommitReport {
                iotas: 0,
                namespaces: vec![],
                lamport: t.base_clock.lamport(),
                receipt: None,
            });
        }
        let repo = Repo::shared(&self.conn, &self.cache);
        let (_, namespaces) = self
            .store
            .persist(&repo, &t.overlay, &t.pending, "command", request)?;
        Ok(CommitReport {
            iotas: t.pending.len(),
            namespaces,
            lamport: t.clock.lamport(),
            receipt: None,
        })
    }

    /// Run `f` as one request-scoped complete command with idempotent
    /// retry semantics: an exact retry (same id and digest) returns the
    /// committed outcome without executing `f`; reusing the id with a
    /// different digest is a conflict. `f` returns the outcome JSON stored
    /// with the request.
    pub fn run_request(
        &mut self,
        id: &str,
        digest: &str,
        f: impl FnOnce(&mut Self) -> pim_core::Result<serde_json::Value>,
    ) -> Result<RequestOutcome> {
        if self.txn.is_some() {
            return Err(Error::Pim(pim_core::Error::Internal(
                "a request must be a complete top-level command".into(),
            )));
        }
        if self.store.authority.is_some() {
            return self.run_request_journal(id, digest, f);
        }
        let check = |s: &Self| -> Result<Option<RequestReceipt>> {
            match s.request_status(id)? {
                RequestStatus::Unknown => Ok(None),
                RequestStatus::Committed(r) if r.digest == digest => Ok(Some(r)),
                RequestStatus::Committed(_) => Err(request_reused(id)),
            }
        };
        if let Some(r) = check(self)? {
            return Ok(RequestOutcome::Replayed(r));
        }
        self.begin()?;
        // Re-check under the writer lock: a concurrent session may have
        // committed the same request since.
        match check(self) {
            Ok(Some(r)) => {
                self.rollback()?;
                return Ok(RequestOutcome::Replayed(r));
            }
            Ok(None) => {}
            Err(e) => {
                let _ = self.rollback();
                return Err(e);
            }
        }
        let outcome = match f(self) {
            Ok(v) => v,
            Err(e) => {
                let _ = self.rollback();
                return Err(e.into());
            }
        };
        let report = self.commit_with(Some((id, digest, &outcome)))?;
        Ok(RequestOutcome::Committed { report, outcome })
    }

    fn txn_ref(&self) -> Option<&Txn<'s>> {
        self.txn.as_ref()
    }
}

fn no_txn() -> pim_core::Error {
    pim_core::Error::Internal("no transaction is active".into())
}

impl Transactional for Session<'_> {
    fn begin(&mut self) -> pim_core::Result<()> {
        if self.txn.is_some() {
            return Err(pim_core::Error::Internal(
                "a transaction is already active (use a savepoint to nest)".into(),
            ));
        }
        let writer = self.store.lock_writer()?;
        // Journal-authority stores: take the command-wide writer lease,
        // resolve any unknown publication, catch the native graph up to the
        // journal head and admit against it (applied head = journal head).
        let mut clock = Clock::new(self.replica.clone());
        let journal = if self.store.authority.is_some() {
            let jt = self.store.journal_begin(&self.repo())?;
            clock.observe(jt.parent_lamport());
            Some(jt)
        } else {
            // Catch up to the committed state under the writer lock.
            clock.observe(self.native(|r| r.committed_lamport())?);
            None
        };
        self.txn = Some(Txn {
            _writer: writer,
            journal,
            base_clock: clock.clone(),
            clock,
            overlay: Overlay::default(),
            pending: Vec::new(),
            savepoints: Vec::new(),
        });
        Ok(())
    }

    fn commit(&mut self) -> pim_core::Result<CommitReport> {
        Ok(self.commit_with(None)?)
    }

    fn rollback(&mut self) -> pim_core::Result<()> {
        self.txn.take().map(|_| ()).ok_or_else(no_txn)
    }

    fn in_transaction(&self) -> bool {
        self.txn.is_some()
    }

    fn savepoint(&mut self) -> pim_core::Result<SavepointId> {
        let t = self.txn.as_mut().ok_or_else(no_txn)?;
        t.savepoints.push(Mark {
            overlay: t.overlay.clone(),
            clock: t.clock.clone(),
            pending: t.pending.len(),
        });
        Ok(SavepointId::new(t.savepoints.len() - 1))
    }

    fn rollback_to(&mut self, sp: SavepointId) -> pim_core::Result<()> {
        let t = self.txn.as_mut().ok_or_else(no_txn)?;
        if sp.index() >= t.savepoints.len() {
            return Err(pim_core::Error::Internal(format!(
                "unknown savepoint {}",
                sp.index()
            )));
        }
        let mark = t.savepoints.drain(sp.index()..).next().expect("checked");
        t.overlay = mark.overlay;
        t.clock = mark.clock;
        t.pending.truncate(mark.pending);
        Ok(())
    }

    fn release(&mut self, sp: SavepointId) -> pim_core::Result<()> {
        let t = self.txn.as_mut().ok_or_else(no_txn)?;
        if sp.index() >= t.savepoints.len() {
            return Err(pim_core::Error::Internal(format!(
                "unknown savepoint {}",
                sp.index()
            )));
        }
        t.savepoints.truncate(sp.index());
        Ok(())
    }
}

impl pim_core::CommandStore for Session<'_> {
    fn apply(&mut self, ns: &Namespace, muts: Vec<Mutation>) -> pim_core::Result<ApplyReport> {
        Session::apply(self, ns, muts)
    }

    fn predict_create_ids(
        &self,
        ns: &Namespace,
        muts: &[Mutation],
    ) -> pim_core::Result<Vec<NodeId>> {
        Session::predict_create_ids(self, ns, muts)
    }

    fn set_appspec(&mut self, spec: Option<AppSpec>) {
        Session::set_appspec(self, spec)
    }

    fn appspec(&self) -> Option<&AppSpec> {
        Session::appspec(self)
    }

    fn writer_replica(&self) -> ReplicaId {
        self.replica.clone()
    }

    /// Committed namespaces, plus the open transaction's new ones.
    fn journal_namespaces(&self) -> pim_core::Result<Vec<Namespace>> {
        let mut names: BTreeSet<Namespace> = self
            .native(|r| r.namespaces())?
            .into_iter()
            .filter(|n| n.events > 0)
            .map(|n| n.name)
            .collect();
        if let Some(t) = self.txn_ref() {
            names.extend(t.pending.iter().map(|i| i.ns.clone()));
        }
        Ok(names.into_iter().collect())
    }
}

impl GraphRead for Session<'_> {
    /// Narrow visible read (design D3): primary-key anchored, live rows
    /// only; merge state is read only by [`GraphRead::merge_record`].
    fn node(&self, id: &NodeId) -> pim_core::Result<Option<Node>> {
        if let Some(d) = self.txn_ref().and_then(|t| t.overlay.records.get(id)) {
            return Ok(d.cur.visible().cloned());
        }
        Ok(self.native(|r| r.visible_node(id))?)
    }

    fn merge_record(&self, id: &NodeId) -> pim_core::Result<Option<NodeRecord>> {
        if let Some(d) = self.txn_ref().and_then(|t| t.overlay.records.get(id)) {
            return Ok(Some(d.cur.clone()));
        }
        Ok(self.native(|r| r.record(id))?)
    }

    fn scan_nodes(
        &self,
        ns: Option<&Namespace>,
        after: Option<&NodeId>,
        limit: usize,
    ) -> pim_core::Result<Vec<Node>> {
        let overlay = self.txn_ref().map(|t| &t.overlay.records);
        let extra = overlay.map_or(0, BTreeMap::len);
        let mut page: BTreeMap<NodeId, Node> = self.native(|r| {
            let ids = r.scan_ids(ns, after, limit + extra)?;
            // Same filters as `scan_ids`, bounded by its last id: exactly
            // the scanned ids, in one bulk statement per child table.
            match ids.last() {
                None => Ok(BTreeMap::new()),
                Some(last) => Ok(r
                    .visible_range(ns, after, Some(last))?
                    .into_iter()
                    .map(|n| (n.id, n))
                    .collect()),
            }
        })?;
        if let Some(over) = overlay {
            for (id, d) in over {
                if after.is_some_and(|a| id <= a) {
                    continue;
                }
                match d.cur.visible() {
                    Some(n) if ns.is_none_or(|ns| &n.ns == ns) => {
                        page.insert(*id, n.clone());
                    }
                    _ => {
                        page.remove(id);
                    }
                }
            }
        }
        Ok(page.into_values().take(limit).collect())
    }

    fn outgoing(&self, id: &NodeId) -> pim_core::Result<Vec<Edge>> {
        if let Some(d) = self.txn_ref().and_then(|t| t.overlay.records.get(id)) {
            return Ok(d.cur.node.edges_out.clone());
        }
        Ok(self.native(|r| r.outgoing(id))?)
    }

    fn incoming(&self, id: &NodeId) -> pim_core::Result<Vec<Edge>> {
        let mut out: Vec<(NodeId, Edge)> = self.native(|r| r.incoming(id))?;
        if let Some(t) = self.txn_ref() {
            let over = &t.overlay.records;
            out.retain(|(owner, _)| !over.contains_key(owner));
            for (owner, d) in over {
                for e in &d.cur.node.edges_out {
                    if &e.to == id {
                        out.push((*owner, e.clone()));
                    }
                }
            }
            out.sort_by_key(|a| (a.0, a.1.id));
        }
        Ok(out.into_iter().map(|(_, e)| e).collect())
    }

    fn edge(&self, from: &NodeId, id: &EdgeId) -> pim_core::Result<Option<Edge>> {
        Ok(self.outgoing(from)?.into_iter().find(|e| &e.id == id))
    }

    fn nodes_in(&self, ns: &Namespace) -> pim_core::Result<Vec<Node>> {
        if !self.plain() {
            return pim_core::read::scan_all(self, Some(ns));
        }
        Ok(self.native(|r| r.visible_range(Some(ns), None, None))?)
    }

    fn all_nodes(&self) -> pim_core::Result<Vec<Node>> {
        if !self.plain() {
            return pim_core::read::scan_all(self, None);
        }
        Ok(self.native(|r| r.visible_range(None, None, None))?)
    }

    fn live_node_ids(&self, ns: &Namespace) -> pim_core::Result<Vec<NodeId>> {
        if !self.plain() {
            return Ok(self
                .nodes_in(ns)?
                .into_iter()
                .filter(|n| !n.tombstoned)
                .map(|n| n.id)
                .collect());
        }
        Ok(self.native(|r| r.live_node_ids(ns))?)
    }

    /// Bulk adjacency of committed state; `None` inside a write
    /// transaction (the overlay is merged by the point reads).
    fn namespace_adjacency(
        &self,
        ns: &Namespace,
    ) -> pim_core::Result<Option<pim_core::read::NamespaceAdjacency>> {
        if !self.plain() {
            return Ok(None);
        }
        Ok(Some(self.native(|r| r.namespace_adjacency(ns))?))
    }

    /// One native read-only transaction around `f` (nested calls join it).
    /// Inside a write transaction the session holds the store's writer
    /// lock, so committed state cannot change and `f` runs directly.
    fn read_snapshot(&self, f: &mut dyn FnMut() -> pim_core::Result<()>) -> pim_core::Result<()> {
        if self.snapshot.get() || !self.plain() {
            return f();
        }
        self.read_fault()?;
        let want = self.fresh_target()?;
        let repo = self.repo();
        repo.control("BEGIN TRANSACTION READ ONLY")?;
        repo.note_read_txn();
        if let Some(want) = want
            && let Err(e) = authority::check_fresh(&repo, &want)
        {
            let _ = repo.control("ROLLBACK");
            return Err(e.into());
        }
        self.snapshot.set(true);
        let guard = SnapshotGuard { s: self };
        let r = f();
        drop(guard);
        match r {
            Ok(()) => Ok(self.repo().control("COMMIT")?),
            Err(e) => {
                let _ = self.repo().control("ROLLBACK");
                Err(e)
            }
        }
    }
}

/// Clears the snapshot flag; if the snapshot body panicked, also rolls the
/// read-only transaction back so the connection stays usable.
struct SnapshotGuard<'a, 's> {
    s: &'a Session<'s>,
}

impl Drop for SnapshotGuard<'_, '_> {
    fn drop(&mut self) {
        self.s.snapshot.set(false);
        if std::thread::panicking() {
            let _ = self.s.repo().control("ROLLBACK");
        }
    }
}
