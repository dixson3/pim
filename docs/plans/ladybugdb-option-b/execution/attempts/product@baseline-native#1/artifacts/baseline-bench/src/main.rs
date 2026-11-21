//! Pre-retirement baseline: current SQLite journal + Rust reference
//! Projection on a deterministic 10k-node / 20k-edge issue-app history.
//!
//!   pim-baseline-bench generate <store.db> <issue.toml>   build fixture, time history phases
//!   pim-baseline-bench measure  <store.db> <issue.toml>   cold open, rebuild, queries, appends
//!   pim-baseline-bench memory   <store.db> <issue.toml>   same history replayed into MemoryJournal
//!   pim-baseline-bench hold     <store.db> <issue.toml> <ready-file> <secs>   open and idle
//!
//! Output: one JSON object on stdout. Fixture shape and seed are fixed so the
//! Ladybug run in a later plan step can replay the identical history.
//! Author: James Dixson. MIT.

use std::collections::BTreeMap;
use std::time::{Duration, Instant};

use pim_core::appspec::readiness::readiness;
use pim_core::{AppSpec, Journal, MemoryJournal, Mutation, Namespace, NodeId, Op, Props, ReplicaId, Store};
use pim_sqlite::SqliteJournal;
use serde_json::{Value, json};

const SEED: u64 = 0x5EED_0B_2026;
const NODES: usize = 10_000;
const BLOCKS: usize = 8_000;
const PARENT_CHILD: usize = 2_000;
const WAITS_FOR: usize = 1_000;
const SOFT: usize = 9_000; // related + discovered-from
const BATCH: usize = 100;
const NS: &str = "bench";

/// Deterministic xorshift64* generator.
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

fn stats(mut v: Vec<f64>) -> Value {
    v.sort_by(|a, b| a.partial_cmp(b).unwrap());
    let pct = |p: f64| v[((v.len() as f64 - 1.0) * p).round() as usize];
    json!({"n": v.len(), "p50_ms": pct(0.5), "p95_ms": pct(0.95), "max_ms": v[v.len()-1],
           "mean_ms": v.iter().sum::<f64>() / v.len() as f64})
}

fn spec(path: &str) -> AppSpec {
    AppSpec::load(path).expect("load issue app spec")
}

fn sqlite_store(path: &str, issue: &str) -> (Store<SqliteJournal>, f64) {
    let t = Instant::now();
    let j = SqliteJournal::open_existing(path).expect("open existing sqlite store");
    let s = Store::open(j, ReplicaId::new("bench-reader"))
        .expect("replay")
        .with_appspec(spec(issue));
    (s, ms(t.elapsed()))
}

/// Ordered list of node ids by creation index (ids are content-derived, so
/// recover the order from the `idx` prop).
fn ids_by_index<J: Journal>(s: &Store<J>) -> Vec<NodeId> {
    let ns = Namespace::new(NS);
    let mut v: Vec<(u64, NodeId)> = s
        .nodes(&ns)
        .map(|n| (n.props.get("idx").and_then(|x| x.as_u64()).unwrap(), n.id))
        .collect();
    v.sort();
    v.into_iter().map(|(_, id)| id).collect()
}

