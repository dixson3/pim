//! Measurement harness for plan `ladybugdb-journal-authority`, node
//! `performance-retirement`. Not shipped (`pim-regression` is
//! `publish = false`); it drives the product crates unmodified.
//!
//! Every workload runs against **journal-authority** stores: the Git
//! command journal is published (with its durability barriers) before the
//! Ladybug graph is materialized, so journal objects, refs, indexes and
//! synchronization cost are inside every measured interval and every disk
//! figure. The fixture is the frozen 10k/20k command history
//! (`pim_regression::authority_fixture`, digest checked at start).
//!
//! ```text
//! pim-authority-measure build  <dir> <issue.toml>            one cold command-built journal store
//! pim-authority-measure reads  <dir> <issue.toml>            native point / core readiness / startup on a built store
//! pim-authority-measure owner  <dir> <issue.toml> <pim-owner> <rt> <st>   owner point / readiness / startup
//! pim-authority-measure limits <dir>                         command_too_large rejection leaves authority unchanged
//! ```
//!
//! Output: one JSON object on stdout. Exit 0 when the mode completed, 3 on
//! a captured fault (never a partial success).
//! Author: James Dixson. MIT.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use pim_core::appspec::readiness::{GateRule, ReadinessQuery};
use pim_core::{AppSpec, GraphRead, Mutation, Namespace, NodeId, Op, Props, ReplicaId};
use pim_ladybug::{EngineConfig, LadybugStore};
use pim_regression::authority_fixture::{self as fx, Cmd, Shape};
use serde_json::{Value, json};

fn ms(d: Duration) -> f64 {
    d.as_secs_f64() * 1000.0
}

fn ns() -> Namespace {
    Namespace::new(fx::NS)
}

/// The product default engine. `MEASURE_CHECKPOINT_THRESHOLD_BYTES` is a
/// diagnostic-only override (never used for `metrics.json`); the buffer
/// pool is never overridden.
fn engine() -> EngineConfig {
    let mut c = EngineConfig::default();
    if let Some(t) = std::env::var("MEASURE_CHECKPOINT_THRESHOLD_BYTES")
        .ok()
        .and_then(|v| v.parse().ok())
    {
        c.checkpoint_threshold_bytes = t;
    }
    c
}

/// Nearest-rank percentile of `v` (sorted copy). `None` when empty.
fn pct(v: &[f64], p: f64) -> Option<f64> {
    if v.is_empty() {
        return None;
    }
    let mut s = v.to_vec();
    s.sort_by(|a, b| a.partial_cmp(b).expect("finite"));
    let rank = ((p * s.len() as f64).ceil() as usize).clamp(1, s.len());
    Some(s[rank - 1])
}

fn stats(v: &[f64]) -> Value {
    json!({"n": v.len(), "min": pct(v, 0.0), "p50": pct(v, 0.5), "p95": pct(v, 0.95),
           "p99": if v.len() >= 100 { pct(v, 0.99) } else { None },
           "max": pct(v, 1.0)})
}

/// Total bytes of every regular file under `dir` (journal, native, locks).
fn tree_bytes(dir: &Path) -> u64 {
    let mut total = 0;
    let Ok(rd) = std::fs::read_dir(dir) else {
        return 0;
    };
    for e in rd.flatten() {
        let Ok(md) = e.path().symlink_metadata() else {
            continue;
        };
        if md.is_dir() {
            total += tree_bytes(&e.path());
        } else if md.is_file() {
            total += md.len();
        }
    }
    total
}

/// Bytes of native WAL files (`*.wal`) anywhere under `dir`.
fn wal_bytes(dir: &Path) -> u64 {
    let mut total = 0;
    let Ok(rd) = std::fs::read_dir(dir) else {
        return 0;
    };
    for e in rd.flatten() {
        let p = e.path();
        let Ok(md) = p.symlink_metadata() else {
            continue;
        };
        if md.is_dir() {
            total += wal_bytes(&p);
        } else if md.is_file() && p.extension().is_some_and(|x| x == "wal") {
            total += md.len();
        }
    }
    total
}

