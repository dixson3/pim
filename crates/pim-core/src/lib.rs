//! pim-core: the front-end-free core of the pim agent memory system.
//!
//! The memory is a graph of [`Node`]s connected by first-class [`Edge`]s,
//! built by folding a log of operations ([`Iota`]s). Invariants:
//!
//! * **The journal is truth.** Every change is an iota appended to a
//!   [`Journal`]. Nothing else is authoritative.
//! * **The projection is disposable.** A [`Projection`] is a cache derived by
//!   folding iotas; [`Store::rebuild`] throws it away and re-folds from the
//!   journal, and folding in any order converges on the same result.
//! * **Apply is transactional.** [`Store::apply`] validates a whole batch
//!   against a scratch copy of the projection before anything is journaled;
//!   on error nothing is written.
//! * **Refs are pointers.** An [`ExternalRef`] is an opaque pointer; core
//!   never resolves it.
//!
//! Hard rule: nothing in this crate writes to stdout/stderr. All user-facing
//! output is the responsibility of a front end (e.g. `pim-cli`). Core is
//! synchronous and returns [`Result`] everywhere.
//!
//! Module layout: [`ids`] (identifier newtypes), [`model`] (iotas, ops and
//! the materialized types), [`merge`] (merge policies and the in-memory
//! materializer), [`journal`] (the append-only log trait), [`store`] (the
//! journal + projection + clock facade), [`appspec`] (declarative memory-app
//! specs enforced at apply time), [`error`].

pub mod appspec;
pub mod error;
pub mod gate;
pub mod ids;
pub mod journal;
pub mod merge;
pub mod model;
pub mod store;
pub mod trigger;

pub use appspec::AppSpec;
pub use error::Error;
pub use gate::{gate_satisfied, is_gate};
pub use ids::{ActorId, EdgeId, Namespace, NodeId, RefId, ReplicaId};
pub use journal::{Journal, MemoryJournal};
pub use merge::{Materializer, Merge, MergeTable, Projection};
pub use model::{Comment, Edge, ExternalRef, Iota, Node, Op, Props, RefKind, Stamp};
pub use store::{ApplyReport, Clock, Mutation, Store};
pub use trigger::{Event, EventKind, TriggerFailure, TriggerId, TriggerLimits};

/// Version of the JSON envelope / on-disk schema exposed by pim.
pub const SCHEMA_VERSION: u32 = 1;

/// Convenience alias used throughout the core.
pub type Result<T> = std::result::Result<T, Error>;

#[cfg(all(test, feature = "schema"))]
mod schema_tests {
    use super::*;

    #[test]
    fn model_types_have_json_schemas() {
        for schema in [
            schemars::schema_for!(Node),
            schemars::schema_for!(Edge),
            schemars::schema_for!(ExternalRef),
            schemars::schema_for!(Iota),
            schemars::schema_for!(Op),
        ] {
            let v = serde_json::to_value(&schema).unwrap();
            assert!(v.is_object());
        }
    }
}
