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

    /// A store lock wait that ran out: code `db_busy`, exit 5, like
    /// [`Error::DbBusy`], with the wait as numbers. `waited_ms` is the time
    /// the call actually spent waiting for the store's locks, summed over
    /// its acquisitions; `lock_timeout_ms` is the wait in force for the
    /// call. Raised by the lock of an `edn:` store; every other `db_busy`
    /// is [`Error::DbBusy`].
    #[error("database busy: {message}")]
    LockWait {
        message: String,
        waited_ms: u64,
        lock_timeout_ms: u64,
    },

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

    /// A refusal under a named consumer contract. `error` is the refusal
    /// exactly as it would be raised untyped: this variant reports its
    /// code, message and exit code. `contract_code` names the contract
    /// reason for a consumer (`details.contract_code` in the envelope), so
    /// no consumer has to match message text.
    #[error("{error}")]
    Contract {
        contract_code: &'static str,
        error: Box<Error>,
    },

    /// A request to run gate commands that the handle's gate-command
    /// policy refuses: nothing was spawned and nothing was written. The
    /// refusal names the gate (id, and alias when it has one) and every
    /// command condition that would have run, with its command text and
    /// absolute working directory, so a harness can route it to a human or
    /// to its own executor. Envelope code
    /// `unsupported` (exit 1) with `details.reason = gate_command_refused`.
    #[error("{}", describe_refusal(.0))]
    GateCommandRefused(Box<crate::gate::CommandRefusal>),
}

fn describe_refusal(r: &crate::gate::CommandRefusal) -> String {
    let names: Vec<&str> = r.commands.iter().map(|c| c.condition.as_str()).collect();
    let alias = r
        .alias
        .as_deref()
        .map(|a| format!(" ({a})"))
        .unwrap_or_default();
    format!(
        "unsupported: gate command execution is not allowed on this handle: gate {}{alias} would \
         run command condition(s) {}",
        r.gate.short(),
        names.join(", ")
    )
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
            Error::DbBusy(_) | Error::LockWait { .. } => "db_busy",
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
            Error::Contract { error, .. } => error.code(),
            Error::GateCommandRefused(_) => "unsupported",
        }
    }

    /// Tag this error as a refusal under a consumer contract
    /// ([`Error::Contract`]). Code, message and exit code are unchanged.
    pub fn with_contract_code(self, contract_code: &'static str) -> Self {
        match self {
            Error::Contract { error, .. } => Error::Contract {
                contract_code,
                error,
            },
            error => Error::Contract {
                contract_code,
                error: Box::new(error),
            },
        }
    }

    /// The contract reason, if this is an [`Error::Contract`].
    pub fn contract_code(&self) -> Option<&'static str> {
        match self {
            Error::Contract { contract_code, .. } => Some(contract_code),
            _ => None,
        }
    }

    /// The error itself, without a contract tag ([`Error::Contract`]).
    pub fn untagged(&self) -> &Error {
        match self {
            Error::Contract { error, .. } => error.untagged(),
            other => other,
        }
    }

    /// The structured command outcome, if this error carries one.
    pub fn command_outcome(&self) -> Option<&crate::authority::CommandOutcome> {
        match self {
            Error::CommandOutcome(o) => Some(o),
            Error::Contract { error, .. } => error.command_outcome(),
            _ => None,
        }
    }

    /// The refused gate commands, if this is an [`Error::GateCommandRefused`].
    pub fn gate_command_refusal(&self) -> Option<&crate::gate::CommandRefusal> {
        match self {
            Error::GateCommandRefused(r) => Some(r),
            Error::Contract { error, .. } => error.gate_command_refusal(),
            _ => None,
        }
    }

    /// Process exit code for this error.
    pub fn exit_code(&self) -> i32 {
        match self {
            Error::InvalidArgs(_) | Error::AppSpecViolation { .. } => 2,
            Error::NotFound(_) => 3,
            Error::Conflict(_) => 4,
            Error::DbBusy(_) | Error::LockWait { .. } => 5,
            Error::Git {
                environment: true, ..
            } => 5,
            Error::Io(_)
            | Error::Git { .. }
            | Error::Wal(_)
            | Error::Internal(_)
            | Error::StoreRefused { .. }
            | Error::GateCommandRefused(_)
            | Error::Unsupported(_) => 1,
            Error::CommandOutcome(o) => match o.as_ref() {
                crate::authority::CommandOutcome::Rejected { .. } => 4,
                crate::authority::CommandOutcome::AuthorityOutcomeUnknown { .. } => 6,
                crate::authority::CommandOutcome::CommittedPending { .. } => 7,
                crate::authority::CommandOutcome::CommittedApplied { .. } => 1,
            },
            Error::NotCurrent { .. } => 5,
            Error::Contract { error, .. } => error.exit_code(),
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
            Error::Contract { error, .. } => error.appspec_rule(),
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
            (
                Error::LockWait {
                    message: "x".into(),
                    waited_ms: 1,
                    lock_timeout_ms: 1,
                },
                "db_busy",
                5,
            ),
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
            (
                Error::GateCommandRefused(Box::new(crate::gate::CommandRefusal {
                    gate: crate::NodeId::ZERO,
                    alias: None,
                    commands: Vec::new(),
                })),
                "unsupported",
                1,
            ),
        ];
        for (err, code, exit) in cases {
            assert_eq!(err.code(), code);
            assert_eq!(err.exit_code(), exit, "exit code for {code}");
        }
    }

    #[test]
    fn a_contract_tag_changes_neither_code_message_nor_exit() {
        for plain in [
            Error::Conflict("stale".into()),
            Error::InvalidArgs("digest".into()),
        ] {
            let (code, exit, message) = (plain.code(), plain.exit_code(), plain.to_string());
            assert_eq!(plain.contract_code(), None);
            let tagged = plain.with_contract_code("first").with_contract_code("x");
            assert_eq!(tagged.contract_code(), Some("x"));
            assert_eq!(tagged.code(), code);
            assert_eq!(tagged.exit_code(), exit);
            assert_eq!(tagged.to_string(), message);
            assert_eq!(tagged.untagged().contract_code(), None);
        }
    }
}
