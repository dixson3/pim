//! Journal-authority mode of [`LadybugStore`] (journal-authority contract,
//! sections 2–5).
//!
//! # Layout
//!
//! ```text
//! <store>/
//!   pim-journal-store.json  top-level envelope (store/journal identity)
//!   journal/                private Git command journal — the ONLY authority
//!   native/                 derived Ladybug materialization
//!                           (envelope format `pim-ladybug-materialized-store`)
//!   native-evidence/        preserved replaced native materializations
//! ```
//!
//! # Command path
//!
//! `begin` takes the store's in-process writer lock and then the journal's
//! command-wide writer lease (cross-process), resolves any unknown
//! publication, catches the native graph up to the journal head
//! ([`LadybugStore::materialize_committed`] for every missing command) and
//! admits against the head (native applied head must equal journal head).
//! Staging, reduction and savepoints are unchanged (transaction-owned
//! overlay). `commit` freezes the exact envelope, publishes it once
//! (`Rejected` / `AuthorityOutcomeUnknown` / committed) and, only for a
//! confirmed commit, materializes it natively in one native transaction
//! that writes graph rows (visible + hidden), derived events, clocks,
//! request index, commit row and the applied-head receipt together. A
//! native failure after publication is `CommittedPending`, never a rollback
//! of the authority.
//!
//! # Rebuild
//!
//! [`LadybugStore::rebuild_native`] builds an isolated candidate from the
//! complete validated journal, verifies it against an independent fold of
//! the journal's events, preserves the previous native directory under
//! `native-evidence/` (finite retention) and publishes the candidate. It
//! refuses when the previous native state shows applied history the
//! journal does not contain (possible authority loss).

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

use crate::command_journal::GitCommandJournal;
use crate::command_journal::{BarrierMode, PublishHook};
use pim_core::authority::{
    self as auth, Admission, CommandDraft, CommandEnvelope, CommandJournal, CommandKind,
    CommandOutcome, CommandReceipt, FrozenResult, HeadId, JournalIdentity, MemoryCommandJournal,
    PublishOutcome, RequestIdentity, Resolution, UnknownPublication, WriterLease,
};
use serde_json::json;

use super::*;
use crate::envelope::{
    JOURNAL_DIR, JOURNAL_STORE_FORMAT, JOURNAL_STORE_VERSION, JournalStoreEnvelope,
    MATERIALIZED_ENVELOPE_FORMAT, NATIVE_DIR, NATIVE_EVIDENCE_DIR,
};
use crate::repo::AppliedRow;

/// Replaced native materializations kept under `native-evidence/`.
pub const NATIVE_EVIDENCE_RETAIN: usize = 3;

/// Format name of an [`AuthorityBackup`] document.
pub const AUTHORITY_BACKUP_FORMAT: &str = "pim-authority-backup";
/// Supported [`AuthorityBackup`] version.
pub const AUTHORITY_BACKUP_VERSION: u32 = 1;

/// One command of an [`AuthorityBackup`]: its authority root identity and
/// exact envelope.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BackupCommand {
    /// Root identity (sequence + Git commit id) of the command.
    pub head: HeadId,
    /// The exact authoritative envelope.
    pub envelope: CommandEnvelope,
}

/// Full authority backup: the complete command chain of one journal up to
/// a captured head (genesis first). Distinct from an event export: command
/// boundaries, request identities and frozen results are preserved.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AuthorityBackup {
    /// [`AUTHORITY_BACKUP_FORMAT`].
    pub format: String,
    /// [`AUTHORITY_BACKUP_VERSION`].
    pub version: u32,
    /// Store identity of the backed-up store.
    pub store_id: String,
    /// Journal identity of the backed-up journal.
    pub journal_id: String,
    /// Captured head (the last command).
    pub head: HeadId,
    /// The complete chain, genesis first.
    pub commands: Vec<BackupCommand>,
}

impl AuthorityBackup {
    /// Structural validation (format, identities, contiguous chain ending
    /// at `head`). Root identities are validated by republication on
    /// restore.
    pub fn check(&self) -> Result<()> {
        let bad = |reason: String| Err(Error::BackupInvalid { reason });
        if self.format != AUTHORITY_BACKUP_FORMAT || self.version != AUTHORITY_BACKUP_VERSION {
            return bad(format!(
                "unsupported backup format {} v{}",
                self.format, self.version
            ));
        }
        let Some(first) = self.commands.first() else {
            return bad("backup holds no commands (genesis missing)".into());
        };
        if first.envelope.kind != CommandKind::Genesis || first.head.sequence != 0 {
            return bad("backup does not start at the journal genesis".into());
        }
        for (i, c) in self.commands.iter().enumerate() {
            if c.head.sequence != i as u64 || c.envelope.sequence != i as u64 {
                return bad(format!("backup chain is not contiguous at position {i}"));
            }
            if c.envelope.identity.journal_id != self.journal_id
                || c.envelope.identity.store_id != self.store_id
            {
                return bad(format!("command {i} belongs to another journal or store"));
            }
            if i > 0 && c.envelope.parent.as_ref() != Some(&self.commands[i - 1].head) {
                return bad(format!(
                    "command {i} does not name its predecessor as parent"
                ));
            }
        }
        if self.commands.last().map(|c| &c.head) != Some(&self.head) {
            return bad("backup head is not its last command".into());
        }
        Ok(())
    }
}

/// Outcome of [`LadybugStore::restore_authority`].
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize)]
pub struct RestoreAuthorityReport {
    /// Restored (and materialized) head.
    pub head: HeadId,
    /// Commands restored (genesis excluded).
    pub commands: usize,
    /// Journal identity (equal to the backup's).
    pub journal_id: String,
}

fn backup_mismatch(want: &HeadId, got: &HeadId) -> Error {
    Error::BackupInvalid {
        reason: format!(
            "republished root {} at sequence {} does not reproduce backed-up root {} \
             (closure or envelope altered)",
            got.id, got.sequence, want.id
        ),
    }
}

/// `(parent, private staging path)` next to absent store `path`.
fn staging_path(path: &Path, tag: &str) -> Result<(PathBuf, PathBuf)> {
    let name = path.file_name().ok_or_else(|| Error::Io {
        path: path.to_path_buf(),
        source: std::io::Error::other("store path has no file name"),
    })?;
    let parent = match path.parent() {
        Some(p) if !p.as_os_str().is_empty() => p.to_path_buf(),
        _ => PathBuf::from("."),
    };
    // The parent must already exist: a missing parent is never created.
    let staged = parent.join(format!(
        ".{}.pim-staging-{tag}-{}",
        name.to_string_lossy(),
        &envelope::random_id()?[..8]
    ));
    Ok((parent, staged))
}

/// Result schema of frozen command results written by sessions.
const RESULT_SCHEMA: &str = "pim-ladybug-command";
/// Result schema of import commands.
const IMPORT_SCHEMA: &str = "pim-ladybug-import";

enum Backend {
    Git(Box<GitCommandJournal>),
    Memory(MemoryCommandJournal),
}

impl Backend {
    fn j(&self) -> &dyn CommandJournal {
        match self {
            Backend::Git(g) => g.as_ref(),
            Backend::Memory(m) => m,
        }
    }
}

/// The authoritative command journal of a journal-authority store.
pub(crate) struct Authority {
    root: Option<PathBuf>,
    journal: Mutex<Backend>,
    identity: JournalIdentity,
    unresolved: Mutex<Option<UnknownPublication>>,
}

impl Authority {
    pub(crate) fn root(&self) -> Option<PathBuf> {
        self.root.clone()
    }

    fn path(&self) -> PathBuf {
        self.root
            .clone()
            .unwrap_or_else(|| PathBuf::from("<memory>"))
    }

    fn with<R>(&self, f: impl FnOnce(&dyn CommandJournal) -> R) -> R {
        let g = self.journal.lock().unwrap_or_else(|p| p.into_inner());
        f(g.j())
    }

    pub(crate) fn head(&self) -> Result<HeadId> {
        self.with(|j| j.head()).map_err(|e| self.refused(e))
    }

    fn history(&self) -> Result<Vec<(HeadId, CommandEnvelope)>> {
        self.with(|j| j.history()).map_err(|e| self.refused(e))
    }

    fn refused(&self, e: pim_core::Error) -> Error {
        Error::AuthorityRefused {
            path: self.path(),
            reason: e.to_string(),
        }
    }

    /// Bounded lease acquisition that never holds the journal mutex while
    /// waiting (readers of the journal are not blocked by a waiting writer).
    fn acquire(&self, timeout: Duration) -> Result<WriterLease> {
        let deadline = Instant::now() + timeout;
        loop {
            match self.with(|j| j.acquire_writer(Duration::ZERO)) {
                Ok(l) => return Ok(l),
                Err(pim_core::Error::DbBusy(m)) => {
                    if Instant::now() >= deadline {
                        return Err(Error::Pim(pim_core::Error::DbBusy(m)));
                    }
                    std::thread::sleep(Duration::from_millis(2));
                }
                Err(e) => return Err(Error::Pim(e)),
            }
        }
    }

