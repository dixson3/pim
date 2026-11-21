//! recovery_contract: engine crash recovery of a persistent pim-ladybug
//! store when the process that owns it dies (SIGKILL) before, during and
//! after a native commit.
//!
//! The owning process is a real child process: this test binary re-executes
//! itself in a child mode (`child_entry`, inert unless `PIM_RECOVERY_CHILD`
//! is set). The parent kills it at a precise point (a test-only fault that
//! blocks inside / right after the native transaction and announces itself
//! through a marker file) or at an arbitrary moment of a commit loop, then
//! reopens the store through safe-open admission and checks that:
//!
//! * every acknowledged commit is present; an unacknowledged one is either
//!   wholly present (died after COMMIT) or wholly absent (died before);
//!   never partially (journal, graph, clocks, commit and request receipt
//!   agree);
//! * the graph equals a clean fold of the journal (`verify`), and the store
//!   accepts new commits; request status / same-id retry resolve the
//!   unknown outcome (committed → replayed, not committed → executed once);
//! * a live owner process excludes a second open from another process;
//! * a damaged WAL tail is either recovered to a committed prefix or the
//!   open is refused leaving the bytes unchanged.
//!
//! Repair design D9 (recovery-pending admission) adds, against a GENUINELY
//! recovery-pending native store (`common/pending.rs`: owner killed during
//! its checkpoint, frozen WAL left behind, read-only native open refused):
//!
//! * isolated recovery + validated publication; receipts resolve and an
//!   exact keyed retry replays, a mismatched payload conflicts;
//! * read-only export from a private recovered copy, store bytes unchanged;
//! * refused recovery (damaged frozen WAL, envelope/metadata mismatch)
//!   leaves every byte unchanged; another process's ownership excludes it;
//! * a recovery publication killed at each step is refused by read-only
//!   admission and completed (roll-forward) by a writable open;
//! * unknown outcomes: before-commit failure publishes nothing; a lost
//!   acknowledgement without request id is an honest unknown with an
//!   explicit reconciliation method and is never replayed; keyed retry
//!   after an unknown outcome is exactly-once with concurrent clients
//!   across reopen.
//!
//! SIGKILL is not power loss: durability against power cuts is the pinned
//! engine's WAL/fsync contract and is not claimed here.

#[path = "common/pending.rs"]
mod pending;

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

use pim_core::model::Props;
use pim_core::{Mutation, Namespace, ReplicaId};
use pim_ladybug::{EngineConfig, Fault, LadybugStore, RequestOutcome, RequestStatus};
use serde_json::json;

const CHILD_ENV: &str = "PIM_RECOVERY_CHILD";
const STORE_ENV: &str = "PIM_RECOVERY_STORE";
const PROGRESS_ENV: &str = "PIM_RECOVERY_PROGRESS";
const MARKER_ENV: &str = "PIM_LADYBUG_HANG_MARKER";

fn cfg() -> EngineConfig {
    EngineConfig::default()
}

fn ns() -> Namespace {
    Namespace::new("local")
}

fn props(title: &str) -> Props {
    serde_json::from_value(json!({"title": title})).unwrap()
}

