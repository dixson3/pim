//! Owned scratch roots (P1.6). The runner creates every store under one
//! temporary directory it made itself, marked with [`MARKER`], and removes
//! it on drop — on success, on error and on panic unwinding. No API here
//! accepts an existing destination.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};

/// Marker file proving a directory was created by this harness.
pub const MARKER: &str = ".pim-regression-scratch";

pub struct Scratch {
    dir: tempfile::TempDir,
    root: PathBuf,
    counter: AtomicUsize,
}

impl Scratch {
    /// A fresh scratch root under the system temp dir, or under `parent`
    /// (tests use this to prove nothing is created on admission failure).
    pub fn new(parent: Option<&Path>) -> std::io::Result<Scratch> {
        let mut b = tempfile::Builder::new();
        b.prefix("pim-regression-");
        let dir = match parent {
            Some(p) => b.tempdir_in(p)?,
            None => b.tempdir()?,
        };
        let root = dir.path().canonicalize()?;
        std::fs::write(
            root.join(MARKER),
            b"owned by pim-regression; safe to delete\n",
        )?;
        Ok(Scratch {
            dir,
            root,
            counter: AtomicUsize::new(0),
        })
    }

    pub fn path(&self) -> &Path {
        &self.root
    }

    /// A new, empty, uniquely named directory inside the root.
    pub fn fresh_dir(&self, name: &str) -> std::io::Result<PathBuf> {
        let n = self.counter.fetch_add(1, Ordering::SeqCst);
        let safe: String = name
            .chars()
            .map(|c| {
                if c.is_ascii_alphanumeric() || c == '-' {
                    c
                } else {
                    '_'
                }
            })
            .collect();
        let p = self.root.join(format!("{n:04}-{safe}"));
        std::fs::create_dir(&p)?;
        self.owned(&p)?;
        Ok(p)
    }

    /// Refuse any path that is not a descendant of the owned root.
    pub fn owned(&self, p: &Path) -> std::io::Result<PathBuf> {
        let canon = match p.canonicalize() {
            Ok(c) => c,
            // Not created yet: check its parent.
            Err(_) => p
                .parent()
                .ok_or_else(|| std::io::Error::other("no parent"))?
                .canonicalize()?
                .join(p.file_name().unwrap_or_default()),
        };
        if canon.starts_with(&self.root) && canon != self.root {
            Ok(canon)
        } else {
            Err(std::io::Error::other(format!(
                "refusing path outside the owned scratch root: {}",
                p.display()
            )))
        }
    }

    /// Delete now (also happens on drop).
    pub fn close(self) -> std::io::Result<()> {
        self.dir.close()
    }
}
