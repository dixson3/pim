//! Core error type with stable error codes and process exit-code mapping.
//!
//! Stable codes: `invalid_args`, `not_found`, `conflict`, `db_busy`,
//! `io_error`, `git_error`, `wal_error`, `internal_error`.
//!
//! Exit-code map: 0 success; 2 invalid_args; 3 not_found; 4 conflict;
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
        }
    }

    /// Process exit code for this error.
    pub fn exit_code(&self) -> i32 {
        match self {
            Error::InvalidArgs(_) => 2,
            Error::NotFound(_) => 3,
            Error::Conflict(_) => 4,
            Error::DbBusy(_) => 5,
            Error::Git {
                environment: true, ..
            } => 5,
            Error::Io(_) | Error::Git { .. } | Error::Wal(_) | Error::Internal(_) => 1,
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
        ];
        for (err, code, exit) in cases {
            assert_eq!(err.code(), code);
            assert_eq!(err.exit_code(), exit, "exit code for {code}");
        }
    }
}
