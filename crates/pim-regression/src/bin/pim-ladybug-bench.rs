//! LadybugDB measurement harness (plan `ladybugdb-option-b`, step
//! `defaults-retirement`), driven by `scripts/bench-ladybug.sh`.
//!
//! Replays the **identical** deterministic 10k-node / 20k-edge issue-app
//! history the pre-retirement SQLite/Rust-reference baseline used (same
//! seed, generator, batch sizes, edge mix, labels and closes; the baseline
//! harness is preserved in the plan's `baseline-native` artifacts and its
//! summary in `scripts/bench-ladybug/baseline-sqlite.json`), on the final
//! LadybugDB paths:
//!
//! ```text
//! pim-ladybug-bench generate <store-dir> <issue.toml>      build the history (native session)
//! pim-ladybug-bench measure  <store-dir> <issue.toml>      cold open, queries, rebuild/verify, appends (in-process native)
//! pim-ladybug-bench owner    <store-dir> <issue.toml> <pim> owner startup + RPC queries/appends (owner path)
//! pim-ladybug-bench owners3  <a> <b> <c> <issue.toml> <pim> three independent owners: idle/active RSS
//! pim-ladybug-bench hold     <store-dir> <issue.toml> <ready-file> <secs>   open in-process and idle
//! ```
//!
//! Output: one JSON object on stdout. Owner processes are started from the
//! explicit `pim` executable (`pim owner serve`, never a PATH lookup) with
//! the caller's `PIM_OWNER_*` environment. Author: James Dixson. MIT.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use pim_core::appspec::readiness::readiness;
use pim_core::{AppSpec, GraphRead, Mutation, Namespace, NodeId, Op, Props, ReplicaId};
use pim_ladybug::{EngineConfig, LadybugStore, Session};
use pim_owner::client::OwnerCommand;
use pim_owner::{Client, ClientOptions, RemoteSession};
use serde_json::{Value, json};

const SEED: u64 = 0x005E_ED0B_2026; // = the baseline's 0x5EED_0B_2026
const NODES: usize = 10_000;
const BLOCKS: usize = 8_000;
const PARENT_CHILD: usize = 2_000;
const WAITS_FOR: usize = 1_000;
const SOFT: usize = 9_000; // related + discovered-from
const BATCH: usize = 100;
const NS: &str = "bench";

/// Deterministic xorshift64* generator (identical to the baseline's).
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

fn ns() -> Namespace {
    Namespace::new(NS)
}

/// Ordered node ids by creation index (`idx` prop), through `GraphRead`.
fn ids_by_index<R: GraphRead + ?Sized>(s: &R) -> Vec<NodeId> {
    let mut v: Vec<(u64, NodeId)> = s
        .nodes_in(&ns())
        .expect("scan nodes")
        .into_iter()
        .map(|n| (n.props.get("idx").and_then(|x| x.as_u64()).unwrap(), n.id))
        .collect();
    v.sort();
    v.into_iter().map(|(_, id)| id).collect()
}

/// The baseline's edge plan, verbatim.
fn plan_edges(rng: &mut Rng) -> Vec<(usize, usize, &'static str)> {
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
        let ty = if rng.below(2) == 0 {
            "related"
        } else {
            "discovered-from"
        };
        if push(&mut edges, a, b, ty) {
            soft += 1;
        }
    }
    assert_eq!(edges.len(), BLOCKS + PARENT_CHILD + WAITS_FOR + SOFT);
    edges
}

/// The product's default engine configuration. `BENCH_BUFFER_POOL_BYTES`
/// overrides only the buffer pool, to characterise the configuration space
/// (the product default is what `scripts/bench-ladybug.sh` measures).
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

fn dir_bytes(p: &Path) -> u64 {
    let Ok(meta) = std::fs::symlink_metadata(p) else {
        return 0;
    };
    if meta.is_dir() {
        std::fs::read_dir(p)
            .map(|rd| rd.flatten().map(|e| dir_bytes(&e.path())).sum())
            .unwrap_or(0)
    } else {
        meta.len()
    }
}