    /// Resolve a remembered unknown publication under `lease`. A command
    /// that turns out committed stays committed (catch-up applies it); one
    /// still unknown keeps blocking admission.
    fn resolve_pending(&self, lease: &WriterLease) -> Result<()> {
        let pending = self
            .unresolved
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .clone();
        let Some(u) = pending else {
            return Ok(());
        };
        match self.with(|j| j.resolve(lease, &u)) {
            Resolution::Committed(_) | Resolution::NotPublished => {
                *self.unresolved.lock().unwrap_or_else(|p| p.into_inner()) = None;
                Ok(())
            }
            Resolution::StillUnknown(u2) => {
                *self.unresolved.lock().unwrap_or_else(|p| p.into_inner()) = Some(u2.clone());
                Err(Error::CommandOutcome(Box::new(
                    CommandOutcome::AuthorityOutcomeUnknown { publication: u2 },
                )))
            }
        }
    }
}

/// The journal part of an open write transaction.
pub(crate) struct JournalTxn {
    lease: WriterLease,
    parent: HeadId,
    parent_env: Box<CommandEnvelope>,
}

impl JournalTxn {
    pub(crate) fn parent_lamport(&self) -> u64 {
        self.parent_env.clocks.lamport
    }
}

/// Outcome of [`LadybugStore::materialize_committed`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Materialization {
    /// The command was applied now.
    Applied,
    /// The native applied marker already named this command (idempotent).
    AlreadyApplied,
}

/// Result of [`LadybugStore::rebuild_native`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NativeRebuildReport {
    /// Journal head the candidate was built to.
    pub head: HeadId,
    /// Commands applied (genesis excluded).
    pub commands: usize,
    /// Original events applied.
    pub events: usize,
    /// Records written (verified against an independent fold).
    pub records: usize,
    /// Where the replaced native directory was preserved, if one existed.
    pub preserved: Option<PathBuf>,
    /// Evidence directories removed by finite retention.
    pub pruned: Vec<PathBuf>,
    /// Bytes retained under `native-evidence/` after retention.
    pub evidence_bytes: u64,
}

fn decode_err(what: &str) -> Error {
    Error::Decode(format!(
        "materialized store metadata {what} is missing or invalid"
    ))
}

/// The native applied-head receipt.
pub(crate) fn read_applied(r: &Repo<'_, '_>) -> Result<HeadId> {
    let sequence = r
        .meta_value(keys::APPLIED_SEQUENCE)?
        .and_then(|s| s.parse::<u64>().ok())
        .ok_or_else(|| decode_err(keys::APPLIED_SEQUENCE))?;
    let id = r
        .meta_value(keys::APPLIED_HEAD)?
        .ok_or_else(|| decode_err(keys::APPLIED_HEAD))?;
    Ok(HeadId { sequence, id })
}

/// The store-wide lamport of the applied head (includes clock-only advances).
pub(crate) fn applied_lamport(r: &Repo<'_, '_>) -> Result<u64> {
    r.meta_value(keys::APPLIED_LAMPORT)?
        .and_then(|s| s.parse::<u64>().ok())
        .ok_or_else(|| decode_err(keys::APPLIED_LAMPORT))
}

/// Inside a native read snapshot: the applied marker must be at or past
/// the authority head captured at call acceptance.
pub(crate) fn check_fresh(r: &Repo<'_, '_>, want: &HeadId) -> Result<()> {
    let applied = read_applied(r)?;
    if applied.sequence < want.sequence {
        return Err(Error::NotCurrent {
            journal: want.sequence,
            applied: applied.sequence,
        });
    }
    if applied.sequence == want.sequence && applied.id != want.id {
        return Err(Error::AuthorityRefused {
            path: PathBuf::from("<native>"),
            reason: format!(
                "native applied head {} at sequence {} is not the journal head {}",
                applied.id, applied.sequence, want.id
            ),
        });
    }
    Ok(())
}

/// The applied head must be a root of the validated chain. Anything else
/// (beyond the head, or a different root at that sequence) is evidence that
/// authoritative history was lost or replaced: refuse, change nothing.
fn check_on_chain(
    applied: &HeadId,
    history: &[(HeadId, CommandEnvelope)],
    path: &Path,
) -> Result<()> {
    match history.get(applied.sequence as usize) {
        Some((h, _)) if h == applied => Ok(()),
        _ => Err(Error::AuthorityRefused {
            path: path.to_path_buf(),
            reason: format!(
                "native applied head {}/{} is not on the authoritative chain (journal head {}): \
                 authoritative history may have been lost or replaced; refusing without changes",
                applied.sequence,
                applied.id,
                history.len().saturating_sub(1)
            ),
        }),
    }
}

fn kind_name(k: &CommandKind) -> String {
    match k {
        CommandKind::Genesis => "genesis".into(),
        CommandKind::Mutation => "command".into(),
        CommandKind::Import { .. } => "import".into(),
        CommandKind::Maintenance { phase, .. } => format!("maintenance-{phase}"),
    }
}

fn result_json(r: &FrozenResult) -> serde_json::Value {
    serde_json::from_str(&r.body).unwrap_or_else(|_| serde_json::Value::String(r.body.clone()))
}

fn receipt_to_request(r: &CommandReceipt) -> RequestReceipt {
    RequestReceipt {
        id: r
            .request
            .as_ref()
            .map(|q| q.key.clone())
            .unwrap_or_default(),
        digest: r
            .request
            .as_ref()
            .map(|q| q.digest.clone())
            .unwrap_or_default(),
        commit_seq: r.head.sequence,
        outcome: result_json(&r.result),
        receipt: Some(Box::new(r.clone())),
    }
}

fn init_materialized(
    db: &Database,
    store_uuid: &str,
    identity: &NativeIdentity,
    journal: &JournalIdentity,
    genesis: &HeadId,
) -> Result<()> {
    let conn = Connection::new(db)?;
    let repo = Repo::new(&conn);
    for ddl in schema::STORE_DDL.iter().chain(schema::MATERIALIZED_DDL) {
        repo.control(ddl)?;
    }
    write_txn(&repo, |r| {
        for (k, v) in [
            (keys::FORMAT, schema::MATERIALIZED_FORMAT_NAME.to_string()),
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
            (keys::AUTHORITY, "journal".to_string()),
            (keys::JOURNAL_ID, journal.journal_id.clone()),
            (keys::JOURNAL_STORE_ID, journal.store_id.clone()),
            (
                keys::MATERIALIZER_SCHEMA,
                auth::MATERIALIZER_SCHEMA.to_string(),
            ),
            (keys::APPLIED_SEQUENCE, genesis.sequence.to_string()),
            (keys::APPLIED_HEAD, genesis.id.clone()),
            (keys::APPLIED_LAMPORT, "0".to_string()),
        ] {
            r.put_meta(k, &v)?;
        }
        Ok(())
    })
}

fn bare_store(
    db: Database,
    location: Location,
    store_uuid: String,
    identity: NativeIdentity,
    policy: MergeTable,
) -> LadybugStore {
    LadybugStore {
        db,
        location,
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
    }
}

fn canonical_root(path: &Path) -> Result<PathBuf> {
    match fs::symlink_metadata(path) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Err(Error::Absent {
            path: path.to_path_buf(),
        }),
        Err(e) => Err(Error::Io {
            path: path.to_path_buf(),
            source: e,
        }),
        Ok(_) => fs::canonicalize(path).map_err(|source| Error::Io {
            path: path.to_path_buf(),
            source,
        }),
    }
}

fn io_err(path: &Path) -> impl FnOnce(std::io::Error) -> Error + '_ {
    move |source| Error::Io {
        path: path.to_path_buf(),
        source,
    }
}

/// Read and check the top-level envelope; refuse a legacy store.
fn admit_root(root: &Path) -> Result<JournalStoreEnvelope> {
    if fs::symlink_metadata(root.join(envelope::ENVELOPE_FILE)).is_ok() {
        return Err(Error::WrongAuthority {
            path: root.to_path_buf(),
            reason: "this is a legacy native-authoritative store (pim-store.json); the \
                     journal-authority constructor never adopts, migrates or reinterprets it"
                .into(),
        });
    }
    if !root.is_dir() {
        return Err(Error::NotAStore {
            path: root.to_path_buf(),
            reason: "not a directory".into(),
        });
    }
    envelope::read_journal_store(root)?.ok_or_else(|| Error::NotAStore {
        path: root.to_path_buf(),
        reason: format!("no {} envelope", envelope::JOURNAL_STORE_FILE),
    })
}

fn open_git(
    root: &Path,
    env: &JournalStoreEnvelope,
    hook: Option<Arc<dyn PublishHook>>,
) -> Result<GitCommandJournal> {
    let dir = root.join(JOURNAL_DIR);
    let refused = |reason: String| Error::AuthorityRefused {
        path: dir.clone(),
        reason,
    };
    if !dir.is_dir() {
        return Err(refused(
            "the command journal is missing; a journal-authority store is never recreated \
             from native state"
                .into(),
        ));
    }
    let j = match hook {
        None => GitCommandJournal::open(&dir),
        Some(h) => GitCommandJournal::open_with(&dir, h, BarrierMode::Full),
    }
    .map_err(|e| refused(e.to_string()))?;
    let id = j.identity().map_err(|e| refused(e.to_string()))?;
    if id.journal_id != env.journal_id || id.store_id != env.store_id {
        return Err(refused(format!(
            "journal identity {}/{} does not match the store envelope {}/{} (foreign journal)",
            id.journal_id, id.store_id, env.journal_id, env.store_id
        )));
    }
    Ok(j)
}

