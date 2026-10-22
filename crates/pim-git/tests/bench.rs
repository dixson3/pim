//! Issue 2.6: storage benchmark. Ignored by default; run in release mode:
//!
//! ```sh
//! cargo test -p pim-git --release --test bench -- --ignored --nocapture
//! ```
//!
//! Workload per backend (memory baseline, sqlite file, git bare repo), all
//! in tempfile directories:
//!
//! * create 10,000 nodes and 20,000 edges via `Store::apply` in batches of
//!   [`BATCH`] mutations (one journal append = one sqlite transaction = one
//!   git WAL commit per batch);
//! * [`SINGLES`] single-iota appends straight to the journal (per-append
//!   backend latency, without `Store::apply`'s projection clone);
//! * cold rebuild (`Store::open` on a fresh handle);
//! * point read (`Store::get`) of every node, from the rebuilt projection;
//! * 5-deep DAG walk over `child` edges (63 nodes) from 1,000 roots.
//!
//! Prints a markdown table; the numbers in ADR 0006 come from it.

use std::collections::VecDeque;
use std::path::Path;
use std::time::{Duration, Instant};

use pim_core::{
    Iota, Journal, MemoryJournal, Mutation, Namespace, NodeId, Op, Props, ReplicaId, Store,
};
use pim_git::GitJournal;
use pim_sqlite::SqliteJournal;

const NODES: usize = 10_000;
const BATCH: usize = 500;
const SINGLES: usize = 200;
const WALK_DEPTH: usize = 5;
const WALK_ROOTS: usize = 1_000;

fn ns() -> Namespace {
    Namespace::new("bench")
}

fn ms(d: Duration) -> f64 {
    d.as_secs_f64() * 1e3
}

/// The edge list: a binary `child` tree (9,999 edges), a `relates` edge per
/// node (10,000) and one `see_also` edge: 20,000 total.
fn edges(n: usize) -> Vec<(usize, usize, &'static str)> {
    let mut out = Vec::with_capacity(2 * n);
    for i in 1..n {
        out.push(((i - 1) / 2, i, "child"));
    }
    for i in 0..n {
        out.push((i, (i * 7 + 13) % n, "relates"));
    }
    out.push((0, n - 1, "see_also"));
    out
}

struct Row {
    backend: &'static str,
    create_nodes: f64,
    create_edges: f64,
    single_append: f64,
    rebuild: f64,
    rebuild_after_singles: f64,
    point_read_ns: f64,
    walk_us: f64,
    walk_nodes: usize,
    disk_mb: Option<f64>,
}

fn walk(store: &Store<impl Journal>, root: NodeId) -> usize {
    let mut seen = 1;
    let mut queue = VecDeque::from([(root, 0)]);
    while let Some((id, depth)) = queue.pop_front() {
        if depth == WALK_DEPTH {
            continue;
        }
        for e in store.projection().edges_out(&id) {
            if e.ty == "child" {
                seen += 1;
                queue.push_back((e.to, depth + 1));
            }
        }
    }
    seen
}

fn dir_size(path: &Path) -> u64 {
    if path.is_file() {
        return path.metadata().map(|m| m.len()).unwrap_or(0);
    }
    std::fs::read_dir(path)
        .map(|rd| rd.flatten().map(|e| dir_size(&e.path())).sum())
        .unwrap_or(0)
}

