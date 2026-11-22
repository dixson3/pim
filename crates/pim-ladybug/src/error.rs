//! Errors. A native/database failure is always an error, never an empty or
//! not-found result.

use std::path::PathBuf;

/// pim-ladybug error.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    /// This build target has no tested native artifact in the lock.
    #[error("LadybugDB engine is not supported on target {target} (supported: {supported:?})")]
    UnsupportedPlatform {
        target: String,
        supported: Vec<String>,
    },
    /// The linked engine differs from the immutable pin.
    #[error("{what} mismatch: expected {expected}, linked {actual}")]
    NativeMismatch {
        what: &'static str,
        expected: String,
        actual: String,
    },
    /// A native artifact does not match its pinned checksum.
    #[error("checksum mismatch for {path}: expected {expected}, got {actual}")]
    ChecksumMismatch {
        path: PathBuf,
        expected: String,
        actual: String,
    },
    /// The linked static archive cannot be inspected (no build tree).
    #[error("native archive unavailable: {reason}")]
    ArchiveUnavailable { reason: String },
    /// A persistent store path already exists; it is never adopted,
    /// initialised or repaired by the scaffold constructor.
    #[error("{path} already exists; pim-ladybug does not adopt existing paths")]
    PathExists { path: PathBuf },
    /// A store's metadata is not the expected scaffold format.
    #[error("store metadata: {0}")]
    Format(String),
    /// Native engine error (open, query, transaction).
    #[error("LadybugDB: {0}")]
    Native(#[from] lbug::Error),
    /// Safe-open: nothing exists at the store path.
    #[error("{path}: no PIM store exists here")]
    Absent { path: PathBuf },
    /// Safe-open: the path exists but is not a pim-ladybug store (empty
    /// directory, foreign file or directory, bare LadybugDB file). Refused
    /// unchanged.
    #[error("{path} is not a pim-ladybug store: {reason}")]
    NotAStore { path: PathBuf, reason: String },
    /// Safe-open: the store was written by a newer format/schema than this
    /// build supports. Refused unchanged (no downgrade).
    #[error("{path}: {what} {found} is newer than supported {supported}; refusing to open")]
    NewerFormat {
        path: PathBuf,
        what: &'static str,
        found: String,
        supported: String,
    },
    /// Safe-open: an older or otherwise unsupported store format/schema
    /// (including the pre-product scaffold). No automatic migration.
    #[error("{path}: unsupported store format: {reason}")]
    UnsupportedFormat { path: PathBuf, reason: String },
    /// Safe-open: the store was written by a different native engine build
    /// or storage version than the linked, pinned one.
    #[error("{path}: incompatible native engine: {reason}")]
    IncompatibleEngine { path: PathBuf, reason: String },
    /// Safe-open: a store file is truncated, damaged or inconsistent with
    /// its envelope. Refused unchanged; never repaired.
    #[error("{path}: corrupt or inconsistent store: {reason}")]
    Corrupt { path: PathBuf, reason: String },
    /// Safe-open: a store component (envelope, database, WAL) is a symlink
    /// or not a regular file. Aliased components are refused.
    #[error("{path}: store component is a symlink or not a regular file")]
    BadComponent { path: PathBuf },
    /// The store is already open in this process (one Database object per
    /// canonical store).
    #[error("{path}: store is already open in this process")]
    AlreadyOpen { path: PathBuf },
    /// Another process owns (has open) the store, so recovery or
    /// publication cannot take exclusive ownership. Nothing was changed.
    #[error("{path}: store is owned by another process; nothing was changed")]
    OwnedElsewhere { path: PathBuf },
    /// The store is recovery-pending and its isolated recovery was refused
    /// (replay failed or the recovered copy did not validate). The store's
    /// bytes are unchanged.
    #[error("{path}: pending checkpoint recovery refused (store bytes unchanged): {reason}")]
    RecoveryRefused { path: PathBuf, reason: String },
    /// A recovery publication was interrupted (`pim-recovery.json` exists).
    /// Only a writable open under exclusive ownership completes it.
    #[error(
        "{path}: an interrupted recovery publication is pending; open the store writable \
         (exclusive owner) to complete it"
    )]
    RecoveryInterrupted { path: PathBuf },
    /// The path is a journal-authority store root (Git command journal +
    /// derived Ladybug materialization); native-directory admission never
    /// opens or reinterprets it. Refused unchanged.
    #[error(
        "{path} is a journal-authority store; open it with the journal-authority constructor \
         (LadybugStore::open_journal)"
    )]
    JournalAuthorityStore { path: PathBuf },
    /// The path holds a store in a retired on-disk format. It is never
    /// opened, served, migrated, adopted or modified; detection only reads
    /// the envelope.
    #[error(
        "{path} is a native-authoritative store (format {format:?}, pim-store.json at the \
         store root); that store format is retired and this build never opens, serves or \
         migrates it. The store was left unchanged"
    )]
    RetiredFormat { path: PathBuf, format: String },
    /// The directory is not what the constructor admits: for example the
    /// derived materialization of a journal-authority store offered as a
    /// store root. Never adopted, salvaged or downgraded; refused unchanged.
    #[error("{path}: wrong store authority: {reason}")]
    WrongAuthority { path: PathBuf, reason: String },
    /// The authoritative command journal is damaged, foreign, or
    /// inconsistent with the store. Refused with every byte preserved;
    /// never a fallback to an older prefix or to native state.
    #[error("{path}: command journal refused: {reason}")]
    AuthorityRefused { path: PathBuf, reason: String },
    /// The derived native materialization is missing, damaged, foreign or
    /// diverged from the intact journal. Nothing was changed; the native
    /// data is rebuilt from the journal by the offline rebuild
    /// (`pim owner maintenance --action rebuild`).
    #[error(
        "{path}: native materialization must be rebuilt from the journal: {reason}; stop the \
         store's owner and run `pim owner maintenance --action rebuild` for this store"
    )]
    NativeRebuildRequired { path: PathBuf, reason: String },
    /// A full authority backup document is malformed or does not reproduce
    /// its recorded command roots on restore. Nothing was published.
    #[error("authority backup refused: {reason}")]
    BackupInvalid { reason: String },
    /// A journal-authority read could not be served at the authority head
    /// captured at acceptance: committed commands are not yet materialized.
    #[error(
        "graph is not current: journal head {journal}, native applied head {applied}; \
         committed commands are pending materialization"
    )]
    NotCurrent { journal: u64, applied: u64 },
    /// A journal-authority command did not end `committed_applied`: it was
    /// rejected (certainly not committed), its authority outcome is unknown
    /// (resolve under ownership; never an ordinary rejection), or it is
    /// committed but native materialization is pending. The structured
    /// outcome is preserved.
    #[error("command outcome {}: {}", .0.code(), describe_outcome(.0))]
    CommandOutcome(Box<pim_core::authority::CommandOutcome>),
    /// A conflicting event, request or concurrent change.
    #[error("conflict: {0}")]
    Conflict(String),
    /// The native commit was attempted but its outcome is unknown (for
    /// example the COMMIT statement failed or its acknowledgement was
    /// lost). Distinct from a rejected write: query the request status or
    /// retry with the same request id.
    ///
    /// Reconciliation ([`Error::reconciliation`]): with a request id, query
    /// the request status or retry with the same id and payload digest
    /// (exactly-once). Without one, the command is never replayed
    /// automatically; reconcile by exporting/verifying the journal.
    #[error(
        "commit outcome unknown (request {request_id:?}): {cause}; {}",
        reconciliation_for(request_id.as_deref())
    )]
    CommitOutcomeUnknown {
        request_id: Option<String>,
        cause: String,
    },
    /// A PIM-level error (admission, invalid arguments, ...), preserved
    /// unchanged.
    #[error(transparent)]
    Pim(#[from] pim_core::Error),
    /// A stored value could not be decoded (damaged graph or journal row).
    #[error("decode: {0}")]
    Decode(String),
    /// Filesystem error.
    #[error("{path}: {source}")]
    Io {
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },
}

