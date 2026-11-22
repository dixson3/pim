//! Shared test support: a GENUINELY recovery-pending native store.
//!
//! A child process (this test binary re-executed in mode
//! `PIM_PENDING_CHILD`) opens a fresh store, commits `ACKED` keyed commands
//! plus a keyed `victim` command (all durable in the WAL), announces itself
//! and starts an explicit checkpoint. The parent SIGKILLs it the moment the
//! native engine has frozen the WAL (`graph.lbug.wal.checkpoint`) or written
//! a shadow file, i.e. during the checkpoint. What remains is the real
//! native recovery-pending state that a read-only open refuses ("checkpoint
//! recovery is pending") — no file is fabricated or edited.
//!
//! The race is retried (fresh store each time) until the state is caught.
//! The fixture is built once per test binary and copied per test.
#![allow(dead_code)]

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::OnceLock;
use std::time::{Duration, Instant};

use pim_core::model::Props;
use pim_core::{Mutation, Namespace, ReplicaId};
use pim_ladybug::{EngineConfig, LadybugStore, RequestOutcome};
use serde_json::json;

pub const PENDING_ENV: &str = "PIM_PENDING_CHILD";
const STORE_ENV: &str = "PIM_PENDING_STORE";
const MARK_ENV: &str = "PIM_PENDING_MARK";
/// Acknowledged keyed commands before the victim.
pub const ACKED: usize = 4;
/// Nodes per command (sizes the WAL so the checkpoint is observable).
pub const PER: usize = 200;

pub fn cfg() -> EngineConfig {
    EngineConfig::default()
}

pub fn ns() -> Namespace {
    Namespace::new("local")
}

fn props(title: &str) -> Props {
    serde_json::from_value(json!({"title": title, "body": "x".repeat(200)})).unwrap()
}

/// One request-scoped command creating `n` nodes (digest depends on `n`).
pub fn command(
    store: &LadybugStore,
    replica: &str,
    id: &str,
    n: usize,
) -> pim_ladybug::Result<RequestOutcome> {
    let mut s = store.session(ReplicaId::new(replica))?;
    s.run_request(id, &format!("digest-{id}-{n}"), |s| {
        let muts = (0..n)
            .map(|i| Mutation::create("task", props(&format!("{id}/{i}"))))
            .collect();
        let r = s.apply(&ns(), muts)?;
        Ok(json!({"created": r.created}))
    })
}

/// Child side; call from a `#[test] fn pending_child()` in each binary.
/// Inert unless `PIM_PENDING_CHILD` is set.
pub fn pending_child_entry() {
    if std::env::var_os(PENDING_ENV).is_none() {
        return;
    }
    let path = PathBuf::from(std::env::var(STORE_ENV).unwrap());
    let mark = PathBuf::from(std::env::var(MARK_ENV).unwrap());
    let store = LadybugStore::open_detached(&path, &cfg()).expect("pending child open");
    for i in 0..ACKED {
        command(&store, "child", &format!("ack-{i}"), PER).unwrap();
    }
    command(&store, "child", "victim", PER).unwrap();
    std::fs::write(&mark, "filled").unwrap();
    store.checkpoint().unwrap();
    std::fs::write(&mark, "done").unwrap();
    loop {
        std::thread::sleep(Duration::from_secs(3600));
    }
}

/// Native recovery-pending artifacts present in `store`.
pub fn pending_artifacts(store: &Path) -> Vec<String> {
    ["graph.lbug.wal.checkpoint", "graph.lbug.shadow"]
        .into_iter()
        .filter(|n| store.join(n).exists())
        .map(String::from)
        .collect()
}

/// Build a recovery-pending store at absent `path` (`child_test` is the
/// name of the binary's `#[test]` that calls [`pending_child_entry`]).
pub fn make_pending_store(path: &Path, child_test: &str) -> usize {
    for attempt in 0..8 {
        if path.exists() {
            std::fs::remove_dir_all(path).unwrap();
        }
        drop(LadybugStore::create_detached(path, &cfg()).unwrap());
        let mark = path.with_extension(format!("mark{attempt}"));
        let mut child = Command::new(std::env::current_exe().unwrap())
            .args(["--exact", child_test, "--nocapture", "--test-threads=1"])
            .env(PENDING_ENV, "1")
            .env(STORE_ENV, path)
            .env(MARK_ENV, &mark)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::inherit())
            .spawn()
            .unwrap();
        let t = Instant::now();
        while !mark.exists() {
            assert!(t.elapsed() < Duration::from_secs(120), "child never filled");
            std::thread::sleep(Duration::from_millis(2));
        }
        loop {
            if !pending_artifacts(path).is_empty()
                || std::fs::read_to_string(&mark).unwrap_or_default() == "done"
            {
                // SAFETY: kill a child we spawned.
                unsafe { libc::kill(child.id() as i32, libc::SIGKILL) };
                break;
            }
            std::hint::spin_loop();
        }
        child.wait().unwrap();
        let _ = std::fs::remove_file(&mark);
        if !pending_artifacts(path).is_empty() {
            return attempt + 1;
        }
    }
    panic!("could not catch the native checkpoint in 8 attempts");
}

/// A cached recovery-pending fixture for this test binary (built once).
pub fn pending_fixture(child_test: &'static str) -> &'static Path {
    static FIX: OnceLock<(tempfile::TempDir, PathBuf)> = OnceLock::new();
    &FIX.get_or_init(|| {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("pending");
        let t = Instant::now();
        let attempts = make_pending_store(&p, child_test);
        eprintln!(
            "pending fixture: {attempts} attempt(s), {:?}, artifacts {:?}",
            t.elapsed(),
            pending_artifacts(&p)
        );
        (dir, p)
    })
    .1
}

pub fn snapshot(dir: &Path) -> BTreeMap<PathBuf, Vec<u8>> {
    let mut out = BTreeMap::new();
    for e in std::fs::read_dir(dir).unwrap() {
        let p = e.unwrap().path();
        if p.is_dir() {
            out.extend(snapshot(&p));
        } else {
            out.insert(p.clone(), std::fs::read(&p).unwrap());
        }
    }
    out
}

pub fn copy_dir(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).unwrap();
    for e in std::fs::read_dir(from).unwrap() {
        let e = e.unwrap();
        let t = to.join(e.file_name());
        if e.path().is_dir() {
            copy_dir(&e.path(), &t);
        } else {
            std::fs::copy(e.path(), t).unwrap();
        }
    }
}

/// A fresh copy of the pending fixture at `dir/name`.
pub fn pending_copy(dir: &Path, name: &str, child_test: &'static str) -> PathBuf {
    let p = dir.join(name);
    copy_dir(pending_fixture(child_test), &p);
    assert!(!pending_artifacts(&p).is_empty());
    p
}

/// Store-directory entries that recovery must not leave behind.
pub fn recovery_leftovers(store: &Path) -> Vec<String> {
    std::fs::read_dir(store)
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .filter(|n| {
            n.starts_with(".pim-recovery-")
                || n.starts_with("pim-recovery.json")
                || n == "graph.lbug.wal.checkpoint"
                || n == "graph.lbug.shadow"
        })
        .collect()
}