fn live_edges<R: GraphRead + ?Sized>(s: &R) -> usize {
    s.nodes_in(&ns())
        .unwrap()
        .iter()
        .map(|n| s.outgoing(&n.id).unwrap().len())
        .sum()
}

fn generate(dir: &str, issue: &str) -> Value {
    let mut rng = Rng(SEED);
    let t_create = Instant::now();
    let store = LadybugStore::create(dir, &engine()).expect("create new LadybugDB store");
    let create_store_ms = ms(t_create.elapsed());
    let mut s = store
        .session(ReplicaId::new("bench-writer"))
        .expect("session");
    s.set_appspec(Some(spec(issue)));
    let ns = ns();
    let mut phases = BTreeMap::new();
    let mut batch_ms = Vec::new();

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
        if start % 2_000 == 0 {
            eprintln!(
                "progress: create {start} ({:.0} ms elapsed)",
                ms(t.elapsed())
            );
        }
    }
    phases.insert(
        "create_nodes",
        json!({"ms": ms(t.elapsed()), "batches": stats(batch_ms.clone())}),
    );

    let edges = plan_edges(&mut rng);
    let t = Instant::now();
    batch_ms.clear();
    let mut rejected = 0usize;
    for (k, chunk) in edges.chunks(BATCH).enumerate() {
        if k % 20 == 0 {
            eprintln!(
                "progress: edge batch {k} ({:.0} ms elapsed)",
                ms(t.elapsed())
            );
        }
        let muts: Vec<_> = chunk
            .iter()
            .map(|(a, b, ty)| Mutation::edge_add(ids[*a], ids[*b], *ty, Props::new()))
            .collect();
        let tb = Instant::now();
        if s.apply(&ns, muts).is_err() {
            rejected += 1;
            for (a, b, ty) in chunk {
                let _ = s.apply(
                    &ns,
                    vec![Mutation::edge_add(ids[*a], ids[*b], *ty, Props::new())],
                );
            }
        }
        batch_ms.push(ms(tb.elapsed()));
    }
    phases.insert(
        "add_edges",
        json!({"ms": ms(t.elapsed()), "batches": stats(batch_ms.clone()), "batches_with_rejection": rejected}),
    );

    let t = Instant::now();
    for start in (0..NODES).step_by(500) {
        let muts = (start..start + 500)
            .map(|i| {
                Mutation::on(
                    ids[i],
                    Op::LabelAdd {
                        label: format!("p{}", i % 5),
                    },
                )
            })
            .collect();
        s.apply(&ns, muts).expect("labels");
    }
    phases.insert("labels", json!({"ms": ms(t.elapsed())}));
    let t = Instant::now();
    let mut closed = 0;
    for start in (0..NODES).step_by(200) {
        let muts: Vec<_> = (start..start + 200)
            .filter(|i| i % 5 == 0)
            .map(|i| {
                Mutation::on(
                    ids[i],
                    Op::Close {
                        reason: Some("bench".into()),
                    },
                )
            })
            .collect();
        closed += muts.len();
        s.apply(&ns, muts).expect("close");
    }
    phases.insert("closes", json!({"ms": ms(t.elapsed()), "closed": closed}));

    let nodes = s.nodes_in(&ns).unwrap().len();
    let live = live_edges(&s);
    drop(s);
    let events = store.export().expect("export").events().len();
    drop(store);
    json!({
        "mode": "generate",
        "backend": "LadybugDB native session (in-process, exclusive)",
        "fixture": {"seed": format!("{SEED:#x}"), "nodes": NODES, "edges_planned": edges.len(),
                    "blocks": BLOCKS, "parent_child": PARENT_CHILD, "waits_for": WAITS_FOR, "soft": SOFT,
                    "batch": BATCH, "namespace": NS},
        "create_store_ms": create_store_ms,
        "journal_iotas": events,
        "projection_nodes": nodes,
        "live_edges": live,
        "store_bytes": dir_bytes(Path::new(dir)),
        "phases": phases,
    })
}

