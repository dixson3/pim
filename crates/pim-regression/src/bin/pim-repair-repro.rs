//! Diagnostic reproduction harness for plan `ladybugdb-query-memory-repair`,
//! node `capture-reproduce`. Not shipped (`pim-regression` is `publish =
//! false`); it consumes the product crates unmodified and observes them.
//!
//! The command history is the `pim-ladybug-bench` generator with its
//! constants expressed as a function of the node count `N` (edges = 2N:
//! blocks 0.8N, parent-child 0.2N, waits-for 0.1N, soft 0.9N; create and
//! edge batches of 100; label commands of `L` mutations; close commands of
//! 200 ids with every fifth closed). At `N = 10000, L = 500` the constants,
//! seed and code path equal the original failing 10k/20k history.
//!
//! ```text
//! pim-repair-repro plan   <N> <L>                           canonical command plan + sha256 (no store)
//! pim-repair-repro build  <dir> <issue.toml> <N> <L>        command-built store; faults are captured, not panics
//! pim-repair-repro import <src-dir|h.jsonl> <dst>           imported store: original events, one native txn
//! pim-repair-repro export <dir> <out.jsonl>                 freeze a store's original events as JSON Lines
//! pim-repair-repro layout <dir>                             physical layout: files, bytes, sha256
//! ```
//!
//! `BENCH_BUFFER_POOL_BYTES` overrides only the native buffer pool, as in
//! `pim-ladybug-bench`. Output is one JSON object on stdout; the exit code
//! is 0 when the mode completed and 3 when a captured fault stopped `build`.
//! Author: James Dixson. MIT.

use std::path::Path;
use std::time::{Duration, Instant};

use pim_core::{AppSpec, Iota, Mutation, Namespace, NodeId, Op, Props, ReplicaId};
use pim_ladybug::{EngineConfig, LadybugStore};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

const SEED: u64 = 0x005E_ED0B_2026;
const BATCH: usize = 100;
const CLOSE_BATCH: usize = 200;
const NS: &str = "bench";

struct Rng(u64);
impl Rng {
    fn next(&mut self) -> u64 {
        let mut x = self.0;
        x ^= x >> 12;
        x ^= x << 25;
        x ^= x >> 27;
        self.0 = x;
        x.wrapping_mul(0x2545_F491_4F6C_DD1D)
    }
    fn below(&mut self, n: usize) -> usize {
        (self.next() % n as u64) as usize
    }
}

fn kind_of(i: usize) -> &'static str {
    match i % 100 {
        0 => "gate",
        1..=9 => "epic",
        _ => "task",
    }
}

fn ms(d: Duration) -> f64 {
    d.as_secs_f64() * 1000.0
}

fn ns() -> Namespace {
    Namespace::new(NS)
}

fn engine() -> EngineConfig {
    let mut c = EngineConfig::default();
    if let Some(b) = std::env::var("BENCH_BUFFER_POOL_BYTES")
        .ok()
        .and_then(|v| v.parse().ok())
    {
        c.buffer_pool_bytes = b;
    }
    c
}

struct Shape {
    nodes: usize,
    blocks: usize,
    parent_child: usize,
    waits_for: usize,
    soft: usize,
    label_batch: usize,
}

impl Shape {
    fn new(nodes: usize, label_batch: usize) -> Shape {
        assert!(
            nodes >= 1_000 && nodes.is_multiple_of(1_000),
            "N must be a positive multiple of 1000"
        );
        assert!(
            label_batch >= 1 && nodes.is_multiple_of(label_batch),
            "L must divide N"
        );
        Shape {
            nodes,
            blocks: nodes * 8 / 10,
            parent_child: nodes * 2 / 10,
            waits_for: nodes / 10,
            soft: nodes * 9 / 10,
            label_batch,
        }
    }
    fn json(&self) -> Value {
        json!({"seed": format!("{SEED:#x}"), "nodes": self.nodes, "blocks": self.blocks,
               "parent_child": self.parent_child, "waits_for": self.waits_for, "soft": self.soft,
               "edges_planned": self.blocks + self.parent_child + self.waits_for + self.soft,
               "create_batch": BATCH, "edge_batch": BATCH, "label_batch": self.label_batch,
               "close_batch": CLOSE_BATCH, "namespace": NS})
    }
}

/// `pim-ladybug-bench::plan_edges` with its constants taken from `Shape`.
fn plan_edges(sh: &Shape, rng: &mut Rng) -> Vec<(usize, usize, &'static str)> {
    let n = sh.nodes;
    let mut edges: Vec<(usize, usize, &str)> = Vec::new();
    let mut seen = std::collections::BTreeSet::new();
    let mut push = |edges: &mut Vec<_>, a: usize, b: usize, ty: &'static str| {
        if a != b && seen.insert((a, b, ty)) {
            edges.push((a, b, ty));
            true
        } else {
            false
        }
    };
    let epics: Vec<usize> = (0..n).filter(|i| kind_of(*i) == "epic").collect();
    let tasks: Vec<usize> = (0..n).filter(|i| kind_of(*i) == "task").collect();
    while edges.len() < sh.blocks {
        let a = 1 + rng.below(n - 1);
        let b = a - 1 - rng.below(a.min(50));
        push(&mut edges, a, b, "blocks");
    }
    let mut pc = 0;
    while pc < sh.parent_child {
        let a = tasks[rng.below(tasks.len())];
        let b = epics[rng.below(epics.len())];
        if push(&mut edges, a, b, "parent-child") {
            pc += 1;
        }
    }
    let mut wf = 0;
    while wf < sh.waits_for {
        let ai = 1 + rng.below(tasks.len() - 1);
        let bi = ai - 1 - rng.below(ai.min(50));
        if push(&mut edges, tasks[ai], tasks[bi], "waits-for") {
            wf += 1;
        }
    }
    let mut soft = 0;
    while soft < sh.soft {
        let a = rng.below(n);
        let b = rng.below(n);
        let ty = if rng.below(2) == 0 {
            "related"
        } else {
            "discovered-from"
        };
        if push(&mut edges, a, b, ty) {
            soft += 1;
        }
    }
    edges
}

