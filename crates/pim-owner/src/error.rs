//! Owner/client errors with stable machine-readable codes.

use std::path::PathBuf;

/// pim-owner error.
#[derive(Debug, thiserror::Error)]
pub enum OwnerError {
    /// No live owner exists and none may (or could) be started.
    #[error("no PIM owner is running for {store}: {reason}")]
    OwnerUnavailable { store: PathBuf, reason: String },
    /// A live owner holds the store's lifetime lock but did not complete
    /// the handshake in time. It is never killed or replaced.
    #[error(
        "the live owner of {store} (pid {pid:?}) did not answer within {waited_ms} ms; \
         it was not stopped or replaced — inspect it with `pim owner status`"
    )]
    OwnerUnresponsive {
        store: PathBuf,
        pid: Option<u32>,
        waited_ms: u64,
    },
    /// The endpoint/handshake identity (store UUID, canonical location,
    /// generation, native engine) does not match the expected store.
    #[error("owner identity mismatch for {store}: {reason}")]
    OwnerMismatch { store: PathBuf, reason: String },
    /// Client and owner protocol versions differ.
    /// A bundled owner executable is absent (no fallback lookup).
    #[error("owner executable {exe} unavailable: {reason}")]
    OwnerExecutableMissing { exe: PathBuf, reason: String },
    /// A bundled owner executable is not the one this binding was built for.
    #[error("owner executable {exe} refused: {reason}")]
    OwnerExecutableMismatch { exe: PathBuf, reason: String },
    #[error("owner protocol mismatch: {reason}")]
    ProtocolMismatch { reason: String },
    /// Another live owner already holds the store.
    #[error("{store} is already owned by a live owner (pid {pid:?})")]
    AlreadyOwned { store: PathBuf, pid: Option<u32> },
    /// The store's identity is claimed at another location that no longer
    /// holds it (a move). Explicit reconciliation is required.
    #[error(
        "{store} (store {store_uuid}) was previously owned at {recorded}; refusing a stale \
         endpoint/claim — if the store was moved, run `pim owner reconcile` for the new location"
    )]
    StoreRelocated {
        store: PathBuf,
        store_uuid: String,
        recorded: PathBuf,
    },
    /// The same physical identity exists at two locations (a copy).
    #[error(
        "{store} is a copy of {original} (same physical store {store_uuid}); copies must get a \
         new identity: export the journal and import it into a newly created store"
    )]
    DuplicateIdentity {
        store: PathBuf,
        original: PathBuf,
        store_uuid: String,
    },
    /// Connection limit or queue bound reached.
    #[error("owner busy: {0}")]
    Busy(String),
    /// A frame exceeded the negotiated bound.
    #[error("message of {size} bytes exceeds the {limit}-byte limit")]
    MessageTooLarge { size: u64, limit: u64 },
    /// The owner is shutting down; retry (a new owner may be started).
    #[error("owner is stopping")]
    Stopping,
    /// Maintenance holds the store exclusively.
    #[error("store maintenance in progress: {0}")]
    Maintenance(String),
    /// Runtime/state directory or socket fails the access-control checks.
    #[error("insecure owner directory {path}: {reason}")]
    InsecureRuntime { path: PathBuf, reason: String },
    /// A bounded wait (lock, startup, rpc) expired.
    #[error("timed out: {0}")]
    Timeout(String),
    /// The commit/run was sent but its acknowledgement was lost: the
    /// outcome is unknown (not a rejection). Query the request status or
    /// retry with the same request id.
    #[error("commit outcome unknown (request {request_id:?}): {cause}")]
    OutcomeUnknown {
        request_id: Option<String>,
        cause: String,
    },
    /// The connection to the owner was lost outside a commit.
    #[error("connection to owner lost: {0}")]
    Disconnected(String),
    /// An error reported by the owner, preserved by code.
    #[error("{message}")]
    Remote {
        code: String,
        message: String,
        rule: Option<String>,
        detail: Option<String>,
    },
    /// Locator resolution failed.
    #[error("store locator: {0}")]
    Locator(String),
    /// Malformed protocol traffic.
    #[error("protocol error: {0}")]
    Protocol(String),
    /// The structured outcome of a mutating command that did not end in an
    /// unqualified success (`command_rejected`, `authority_outcome_unknown`,
    /// `committed_pending`).
    #[error("{}", pim_core::Error::CommandOutcome(.0.clone()))]
    Command(Box<pim_core::authority::CommandOutcome>),
    /// A pim-ladybug store error (safe-open refusal, native failure ...).
    #[error(transparent)]
    Store(#[from] pim_ladybug::Error),
    /// Filesystem / socket error.
    #[error("{path}: {source}")]
    Io {
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },
}

/// Result alias.
pub type Result<T> = std::result::Result<T, OwnerError>;