fn check_fixture(cmds: &[Cmd]) -> String {
    let (sha, _) = fx::plan_digest(cmds);
    assert_eq!(sha, fx::FROZEN_PLAN_SHA256, "fixture drifted");
    sha
}

fn query(spec: &AppSpec, display: bool) -> ReadinessQuery {
    ReadinessQuery {
        spec: spec.clone(),
        ns: ns(),
        gate: GateRule::ResolvedOrSatisfiedAt { now_ms: 1 },
        display,
        title_props: vec!["title".into()],
    }
}

/// Run one planned command through `apply` (implicit command). The
/// `pim-ladybug-bench` edge-conflict rule: a batch rejected with a
/// semantic Conflict is retried one edge at a time; per-edge conflicts are
/// counted. Any other error is returned.
/// A session that can run one implicit command.
trait Apply {
    fn apply_cmd(
        &mut self,
        ns: &Namespace,
        muts: Vec<Mutation>,
    ) -> pim_core::Result<pim_core::ApplyReport>;
}

impl Apply for pim_ladybug::Session<'_> {
    fn apply_cmd(
        &mut self,
        ns: &Namespace,
        muts: Vec<Mutation>,
    ) -> pim_core::Result<pim_core::ApplyReport> {
        pim_ladybug::Session::apply(self, ns, muts)
    }
}

impl Apply for pim_owner::RemoteSession {
    fn apply_cmd(
        &mut self,
        ns: &Namespace,
        muts: Vec<Mutation>,
    ) -> pim_core::Result<pim_core::ApplyReport> {
        pim_owner::RemoteSession::apply(self, ns, muts)
    }
}

fn run_cmd<T: Apply>(
    s: &mut T,
    c: &Cmd,
    ids: &mut Vec<NodeId>,
    conflicts: &mut usize,
) -> pim_core::Result<()> {
    let muts = fx::mutations(c, ids);
    match (c, s.apply_cmd(&ns(), muts)) {
        (_, Ok(r)) => {
            if let Cmd::Create(_) = c {
                ids.extend(r.created);
            }
            Ok(())
        }
        (Cmd::Edges(v), Err(pim_core::Error::Conflict(_))) => {
            for (a, b, t) in v {
                match s.apply_cmd(
                    &ns(),
                    vec![Mutation::edge_add(ids[*a], ids[*b], *t, Props::new())],
                ) {
                    Ok(_) => {}
                    Err(pim_core::Error::Conflict(_)) => *conflicts += 1,
                    Err(e) => return Err(e),
                }
            }
            Ok(())
        }
        (_, Err(e)) => Err(e),
    }
}

