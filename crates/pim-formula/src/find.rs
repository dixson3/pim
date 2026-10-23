//! `Formula::find`: locate a formula file by name across search paths.

use std::path::{Path, PathBuf};

use crate::error::{Error, Result};
use crate::model::Formula;

impl Formula {
    /// Default search directories, in order: `.pim/formulas` (relative to
    /// the current directory) then `$HOME/.pim/formulas`. Mirrors beads'
    /// `.beads/formulas` → `~/.beads/formulas` order.
    pub fn default_search_paths() -> Vec<PathBuf> {
        let mut paths = vec![PathBuf::from(".pim").join("formulas")];
        if let Some(home) = std::env::var_os("HOME") {
            paths.push(PathBuf::from(home).join(".pim").join("formulas"));
        }
        paths
    }

    /// Resolve `name` to a file. In each directory, `<name>.formula.toml`
    /// is tried before `<name>.toml`. If `name` is itself a path to an
    /// existing file it is returned directly.
    pub fn find(name: &str, search_paths: &[PathBuf]) -> Result<PathBuf> {
        let direct = Path::new(name);
        if direct.is_file() {
            return Ok(direct.to_path_buf());
        }
        let mut searched = Vec::new();
        for dir in search_paths {
            for candidate in [
                dir.join(format!("{name}.formula.toml")),
                dir.join(format!("{name}.toml")),
            ] {
                if candidate.is_file() {
                    return Ok(candidate);
                }
                searched.push(candidate);
            }
        }
        Err(Error::NotFound {
            name: name.to_string(),
            searched,
        })
    }
}
