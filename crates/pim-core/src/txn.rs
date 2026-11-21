//! The complete-command transaction boundary.
//!
//! A [`Transactional`] store groups every write of one application command
//! — any number of `apply` calls across namespaces, including `_config`
//! updates, app pins and lineage — into one unit with explicit
//! `begin` / read / validate / apply / `commit` / `rollback`:
//!
//! * Between `begin` and `commit`, reads ([`crate::read::GraphRead`]) see the
//!   transaction-owned working state (the command's own earlier writes
//!   included). Each `apply` is still validated as a whole batch: a
//!   rejected batch leaves the working state exactly as before it.
//! * Nothing is journaled before `commit`. `commit` hands the complete set
//!   of new iotas to the journal once
//!   ([`crate::journal::Journal::append_batch`]); only after it succeeds are
//!   the working graph state and the lamport clock *published* as the
//!   committed state, and deferred trigger events dispatched.
//! * On `rollback`, on an error returned by the command body, or on a
//!   failed `commit`, none of the command's journal rows, graph changes,
//!   hidden merge state or clock advances become visible, and the original
//!   error is preserved (a rollback never replaces it).
//! * Savepoints let a nested sub-command fail without discarding its
//!   caller's earlier writes; [`Transactional::transaction`] uses one when a
//!   transaction is already active, so complete commands compose.
//!
//! [`crate::Store`] is the reference implementation (memory projection over
//! any [`crate::Journal`]). A native backend implements the same contract
//! with one native transaction; the storage-contract tests
//! (`crates/pim-core/tests/storage_contract.rs`) define the observable
//! behaviour every implementation must match.

use crate::Result;
use crate::ids::Namespace;

/// A savepoint inside an active transaction (see
/// [`Transactional::savepoint`]). Savepoints nest: releasing or rolling back
/// to one also discards every savepoint taken after it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct SavepointId(pub(crate) usize);

impl SavepointId {
    /// A savepoint handle with index `i` (for [`Transactional`]
    /// implementations outside this crate).
    pub fn new(i: usize) -> Self {
        SavepointId(i)
    }

    /// The savepoint's index (0 = outermost).
    pub fn index(self) -> usize {
        self.0
    }
}

/// What a successful [`Transactional::commit`] published.
///
/// On a journal-authority store `receipt` is the durable command receipt
/// (journal, command identity, head, request identity, frozen result) of a
/// command that is committed AND natively applied. Every other
/// post-admission outcome (`Rejected`, `AuthorityOutcomeUnknown`,
/// `CommittedPending`) is returned as the typed
/// [`crate::Error::CommandOutcome`], never as this report.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CommitReport {
    /// Number of iotas journaled by the transaction.
    pub iotas: usize,
    /// Namespaces written, in first-write order.
    pub namespaces: Vec<Namespace>,
    /// The published (committed) lamport clock value.
    pub lamport: u64,
    /// Durable command receipt (journal-authority stores; `None` for the
    /// reference/transport stores and for an empty unkeyed commit, which
    /// publishes nothing).
    pub receipt: Option<crate::authority::CommandReceipt>,
}

/// Explicit transaction control over a whole application command.
pub trait Transactional {
    /// Start a transaction. Errors if one is already active (use
    /// [`Transactional::savepoint`] or [`Transactional::transaction`] to
    /// nest).
    fn begin(&mut self) -> Result<()>;

    /// Journal every pending iota atomically and publish the working state
    /// and clock. On error nothing is published, the transaction is closed
    /// and the committed state is unchanged.
    fn commit(&mut self) -> Result<CommitReport>;

    /// Discard the transaction's writes and close it. Errors only if no
    /// transaction is active.
    fn rollback(&mut self) -> Result<()>;

    /// True between [`Transactional::begin`] and commit/rollback.
    fn in_transaction(&self) -> bool;

    /// Mark the current working state inside the active transaction.
    fn savepoint(&mut self) -> Result<SavepointId>;

    /// Restore the working state (graph, merge state, clock, pending
    /// iotas, deferred events) to `sp`; the transaction stays open.
    fn rollback_to(&mut self, sp: SavepointId) -> Result<()>;

    /// Forget `sp` (and later savepoints), keeping the writes since it.
    fn release(&mut self, sp: SavepointId) -> Result<()>;

    /// Run `f` as one complete command. With no transaction active this is
    /// `begin` → `f` → `commit` (rollback on any error from `f`). Inside an
    /// active transaction it runs `f` under a savepoint, so an error
    /// restores the state from before `f` and the outer transaction
    /// decides the final outcome. The error from `f` (or from `commit`) is
    /// returned unchanged; a commit that ends in a post-admission outcome
    /// is the typed [`crate::Error::CommandOutcome`] (never rolled back,
    /// never re-executed). Use [`Transactional::transaction_report`] to keep
    /// the durable receipt of a successful top-level command.
    fn transaction<T>(&mut self, f: impl FnOnce(&mut Self) -> Result<T>) -> Result<T>
    where
        Self: Sized,
    {
        self.transaction_report(f).map(|(v, _)| v)
    }

    /// [`Transactional::transaction`] returning the commit report of a
    /// top-level command (`None` when nested under a savepoint: a staged
    /// inner report is not a durable command receipt).
    fn transaction_report<T>(
        &mut self,
        f: impl FnOnce(&mut Self) -> Result<T>,
    ) -> Result<(T, Option<CommitReport>)>
    where
        Self: Sized,
    {
        if self.in_transaction() {
            let sp = self.savepoint()?;
            match f(self) {
                Ok(v) => {
                    self.release(sp)?;
                    Ok((v, None))
                }
                Err(e) => {
                    // Preserve the original error over any rollback error.
                    let _ = self.rollback_to(sp);
                    Err(e)
                }
            }
        } else {
            self.begin()?;
            match f(self) {
                Ok(v) => {
                    // A commit error (including a typed post-admission
                    // outcome) closes the transaction itself; it is
                    // returned unchanged and never followed by a rollback.
                    let report = self.commit()?;
                    Ok((v, Some(report)))
                }
                Err(e) => {
                    let _ = self.rollback();
                    Err(e)
                }
            }
        }
    }
}