/// One request-scoped command creating `n` nodes.
fn command(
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

// ---- child side --------------------------------------------------------------------

/// Child entry point: inert in a normal test run.
#[test]
fn child_entry() {
    let Ok(mode) = std::env::var(CHILD_ENV) else {
        return;
    };
    let path = PathBuf::from(std::env::var(STORE_ENV).unwrap());
    let store = LadybugStore::open(&path, &cfg()).expect("child open");
    match mode.as_str() {
        "hang-before" | "hang-after" => {
            for i in 0..3 {
                command(&store, "child", &format!("base-{i}"), 2).unwrap();
            }
            store.inject_fault(Some(if mode == "hang-before" {
                Fault::HangBeforeCommit
            } else {
                Fault::HangAfterCommit
            }));
            // Blocks forever inside / right after the native commit.
            let _ = command(&store, "child", "victim", 3);
            unreachable!("hang fault returned");
        }
        "loop" => {
            let progress = PathBuf::from(std::env::var(PROGRESS_ENV).unwrap());
            let start: usize = std::env::var("PIM_RECOVERY_START")
                .ok()
                .and_then(|s| s.parse().ok())
                .unwrap_or(0);
            let mut i = start;
            loop {
                command(&store, "child", &format!("loop-{i}"), 1 + i % 4).unwrap();
                // Acknowledged: record it (atomically) before the next.
                let tmp = progress.with_extension("tmp");
                std::fs::write(&tmp, i.to_string()).unwrap();
                std::fs::rename(&tmp, &progress).unwrap();
                i += 1;
            }
        }
        "hold" => {
            std::fs::write(std::env::var(MARKER_ENV).unwrap(), "open").unwrap();
            loop {
                std::thread::sleep(Duration::from_secs(3600));
            }
        }
        other => panic!("unknown child mode {other}"),
    }
}

fn spawn_child(mode: &str, store: &Path, extra: &[(&str, &str)]) -> Child {
    let mut c = Command::new(std::env::current_exe().unwrap());
    c.args(["--exact", "child_entry", "--nocapture", "--test-threads=1"])
        .env(CHILD_ENV, mode)
        .env(STORE_ENV, store)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::inherit());
    for (k, v) in extra {
        c.env(k, v);
    }
    c.spawn().unwrap()
}

fn wait_for(path: &Path, timeout: Duration) {
    let t = Instant::now();
    while !path.exists() {
        assert!(
            t.elapsed() < timeout,
            "child never reached {}",
            path.display()
        );
        std::thread::sleep(Duration::from_millis(5));
    }
}

/// Wait until the child has written a non-empty marker and return it. The
/// fault hook writes with `fs::write`, which creates the file before it
/// writes the bytes, so existence alone can be observed with empty contents.
fn wait_for_content(path: &Path, timeout: Duration) -> String {
    let t = Instant::now();
    loop {
        if let Ok(s) = std::fs::read_to_string(path)
            && !s.is_empty()
        {
            return s;
        }
        assert!(
            t.elapsed() < timeout,
            "child never wrote {}",
            path.display()
        );
        std::thread::sleep(Duration::from_millis(5));
    }
}

fn sigkill(child: &mut Child) {
    // SAFETY: kill a child we spawned.
    unsafe {
        libc::kill(child.id() as i32, libc::SIGKILL);
    }
    let status = child.wait().unwrap();
    assert!(!status.success(), "child must die from SIGKILL");
}

// ---- parent-side checks ----------------------------------------------------------------

fn new_store(dir: &Path) -> PathBuf {
    let p = dir.join("store");
    drop(LadybugStore::create(&p, &cfg()).unwrap());
    p
}

/// Everything committed must be internally consistent: the graph equals a
/// clean fold of the journal; every commit's events and receipts exist.
fn assert_consistent(store: &LadybugStore) -> BTreeMap<String, u64> {
    let v = store.verify().unwrap();
    assert!(
        v.mismatched.is_empty(),
        "graph diverges from journal: {:?}",
        v.mismatched
    );
    let events = store.export().unwrap().events();
    let commits = store.commits().unwrap();
    let total: u64 = commits.iter().map(|c| c.events).sum();
    assert_eq!(total as usize, events.len(), "commit records vs journal");
    let lamport = events.iter().map(|e| e.lamport).max().unwrap_or(0);
    assert_eq!(store.committed_lamport().unwrap(), lamport);
    let clocks = store.namespace_clocks().unwrap();
    let counted: u64 = clocks.iter().map(|c| c.2).sum();
    assert_eq!(
        counted as usize,
        events.len(),
        "namespace clocks vs journal"
    );
    let mut receipts = BTreeMap::new();
    let s = store.session(ReplicaId::new("check")).unwrap();
    for c in &commits {
        if let Some(id) = &c.request_id {
            match s.request_status(id).unwrap() {
                RequestStatus::Committed(r) => {
                    assert_eq!(r.commit_seq, c.seq);
                    receipts.insert(id.clone(), c.events);
                }
                RequestStatus::Unknown => panic!("commit {} lost its request receipt", c.seq),
            }
        }
    }
    receipts
}

fn status(store: &LadybugStore, id: &str) -> RequestStatus {
    store
        .session(ReplicaId::new("check"))
        .unwrap()
        .request_status(id)
        .unwrap()
}

