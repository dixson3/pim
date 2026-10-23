//! Sync (Issue 2.4): fetch/push of `refs/pim/<ns>/wal` with push-rebase by
//! event-id diff — a port of grite's `push_with_rebase` (`sync.rs:205-270`,
//! exp-002).
//!
//! # Algorithm, per namespace
//!
//! 1. **Fetch** the remote's `refs/pim/*` into a staging prefix
//!    `refs/pim-remote/<key>/` (outside `refs/pim/`, so staged refs are never
//!    mistaken for local namespaces).
//! 2. **Integrate** the staged head `R` with the local head `L`:
//!    * no `L` → adopt `R`; no `R` → nothing to pull;
//!    * `L == R` or `R` in `L`'s chain → local is ahead, nothing to pull;
//!    * `L` in `R`'s chain → fast-forward to `R`;
//!    * diverged → collect the event ids along `R`'s chain, and re-commit
//!      every local WAL commit past the merge base whose event id is absent
//!      on top of `R`
//!      (oldest first, reusing its tree — so the chunk, its BLAKE2b name and
//!      `meta.json` are byte-identical). The local ref moves from `L` to the
//!      new head with a compare-and-swap. Remote history is never rewritten.
//! 3. **Push** every local WAL ref, non-forced. A rejected push (someone
//!    pushed in between) restarts at step 1, up to [`MAX_SYNC_ATTEMPTS`].
//!
//! Convergence follows from the journal model: after a sync both sides hold
//! the same *set* of iotas (event ids are content hashes, so a rebased chunk
//! is recognised as already present), and replay sorts by
//! `(lamport, replica)`, so every replica folds the same sequence.
//!
//! Snapshot refs are local optimisations and are not pushed; after a rebase
//! older snapshots no longer anchor in the chain and replay skips them.
//!
//! # Transport
//!
//! gix 0.89 has no push, so both fetch and push shell out to the `git`
//! binary (`git --git-dir <repo> fetch|push`); object and ref manipulation
//! stays in gix. This is the plan's R1 fallback, recorded in ADR 0006.

use std::collections::{BTreeMap, BTreeSet};
use std::process::Command;

use gix::ObjectId;
use gix::refs::transaction::PreviousValue;
use pim_core::{Error, Namespace, Result};

use crate::{GitJournal, REF_PREFIX, chunk_id_from_path, validate_namespace};

/// How many fetch/integrate/push rounds [`GitJournal::sync`] tries before
/// giving up on a remote that keeps moving.
pub const MAX_SYNC_ATTEMPTS: usize = 5;

const STAGING_PREFIX: &str = "refs/pim-remote/";

/// What integrating the remote did to one namespace.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PullOutcome {
    /// Local and remote heads are equal.
    UpToDate,
    /// Only the remote has this namespace; the local ref was created.
    Created,
    /// Local was behind; fast-forwarded.
    FastForward,
    /// Local is ahead (or the remote lacks the namespace); nothing pulled.
    LocalAhead,
    /// Diverged; `replayed` local commits were re-applied on the remote head
    /// and `skipped` were already present remotely by event id.
    Rebased {
        /// Local commits re-committed on top of the remote head.
        replayed: usize,
        /// Local commits past the merge base whose event id the remote already
        /// had under another commit (e.g. an earlier rebase of the same chunk).
        skipped: usize,
    },
}

/// Per-namespace result of a sync.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NamespaceSync {
    /// The namespace.
    pub ns: Namespace,
    /// What the (last) pull did.
    pub pull: PullOutcome,
    /// Local WAL head after the sync.
    pub head: Option<ObjectId>,
}

/// Result of [`GitJournal::sync`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SyncReport {
    /// Namespaces touched, sorted.
    pub namespaces: Vec<NamespaceSync>,
    /// Fetch/integrate/push rounds used (1 unless a push raced).
    pub attempts: usize,
}

