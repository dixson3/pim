//! Core error type with stable error codes and process exit-code mapping.
//!
//! Stable codes: `invalid_args`, `not_found`, `conflict`, `db_busy`,
//! `io_error`, `git_error`, `wal_error`, `internal_error`,
//! `appspec_violation`, `unsupported`, and the store-refusal codes
//! `duplicate_identity` and `rebuild_required` ([`Error::StoreRefused`]).
//!
//! Exit-code map: 0 success; 2 invalid_args / appspec_violation; 3 not_found; 4 conflict;
//! 5 environment error (db_busy / not a git repo / missing config);
//! 1 any other failure.

use std::fmt;

/// Error raised by pim-core operations.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    /// Caller supplied invalid arguments.
    #[error("invalid arguments: {0}")]
    InvalidArgs(String),

    /// A requested entity does not exist.
    #[error("not found: {0}")]
    NotFound(String),

    /// The operation conflicts with existing state.
    #[error("conflict: {0}")]
    Conflict(String),

    /// The database is locked or otherwise busy.
    #[error("database busy: {0}")]
    DbBusy(String),

    /// An I/O failure.
    #[error("io error: {0}")]
    Io(#[from] std::io::Error),

    /// A git-layer failure. `environment` marks failures such as "not a git
    /// repo" or missing configuration, which map to exit code 5.
    #[error("git error: {message}")]
    Git { message: String, environment: bool },

    /// A write-ahead-log failure.
    #[error("wal error: {0}")]
    Wal(String),

    /// Any other internal failure.
    #[error("internal error: {0}")]
    Internal(String),

    /// A mutation violates the loaded [`AppSpec`](crate::appspec::AppSpec).
    /// `rule` is one of the fixed rule identifiers documented in
    /// [`crate::appspec`] (e.g. `unknown_kind`, `illegal_transition`).
    /// The store uses a feature this binary does not support (e.g. a
    /// `_config/settings.codec` other than `none`). Exit 1.
    #[error("unsupported: {0}")]
    Unsupported(String),

    #[error("appspec violation [{rule}]: {message}")]
    AppSpecViolation { rule: String, message: String },

    /// The structured outcome of a mutating command that did not end in an
    /// unqualified success (journal-authority contract section 4):
    /// `Rejected` (certainly not committed), `AuthorityOutcomeUnknown`
    /// (possibly committed; resolve by request status, never by blind
    /// re-execution) or `CommittedPending` (durably committed; native
    /// application has not completed). Never collapsed into a string or a
    /// generic retryable error.
    #[error("{}", describe_outcome(.0))]
    CommandOutcome(Box<crate::authority::CommandOutcome>),

    /// A default read could not be served current with respect to the
    /// authority head captured at call acceptance (native materialization
    /// is pending) within the bounded wait. A typed availability result,
    /// never stale data and never an empty answer. Exit 5.
    #[error("not current: journal head {journal}, native applied head {applied}")]
    NotCurrent { journal: u64, applied: u64 },

    /// A persistent store was refused before it could be served, for a
    /// condition the operator must resolve. `code` is the stable envelope
    /// code: `duplicate_identity` (a verbatim copy of a store whose
    /// original still holds the identity) or `rebuild_required` (the
    /// derived native data is missing or damaged and must be rebuilt from
    /// the journal). Exit 1.
    #[error("{code}: {message}")]
    StoreRefused { code: &'static str, message: String },
}

fn describe_outcome(o: &crate::authority::CommandOutcome) -> String {
    use crate::authority::CommandOutcome as O;
    match o {
        O::Rejected { rejection } => format!(
            "command rejected ({:?}): {}",
            rejection.reason, rejection.detail
        ),
        O::AuthorityOutcomeUnknown { publication } => format!(
            "command {} outcome unknown at sequence {} (stage {}): {}; resolve by request \
             status, do not re-execute",
            publication.command_id, publication.sequence, publication.stage, publication.detail
        ),
        O::CommittedPending {
            receipt, reason, ..
        } => format!(
            "command {} committed at sequence {}; native application pending: {}",
            receipt.command_id, receipt.head.sequence, reason
        ),
        O::CommittedApplied { receipt } => format!(
            "command {} committed and applied at sequence {}",
            receipt.command_id, receipt.head.sequence
        ),
    }
}

impl Error {
    /// Stable, machine-readable error code for the JSON envelope.
    pub fn code(&self) -> &'static str {
        match self {
            Error::InvalidArgs(_) => "invalid_args",
            Error::NotFound(_) => "not_found",
            Error::Conflict(_) => "conflict",
            Error::DbBusy(_) => "db_busy",
            Error::Io(_) => "io_error",
            Error::Git { .. } => "git_error",
            Error::Wal(_) => "wal_error",
            Error::Internal(_) => "internal_error",
            Error::AppSpecViolation { .. } => "appspec_violation",
            Error::Unsupported(_) => "unsupported",
            Error::CommandOutcome(o) => match o.as_ref() {
                crate::authority::CommandOutcome::Rejected { .. } => "command_rejected",
                other => other.code(),
            },
            Error::NotCurrent { .. } => "not_current",
            Error::StoreRefused { code, .. } => code,
        }
    }

    /// The structured command outcome, if this error carries one.
    pub fn command_outcome(&self) -> Option<&crate::authority::CommandOutcome> {
        match self {
            Error::CommandOutcome(o) => Some(o),
            _ => None,
        }
    }

    /// Process exit code for this error.
    pub fn exit_code(&self) -> i32 {
        match self {
            Error::InvalidArgs(_) | Error::AppSpecViolation { .. } => 2,
            Error::NotFound(_) => 3,
            Error::Conflict(_) => 4,
            Error::DbBusy(_) => 5,
            Error::Git {
                environment: true, ..
            } => 5,
            Error::Io(_)
            | Error::Git { .. }
            | Error::Wal(_)
            | Error::Internal(_)
            | Error::StoreRefused { .. }
            | Error::Unsupported(_) => 1,
            Error::CommandOutcome(o) => match o.as_ref() {
                crate::authority::CommandOutcome::Rejected { .. } => 4,
                crate::authority::CommandOutcome::AuthorityOutcomeUnknown { .. } => 6,
                crate::authority::CommandOutcome::CommittedPending { .. } => 7,
                crate::authority::CommandOutcome::CommittedApplied { .. } => 1,
            },
            Error::NotCurrent { .. } => 5,
        }
    }

    /// Construct a git error that represents an environment problem
    /// (not a git repo, missing config), mapping to exit code 5.
    pub fn git_environment(message: impl fmt::Display) -> Self {
        Error::Git {
            message: message.to_string(),
            environment: true,
        }
    }

    /// Construct a git error for an ordinary git-layer failure (exit code 1).
    pub fn git(message: impl fmt::Display) -> Self {
        Error::Git {
            message: message.to_string(),
            environment: false,
        }
    }

    /// Construct an app-spec violation with a stable `rule` id.
    pub fn appspec(rule: &str, message: impl fmt::Display) -> Self {
        Error::AppSpecViolation {
            rule: rule.to_string(),
            message: message.to_string(),
        }
    }

    /// The app-spec rule id, if this is an [`Error::AppSpecViolation`].
    pub fn appspec_rule(&self) -> Option<&str> {
        match self {
            Error::AppSpecViolation { rule, .. } => Some(rule),
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn codes_are_stable() {
        let cases: Vec<(Error, &str, i32)> = vec![
            (Error::InvalidArgs("x".into()), "invalid_args", 2),
            (Error::NotFound("x".into()), "not_found", 3),
            (Error::Conflict("x".into()), "conflict", 4),
            (Error::DbBusy("x".into()), "db_busy", 5),
            (Error::Io(std::io::Error::other("x")), "io_error", 1),
            (Error::git("x"), "git_error", 1),
            (Error::git_environment("not a git repo"), "git_error", 5),
            (Error::Wal("x".into()), "wal_error", 1),
            (Error::Internal("x".into()), "internal_error", 1),
            (Error::appspec("unknown_kind", "x"), "appspec_violation", 2),
            (Error::Unsupported("x".into()), "unsupported", 1),
            (
                Error::StoreRefused {
                    code: "duplicate_identity",
                    message: "x".into(),
                },
                "duplicate_identity",
                1,
            ),
            (
                Error::StoreRefused {
                    code: "rebuild_required",
                    message: "x".into(),
                },
                "rebuild_required",
                1,
            ),
        ];
        for (err, code, exit) in cases {
            assert_eq!(err.code(), code);
            assert_eq!(err.exit_code(), exit, "exit code for {code}");
        }
    }
}
