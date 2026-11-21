//! Store locator resolution: explicit path first, otherwise the Git
//! common directory (shared by every linked worktree), with an explicit
//! per-worktree isolation override.

use std::path::{Path, PathBuf};

use serde::Serialize;

use crate::error::{OwnerError, Result};

/// Shared project-local store, relative to the Git common directory.
pub const SHARED_STORE: &str = "pim/store";
/// Isolated per-worktree store, relative to the worktree's own Git dir.
pub const ISOLATED_STORE: &str = "pim/isolated-store";

/// How to find a store.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Locator {
    /// An explicit store directory (relative paths resolve against `base`).
    Path { path: PathBuf, base: PathBuf },
    /// Project-local discovery from `cwd`: the Git common directory's
    /// shared store, or (with `isolated`) the worktree's own store.
    Project { cwd: PathBuf, isolated: bool },
}

/// A resolved store location.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Resolved {
    /// Absolute store directory (it may not exist yet).
    pub store: PathBuf,
    /// `explicit`, `git-common` or `git-isolated`.
    pub how: &'static str,
    /// Git common directory (project discovery only).
    pub git_common_dir: Option<PathBuf>,
    /// The worktree's own Git directory (project discovery only).
    pub git_dir: Option<PathBuf>,
    /// The worktree root (project discovery only, non-bare).
    pub worktree: Option<PathBuf>,
}

fn canonical_or_self(p: &Path) -> PathBuf {
    std::fs::canonicalize(p).unwrap_or_else(|_| p.to_path_buf())
}

/// Resolve a locator. Never creates anything.
pub fn resolve(locator: &Locator) -> Result<Resolved> {
    match locator {
        Locator::Path { path, base } => {
            let abs = if path.is_absolute() {
                path.clone()
            } else {
                base.join(path)
            };
            // Canonicalize what exists (the store itself, or its parent for
            // a not-yet-created store) so aliases resolve identically.
            let store = if abs.exists() {
                canonical_or_self(&abs)
            } else {
                match (abs.parent(), abs.file_name()) {
                    (Some(parent), Some(name)) => canonical_or_self(parent).join(name),
                    _ => abs,
                }
            };
            Ok(Resolved {
                store,
                how: "explicit",
                git_common_dir: None,
                git_dir: None,
                worktree: None,
            })
        }
        Locator::Project { cwd, isolated } => {
            let repo = gix::discover(cwd).map_err(|e| {
                OwnerError::Locator(format!(
                    "no Git repository encloses {}: {e}; pass an explicit store directory",
                    cwd.display()
                ))
            })?;
            let git_dir = canonical_or_self(repo.git_dir());
            let common = canonical_or_self(repo.common_dir());
            let worktree = repo.workdir().map(canonical_or_self);
            let (store, how) = if *isolated {
                (git_dir.join(ISOLATED_STORE), "git-isolated")
            } else {
                (common.join(SHARED_STORE), "git-common")
            };
            Ok(Resolved {
                store,
                how,
                git_common_dir: Some(common),
                git_dir: Some(git_dir),
                worktree,
            })
        }
    }
}