fn snapshot(dir: &Path) -> BTreeMap<PathBuf, Vec<u8>> {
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

fn copy_dir(from: &Path, to: &Path) {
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

// ---- tests ----------------------------------------------------------------------------------

#[test]
fn death_inside_native_commit_publishes_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let path = new_store(dir.path());
    let marker = dir.path().join("marker");
    let mut child = spawn_child(
        "hang-before",
        &path,
        &[(MARKER_ENV, marker.to_str().unwrap())],
    );
    assert_eq!(
        wait_for_content(&marker, Duration::from_secs(60)),
        "before-commit"
    );
    // While the owner process lives, another process cannot open it.
    assert!(
        LadybugStore::open(&path, &cfg()).is_err(),
        "second open while owned"
    );
    sigkill(&mut child);

    let store = LadybugStore::open(&path, &cfg()).unwrap();
    let receipts = assert_consistent(&store);
    assert_eq!(receipts.len(), 3, "only the three acknowledged commands");
    assert_eq!(store.export().unwrap().events().len(), 6);
    assert_eq!(status(&store, "victim"), RequestStatus::Unknown);
    // The unknown outcome resolves to "not committed": a retry executes once.
    match command(&store, "parent", "victim", 3).unwrap() {
        RequestOutcome::Committed { report, .. } => assert_eq!(report.iotas, 3),
        other => panic!("expected execution, got {other:?}"),
    }
    assert!(matches!(
        command(&store, "parent", "victim", 3).unwrap(),
        RequestOutcome::Replayed(_)
    ));
    assert_eq!(assert_consistent(&store).len(), 4);
    assert_eq!(store.export().unwrap().events().len(), 9);
}

#[test]
fn death_after_native_commit_before_ack_keeps_the_whole_commit() {
    let dir = tempfile::tempdir().unwrap();
    let path = new_store(dir.path());
    let marker = dir.path().join("marker");
    let mut child = spawn_child(
        "hang-after",
        &path,
        &[(MARKER_ENV, marker.to_str().unwrap())],
    );
    assert_eq!(
        wait_for_content(&marker, Duration::from_secs(60)),
        "after-commit"
    );
    sigkill(&mut child);

    let store = LadybugStore::open(&path, &cfg()).unwrap();
    let receipts = assert_consistent(&store);
    assert_eq!(
        receipts.get("victim"),
        Some(&3),
        "committed before death: all of it"
    );
    assert_eq!(store.export().unwrap().events().len(), 9);
    let records = store.records().unwrap();
    assert_eq!(records.values().filter(|r| r.is_created()).count(), 9);
    // Unknown outcome resolves to "committed": an exact retry replays.
    let RequestStatus::Committed(r) = status(&store, "victim") else {
        panic!("victim must be committed")
    };
    match command(&store, "parent", "victim", 3).unwrap() {
        RequestOutcome::Replayed(rr) => assert_eq!(rr, r),
        other => panic!("expected replay, got {other:?}"),
    }
    // Reused id with different content conflicts.
    assert!(command(&store, "parent", "victim", 2).is_err());
    // The store keeps working and stays consistent across another reopen.
    command(&store, "parent", "after", 1).unwrap();
    drop(store);
    let store = LadybugStore::open(&path, &cfg()).unwrap();
    assert_eq!(assert_consistent(&store).len(), 5);
}

#[test]
fn repeated_kills_at_arbitrary_points_recover_a_committed_prefix() {
    let dir = tempfile::tempdir().unwrap();
    let path = new_store(dir.path());
    let progress = dir.path().join("progress");
    let mut next = 0usize;
    for (round, delay_ms) in [150u64, 400, 75, 900].into_iter().enumerate() {
        let start = next.to_string();
        let mut child = spawn_child(
            "loop",
            &path,
            &[
                (PROGRESS_ENV, progress.to_str().unwrap()),
                ("PIM_RECOVERY_START", start.as_str()),
            ],
        );
        // Let it get going (open + a few commits), then kill mid-stream.
        let t = Instant::now();
        while std::fs::read_to_string(&progress)
            .ok()
            .and_then(|s| s.parse::<usize>().ok())
            .is_none_or(|n| n < next)
        {
            assert!(
                t.elapsed() < Duration::from_secs(60),
                "round {round}: no progress"
            );
            std::thread::sleep(Duration::from_millis(2));
        }
        std::thread::sleep(Duration::from_millis(delay_ms));
        sigkill(&mut child);
        let acked: usize = std::fs::read_to_string(&progress).unwrap().parse().unwrap();

        let store = LadybugStore::open(&path, &cfg()).unwrap();
        let receipts = assert_consistent(&store);
        let loops: Vec<usize> = receipts
            .keys()
            .filter_map(|k| k.strip_prefix("loop-").and_then(|n| n.parse().ok()))
            .collect();
        let max = *loops.iter().max().unwrap();
        // Contiguous prefix: no gaps, every acknowledged commit present, at
        // most the one in flight beyond the last acknowledgement.
        assert_eq!(
            loops.len(),
            max + 1,
            "round {round}: gap in committed prefix"
        );
        assert!(
            max >= acked,
            "round {round}: acknowledged commit {acked} lost (max {max})"
        );
        assert!(
            max <= acked + 1,
            "round {round}: more than one unacknowledged commit"
        );
        for (id, events) in &receipts {
            let i: usize = id.strip_prefix("loop-").unwrap().parse().unwrap();
            assert_eq!(*events as usize, 1 + i % 4, "{id}: partial commit");
        }
        next = max + 1;
        drop(store);
    }
    assert!(next > 4, "the loop made progress across rounds");
}

#[test]
fn damaged_wal_tail_recovers_a_prefix_or_is_refused_unchanged() {
    let dir = tempfile::tempdir().unwrap();
    let path = new_store(dir.path());
    let marker = dir.path().join("marker");
    let mut child = spawn_child(
        "hang-after",
        &path,
        &[(MARKER_ENV, marker.to_str().unwrap())],
    );
    wait_for(&marker, Duration::from_secs(60));
    sigkill(&mut child);
    let wal = path.join("graph.lbug.wal");
    let wal_len = std::fs::metadata(&wal).map(|m| m.len()).unwrap_or(0);
    if wal_len == 0 {
        // Nothing to damage (engine checkpointed); the intact store must open.
        let store = LadybugStore::open(&path, &cfg()).unwrap();
        assert_consistent(&store);
        eprintln!("note: WAL empty after kill; damaged-tail case not exercised");
        return;
    }
    let mut outcomes = Vec::new();
    for cut in [1u64, 17, wal_len / 2] {
        let copy = dir.path().join(format!("copy-{cut}"));
        copy_dir(&path, &copy);
        let cw = copy.join("graph.lbug.wal");
        let f = std::fs::OpenOptions::new().write(true).open(&cw).unwrap();
        f.set_len(wal_len.saturating_sub(cut)).unwrap();
        drop(f);
        let before = snapshot(&copy);
        match LadybugStore::open(&copy, &cfg()) {
            Ok(store) => {
                let receipts = assert_consistent(&store);
                // A prefix of the committed history: base commands are
                // older than the victim and were committed first.
                for i in 0..receipts.len().min(3) {
                    assert!(
                        receipts.contains_key(&format!("base-{i}")),
                        "cut {cut}: not a prefix"
                    );
                }
                outcomes.push(format!("cut {cut}: recovered {} commits", receipts.len()));
            }
            Err(e) => {
                assert_eq!(snapshot(&copy), before, "cut {cut}: refusal modified bytes");
                outcomes.push(format!("cut {cut}: refused unchanged ({e})"));
            }
        }
    }
    eprintln!("damaged WAL outcomes: {outcomes:?}");
}

#[test]
fn a_live_owner_process_excludes_other_processes() {
    let dir = tempfile::tempdir().unwrap();
    let path = new_store(dir.path());
    let marker = dir.path().join("marker");
    let mut child = spawn_child("hold", &path, &[(MARKER_ENV, marker.to_str().unwrap())]);
    wait_for(&marker, Duration::from_secs(60));
    let before = snapshot(&path);
    let err = LadybugStore::open(&path, &cfg()).unwrap_err();
    eprintln!("second-process open refused: {err}");
    assert_eq!(snapshot(&path), before, "refused open changed bytes");
    sigkill(&mut child);
    let store = LadybugStore::open(&path, &cfg()).unwrap();
    assert_consistent(&store);
}

// ---- D9: recovery-pending admission ------------------------------------------------

const PENDING_CHILD: &str = "pending_child";
const RFAULT_ENV: &str = "PIM_RECOVERY_FAULT";

/// Child for the shared recovery-pending fixture (inert in a normal run).
#[test]
fn pending_child() {
    pending::pending_child_entry();
}

/// Child for recovery-publication interruption and foreign ownership
/// (inert in a normal run).
#[test]
fn recovery_child() {
    let Ok(mode) = std::env::var(RFAULT_ENV) else {
        return;
    };
    let path = PathBuf::from(std::env::var(STORE_ENV).unwrap());
    let marker = std::env::var(MARKER_ENV).unwrap();
    if mode == "lock" {
        // Another process owning the database file (the same POSIX record
        // lock family the native engine takes on a writable open).
        use std::os::unix::io::AsRawFd;
        let f = std::fs::OpenOptions::new()
            .read(true)
            .write(true)
            .open(path.join("graph.lbug"))
            .unwrap();
        let mut fl: libc::flock = unsafe { std::mem::zeroed() };
        fl.l_type = libc::F_WRLCK as _;
        fl.l_whence = libc::SEEK_SET as _;
        assert_eq!(unsafe { libc::fcntl(f.as_raw_fd(), libc::F_SETLK, &fl) }, 0);
        std::fs::write(&marker, "locked").unwrap();
        loop {
            std::thread::sleep(Duration::from_secs(3600));
        }
    }
    use pim_ladybug::RecoveryFault as R;
    let fault = match mode.as_str() {
        "staged" => R::HangAfterStaged,
        "intent" => R::HangAfterIntent,
        "moved" => R::HangAfterOriginalsMoved,
        "renamed" => R::HangAfterRenamed,
        other => panic!("unknown recovery fault {other}"),
    };
    pim_ladybug::set_recovery_fault(Some(fault));
    let _ = LadybugStore::open(&path, &cfg());
    unreachable!("recovery fault returned");
}

fn spawn_recovery_child(mode: &str, store: &Path, marker: &Path) -> Child {
    Command::new(std::env::current_exe().unwrap())
        .args([
            "--exact",
            "recovery_child",
            "--nocapture",
            "--test-threads=1",
        ])
        .env(RFAULT_ENV, mode)
        .env(STORE_ENV, store)
        .env(MARKER_ENV, marker)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::inherit())
        .spawn()
        .unwrap()
}

