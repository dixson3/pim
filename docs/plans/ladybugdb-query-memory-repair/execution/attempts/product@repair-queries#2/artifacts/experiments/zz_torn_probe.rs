//! Disposable diagnostic probe (repair-queries#2). Not part of the repo.
//! Repeatedly SIGKILLs a child committing in a loop (same command shape as
//! recovery_contract's repeated-kills test) and records, per kill: whether
//! LadybugStore::open succeeds, the WAL length at kill versus the WAL length
//! after the last acknowledged commit, and the child's mean command time.
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

use pim_core::model::Props;
use pim_core::{Mutation, Namespace, ReplicaId};
use pim_ladybug::{EngineConfig, LadybugStore, RequestOutcome};
use serde_json::json;

const CHILD_ENV: &str = "PIM_PROBE_CHILD";
const STORE_ENV: &str = "PIM_PROBE_STORE";
const PROGRESS_ENV: &str = "PIM_PROBE_PROGRESS";

fn cfg() -> EngineConfig {
    EngineConfig::default()
}

fn command(store: &LadybugStore, id: &str, n: usize) -> pim_ladybug::Result<RequestOutcome> {
    let mut s = store.session(ReplicaId::new("child"))?;
    s.run_request(id, &format!("digest-{id}-{n}"), |s| {
        let muts = (0..n)
            .map(|i| {
                let p: Props = serde_json::from_value(json!({"title": format!("{id}/{i}")})).unwrap();
                Mutation::create("task", p)
            })
            .collect();
        let r = s.apply(&Namespace::new("local"), muts)?;
        Ok(json!({"created": r.created}))
    })
}

fn wal_len(store: &Path) -> u64 {
    std::fs::metadata(store.join("graph.lbug.wal")).map(|m| m.len()).unwrap_or(0)
}

#[test]
fn probe_child_entry() {
    let Ok(_) = std::env::var(CHILD_ENV) else { return };
    let path = PathBuf::from(std::env::var(STORE_ENV).unwrap());
    let progress = PathBuf::from(std::env::var(PROGRESS_ENV).unwrap());
    let start: usize = std::env::var("PIM_PROBE_START").unwrap().parse().unwrap();
    let store = LadybugStore::open(&path, &cfg()).expect("child open");
    let t0 = Instant::now();
    let mut i = start;
    let mut done = 0u64;
    loop {
        let before = wal_len(&path);
        command(&store, &format!("loop-{i}"), 1 + i % 4).unwrap();
        let after = wal_len(&path);
        done += 1;
        let avg_us = t0.elapsed().as_micros() as u64 / done;
        let tmp = progress.with_extension("tmp");
        std::fs::write(&tmp, format!("{i} {after} {} {avg_us}", after as i64 - before as i64)).unwrap();
        std::fs::rename(&tmp, &progress).unwrap();
        i += 1;
    }
}

fn spawn(store: &Path, progress: &Path, start: usize) -> Child {
    Command::new(std::env::current_exe().unwrap())
        .args(["--exact", "probe_child_entry", "--nocapture", "--test-threads=1"])
        .env(CHILD_ENV, "1")
        .env(STORE_ENV, store)
        .env(PROGRESS_ENV, progress)
        .env("PIM_PROBE_START", start.to_string())
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .unwrap()
}

fn read_progress(p: &Path) -> Option<(usize, u64, i64, u64)> {
    let s = std::fs::read_to_string(p).ok()?;
    let v: Vec<&str> = s.split_whitespace().collect();
    if v.len() != 4 {
        return None;
    }
    Some((v[0].parse().ok()?, v[1].parse().ok()?, v[2].parse().ok()?, v[3].parse().ok()?))
}