/// Run the workload. `open` returns a fresh handle on the same storage
/// (for the raw appends and the cold rebuild); `disk` is what to measure.
fn run<J: Journal>(
    backend: &'static str,
    journal: J,
    open: impl Fn() -> J,
    disk: Option<&Path>,
) -> Row {
    let ns = ns();
    let mut store = Store::new(journal, ReplicaId::new("bench"));

    let t = Instant::now();
    let mut ids = Vec::with_capacity(NODES);
    for chunk in (0..NODES).collect::<Vec<_>>().chunks(BATCH) {
        let muts = chunk
            .iter()
            .map(|i| {
                Mutation::create(
                    "issue",
                    Props::from([("title".into(), serde_json::json!(format!("node {i}")))]),
                )
            })
            .collect();
        ids.extend(store.apply(&ns, muts).unwrap().created);
    }
    let create_nodes = ms(t.elapsed());

    let edge_list = edges(NODES);
    assert_eq!(edge_list.len(), 2 * NODES);
    let t = Instant::now();
    for chunk in edge_list.chunks(BATCH) {
        let muts = chunk
            .iter()
            .map(|(f, to, ty)| Mutation::edge_add(ids[*f], ids[*to], *ty, Props::new()))
            .collect();
        store.apply(&ns, muts).unwrap();
    }
    let create_edges = ms(t.elapsed());
    let live = store.projection().clone();
    let lamport = store.clock().lamport();

    let t = Instant::now();
    let reopened = Store::open(open(), ReplicaId::new("bench")).unwrap();
    let rebuild = ms(t.elapsed());
    assert_eq!(reopened.projection(), &live, "{backend}: rebuild == live");

    let t = Instant::now();
    let mut hits = 0;
    for id in &ids {
        hits += usize::from(reopened.get(id).is_some());
    }
    let point_read_ns = t.elapsed().as_secs_f64() * 1e9 / ids.len() as f64;
    assert_eq!(hits, NODES);

    let t = Instant::now();
    let mut walk_nodes = 0;
    for root in ids.iter().take(WALK_ROOTS) {
        walk_nodes = walk_nodes.max(walk(&reopened, *root));
    }
    let walk_us = t.elapsed().as_secs_f64() * 1e6 / WALK_ROOTS as f64;
    assert_eq!(walk_nodes, 63, "root 0 reaches 1+2+4+8+16+32 nodes");

    // Per-append latency of the journal itself.
    let mut raw = open();
    let t = Instant::now();
    for (k, target) in ids.iter().take(SINGLES).enumerate() {
        let iota = Iota {
            lamport: lamport + 1 + k as u64,
            replica: ReplicaId::new("bench"),
            at: 1_700_000_000_000,
            ns: ns.clone(),
            target: *target,
            by: None,
            op: Op::Comment {
                body: format!("single {k}"),
            },
        };
        raw.append(&ns, &[iota]).unwrap();
    }
    let single_append = ms(t.elapsed()) / SINGLES as f64;

    let t = Instant::now();
    let after = Store::open(open(), ReplicaId::new("bench")).unwrap();
    let rebuild_after_singles = ms(t.elapsed());
    assert_eq!(after.projection().len(), NODES);

    Row {
        backend,
        create_nodes,
        create_edges,
        single_append,
        rebuild,
        rebuild_after_singles,
        point_read_ns,
        walk_us,
        walk_nodes,
        disk_mb: disk.map(|p| dir_size(p) as f64 / 1e6),
    }
}

