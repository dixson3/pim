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
//! 3. **Hermetic config required (round 2).** Backend code (`pim-git` sync
//!    and `gix`) inherits the process environment, and production crates are
//!    not changed. A run is therefore refused unless system and global Git
//!    config are suppressed (`GIT_CONFIG_NOSYSTEM=1`,
//!    `GIT_CONFIG_GLOBAL=/dev/null`), so `~/.gitconfig` (e.g.
//!    `core.hooksPath`) can never reach a backend Git process. The binary sets
//!    both before any thread exists, `scripts/check-h0.sh` exports them, and
//!    integration tests re-execute themselves in a hermetic child
//!    ([`reexec_hermetic`]) instead of mutating a multithreaded environment.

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

/// Refuse to run with ambient Git overrides, or without hermetic config.
pub fn check() -> Result<(), String> {
    let v = violations();
    if !v.is_empty() {
        return Err(format!(
            "refusing to run: ambient Git environment overrides could redirect repository/object/config/trace I/O outside the owned scratch root: {} (unset them; scripts/check-h0.sh does)",
            v.join(", ")
        ));
    }
    if !hermetic_git_config() {
        return Err("refusing to run unconfined: backend Git subprocesses would read system/global config (e.g. ~/.gitconfig core.hooksPath); set GIT_CONFIG_NOSYSTEM=1 and GIT_CONFIG_GLOBAL=/dev/null (the pim-regression binary and scripts/check-h0.sh do; tests use reexec_hermetic)".into());
    }
    Ok(())
}

/// Marker for a test process that is the hermetic child.
pub const CHILD_MARKER: &str = "PIM_REGRESSION_HERMETIC_CHILD";

/// Variables a hermetic test child keeps (inputs, never store selection).
pub const CHILD_PASSTHROUGH: &[&str] = &[
    "PATH",
    "TMPDIR",
    "PIM_REGRESSION_PIM_BIN",
    "PIM_REGRESSION_FACADE_RECEIPT",
    "RUST_BACKTRACE",
];

/// Run integration test `name` in a hermetic child: cleared environment,
/// hermetic Git config, an owned empty `HOME`. Returns `true` inside the
/// child (run the body) and `false` in the parent after the child passed;
/// the parent panics with the child's output if it failed. This avoids
/// unsound environment mutation in the multithreaded test harness.
pub fn reexec_hermetic(name: &str) -> bool {
    if std::env::var_os(CHILD_MARKER).is_some() {
        return true;
    }
    let home = tempfile::Builder::new()
        .prefix("pim-regression-home-")
        .tempdir()
        .expect("owned HOME");
    let exe = std::env::current_exe().expect("test binary path");
    let mut c = Command::new(exe);
    c.args([name, "--exact", "--nocapture", "--test-threads=1"])
        .env_clear()
        .env("HOME", home.path())
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("GIT_TERMINAL_PROMPT", "0")
        .env(CHILD_MARKER, "1");
    for k in CHILD_PASSTHROUGH {
        if let Some(v) = std::env::var_os(k) {
            c.env(k, v);
        }
    }
    let out = c.output().expect("spawn hermetic test child");
    let text = format!(
        "{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(
        out.status.success(),
        "hermetic child for {name} failed:\n{text}"
    );
    assert!(
        text.contains("1 passed"),
        "hermetic child ran no test for {name}:\n{text}"
    );
    false
}

/// System and global Git config are suppressed for inherited subprocesses.
pub fn hermetic_git_config() -> bool {
    std::env::var("GIT_CONFIG_NOSYSTEM").as_deref() == Ok("1")
        && std::env::var("GIT_CONFIG_GLOBAL").as_deref() == Ok("/dev/null")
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