#[test]
fn torn_tail_probe() {
    let Ok(secs) = std::env::var("PIM_PROBE_SECS") else { return };
    let secs: u64 = secs.parse().unwrap();
    let label = std::env::var("PIM_PROBE_LABEL").unwrap_or_default();
    let keep = PathBuf::from(std::env::var("PIM_PROBE_KEEP").unwrap());
    let dir = tempfile::tempdir().unwrap();
    let mut seed: u64 = 0x9e3779b97f4a7c15;
    let deadline = Instant::now() + Duration::from_secs(secs);
    let (mut kills, mut refused, mut kept) = (0u32, 0u32, 0u32);
    let mut store_no = 0u32;
    let mut path = dir.path().join(format!("store{store_no}"));
    drop(LadybugStore::create(&path, &cfg()).unwrap());
    let mut next = 0usize;
    let (mut avg_sum, mut avg_n) = (0u64, 0u64);
    let mut commit_bytes: Vec<i64> = Vec::new();
    while Instant::now() < deadline {
        let progress = dir.path().join(format!("progress{store_no}-{kills}"));
        let mut child = spawn(&path, &progress, next);
        let t = Instant::now();
        while read_progress(&progress).is_none() {
            assert!(t.elapsed() < Duration::from_secs(30), "no progress");
            std::thread::sleep(Duration::from_millis(1));
        }
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        std::thread::sleep(Duration::from_millis(20 + seed % 200));
        unsafe {
            libc::kill(child.id() as i32, libc::SIGKILL);
        }
        let _ = child.wait();
        kills += 1;
        let (acked, wal_acked, last_bytes, avg_us) = read_progress(&progress).unwrap();
        avg_sum += avg_us;
        avg_n += 1;
        commit_bytes.push(last_bytes);
        let wal_now = wal_len(&path);
        let delta = wal_now as i64 - wal_acked as i64;
        match LadybugStore::open(&path, &cfg()) {
            Ok(store) => {
                println!(
                    "PROBE {label} kill={kills} ok acked={acked} wal_acked={wal_acked} wal_now={wal_now} delta={delta} last_commit_bytes={last_bytes} avg_cmd_us={avg_us}"
                );
                drop(store);
                next = acked + 2;
            }
            Err(e) => {
                refused += 1;
                println!(
                    "PROBE {label} kill={kills} REFUSED acked={acked} wal_acked={wal_acked} wal_now={wal_now} delta={delta} delta_mod_4096={} last_commit_bytes={last_bytes} avg_cmd_us={avg_us} err={e}",
                    delta.rem_euclid(4096)
                );
                if kept < 3 {
                    let dst = keep.join(format!("{label}-refused-{kills}"));
                    let _ = std::fs::create_dir_all(&dst);
                    for f in std::fs::read_dir(&path).unwrap().flatten() {
                        if f.path().is_file() {
                            let _ = std::fs::copy(f.path(), dst.join(f.file_name()));
                        }
                    }
                    kept += 1;
                }
                store_no += 1;
                path = dir.path().join(format!("store{store_no}"));
                drop(LadybugStore::create(&path, &cfg()).unwrap());
                next = 0;
            }
        }
    }
    commit_bytes.sort();
    let med = commit_bytes.get(commit_bytes.len() / 2).copied().unwrap_or(0);
    let max = commit_bytes.last().copied().unwrap_or(0);
    println!(
        "PROBE-SUMMARY {label} kills={kills} refused={refused} mean_avg_cmd_us={} median_last_commit_wal_bytes={med} max_last_commit_wal_bytes={max}",
        avg_sum / avg_n.max(1)
    );
}