/// The baseline's query/append workload against any `GraphRead` store.
fn queries<R: GraphRead + ?Sized>(
    s: &R,
    issue: &str,
    sample_n: usize,
    readiness_runs: usize,
    out: &mut serde_json::Map<String, Value>,
) -> (Vec<NodeId>, Rng) {
    let ids = ids_by_index(s);
    let mut rng = Rng(SEED ^ 0xABCD);
    // Draw the baseline's full 10,000-id stream (so the appends that follow
    // continue the identical random stream and append the identical
    // history), but query only the first `sample_n` ids.
    let drawn: Vec<NodeId> = (0..10_000).map(|_| ids[rng.below(ids.len())]).collect();
    let sample = &drawn[..sample_n];
    let suffix = if sample_n == 10_000 {
        "10k".to_string()
    } else {
        sample_n.to_string()
    };

    let t = Instant::now();
    let mut hits = 0;
    for id in sample {
        if s.node(id).unwrap().is_some() {
            hits += 1;
        }
    }
    let point = ms(t.elapsed());
    assert_eq!(hits, sample.len());
    out.insert(
        format!("point_lookup_{suffix}"),
        json!({"total_ms": point, "per_op_us": point * 1000.0 / sample_n as f64}),
    );

    let t = Instant::now();
    let mut adj = 0usize;
    for id in sample {
        adj += s.outgoing(id).unwrap().len() + s.incoming(id).unwrap().len();
    }
    let a = ms(t.elapsed());
    out.insert(
        format!("adjacency_{suffix}"),
        json!({"total_ms": a, "per_op_us": a * 1000.0 / sample_n as f64, "edges_visited": adj}),
    );

    let sp = spec(issue);
    let mut rs = Vec::new();
    let mut ready = 0;
    let mut blocked = 0;
    if readiness_runs == 0 {
        return (ids, rng);
    }
    for _ in 0..readiness_runs {
        let t = Instant::now();
        let r = readiness(&sp, s, &ns()).expect("readiness");
        rs.push(ms(t.elapsed()));
        ready = r.ready_ids().len();
        blocked = r.blocked_ids().len();
    }
    out.insert(
        "readiness_full_namespace".into(),
        json!({"runs": stats(rs), "ready": ready, "blocked": blocked}),
    );
    (ids, rng)
}

/// The baseline's 200 single-set and 50 single-edge appends, continuing
/// the query sampler's random stream exactly as the baseline did (so the
/// 10k-sample `measure` run appends the identical history).
fn appends(
    apply: &mut dyn FnMut(Vec<Mutation>) -> pim_core::Result<()>,
    ids: &[NodeId],
    mut rng: Rng,
    (sets, edges): (usize, usize),
    out: &mut serde_json::Map<String, Value>,
) {
    let mut ap = Vec::new();
    for k in 0..sets {
        let id = ids[rng.below(ids.len())];
        let t = Instant::now();
        apply(vec![Mutation::on(
            id,
            Op::Set {
                field: "title".into(),
                value: json!(format!("edited {k}")),
            },
        )])
        .expect("append set");
        ap.push(ms(t.elapsed()));
    }
    out.insert(format!("incremental_append_set_{sets}"), stats(ap));
    let mut ae = Vec::new();
    for _ in 0..edges {
        let a = ids[rng.below(ids.len())];
        let b = ids[rng.below(ids.len())];
        let t = Instant::now();
        let _ = apply(vec![Mutation::edge_add(a, b, "related", Props::new())]);
        ae.push(ms(t.elapsed()));
    }
    out.insert(format!("incremental_append_edge_{edges}"), stats(ae));
}

fn native_session<'a>(store: &'a LadybugStore, issue: &str, replica: &str) -> Session<'a> {
    let mut s = store.session(ReplicaId::new(replica)).expect("session");
    s.set_appspec(Some(spec(issue)));
    s
}