fn rebuild_required(path: &Path, reason: impl Into<String>) -> Error {
    Error::NativeRebuildRequired {
        path: path.to_path_buf(),
        reason: reason.into(),
    }
}

fn dir_bytes(p: &Path) -> u64 {
    let Ok(m) = fs::symlink_metadata(p) else {
        return 0;
    };
    if m.is_dir() {
        fs::read_dir(p)
            .map(|rd| rd.flatten().map(|e| dir_bytes(&e.path())).sum())
            .unwrap_or(0)
    } else {
        m.len()
    }
}

impl LadybugStore {
    fn authority(&self) -> Result<&Authority> {
        self.authority
            .as_ref()
            .ok_or_else(|| Error::WrongAuthority {
                path: PathBuf::from("<store>"),
                reason: "not a journal-authority store".into(),
            })
    }

    fn writer_wait(&self) -> Duration {
        *self
            .writer_timeout
            .lock()
            .unwrap_or_else(|p| p.into_inner())
    }

    // ---- construction ------------------------------------------------------

    /// Create a new journal-authority store at absent `path`: private Git
    /// command journal (genesis published durably) plus an empty derived
    /// native materialization at the genesis head, assembled in a private
    /// staging directory and published with an atomic no-clobber rename.
    pub fn create_journal(path: impl AsRef<Path>, config: &EngineConfig) -> Result<Self> {
        Self::create_journal_with_policy(path, config, MergeTable::new())
    }

    /// [`LadybugStore::create_journal`] with a merge table.
    pub fn create_journal_with_policy(
        path: impl AsRef<Path>,
        config: &EngineConfig,
        policy: MergeTable,
    ) -> Result<Self> {
        let path = path.as_ref();
        Self::stage_journal_store(path, config, |dir| {
            let store_id = envelope::random_id()?;
            let journal = GitCommandJournal::init(dir, &store_id)?;
            Ok((store_id, journal))
        })?;
        Self::open_journal_with_policy(path, config, policy)
    }

    /// Assemble a complete journal-authority store in a private staging
    /// directory next to absent `path` and publish it with an atomic
    /// no-clobber rename. `init_journal` creates the Git command journal
    /// in the given directory and returns `(store_id, journal)`; anything it
    /// publishes there is invisible at `path` until the final rename.
    fn stage_journal_store(
        path: &Path,
        config: &EngineConfig,
        init_journal: impl FnOnce(&Path) -> Result<(String, GitCommandJournal)>,
    ) -> Result<()> {
        let identity = native::verify_linked()?;
        if fs::symlink_metadata(path).is_ok() {
            return Err(Error::PathExists {
                path: path.to_path_buf(),
            });
        }
        let name = path.file_name().ok_or_else(|| Error::Io {
            path: path.to_path_buf(),
            source: std::io::Error::other("store path has no file name"),
        })?;
        let parent = match path.parent() {
            Some(p) if !p.as_os_str().is_empty() => p.to_path_buf(),
            _ => PathBuf::from("."),
        };
        let staging = parent.join(format!(
            ".{}.pim-staging-{}",
            name.to_string_lossy(),
            &envelope::random_id()?[..8]
        ));
        fs::create_dir(&staging).map_err(io_err(&staging))?;
        let built = (|| -> Result<()> {
            let (store_id, journal) = init_journal(&staging.join(JOURNAL_DIR))?;
            let jid = journal.identity()?;
            // The empty materialization is applied at the genesis root, not
            // at the head: a journal staged with commands (authority restore)
            // is materialized by ordered catch-up when the store is opened.
            let genesis = journal
                .history()?
                .into_iter()
                .next()
                .map(|(h, _)| h)
                .ok_or_else(|| Error::AuthorityRefused {
                    path: staging.join(JOURNAL_DIR),
                    reason: "staged journal has no genesis root".into(),
                })?;
            if genesis.sequence != 0 {
                return Err(Error::AuthorityRefused {
                    path: staging.join(JOURNAL_DIR),
                    reason: "staged journal history does not start at genesis".into(),
                });
            }
            drop(journal);
            envelope::publish_new(&staging.join(NATIVE_DIR), |st| {
                let db_path = st.join(envelope::DATABASE_FILE);
                let uuid = envelope::random_id()?;
                {
                    let db = Database::new(&db_path, system(config))?;
                    init_materialized(&db, &uuid, &identity, &jid, &genesis)?;
                    Connection::new(&db)?.query("CHECKPOINT")?;
                }
                let header = envelope::read_db_header(&db_path)?;
                Ok(envelope::new_envelope_of(
                    MATERIALIZED_ENVELOPE_FORMAT,
                    &uuid,
                    &identity,
                    &header,
                    now_ms(),
                ))
            })?;
            envelope::write_journal_store(
                &staging,
                &JournalStoreEnvelope {
                    format: JOURNAL_STORE_FORMAT.into(),
                    version: JOURNAL_STORE_VERSION,
                    store_id,
                    journal_id: jid.journal_id,
                    created_at_ms: now_ms(),
                },
            )?;
            envelope::rename_noclobber(&staging, path)?;
            crate::command_journal::sync_dir(&parent).map_err(io_err(&parent))
        })();
        if let Err(e) = built {
            if fs::symlink_metadata(&staging).is_ok() {
                let _ = fs::remove_dir_all(&staging);
            }
            return Err(e);
        }
        Ok(())
    }

    /// Whether `path` holds a journal-authority store (its top-level
    /// `pim-journal-store.json` exists). Reads nothing else.
    pub fn is_journal_store(path: impl AsRef<Path>) -> bool {
        path.as_ref().join(envelope::JOURNAL_STORE_FILE).is_file()
    }

    /// Create a new journal-authority store at absent `path` holding
    /// exactly `events` (original events, never re-stamped) as **one**
    /// atomic import command. The store is built, imported and materialized
    /// in a private staging directory and only then published at `path`
    /// with a no-clobber rename: a crash leaves `path` absent or complete.
    /// `before_publish` runs on the staged, fully imported store directory
    /// (verification/tests) before publication.
    pub fn create_journal_from_events(
        path: impl AsRef<Path>,
        config: &EngineConfig,
        events: &[Iota],
        before_publish: impl FnOnce(&Path) -> Result<()>,
    ) -> Result<ImportReport> {
        let path = path.as_ref();
        if fs::symlink_metadata(path).is_ok() {
            return Err(Error::PathExists {
                path: path.to_path_buf(),
            });
        }
        let (parent, staged) = staging_path(path, "import")?;
        let built = (|| -> Result<ImportReport> {
            let report = {
                let store = Self::create_journal(&staged, config)?;
                let report = if events.is_empty() {
                    ImportReport::default()
                } else {
                    store.import_events(events)?
                };
                let head = store.journal_head()?;
                if store.applied_head()? != head {
                    return Err(Error::NotCurrent {
                        journal: head.sequence,
                        applied: store.applied_head()?.sequence,
                    });
                }
                report
            };
            before_publish(&staged)?;
            envelope::rename_noclobber(&staged, path)?;
            crate::command_journal::sync_dir(&parent).map_err(io_err(&parent))?;
            Ok(report)
        })();
        if built.is_err() && fs::symlink_metadata(&staged).is_ok() {
            let _ = fs::remove_dir_all(&staged);
        }
        built
    }

    /// Read-only original-event export of the journal-authority store at
    /// `path`, sourced from one captured authority head of the validated
    /// Git command journal (never from the derived native graph, which is
    /// not opened). Returns the export and the head it captures.
    pub fn read_journal_export(path: impl AsRef<Path>) -> Result<(Export, HeadId)> {
        let root = canonical_root(path.as_ref())?;
        let env = admit_root(&root)?;
        let history = Self::journal_history_at(&root)?;
        let head =
            history
                .last()
                .map(|(h, _)| h.clone())
                .ok_or_else(|| Error::AuthorityRefused {
                    path: root.join(JOURNAL_DIR),
                    reason: "empty command journal".into(),
                })?;
        let lamport = history.last().map_or(0, |(_, e)| e.clocks.lamport);
        let mut by_ns: BTreeMap<Namespace, Vec<Iota>> = BTreeMap::new();
        for (_, e) in history {
            for x in e.events {
                by_ns.entry(x.iota.ns.clone()).or_default().push(x.iota);
            }
        }
        for v in by_ns.values_mut() {
            pim_core::journal::sort_iotas(v);
        }
        Ok((
            Export {
                store_uuid: env.store_id.clone(),
                namespaces: by_ns.into_iter().collect(),
                lamport,
            },
            head,
        ))
    }

    /// Full authority backup of the journal-authority store at `path`: the
    /// complete validated command chain (every envelope with its exact
    /// original events, request identity, clocks and frozen result) up to
    /// one captured head. Read-only; the native graph is not opened. This
    /// is a different contract from an event export: it preserves command
    /// boundaries, receipts and request deduplication history.
    pub fn backup_authority_at(path: impl AsRef<Path>) -> Result<AuthorityBackup> {
        let root = canonical_root(path.as_ref())?;
        let env = admit_root(&root)?;
        let history = Self::journal_history_at(&root)?;
        let head =
            history
                .last()
                .map(|(h, _)| h.clone())
                .ok_or_else(|| Error::AuthorityRefused {
                    path: root.join(JOURNAL_DIR),
                    reason: "empty command journal".into(),
                })?;
        Ok(AuthorityBackup {
            format: AUTHORITY_BACKUP_FORMAT.into(),
            version: AUTHORITY_BACKUP_VERSION,
            store_id: env.store_id.clone(),
            journal_id: env.journal_id.clone(),
            head,
            commands: history
                .into_iter()
                .map(|(head, envelope)| BackupCommand { head, envelope })
                .collect(),
        })
    }