/// One planned command, expressed by creation index (engine independent).
#[derive(Clone)]
enum Cmd {
    Create(Vec<usize>),
    Edges(Vec<(usize, usize, &'static str)>),
    Labels(Vec<usize>),
    Closes(Vec<usize>),
}

impl Cmd {
    fn phase(&self) -> &'static str {
        match self {
            Cmd::Create(_) => "create_nodes",
            Cmd::Edges(_) => "add_edges",
            Cmd::Labels(_) => "labels",
            Cmd::Closes(_) => "closes",
        }
    }
    fn canonical(&self) -> String {
        match self {
            Cmd::Create(v) => format!(
                "create:{}",
                v.iter()
                    .map(|i| format!("{}/{}", i, kind_of(*i)))
                    .collect::<Vec<_>>()
                    .join(",")
            ),
            Cmd::Edges(v) => format!(
                "edges:{}",
                v.iter()
                    .map(|(a, b, t)| format!("{a}>{b}:{t}"))
                    .collect::<Vec<_>>()
                    .join(",")
            ),
            Cmd::Labels(v) => format!(
                "labels:{}",
                v.iter()
                    .map(|i| format!("{}+p{}", i, i % 5))
                    .collect::<Vec<_>>()
                    .join(",")
            ),
            Cmd::Closes(v) => format!(
                "closes:{}",
                v.iter()
                    .map(|i| i.to_string())
                    .collect::<Vec<_>>()
                    .join(",")
            ),
        }
    }
}

fn plan(sh: &Shape) -> Vec<Cmd> {
    let mut rng = Rng(SEED);
    let mut cmds = Vec::new();
    for start in (0..sh.nodes).step_by(BATCH) {
        cmds.push(Cmd::Create((start..start + BATCH).collect()));
    }
    for chunk in plan_edges(sh, &mut rng).chunks(BATCH) {
        cmds.push(Cmd::Edges(chunk.to_vec()));
    }
    for start in (0..sh.nodes).step_by(sh.label_batch) {
        cmds.push(Cmd::Labels((start..start + sh.label_batch).collect()));
    }
    for start in (0..sh.nodes).step_by(CLOSE_BATCH) {
        cmds.push(Cmd::Closes(
            (start..start + CLOSE_BATCH)
                .filter(|i| i % 5 == 0)
                .collect(),
        ));
    }
    cmds
}

fn plan_digest(cmds: &[Cmd]) -> (String, Value) {
    let mut h = Sha256::new();
    let mut counts = std::collections::BTreeMap::<&str, (usize, usize)>::new();
    for c in cmds {
        h.update(c.canonical().as_bytes());
        h.update(b"\n");
        let n = match c {
            Cmd::Create(v) | Cmd::Labels(v) | Cmd::Closes(v) => v.len(),
            Cmd::Edges(v) => v.len(),
        };
        let e = counts.entry(c.phase()).or_default();
        e.0 += 1;
        e.1 += n;
    }
    let counts: Value = counts
        .into_iter()
        .map(|(k, (c, m))| (k.to_string(), json!({"commands": c, "mutations": m})))
        .collect::<serde_json::Map<_, _>>()
        .into();
    (hex::encode(h.finalize()), counts)
}

fn mutations(c: &Cmd, ids: &[NodeId]) -> Vec<Mutation> {
    match c {
        Cmd::Create(v) => v
            .iter()
            .map(|&i| {
                let mut p = Props::new();
                p.insert("title".into(), json!(format!("item {i} \"quoted\" λ")));
                p.insert("idx".into(), json!(i));
                p.insert("weight".into(), json!((i as f64) * 0.5));
                Mutation::create(kind_of(i), p).by("bench")
            })
            .collect(),
        Cmd::Edges(v) => v
            .iter()
            .map(|(a, b, t)| Mutation::edge_add(ids[*a], ids[*b], *t, Props::new()))
            .collect(),
        Cmd::Labels(v) => v
            .iter()
            .map(|&i| {
                Mutation::on(
                    ids[i],
                    Op::LabelAdd {
                        label: format!("p{}", i % 5),
                    },
                )
            })
            .collect(),
        Cmd::Closes(v) => v
            .iter()
            .map(|&i| {
                Mutation::on(
                    ids[i],
                    Op::Close {
                        reason: Some("bench".into()),
                    },
                )
            })
            .collect(),
    }
}

fn file_sha(p: &Path) -> String {
    let mut h = Sha256::new();
    let mut f = std::fs::File::open(p).expect("open file");
    std::io::copy(&mut f, &mut h).expect("hash file");
    hex::encode(h.finalize())
}

fn layout(dir: &Path) -> Value {
    fn walk(root: &Path, p: &Path, out: &mut Vec<Value>) {
        let mut ents: Vec<_> = std::fs::read_dir(p)
            .map(|r| r.flatten().collect())
            .unwrap_or_default();
        ents.sort_by_key(|e| e.file_name());
        for e in ents {
            let path = e.path();
            let rel = path
                .strip_prefix(root)
                .unwrap()
                .to_string_lossy()
                .to_string();
            let Ok(m) = std::fs::symlink_metadata(&path) else {
                continue;
            };
            if m.is_dir() {
                walk(root, &path, out);
            } else {
                out.push(json!({"path": rel, "bytes": m.len(), "sha256": file_sha(&path)}));
            }
        }
    }
    let mut files = Vec::new();
    walk(dir, dir, &mut files);
    let total: u64 = files.iter().map(|f| f["bytes"].as_u64().unwrap()).sum();
    json!({"files": files, "total_bytes": total})
}

fn wal_bytes(dir: &Path) -> u64 {
    // Matches any `*.wal` under the store directory (envelope: graph.lbug.wal).
    fn walk(p: &Path) -> u64 {
        std::fs::read_dir(p)
            .map(|r| {
                r.flatten()
                    .map(|e| {
                        let path = e.path();
                        if path.is_dir() {
                            walk(&path)
                        } else if path.extension().is_some_and(|x| x == "wal") {
                            std::fs::metadata(&path).map(|m| m.len()).unwrap_or(0)
                        } else {
                            0
                        }
                    })
                    .sum()
            })
            .unwrap_or(0)
    }
    walk(dir)
}

/// Content digest of an export: sha256 over each original event's JSON in
/// export order. Equal for a store and its import; independent of layout.
fn content_digest(events: &[Iota]) -> String {
    let mut h = Sha256::new();
    for e in events {
        h.update(serde_json::to_vec(e).expect("serialize iota"));
        h.update(b"\n");
    }
    hex::encode(h.finalize())
}

fn build(dir: &str, issue: &str, sh: &Shape) -> (Value, bool) {
    let cmds = plan(sh);
    let (plan_sha, counts) = plan_digest(&cmds);
    let cfg = engine();
    let dirp = Path::new(dir);
    let t0 = Instant::now();
    let store = LadybugStore::create(dir, &cfg).expect("create new LadybugDB store");
    let mut s = store
        .session(ReplicaId::new("bench-writer"))
        .expect("session");
    s.set_appspec(Some(AppSpec::load(issue).expect("load issue app spec")));
    let ns = ns();
    let mut ids: Vec<NodeId> = Vec::with_capacity(sh.nodes);
    let mut phases = serde_json::Map::new();
    let mut cur_phase = "";
    let mut phase_t = Instant::now();
    let mut lat: Vec<f64> = Vec::new();
    let mut fault = None;
    let mut done = 0usize;
    let mut rejected_batches = 0usize;
    let mut rejected_edges = 0usize;
    let flush = |phases: &mut serde_json::Map<String, Value>,
                 name: &str,
                 t: Instant,
                 lat: &mut Vec<f64>,
                 wal: u64| {
        if name.is_empty() {
            return;
        }
        let mut v = lat.clone();
        v.sort_by(|a, b| a.partial_cmp(b).unwrap());
        let pct = |p: f64| v[((v.len() as f64 - 1.0) * p).round() as usize];
        phases.insert(
            name.into(),
            json!({"ms": ms(t.elapsed()), "commands": v.len(),
                   "command_ms": {"p50": pct(0.5), "p95": pct(0.95), "max": v[v.len() - 1],
                                  "first": lat[0], "last": lat[lat.len() - 1]},
                   "wal_bytes_after": wal}),
        );
        lat.clear();
    };
    for (k, c) in cmds.iter().enumerate() {
        if c.phase() != cur_phase {
            if !lat.is_empty() {
                flush(&mut phases, cur_phase, phase_t, &mut lat, wal_bytes(dirp));
            }
            cur_phase = c.phase();
            phase_t = Instant::now();
            eprintln!("progress: phase {cur_phase} at {:.0} ms", ms(t0.elapsed()));
        }
        let muts = mutations(c, &ids);
        let n = muts.len();
        let tb = Instant::now();
        let mut res = s.apply(&ns, muts);
        // pim-ladybug-bench: a rejected edge batch is retried one edge at a
        // time, ignoring per-edge rejections. Only a semantic Conflict takes
        // that path here; any other error is a captured fault.
        if let (Cmd::Edges(v), Err(pim_core::Error::Conflict(_))) = (c, &res) {
            rejected_batches += 1;
            let mut per_edge_fault = None;
            for (a, b, t) in v {
                match s.apply(
                    &ns,
                    vec![Mutation::edge_add(ids[*a], ids[*b], *t, Props::new())],
                ) {
                    Ok(_) => {}
                    Err(pim_core::Error::Conflict(_)) => rejected_edges += 1,
                    Err(e) => {
                        per_edge_fault = Some(e);
                        break;
                    }
                }
            }
            res = match per_edge_fault {
                None => Ok(Default::default()),
                Some(e) => Err(e),
            };
        }
        match res {
            Ok(r) => {
                lat.push(ms(tb.elapsed()));
                if let Cmd::Create(_) = c {
                    ids.extend(r.created);
                }
                done += 1;
            }
            Err(e) => {
                let text = format!("{e:?}");
                fault = Some(json!({
                    "command_index": k, "phase": c.phase(), "mutations": n,
                    "command_ms": ms(tb.elapsed()), "elapsed_ms": ms(t0.elapsed()),
                    "error": text,
                    "commit_outcome_unknown": text.contains("commit outcome unknown"),
                    "post_commit_checkpoint_failed": text.contains("post-commit checkpoint failed"),
                    "buffer_pool_exhausted": text.contains("buffer pool is full"),
                    "wal_bytes_at_fault": wal_bytes(dirp),
                }));
                break;
            }
        }
    }
    if !lat.is_empty() {
        flush(&mut phases, cur_phase, phase_t, &mut lat, wal_bytes(dirp));
    }
    let failed = fault.is_some();
    let mut out = json!({
        "mode": "build", "layout_kind": "command-built",
        "buffer_pool_bytes": cfg.buffer_pool_bytes, "max_threads": cfg.max_threads,
        "fixture": sh.json(), "plan_sha256": plan_sha, "plan_counts": counts,
        "commands_planned": cmds.len(), "commands_applied": done,
        "edge_batches_with_conflict": rejected_batches, "edges_rejected_conflict": rejected_edges,
        "phases": phases, "fault": fault, "build_ms": ms(t0.elapsed()),
    });
    drop(s);
    if failed {
        // Unknown outcome: do not retry the command. Observe what a reopen
        // (safe-open admission) does with the store as left by the fault.
        drop(store);
        out["layout_after_fault"] = layout(dirp);
        let t = Instant::now();
        out["reopen_after_fault"] = match LadybugStore::open(dir, &cfg) {
            Ok(st) => {
                let ev = st.export().map(|x| x.events());
                json!({"ok": true, "ms": ms(t.elapsed()),
                       "journal_iotas": ev.as_ref().map(|v| v.len()).ok(),
                       "export_error": ev.err().map(|e| format!("{e:?}"))})
            }
            Err(e) => json!({"ok": false, "ms": ms(t.elapsed()), "error": format!("{e:?}")}),
        };
    } else {
        let t = Instant::now();
        let events = store.export().expect("export").events();
        out["export_ms"] = json!(ms(t.elapsed()));
        out["journal_iotas"] = json!(events.len());
        out["content_sha256"] = json!(content_digest(&events));
        drop(store);
        out["layout"] = layout(dirp);
    }
    (out, failed)
}

/// Original events as JSON Lines (one `Iota` per line, export order).
fn read_history(path: &str) -> Vec<Iota> {
    std::fs::read_to_string(path)
        .expect("read history file")
        .lines()
        .filter(|l| !l.is_empty())
        .map(|l| serde_json::from_str(l).expect("parse iota"))
        .collect()
}

/// Freeze a store's original events as a JSON Lines history file.
fn export(src: &str, out: &str) -> Value {
    let events = LadybugStore::read_export(src, &engine())
        .expect("export source")
        .events();
    let mut buf = Vec::new();
    for e in &events {
        buf.extend(serde_json::to_vec(e).expect("serialize iota"));
        buf.push(b'\n');
    }
    std::fs::write(out, &buf).expect("write history file");
    json!({"mode": "export", "events": events.len(), "content_sha256": content_digest(&events),
           "file": out, "file_bytes": buf.len(), "file_sha256": file_sha(Path::new(out))})
}

fn import(src: &str, dst: &str) -> Value {
    let cfg = engine();
    let t = Instant::now();
    let events = if src.ends_with(".jsonl") {
        read_history(src)
    } else {
        LadybugStore::read_export(src, &cfg)
            .expect("export source")
            .events()
    };
    let export_ms = ms(t.elapsed());
    let t = Instant::now();
    LadybugStore::create_from_events(dst, &cfg, &events, |_| Ok(()))
        .expect("import into a new store");
    let import_ms = ms(t.elapsed());
    let store = LadybugStore::open(dst, &cfg).expect("open the imported store");
    let re = store.export().expect("export imported").events();
    drop(store);
    json!({
        "mode": "import", "layout_kind": "imported (one native transaction, original events)",
        "buffer_pool_bytes": cfg.buffer_pool_bytes,
        "events": events.len(), "export_ms": export_ms, "import_one_transaction_ms": import_ms,
        "source_content_sha256": content_digest(&events),
        "imported_content_sha256": content_digest(&re),
        "content_equal": content_digest(&events) == content_digest(&re),
        "layout": layout(Path::new(dst)),
    })
}

fn main() {
    let a: Vec<String> = std::env::args().collect();
    let num = |i: usize| -> usize { a[i].parse().expect("integer argument") };
    let (v, code) = match a.get(1).map(String::as_str) {
        Some("plan") if a.len() == 4 => {
            let sh = Shape::new(num(2), num(3));
            let cmds = plan(&sh);
            let (d, counts) = plan_digest(&cmds);
            (
                json!({"mode": "plan", "fixture": sh.json(), "plan_sha256": d,
                    "plan_counts": counts, "commands": cmds.len()}),
                0,
            )
        }
        Some("build") if a.len() == 6 => {
            let (v, failed) = build(&a[2], &a[3], &Shape::new(num(4), num(5)));
            (v, if failed { 3 } else { 0 })
        }
        Some("import") if a.len() == 4 => (import(&a[2], &a[3]), 0),
        Some("export") if a.len() == 4 => (export(&a[2], &a[3]), 0),
        Some("layout") if a.len() == 3 => (layout(Path::new(&a[2])), 0),
        Some("refhist") if a.len() == 7 => (
            diag::refhist(&a[2], &Shape::new(num(3), num(4)), &a[5], &a[6]),
            0,
        ),
        Some("writeprobe") if a.len() == 6 || a.len() == 7 => {
            let (v, failed) = diag::writeprobe(
                &a[2],
                &a[3],
                &a[4],
                &Shape::new(num(5), 500),
                a.get(6).map(String::as_str),
            );
            (v, if failed { 3 } else { 0 })
        }
        Some("readprobe") if a.len() == 7 => {
            (diag::readprobe(&a[2], &a[3], &a[4], &a[5], &a[6]), 0)
        }
        Some("repoproto") if a.len() == 4 => (diag::repoproto(&a[2], &a[3]), 0),
        _ => {
            eprintln!(
                "usage: plan <N> <L> | build <dir> <issue.toml> <N> <L> | import <src-dir|history.jsonl> <dst> | export <dir> <out.jsonl> | layout <dir>\n\
                 diagnose-design: refhist <issue.toml> <N> <L> <through:edges|all> <out.jsonl> | writeprobe <history.jsonl> <dst> <issue.toml> <N> | readprobe <store> <copy-dst> <issue.toml> <section:direct|owner> <owner-exe> | repoproto <history.jsonl> <issue.toml>"
            );
            std::process::exit(2);
        }
    };
    println!("{}", serde_json::to_string_pretty(&v).unwrap());
    std::process::exit(code);
}

/// Diagnostic probes for node `diagnose-design` (plan
/// `ladybugdb-query-memory-repair`). Observation only: production crates
/// are consumed unmodified; nothing here is a shipping change.
mod diag {
    use super::*;
    use std::cell::Cell;
    use std::collections::BTreeSet;
    use std::sync::Arc;