impl GitJournal {
    /// Pull from `remote` (a remote name, path or URL understood by `git`),
    /// then push every local WAL ref; retry on a rejected push. Callers
    /// holding a [`pim_core::Store`] must [`pim_core::Store::rebuild`]
    /// afterwards to fold pulled iotas.
    pub fn sync(&mut self, remote: &str) -> Result<SyncReport> {
        let mut last_err = None;
        for attempt in 1..=MAX_SYNC_ATTEMPTS {
            let pulled = self.pull(remote)?;
            match self.push(remote) {
                Ok(()) => {
                    let mut namespaces = Vec::with_capacity(pulled.len());
                    for (ns, pull) in pulled {
                        let head = self.wal_head(&ns)?;
                        namespaces.push(NamespaceSync { ns, pull, head });
                    }
                    return Ok(SyncReport {
                        namespaces,
                        attempts: attempt,
                    });
                }
                Err(e) => last_err = Some(e),
            }
        }
        Err(last_err.unwrap_or_else(|| Error::git("sync: push never attempted")))
    }

    /// Fetch `remote`'s `refs/pim/*` and integrate every namespace (see the
    /// module docs). Returns what happened per namespace.
    pub fn pull(&mut self, remote: &str) -> Result<BTreeMap<Namespace, PullOutcome>> {
        let staged = self.fetch(remote)?;
        let mut all: BTreeSet<Namespace> = staged.keys().cloned().collect();
        all.extend(pim_core::Journal::namespaces(self)?);
        let mut out = BTreeMap::new();
        for ns in all {
            let outcome = self.integrate(&ns, staged.get(&ns).copied())?;
            out.insert(ns, outcome);
        }
        Ok(out)
    }

    /// Push every local WAL ref to `remote`, non-forced.
    pub fn push(&self, remote: &str) -> Result<()> {
        let specs: Vec<String> = pim_core::Journal::namespaces(self)?
            .iter()
            .map(|ns| {
                let r = Self::wal_ref(ns)?;
                Ok(format!("{r}:{r}"))
            })
            .collect::<Result<_>>()?;
        if specs.is_empty() {
            return Ok(());
        }
        let mut args = vec!["push", "--porcelain", "--quiet", remote];
        args.extend(specs.iter().map(String::as_str));
        self.git_cli(&args).map(|_| ())
    }

    /// Fetch the remote's pim refs into the staging prefix and return the
    /// staged WAL head per namespace.
    fn fetch(&self, remote: &str) -> Result<BTreeMap<Namespace, ObjectId>> {
        let key = crate::event_id_hex(remote.as_bytes());
        let staging = format!("{STAGING_PREFIX}{}/", &key[..16]);
        let refspec = format!("+{REF_PREFIX}*:{staging}*");
        self.git_cli(&["fetch", "--no-tags", "--prune", "--quiet", remote, &refspec])?;
        let mut out = BTreeMap::new();
        for (name, id) in self.refs_with_prefix(&staging)? {
            let Some(rest) = name.strip_prefix(&staging) else {
                continue;
            };
            if let Some(ns) = rest.strip_suffix("/wal")
                && !ns.contains('/')
            {
                let ns = Namespace::new(ns);
                if validate_namespace(&ns).is_ok() {
                    out.insert(ns, id);
                }
            }
        }
        Ok(out)
    }

