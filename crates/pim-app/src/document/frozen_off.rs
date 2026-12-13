//! Frozen instances in a build without the `ladybug` feature.
//!
//! Author: James Dixson (`dixson3`). License: MIT.
//!
//! A frozen instance lives in a persistent LadybugDB store (ADR 0014), and
//! this build has no LadybugDB engine. The module keeps the full build's
//! public items so callers compile unchanged; every operation returns
//! [`DocumentError::Unsupported`] (code `unsupported`) naming what was asked
//! for, before reading the document or touching the destination. The types
//! mirror `frozen.rs` of the full build and must stay identical to them.

use std::path::Path;
use std::time::Duration;

use super::file::Committed;
use super::{DocumentError, Instance, ResumeOptions};

/// Default wait for another writer (`lock_unavailable`).
pub const DEFAULT_BUSY_TIMEOUT: Duration = Duration::from_secs(10);

/// What a restore did.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RestoreStatus {
    /// The destination was empty; the instance was written (C11.5 a).
    Restored,
    /// The destination already held exactly this instance; nothing was
    /// written (C11.5 c).
    AlreadyRestored,
}

impl RestoreStatus {
    /// `restored` / `already_restored`.
    pub fn as_str(self) -> &'static str {
        match self {
            RestoreStatus::Restored => "restored",
            RestoreStatus::AlreadyRestored => "already_restored",
        }
    }
}

/// The result of [`restore`] / [`freeze`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RestoreReport {
    /// Restored or already restored.
    pub status: RestoreStatus,
    /// Instance id (from the journal lineage record).
    pub instance_id: String,
    /// The user namespace.
    pub namespace: String,
    /// Events in the instance (all namespaces).
    pub events: usize,
    /// The instance revision (C10.2).
    pub frontier: String,
}

/// Options for [`with_frozen`].
#[derive(Clone, Debug)]
pub struct FrozenOptions {
    /// How long to wait for another writer before `lock_unavailable`.
    pub busy_timeout: Duration,
    /// If given, the store's revision must equal it (`revision_conflict`).
    pub expected_frontier: Option<String>,
}

impl Default for FrozenOptions {
    fn default() -> Self {
        FrozenOptions {
            busy_timeout: DEFAULT_BUSY_TIMEOUT,
            expected_frontier: None,
        }
    }
}

/// The refusal of frozen operation `what` on the store at `db`.
fn refused(what: &str, db: &Path) -> DocumentError {
    DocumentError::Unsupported(format!(
        "{what} of the frozen instance store {}: frozen instances live in a LadybugDB store, \
         and {}",
        db.display(),
        crate::store::NO_ENGINE
    ))
}

/// Refused: restoring needs a LadybugDB store.
pub fn restore(_bytes: &[u8], db: &Path) -> Result<RestoreReport, DocumentError> {
    Err(refused("restore", db))
}

/// Refused like [`restore`]; the hook never runs.
#[doc(hidden)]
pub fn restore_with(
    _bytes: &[u8],
    db: &Path,
    _before_commit: impl FnOnce() -> pim_core::Result<()>,
) -> Result<RestoreReport, DocumentError> {
    Err(refused("restore", db))
}

/// Refused: freezing needs a LadybugDB store.
pub fn freeze(_inst: &Instance, db: &Path) -> Result<RestoreReport, DocumentError> {
    Err(refused("freeze", db))
}

/// Refused: freezing needs a LadybugDB store. The source file is not read.
pub fn freeze_file(
    _path: &Path,
    db: &Path,
    _lock_timeout: Duration,
) -> Result<RestoreReport, DocumentError> {
    Err(refused("freeze", db))
}

/// Refused: reading a frozen instance needs a LadybugDB store.
pub fn open_frozen(db: &Path, _opts: &ResumeOptions) -> Result<Instance, DocumentError> {
    Err(refused("open", db))
}

/// Refused: exporting a frozen instance needs a LadybugDB store.
pub fn export_frozen(db: &Path) -> Result<Vec<u8>, DocumentError> {
    Err(refused("export", db))
}

/// Refused: exporting a frozen instance needs a LadybugDB store.
pub fn export_frozen_definition(db: &Path) -> Result<Vec<u8>, DocumentError> {
    Err(refused("definition export", db))
}

/// Refused: operating on a frozen instance needs a LadybugDB store; `f`
/// never runs.
pub fn with_frozen<T>(
    db: &Path,
    _ropts: &ResumeOptions,
    _fopts: &FrozenOptions,
    _f: impl FnOnce(&mut Instance) -> Result<T, DocumentError>,
) -> Result<(T, Committed), DocumentError> {
    Err(refused("operation", db))
}