    use pim_core::appspec::readiness::{gate_resolved, readiness_with};
    use pim_core::{
        Clock, Edge, GraphRead, Journal, Materializer, MemoryJournal, MergeTable, Node, NodeRecord,
        Projection, Store, Transactional,
    };
    use pim_ladybug::Engine;
    use pim_ladybug::repo::Repo;

    fn pid_rss_kb(pid: u32) -> u64 {
        std::process::Command::new("ps")
            .args(["-o", "rss=", "-p", &pid.to_string()])
            .output()
            .ok()
            .and_then(|o| String::from_utf8_lossy(&o.stdout).trim().parse().ok())
            .unwrap_or(0)
    }

    fn rss_kb() -> u64 {
        pid_rss_kb(std::process::id())
    }

    /// Order statistics. `p99` is reported only for n >= 100.
    fn stats(mut v: Vec<f64>) -> Value {
        if v.is_empty() {
            return json!({"n": 0});
        }
        v.sort_by(|a, b| a.partial_cmp(b).unwrap());
        let pct = |p: f64| v[((v.len() as f64 - 1.0) * p).round() as usize];
        let mut o = json!({"n": v.len(), "p50": pct(0.5), "p95": pct(0.95),
            "max": v[v.len() - 1], "mean": v.iter().sum::<f64>() / v.len() as f64});
        if v.len() >= 100 {
            o["p99"] = json!(pct(0.99));
        }
        o
    }

