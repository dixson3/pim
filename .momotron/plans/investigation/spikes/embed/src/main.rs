//! Spike: embed PIM in a tokio program the way an agent harness would.
//! 1. one shared handle behind a mutex, used from async tasks
//! 2. one handle per worker thread on the same EDN file (lock contention)
//! 3. drop everything with claims outstanding, reopen, resume
use std::collections::BTreeMap;
use std::path::Path;
use std::sync::{Arc, Mutex};
use std::time::Instant;

use pim_node::facade::{OpenOpts, Pim};
use serde_json::{Value, json};

fn kv(pairs: &[(&str, &str)]) -> BTreeMap<String, String> {
    pairs.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect()
}

fn open(dir: &Path, actor: &str, create: bool) -> pim_core::Result<Pim> {
    Pim::open(
        &format!("edn:{}", dir.join("store.edn").display()),
        Some("work"),
        OpenOpts { actor: Some(actor.into()), create, cwd: Some(dir.into()), ..Default::default() },
    )
}

fn ready_ids(pim: &mut Pim) -> Vec<String> {
    let data = pim.run("ready", &kv(&[]), None).unwrap();
    data["ready"].as_array().unwrap().iter().map(|n| n["id"].as_str().unwrap().to_string()).collect()
}

fn title(pim: &mut Pim, id: &str) -> String {
    pim.verb("node_show", json!({"id": id})).unwrap()["node"]["props"]["title"].as_str().unwrap().to_string()
}

fn assert_send<T: Send>() {}