    /// Restore a full authority backup into a new journal-authority store
    /// at absent `path` (no-clobber). The private journal is re-created
    /// from the backup's genesis and every command is republished in order
    /// through the durable publication protocol; each republished root must
    /// reproduce the backed-up head identity exactly (closure validation),
    /// otherwise nothing is published. The native graph is then
    /// materialized from the restored journal in staging, and the complete
    /// store is published with an atomic no-clobber rename.
    pub fn restore_authority(
        backup: &AuthorityBackup,
        path: impl AsRef<Path>,
        config: &EngineConfig,
    ) -> Result<RestoreAuthorityReport> {
        let path = path.as_ref();
        backup.check()?;
        if fs::symlink_metadata(path).is_ok() {
            return Err(Error::PathExists {
                path: path.to_path_buf(),
            });
        }
        let (parent, staged) = staging_path(path, "restore")?;
        let built = (|| -> Result<RestoreAuthorityReport> {
            Self::stage_journal_store(&staged, config, |dir| {
                let genesis = &backup.commands[0];
                let journal = GitCommandJournal::init_from_genesis(dir, &genesis.envelope)?;
                let g = journal.head()?;
                if g != genesis.head {
                    return Err(backup_mismatch(&genesis.head, &g));
                }
                let lease = journal.acquire_writer(Duration::from_secs(10))?;
                let mut parent = g;
                for c in &backup.commands[1..] {
                    match journal.publish(&lease, &parent, &c.envelope) {
                        PublishOutcome::Committed(r) => {
                            if r.head != c.head {
                                return Err(backup_mismatch(&c.head, &r.head));
                            }
                            parent = r.head;
                        }
                        PublishOutcome::Rejected(r) => {
                            return Err(Error::BackupInvalid {
                                reason: format!(
                                    "command {} at sequence {} was rejected on restore: {}",
                                    c.envelope.command_id, c.head.sequence, r.detail
                                ),
                            });
                        }
                        PublishOutcome::Unknown(u) => {
                            return Err(Error::BackupInvalid {
                                reason: format!(
                                    "restore publication outcome unknown at {}: {}",
                                    u.stage, u.detail
                                ),
                            });
                        }
                    }
                }
                drop(lease);
                Ok((backup.store_id.clone(), journal))
            })?;
            let store = Self::open_journal(&staged, config)?;
            store.try_catch_up(Duration::from_secs(30))?;
            let head = store.journal_head()?;
            let applied = store.applied_head()?;
            if head != backup.head || applied != head {
                return Err(Error::BackupInvalid {
                    reason: format!(
                        "restored journal head {}/{} applied {} does not match backup head {}",
                        head.sequence, head.id, applied.sequence, backup.head.sequence
                    ),
                });
            }
            store.verify()?;
            let identity = store.journal_identity()?;
            drop(store);
            envelope::rename_noclobber(&staged, path)?;
            crate::command_journal::sync_dir(&parent).map_err(io_err(&parent))?;
            Ok(RestoreAuthorityReport {
                head,
                commands: backup.commands.len() - 1,
                journal_id: identity.journal_id,
            })
        })();
        if built.is_err() && fs::symlink_metadata(&staged).is_ok() {
            let _ = fs::remove_dir_all(&staged);
        }
        built
    }

    /// Open a journal-authority store. Refuses (changing nothing) a legacy
    /// native-authoritative store, a damaged/foreign/missing journal, a
    /// native materialization of another journal, and a native applied head
    /// that is not on the authoritative chain; reports a missing or damaged
    /// materialization as [`Error::NativeRebuildRequired`]. Committed but
    /// unapplied commands are materialized (catch-up) when the writer lease
    /// is available; otherwise reads report [`Error::NotCurrent`].
    pub fn open_journal(path: impl AsRef<Path>, config: &EngineConfig) -> Result<Self> {
        Self::open_journal_with_policy(path, config, MergeTable::new())
    }

    /// [`LadybugStore::open_journal`] with a merge table.
    pub fn open_journal_with_policy(
        path: impl AsRef<Path>,
        config: &EngineConfig,
        policy: MergeTable,
    ) -> Result<Self> {
        Self::open_journal_inner(path.as_ref(), config, policy, None)
    }

    /// Test-only: open with a publication hook on the Git journal.
    #[cfg(feature = "fault-injection")]
    #[doc(hidden)]
    pub fn open_journal_with_hook(
        path: impl AsRef<Path>,
        config: &EngineConfig,
        policy: MergeTable,
        hook: Arc<dyn PublishHook>,
    ) -> Result<Self> {
        Self::open_journal_inner(path.as_ref(), config, policy, Some(hook))
    }

    fn open_journal_inner(
        path: &Path,
        config: &EngineConfig,
        policy: MergeTable,
        hook: Option<Arc<dyn PublishHook>>,
    ) -> Result<Self> {
        native::verify_linked()?;
        let root = canonical_root(path)?;
        let env = admit_root(&root)?;
        let journal = open_git(&root, &env, hook)?;
        let jid = journal.identity()?;
        let history = journal.history().map_err(|e| Error::AuthorityRefused {
            path: root.join(JOURNAL_DIR),
            reason: e.to_string(),
        })?;
        let native_dir = root.join(NATIVE_DIR);
        if fs::symlink_metadata(&native_dir).is_err() {
            return Err(rebuild_required(
                &native_dir,
                "the native materialization is absent",
            ));
        }
        // Possible authority loss is decided from a READ-ONLY native open
        // before any writable open, so a refusal changes no native byte
        // (the native state is then the only evidence of the lost history).
        if let Some(prev) = previous_applied(&native_dir, config) {
            check_on_chain(&prev, &history, &root)?;
        }
        let mut store =
            Self::open_native_store(&native_dir, config, policy, MATERIALIZED_ENVELOPE_FORMAT)
                .map_err(|e| match e {
                    Error::AlreadyOpen { .. }
                    | Error::OwnedElsewhere { .. }
                    | Error::UnsupportedPlatform { .. }
                    | Error::NativeMismatch { .. }
                    | Error::NewerFormat { .. }
                    | Error::IncompatibleEngine { .. } => e,
                    other => rebuild_required(&native_dir, other.to_string()),
                })?;
        let meta = store
            .metadata()
            .map_err(|e| rebuild_required(&native_dir, e.to_string()))?;
        for (k, v) in [
            (keys::AUTHORITY, "journal".to_string()),
            (keys::JOURNAL_ID, jid.journal_id.clone()),
            (keys::JOURNAL_STORE_ID, jid.store_id.clone()),
            (
                keys::MATERIALIZER_SCHEMA,
                auth::MATERIALIZER_SCHEMA.to_string(),
            ),
        ] {
            if meta.get(k) != Some(&v) {
                return Err(rebuild_required(
                    &native_dir,
                    format!(
                        "native metadata {k}={:?} does not match the journal ({v:?})",
                        meta.get(k)
                    ),
                ));
            }
        }
        let applied = store
            .read(read_applied)
            .map_err(|e| rebuild_required(&native_dir, e.to_string()))?;
        check_on_chain(&applied, &history, &root)?;
        store.authority = Some(Authority {
            root: Some(root),
            journal: Mutex::new(Backend::Git(Box::new(journal))),
            identity: jid,
            unresolved: Mutex::new(None),
        });
        // Best effort: a busy lease or a failing native write leaves the
        // store open with committed-pending commands (reads say so).
        let _ = store.try_catch_up(Duration::from_millis(500));
        Ok(store)
    }

    /// A volatile journal-authority store: in-memory command journal (no
    /// durable-disk promise) plus an in-memory native materialization, with
    /// the same protocol, outcomes and freshness rules.
    pub fn memory_journal(config: &EngineConfig) -> Result<Self> {
        Self::memory_journal_with_policy(config, MergeTable::new())
    }

    /// [`LadybugStore::memory_journal`] with a merge table.
    pub fn memory_journal_with_policy(config: &EngineConfig, policy: MergeTable) -> Result<Self> {
        let identity = native::verify_linked()?;
        let db = Database::in_memory(system(config))?;
        let store_uuid = envelope::random_id()?;
        let jid = JournalIdentity::new(envelope::random_id()?, store_uuid.clone());
        let mj = MemoryCommandJournal::new(jid.clone(), ReplicaId::new("pim-genesis"), now_ms())?;
        let genesis = mj.head()?;
        init_materialized(&db, &store_uuid, &identity, &jid, &genesis)?;
        let mut store = bare_store(db, Location::Memory, store_uuid, identity, policy);
        store.authority = Some(Authority {
            root: None,
            journal: Mutex::new(Backend::Memory(mj)),
            identity: jid,
            unresolved: Mutex::new(None),
        });
        Ok(store)
    }

    /// Test-only: inject a fault into a volatile (memory) command journal.
    #[cfg(feature = "fault-injection")]
    #[doc(hidden)]
    pub fn inject_journal_fault(&self, fault: auth::MemoryFault) -> Result<()> {
        let a = self.authority()?;
        let g = a.journal.lock().unwrap_or_else(|p| p.into_inner());
        match &*g {
            Backend::Memory(m) => {
                m.inject(fault);
                Ok(())
            }
            Backend::Git(_) => Err(Error::Conflict(
                "journal faults are only injectable into a memory journal".into(),
            )),
        }
    }