    fn sample_ids(all: &[NodeId], n: usize) -> Vec<NodeId> {
        let step = (all.len() / n).max(1);
        all.iter().step_by(step).take(n).copied().collect()
    }

    /// GraphRead wrapper counting primitive calls, failing (as an error,
    /// never an empty result) once its deadline passes.
    pub struct Counted<'a, R: ?Sized> {
        r: &'a R,
        deadline: Instant,
        pub calls: [Cell<u64>; 5],
    }

    impl<'a, R: GraphRead + ?Sized> Counted<'a, R> {
        fn new(r: &'a R, budget: Duration) -> Self {
            Counted {
                r,
                deadline: Instant::now() + budget,
                calls: Default::default(),
            }
        }
        fn tick(&self, i: usize) -> pim_core::Result<()> {
            self.calls[i].set(self.calls[i].get() + 1);
            if Instant::now() > self.deadline {
                return Err(pim_core::Error::Internal(
                    "diagnostic deadline reached".into(),
                ));
            }
            Ok(())
        }
        fn json(&self) -> Value {
            let c = |i: usize| self.calls[i].get();
            json!({"node": c(0), "merge_record": c(1), "scan_nodes": c(2),
                   "outgoing": c(3), "incoming": c(4),
                   "total": c(0) + c(1) + c(2) + c(3) + c(4)})
        }
    }

