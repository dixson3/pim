//! The journal: an append-only log of iotas per namespace. It is the source
//! of truth; every projection can be rebuilt from it.
//!
//! `Journal` is the original-event **transport** boundary (Git WAL, export,
//! replay). It is not by itself a graph transaction boundary: a whole
//! application command is coordinated by [`crate::store::Store`]'s
//! transaction ([`crate::txn::Transactional`]), which hands the complete set
//! of new iotas to [`Journal::append_batch`] exactly once, at commit.

use std::collections::BTreeMap;

use crate::Result;
use crate::ids::Namespace;
use crate::model::Iota;

/// Append-only iota log, partitioned by namespace.
pub trait Journal {
    /// Append `iotas` to the `ns` log. Either all are durably appended or
    /// none are.
    fn append(&mut self, ns: &Namespace, iotas: &[Iota]) -> Result<()>;

    /// Every iota in `ns`, ordered by `(lamport, replica)`. An unknown
    /// namespace yields an empty vec.
    fn replay(&self, ns: &Namespace) -> Result<Vec<Iota>>;

    /// Every namespace that has at least one iota, in sorted order.
    fn namespaces(&self) -> Result<Vec<Namespace>>;

    /// Append one committed command's iotas, possibly spanning several
    /// namespaces (`sections` in first-write order, each in stamp-issue
    /// order).
    ///
    /// Journals that can do so override this to be all-or-nothing across
    /// every section ([`MemoryJournal`], SQLite). The default appends
    /// section by section through [`Journal::append`]: each section is
    /// atomic, but an error on a later section leaves earlier ones
    /// appended. That default is only acceptable for transport journals
    /// whose physical format has no multi-namespace transaction (the Git
    /// reference path, whose semantics are unchanged); the error is always
    /// returned, never swallowed.
    fn append_batch(&mut self, sections: &[(Namespace, Vec<Iota>)]) -> Result<()> {
        for (ns, iotas) in sections {
            self.append(ns, iotas)?;
        }
        Ok(())
    }
}

/// A boxed journal is a journal: lets a caller hand a front end a
/// reference journal whose concrete type the front end does not name (e.g.
/// the regression harness's historical SQLite reader).
impl<J: Journal + ?Sized> Journal for Box<J> {
    fn append(&mut self, ns: &Namespace, iotas: &[Iota]) -> Result<()> {
        (**self).append(ns, iotas)
    }

    fn replay(&self, ns: &Namespace) -> Result<Vec<Iota>> {
        (**self).replay(ns)
    }

    fn namespaces(&self) -> Result<Vec<Namespace>> {
        (**self).namespaces()
    }

    fn append_batch(&mut self, sections: &[(Namespace, Vec<Iota>)]) -> Result<()> {
        (**self).append_batch(sections)
    }
}

/// Sort iotas by `(lamport, replica)`; the order [`Journal::replay`] returns.
pub fn sort_iotas(iotas: &mut [Iota]) {
    iotas.sort_by_key(Iota::stamp);
}

/// In-memory journal. Useful for tests and as the reference behaviour for
/// durable implementations.
#[derive(Clone, Debug, Default)]
pub struct MemoryJournal {
    logs: BTreeMap<Namespace, Vec<Iota>>,
}

impl MemoryJournal {
    /// Empty journal.
    pub fn new() -> Self {
        Self::default()
    }

    /// Total number of iotas across all namespaces.
    pub fn len(&self) -> usize {
        self.logs.values().map(Vec::len).sum()
    }

    /// True if nothing has been appended.
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
}

impl Journal for MemoryJournal {
    fn append(&mut self, ns: &Namespace, iotas: &[Iota]) -> Result<()> {
        if iotas.is_empty() {
            return Ok(());
        }
        self.logs
            .entry(ns.clone())
            .or_default()
            .extend_from_slice(iotas);
        Ok(())
    }

    fn append_batch(&mut self, sections: &[(Namespace, Vec<Iota>)]) -> Result<()> {
        // Check every section before touching any log: all-or-nothing.
        for (ns, iotas) in sections {
            if let Some(stray) = iotas.iter().find(|i| &i.ns != ns) {
                return Err(crate::Error::InvalidArgs(format!(
                    "iota namespace {} does not match journal namespace {ns}",
                    stray.ns
                )));
            }
        }
        for (ns, iotas) in sections {
            self.append(ns, iotas)?;
        }
        Ok(())
    }

    fn replay(&self, ns: &Namespace) -> Result<Vec<Iota>> {
        let mut out = self.logs.get(ns).cloned().unwrap_or_default();
        sort_iotas(&mut out);
        Ok(out)
    }

    fn namespaces(&self) -> Result<Vec<Namespace>> {
        Ok(self
            .logs
            .iter()
            .filter(|(_, v)| !v.is_empty())
            .map(|(k, _)| k.clone())
            .collect())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ids::{NodeId, ReplicaId};
    use crate::model::Op;

    fn iota(lamport: u64, replica: &str, ns: &str) -> Iota {
        Iota {
            lamport,
            replica: ReplicaId::new(replica),
            at: 0,
            ns: Namespace::new(ns),
            target: NodeId::ZERO,
            by: None,
            op: Op::Reopen,
        }
    }

    #[test]
    fn replay_is_ordered_by_stamp() {
        let mut j = MemoryJournal::new();
        let ns = Namespace::default();
        j.append(&ns, &[iota(3, "a", "local"), iota(1, "b", "local")])
            .unwrap();
        j.append(&ns, &[iota(1, "a", "local")]).unwrap();
        let stamps: Vec<(u64, String)> = j
            .replay(&ns)
            .unwrap()
            .iter()
            .map(|i| (i.lamport, i.replica.to_string()))
            .collect();
        assert_eq!(
            stamps,
            vec![(1, "a".into()), (1, "b".into()), (3, "a".into())]
        );
        assert_eq!(j.len(), 3);
    }

    #[test]
    fn namespaces_and_unknown_replay() {
        let mut j = MemoryJournal::new();
        assert!(j.is_empty());
        assert!(j.replay(&Namespace::new("nope")).unwrap().is_empty());
        j.append(&Namespace::new("b"), &[iota(1, "a", "b")])
            .unwrap();
        j.append(&Namespace::new("a"), &[iota(1, "a", "a")])
            .unwrap();
        j.append(&Namespace::new("empty"), &[]).unwrap();
        let names: Vec<String> = j
            .namespaces()
            .unwrap()
            .iter()
            .map(ToString::to_string)
            .collect();
        assert_eq!(names, vec!["a", "b"]);
    }
}