/// Sample sizes (`BENCH_SAMPLE`, default 10,000 = the baseline's) and
/// repetitions (`BENCH_READINESS_RUNS` default 5, `BENCH_REBUILDS` default
/// 3): the script lowers them to fit its time budget and records them.
fn knob(name: &str, default: usize) -> usize {
    std::env::var(name)
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(default)
}

fn measure(dir: &str, issue: &str) -> Value {
    let mut out = serde_json::Map::new();
    out.insert("mode".into(), json!("measure"));
    out.insert(
        "backend".into(),
        json!(
            "LadybugDB native (in-process, exclusive): journal + indexed graph, no Rust projection"
        ),
    );
    let t = Instant::now();
    let store = LadybugStore::open(dir, &engine()).expect("open existing LadybugDB store");
    let s = native_session(&store, issue, "bench-reader");
    // First read (the cold open includes the engine's lazy page-in).
    let first = s.node(&NodeId::from_bytes([0; 32])).expect("first read");
    assert!(first.is_none());
    out.insert("cold_open_ms".into(), json!(ms(t.elapsed())));
    out.insert(
        "journal_iotas".into(),
        json!(store.export().unwrap().events().len()),
    );
    let sample = knob("BENCH_SAMPLE", 10_000);
    let runs = knob("BENCH_READINESS_RUNS", 5);
    let rebuilds = knob("BENCH_REBUILDS", 3);
    out.insert(
        "knobs".into(),
        json!({"sample": sample, "readiness_runs": runs, "rebuilds": rebuilds}),
    );
    let (ids, rng) = queries(&s, issue, sample, runs, &mut out);
    drop(s);

    let mut rb = Vec::new();
    for _ in 0..rebuilds {
        let t = Instant::now();
        let r = store.rebuild().expect("verified rebuild");
        rb.push(ms(t.elapsed()));
        out.insert("rebuild_events".into(), json!(r.events));
    }
    out.insert("rebuild_from_journal".into(), stats(rb));
    let t = Instant::now();
    let v = store.verify().expect("verify");
    out.insert(
        "verify_ms".into(),
        json!({"ms": ms(t.elapsed()), "events": v.events, "records": v.records}),
    );

    let mut s = native_session(&store, issue, "bench-appender");
    let ns = ns();
    appends(
        &mut |m| s.apply(&ns, m).map(|_| ()),
        &ids,
        rng,
        (200, 50),
        &mut out,
    );
    drop(s);
    out.insert(
        "journal_iotas_after_appends".into(),
        json!(store.export().unwrap().events().len()),
    );
    drop(store);
    out.insert("store_bytes".into(), json!(dir_bytes(Path::new(dir))));
    Value::Object(out)
}

fn owner_opts(pim: &str, replica: &str) -> ClientOptions {
    let mut o = ClientOptions::new(replica);
    o.owner = Some(OwnerCommand::new(PathBuf::from(pim), &["owner", "serve"]).expect("pim exe"));
    o.client = "pim-ladybug-bench".into();
    o.actor = Some("bench".into());
    // Characterisation only: an auto-started owner gets the same buffer
    // pool override as the in-process runs.
    if let Ok(b) = std::env::var("BENCH_BUFFER_POOL_BYTES") {
        o.serve_args = vec!["--buffer-pool-bytes".into(), b];
    }
    o
}

fn rss_kb(pid: u32) -> Option<u64> {
    let out = std::process::Command::new("ps")
        .args(["-o", "rss=", "-p", &pid.to_string()])
        .output()
        .ok()?;
    String::from_utf8_lossy(&out.stdout).trim().parse().ok()
}

fn connect(dir: &str, issue: &str, pim: &str, replica: &str) -> (RemoteSession, u32, f64) {
    let t = Instant::now();
    let mut c = Client::connect(Path::new(dir), owner_opts(pim, replica)).expect("owner connect");
    let connect_ms = ms(t.elapsed());
    let pid = c.status().expect("owner status").pid;
    let s = c.into_session();
    s.set_context(Some(spec(issue)), None)
        .expect("set app context");
    (s, pid, connect_ms)
}