    impl<R: GraphRead + ?Sized> GraphRead for Counted<'_, R> {
        fn node(&self, id: &NodeId) -> pim_core::Result<Option<Node>> {
            self.tick(0)?;
            self.r.node(id)
        }
        fn merge_record(&self, id: &NodeId) -> pim_core::Result<Option<NodeRecord>> {
            self.tick(1)?;
            self.r.merge_record(id)
        }
        fn scan_nodes(
            &self,
            ns: Option<&Namespace>,
            after: Option<&NodeId>,
            limit: usize,
        ) -> pim_core::Result<Vec<Node>> {
            self.tick(2)?;
            self.r.scan_nodes(ns, after, limit)
        }
        fn outgoing(&self, id: &NodeId) -> pim_core::Result<Vec<Edge>> {
            self.tick(3)?;
            self.r.outgoing(id)
        }
        fn incoming(&self, id: &NodeId) -> pim_core::Result<Vec<Edge>> {
            self.tick(4)?;
            self.r.incoming(id)
        }
    }

    fn timed<T>(f: impl FnOnce() -> T) -> (T, f64) {
        let t = Instant::now();
        let v = f();
        (v, ms(t.elapsed()))
    }

    // ---- refhist -----------------------------------------------------------

    /// Execute the command plan on the in-memory reference store (the
    /// semantic oracle) and freeze its journal as JSON Lines. `through =
    /// edges` stops before the first label command.
    pub fn refhist(issue: &str, sh: &Shape, through: &str, out: &str) -> Value {
        let t0 = Instant::now();
        let mut st = Store::new(MemoryJournal::new(), ReplicaId::new("bench-writer"));
        st.set_appspec(Some(AppSpec::load(issue).expect("load issue app spec")));
        let ns = ns();
        let cmds = plan(sh);
        let (plan_sha, counts) = plan_digest(&cmds);
        let (mut ids, mut applied, mut rb, mut re) = (Vec::<NodeId>::new(), 0usize, 0usize, 0usize);
        let mut stopped_before = None;
        for (k, c) in cmds.iter().enumerate() {
            if through == "edges" && matches!(c, Cmd::Labels(_) | Cmd::Closes(_)) {
                stopped_before = Some(k);
                break;
            }
            let mut res = st.apply(&ns, mutations(c, &ids));
            if let (Cmd::Edges(v), Err(pim_core::Error::Conflict(_))) = (c, &res) {
                rb += 1;
                for (a, b, t) in v {
                    match st.apply(
                        &ns,
                        vec![Mutation::edge_add(ids[*a], ids[*b], *t, Props::new())],
                    ) {
                        Ok(_) => {}
                        Err(pim_core::Error::Conflict(_)) => re += 1,
                        Err(e) => panic!("reference per-edge apply: {e:?}"),
                    }
                }
                res = Ok(Default::default());
            }
            let r = res.expect("reference apply");
            if let Cmd::Create(_) = c {
                ids.extend(r.created);
            }
            applied += 1;
        }
        let events = st.journal().replay(&ns).expect("replay");
        let mut buf = Vec::new();
        for e in &events {
            buf.extend(serde_json::to_vec(e).expect("serialize iota"));
            buf.push(b'\n');
        }
        std::fs::write(out, &buf).expect("write history");
        json!({"mode": "refhist", "layout_kind": "reference-store command history (in-memory oracle)",
            "fixture": sh.json(), "plan_sha256": plan_sha, "plan_counts": counts,
            "through": through, "commands_applied": applied, "stopped_before_command": stopped_before,
            "edge_batches_with_conflict": rb, "edges_rejected_conflict": re,
            "events": events.len(), "content_sha256": content_digest(&events),
            "file": out, "file_bytes": buf.len(), "file_sha256": file_sha(Path::new(out)),
            "ms": ms(t0.elapsed()), "rss_kb": rss_kb()})
    }

    // ---- writeprobe --------------------------------------------------------

    /// Import an edges-phase history (one native transaction), then execute
    /// the remaining label (500-mutation) and close commands of the plan as
    /// real session commands with begin/stage/commit/WAL attribution, then
    /// a few variety commands (tombstone, gate, cross-namespace, cycle) and
    /// an explicit checkpoint. Stops cleanly at a 100 s internal deadline.
    pub fn writeprobe(
        hist: &str,
        dst: &str,
        issue: &str,
        sh: &Shape,
        from_store: Option<&str>,
    ) -> (Value, bool) {
        let deadline = Instant::now() + Duration::from_secs(100);
        let cfg = engine();
        let dirp = Path::new(dst);
        let events = read_history(hist);
        let ids: Vec<NodeId> = events
            .iter()
            .filter(|i| i.op.is_create())
            .map(|i| i.target)
            .collect();
        assert_eq!(ids.len(), sh.nodes, "history create count != N");
        let mut out = json!({"mode": "writeprobe", "buffer_pool_bytes": cfg.buffer_pool_bytes,
            "max_threads": cfg.max_threads, "history_sha256": file_sha(Path::new(hist)),
            "history_events": events.len(), "rss_kb_start": rss_kb()});
        // `from_store`: start from a disposable byte copy of an existing
        // (checkpointed) store instead of importing, isolating the command
        // and checkpoint path from the one-transaction import.
        let (imp, imp_ms) = match from_store {
            Some(src) => {
                let t = Instant::now();
                copy_dir(Path::new(src), dirp);
                out["from_store"] = json!(src);
                (Ok(pim_ladybug::ImportReport::default()), ms(t.elapsed()))
            }
            None => timed(|| LadybugStore::create_from_events(dst, &cfg, &events, |_| Ok(()))),
        };
        out["import"] = match &imp {
            Ok(r) => {
                json!({"ok": true, "ms": imp_ms, "imported": r.imported, "rss_kb_after": rss_kb()})
            }
            Err(e) => {
                json!({"ok": false, "ms": imp_ms, "error": format!("{e:?}"), "rss_kb_after": rss_kb()})
            }
        };
        drop(events);
        if imp.is_err() {
            return (out, true);
        }
        let disk0 = layout(dirp)["total_bytes"].as_u64().unwrap_or(0);
        out["disk_bytes_after_import"] = json!(disk0);
        let (store, open_ms) = timed(|| LadybugStore::open(dst, &cfg));
        let store = match store {
            Ok(s) => s,
            Err(e) => {
                out["open"] = json!({"ok": false, "error": format!("{e:?}")});
                return (out, true);
            }
        };
        out["open_ms"] = json!(open_ms);
        let mut s = store
            .session(ReplicaId::new("bench-writer"))
            .expect("session");
        s.set_appspec(Some(AppSpec::load(issue).expect("load issue app spec")));
        let ns = ns();
        let cmds: Vec<Cmd> = plan(sh)
            .into_iter()
            .filter(|c| matches!(c, Cmd::Labels(_) | Cmd::Closes(_)))
            .collect();
        let mut rows = Vec::new();
        let mut fault = None;
        let mut peak_rss = rss_kb();
        for (k, c) in cmds.iter().enumerate() {
            if Instant::now() > deadline {
                break;
            }
            let muts = mutations(c, &ids);
            let n = muts.len();
            let wal0 = wal_bytes(dirp);
            let t = Instant::now();
            if let Err(e) = s.begin() {
                fault = Some(json!({"k": k, "step": "begin", "error": format!("{e:?}")}));
                break;
            }
            let begin_ms = ms(t.elapsed());
            let (st, stage_ms) = timed(|| s.apply(&ns, muts));
            if let Err(e) = st {
                let _ = s.rollback();
                fault = Some(json!({"k": k, "step": "stage", "error": format!("{e:?}")}));
                break;
            }
            let (cm, commit_ms) = timed(|| s.commit_with(None));
            let wal1 = wal_bytes(dirp);
            let r = rss_kb();
            peak_rss = peak_rss.max(r);
            rows.push(
                json!({"k": k, "phase": c.phase(), "mutations": n, "begin_ms": begin_ms,
                "stage_ms": stage_ms, "commit_ms": commit_ms, "total_ms": ms(t.elapsed()),
                "wal_before": wal0, "wal_after": wal1, "auto_checkpointed": wal1 < wal0,
                "rss_kb_after": r}),
            );
            if let Err(e) = cm {
                let text = format!("{e:?}");
                fault = Some(json!({"k": k, "step": "commit", "mutations": n,
                    "commit_outcome_unknown": text.contains("commit outcome unknown"),
                    "post_commit_checkpoint_failed": text.contains("post-commit checkpoint failed"),
                    "buffer_pool_exhausted": text.contains("buffer pool is full"),
                    "error": text, "wal_bytes_at_fault": wal1}));
                break;
            }
        }
        let summarize = |phase: &str, key: &str| {
            stats(
                rows.iter()
                    .filter(|r| r["phase"] == phase)
                    .map(|r| r[key].as_f64().unwrap())
                    .collect(),
            )
        };
        out["commands_planned_after_import"] = json!(cmds.len());
        out["commands_executed"] = json!(rows.len());
        out["labels_total_ms"] = summarize("labels", "total_ms");
        out["labels_stage_ms"] = summarize("labels", "stage_ms");
        out["labels_commit_ms"] = summarize("labels", "commit_ms");
        out["closes_total_ms"] = summarize("closes", "total_ms");
        out["commands"] = json!(rows);
        out["fault"] = json!(fault);
        if fault.is_some() {
            drop(s);
            drop(store);
            let (re, re_ms) = timed(|| LadybugStore::open(dst, &cfg).map(|_| ()));
            out["reopen_after_fault"] = json!({"ok": re.is_ok(), "ms": re_ms,
                "error": re.err().map(|e| format!("{e:?}"))});
            out["rss_kb_peak_sampled_self"] = json!(peak_rss);
            return (out, true);
        }
        // Variety commands (single-mutation implicit commands).
        let mut singles = Vec::new();
        let one = |singles: &mut Vec<Value>,
                   name: &str,
                   s: &mut pim_ladybug::Session<'_>,
                   ns: &Namespace,
                   m: Vec<Mutation>| {
            let (r, t) = timed(|| s.apply(ns, m));
            singles.push(json!({"name": name, "ms": t, "ok": r.is_ok(),
                "error": r.err().map(|e| format!("{e:?}"))}));
        };
        if Instant::now() < deadline {
            for i in 0..5 {
                one(
                    &mut singles,
                    "tombstone",
                    &mut s,
                    &ns,
                    vec![Mutation::on(ids[sh.nodes - 90 + i], Op::Tombstone)],
                );
                one(
                    &mut singles,
                    "gate_resolve",
                    &mut s,
                    &ns,
                    vec![Mutation::on(
                        ids[(i + 1) * 100],
                        Op::GateResolve {
                            by: pim_core::ActorId::new("diag"),
                        },
                    )],
                );
                one(
                    &mut singles,
                    "label_add_1",
                    &mut s,
                    &ns,
                    vec![Mutation::on(
                        ids[17 + i],
                        Op::LabelAdd {
                            label: "diag".into(),
                        },
                    )],
                );
            }
            let other = Namespace::new("diag-other");
            let mut p = Props::new();
            p.insert("title".into(), json!("cross-namespace target"));
            let created = s.apply(&other, vec![Mutation::create("task", p).by("diag")]);
            singles.push(json!({"name": "create_other_ns", "ok": created.is_ok()}));
            if let Ok(r) = created {
                one(
                    &mut singles,
                    "cross_ns_edge",
                    &mut s,
                    &ns,
                    vec![Mutation::edge_add(
                        ids[11],
                        r.created[0],
                        "related",
                        Props::new(),
                    )],
                );
            }
            // Reverse of a planned blocks edge: must be rejected as a cycle.
            let mut rng = Rng(SEED);
            let (a, b, _) = plan_edges(sh, &mut rng)[0];
            one(
                &mut singles,
                "cycle_reject",
                &mut s,
                &ns,
                vec![Mutation::edge_add(ids[b], ids[a], "blocks", Props::new())],
            );
            for j in 0..3 {
                let muts = (0..100)
                    .map(|i| {
                        let a = (j * 100 + i) * 37 % sh.nodes;
                        let b = (a * 7919 + 13) % sh.nodes;
                        Mutation::edge_add(ids[a], ids[b], "related", Props::new())
                    })
                    .collect();
                one(&mut singles, "edges_100", &mut s, &ns, muts);
            }
        }
        out["singles"] = json!(singles);
        drop(s);
        let wal_pre = wal_bytes(dirp);
        let (cp, cp_ms) = timed(|| store.checkpoint());
        out["final_checkpoint"] = json!({"ok": cp.is_ok(), "ms": cp_ms, "wal_before": wal_pre,
            "wal_after": wal_bytes(dirp), "error": cp.err().map(|e| format!("{e:?}"))});
        drop(store);
        let disk1 = layout(dirp)["total_bytes"].as_u64().unwrap_or(0);
        out["disk_bytes_final"] = json!(disk1);
        out["disk_growth_bytes"] = json!(disk1 as i64 - disk0 as i64);
        out["rss_kb_peak_sampled_self"] = json!(peak_rss.max(rss_kb()));
        (out, false)
    }

    // ---- readprobe ---------------------------------------------------------

    fn copy_dir(src: &Path, dst: &Path) {
        std::fs::create_dir_all(dst).expect("mkdir copy");
        for e in std::fs::read_dir(src).expect("read store dir").flatten() {
            let p = e.path();
            let d = dst.join(e.file_name());
            if p.is_dir() {
                copy_dir(&p, &d);
            } else {
                std::fs::copy(&p, &d).expect("copy file");
            }
        }
    }

    fn point_reads<R: GraphRead + ?Sized>(r: &R, sample: &[NodeId]) -> Value {
        let v = |f: &dyn Fn(&NodeId) -> bool| {
            stats(
                sample
                    .iter()
                    .map(|id| {
                        let t = Instant::now();
                        assert!(f(id));
                        ms(t.elapsed())
                    })
                    .collect(),
            )
        };
        json!({
            "node": v(&|id| r.node(id).expect("node").is_some()),
            "merge_record": v(&|id| r.merge_record(id).expect("merge_record").is_some()),
            "outgoing": v(&|id| r.outgoing(id).is_ok()),
            "incoming": v(&|id| r.incoming(id).is_ok()),
        })
    }

    fn core_readiness<R: GraphRead + ?Sized>(r: &R, spec: &AppSpec, budget: Duration) -> Value {
        let c = Counted::new(r, budget);
        let (rep, t) = timed(|| readiness_with(spec, &c, &ns(), &gate_resolved));
        json!({"ok": rep.is_ok(), "ms": t, "budget_s": budget.as_secs(), "calls": c.json(),
            "nodes_evaluated": rep.as_ref().map(|x| x.nodes.len()).ok(),
            "ready": rep.as_ref().map(|x| x.nodes.values().filter(|n| n.ready).count()).ok(),
            "error": rep.err().map(|e| format!("{e:?}"))})
    }

    fn app_readiness<R: GraphRead + ?Sized>(r: &R, spec: &AppSpec, budget: Duration) -> Value {
        let c = Counted::new(r, budget);
        let (rep, t) = timed(|| pim_app::builtins::readiness::report(false, &c, &ns(), spec));
        json!({"ok": rep.is_ok(), "ms": t, "budget_s": budget.as_secs(), "calls": c.json(),
            "json_bytes": rep.as_ref().map(|(v, _)| v.to_string().len()).ok(),
            "human_bytes": rep.as_ref().map(|(_, h)| h.len()).ok(),
            "error": rep.err().map(|e| format!("{e:?}"))})
    }

    pub fn readprobe(
        store: &str,
        copy: &str,
        issue: &str,
        section: &str,
        owner_exe: &str,
    ) -> Value {
        let cfg = engine();
        let spec = AppSpec::load(issue).expect("load issue app spec");
        let copy = Path::new(copy);
        assert!(!copy.exists(), "copy destination must not exist");
        let (_, copy_ms) = timed(|| copy_dir(Path::new(store), copy));
        let mut out = json!({"mode": "readprobe", "section": section, "source_store": store,
            "copy_ms": copy_ms, "buffer_pool_bytes": cfg.buffer_pool_bytes});
        if section == "direct" {
            let mut opens = Vec::new();
            for _ in 0..5 {
                let (st, t) = timed(|| LadybugStore::open(copy, &cfg).expect("open copy"));
                drop(st);
                opens.push(t);
            }
            out["startup_open_ms"] = stats(opens);
            let st = Arc::new(LadybugStore::open(copy, &cfg).expect("open copy"));
            let s = st.session(ReplicaId::new("diag-reader")).expect("session");
            let (all, scan_ms) = timed(|| s.all_nodes().expect("scan"));
            out["full_scan"] = json!({"ms": scan_ms, "visible_nodes": all.len()});
            let ids: Vec<NodeId> = all.iter().filter(|n| n.ns == ns()).map(|n| n.id).collect();
            drop(all);
            let sample = sample_ids(&ids, 100);
            let (_, cold) = timed(|| s.node(&sample[0]).expect("node"));
            out["first_node_read_ms"] = json!(cold);
            out["native_session_point"] = point_reads(&s, &sample);
            out["native_fresh_session_node"] = stats(
                sample
                    .iter()
                    .map(|id| {
                        let t = Instant::now();
                        let s2 = st.session(ReplicaId::new("diag-fresh")).expect("session");
                        s2.node(id).expect("node");
                        ms(t.elapsed())
                    })
                    .collect(),
            );
            out["rss_kb_after_point"] = json!(rss_kb());
            out["native_core_readiness"] = core_readiness(&s, &spec, Duration::from_secs(25));
            drop(s);
            let local =
                pim_app::ladybug::LadybugLocal::new(Arc::clone(&st), ReplicaId::new("diag-app"))
                    .expect("local session");
            out["app_local_readiness"] = app_readiness(&local, &spec, Duration::from_secs(25));
            out["rss_kb_end"] = json!(rss_kb());
        } else {
            let base = std::env::current_dir().expect("cwd");
            let copy = std::fs::canonicalize(copy).expect("canonical copy");
            // Owner sockets: a short relative runtime (100-byte socket path cap).
            let rt_root = base.join("target/o");
            std::fs::create_dir_all(&rt_root).expect("runtime root");
            std::env::set_current_dir(&rt_root).expect("chdir runtime root");
            let tag = std::process::id().to_string();
            let rt = pim_owner::Runtime::at(format!("s{tag}").into(), format!("t{tag}").into())
                .expect("runtime");
            let mut opts = pim_owner::ClientOptions::new("diag-owner");
            opts.runtime = Some(rt);
            opts.owner = Some(
                pim_owner::client::OwnerCommand::new(owner_exe, &["serve"]).expect("owner exe"),
            );
            opts.serve_args = vec![
                "--idle-timeout-ms".into(),
                "60000".into(),
                "--buffer-pool-bytes".into(),
                cfg.buffer_pool_bytes.to_string(),
            ];
            let mut starts = Vec::new();
            for _ in 0..3 {
                let (c, t) =
                    timed(|| pim_owner::Client::connect(&copy, opts.clone()).expect("connect"));
                drop(c);
                starts.push(t);
                pim_owner::client::stop(&copy, opts.clone(), Duration::from_secs(20))
                    .expect("stop");
            }
            out["owner_cold_start_connect_ms"] = stats(starts);
            let mut c = pim_owner::Client::connect(&copy, opts.clone()).expect("connect");
            let pid = c.status().expect("status").pid;
            let rs = c.into_session();
            out["owner_rss_kb_idle"] = json!(pid_rss_kb(pid));
            let (all, scan_ms) = timed(|| rs.all_nodes().expect("scan"));
            out["owner_full_scan"] = json!({"ms": scan_ms, "visible_nodes": all.len()});
            let ids: Vec<NodeId> = all.iter().filter(|n| n.ns == ns()).map(|n| n.id).collect();
            drop(all);
            let sample = sample_ids(&ids, 100);
            out["owner_point"] = point_reads(&rs, &sample);
            out["owner_core_readiness"] = core_readiness(&rs, &spec, Duration::from_secs(25));
            let os = pim_app::ladybug::OwnerSession::new(rs);
            out["app_owner_readiness"] = app_readiness(&os, &spec, Duration::from_secs(25));
            out["owner_rss_kb_after_reads"] = json!(pid_rss_kb(pid));
            drop(os);
            out["client_rss_kb"] = json!(rss_kb());
            // Three owners on three DISTINCT stores (byte copies of one store
            // share its UUID and are refused as DuplicateIdentity): this copy
            // plus disposable copies of DIAG_EXTRA_STORES (comma-separated).
            let extra_src: Vec<std::path::PathBuf> = std::env::var("DIAG_EXTRA_STORES")
                .unwrap_or_default()
                .split(',')
                .filter(|x| !x.is_empty())
                .map(|x| base.join(x))
                .collect();
            let mut dirs = vec![copy.clone()];
            for (k, src) in extra_src.iter().enumerate() {
                let d = copy.with_file_name(format!(
                    "{}-x{k}",
                    copy.file_name().unwrap().to_string_lossy()
                ));
                copy_dir(src, &d);
                dirs.push(d);
            }
            let mut owners = Vec::new();
            let mut sessions = Vec::new();
            for d in &dirs {
                match pim_owner::Client::connect(d, opts.clone()) {
                    Ok(mut c) => {
                        let pid = c.status().map(|s| s.pid).unwrap_or(0);
                        let rs = c.into_session();
                        let all = rs.all_nodes().map(|v| v.len());
                        let mut reads = 0usize;
                        for id in &sample {
                            if rs.node(id).is_ok() {
                                reads += 1;
                            }
                        }
                        owners.push(json!({"store": d, "pid": pid, "visible_nodes": all.ok(), "reads_ok": reads}));
                        sessions.push((d.clone(), pid, rs));
                    }
                    Err(e) => owners.push(json!({"store": d, "error": format!("{e:?}")})),
                }
            }
            let per: Vec<u64> = sessions.iter().map(|(_, p, _)| pid_rss_kb(*p)).collect();
            out["multi_owner_rss_kb"] =
                json!({"owners": owners, "per_owner": per, "total": per.iter().sum::<u64>()});
            for (d, _, rs) in sessions {
                drop(rs);
                let _ = pim_owner::client::stop(&d, opts.clone(), Duration::from_secs(20));
            }
            std::env::set_current_dir(base).expect("chdir back");
        }
        out
    }

    // ---- repoproto ---------------------------------------------------------

    /// Disposable in-memory prototype on the real `Repo`: statement-cache
    /// lifetime, physical plans and persist attribution. Not a shipping path.
    pub fn repoproto(hist: &str, issue: &str) -> Value {
        let cfg = engine();
        let events = read_history(hist);
        let eng = Engine::in_memory(&cfg).expect("in-memory engine");
        let conn = eng.connection().expect("connection");
        let repo = Repo::new(&conn);
        for ddl in &pim_ladybug::schema::STORE_DDL[1..] {
            repo.control(ddl).expect("ddl");
        }
        let policy = MergeTable::new();
        let mut proj = Projection::new();
        let (_, fold_ms) = timed(|| events.iter().for_each(|e| proj.fold(e, &policy)));
        let recs: Vec<NodeRecord> = proj.records().cloned().collect();
        let t = Instant::now();
        repo.control("BEGIN TRANSACTION").unwrap();
        for r in &recs {
            repo.upsert_record(None, r).expect("upsert");
        }
        let stmts_ms = ms(t.elapsed());
        let (_, commit_ms) = timed(|| repo.control("COMMIT").unwrap());
        let mut out = json!({"mode": "repoproto", "layout_kind": "in-memory prototype (not on-disk)",
            "buffer_pool_bytes": cfg.buffer_pool_bytes, "events": events.len(), "records": recs.len(),
            "rust_fold_ms": fold_ms, "bulk_upsert": {"statements_ms": stmts_ms, "commit_ms": commit_ms}});
        let ids: Vec<NodeId> = recs
            .iter()
            .filter(|r| r.visible().is_some())
            .map(|r| r.node.id)
            .collect();
        let sample = sample_ids(&ids, 100);
        let txn = |r: &Repo<'_, '_>, f: &dyn Fn(&Repo<'_, '_>)| {
            r.control("BEGIN TRANSACTION READ ONLY").unwrap();
            f(r);
            r.control("COMMIT").unwrap();
        };
        let run = |f: &dyn Fn(&NodeId)| {
            stats(
                sample
                    .iter()
                    .map(|id| {
                        let t = Instant::now();
                        f(id);
                        ms(t.elapsed())
                    })
                    .collect(),
            )
        };
        // Warm the reused cache first.
        repo.record(&sample[0]).unwrap();
        repo.outgoing(&sample[0]).unwrap();
        out["record_7q"] = json!({
            "fresh_repo_autocommit": run(&|id| { Repo::new(&conn).record(id).unwrap(); }),
            "fresh_repo_read_txn": run(&|id| txn(&Repo::new(&conn), &|r| { r.record(id).unwrap(); })),
            "reused_repo_autocommit": run(&|id| { repo.record(id).unwrap(); }),
            "reused_repo_read_txn": run(&|id| txn(&repo, &|r| { r.record(id).unwrap(); })),
        });
        out["outgoing_1q"] = json!({
            "fresh_repo_read_txn": run(&|id| txn(&Repo::new(&conn), &|r| { r.outgoing(id).unwrap(); })),
            "reused_repo_read_txn": run(&|id| txn(&repo, &|r| { r.outgoing(id).unwrap(); })),
        });
        let node_q =
            "MATCH (n:PimNode {id: $id}) RETURN n.id, n.ns, n.kind, n.status, n.tombstoned";
        out["narrow_node_row_1q"] = json!({
            "fresh_prepare": run(&|id| { Repo::new(&conn).run(node_q, vec![("id", pim_ladybug::codec::s(id.to_hex()))]).unwrap(); }),
            "reused_prepared": run(&|id| { repo.run(node_q, vec![("id", pim_ladybug::codec::s(id.to_hex()))]).unwrap(); }),
        });
        let h = sample[0].to_hex();
        let mut plans = serde_json::Map::new();
        for (name, q) in [
            (
                "in_list_has_record",
                format!("MATCH (n:PimNode) WHERE n.id IN ['{h}'] AND n.has_record RETURN n.id"),
            ),
            (
                "pk_equality",
                format!("MATCH (n:PimNode {{id: '{h}'}}) RETURN n.id"),
            ),
            (
                "in_list_hasprop_join",
                format!(
                    "MATCH (n:PimNode)-[:HasProp]->(p:PimProp) WHERE n.id IN ['{h}'] RETURN n.id, p.field"
                ),
            ),
            (
                "pk_hasprop_join",
                format!(
                    "MATCH (n:PimNode {{id: '{h}'}})-[:HasProp]->(p:PimProp) RETURN n.id, p.field"
                ),
            ),
            (
                "incoming_edgeto",
                format!(
                    "MATCH (e:PimEdge)-[:EdgeTo]->(t:PimNode {{id: '{h}'}}) WHERE e.live RETURN e.owner"
                ),
            ),
        ] {
            let rows = repo.run(&format!("PROFILE {q}"), vec![]).map(|rs| {
                rs.iter()
                    .map(|r| {
                        r.iter()
                            .map(|v| v.to_string())
                            .collect::<Vec<_>>()
                            .join(" | ")
                    })
                    .collect::<Vec<_>>()
            });
            let (_, exec) = timed(|| Repo::new(&conn).run(&q, vec![]).unwrap());
            plans.insert(name.into(), json!({"query": q, "profile": rows.map_err(|e| format!("{e:?}")).map_or_else(|e| json!(e), |v| json!(v)), "single_exec_ms": exec}));
        }
        out["physical_plans"] = Value::Object(plans);
        // Persist attribution for one 500-label command.
        let spec = AppSpec::load(issue).expect("spec");
        let ns = ns();
        let mut clock = Clock::new(ReplicaId::new("diag"));
        clock.observe(events.iter().map(|e| e.lamport).max().unwrap_or(0));
        let targets: Vec<NodeId> = ids.iter().take(500).copied().collect();
        let iotas: Vec<Iota> = targets
            .iter()
            .map(|id| {
                pim_core::build_iota(
                    &ns,
                    &mut clock,
                    Mutation::on(
                        *id,
                        Op::LabelAdd {
                            label: "diag".into(),
                        },
                    ),
                    0,
                )
                .unwrap()
            })
            .collect();
        let blocking: BTreeSet<String> = spec.blocking_edge_types();
        let c = Counted::new(&proj, Duration::from_secs(60));
        let (_, admit_ms) = timed(|| {
            for i in &iotas {
                pim_core::admit(&c, &blocking, Some(&spec), &ns, i).unwrap();
            }
        });
        let admit_label_calls = c.json();
        let mut work: Vec<(NodeRecord, NodeRecord)> = Vec::new();
        let (_, reduce_ms) = timed(|| {
            for i in &iotas {
                let base = proj.record(&i.target).unwrap().clone();
                let mut cur = base.clone();
                pim_core::reduce(&mut cur, i, &policy);
                work.push((base, cur));
            }
        });
        let (clone_once, clone_ms) = timed(|| work.clone());
        drop(clone_once);
        let t = Instant::now();
        repo.control("BEGIN TRANSACTION").unwrap();
        for (b, cur) in &work {
            repo.upsert_record(Some(b), cur).unwrap();
        }
        let up_ms = ms(t.elapsed());
        let (_, cm_ms) = timed(|| repo.control("COMMIT").unwrap());
        // Admission reads for other op kinds (one mutation each).
        let mut per_op = serde_json::Map::new();
        let edge_iota = pim_core::build_iota(
            &ns,
            &mut clock,
            Mutation::edge_add(ids[1], ids[0], "blocks", Props::new()),
            0,
        )
        .unwrap();
        let mut p = Props::new();
        p.insert("title".into(), json!("x"));
        let create_iota =
            pim_core::build_iota(&ns, &mut clock, Mutation::create("task", p), 0).unwrap();
        for (name, i) in [("edge_add_blocks", &edge_iota), ("create", &create_iota)] {
            let c = Counted::new(&proj, Duration::from_secs(60));
            let r = pim_core::admit(&c, &blocking, Some(&spec), &ns, i);
            per_op.insert(
                name.into(),
                json!({"calls": c.json(), "admitted": r.is_ok()}),
            );
        }
        out["persist_500_labels"] = json!({
            "admission_reads_500_label_adds": admit_label_calls, "admission_ms_in_memory_projection": admit_ms,
            "rust_load_reduce_ms": reduce_ms, "rust_overlay_clone_ms": clone_ms,
            "native_upsert_statements_ms": up_ms, "native_commit_ms": cm_ms,
            "admission_reads_per_op": per_op});
        out["rss_kb"] = json!(rss_kb());
        out
    }
}
