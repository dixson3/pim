//! [`CommandStore`]: the store surface an application command needs.
//!
//! Application layers (`pim-app` verbs, app commands, builtins) are written once against this trait instead of a concrete
//! backend. It combines the complete-command transaction boundary
//! ([`Transactional`]), fallible graph reads ([`GraphRead`]) and the
//! write-side operations: admitted `apply`, create-id prediction, the
//! per-session app context and the session's writer replica.
//!
//! Implementations: [`crate::Store`] (the reference projection over any
//! [`crate::Journal`]), the LadybugDB session (`pim-ladybug`) and the
//! owner-served remote session (`pim-app`'s owner backend). Every
//! implementation keeps the session's writer replica, actor and app
//! context per session; none substitutes a shared one.

use crate::Result;
use crate::appspec::AppSpec;
use crate::ids::{Namespace, NodeId, ReplicaId};
use crate::read::GraphRead;
use crate::store::{ApplyReport, Mutation};
use crate::txn::Transactional;

/// The store operations one application command uses (see module docs).
pub trait CommandStore: GraphRead + Transactional {
    /// Apply one admitted batch in `ns` (inside the open transaction, or
    /// as its own implicit command). A rejected batch changes nothing.
    fn apply(&mut self, ns: &Namespace, muts: Vec<Mutation>) -> Result<ApplyReport>;

    /// The ids `apply` would assign to the creates in `muts` if it were
    /// the next write of this session.
    fn predict_create_ids(&self, ns: &Namespace, muts: &[Mutation]) -> Result<Vec<NodeId>>;

    /// Attach, replace or detach the app spec enforced by future applies.
    fn set_appspec(&mut self, spec: Option<AppSpec>);

    /// The attached app spec.
    fn appspec(&self) -> Option<&AppSpec>;

    /// This session's writer replica.
    fn writer_replica(&self) -> ReplicaId;

    /// Namespaces holding at least one journaled event (committed state
    /// plus, inside a transaction, the backend's own view of it).
    fn journal_namespaces(&self) -> Result<Vec<Namespace>>;
}

impl<J: crate::Journal> CommandStore for crate::Store<J> {
    fn apply(&mut self, ns: &Namespace, muts: Vec<Mutation>) -> Result<ApplyReport> {
        crate::Store::apply(self, ns, muts)
    }

    fn predict_create_ids(&self, ns: &Namespace, muts: &[Mutation]) -> Result<Vec<NodeId>> {
        crate::Store::predict_create_ids(self, ns, muts)
    }

    fn set_appspec(&mut self, spec: Option<AppSpec>) {
        crate::Store::set_appspec(self, spec)
    }

    fn appspec(&self) -> Option<&AppSpec> {
        crate::Store::appspec(self)
    }

    fn writer_replica(&self) -> ReplicaId {
        self.clock().replica().clone()
    }

    fn journal_namespaces(&self) -> Result<Vec<Namespace>> {
        // A store opened from recorded state reports the namespaces of
        // that state too: their events are no longer in the journal.
        crate::Store::namespaces(self)
    }
}
