//! pim-ladybug: the LadybugDB-backed PIM store — the authoritative
//! original-event journal and the rebuildable graph in one database,
//! committed together in one native transaction.
//!
//! * [`native`]: the immutable native engine pin and its verification
//!   (every constructor refuses an unpinned/unsupported engine).
//! * [`envelope`]: the PIM-owned safe-open envelope, the supported-format
//!   policy (decided from bytes before any writable native open) and the
//!   crash-safe, no-clobber publication protocol for new stores.
//! * [`schema`]: the generic physical schema (tables, keys, adjacency,
//!   indexes) — documented there.
//! * [`store`]: [`LadybugStore`] (memory / persistent construction,
//!   original-event import without re-stamping, verified rebuild, consistent
//!   export) and [`Session`] (per-client replica/app context, complete-command
//!   [`pim_core::Transactional`] transactions, fallible
//!   [`pim_core::GraphRead`], request-id outcomes). The publication boundary
//!   is documented in [`store`].
//! * [`command_journal`]: [`GitCommandJournal`], the durable command-wide
//!   authority of journal-authority stores (a private bare Git repository
//!   under `<store>/journal/`; not a project repository).
//! * [`engine`]: the bare native construction used for native evidence
//!   (scaffold schema; not an admissible PIM store).
//!
//! Rust owns validation ([`pim_core::admit`]) and the deterministic merge
//! ([`pim_core::reduce`]); Cypher is only the storage/query execution inside
//! [`repo`]. There is no permanent full Rust projection on this path.
//!
//! The application uses owner-managed LadybugDB for its default persistent store. Supported native
//! targets are those in `native/ladybug-native.lock.json` (macOS arm64,
//! Linux x86_64 glibc "compat"); other targets refuse with
//! [`Error::UnsupportedPlatform`].

pub mod codec;
pub mod command_journal;
pub mod engine;
pub mod envelope;
pub mod error;
pub mod native;
pub mod recovery;
pub mod repo;
pub mod schema;
pub mod store;

pub use command_journal::{GitCommandJournal, qualify_filesystem};
pub use engine::{Engine, EngineConfig, StorageKind};
pub use error::{Error, Result};
pub use native::{NativeIdentity, linked_identity, verify_archive, verify_linked};
#[cfg(feature = "fault-injection")]
pub use recovery::{RecoveryFault, set_recovery_fault};
#[cfg(feature = "fault-injection")]
pub use store::Fault;
pub use store::{AuthorityBackup, BackupCommand, RestoreAuthorityReport};
pub use store::{
    Export, ImportReport, LadybugStore, Location, MaintenanceReport, MaintenanceSpec,
    MaintenanceStatus, RebuildReport, RequestOutcome, RequestReceipt, RequestStatus, Session,
    SnapshotHeads, VerifyReport,
};