    // ---- authority accessors -------------------------------------------------

    /// True for journal-authority stores.
    pub fn is_journal_authority(&self) -> bool {
        self.authority.is_some()
    }

    /// The command journal's identity (journal-authority stores).
    pub fn journal_identity(&self) -> Result<JournalIdentity> {
        Ok(self.authority()?.identity.clone())
    }

    /// The current validated authoritative head.
    pub fn journal_head(&self) -> Result<HeadId> {
        self.authority()?.head()
    }

    /// The complete validated authoritative chain (genesis first).
    pub fn journal_history(&self) -> Result<Vec<(HeadId, CommandEnvelope)>> {
        self.authority()?.history()
    }

    /// The native applied-head receipt.
    pub fn applied_head(&self) -> Result<HeadId> {
        self.authority()?;
        self.read(read_applied)
    }

    /// Derived native event rows (diagnostic/parity access; the journal
    /// remains the event source for replay and export).
    pub fn native_events(&self) -> Result<Vec<Iota>> {
        self.authority()?;
        self.read(|r| r.events(None))
    }

    /// Natively applied commands (`PimApplied`), by sequence.
    pub fn applied_commands(&self) -> Result<Vec<AppliedRow>> {
        self.authority()?;
        self.read(|r| r.applied_rows())
    }

    /// The unresolved unknown publication blocking admission, if any.
    pub fn unresolved_publication(&self) -> Option<UnknownPublication> {
        self.authority.as_ref().and_then(|a| {
            a.unresolved
                .lock()
                .unwrap_or_else(|p| p.into_inner())
                .clone()
        })
    }

    /// Read-only request-status resolution from the journal of the store at
    /// `path`, without opening (or requiring an intact) native
    /// materialization.
    pub fn journal_request_status_at(path: impl AsRef<Path>, key: &str) -> Result<RequestStatus> {
        let root = canonical_root(path.as_ref())?;
        let env = admit_root(&root)?;
        let j = open_git(&root, &env, None)?;
        Ok(
            match j
                .receipt_for_request(key)
                .map_err(|e| Error::AuthorityRefused {
                    path: root.join(JOURNAL_DIR),
                    reason: e.to_string(),
                })? {
                None => RequestStatus::Unknown,
                Some(r) => RequestStatus::Committed(receipt_to_request(&r)),
            },
        )
    }

    /// Read-only authority head of the journal-authority store at `path`
    /// (validated chain; no native open). An independent oracle for
    /// clients and tests while an owner serves the store.
    pub fn journal_head_at(path: impl AsRef<Path>) -> Result<HeadId> {
        let root = canonical_root(path.as_ref())?;
        let env = admit_root(&root)?;
        let j = open_git(&root, &env, None)?;
        j.head().map_err(|e| Error::AuthorityRefused {
            path: root.join(JOURNAL_DIR),
            reason: e.to_string(),
        })
    }

    /// Read-only validated history of the journal-authority store at
    /// `path` (no native open).
    pub fn journal_history_at(path: impl AsRef<Path>) -> Result<Vec<(HeadId, CommandEnvelope)>> {
        let root = canonical_root(path.as_ref())?;
        let env = admit_root(&root)?;
        let j = open_git(&root, &env, None)?;
        j.history().map_err(|e| Error::AuthorityRefused {
            path: root.join(JOURNAL_DIR),
            reason: e.to_string(),
        })
    }

    pub(super) fn journal_request_status(&self, key: &str) -> Result<RequestStatus> {
        let a = self.authority()?;
        Ok(
            match a
                .with(|j| j.receipt_for_request(key))
                .map_err(|e| a.refused(e))?
            {
                None => RequestStatus::Unknown,
                Some(r) => RequestStatus::Committed(receipt_to_request(&r)),
            },
        )
    }

    // ---- materialization -------------------------------------------------------

    /// Apply the committed `env` published at `head` to the native store in
    /// ONE native transaction: derived events, namespace clocks, graph rows
    /// (visible + hidden state; `overlay` when the staging overlay is at
    /// hand, else a fold inside the transaction), commit row, request index,
    /// `PimApplied` row and the applied-head receipt. Requires the native
    /// applied head to equal `env`'s parent; an already-applied `head` is
    /// idempotent success; any other position is refused (ordered catch-up
    /// is [`LadybugStore::catch_up`]).
    pub(super) fn materialize_committed(
        &self,
        repo: &Repo<'_, '_>,
        head: &HeadId,
        env: &CommandEnvelope,
        overlay: Option<&Overlay>,
    ) -> Result<Materialization> {
        let parent = env
            .parent
            .clone()
            .ok_or_else(|| Error::Conflict("genesis is never materialized".into()))?;
        if head.sequence != env.sequence {
            return Err(Error::Conflict(format!(
                "head sequence {} does not match envelope sequence {}",
                head.sequence, env.sequence
            )));
        }
        #[cfg(feature = "fault-injection")]
        if self.fault() == Some(Fault::HangAfterPublish) {
            hang_here("after-publish");
        }
        let events: Vec<Iota> = env.events.iter().map(|e| e.iota.clone()).collect();
        let kind = kind_name(&env.kind);
        let result = write_txn(repo, |r| {
            let applied = read_applied(r)?;
            if &applied == head {
                return Ok(Materialization::AlreadyApplied);
            }
            if applied != parent {
                return Err(Error::Conflict(format!(
                    "native applied head {} is not the parent {} of command {}; ordered \
                     catch-up or rebuild is required",
                    applied.sequence, parent.sequence, env.sequence
                )));
            }
            let seq = r.next_commit_seq()?;
            let mut clocks: BTreeMap<Namespace, (u64, u64)> = BTreeMap::new();
            for (ord, iota) in events.iter().enumerate() {
                let key = codec::event_key(iota);
                if r.event_payload(&key)?.is_some() {
                    return Err(conflicting_event(&key));
                }
                r.insert_event(iota, seq, ord as u64)?;
                let c = clocks.entry(iota.ns.clone()).or_insert((0, 0));
                c.0 = c.0.max(iota.lamport);
                c.1 += 1;
            }
            r.bump_namespaces(&clocks)?;
            match overlay {
                Some(o) => {
                    for d in o.records.values() {
                        r.upsert_record(d.base.as_ref(), &d.cur)?;
                    }
                }
                None => {
                    let mut work = Overlay::default();
                    for iota in &events {
                        work.fold(r, iota, &self.policy, false)?;
                    }
                    for d in work.records.values() {
                        r.upsert_record(d.base.as_ref(), &d.cur)?;
                    }
                }
            }
            #[cfg(feature = "fault-injection")]
            if self.fault() == Some(Fault::NativeStatementAfterWrites) {
                r.put_meta(keys::FORMAT, "duplicate")?;
            }
            r.insert_commit(&CommitRow {
                seq,
                kind: kind.clone(),
                request_id: env.request.as_ref().map(|q| q.key.clone()),
                events: events.len() as u64,
                lamport: env.clocks.lamport,
                namespaces: env.namespaces(),
                committed_at: env.recorded_at_ms,
            })?;
            if let Some(q) = &env.request {
                r.insert_request(&RequestRow {
                    id: q.key.clone(),
                    digest: q.digest.clone(),
                    commit_seq: seq,
                    outcome: result_json(&env.result),
                })?;
            }
            r.insert_applied(&AppliedRow {
                seq: head.sequence,
                head: head.id.clone(),
                command_id: env.command_id.clone(),
                kind: kind.clone(),
                request_key: env.request.as_ref().map(|q| q.key.clone()),
                events: events.len() as u64,
                lamport: env.clocks.lamport,
            })?;
            r.set_meta(keys::APPLIED_SEQUENCE, &head.sequence.to_string())?;
            r.set_meta(keys::APPLIED_HEAD, &head.id)?;
            r.set_meta(keys::APPLIED_LAMPORT, &env.clocks.lamport.to_string())?;
            #[cfg(feature = "fault-injection")]
            if self.fault() == Some(Fault::HangBeforeCommit) {
                hang_here("before-commit");
            }
            Ok(Materialization::Applied)
        })?;
        #[cfg(feature = "fault-injection")]
        if self.fault() == Some(Fault::HangAfterCommit) {
            hang_here("after-commit");
        }
        #[cfg(feature = "fault-injection")]
        if self.fault() == Some(Fault::LostCommitAck) {
            return Err(Error::CommitOutcomeUnknown {
                request_id: env.request.as_ref().map(|q| q.key.clone()),
                cause: "injected lost native acknowledgement".into(),
            });
        }
        Ok(result)
    }

    /// Materialize every committed command after the native applied head,
    /// in order (caller holds the writer lock and the lease). Refuses an
    /// applied head that is not on the authoritative chain.
    pub(crate) fn catch_up(&self, repo: &Repo<'_, '_>) -> Result<HeadId> {
        let a = self.authority()?;
        let head = a.head()?;
        let applied = read_txn(repo, read_applied)?;
        if applied == head {
            return Ok(head);
        }
        let history = a.history()?;
        check_on_chain(&applied, &history, &a.path())?;
        for (h, e) in history.iter().skip(applied.sequence as usize + 1) {
            self.materialize_committed(repo, h, e, None)?;
        }
        Ok(head)
    }

