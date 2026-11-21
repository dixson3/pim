//! Deployment shapes (Issue 2.3).
//!
//! * **Project-local** — the WAL lives in a project's own repository (the
//!   `.git` of a working tree) under `refs/pim/<ns>/`. No branch, index or
//!   working-tree file is touched, so the project's history is unaffected
//!   and `refs/pim/*` travels with ordinary `git fetch`/`git push` refspecs.
//! * **Central** — one bare repository holds many tenants, one ref
//!   namespace each (`refs/pim/<tenant>/wal`). A [`TenantJournal`] is the
//!   per-tenant handle: it can only read and append its own namespace, so a
//!   tenant cannot read or alter another tenant through it.
//!
//! Isolation is structural: every ref a [`GitJournal`] touches for a
//! namespace is computed from [`GitJournal::wal_ref`], namespaces are
//! single validated ref components (no `/`), and the tenant handle rejects
//! every namespace except its own before any object is read or written.

use std::path::Path;

use pim_core::{Error, Iota, Journal, Namespace, Result};

use crate::{GitJournal, validate_namespace};

/// Where a git-backed journal lives.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GitShape {
    /// A project's own non-bare repository.
    ProjectLocal,
    /// A shared bare repository with one ref namespace per tenant.
    Central,
}

impl GitJournal {
    /// Project-local shape: discover the repository containing `dir` (a
    /// project working tree or any directory inside it). Fails if the
    /// discovered repository is bare.
    pub fn project_local(dir: impl AsRef<Path>) -> Result<Self> {
        let repo = gix::discover(dir.as_ref()).map_err(Error::git_environment)?;
        if repo.is_bare() {
            return Err(Error::git_environment(format!(
                "{} is a bare repository; project-local needs a working tree",
                repo.git_dir().display()
            )));
        }
        Ok(GitJournal::from_repo(repo))
    }

    /// Central shape: open the bare repository at `path`, creating it if it
    /// does not exist. Fails if `path` is a non-bare repository.
    pub fn central(path: impl AsRef<Path>) -> Result<Self> {
        let path = path.as_ref();
        let journal = if path.exists() {
            GitJournal::open(path)?
        } else {
            GitJournal::init_bare(path)?
        };
        if !journal.repo().is_bare() {
            return Err(Error::git_environment(format!(
                "{} is not a bare repository; the central shape needs one",
                path.display()
            )));
        }
        Ok(journal)
    }

    /// The deployment shape of the underlying repository.
    pub fn shape(&self) -> GitShape {
        if self.repo().is_bare() {
            GitShape::Central
        } else {
            GitShape::ProjectLocal
        }
    }

    /// A handle restricted to `ns`, sharing this repository.
    pub fn tenant(&self, ns: &Namespace) -> Result<TenantJournal> {
        TenantJournal::new(GitJournal::from_repo(self.repo().clone()), ns.clone())
    }

    /// Consume this journal into a handle restricted to `ns`.
    pub fn into_tenant(self, ns: Namespace) -> Result<TenantJournal> {
        TenantJournal::new(self, ns)
    }
}

/// A [`Journal`] that can only see and write one namespace.
///
/// `replay`/`append` of any other namespace fail with
/// [`Error::InvalidArgs`] before touching the repository, as does an append
/// whose iotas carry another namespace; `namespaces` lists at most its own.
/// A [`pim_core::Store`] over a tenant handle therefore never folds another
/// tenant's nodes, and every mutation naming one is `not_found`.
#[derive(Debug)]
pub struct TenantJournal {
    inner: GitJournal,
    ns: Namespace,
}

impl TenantJournal {
    fn new(inner: GitJournal, ns: Namespace) -> Result<Self> {
        validate_namespace(&ns)?;
        Ok(TenantJournal { inner, ns })
    }

    /// The only namespace this handle can access.
    pub fn namespace(&self) -> &Namespace {
        &self.ns
    }

    /// The shared repository journal (for sync and diagnostics).
    pub fn git(&self) -> &GitJournal {
        &self.inner
    }

    fn check(&self, ns: &Namespace) -> Result<()> {
        if ns == &self.ns {
            Ok(())
        } else {
            Err(Error::InvalidArgs(format!(
                "namespace {ns} is outside tenant {}",
                self.ns
            )))
        }
    }
}

impl Journal for TenantJournal {
    fn append(&mut self, ns: &Namespace, iotas: &[Iota]) -> Result<()> {
        self.check(ns)?;
        self.inner.append(ns, iotas)
    }

    fn append_batch(&mut self, sections: &[(Namespace, Vec<Iota>)]) -> Result<()> {
        // Refuse a stray namespace before writing any section.
        for (ns, _) in sections {
            self.check(ns)?;
        }
        self.inner.append_batch(sections)
    }

    fn replay(&self, ns: &Namespace) -> Result<Vec<Iota>> {
        self.check(ns)?;
        self.inner.replay(ns)
    }

    fn namespaces(&self) -> Result<Vec<Namespace>> {
        Ok(if self.inner.wal_head(&self.ns)?.is_some() {
            vec![self.ns.clone()]
        } else {
            Vec::new()
        })
    }
}