    fn integrate(&mut self, ns: &Namespace, remote: Option<ObjectId>) -> Result<PullOutcome> {
        let wal_ref = Self::wal_ref(ns)?;
        let local = self.wal_head(ns)?;
        let (local, remote) = match (local, remote) {
            (_, None) => return Ok(PullOutcome::LocalAhead),
            (None, Some(r)) => {
                self.set_ref(&wal_ref, r, PreviousValue::MustNotExist, "pim sync: create")?;
                return Ok(PullOutcome::Created);
            }
            (Some(l), Some(r)) => (l, r),
        };
        if local == remote {
            return Ok(PullOutcome::UpToDate);
        }
        let local_chain = self.chain(local)?;
        if local_chain.contains(&remote) {
            return Ok(PullOutcome::LocalAhead);
        }
        let remote_chain = self.chain(remote)?;
        if remote_chain.contains(&local) {
            self.set_ref(
                &wal_ref,
                remote,
                PreviousValue::MustExistAndMatch(local.into()),
                "pim sync: fast-forward",
            )?;
            return Ok(PullOutcome::FastForward);
        }

        // Diverged: re-commit local-only events on top of the remote head.
        // Commits shared by both chains (up to the merge base) need no
        // work; of the rest, a chunk the remote already carries under a
        // different commit (an earlier rebase of it) is skipped by event id.
        let remote_commits: BTreeSet<ObjectId> = remote_chain.iter().copied().collect();
        let mut remote_ids = BTreeSet::new();
        for id in &remote_chain {
            remote_ids.insert(self.event_id_of(*id)?);
        }
        let (mut replayed, mut skipped) = (0, 0);
        let mut head = remote;
        for id in local_chain {
            if remote_commits.contains(&id) {
                continue;
            }
            if remote_ids.contains(&self.event_id_of(id)?) {
                skipped += 1;
                continue;
            }
            let commit = self.repo.find_commit(id).map_err(crate::git_err)?;
            let tree = commit.tree_id().map_err(crate::git_err)?.detach();
            let message = commit.message_raw().map_err(crate::git_err)?.to_string();
            head = self.new_commit(&message, tree, head)?;
            replayed += 1;
        }
        self.set_ref(
            &wal_ref,
            head,
            PreviousValue::MustExistAndMatch(local.into()),
            "pim sync: rebase",
        )?;
        Ok(PullOutcome::Rebased { replayed, skipped })
    }

    /// First-parent chain ending at `head`, oldest first.
    fn chain(&self, head: ObjectId) -> Result<Vec<ObjectId>> {
        let mut out = Vec::new();
        let mut cursor = Some(head);
        while let Some(id) = cursor {
            out.push(id);
            let commit = self.repo.find_commit(id).map_err(crate::git_err)?;
            cursor = commit.parent_ids().next().map(|p| p.detach());
        }
        out.reverse();
        Ok(out)
    }

    fn event_id_of(&self, commit: ObjectId) -> Result<String> {
        chunk_id_from_path(&self.read_wal_meta(commit)?.chunk)
    }

    fn new_commit(&self, message: &str, tree: ObjectId, parent: ObjectId) -> Result<ObjectId> {
        let time = gix::date::Time::now_utc().to_string();
        let sig = gix::actor::SignatureRef {
            name: crate::AUTHOR_NAME.into(),
            email: crate::AUTHOR_EMAIL.into(),
            time: &time,
        };
        let commit = self
            .repo
            .new_commit_as(sig, sig, message, tree, [parent])
            .map_err(crate::git_err)?;
        Ok(commit.id)
    }

    fn set_ref(
        &self,
        name: &str,
        target: ObjectId,
        constraint: PreviousValue,
        log: &str,
    ) -> Result<()> {
        self.repo
            .reference(name, target, constraint, log)
            .map_err(crate::git_err)?;
        Ok(())
    }

    fn git_cli(&self, args: &[&str]) -> Result<String> {
        let out = Command::new("git")
            .arg("--git-dir")
            .arg(self.repo.git_dir())
            .args(args)
            .env("GIT_TERMINAL_PROMPT", "0")
            .output()
            .map_err(|e| Error::git_environment(format!("cannot run git: {e}")))?;
        if out.status.success() {
            Ok(String::from_utf8_lossy(&out.stdout).into_owned())
        } else {
            Err(Error::git(format!(
                "git {}: {}{}",
                args.join(" "),
                String::from_utf8_lossy(&out.stderr).trim(),
                String::from_utf8_lossy(&out.stdout).trim()
            )))
        }
    }
}
