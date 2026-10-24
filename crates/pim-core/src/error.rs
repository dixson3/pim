//! Core error type with stable error codes and process exit-code mapping.
//!
//! Stable codes: `invalid_args`, `not_found`, `conflict`, `db_busy`,
//! `io_error`, `git_error`, `wal_error`, `internal_error`,
//! `appspec_violation`, `unsupported`.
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
            | Error::Unsupported(_) => 1,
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
        ];
        for (err, code, exit) in cases {
            assert_eq!(err.code(), code);
            assert_eq!(err.exit_code(), exit, "exit code for {code}");
        }
    }
}