#[tokio::main(flavor = "multi_thread", worker_threads = 4)]
async fn main() {
    assert_send::<Pim>();
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path().to_path_buf();

    // ---- session 1: build the graph
    let mut pim = open(&dir, "orchestrator", true).unwrap();
    pim.init(dir.to_str().unwrap(), "issue", json!({})).unwrap();
    let mk = |pim: &mut Pim, t: &str, needs: Option<&str>| -> String {
        let mut a = kv(&[("title", t)]);
        if let Some(n) = needs { a.insert("needs".into(), n.into()); }
        pim.run("create", &a, None).unwrap()["node"]["id"].as_str().unwrap().to_string()
    };
    let design = mk(&mut pim, "design", None);
    let cases: Vec<String> = (1..=8).map(|i| mk(&mut pim, &format!("case-{i}"), Some(&design))).collect();
    let report = mk(&mut pim, "report", Some(&cases[0]));
    for c in &cases[1..] {
        // extra blockers on the report
        let r = pim.verb("edge_add", json!({"from": report, "type": "blocks", "to": c}));
        if let Err(e) = &r { println!("edge_add shape error: [{}] {e}", e.code()); }
    }
    assert_eq!(ready_ids(&mut pim), vec![design.clone()]);
    pim.run("claim", &kv(&[("id", &design)]), None).unwrap();
    pim.run("close", &kv(&[("id", &design), ("reason", "done")]), None).unwrap();
    let fanout = ready_ids(&mut pim);
    println!("after design closes, ready fan-out = {} (expect 8)", fanout.len());

    // ---- A: one shared handle behind a mutex, async workers via spawn_blocking
    let shared = Arc::new(Mutex::new(pim));
    let mut joins = vec![];
    for w in 0..4 {
        let shared = shared.clone();
        joins.push(tokio::spawn(async move {
            let actor = format!("worker-a{w}");
            let mut won = vec![];
            for _ in 0..2 {
                let (shared, actor2) = (shared.clone(), actor.clone());
                let got = tokio::task::spawn_blocking(move || {
                    let mut pim = shared.lock().unwrap();
                    for id in ready_ids(&mut pim) {
                        // skip tasks already in progress: ready lists them? record what happens
                        match pim.run("claim", &kv(&[("id", &id)]), Some(&actor2)) {
                            Ok(_) => return Some(id),
                            Err(e) => { if e.code() != "conflict" { panic!("{e}") } }
                        }
                    }
                    None
                }).await.unwrap();
                if let Some(id) = got { won.push(id); tokio::task::yield_now().await; }
            }
            (actor, won)
        }));
    }
    let mut claimed_a: Vec<(String, Vec<String>)> = vec![];
    for j in joins { claimed_a.push(j.await.unwrap()); }
    let total: usize = claimed_a.iter().map(|(_, v)| v.len()).sum();
    let mut all: Vec<&String> = claimed_a.iter().flat_map(|(_, v)| v).collect();
    all.sort(); all.dedup();
    println!("A shared-handle: {total} claims, {} distinct (expect 8/8)", all.len());

    // release them again so phase B can race for them
    {
        let mut pim = shared.lock().unwrap();
        for (actor, ids) in &claimed_a { for id in ids {
            pim.run("unclaim", &kv(&[("id", id)]), Some(actor)).unwrap();
        } }
    }
    drop(shared);

    // ---- B: one handle per OS thread, same EDN file, racing claims
    let t0 = Instant::now();
    let mut threads = vec![];
    for w in 0..8 {
        let dir = dir.clone();
        threads.push(std::thread::spawn(move || {
            let actor = format!("worker-b{w}");
            let mut pim = open(&dir, &actor, false).unwrap();
            let (mut won, mut conflicts, mut other) = (vec![], 0, vec![]);
            loop {
                let ready = ready_ids(&mut pim);
                if ready.is_empty() { break; }
                let mut progressed = false;
                for id in ready {
                    match pim.run("claim", &kv(&[("id", &id)]), Some(&actor)) {
                        Ok(_) => { won.push(id); progressed = true; break; }
                        Err(e) if e.code() == "conflict" => conflicts += 1,
                        Err(e) => other.push(format!("[{}] {e}", e.code())),
                    }
                }
                if !progressed { break; }
            }
            (actor, won, conflicts, other)
        }));
    }
    let results: Vec<_> = threads.into_iter().map(|t| t.join().unwrap()).collect();
    let total: usize = results.iter().map(|r| r.1.len()).sum();
    let mut all: Vec<&String> = results.iter().flat_map(|r| &r.1).collect();
    all.sort(); all.dedup();
    let conflicts: usize = results.iter().map(|r| r.2).sum();
    let other: Vec<&String> = results.iter().flat_map(|r| &r.3).collect();
    println!("B per-thread handles: {total} claims, {} distinct (expect 8/8), {conflicts} conflicts, other errors {other:?}, {:?}", all.len(), t0.elapsed());

    // half the workers finish; the rest "crash" holding claims
    let mut closed = 0;
    for (i, (actor, won, _, _)) in results.iter().enumerate() {
        if i % 2 == 0 {
            let mut pim = open(&dir, actor, false).unwrap();
            for id in won { pim.run("close", &kv(&[("id", id), ("reason", "ok")]), Some(actor)).unwrap(); closed += 1; }
        }
    }
    println!("session 1 ends: {closed} closed, {} still claimed, nothing held open", 8 - closed);

    // ---- session 2: reopen and resume
    let mut pim = open(&dir, "orchestrator", false).unwrap();
    let inflight = pim.verb("node_list", json!({"status": "in_progress"})).unwrap();
    let nodes = inflight["nodes"].as_array().cloned().unwrap_or_default();
    println!("session 2 finds {} in-progress tasks with assignees: {:?}", nodes.len(),
        nodes.iter().map(|n| n["props"]["assignee"].as_str().unwrap_or("?").to_string()).collect::<Vec<_>>());
    println!("ready while claims are outstanding: {:?}", ready_ids(&mut pim).len());
    for n in &nodes {
        let (id, who) = (n["id"].as_str().unwrap(), n["props"]["assignee"].as_str().unwrap());
        // the same actor re-claims (idempotent?) and finishes
        let re = pim.run("claim", &kv(&[("id", id)]), Some(who));
        if let Err(e) = &re { println!("re-claim by owner: [{}] {e}", e.code()); }
        // a different actor cannot close it? record
        let steal = pim.run("close", &kv(&[("id", id), ("reason", "stolen")]), Some("intruder"));
        match steal { Ok(_) => println!("NOTE: another actor closed a claimed task"), Err(e) => {
            println!("close by non-owner refused: [{}]", e.code());
            pim.run("close", &kv(&[("id", id), ("reason", "resumed")]), Some(who)).unwrap();
        } }
    }
    let r = ready_ids(&mut pim);
    println!("then ready = {:?}", r.iter().map(|id| title(&mut pim, id)).collect::<Vec<_>>());
    pim.run("claim", &kv(&[("id", &report)]), None).unwrap();
    pim.run("close", &kv(&[("id", &report), ("reason", "done")]), None).unwrap();
    let open_left = pim.verb("node_list", json!({"open": true})).unwrap();
    println!("open nodes left: {}", open_left["nodes"].as_array().map(|a| a.len()).unwrap_or(999));
    let size = std::fs::metadata(dir.join("store.edn")).unwrap().len();
    println!("store.edn = {size} bytes; last_command receipt on edn = {:?}", pim.last_command().is_some());

    // ---- latency: per-call open cost as the journal grows
    let t = Instant::now();
    for i in 0..300 { pim.run("create", &kv(&[("title", &format!("bulk-{i}"))]), None).unwrap(); }
    let create_ms = t.elapsed().as_millis() as f64 / 300.0;
    let t = Instant::now();
    for _ in 0..20 { ready_ids(&mut pim); }
    let ready_ms = t.elapsed().as_millis() as f64 / 20.0;
    let size = std::fs::metadata(dir.join("store.edn")).unwrap().len();
    println!("after 300 more tasks: store.edn = {size} bytes, create = {create_ms:.1} ms/op, ready = {ready_ms:.1} ms/op");
    let _: Value = json!(null);
}
