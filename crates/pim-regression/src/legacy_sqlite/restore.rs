//! Write transactions and verbatim restore (plan edn-native-pim P4;
//! contracts.md C9.6, C10.5, C11.2, C11.5).
//!
//! Both run inside one `BEGIN IMMEDIATE` transaction: SQLite takes the
//! database's write lock **before** the first read, so another handle on
//! the same file (another process, or another connection in this one)
//! cannot interleave a write between this transaction's reads and its
//! appends. A second writer waits up to the connection's busy timeout and
//! then gets [`Error::DbBusy`]. Nothing is visible to other handles until
//! commit; any error, or dropping the transaction, rolls everything back.

use std::collections::BTreeMap;
use std::time::Duration;

use pim_core::ids::{Namespace, ReplicaId};
use pim_core::{Error, Iota, Journal, Result};
use rusqlite::TransactionBehavior;

use super::{SqliteJournal, insert_rows, map_err, namespace_rows, replay_rows};

/// A [`Journal`] view of one open `BEGIN IMMEDIATE` transaction
/// ([`SqliteJournal::write_transaction`]).
///
/// `replay` / `namespaces` read the transaction's own view (committed data
/// plus this transaction's appends). `append` writes inside a savepoint:
/// a batch that fails part-way leaves the transaction as it was, and
/// nothing is durable until the closure returns `Ok` and the transaction
/// commits.
pub struct WriteTx<'c> {
    tx: rusqlite::Transaction<'c>,
    appended: usize,
}

impl std::fmt::Debug for WriteTx<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("WriteTx")
            .field("appended", &self.appended)
            .finish_non_exhaustive()
    }
}

impl WriteTx<'_> {
    /// Iotas appended through this transaction so far.
    pub fn appended(&self) -> usize {
        self.appended
    }

    /// Total number of iotas visible in this transaction.
    pub fn len(&self) -> Result<usize> {
        let n: i64 = self
            .tx
            .query_row("SELECT COUNT(*) FROM iota", [], |r| r.get(0))
            .map_err(map_err)?;
        usize::try_from(n).map_err(|e| Error::Internal(e.to_string()))
    }

    /// True if no iota is visible in this transaction.
    pub fn is_empty(&self) -> Result<bool> {
        Ok(self.len()? == 0)
    }
}

impl Journal for WriteTx<'_> {
    fn append(&mut self, ns: &Namespace, iotas: &[Iota]) -> Result<()> {
        if iotas.is_empty() {
            return Ok(());
        }
        let sp = self.tx.savepoint().map_err(map_err)?;
        insert_rows(&sp, ns, iotas)?;
        sp.commit().map_err(map_err)?;
        self.appended += iotas.len();
        Ok(())
    }

    fn append_batch(&mut self, sections: &[(Namespace, Vec<Iota>)]) -> Result<()> {
        let n: usize = sections.iter().map(|(_, v)| v.len()).sum();
        if n == 0 {
            return Ok(());
        }
        let sp = self.tx.savepoint().map_err(map_err)?;
        for (ns, iotas) in sections {
            insert_rows(&sp, ns, iotas)?;
        }
        sp.commit().map_err(map_err)?;
        self.appended += n;
        Ok(())
    }

    fn replay(&self, ns: &Namespace) -> Result<Vec<Iota>> {
        replay_rows(&self.tx, ns)
    }

    fn namespaces(&self) -> Result<Vec<Namespace>> {
        namespace_rows(&self.tx)
    }
}

/// One namespace's iotas for [`SqliteJournal::restore`], in stamp order.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RestoreSection {
    /// The namespace.
    pub ns: Namespace,
    /// Its iotas, verbatim, strictly increasing by `(lamport, replica)`.
    pub iotas: Vec<Iota>,
}

/// What [`SqliteJournal::restore`] did (contracts.md C11.5). Only
/// [`RestoreOutcome::Restored`] wrote anything; every other outcome left
/// the destination exactly as it was.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RestoreOutcome {
    /// (a) The destination was empty; every iota was appended and committed.
    Restored {
        /// Iotas written.
        iotas: usize,
    },
    /// (c) The destination already holds exactly this iota set. No write.
    AlreadyRestored,
    /// (b) A stamp present in both the set and the destination carries
    /// different canonical content. Takes precedence over the other
    /// non-empty outcomes. No write.
    Conflict {
        /// Namespace of the first conflicting stamp (set order).
        ns: Namespace,
        /// Its lamport.
        lamport: u64,
        /// Its replica.
        replica: ReplicaId,
    },
    /// (d) The destination holds other data (a proper subset, a superset or
    /// disjoint iotas). Merge is out of scope. No write.
    NotEmpty {
        /// Iotas already in the destination.
        iotas: usize,
    },
}

/// Canonical JSON of the **full** iota (`at` included): the content compared
/// for a shared stamp, the same bytes the instance trailer digest covers.
fn full_canonical(i: &Iota) -> Result<String> {
    let v = serde_json::to_value(i).map_err(|e| Error::Internal(format!("serialize iota: {e}")))?;
    let mut s = String::new();
    pim_core::model::canonical_json(&v, &mut s);
    Ok(s)
}

type StampKey = (String, u64, String);