fn build(dir: &Path, issue: &str) -> (Value, bool) {
    let cmds = fx::plan(&Shape::new(10_000, 500));
    let sha = check_fixture(&cmds);
    let cfg = engine();
    let t0 = Instant::now();
    let store = LadybugStore::create_journal(dir, &cfg).expect("create journal store");
    assert!(store.is_journal_authority());
    let empty_bytes = tree_bytes(dir);
    let mut s = store
        .session(ReplicaId::new("bench-writer"))
        .expect("session");
    s.set_appspec(Some(AppSpec::load(issue).expect("issue spec")));
    let mut ids = Vec::new();
    let mut lat = Vec::with_capacity(cmds.len());
    let mut label_lat = Vec::new();
    let mut ckpt = Vec::new();
    let (mut wal_max, mut conflicts) = (0u64, 0usize);
    let mut fault = None;
    for (k, c) in cmds.iter().enumerate() {
        let w0 = wal_bytes(dir);
        let tb = Instant::now();
        let r = run_cmd(&mut s, c, &mut ids, &mut conflicts);
        let d = ms(tb.elapsed());
        let w1 = wal_bytes(dir);
        wal_max = wal_max.max(w1);
        if let Err(e) = r {
            fault =
                Some(json!({"command_index": k, "phase": c.phase(), "error": format!("{e:?}")}));
            break;
        }
        // A WAL that shrank across the command was checkpointed inside it:
        // the whole acknowledged command latency is an upper bound on that
        // automatic checkpoint.
        if w1 < w0 {
            ckpt.push(d);
        }
        lat.push(d);
        if let Cmd::Labels(_) = c {
            label_lat.push(d);
        }
    }
    let build_ms = ms(t0.elapsed());
    let wal_before_final = wal_bytes(dir);
    let tc = Instant::now();
    let final_ckpt = store.checkpoint();
    let final_ckpt_ms = ms(tc.elapsed());
    drop(s);
    let head = store.journal_head().ok().map(|h| h.sequence);
    let applied = store.applied_head().ok().map(|h| h.sequence);
    drop(store);
    let final_bytes = tree_bytes(dir);
    let failed = fault.is_some() || final_ckpt.is_err() || head != applied;
    let all_ckpt = {
        let mut v = ckpt.clone();
        v.push(final_ckpt_ms);
        v
    };
    (
        json!({
            "mode": "build", "authority": "git-command-journal", "plan_sha256": sha,
            "commands_planned": cmds.len(), "commands_applied": lat.len(),
            "edges_rejected_conflict": conflicts,
            "build_ms": build_ms,
            "command_ms": stats(&lat), "command_ms_all": lat,
            "label_command_ms": stats(&label_lat),
            "auto_checkpoint_command_ms": stats(&ckpt),
            "wal_bytes_before_final_checkpoint": wal_before_final,
            "final_checkpoint_ms": final_ckpt_ms,
            "final_checkpoint_error": final_ckpt.err().map(|e| format!("{e:?}")),
            "checkpoint_completion_ms_max": all_ckpt.iter().copied().fold(0.0, f64::max),
            "wal_max_bytes": wal_max,
            "empty_store_bytes": empty_bytes, "final_store_bytes": final_bytes,
            "disk_growth_bytes": final_bytes.saturating_sub(empty_bytes),
            "journal_head": head, "applied_head": applied,
            "fault": fault,
        }),
        failed,
    )
}

/// Evenly strided visible ids of the built store (in id order).
fn strided_ids(s: &pim_ladybug::Session<'_>, n: usize) -> Vec<NodeId> {
    let mut all = Vec::new();
    let mut after = None;
    loop {
        let page = s
            .scan_nodes(Some(&ns()), after.as_ref(), 1000)
            .expect("scan");
        if page.is_empty() {
            break;
        }
        after = page.last().map(|x| x.id);
        all.extend(page.into_iter().map(|x| x.id));
    }
    assert!(all.len() >= n, "store has {} visible nodes", all.len());
    (0..n).map(|i| all[i * all.len() / n]).collect()
}