/// Result alias.
pub type Result<T> = std::result::Result<T, Error>;

impl Error {
    /// Stable machine-readable code (aligned with pim-core codes where one
    /// applies).
    pub fn code(&self) -> &'static str {
        match self {
            Error::Pim(e) => e.code(),
            Error::Conflict(_) => "conflict",
            Error::Absent { .. } => "not_found",
            Error::AlreadyOpen { .. } | Error::OwnedElsewhere { .. } => "db_busy",
            Error::RecoveryInterrupted { .. } => "recovery_pending",
            Error::RecoveryRefused { .. } => "recovery_refused",
            Error::NotCurrent { .. } => "not_current",
            Error::CommandOutcome(o) => o.code(),
            Error::NativeRebuildRequired { .. } => "rebuild_required",
            Error::AuthorityRefused { .. } => "authority_refused",
            Error::BackupInvalid { .. } => "invalid_args",
            Error::JournalAuthorityStore { .. }
            | Error::RetiredFormat { .. }
            | Error::WrongAuthority { .. } => "unsupported",
            Error::Io { .. } => "io_error",
            Error::CommitOutcomeUnknown { .. } => "commit_unknown",
            Error::UnsupportedPlatform { .. }
            | Error::NotAStore { .. }
            | Error::NewerFormat { .. }
            | Error::UnsupportedFormat { .. }
            | Error::IncompatibleEngine { .. }
            | Error::BadComponent { .. } => "unsupported",
            _ => "internal_error",
        }
    }

    /// For [`Error::CommitOutcomeUnknown`]: how the caller reconciles the
    /// unknown outcome.
    pub fn reconciliation(&self) -> Option<&'static str> {
        match self {
            Error::CommitOutcomeUnknown { request_id, .. } => {
                Some(reconciliation_for(request_id.as_deref()))
            }
            _ => None,
        }
    }
}