fn generate(path: &str, issue: &str) -> Value {
    let ns = Namespace::new(NS);
    let mut rng = Rng(SEED);
    let j = SqliteJournal::create_new(path).expect("create new sqlite store");
    let mut s = Store::new(j, ReplicaId::new("bench-writer")).with_appspec(spec(issue));
    let mut phases = BTreeMap::new();
    let mut batch_ms = Vec::new();

    // Nodes.
    let t = Instant::now();
    let mut ids = Vec::with_capacity(NODES);
    for start in (0..NODES).step_by(BATCH) {
        let muts = (start..start + BATCH)
            .map(|i| {
                let mut p = Props::new();
                p.insert("title".into(), json!(format!("item {i} \"quoted\" λ")));
                p.insert("idx".into(), json!(i));
                p.insert("weight".into(), json!((i as f64) * 0.5));
                Mutation::create(kind_of(i), p).by("bench")
            })
            .collect();
        let tb = Instant::now();
        ids.extend(s.apply(&ns, muts).expect("create batch").created);
        batch_ms.push(ms(tb.elapsed()));
    }
    phases.insert("create_nodes", json!({"ms": ms(t.elapsed()), "batches": stats(batch_ms.clone())}));

    // Edges: blocks (DAG downward within a window), parent-child task->epic,
    // waits-for task->lower task, soft related/discovered-from.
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
    let epics: Vec<usize> = (0..NODES).filter(|i| kind_of(*i) == "epic").collect();
    let tasks: Vec<usize> = (0..NODES).filter(|i| kind_of(*i) == "task").collect();
    while edges.len() < BLOCKS {
        let a = 1 + rng.below(NODES - 1);
        let b = a - 1 - rng.below(a.min(50));
        push(&mut edges, a, b, "blocks");
    }
    let mut pc = 0;
    while pc < PARENT_CHILD {
        let a = tasks[rng.below(tasks.len())];
        let b = epics[rng.below(epics.len())];
        if push(&mut edges, a, b, "parent-child") {
            pc += 1;
        }
    }
    let mut wf = 0;
    while wf < WAITS_FOR {
        let ai = 1 + rng.below(tasks.len() - 1);
        let bi = ai - 1 - rng.below(ai.min(50));
        if push(&mut edges, tasks[ai], tasks[bi], "waits-for") {
            wf += 1;
        }
    }
    let mut soft = 0;
    while soft < SOFT {
        let a = rng.below(NODES);
        let b = rng.below(NODES);
        let ty = if rng.below(2) == 0 { "related" } else { "discovered-from" };
        if push(&mut edges, a, b, ty) {
            soft += 1;
        }
    }
    assert_eq!(edges.len(), BLOCKS + PARENT_CHILD + WAITS_FOR + SOFT);
    let t = Instant::now();
    batch_ms.clear();
    let mut rejected = 0usize;
    for chunk in edges.chunks(BATCH) {
        let muts: Vec<_> = chunk
            .iter()
            .map(|(a, b, ty)| Mutation::edge_add(ids[*a], ids[*b], *ty, Props::new()))
            .collect();
        let tb = Instant::now();
        match s.apply(&ns, muts) {
            Ok(_) => {}
            Err(_) => {
                // Fall back to per-edge admission so the history is
                // deterministic even if a batch contains a rejected edge.
                rejected += 1;
                for (a, b, ty) in chunk {
                    let _ = s.apply(&ns, vec![Mutation::edge_add(ids[*a], ids[*b], *ty, Props::new())]);
                }
            }
        }
        batch_ms.push(ms(tb.elapsed()));
    }
    phases.insert("add_edges", json!({"ms": ms(t.elapsed()), "batches": stats(batch_ms.clone()), "batches_with_rejection": rejected}));

    // Priority labels and closes.
    let t = Instant::now();
    for start in (0..NODES).step_by(500) {
        let muts = (start..start + 500)
            .map(|i| Mutation::on(ids[i], Op::LabelAdd { label: format!("p{}", i % 5) }))
            .collect();
        s.apply(&ns, muts).expect("labels");
    }
    phases.insert("labels", json!({"ms": ms(t.elapsed())}));
    let t = Instant::now();
    let mut closed = 0;
    for start in (0..NODES).step_by(200) {
        let muts: Vec<_> = (start..start + 200)
            .filter(|i| i % 5 == 0)
            .map(|i| Mutation::on(ids[i], Op::Close { reason: Some("bench".into()) }))
            .collect();
        closed += muts.len();
        s.apply(&ns, muts).expect("close");
    }
    phases.insert("closes", json!({"ms": ms(t.elapsed()), "closed": closed}));

    let live_edges: usize = s.nodes(&ns).map(|n| n.edges_out.len()).sum();
    json!({
        "mode": "generate",
        "fixture": {"seed": format!("{SEED:#x}"), "nodes": NODES, "edges_planned": edges.len(),
                    "blocks": BLOCKS, "parent_child": PARENT_CHILD, "waits_for": WAITS_FOR, "soft": SOFT,
                    "batch": BATCH, "namespace": NS},
        "journal_iotas": s.journal().len().unwrap(),
        "projection_nodes": s.projection().len(),
        "live_edges": live_edges,
        "phases": phases,
    })
}