fn reads(dir: &Path, issue: &str) -> (Value, bool) {
    let cfg = engine();
    let spec = AppSpec::load(issue).expect("issue spec");
    // Startup: 20 cold opens of the journal store (journal validation +
    // native open + applied-head check) to first successful read.
    let mut startup = Vec::new();
    for _ in 0..20 {
        let t = Instant::now();
        let st = LadybugStore::open_journal(dir, &cfg).expect("open");
        let s = st.session(ReplicaId::new("r")).expect("session");
        let _ = s.scan_nodes(Some(&ns()), None, 1).expect("first read");
        startup.push(ms(t.elapsed()));
    }
    let store = Arc::new(LadybugStore::open_journal(dir, &cfg).expect("open"));
    let s = store.session(ReplicaId::new("r")).expect("session");
    let ids = strided_ids(&s, 100);
    let tc = Instant::now();
    s.node(&ids[0]).expect("cold").expect("present");
    let cold = ms(tc.elapsed());
    for id in ids.iter().take(10) {
        s.node(id).expect("warmup");
    }
    let mut point = Vec::new();
    for id in &ids {
        let t = Instant::now();
        let n = s.node(id).expect("point read");
        point.push(ms(t.elapsed()));
        assert!(n.is_some(), "point read lost {id}");
    }
    // Core readiness: 2 warmup + 20 samples; in 10 samples a concurrent
    // writer commits real commands to the same store.
    for _ in 0..2 {
        s.readiness_view(&query(&spec, true))
            .expect("warm readiness");
    }
    let stop = Arc::new(AtomicBool::new(false));
    let mut ready = Vec::new();
    let mut writer_commits = 0u64;
    let reference = s.readiness_view(&query(&spec, true)).expect("ref");
    for i in 0..20 {
        let concurrent = i % 2 == 1;
        let handle = concurrent.then(|| {
            let st = Arc::clone(&store);
            let stop = Arc::clone(&stop);
            let issue = issue.to_string();
            std::thread::spawn(move || {
                let mut w = st.session(ReplicaId::new("concurrent-writer")).expect("w");
                w.set_appspec(Some(AppSpec::load(&issue).expect("spec")));
                let other = Namespace::new("concurrent");
                let mut n = 0u64;
                while !stop.load(Ordering::Relaxed) {
                    let mut p = Props::new();
                    p.insert("title".into(), json!(format!("w{n}")));
                    w.apply(&other, vec![Mutation::create("task", p)])
                        .expect("writer commit");
                    n += 1;
                }
                n
            })
        });
        if concurrent {
            std::thread::sleep(Duration::from_millis(5));
        }
        let t = Instant::now();
        let v = s.readiness_view(&query(&spec, true)).expect("readiness");
        ready.push(ms(t.elapsed()));
        stop.store(true, Ordering::Relaxed);
        if let Some(h) = handle {
            writer_commits += h.join().expect("writer");
        }
        stop.store(false, Ordering::Relaxed);
        assert_eq!(
            v, reference,
            "readiness changed under a writer in another namespace"
        );
    }
    let _ = Op::Close { reason: None };
    (
        json!({"mode": "reads", "startup_ms": stats(&startup),
               "native_point_cold_ms": cold, "native_point_ms": stats(&point),
               "core_readiness_ms": stats(&ready), "concurrent_writer_commits": writer_commits,
               "readiness_nodes": reference.report.nodes.len()}),
        false,
    )
}

fn limits(dir: &Path) -> (Value, bool) {
    use pim_core::authority::{CommandOutcome, MAX_COMMAND_MUTATIONS, RejectReason};
    let cfg = engine();
    let store = LadybugStore::create_journal(dir, &cfg).expect("create");
    let mut s = store.session(ReplicaId::new("w")).expect("session");
    let mk = |n: usize| -> Vec<Mutation> {
        (0..n)
            .map(|i| {
                let mut p = Props::new();
                p.insert("title".into(), json!(format!("t{i}")));
                Mutation::create("task", p)
            })
            .collect()
    };
    s.apply(&ns(), mk(MAX_COMMAND_MUTATIONS))
        .expect("at-limit command");
    let head0 = store.journal_head().expect("head");
    let applied0 = store.applied_head().expect("applied");
    let events0 = store.native_events().expect("events").len();
    let clock0 = s.clock().expect("clock");
    let err = s
        .apply(&ns(), mk(MAX_COMMAND_MUTATIONS + 1))
        .expect_err("over-limit command");
    let typed = matches!(err.command_outcome(),
        Some(CommandOutcome::Rejected { rejection }) if rejection.reason == RejectReason::CommandTooLarge);
    let unchanged = store.journal_head().expect("head") == head0
        && store.applied_head().expect("applied") == applied0
        && store.native_events().expect("events").len() == events0
        && s.clock().expect("clock") == clock0;
    let ok = typed && unchanged && err.code() == "command_too_large";
    (
        json!({"mode": "limits", "code": err.code(), "typed_rejection": typed,
               "authority_unchanged": unchanged, "at_limit_mutations": MAX_COMMAND_MUTATIONS}),
        !ok,
    )
}

fn main() {
    let a: Vec<String> = std::env::args().collect();
    let (out, failed) = match a.get(1).map(String::as_str) {
        Some("build") if a.len() == 4 => build(Path::new(&a[2]), &a[3]),
        Some("reads") if a.len() == 4 => reads(Path::new(&a[2]), &a[3]),
        Some("limits") if a.len() == 3 => limits(&PathBuf::from(&a[2])),
        _ => {
            eprintln!("usage: see the module documentation");
            std::process::exit(2);
        }
    };
    println!("{out}");
    std::process::exit(if failed { 3 } else { 0 });
}