/// The fixture's committed history: ACKED acknowledged keyed commands and
/// the keyed victim, all durable before the checkpoint was interrupted.
fn assert_recovered_history(store: &LadybugStore) {
    let receipts = assert_consistent(store);
    for i in 0..pending::ACKED {
        assert_eq!(
            receipts.get(&format!("ack-{i}")),
            Some(&(pending::PER as u64)),
            "acknowledged ack-{i} lost or partial"
        );
    }
    assert_eq!(
        receipts.get("victim"),
        Some(&(pending::PER as u64)),
        "durable victim commit lost or partial"
    );
    assert_eq!(
        store.export().unwrap().events().len(),
        (pending::ACKED + 1) * pending::PER
    );
}

#[test]
fn recovery_pending_store_is_recovered_in_isolation_and_published() {
    let dir = tempfile::tempdir().unwrap();
    let probe = pending::pending_copy(dir.path(), "probe", PENDING_CHILD);
    // The state is genuine: the pinned engine refuses a read-only open.
    let ro = lbug::Database::new(
        probe.join("graph.lbug"),
        lbug::SystemConfig::default().read_only(true),
    );
    let msg = match ro {
        Ok(_) => panic!("read-only open of a pending store succeeded"),
        Err(e) => e.to_string(),
    };
    assert!(msg.contains("recovery is pending"), "{msg}");

    let path = pending::pending_copy(dir.path(), "store", PENDING_CHILD);
    let store = LadybugStore::open(&path, &cfg()).unwrap();
    assert!(
        pending::recovery_leftovers(&path).is_empty(),
        "{:?}",
        pending::recovery_leftovers(&path)
    );
    assert_recovered_history(&store);
    // Receipt resolution after recovery: the victim committed; an exact
    // retry replays it (nothing executed), a different payload conflicts.
    let RequestStatus::Committed(r) = status(&store, "victim") else {
        panic!("victim must resolve to committed")
    };
    match pending::command(&store, "parent", "victim", pending::PER).unwrap() {
        RequestOutcome::Replayed(rr) => assert_eq!(rr, r),
        other => panic!("expected replay, got {other:?}"),
    }
    let e = pending::command(&store, "parent", "victim", 1).unwrap_err();
    assert_eq!(e.code(), "conflict", "{e}");
    pending::command(&store, "parent", "after", 2).unwrap();
    drop(store);
    // Restart: an ordinary admitted store again (read-only precheck works).
    let store = LadybugStore::open(&path, &cfg()).unwrap();
    assert_eq!(assert_consistent(&store).len(), pending::ACKED + 2);
    assert_eq!(
        store.envelope().unwrap().store_uuid,
        store.metadata().unwrap()["store_uuid"],
        "identity preserved"
    );
}