/// Kill exactly when the WAL has grown by a whole multiple of 4096 bytes past
/// the last acknowledged length (an in-flight commit's full buffer pages are
/// on disk, its final partial page not yet), then reopen strictly.
#[test]
fn torn_window_probe() {
    let Ok(secs) = std::env::var("PIM_WINDOW_SECS") else { return };
    let secs: u64 = secs.parse().unwrap();
    let label = std::env::var("PIM_PROBE_LABEL").unwrap_or_default();
    let dir = tempfile::tempdir().unwrap();
    let deadline = Instant::now() + Duration::from_secs(secs);
    let (mut attempts, mut caught, mut refused, mut opened, mut missed) = (0u32, 0u32, 0u32, 0u32, 0u32);
    let mut store_no = 0u32;
    while Instant::now() < deadline {
        let path = dir.path().join(format!("s{store_no}"));
        store_no += 1;
        drop(LadybugStore::create(&path, &cfg()).unwrap());
        let progress = dir.path().join(format!("p{store_no}"));
        let mut child = spawn(&path, &progress, 0);
        attempts += 1;
        let t = Instant::now();
        let mut hit: Option<(usize, u64, u64)> = None;
        while t.elapsed() < Duration::from_secs(8) {
            let Some((acked, wal_acked, _, _)) = read_progress(&progress) else { continue };
            let w = wal_len(&path);
            if w > wal_acked && (w - wal_acked) % 4096 == 0 {
                unsafe { libc::kill(child.id() as i32, libc::SIGKILL); }
                hit = Some((acked, wal_acked, w));
                break;
            }
        }
        if hit.is_none() {
            unsafe { libc::kill(child.id() as i32, libc::SIGKILL); }
        }
        let _ = child.wait();
        let Some((acked, wal_acked, w_seen)) = hit else { missed += 1; continue };
        let (acked2, _, _, _) = read_progress(&progress).unwrap();
        let w_now = wal_len(&path);
        if acked2 != acked || w_now != w_seen {
            missed += 1; // commit completed between observation and kill
            continue;
        }
        caught += 1;
        match LadybugStore::open(&path, &cfg()) {
            Ok(_) => { opened += 1; println!("WINDOW {label} ok acked={acked} wal_acked={wal_acked} wal={w_now}"); }
            Err(e) => { refused += 1; if refused <= 3 { println!("WINDOW {label} REFUSED acked={acked} wal_acked={wal_acked} wal={w_now} delta={} err={e}", w_now - wal_acked); } }
        }
    }
    println!("WINDOW-SUMMARY {label} attempts={attempts} caught_torn_state={caught} refused={refused} opened={opened} missed={missed}");
}

fn copy_store(src: &Path, dst: &Path, wal_len_to: Option<u64>) {
    std::fs::create_dir_all(dst).unwrap();
    for f in std::fs::read_dir(src).unwrap().flatten() {
        if f.path().is_file() { std::fs::copy(f.path(), dst.join(f.file_name())).unwrap(); }
    }
    if let Some(n) = wal_len_to {
        let w = std::fs::OpenOptions::new().write(true).open(dst.join("graph.lbug.wal")).unwrap();
        w.set_len(n).unwrap();
        w.sync_all().unwrap();
    }
}

fn loops_in(path: &Path) -> std::result::Result<usize, String> {
    let store = LadybugStore::open(path, &cfg()).map_err(|e| e.to_string())?;
    let v = store.verify().map_err(|e| e.to_string())?;
    assert!(v.mismatched.is_empty());
    Ok(store.commits().map_err(|e| e.to_string())?.len())
}

#[test]
fn synthetic_torn_tail() {
    let Ok(label) = std::env::var("PIM_SYNTH") else { return };
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("s");
    drop(LadybugStore::create(&path, &cfg()).unwrap());
    let store = LadybugStore::open(&path, &cfg()).unwrap();
    for i in 0..5 { command(&store, &format!("loop-{i}"), 1 + i % 4).unwrap(); }
    let lk = wal_len(&path);
    // commit k+1: large enough to span more than one 4 KiB WAL page
    command(&store, "loop-5", 12).unwrap();
    let lk1 = wal_len(&path);
    let snap = dir.path().join("snap");
    copy_store(&path, &snap, None); // synced post-commit state, store still open (as at a kill)
    let base_commits = loops_in(&{ let p = dir.path().join("intact"); copy_store(&snap, &p, None); p });
    let trunc_k = loops_in(&{ let p = dir.path().join("at-k"); copy_store(&snap, &p, Some(lk)); p });
    let torn = loops_in(&{ let p = dir.path().join("torn"); copy_store(&snap, &p, Some(lk + 4096)); p });
    println!("SYNTH {label} L_k={lk} L_k1={lk1} commit_k1_bytes={} intact={base_commits:?} truncated_to_L_k={trunc_k:?} torn_L_k_plus_4096={torn:?}", lk1 - lk);
    drop(store);
}