fn queries<J: Journal>(s: &mut Store<J>, issue: &str, out: &mut serde_json::Map<String, Value>) {
    let ns = Namespace::new(NS);
    let ids = ids_by_index(s);
    let mut rng = Rng(SEED ^ 0xABCD);
    let sample: Vec<NodeId> = (0..10_000).map(|_| ids[rng.below(ids.len())]).collect();

    let t = Instant::now();
    let mut hits = 0;
    for id in &sample {
        if s.get(id).is_some() {
            hits += 1;
        }
    }
    let point = ms(t.elapsed());
    assert_eq!(hits, sample.len());
    out.insert("point_lookup_10k".into(), json!({"total_ms": point, "per_op_us": point * 1000.0 / 10_000.0}));

    let t = Instant::now();
    let mut adj = 0usize;
    for id in &sample {
        adj += s.projection().edges_out(id).count() + s.projection().edges_in(id).count();
    }
    let a = ms(t.elapsed());
    out.insert("adjacency_10k".into(), json!({"total_ms": a, "per_op_us": a * 1000.0 / 10_000.0, "edges_visited": adj}));

    let sp = spec(issue);
    let mut rs = Vec::new();
    let mut ready = 0;
    let mut blocked = 0;
    for _ in 0..5 {
        let t = Instant::now();
        let r = readiness(&sp, s.projection(), &ns);
        rs.push(ms(t.elapsed()));
        ready = r.ready_ids().len();
        blocked = r.blocked_ids().len();
    }
    out.insert("readiness_full_namespace".into(), json!({"runs": stats(rs), "ready": ready, "blocked": blocked}));

    let mut rb = Vec::new();
    for _ in 0..3 {
        let t = Instant::now();
        s.rebuild().expect("rebuild");
        rb.push(ms(t.elapsed()));
    }
    out.insert("rebuild_from_journal".into(), stats(rb));

    let mut ap = Vec::new();
    for k in 0..200 {
        let id = ids[rng.below(ids.len())];
        let t = Instant::now();
        s.apply(&ns, vec![Mutation::on(id, Op::Set { field: "title".into(), value: json!(format!("edited {k}")) })])
            .expect("append set");
        ap.push(ms(t.elapsed()));
    }
    out.insert("incremental_append_set_200".into(), stats(ap));
    let mut ae = Vec::new();
    for _ in 0..50 {
        let a = ids[rng.below(ids.len())];
        let b = ids[rng.below(ids.len())];
        let t = Instant::now();
        let _ = s.apply(&ns, vec![Mutation::edge_add(a, b, "related", Props::new())]);
        ae.push(ms(t.elapsed()));
    }
    out.insert("incremental_append_edge_50".into(), stats(ae));
}

fn measure(path: &str, issue: &str) -> Value {
    let (mut s, open_ms) = sqlite_store(path, issue);
    let mut out = serde_json::Map::new();
    out.insert("mode".into(), json!("measure"));
    out.insert("backend".into(), json!("sqlite journal + Rust reference projection"));
    out.insert("cold_open_replay_ms".into(), json!(open_ms));
    out.insert("journal_iotas".into(), json!(s.journal().len().unwrap()));
    queries(&mut s, issue, &mut out);
    Value::Object(out)
}

fn memory(path: &str, issue: &str) -> Value {
    let (s, _) = sqlite_store(path, issue);
    let mut mj = MemoryJournal::new();
    for ns in s.journal().namespaces().expect("namespaces") {
        let iotas = s.journal().replay(&ns).expect("replay namespace");
        mj.append(&ns, &iotas).expect("append");
    }
    let t = Instant::now();
    let mut m = Store::open(mj, ReplicaId::new("bench-mem")).expect("replay").with_appspec(spec(issue));
    let open_ms = ms(t.elapsed());
    assert_eq!(m.projection(), s.projection(), "memory replay equals sqlite replay");
    drop(s);
    let mut out = serde_json::Map::new();
    out.insert("mode".into(), json!("memory"));
    out.insert("backend".into(), json!("MemoryJournal + Rust reference projection"));
    out.insert("replay_ms".into(), json!(open_ms));
    queries(&mut m, issue, &mut out);
    Value::Object(out)
}

fn hold(path: &str, issue: &str, ready: &str, secs: u64) -> Value {
    let (s, open_ms) = sqlite_store(path, issue);
    std::fs::write(ready, b"ready").unwrap();
    std::thread::sleep(Duration::from_secs(secs));
    json!({"mode": "hold", "open_ms": open_ms, "nodes": s.projection().len()})
}

fn main() {
    let a: Vec<String> = std::env::args().collect();
    let v = match a.get(1).map(String::as_str) {
        Some("generate") => generate(&a[2], &a[3]),
        Some("measure") => measure(&a[2], &a[3]),
        Some("memory") => memory(&a[2], &a[3]),
        Some("hold") => hold(&a[2], &a[3], &a[4], a[5].parse().unwrap()),
        _ => {
            eprintln!("usage: generate|measure|memory|hold <store.db> <issue.toml> [...]");
            std::process::exit(2);
        }
    };
    println!("{}", serde_json::to_string_pretty(&v).unwrap());
}