#[test]
fn read_export_of_a_pending_store_uses_a_private_copy_and_changes_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let path = pending::pending_copy(dir.path(), "store", PENDING_CHILD);
    let before = pending::snapshot(&path);
    let export = LadybugStore::read_export(&path, &cfg()).unwrap();
    assert_eq!(export.events().len(), (pending::ACKED + 1) * pending::PER);
    assert_eq!(
        pending::snapshot(&path),
        before,
        "export modified the store"
    );
    // The same history is what a writable recovery publishes.
    let store = LadybugStore::open(&path, &cfg()).unwrap();
    assert_eq!(store.export().unwrap().events(), export.events());
}

#[test]
fn refused_recovery_leaves_every_byte_unchanged() {
    let dir = tempfile::tempdir().unwrap();
    // (a) A damaged pending artifact: replay fails its checksum.
    let path = pending::pending_copy(dir.path(), "damaged", PENDING_CHILD);
    let victim = pending::pending_artifacts(&path)
        .into_iter()
        .map(|n| path.join(n))
        .max_by_key(|p| std::fs::metadata(p).unwrap().len())
        .unwrap();
    let mut bytes = std::fs::read(&victim).unwrap();
    let mid = bytes.len() / 2;
    for b in &mut bytes[mid..mid + 64] {
        *b ^= 0x5a;
    }
    std::fs::write(&victim, &bytes).unwrap();
    let before = pending::snapshot(&path);
    let e = LadybugStore::open(&path, &cfg()).unwrap_err();
    eprintln!("damaged pending artifact refused: {e}");
    assert_eq!(e.code(), "recovery_refused", "{e}");
    assert_eq!(pending::snapshot(&path), before, "refusal modified bytes");
    let e = LadybugStore::read_export(&path, &cfg()).unwrap_err();
    assert_eq!(e.code(), "recovery_refused", "{e}");
    assert_eq!(
        pending::snapshot(&path),
        before,
        "refused export modified bytes"
    );

    // (b) Recovered metadata disagrees with the envelope (store identity).
    let path = pending::pending_copy(dir.path(), "foreign", PENDING_CHILD);
    let env_path = path.join("pim-store.json");
    let mut env: serde_json::Value =
        serde_json::from_slice(&std::fs::read(&env_path).unwrap()).unwrap();
    env["store_uuid"] = json!("00000000-0000-4000-8000-000000000000");
    std::fs::write(&env_path, serde_json::to_vec_pretty(&env).unwrap()).unwrap();
    let before = pending::snapshot(&path);
    let e = LadybugStore::open(&path, &cfg()).unwrap_err();
    eprintln!("identity mismatch refused: {e}");
    assert_eq!(e.code(), "recovery_refused", "{e}");
    assert!(e.to_string().contains("store_uuid"), "{e}");
    assert_eq!(pending::snapshot(&path), before, "refusal modified bytes");
}