    /// Take the writer lock and lease (bounded) and catch up.
    pub fn try_catch_up(&self, wait: Duration) -> Result<HeadId> {
        let a = self.authority()?;
        let _w = self
            .writer
            .acquire(wait)
            .ok_or_else(|| Error::Pim(pim_core::Error::DbBusy("store writer is busy".into())))?;
        let lease = a.acquire(wait)?;
        a.resolve_pending(&lease)?;
        let conn = Connection::new(&self.db)?;
        self.catch_up(&Repo::new(&conn))
    }

    /// Lease + resolution + catch-up + admission for a new command.
    ///
    /// While an earlier command is unresolved (unknown publication) or
    /// committed but not applied and catch-up fails, the NEW command is
    /// certainly not published: it is a typed `Rejected { AdmissionBlocked }`
    /// outcome (never validated against stale graph state, never queued).
    /// Detected authority damage stays [`Error::AuthorityRefused`].
    pub(super) fn journal_begin(&self, repo: &Repo<'_, '_>) -> Result<JournalTxn> {
        let a = self.authority()?;
        let lease = a.acquire(self.writer_wait())?;
        let blocked = |e: Error| -> Error {
            match e {
                e @ (Error::AuthorityRefused { .. } | Error::Pim(pim_core::Error::DbBusy(_))) => e,
                other => admission_blocked(&other.to_string()),
            }
        };
        a.resolve_pending(&lease).map_err(blocked)?;
        self.catch_up(repo).map_err(blocked)?;
        let applied = read_txn(repo, read_applied)?;
        match a
            .with(|j| auth::admit(j, &lease, Some(&applied), None))
            .map_err(|e| a.refused(e))?
        {
            Admission::Fresh {
                parent,
                parent_envelope,
            } => Ok(JournalTxn {
                lease,
                parent,
                parent_env: parent_envelope,
            }),
            Admission::Blocked { journal, applied } => Err(admission_blocked(&format!(
                "native applied head {} is behind journal head {}",
                applied.map_or(0, |h| h.sequence),
                journal.sequence
            ))),
            Admission::Replay(_) | Admission::Conflict { .. } => Err(Error::Pim(
                pim_core::Error::Internal("unexpected request admission".into()),
            )),
        }
    }

    /// Publish `env` (admitted against `parent` under `lease`) and, only
    /// for a confirmed commit, materialize it.
    fn publish_and_apply(
        &self,
        repo: &Repo<'_, '_>,
        lease: &WriterLease,
        parent: &HeadId,
        env: &CommandEnvelope,
        overlay: Option<&Overlay>,
    ) -> Result<CommandOutcome> {
        let a = self.authority()?;
        let published = a.with(|j| j.publish(lease, parent, env));
        if let PublishOutcome::Unknown(u) = &published {
            *a.unresolved.lock().unwrap_or_else(|p| p.into_inner()) = Some(u.clone());
        }
        Ok(CommandOutcome::from_publication(published, |receipt| {
            self.materialize_committed(repo, &receipt.head, env, overlay)
                .map(|_| receipt.head.clone())
                .map_err(|e| e.to_string())
        }))
    }

    // ---- journal-sourced replay / export / verify / import -------------------

    fn journal_events(&self) -> Result<(Vec<Iota>, u64)> {
        let history = self.authority()?.history()?;
        let lamport = history.last().map_or(0, |(_, e)| e.clocks.lamport);
        let events = history
            .into_iter()
            .flat_map(|(_, e)| e.events.into_iter().map(|x| x.iota))
            .collect();
        Ok((events, lamport))
    }

    pub(super) fn journal_replay(&self, ns: Option<&Namespace>) -> Result<Vec<Iota>> {
        let (mut events, _) = self.journal_events()?;
        events.retain(|i| ns.is_none_or(|n| &i.ns == n));
        pim_core::journal::sort_iotas(&mut events);
        Ok(events)
    }

    pub(super) fn journal_export(&self) -> Result<Export> {
        let (events, lamport) = self.journal_events()?;
        let mut by_ns: BTreeMap<Namespace, Vec<Iota>> = BTreeMap::new();
        for iota in events {
            by_ns.entry(iota.ns.clone()).or_default().push(iota);
        }
        for v in by_ns.values_mut() {
            pim_core::journal::sort_iotas(v);
        }
        Ok(Export {
            store_uuid: self.store_uuid.clone(),
            namespaces: by_ns.into_iter().collect(),
            lamport,
        })
    }

    /// Verify the native graph against an independent fold of the
    /// journal's original events. The native applied head must equal the
    /// journal head ([`Error::NotCurrent`] otherwise).
    pub(super) fn journal_verify(&self) -> Result<VerifyReport> {
        let a = self.authority()?;
        let head = a.head()?;
        let (mut events, _) = self.journal_events()?;
        pim_core::journal::sort_iotas(&mut events);
        let stored = self.read(|r| {
            let applied = read_applied(r)?;
            if applied != head {
                return Err(Error::NotCurrent {
                    journal: head.sequence,
                    applied: applied.sequence,
                });
            }
            r.records(None)
        })?;
        let candidate = fold_all(&events, &self.policy);
        Ok(VerifyReport {
            events: events.len(),
            records: candidate.len(),
            mismatched: diff_records(&stored, &candidate),
        })
    }

    /// Import original events as ONE atomic import command: exact
    /// duplicates of journal events are skipped, a different event at an
    /// occupied identity refuses the whole import, nothing is re-stamped and
    /// no local mutation admission is applied.
    pub(super) fn journal_import(&self, iotas: &[Iota]) -> Result<ImportReport> {
        let _w = self.lock_writer()?;
        let conn = Connection::new(&self.db)?;
        let repo = Repo::new(&conn);
        let jt = self.journal_begin(&repo)?;
        let (known, _) = self.journal_events()?;
        let known: BTreeMap<String, String> = known
            .iter()
            .map(|i| (codec::event_key(i), codec::event_payload(i)))
            .collect();
        let mut report = ImportReport::default();
        let mut batch: BTreeMap<String, String> = BTreeMap::new();
        let mut fresh: Vec<Iota> = Vec::new();
        for iota in iotas {
            let key = codec::event_key(iota);
            let payload = codec::event_payload(iota);
            if let Some(prev) = batch.get(&key).or_else(|| known.get(&key)) {
                if *prev == payload {
                    report.duplicates += 1;
                    batch.insert(key, payload);
                    continue;
                }
                return Err(conflicting_event(&key));
            }
            batch.insert(key, payload);
            fresh.push(iota.clone());
        }
        if fresh.is_empty() {
            return Ok(report);
        }
        report.imported = fresh.len();
        let env = CommandEnvelope::command(
            &jt.parent,
            &jt.parent_env,
            CommandDraft {
                command_id: envelope::random_id()?,
                kind: CommandKind::Import {
                    source: "import_events".into(),
                },
                replica: ReplicaId::new("pim-import"),
                recorded_at_ms: now_ms(),
                events: fresh,
                observed_lamport: None,
                metadata: BTreeMap::new(),
                request: None,
                result: FrozenResult::new(
                    IMPORT_SCHEMA,
                    json!({"imported": report.imported, "duplicates": report.duplicates})
                        .to_string(),
                ),
            },
        );
        match self.publish_and_apply(&repo, &jt.lease, &jt.parent, &env, None)? {
            CommandOutcome::CommittedApplied { .. } => Ok(report),
            other => Err(Error::CommandOutcome(Box::new(other))),
        }
    }

    // ---- isolated native rebuild --------------------------------------------

    /// Rebuild the derived native materialization of the (closed)
    /// journal-authority store at `path` from its complete, validated
    /// journal, in an isolated candidate verified against an independent
    /// fold of the journal's events. The replaced native directory is
    /// preserved under `native-evidence/` (the newest
    /// [`NATIVE_EVIDENCE_RETAIN`] are kept). Refuses, changing nothing, when
    /// the journal is damaged/foreign or when the previous native state's
    /// applied head is not on the authoritative chain.
    pub fn rebuild_native(
        path: impl AsRef<Path>,
        config: &EngineConfig,
    ) -> Result<NativeRebuildReport> {
        Self::rebuild_native_with_policy(path, config, MergeTable::new())
    }

