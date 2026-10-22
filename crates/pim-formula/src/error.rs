//! Crate error type. Variants are stable: tests and callers match on them.

use std::path::PathBuf;

/// Result alias for this crate.
pub type Result<T> = std::result::Result<T, Error>;

/// Errors produced by parsing, validating, finding, or hydrating a formula.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    /// The TOML source could not be deserialized into the formula model.
    #[error("formula parse error: {0}")]
    Parse(String),

    /// An I/O failure while loading a formula file.
    #[error("io error reading {path}: {source}")]
    Io {
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },

    /// `Formula::find` exhausted every search path.
    #[error("formula {name:?} not found; searched {searched:?}")]
    NotFound {
        name: String,
        searched: Vec<PathBuf>,
    },

    /// Two steps (anywhere in the tree) share an id.
    #[error("duplicate step id {0:?}")]
    DuplicateStepId(String),

    /// A step's `needs` names an id that is not declared.
    #[error("step {step:?} needs unknown step {needs:?}")]
    UnknownNeed { step: String, needs: String },

    /// The `needs` graph contains a cycle.
    #[error("dependency cycle through step {0:?}")]
    Cycle(String),

    /// A `loop` block is malformed (e.g. both `count` and `range` set).
    #[error("step {step:?}: invalid loop: {reason}")]
    InvalidLoop { step: String, reason: String },

    /// A gate `type` outside `{human, auto, command, timer, external}`.
    #[error("step {step:?}: invalid gate type {gate_type:?}")]
    InvalidGateType { step: String, gate_type: String },

    /// A `{{name}}` placeholder references a variable not declared in `[vars]`.
    #[error("step {step:?} references undeclared variable {name:?}")]
    UndeclaredVar { step: String, name: String },

    /// `hydrate` was called without a value for a required variable.
    #[error("missing required variable {0:?}")]
    MissingVar(String),

    /// `hydrate` was given a variable that is not declared in `[vars]`.
    #[error("unexpected variable {0:?} (not declared in [vars])")]
    UnexpectedVar(String),

    /// A supplied value is not in the variable's `enum` list.
    #[error("variable {name:?} value {value:?} not in {allowed:?}")]
    EnumViolation {
        name: String,
        value: String,
        allowed: Vec<String>,
    },

    /// A step `condition` could not be parsed.
    #[error("step {step:?}: invalid condition {condition:?}")]
    InvalidCondition { step: String, condition: String },

    /// The store rejected the pour batch (nothing was written).
    #[error(transparent)]
    Store(#[from] pim_core::Error),

    /// Internal pour inconsistency (e.g. predicted vs assigned ids).
    #[error("pour error: {0}")]
    Pour(String),
}

impl From<Error> for pim_core::Error {
    fn from(e: Error) -> Self {
        match e {
            Error::Io { source, .. } => pim_core::Error::Io(source),
            Error::NotFound { .. } => pim_core::Error::NotFound(e.to_string()),
            Error::Store(inner) => inner,
            Error::Pour(m) => pim_core::Error::Internal(m),
            other => pim_core::Error::InvalidArgs(other.to_string()),
        }
    }
}