#[test]
fn recovery_is_excluded_while_another_process_owns_the_store() {
    let dir = tempfile::tempdir().unwrap();
    let path = pending::pending_copy(dir.path(), "store", PENDING_CHILD);
    let marker = dir.path().join("marker");
    let mut child = spawn_recovery_child("lock", &path, &marker);
    wait_for(&marker, Duration::from_secs(60));
    let before = pending::snapshot(&path);
    let e = LadybugStore::open(&path, &cfg()).unwrap_err();
    assert!(
        matches!(e, pim_ladybug::Error::OwnedElsewhere { .. }),
        "expected OwnedElsewhere, got {e}"
    );
    assert_eq!(e.code(), "db_busy");
    let e = LadybugStore::read_export(&path, &cfg()).unwrap_err();
    assert!(
        matches!(e, pim_ladybug::Error::OwnedElsewhere { .. }),
        "{e}"
    );
    assert_eq!(
        pending::snapshot(&path),
        before,
        "excluded recovery changed bytes"
    );
    sigkill(&mut child);
    let store = LadybugStore::open(&path, &cfg()).unwrap();
    assert_recovered_history(&store);
}

#[test]
fn interrupted_recovery_publication_is_completed_by_a_writable_open() {
    for mode in ["staged", "intent", "moved", "renamed"] {
        let dir = tempfile::tempdir().unwrap();
        let path = pending::pending_copy(dir.path(), "store", PENDING_CHILD);
        let marker = dir.path().join("marker");
        let mut child = spawn_recovery_child(mode, &path, &marker);
        wait_for(&marker, Duration::from_secs(120));
        sigkill(&mut child);
        let intent = path.join("pim-recovery.json").exists();
        assert_eq!(intent, mode != "staged", "{mode}: intent presence");
        if intent {
            // Originals are retained until publication completes.
            let staging = std::fs::read_dir(&path)
                .unwrap()
                .map(|e| e.unwrap().path())
                .find(|p| {
                    p.file_name()
                        .unwrap()
                        .to_string_lossy()
                        .starts_with(".pim-recovery-")
                })
                .expect("staging directory retained");
            if mode == "moved" || mode == "renamed" {
                let orig = staging.join("originals");
                assert!(orig.join("graph.lbug").is_file(), "{mode}: original db");
                assert!(
                    std::fs::read_dir(&orig).unwrap().count() >= 2,
                    "{mode}: original recovery artifacts retained"
                );
            }
            // Read-only admission refuses, bytes unchanged.
            let before = pending::snapshot(&path);
            let e = LadybugStore::read_export(&path, &cfg()).unwrap_err();
            assert_eq!(e.code(), "recovery_pending", "{mode}: {e}");
            assert!(matches!(
                pim_ladybug::envelope::inspect(&path),
                Err(pim_ladybug::Error::RecoveryInterrupted { .. })
            ));
            assert_eq!(
                pending::snapshot(&path),
                before,
                "{mode}: refusal changed bytes"
            );
        }
        let store = LadybugStore::open(&path, &cfg()).unwrap();
        assert!(
            pending::recovery_leftovers(&path).is_empty(),
            "{mode}: leftovers {:?}",
            pending::recovery_leftovers(&path)
        );
        assert_recovered_history(&store);
        assert!(matches!(
            pending::command(&store, "parent", "victim", pending::PER).unwrap(),
            RequestOutcome::Replayed(_)
        ));
        drop(store);
        LadybugStore::read_export(&path, &cfg()).unwrap();
        eprintln!("publication interrupted at {mode}: completed on writable open");
    }
}

