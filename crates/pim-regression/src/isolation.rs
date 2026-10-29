//! Ambient-environment isolation (P1.6, review H2).
//!
//! Git honours environment variables that select repositories, object
//! directories, alternates, config and trace outputs. Any of them would let
//! a harness run read or write outside its owned scratch root, whatever the
//! repository paths say. Two layers keep the harness inside it:
//!
//! 1. **Fail-closed admission.** Every entry point (`bootstrap`,
//!    `run_cells_where`, stream capture, the binary) refuses to run while
//!    any `GIT_*` variable outside [`ALLOWED`] is set. Before refusing it
//!    creates nothing.
//! 2. **Cleared child environments.** The harness's own `git` subprocesses
//!    start from an empty environment (see [`git_command`]).
//!
//! Backend code (`pim-git` sync and `gix`) inherits the process
//! environment; production crates are not changed. Layer 1 removes the
//! ambient overrides. `hermetic_git_config` reports whether system/global
//! config is also suppressed for those inherited subprocesses. The binary and
//! `scripts/check-h0.sh` guarantee it; plain `cargo test` reports it per cell.

use std::process::Command;

/// `GIT_*` variables tolerated in the harness environment, with the only
/// value allowed (`None` = any value; harmless display settings).
pub const ALLOWED: &[(&str, Option<&str>)] = &[
    ("GIT_CONFIG_NOSYSTEM", Some("1")),
    ("GIT_CONFIG_GLOBAL", Some("/dev/null")),
    ("GIT_TERMINAL_PROMPT", Some("0")),
    ("GIT_PAGER", None),
    ("GIT_EDITOR", None),
];

/// Ambient `GIT_*` overrides that would let Git escape the owned root.
pub fn violations() -> Vec<String> {
    let mut out = Vec::new();
    for (k, v) in std::env::vars_os() {
        let k = k.to_string_lossy().into_owned();
        if !k.starts_with("GIT_") {
            continue;
        }
        match ALLOWED.iter().find(|(n, _)| *n == k) {
            Some((_, None)) => {}
            Some((_, Some(want))) if v.to_string_lossy() == *want => {}
            _ => out.push(k),
        }
    }
    out.sort();
    out
}

/// Refuse to run with ambient Git overrides.
pub fn check() -> Result<(), String> {
    let v = violations();
    if v.is_empty() {
        Ok(())
    } else {
        Err(format!(
            "refusing to run: ambient Git environment overrides could redirect repository/object/config/trace I/O outside the owned scratch root: {} (unset them; scripts/check-h0.sh does)",
            v.join(", ")
        ))
    }
}

/// System and global Git config are suppressed for inherited subprocesses.
pub fn hermetic_git_config() -> bool {
    std::env::var("GIT_CONFIG_NOSYSTEM").as_deref() == Ok("1") && std::env::var("GIT_CONFIG_GLOBAL").as_deref() == Ok("/dev/null")
}

/// A `git` command with an empty environment plus PATH and hermetic config.
pub fn git_command() -> Command {
    let mut c = Command::new("git");
    c.env_clear()
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("GIT_TERMINAL_PROMPT", "0")
        .env("LC_ALL", "C");
    if let Some(p) = std::env::var_os("PATH") {
        c.env("PATH", p);
    }
    c
}
