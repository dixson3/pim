//! Run each native parity case with a private home and explicit environment.

use std::process::Command;

const CHILD_MARKER: &str = "PIM_REGRESSION_HERMETIC_CHILD";

/// Re-execute one named test without mutating the parent test environment.
pub fn reexec_hermetic(name: &str) -> bool {
    if std::env::var_os(CHILD_MARKER).is_some() {
        return true;
    }
    let home = tempfile::tempdir().expect("temporary home");
    let mut child = Command::new(std::env::current_exe().expect("test binary"));
    child
        .args([name, "--exact", "--nocapture", "--test-threads=1"])
        .env_clear()
        .env("HOME", home.path())
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env(CHILD_MARKER, "1");
    for key in ["PATH", "TMPDIR", "RUST_BACKTRACE"] {
        if let Some(value) = std::env::var_os(key) {
            child.env(key, value);
        }
    }
    let output = child.output().expect("spawn test child");
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(
        output.status.success() && stdout.contains("1 passed"),
        "{name}: {stdout}\n{}",
        String::from_utf8_lossy(&output.stderr)
    );
    false
}