// ---- unknown commit outcomes ---------------------------------------------------------

fn create_muts(tag: &str, n: usize) -> Vec<Mutation> {
    (0..n)
        .map(|i| Mutation::create("task", props(&format!("{tag}/{i}"))))
        .collect()
}

#[test]
fn before_commit_failure_and_unkeyed_lost_ack_are_honest() {
    use pim_core::Transactional;
    let dir = tempfile::tempdir().unwrap();
    let path = new_store(dir.path());
    let store = LadybugStore::open(&path, &cfg()).unwrap();

    // Before COMMIT: a genuine native failure is a rejected write, not an
    // unknown outcome, and publishes nothing.
    store.inject_fault(Some(Fault::NativeStatementAfterWrites));
    let mut s = store.session(ReplicaId::new("a")).unwrap();
    s.begin().unwrap();
    s.apply(&ns(), create_muts("before", 3)).unwrap();
    let e = s.commit_with(None).unwrap_err();
    assert!(
        !matches!(e, pim_ladybug::Error::CommitOutcomeUnknown { .. }),
        "before-commit failure reported as unknown: {e}"
    );
    drop(s);
    store.inject_fault(None);
    assert_eq!(store.export().unwrap().events().len(), 0);
    assert!(store.commits().unwrap().iter().all(|c| c.events == 0));

    // Lost acknowledgement, no request id: unknown outcome with an
    // explicit reconciliation method; never replayed automatically.
    store.inject_fault(Some(Fault::LostCommitAck));
    let mut s = store.session(ReplicaId::new("b")).unwrap();
    s.begin().unwrap();
    s.apply(&ns(), create_muts("unkeyed", 3)).unwrap();
    let e = s.commit_with(None).unwrap_err();
    store.inject_fault(None);
    let pim_ladybug::Error::CommitOutcomeUnknown { request_id, .. } = &e else {
        panic!("expected unknown outcome, got {e}")
    };
    assert_eq!(request_id, &None);
    assert_eq!(e.code(), "commit_unknown");
    let how = e.reconciliation().unwrap();
    assert!(
        how.contains("NOT retried") && how.contains("export"),
        "{how}"
    );
    assert!(e.to_string().contains(how), "{e}");
    // The reconciliation method answers it: the export shows exactly one
    // copy of the command (it committed; nothing replayed it).
    drop(s);
    drop(store);
    let store = LadybugStore::open(&path, &cfg()).unwrap();
    assert_consistent(&store);
    assert_eq!(store.export().unwrap().events().len(), 3);
}