fn owner(dir: &str, issue: &str, pim: &str) -> Value {
    let mut out = serde_json::Map::new();
    out.insert("mode".into(), json!("owner"));
    out.insert(
        "backend".into(),
        json!("LadybugDB through its per-store owner (Unix-socket RPC, one session)"),
    );
    let (mut s, pid, connect_ms) = connect(dir, issue, pim, "bench-owner");
    out.insert("owner_cold_start_connect_ms".into(), json!(connect_ms));
    out.insert("owner_pid".into(), json!(pid));
    // A ping-class request: one point lookup of an absent id.
    let mut ping = Vec::new();
    for _ in 0..200 {
        let t = Instant::now();
        s.node(&NodeId::from_bytes([0; 32])).unwrap();
        ping.push(ms(t.elapsed()));
    }
    out.insert("rpc_round_trip_point_200".into(), stats(ping));
    out.insert("owner_rss_kb_idle".into(), json!(rss_kb(pid)));
    let sample = knob("BENCH_OWNER_SAMPLE", 2_000);
    let runs = knob("BENCH_OWNER_READINESS_RUNS", 3);
    out.insert(
        "knobs".into(),
        json!({"sample": sample, "readiness_runs": runs}),
    );
    let (ids, rng) = queries(&s, issue, sample, runs, &mut out);
    let ns = ns();
    appends(
        &mut |m| s.apply(&ns, m).map(|_| ()),
        &ids,
        rng,
        (200, 50),
        &mut out,
    );
    out.insert("owner_rss_kb_active".into(), json!(rss_kb(pid)));
    // A second client connecting to the live owner (warm).
    let t = Instant::now();
    let (s2, pid2, _) = connect(dir, issue, pim, "bench-owner-2");
    out.insert("owner_warm_connect_ms".into(), json!(ms(t.elapsed())));
    assert_eq!(pid, pid2, "one owner per store");
    drop(s2);
    drop(s);
    Value::Object(out)
}

fn owners3(dirs: &[String], issue: &str, pim: &str) -> Value {
    let mut per = serde_json::Map::new();
    let mut sessions = Vec::new();
    for (i, d) in dirs.iter().enumerate() {
        let (s, pid, connect_ms) = connect(d, issue, pim, &format!("bench-3-{i}"));
        s.node(&NodeId::from_bytes([0; 32])).unwrap();
        sessions.push((d.clone(), s, pid, connect_ms));
    }
    std::thread::sleep(Duration::from_millis(500));
    let mut idle_total = 0;
    for (d, _, pid, connect_ms) in &sessions {
        let kb = rss_kb(*pid).unwrap_or(0);
        idle_total += kb;
        per.insert(
            d.clone(),
            json!({"owner_pid": pid, "connect_ms": connect_ms, "rss_kb_idle": kb}),
        );
    }
    let pids: std::collections::BTreeSet<u32> = sessions.iter().map(|x| x.2).collect();
    assert_eq!(pids.len(), 3, "independent stores have independent owners");
    // Active: the same workload on all three stores concurrently (one
    // client thread per store; independent write queues).
    let t = Instant::now();
    let handles: Vec<_> = sessions
        .into_iter()
        .map(|(d, mut s, pid, _)| {
            let issue = issue.to_string();
            std::thread::spawn(move || {
                let mut out = serde_json::Map::new();
                let tt = Instant::now();
                let sample = knob("BENCH_OWNERS3_SAMPLE", 1_000);
                let runs = knob("BENCH_OWNERS3_READINESS_RUNS", 1);
                out.insert(
                    "knobs".into(),
                    json!({"sample": sample, "readiness_runs": runs}),
                );
                let (ids, rng) = queries(&s, &issue, sample, runs, &mut out);
                let ns = ns();
                let n = knob("BENCH_OWNERS3_APPENDS", 20);
                appends(
                    &mut |m| s.apply(&ns, m).map(|_| ()),
                    &ids,
                    rng,
                    (n, n / 4),
                    &mut out,
                );
                out.insert("workload_ms".into(), json!(ms(tt.elapsed())));
                let kb = rss_kb(pid).unwrap_or(0);
                (d, out, kb, s)
            })
        })
        .collect();
    let mut active_total = 0;
    let mut keep = Vec::new();
    for h in handles {
        let (d, out, kb, s) = h.join().expect("worker");
        active_total += kb;
        let e = per.get_mut(&d).unwrap();
        e["rss_kb_active"] = json!(kb);
        e["workload"] = Value::Object(out);
        keep.push(s);
    }
    json!({
        "mode": "owners3",
        "stores": per,
        "aggregate_rss_kb_idle": idle_total,
        "aggregate_rss_kb_active": active_total,
        "concurrent_workload_wall_ms": ms(t.elapsed()),
    })
}

