//! pim-core: the front-end-free core of the pim agent memory system.
//!
//! Hard rule: nothing in this crate writes to stdout/stderr. All user-facing
//! output is the responsibility of a front end (e.g. `pim-cli`).

pub mod error;

pub use error::Error;

/// Version of the JSON envelope / on-disk schema exposed by pim.
pub const SCHEMA_VERSION: u32 = 1;

/// Convenience alias used throughout the core.
pub type Result<T> = std::result::Result<T, Error>;