fn describe_outcome(o: &pim_core::authority::CommandOutcome) -> String {
    use pim_core::authority::CommandOutcome as O;
    match o {
        O::Rejected { rejection } => format!("{:?}: {}", rejection.reason, rejection.detail),
        O::AuthorityOutcomeUnknown { publication } => format!(
            "command {} (sequence {}) may have been published at stage {}: {}; it is resolved \
             against the authoritative journal before any further write",
            publication.command_id, publication.sequence, publication.stage, publication.detail
        ),
        O::CommittedApplied { receipt } => format!(
            "command {} committed and applied at sequence {}",
            receipt.command_id, receipt.head.sequence
        ),
        O::CommittedPending {
            receipt, reason, ..
        } => format!(
            "command {} is durably committed at sequence {} but not yet materialized: {reason}",
            receipt.command_id, receipt.head.sequence
        ),
    }
}

/// Reconciliation method for an unknown commit outcome.
pub fn reconciliation_for(request_id: Option<&str>) -> &'static str {
    match request_id {
        Some(_) => {
            "reconcile: query the request status, or retry with the same request id and payload \
             (exactly-once)"
        }
        None => {
            "reconcile: no request id, so the command is NOT retried automatically; export or \
             verify the journal to determine whether it committed before re-issuing it"
        }
    }
}

impl From<Error> for pim_core::Error {
    /// Map onto the core error envelope. PIM errors pass through unchanged;
    /// conflicts stay conflicts; format/engine refusals are `unsupported`;
    /// everything else (native failures included) is an internal error —
    /// never `not_found` or an empty result.
    fn from(e: Error) -> Self {
        match e {
            Error::Pim(e) => e,
            // Typed outcomes and freshness results stay typed end to end.
            Error::CommandOutcome(o) => pim_core::Error::CommandOutcome(o),
            Error::NotCurrent { journal, applied } => {
                pim_core::Error::NotCurrent { journal, applied }
            }
            Error::Conflict(m) => pim_core::Error::Conflict(m),
            Error::BackupInvalid { .. } => pim_core::Error::InvalidArgs(e.to_string()),
            Error::Absent { .. } => pim_core::Error::NotFound(e.to_string()),
            Error::AlreadyOpen { .. } | Error::OwnedElsewhere { .. } => {
                pim_core::Error::DbBusy(e.to_string())
            }
            Error::UnsupportedPlatform { .. }
            | Error::NotAStore { .. }
            | Error::NewerFormat { .. }
            | Error::UnsupportedFormat { .. }
            | Error::IncompatibleEngine { .. }
            | Error::BadComponent { .. }
            | Error::JournalAuthorityStore { .. }
            | Error::RetiredFormat { .. }
            | Error::WrongAuthority { .. } => pim_core::Error::Unsupported(e.to_string()),
            Error::NativeRebuildRequired { .. } => pim_core::Error::StoreRefused {
                code: "rebuild_required",
                message: e.to_string(),
            },
            other => pim_core::Error::Internal(format!("ladybug store: {other}")),
        }
    }
}