/// A second store with the identical history: every original event of
/// `src` (exported in one consistent read) imported into a new store at
/// `dst` in one native transaction (never re-stamped), then verified.
fn import(src: &str, dst: &str) -> Value {
    let t = Instant::now();
    let events = LadybugStore::read_export(src, &engine())
        .expect("export source")
        .events();
    let export_ms = ms(t.elapsed());
    let t = Instant::now();
    LadybugStore::create_from_events(dst, &engine(), &events, |_| Ok(()))
        .expect("import into a new store");
    let import_ms = ms(t.elapsed());
    let store = LadybugStore::open(dst, &engine()).expect("open the imported store");
    let t = Instant::now();
    let v = store.verify().expect("verify imported store");
    let verify_ms = ms(t.elapsed());
    let s = store.session(ReplicaId::new("bench-import")).unwrap();
    let nodes = s.nodes_in(&ns()).unwrap().len();
    let live = live_edges(&s);
    drop(s);
    drop(store);
    json!({
        "mode": "import",
        "events": events.len(),
        "export_ms": export_ms,
        "import_one_transaction_ms": import_ms,
        "verify_ms": verify_ms,
        "verified_records": v.records,
        "journal_iotas": events.len(),
        "projection_nodes": nodes,
        "live_edges": live,
        "store_bytes": dir_bytes(Path::new(dst)),
    })
}

fn hold(dir: &str, issue: &str, ready: &str, secs: u64) -> Value {
    let t = Instant::now();
    let store = LadybugStore::open(dir, &engine()).expect("open");
    let s = native_session(&store, issue, "bench-hold");
    let n = s.nodes_in(&ns()).unwrap().len();
    let open_ms = ms(t.elapsed());
    std::fs::write(ready, b"ready").unwrap();
    std::thread::sleep(Duration::from_secs(secs));
    json!({"mode": "hold", "open_and_scan_ms": open_ms, "nodes": n})
}

fn main() {
    let a: Vec<String> = std::env::args().collect();
    let v = match a.get(1).map(String::as_str) {
        Some("generate") if a.len() == 4 => generate(&a[2], &a[3]),
        Some("measure") if a.len() == 4 => measure(&a[2], &a[3]),
        Some("import") if a.len() == 4 => import(&a[2], &a[3]),
        Some("owner") if a.len() == 5 => owner(&a[2], &a[3], &a[4]),
        Some("owners3") if a.len() == 7 => owners3(&a[2..5], &a[5], &a[6]),
        Some("hold") if a.len() == 6 => hold(&a[2], &a[3], &a[4], a[5].parse().unwrap()),
        _ => {
            eprintln!(
                "usage: generate|measure <dir> <issue.toml> | import <src> <dst> | \
                 owner <dir> <issue.toml> <pim> | \
                 owners3 <a> <b> <c> <issue.toml> <pim> | hold <dir> <issue.toml> <ready> <secs>"
            );
            std::process::exit(2);
        }
    };
    println!("{}", serde_json::to_string_pretty(&v).unwrap());
}