    /// [`LadybugStore::rebuild_native`] with a merge table.
    pub fn rebuild_native_with_policy(
        path: impl AsRef<Path>,
        config: &EngineConfig,
        policy: MergeTable,
    ) -> Result<NativeRebuildReport> {
        let identity = native::verify_linked()?;
        let root = canonical_root(path.as_ref())?;
        let env = admit_root(&root)?;
        let native_dir = root.join(NATIVE_DIR);
        let _registration = Registration::claim(&native_dir)?;
        let journal = open_git(&root, &env, None)?;
        let jid = journal.identity()?;
        let lease = journal.acquire_writer(DEFAULT_WRITER_TIMEOUT)?;
        let history = journal.history().map_err(|e| Error::AuthorityRefused {
            path: root.join(JOURNAL_DIR),
            reason: e.to_string(),
        })?;
        // The previous materialization must not show history the journal
        // lacks. An unreadable one is damaged and is preserved as evidence.
        if fs::symlink_metadata(&native_dir).is_ok()
            && let Some(prev) = previous_applied(&native_dir, config)
        {
            check_on_chain(&prev, &history, &root)?;
        }
        // Unpublished candidates of an interrupted rebuild are derived
        // scratch, never published: discard them.
        for e in fs::read_dir(&root).map_err(io_err(&root))?.flatten() {
            let n = e.file_name().to_string_lossy().into_owned();
            if n.starts_with("native-candidate-") || n.starts_with(".native-candidate-") {
                fs::remove_dir_all(e.path()).map_err(io_err(&e.path()))?;
            }
        }
        let head = history.last().expect("genesis").0.clone();
        let cand = root.join(format!("native-candidate-{}", &envelope::random_id()?[..8]));
        let mut counts = (0usize, 0usize, 0usize);
        envelope::publish_new(&cand, |st| {
            let db_path = st.join(envelope::DATABASE_FILE);
            let uuid = envelope::random_id()?;
            {
                let db = Database::new(&db_path, system(config))?;
                init_materialized(&db, &uuid, &identity, &jid, &history[0].0)?;
                let tmp = bare_store(
                    db,
                    Location::Persistent(st.to_path_buf()),
                    uuid.clone(),
                    identity.clone(),
                    policy.clone(),
                );
                let conn = Connection::new(&tmp.db)?;
                let repo = Repo::new(&conn);
                let mut events = Vec::new();
                for (h, e) in history.iter().skip(1) {
                    tmp.materialize_committed(&repo, h, e, None)?;
                    events.extend(e.events.iter().map(|x| x.iota.clone()));
                }
                pim_core::journal::sort_iotas(&mut events);
                let (applied, stored) =
                    read_txn(&repo, |r| Ok((read_applied(r)?, r.records(None)?)))?;
                let expect = fold_all(&events, &policy);
                let bad = diff_records(&stored, &expect);
                if applied != head || !bad.is_empty() {
                    return Err(Error::Corrupt {
                        path: st.to_path_buf(),
                        reason: format!(
                            "rebuild candidate failed verification (applied {}, head {}, {} \
                             records differ)",
                            applied.sequence,
                            head.sequence,
                            bad.len()
                        ),
                    });
                }
                counts = (history.len() - 1, events.len(), expect.len());
                drop(conn);
                Connection::new(&tmp.db)?.query("CHECKPOINT")?;
            }
            let header = envelope::read_db_header(&db_path)?;
            Ok(envelope::new_envelope_of(
                MATERIALIZED_ENVELOPE_FORMAT,
                &uuid,
                &identity,
                &header,
                now_ms(),
            ))
        })?;
        let sync = |d: &Path| crate::command_journal::sync_dir(d).map_err(io_err(d));
        let evidence = root.join(NATIVE_EVIDENCE_DIR);
        let preserved = if fs::symlink_metadata(&native_dir).is_ok() {
            fs::create_dir_all(&evidence).map_err(io_err(&evidence))?;
            let dest = evidence.join(format!("{}-{}", now_ms(), &envelope::random_id()?[..8]));
            fs::rename(&native_dir, &dest).map_err(io_err(&dest))?;
            sync(&evidence)?;
            sync(&root)?;
            Some(dest)
        } else {
            None
        };
        envelope::rename_noclobber(&cand, &native_dir)?;
        sync(&root)?;
        let mut pruned = Vec::new();
        if evidence.is_dir() {
            let mut dirs: Vec<PathBuf> = fs::read_dir(&evidence)
                .map_err(io_err(&evidence))?
                .flatten()
                .map(|e| e.path())
                .collect();
            dirs.sort();
            while dirs.len() > NATIVE_EVIDENCE_RETAIN {
                let old = dirs.remove(0);
                fs::remove_dir_all(&old).map_err(io_err(&old))?;
                pruned.push(old);
            }
            if !pruned.is_empty() {
                sync(&evidence)?;
            }
        }
        drop(lease);
        Ok(NativeRebuildReport {
            head,
            commands: counts.0,
            events: counts.1,
            records: counts.2,
            preserved,
            pruned,
            evidence_bytes: dir_bytes(&evidence),
        })
    }
}

/// Best-effort read of a previous materialization's applied head (read-only
/// native open; `None` when unreadable).
fn previous_applied(native_dir: &Path, config: &EngineConfig) -> Option<HeadId> {
    let db_path = native_dir.join(envelope::DATABASE_FILE);
    let ro = Database::new(&db_path, system(config).read_only(true)).ok()?;
    let conn = Connection::new(&ro).ok()?;
    read_txn(&Repo::new(&conn), read_applied).ok()
}

// ---- sessions ------------------------------------------------------------------

impl Session<'_> {
    /// Journal-authority stores: the authority head a default read must be
    /// current with (`None` inside a write transaction, whose base is the
    /// head under the lease, and for legacy stores).
    pub(super) fn fresh_target(&self) -> Result<Option<HeadId>> {
        if self.txn.is_some() {
            return Ok(None);
        }
        match &self.store.authority {
            Some(a) => Ok(Some(a.head()?)),
            None => Ok(None),
        }
    }

    /// The structured outcome of this session's last published command.
    pub fn last_outcome(&self) -> Option<&CommandOutcome> {
        self.last_outcome.as_ref()
    }

    /// Journal-authority stores: commit the active transaction and return
    /// its structured outcome (`Rejected`, `AuthorityOutcomeUnknown`,
    /// `CommittedApplied`, `CommittedPending`). `None` for an unkeyed
    /// transaction without events (nothing to publish).
    pub fn commit_command(
        &mut self,
        request: Option<(&str, &str, &serde_json::Value)>,
    ) -> Result<Option<CommandOutcome>> {
        if self.store.authority.is_none() {
            return Err(Error::WrongAuthority {
                path: PathBuf::from("<store>"),
                reason: "commit_command requires a journal-authority store".into(),
            });
        }
        self.last_outcome = None;
        match self.commit_with(request) {
            Ok(_) | Err(Error::CommandOutcome(_)) => Ok(self.last_outcome.clone()),
            Err(e) => Err(e),
        }
    }

    pub(super) fn commit_journal(
        &mut self,
        t: Txn<'_>,
        request: Option<(&str, &str, &serde_json::Value)>,
    ) -> Result<CommitReport> {
        let jt = t
            .journal
            .as_ref()
            .ok_or_else(|| Error::Pim(pim_core::Error::Internal("no journal admission".into())))?;
        if t.pending.is_empty() && request.is_none() {
            // Unkeyed and empty: not a retryable command; nothing to publish.
            return Ok(CommitReport {
                iotas: 0,
                namespaces: vec![],
                lamport: t.base_clock.lamport(),
                receipt: None,
            });
        }
        let namespaces = {
            let mut order: Vec<Namespace> = Vec::new();
            for i in &t.pending {
                if !order.contains(&i.ns) {
                    order.push(i.ns.clone());
                }
            }
            order
        };
        let body = match request {
            Some((_, _, outcome)) if !outcome.is_null() => outcome.to_string(),
            // Unkeyed, or keyed without a caller outcome: freeze the default
            // report so an exact retry returns real counts.
            _ => json!({"iotas": t.pending.len(), "namespaces": namespaces}).to_string(),
        };
        let env = CommandEnvelope::command(
            &jt.parent,
            &jt.parent_env,
            CommandDraft {
                command_id: envelope::random_id()?,
                kind: CommandKind::Mutation,
                replica: self.replica.clone(),
                recorded_at_ms: now_ms(),
                events: t.pending.clone(),
                observed_lamport: Some(t.clock.lamport()),
                metadata: BTreeMap::new(),
                request: request.map(|(id, digest, _)| RequestIdentity::v1(id, digest.as_bytes())),
                result: FrozenResult::new(RESULT_SCHEMA, body),
            },
        );
        let repo = Repo::shared(&self.conn, &self.cache);
        let outcome =
            self.store
                .publish_and_apply(&repo, &jt.lease, &jt.parent, &env, Some(&t.overlay))?;
        drop(t);
        self.last_outcome = Some(outcome.clone());
        match outcome {
            CommandOutcome::CommittedApplied { receipt } => Ok(CommitReport {
                iotas: receipt.event_count,
                namespaces,
                lamport: receipt.clocks.lamport,
                receipt: Some(receipt),
            }),
            other => Err(Error::CommandOutcome(Box::new(other))),
        }
    }

    pub(super) fn run_request_journal(
        &mut self,
        id: &str,
        digest: &str,
        f: impl FnOnce(&mut Self) -> pim_core::Result<serde_json::Value>,
    ) -> Result<RequestOutcome> {
        let want = RequestIdentity::v1(id, digest.as_bytes());
        let check = |s: &Self| -> Result<Option<RequestReceipt>> {
            let a = s.store.authority()?;
            match a
                .with(|j| j.receipt_for_request(id))
                .map_err(|e| a.refused(e))?
            {
                None => Ok(None),
                Some(r)
                    if r.request.as_ref().is_some_and(|q| {
                        q.digest_version == want.digest_version && q.digest == want.digest
                    }) =>
                {
                    Ok(Some(receipt_to_request(&r)))
                }
                Some(_) => Err(request_reused(id)),
            }
        };
        if let Some(r) = check(self)? {
            return Ok(RequestOutcome::Replayed(r));
        }
        self.begin()?;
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
}

// ---- admission blocking, request digests, snapshot heads, maintenance ----------

/// Result schema of maintenance acceptance/completion envelopes.
const MAINTENANCE_SCHEMA: &str = "pim-ladybug-maintenance";

