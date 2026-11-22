//! Shared CLI test sandbox (plan `ladybugdb-option-b`, step
//! `defaults-retirement`).
//!
//! An implicit or `ladybug:` store is served by a per-store owner that the
//! `pim` under test auto-starts from its own executable. Every `pim`
//! process built here therefore gets private owner runtime/state
//! directories (never the user's `~/.local/state` or `/tmp/pim-owner-<uid>`)
//! and a short owner idle timeout, so auto-started owners exit on their own
//! shortly after a test's last command. Tests that inspect a store's
//! original events stop its owner first ([`events`]).
#![allow(dead_code)]

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::OnceLock;

/// Idle timeout of owners auto-started by tests (ms).
pub const OWNER_IDLE_MS: &str = "3000";

/// This test process's private owner runtime root (short: socket paths).
pub fn owner_root() -> &'static Path {
    static ROOT: OnceLock<PathBuf> = OnceLock::new();
    ROOT.get_or_init(|| {
        let p = PathBuf::from(format!("/tmp/pimt-{}", std::process::id()));
        std::fs::create_dir_all(&p).unwrap();
        p
    })
}

/// Point `c` at the private owner directories with a short idle timeout.
pub fn isolate(c: &mut Command) -> &mut Command {
    let root = owner_root();
    c.env("PIM_OWNER_RUNTIME_DIR", root.join("rt"))
        .env("PIM_OWNER_STATE_DIR", root.join("st"))
        .env("PIM_OWNER_IDLE_TIMEOUT_MS", OWNER_IDLE_MS)
}

/// The `pim` under test, isolated ([`isolate`]).
pub fn pim_command() -> Command {
    let mut c = Command::new(env!("CARGO_BIN_EXE_pim"));
    isolate(&mut c);
    c
}

/// The implicit store of a project directory outside Git.
pub fn project_store(dir: &Path) -> PathBuf {
    dir.join(".pim").join("store")
}

/// Stop the owner serving `store` (if any) and wait until it is gone.
pub fn stop_owner(store: &Path) {
    let out = pim_command()
        .args(["--json", "owner", "stop", "--store-dir"])
        .arg(store)
        .output()
        .unwrap();
    let _ = out;
}

/// Every original event of the store at `store` after its owner has been
/// stopped: from the Git command journal of a journal-authority store (the
/// default format; the native graph is not opened), or through a read-only
/// native open of a legacy native-authoritative store.
pub fn events(store: &Path) -> Vec<pim_core::Iota> {
    stop_owner(store);
    store_events(store)
}

/// Original events of a store with no live owner, in its own format.
pub fn store_events(store: &Path) -> Vec<pim_core::Iota> {
    if pim_ladybug::LadybugStore::is_journal_store(store) {
        return pim_ladybug::LadybugStore::read_journal_export(store)
            .unwrap()
            .0
            .events();
    }
    pim_ladybug::LadybugStore::read_export(store, &pim_ladybug::EngineConfig::default())
        .unwrap()
        .events()
}

/// Every original event in namespace `ns` of `store` ([`events`]).
pub fn events_in(store: &Path, ns: &str) -> Vec<pim_core::Iota> {
    events(store)
        .into_iter()
        .filter(|i| i.ns.as_str() == ns)
        .collect()
}

/// Run `f` on a direct native session of the persistent store at `store`
/// (its owner stopped first; the store is closed again before returning, so
/// the next `pim` command auto-starts a fresh owner). Used to seed nodes the
/// CLI has no verb for (e.g. gates).
pub fn with_session<T>(
    store: &Path,
    replica: &str,
    f: impl FnOnce(&mut pim_ladybug::Session<'_>) -> T,
) -> T {
    stop_owner(store);
    let cfg = pim_ladybug::EngineConfig::default();
    // Open the store in its own format: journal authority (the default for
    // new stores) or a legacy native-authoritative store.
    let st = if pim_ladybug::LadybugStore::is_journal_store(store) {
        pim_ladybug::LadybugStore::open_journal(store, &cfg).unwrap()
    } else {
        pim_ladybug::LadybugStore::open(store, &cfg).unwrap()
    };
    let mut s = st.session(pim_core::ReplicaId::new(replica)).unwrap();
    let out = f(&mut s);
    drop(s);
    drop(st);
    out
}

/// Run hermetic `git` (no user/system config) in `cwd`; panics on failure.
/// Returns trimmed stdout.
pub fn git(cwd: &Path, args: &[&str]) -> String {
    let out = Command::new("git")
        .args(["-c", "user.name=t", "-c", "user.email=t@example.invalid"])
        .args(args)
        .current_dir(cwd)
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "git {args:?}: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8(out.stdout).unwrap().trim().to_string()
}

/// `git init` an ordinary (non-bare) project repository at `dir`.
pub fn git_init(dir: &Path) {
    git(dir, &["init", "-q"]);
}

/// Every ref under `prefix` in the repository at `dir`.
pub fn git_refs(dir: &Path, prefix: &str) -> Vec<String> {
    git(dir, &["for-each-ref", "--format=%(refname)", prefix])
        .lines()
        .map(str::to_string)
        .collect()
}

/// Plant data shaped like the retired `git:` journal backend
/// (`refs/pim/<ns>/wal`) in the repository at `dir`; returns the commit id
/// the ref names.
pub fn plant_legacy_git_journal(dir: &Path, ns: &str) -> String {
    let tree = git(dir, &["write-tree"]);
    let commit = git(dir, &["commit-tree", &tree, "-m", "legacy wal"]);
    git(dir, &["update-ref", &format!("refs/pim/{ns}/wal"), &commit]);
    commit
}