impl OwnerError {
    /// Stable machine-readable code.
    pub fn code(&self) -> &str {
        match self {
            OwnerError::OwnerUnavailable { .. } => "owner_unavailable",
            OwnerError::OwnerUnresponsive { .. } => "owner_unresponsive",
            OwnerError::OwnerMismatch { .. } => "owner_mismatch",
            OwnerError::OwnerExecutableMissing { .. } => "owner_unavailable",
            OwnerError::OwnerExecutableMismatch { .. } => "owner_mismatch",
            OwnerError::ProtocolMismatch { .. } => "protocol_mismatch",
            OwnerError::AlreadyOwned { .. } => "already_owned",
            OwnerError::StoreRelocated { .. } => "store_relocated",
            OwnerError::DuplicateIdentity { .. } => "duplicate_identity",
            OwnerError::Busy(_) => "owner_busy",
            OwnerError::MessageTooLarge { .. } => "message_too_large",
            OwnerError::Stopping => "owner_stopping",
            OwnerError::Maintenance(_) => "maintenance",
            OwnerError::InsecureRuntime { .. } => "insecure_runtime",
            OwnerError::Timeout(_) => "timeout",
            OwnerError::OutcomeUnknown { .. } => "commit_unknown",
            OwnerError::Disconnected(_) => "disconnected",
            OwnerError::Remote { code, .. } => code,
            OwnerError::Locator(_) => "invalid_args",
            OwnerError::Protocol(_) => "protocol_error",
            OwnerError::Store(e) => e.code(),
            OwnerError::Command(o) => match o.as_ref() {
                pim_core::authority::CommandOutcome::Rejected { .. } => "command_rejected",
                other => other.code(),
            },
            OwnerError::Io { .. } => "io_error",
        }
    }

    pub(crate) fn io(path: impl Into<PathBuf>, source: std::io::Error) -> Self {
        OwnerError::Io {
            path: path.into(),
            source,
        }
    }

    /// Rebuild an owner-reported error from its wire form.
    pub fn from_wire(e: crate::wire::WireError) -> Self {
        if let Some(o) = e.outcome {
            return OwnerError::Command(o);
        }
        match e.code.as_str() {
            "commit_unknown" => OwnerError::OutcomeUnknown {
                request_id: e.detail.clone(),
                cause: e.message,
            },
            "owner_stopping" => OwnerError::Stopping,
            "maintenance" => OwnerError::Maintenance(e.message),
            "owner_busy" => OwnerError::Busy(e.message),
            _ => OwnerError::Remote {
                code: e.code,
                message: e.message,
                rule: e.rule,
                detail: e.detail,
            },
        }
    }
}

impl From<OwnerError> for pim_core::Error {
    /// Map onto the core error envelope. Owner-relayed PIM errors are
    /// restored to their original variant (code + inner message); storage /
    /// transport failures are internal errors, never `not_found`/empty.
    fn from(e: OwnerError) -> Self {
        use pim_core::Error as E;
        match e {
            OwnerError::Remote {
                code,
                message,
                rule,
                detail,
            } => match code.as_str() {
                "invalid_args" => E::InvalidArgs(message),
                "not_found" => E::NotFound(message),
                "conflict" => E::Conflict(message),
                "db_busy" => E::DbBusy(message),
                "unsupported" => E::Unsupported(message),
                "appspec_violation" => E::AppSpecViolation {
                    rule: rule.unwrap_or_default(),
                    message,
                },
                "wal_error" => E::Wal(message),
                "internal_error" => E::Internal(message),
                "rebuild_required" => E::StoreRefused {
                    code: "rebuild_required",
                    message,
                },
                "not_current" => {
                    let parsed = detail.as_deref().and_then(|d| {
                        let (j, a) = d.split_once('/')?;
                        Some((j.parse().ok()?, a.parse().ok()?))
                    });
                    match parsed {
                        Some((journal, applied)) => E::NotCurrent { journal, applied },
                        None => E::Internal(format!("owner error [not_current]: {message}")),
                    }
                }
                other => E::Internal(format!("owner error [{other}]: {message}")),
            },
            OwnerError::Store(e) => e.into(),
            // A copy of a store whose original still holds the identity:
            // the same code on every open path (CLI, Node, Python).
            OwnerError::DuplicateIdentity { .. } => E::StoreRefused {
                code: "duplicate_identity",
                message: e.to_string(),
            },
            OwnerError::Command(o) => E::CommandOutcome(o),
            // Retryable owner conditions surface as busy to core callers;
            // owner-level APIs keep the distinct codes.
            OwnerError::Busy(m) => E::DbBusy(format!("owner busy: {m}")),
            OwnerError::Maintenance(m) => E::DbBusy(format!("store maintenance in progress: {m}")),
            OwnerError::Stopping => E::DbBusy("owner is stopping; retry".into()),
            OwnerError::Locator(m) => E::InvalidArgs(m),
            other => E::Internal(format!("pim owner [{}]: {other}", other.code())),
        }
    }
}