/// The new command was certainly not published: admission is blocked by an
/// unresolved or unapplied earlier command.
fn admission_blocked(detail: &str) -> Error {
    Error::CommandOutcome(Box::new(CommandOutcome::Rejected {
        rejection: auth::Rejection {
            reason: auth::RejectReason::AdmissionBlocked,
            detail: detail.to_string(),
        },
    }))
}

/// The journal and applied heads a read was served at: `journal` is the
/// authority head captured at call acceptance, `applied` is the native
/// applied marker read INSIDE the same native snapshot that served the read
/// (`applied >= journal`; a later consistent head is allowed, an older one
/// is refused as not current).
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct SnapshotHeads {
    /// Authority head captured at acceptance.
    pub journal: HeadId,
    /// Native applied head inside the read snapshot.
    pub applied: HeadId,
}

/// Identity of one maintenance operation: a client-generated `token` plus
/// a deterministic operation/target/version.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MaintenanceSpec {
    /// Client-generated token (retained across reconnects).
    pub token: String,
    /// Operation name.
    pub operation: String,
    /// Deterministic target.
    pub target: String,
    /// Operation version.
    pub version: u32,
}

impl MaintenanceSpec {
    fn canonical(&self) -> String {
        json!({"operation": self.operation, "target": self.target, "version": self.version})
            .to_string()
    }

    /// Request key of the acceptance envelope.
    pub fn accepted_key(&self) -> String {
        format!("{}#maintenance-accepted", self.token)
    }

    /// Request key of the completion envelope.
    pub fn completed_key(&self) -> String {
        format!("{}#maintenance-completed", self.token)
    }
}

/// Status of a maintenance token. Acceptance is never reported as
/// completion.
// A short-lived status value returned by a rare read; boxing would only
// complicate callers.
#[allow(clippy::large_enum_variant)]
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum MaintenanceStatus {
    /// No acceptance envelope exists for the token.
    Unknown,
    /// Accepted (durably); not completed.
    Accepted {
        /// Acceptance receipt.
        accepted: CommandReceipt,
    },
    /// Completed (durably), successfully or not (see the frozen result).
    Completed {
        /// Acceptance receipt.
        accepted: CommandReceipt,
        /// Completion receipt (frozen result carries `ok`).
        completed: CommandReceipt,
    },
}

/// Result of [`LadybugStore::run_maintenance`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MaintenanceReport {
    /// Acceptance receipt.
    pub accepted: CommandReceipt,
    /// Completion receipt.
    pub completed: CommandReceipt,
    /// True when both envelopes already existed (exact retry: nothing ran).
    pub replayed: bool,
    /// The operation's frozen completion result.
    pub result: serde_json::Value,
}

impl LadybugStore {
    /// True when a committed receipt's digest is the digest a request with
    /// caller digest `digest` records (journal-authority stores record the
    /// versioned canonical digest of the caller's digest string).
    pub fn request_digest_matches(&self, receipt: &RequestReceipt, digest: &str) -> bool {
        match &self.authority {
            Some(_) => receipt.digest == RequestIdentity::v1("", digest.as_bytes()).digest,
            None => receipt.digest == digest,
        }
    }

    /// Status of maintenance `spec` (read-only; available during native
    /// failure). A token reused for another operation is a conflict.
    pub fn maintenance_status(&self, spec: &MaintenanceSpec) -> Result<MaintenanceStatus> {
        let a = self.authority()?;
        let (acc, comp) = self.maintenance_receipts(a, spec)?;
        Ok(match (acc, comp) {
            (None, _) => MaintenanceStatus::Unknown,
            (Some(accepted), None) => MaintenanceStatus::Accepted { accepted },
            (Some(accepted), Some(completed)) => MaintenanceStatus::Completed {
                accepted,
                completed,
            },
        })
    }

    fn maintenance_receipts(
        &self,
        a: &Authority,
        spec: &MaintenanceSpec,
    ) -> Result<(Option<CommandReceipt>, Option<CommandReceipt>)> {
        let canon = spec.canonical();
        let mut out = Vec::new();
        for key in [spec.accepted_key(), spec.completed_key()] {
            let want = RequestIdentity::v1(&key, canon.as_bytes());
            let r = a
                .with(|j| j.receipt_for_request(&key))
                .map_err(|e| a.refused(e))?;
            if let Some(r) = &r
                && r.request.as_ref().is_none_or(|q| q.digest != want.digest)
            {
                return Err(request_reused(&spec.token));
            }
            out.push(r);
        }
        let comp = out.pop().flatten();
        let acc = out.pop().flatten();
        Ok((acc, comp))
    }

    fn maintenance_envelope(
        jt: &JournalTxn,
        spec: &MaintenanceSpec,
        phase: &str,
        key: &str,
        body: serde_json::Value,
    ) -> Result<CommandEnvelope> {
        let mut metadata = BTreeMap::new();
        metadata.insert("maintenance.token".to_string(), spec.token.clone());
        Ok(CommandEnvelope::command(
            &jt.parent,
            &jt.parent_env,
            CommandDraft {
                command_id: envelope::random_id()?,
                kind: CommandKind::Maintenance {
                    operation: spec.operation.clone(),
                    target: spec.target.clone(),
                    version: spec.version,
                    phase: phase.to_string(),
                },
                replica: ReplicaId::new("pim-maintenance"),
                recorded_at_ms: now_ms(),
                events: vec![],
                observed_lamport: None,
                metadata,
                request: Some(RequestIdentity::v1(key, spec.canonical().as_bytes())),
                result: FrozenResult::new(MAINTENANCE_SCHEMA, body.to_string()),
            },
        ))
    }

    /// Run a deterministic maintenance operation under the command-wide
    /// writer lock and lease: publish its ACCEPTANCE envelope, run `op`,
    /// then publish its COMPLETION envelope (frozen `ok`/`result`/`error`).
    /// Status never reports completion before the completion envelope is
    /// committed. An exact retry of a completed token replays; a token
    /// accepted but not completed (e.g. the owner died) resumes `op` and
    /// completes it. Adds no external side effects.
    pub fn run_maintenance(
        &self,
        spec: &MaintenanceSpec,
        op: impl FnOnce(&Repo<'_, '_>) -> Result<serde_json::Value>,
    ) -> Result<MaintenanceReport> {
        let a = self.authority()?;
        let _w = self.lock_writer()?;
        let (acc, comp) = self.maintenance_receipts(a, spec)?;
        if let (Some(accepted), Some(completed)) = (&acc, &comp) {
            return Ok(MaintenanceReport {
                result: result_json(&completed.result),
                accepted: accepted.clone(),
                completed: completed.clone(),
                replayed: true,
            });
        }
        let conn = Connection::new(&self.db)?;
        let repo = Repo::new(&conn);
        let mut jt = self.journal_begin(&repo)?;
        let applied = |o: CommandOutcome| -> Result<CommandReceipt> {
            match o {
                CommandOutcome::CommittedApplied { receipt } => Ok(receipt),
                other => Err(Error::CommandOutcome(Box::new(other))),
            }
        };
        let accepted = match acc {
            Some(r) => r,
            None => {
                let env = Self::maintenance_envelope(
                    &jt,
                    spec,
                    "accepted",
                    &spec.accepted_key(),
                    json!({"phase": "accepted"}),
                )?;
                let r = applied(self.publish_and_apply(&repo, &jt.lease, &jt.parent, &env, None)?)?;
                *jt.parent_env = a.with(|j| j.envelope(&r.head)).map_err(|e| a.refused(e))?;
                jt.parent = r.head.clone();
                r
            }
        };
        let body = match op(&repo) {
            Ok(v) => json!({"phase": "completed", "ok": true, "result": v}),
            Err(e) => json!({"phase": "completed", "ok": false, "error": e.to_string()}),
        };
        let env = Self::maintenance_envelope(
            &jt,
            spec,
            "completed",
            &spec.completed_key(),
            body.clone(),
        )?;
        let completed = applied(self.publish_and_apply(&repo, &jt.lease, &jt.parent, &env, None)?)?;
        Ok(MaintenanceReport {
            accepted,
            completed,
            replayed: false,
            result: body,
        })
    }
}

impl Session<'_> {
    /// Run `f` inside ONE native read snapshot and report the heads it was
    /// served at (`None` for legacy stores and inside a write transaction,
    /// whose reads see the transaction's own state under the lease). The
    /// journal head is captured at acceptance; the applied marker is read
    /// inside the snapshot, which `read_snapshot` already checked to be
    /// current with respect to authority captured at its start.
    pub fn with_snapshot_heads<T>(
        &self,
        f: impl FnOnce(&Self) -> pim_core::Result<T>,
    ) -> pim_core::Result<(T, Option<SnapshotHeads>)> {
        let want = self.fresh_target()?;
        let mut f = Some(f);
        let mut out = None;
        let mut heads = None;
        self.read_snapshot(&mut || {
            if let Some(w) = &want {
                let applied = self.native(read_applied)?;
                if applied.sequence < w.sequence {
                    return Err(Error::NotCurrent {
                        journal: w.sequence,
                        applied: applied.sequence,
                    }
                    .into());
                }
                heads = Some(SnapshotHeads {
                    journal: w.clone(),
                    applied,
                });
            }
            let f = f.take().expect("snapshot body runs once");
            out = Some(f(self)?);
            Ok(())
        })?;
        Ok((out.expect("snapshot body ran"), heads))
    }
}