fn key(i: &Iota) -> StampKey {
    (
        i.ns.as_str().to_string(),
        i.lamport,
        i.replica.as_str().to_string(),
    )
}

/// The set must be well-formed before it reaches the destination: each
/// namespace once, every iota in its section's namespace, stamps strictly
/// increasing within a section. (Callers validate documents fully; this is
/// the backend's own guard.)
fn check_sections(sections: &[RestoreSection]) -> Result<()> {
    let mut seen = std::collections::BTreeSet::new();
    for s in sections {
        if !seen.insert(s.ns.clone()) {
            return Err(Error::InvalidArgs(format!(
                "restore names namespace {} twice",
                s.ns
            )));
        }
        for (k, i) in s.iotas.iter().enumerate() {
            if i.ns != s.ns {
                return Err(Error::InvalidArgs(format!(
                    "iota namespace {} does not match restore section {}",
                    i.ns, s.ns
                )));
            }
            if k > 0 && s.iotas[k - 1].stamp() >= i.stamp() {
                return Err(Error::InvalidArgs(format!(
                    "restore section {} is not strictly ordered by (lamport, replica) at ({}, {})",
                    s.ns, i.lamport, i.replica
                )));
            }
        }
    }
    Ok(())
}

impl SqliteJournal {
    /// Set how long a write transaction waits for another handle's write
    /// lock before [`Error::DbBusy`].
    pub fn set_busy_timeout(&self, timeout: Duration) -> Result<()> {
        self.conn.busy_timeout(timeout).map_err(map_err)
    }

    /// Run `f` inside one `BEGIN IMMEDIATE` write transaction (C10.5).
    ///
    /// The write lock is taken before `f` runs, so `f`'s catch-up replay,
    /// validation and appends see and produce one serial history with
    /// respect to every other handle on this file. The transaction commits
    /// only if `f` returns `Ok`; on `Err` (or a panic) it is rolled back and
    /// the store is unchanged. Waiting for another writer longer than the
    /// busy timeout is [`Error::DbBusy`], before `f` runs.
    pub fn write_transaction<T>(
        &mut self,
        f: impl FnOnce(&mut WriteTx<'_>) -> Result<T>,
    ) -> Result<T> {
        let tx = self
            .conn
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(map_err)?;
        let mut w = WriteTx { tx, appended: 0 };
        let out = f(&mut w)?;
        w.tx.commit().map_err(map_err)?;
        Ok(out)
    }

    /// Restore an ordered iota set **verbatim** (C11.2): the iotas are
    /// stored exactly as given, never re-stamped or re-derived, for every
    /// namespace in **one** write transaction (C9.6). The set must already
    /// be validated by the caller (document integrity and closure, C11.3
    /// steps 1–9); this call guards only its shape ([`Error::InvalidArgs`]).
    ///
    /// Inside the same transaction the destination is compared with the set
    /// (C11.5, step 10), in this order: empty → append and commit
    /// ([`RestoreOutcome::Restored`]); a shared `(ns, lamport, replica)`
    /// stamp with different full canonical content →
    /// [`RestoreOutcome::Conflict`]; an identical iota set →
    /// [`RestoreOutcome::AlreadyRestored`]; otherwise
    /// [`RestoreOutcome::NotEmpty`]. Every outcome but `Restored`, and every
    /// error, rolls back: the destination is unchanged.
    pub fn restore(&mut self, sections: &[RestoreSection]) -> Result<RestoreOutcome> {
        self.restore_with(sections, || Ok(()))
    }

    /// [`SqliteJournal::restore`] with a fault-injection hook, called after
    /// every iota is appended and before the commit (crash tests). An `Err`
    /// from the hook rolls the whole restore back.
    #[doc(hidden)]
    pub fn restore_with(
        &mut self,
        sections: &[RestoreSection],
        before_commit: impl FnOnce() -> Result<()>,
    ) -> Result<RestoreOutcome> {
        check_sections(sections)?;
        self.write_transaction(|tx| {
            let mut dest: BTreeMap<StampKey, String> = BTreeMap::new();
            for ns in tx.namespaces()? {
                for i in tx.replay(&ns)? {
                    dest.insert(key(&i), full_canonical(&i)?);
                }
            }
            if dest.is_empty() {
                let mut n = 0;
                for s in sections {
                    tx.append(&s.ns, &s.iotas)?;
                    n += s.iotas.len();
                }
                before_commit()?;
                return Ok(RestoreOutcome::Restored { iotas: n });
            }
            let mut doc: BTreeMap<StampKey, String> = BTreeMap::new();
            for i in sections.iter().flat_map(|s| &s.iotas) {
                let c = full_canonical(i)?;
                if let Some(d) = dest.get(&key(i))
                    && *d != c
                {
                    return Ok(RestoreOutcome::Conflict {
                        ns: i.ns.clone(),
                        lamport: i.lamport,
                        replica: i.replica.clone(),
                    });
                }
                doc.insert(key(i), c);
            }
            if doc == dest {
                Ok(RestoreOutcome::AlreadyRestored)
            } else {
                Ok(RestoreOutcome::NotEmpty { iotas: dest.len() })
            }
        })
    }
}