#[test]
fn keyed_retry_after_unknown_outcomes_is_exactly_once_with_concurrent_clients() {
    let dir = tempfile::tempdir().unwrap();
    let path = new_store(dir.path());
    {
        let store = LadybugStore::open(&path, &cfg()).unwrap();
        // k1: durable commit, lost acknowledgement.
        store.inject_fault(Some(Fault::LostCommitAck));
        let e = command(&store, "a", "k1", 3).unwrap_err();
        assert!(matches!(
            &e,
            pim_ladybug::Error::CommitOutcomeUnknown { request_id: Some(id), .. } if id == "k1"
        ));
        assert!(e.reconciliation().unwrap().contains("same request id"));
        // k2: native failure before COMMIT.
        store.inject_fault(Some(Fault::NativeStatementAfterWrites));
        assert!(command(&store, "a", "k2", 4).is_err());
        store.inject_fault(None);
    }
    // Restart, then race four clients retrying each request.
    let store = LadybugStore::open(&path, &cfg()).unwrap();
    assert!(matches!(status(&store, "k1"), RequestStatus::Committed(_)));
    assert_eq!(status(&store, "k2"), RequestStatus::Unknown);
    let outcomes: Vec<(RequestOutcome, RequestOutcome)> = std::thread::scope(|sc| {
        let hs: Vec<_> = (0..4)
            .map(|i| {
                let store = &store;
                sc.spawn(move || {
                    let r = format!("c{i}");
                    (
                        command(store, &r, "k1", 3).unwrap(),
                        command(store, &r, "k2", 4).unwrap(),
                    )
                })
            })
            .collect();
        hs.into_iter().map(|h| h.join().unwrap()).collect()
    });
    let k1_exec = outcomes
        .iter()
        .filter(|o| matches!(o.0, RequestOutcome::Committed { .. }))
        .count();
    let k2_exec = outcomes
        .iter()
        .filter(|o| matches!(o.1, RequestOutcome::Committed { .. }))
        .count();
    assert_eq!(k1_exec, 0, "k1 had committed: every retry replays");
    assert_eq!(
        k2_exec, 1,
        "k2 had not committed: exactly one retry executes"
    );
    // Mismatched payload reuse is a conflict, never executed.
    let e = command(&store, "x", "k1", 2).unwrap_err();
    assert_eq!(e.code(), "conflict", "{e}");
    let receipts = assert_consistent(&store);
    assert_eq!(receipts.get("k1"), Some(&3));
    assert_eq!(receipts.get("k2"), Some(&4));
    assert_eq!(store.export().unwrap().events().len(), 7);
}
