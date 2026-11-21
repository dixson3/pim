//! Deployment shapes (Issue 2.3).
//!
//! * **Project-local** — one database file per project at
//!   `<project>/.pim/pim.db` ([`PROJECT_DB`]).
//! * **Central** — one database file shared by many tenants; the `ns`
//!   column of the `iota` table is the partition key (it leads the primary
//!   key and the target index). A [`SqliteTenant`] is the per-tenant
//!   handle: every statement it runs is bound to its own namespace, so a
//!   tenant cannot read or alter another tenant through it.

use std::path::{Path, PathBuf};

use pim_core::{Error, Iota, Journal, Namespace, Result};

use super::SqliteJournal;

/// Path of the project-local database, relative to the project root. Matches
/// the `pim` CLI's default `--db`.
pub const PROJECT_DB: &str = ".pim/pim.db";

impl SqliteJournal {
    /// Project-local shape: open (or create) `<dir>/.pim/pim.db`.
    pub fn project_local(dir: impl AsRef<Path>) -> Result<Self> {
        let path = Self::project_db_path(dir);
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        Self::open(path)
    }

    /// Where [`SqliteJournal::project_local`] keeps the database.
    pub fn project_db_path(dir: impl AsRef<Path>) -> PathBuf {
        dir.as_ref().join(PROJECT_DB)
    }

    /// Central shape: open (or create) the shared database at `path`.
    pub fn central(path: impl AsRef<Path>) -> Result<Self> {
        Self::open(path)
    }

    /// Open a handle on the database at `path` restricted to `ns` (its own
    /// connection).
    pub fn open_tenant(path: impl AsRef<Path>, ns: Namespace) -> Result<SqliteTenant> {
        Self::open(path)?.into_tenant(ns)
    }

    /// Consume this journal into a handle restricted to `ns`.
    pub fn into_tenant(self, ns: Namespace) -> Result<SqliteTenant> {
        if ns.as_str().is_empty() {
            return Err(Error::InvalidArgs(
                "tenant namespace must not be empty".into(),
            ));
        }
        Ok(SqliteTenant { inner: self, ns })
    }
}

/// A [`Journal`] that can only see and write one namespace.
///
/// `replay`/`append` of any other namespace fail with
/// [`Error::InvalidArgs`] before a statement runs; an append whose iotas
/// carry another namespace is rejected by [`SqliteJournal::append`] inside
/// the transaction; `namespaces` lists at most its own.
#[derive(Debug)]
pub struct SqliteTenant {
    inner: SqliteJournal,
    ns: Namespace,
}

impl SqliteTenant {
    /// The only namespace this handle can access.
    pub fn namespace(&self) -> &Namespace {
        &self.ns
    }

    /// Number of iotas in this tenant's namespace.
    pub fn len(&self) -> Result<usize> {
        let n: i64 = self
            .inner
            .connection()
            .query_row(
                "SELECT COUNT(*) FROM iota WHERE ns = ?1",
                [self.ns.as_str()],
                |r| r.get(0),
            )
            .map_err(super::map_err)?;
        usize::try_from(n).map_err(|e| Error::Internal(e.to_string()))
    }

    /// True if the tenant has no iotas.
    pub fn is_empty(&self) -> Result<bool> {
        Ok(self.len()? == 0)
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

impl Journal for SqliteTenant {
    fn append(&mut self, ns: &Namespace, iotas: &[Iota]) -> Result<()> {
        self.check(ns)?;
        self.inner.append(ns, iotas)
    }

    fn append_batch(&mut self, sections: &[(Namespace, Vec<Iota>)]) -> Result<()> {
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
        Ok(if self.is_empty()? {
            Vec::new()
        } else {
            vec![self.ns.clone()]
        })
    }
}