#[test]
#[ignore = "benchmark; run with --release -- --ignored --nocapture"]
fn bench_storage_backends() {
    let dir = tempfile::tempdir().unwrap();
    let mut rows = Vec::new();

    // Memory: `open` hands out a clone of the journal as it was when the
    // store was created (empty), so only measure what is meaningful there.
    {
        let mut store = Store::new(MemoryJournal::new(), ReplicaId::new("bench"));
        let ns = ns();
        let t = Instant::now();
        let mut ids = Vec::new();
        for chunk in (0..NODES).collect::<Vec<_>>().chunks(BATCH) {
            let muts = chunk
                .iter()
                .map(|i| {
                    Mutation::create(
                        "issue",
                        Props::from([("title".into(), serde_json::json!(format!("node {i}")))]),
                    )
                })
                .collect();
            ids.extend(store.apply(&ns, muts).unwrap().created);
        }
        let create_nodes = ms(t.elapsed());
        let t = Instant::now();
        for chunk in edges(NODES).chunks(BATCH) {
            let muts = chunk
                .iter()
                .map(|(f, to, ty)| Mutation::edge_add(ids[*f], ids[*to], *ty, Props::new()))
                .collect();
            store.apply(&ns, muts).unwrap();
        }
        let create_edges = ms(t.elapsed());
        let t = Instant::now();
        let reopened = Store::open(store.journal().clone(), ReplicaId::new("bench")).unwrap();
        let rebuild = ms(t.elapsed());
        let t = Instant::now();
        for id in &ids {
            assert!(reopened.get(id).is_some());
        }
        let point_read_ns = t.elapsed().as_secs_f64() * 1e9 / ids.len() as f64;
        let t = Instant::now();
        let mut walk_nodes = 0;
        for root in ids.iter().take(WALK_ROOTS) {
            walk_nodes = walk_nodes.max(walk(&reopened, *root));
        }
        let walk_us = t.elapsed().as_secs_f64() * 1e6 / WALK_ROOTS as f64;
        rows.push(Row {
            backend: "memory",
            create_nodes,
            create_edges,
            single_append: f64::NAN,
            rebuild,
            rebuild_after_singles: f64::NAN,
            point_read_ns,
            walk_us,
            walk_nodes,
            disk_mb: None,
        });
    }

    let db = dir.path().join("bench.sqlite");
    rows.push(run(
        "sqlite",
        SqliteJournal::open(&db).unwrap(),
        || SqliteJournal::open(&db).unwrap(),
        Some(&db),
    ));
    // WAL-mode side files count too.
    if let Some(row) = rows.last_mut() {
        let side: u64 = ["bench.sqlite-wal", "bench.sqlite-shm"]
            .iter()
            .map(|f| dir_size(&dir.path().join(f)))
            .sum();
        row.disk_mb = row.disk_mb.map(|mb| mb + side as f64 / 1e6);
    }

    let repo = dir.path().join("bench.git");
    rows.push(run(
        "git",
        GitJournal::init_bare(&repo).unwrap(),
        || GitJournal::open(&repo).unwrap(),
        Some(&repo),
    ));

    // Git with a snapshot at the head: rebuild decodes one CBOR blob.
    let t = Instant::now();
    GitJournal::open(&repo).unwrap().snapshot(&ns()).unwrap();
    let snapshot_ms = ms(t.elapsed());
    let t = Instant::now();
    let snap = Store::open(GitJournal::open(&repo).unwrap(), ReplicaId::new("b")).unwrap();
    let snap_rebuild = ms(t.elapsed());
    assert_eq!(snap.projection().len(), NODES);
    let wal_commits = GitJournal::open(&repo)
        .unwrap()
        .event_ids(&ns())
        .unwrap()
        .len();

    println!(
        "\n{NODES} nodes / {} edges, batch {BATCH}, {SINGLES} single appends, walk depth {WALK_DEPTH} x {WALK_ROOTS} roots\n",
        2 * NODES
    );
    println!(
        "| backend | create 10k nodes (ms) | create 20k edges (ms) | single append (ms/op) | cold rebuild (ms) | rebuild after +{SINGLES} singles (ms) | point read (ns/op) | 5-deep walk (us/walk, {} nodes) | on disk (MB) |",
        rows[0].walk_nodes
    );
    println!("|---|---|---|---|---|---|---|---|---|");
    for r in &rows {
        println!(
            "| {} | {:.1} | {:.1} | {} | {:.1} | {} | {:.0} | {:.1} | {} |",
            r.backend,
            r.create_nodes,
            r.create_edges,
            fmt_opt(r.single_append, 3),
            r.rebuild,
            fmt_opt(r.rebuild_after_singles, 1),
            r.point_read_ns,
            r.walk_us,
            r.disk_mb.map_or("-".into(), |mb| format!("{mb:.1}")),
        );
    }
    println!(
        "\ngit: {wal_commits} WAL commits; snapshot write {snapshot_ms:.1} ms; cold rebuild from snapshot {snap_rebuild:.1} ms"
    );
}

fn fmt_opt(v: f64, prec: usize) -> String {
    if v.is_nan() {
        "-".into()
    } else {
        format!("{v:.prec$}")
    }
}
