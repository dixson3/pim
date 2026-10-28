//! plan-009 shipped-baseline probes (pim-core, MemoryJournal). Bundle-local source: run.sh copies
//! this file into a DISPOSABLE `git archive` export of the pinned baseline commit as
//! `crates/pim-core/tests/plan009_core.rs`. It is never installed into the production tree.
//! Each test prints one `PLAN009-OBS <json>` line; run.sh collects them into evidence/baseline.json.
//! Observations are recorded, not judged: the oracle comparison happens in the aggregator.
use pim_core::appspec::readiness::{readiness, ReadinessReport};
use pim_core::{
    AppSpec, Edge, EdgeId, Iota, Journal, Materializer, MemoryJournal, MergeTable, Mutation, Namespace, NodeId, Op,
    Projection, Props, ReplicaId, Store,
};
use serde_json::{json, Value};

const ISSUE: &str = include_str!("../../../apps/issue.toml");

fn spec() -> AppSpec {
    AppSpec::from_toml(ISSUE).unwrap()
}
fn store(r: &str) -> Store<MemoryJournal> {
    Store::new(MemoryJournal::new(), ReplicaId::new(r))
}
fn mk(s: &mut Store<MemoryJournal>, ns: &Namespace, title: &str) -> NodeId {
    let mut p = Props::new();
    p.insert("title".into(), json!(title));
    s.apply(ns, vec![Mutation::create("task", p)]).unwrap().created[0]
}
fn mk_kind(s: &mut Store<MemoryJournal>, ns: &Namespace, kind: &str, title: &str) -> NodeId {
    let mut p = Props::new();
    p.insert("title".into(), json!(title));
    s.apply(ns, vec![Mutation::create(kind, p)]).unwrap().created[0]
}
fn edge(s: &mut Store<MemoryJournal>, ns: &Namespace, a: NodeId, b: NodeId, ty: &str) -> EdgeId {
    s.apply(ns, vec![Mutation::edge_add(a, b, ty, Props::new())]).unwrap();
    s.projection().edges_out(&a).filter(|e| e.to == b && e.ty == ty).last().unwrap().id
}
fn names(r: &ReadinessReport, map: &[(&str, NodeId)]) -> Vec<String> {
    let mut v: Vec<String> = r
        .ready_ids()
        .iter()
        .filter_map(|id| map.iter().find(|(_, n)| n == id).map(|(k, _)| k.to_string()))
        .collect();
    v.sort();
    v
}
fn obs(probe: &str, scenario: &str, v: Value) {
    println!("PLAN009-OBS {}", json!({"probe": probe, "scenario": scenario, "obs": v}));
}
fn err_code<T>(r: pim_core::Result<T>) -> String {
    match r {
        Ok(_) => "ok".into(),
        Err(e) => e.code().into(),
    }
}
/// Union of two replica journals for `ns`, deduplicated, folded in the given order.
fn merged(streams: &[Vec<Iota>], reverse: bool) -> Projection {
    let mut all: Vec<Iota> = Vec::new();
    for s in streams {
        for i in s {
            if !all.contains(i) {
                all.push(i.clone());
            }
        }
    }
    pim_core::journal::sort_iotas(&mut all);
    if reverse {
        all.reverse();
    }
    let mut p = Projection::new();
    for i in &all {
        p.fold(i, &MergeTable::new());
    }
    p
}

#[test]
fn b01_tombstone_unfinished_prerequisite() {
    let ns = Namespace::default();
    let mut s = store("b01");
    let (a, d, c) = (mk(&mut s, &ns, "A"), mk(&mut s, &ns, "D"), mk(&mut s, &ns, "C"));
    edge(&mut s, &ns, a, d, "blocks");
    edge(&mut s, &ns, d, c, "related");
    let before_blocked = readiness(&spec(), s.projection(), &ns).is_blocked(&a);
    let n0 = s.journal().len();
    s.apply(&ns, vec![Mutation::on(d, Op::Tombstone)]).unwrap();
    let r = readiness(&spec(), s.projection(), &ns);
    let blocking_edge_live = s.projection().edges_out(&a).any(|e| e.to == d && e.ty == "blocks");
    let dn = s.projection().get(&d).unwrap().clone();
    let out_id = s.projection().edges_out(&d).next().unwrap().id;
    let mut rev = Projection::new();
    for i in s.journal().replay(&ns).unwrap().iter().rev() {
        rev.fold(i, &MergeTable::new());
    }
    obs("B-01", "S-F01-01", json!({
        "A_blocked_before": before_blocked, "A_ready_after": r.is_ready(&a),
        "journal_records_added": s.journal().len() - n0,
        "edge_remove_records": s.journal().replay(&ns).unwrap().iter().filter(|i| matches!(i.op, Op::EdgeRemove{..})).count(),
        "blocking_edge_still_live": blocking_edge_live,
        "D_status": dn.status, "D_closed_at_none": dn.closed_at.is_none(), "D_tombstoned": dn.tombstoned,
        "D_edges_in": s.projection().edges_in(&d).count(), "D_edges_out": s.projection().edges_out(&d).count(),
        "release_mechanism": if r.is_ready(&a) && blocking_edge_live { "tombstone-satisfaction" } else { "other" },
        "reverse_fold_equal": &rev == s.projection(),
        "outgoing_cleanup_after_tombstone": err_code(s.apply(&ns, vec![Mutation::on(d, Op::EdgeRemove{ id: out_id })])),
    }));
}

#[test]
fn b02_tombstone_completed_prerequisite() {
    let ns = Namespace::default();
    let mut s = store("b02");
    let (a, d) = (mk(&mut s, &ns, "A"), mk(&mut s, &ns, "D"));
    edge(&mut s, &ns, a, d, "blocks");
    s.apply(&ns, vec![Mutation::on(d, Op::Close { reason: Some("done".into()) })]).unwrap();
    let before = readiness(&spec(), s.projection(), &ns).is_ready(&a);
    s.apply(&ns, vec![Mutation::on(d, Op::Tombstone)]).unwrap();
    let r = readiness(&spec(), s.projection(), &ns);
    let dn = s.projection().get(&d).unwrap().clone();
    obs("B-02", "S-F01-02", json!({
        "A_ready_before": before, "A_ready_after": r.is_ready(&a), "D_status_after": dn.status,
        "D_close_reason": dn.close_reason, "frontier": names(&r, &[("A", a), ("D", d)]),
    }));
}

#[test]
fn b03_cross_namespace_incoming() {
    let (na, nb) = (Namespace::new("a"), Namespace::new("b"));
    let mut s = store("b03");
    let x = mk(&mut s, &na, "X");
    let d = mk(&mut s, &nb, "D");
    let id = edge(&mut s, &na, x, d, "blocks");
    let before = s.projection().clone();
    let n0 = s.journal().len();
    let single = err_code(s.apply(&nb, vec![Mutation::on(d, Op::Tombstone), Mutation::on(x, Op::EdgeRemove { id })]));
    let unchanged = &before == s.projection() && n0 == s.journal().len();
    // Two separate applies: tombstone in b, then remove the foreign-owned incoming edge in a.
    let t = err_code(s.apply(&nb, vec![Mutation::on(d, Op::Tombstone)]));
    let x_ready_between = readiness(&spec(), s.projection(), &na).is_ready(&x);
    let rm = err_code(s.apply(&na, vec![Mutation::on(x, Op::EdgeRemove { id })]));
    let x_ready_after = readiness(&spec(), s.projection(), &na).is_ready(&x);
    obs("B-03", "S-F08-03", json!({
        "single_apply_two_namespaces": single, "unchanged_after_refusal": unchanged,
        "tombstone_in_b": t, "X_ready_between_steps": x_ready_between,
        "remove_in_a_after_tombstone": rm, "X_ready_after": x_ready_after,
        "atomic_across_namespaces": false,
        "namespaces_written": s.journal().namespaces().unwrap().iter().map(|n| n.to_string()).collect::<Vec<_>>(),
    }));
}

#[test]
fn b04_late_edge_around_tombstone() {
    let ns = Namespace::default();
    let mut r1 = store("r1");
    let (a, d) = (mk(&mut r1, &ns, "A"), mk(&mut r1, &ns, "D"));
    let mut r2 = Store::open(r1.journal().clone(), ReplicaId::new("r2")).unwrap();
    r1.apply(&ns, vec![Mutation::on(d, Op::Tombstone)]).unwrap();
    let local_refused = err_code(r1.apply(&ns, vec![Mutation::edge_add(a, d, "blocks", Props::new())]));
    let r2_add = err_code(r2.apply(&ns, vec![Mutation::edge_add(a, d, "blocks", Props::new())]));
    let streams = vec![r1.journal().replay(&ns).unwrap(), r2.journal().replay(&ns).unwrap()];
    let m = merged(&streams, false);
    let mr = merged(&streams, true);
    let rr = readiness(&spec(), &m, &ns);
    obs("B-04", "S-F11-01", json!({
        "local_add_to_tombstoned": local_refused, "offline_replica_add": r2_add,
        "merged_edge_materialized": m.edges_out(&a).any(|e| e.to == d),
        "merged_D_tombstoned": m.get(&d).unwrap().tombstoned,
        "merged_A_ready": rr.is_ready(&a),
        "release_mechanism": if rr.is_ready(&a) { "tombstone-satisfaction" } else { "none" },
        "delivery_orders_equal": m == mr,
        "stranded_report_exists": false,
    }));
}

#[test]
fn b05_diamond() {
    let ns = Namespace::default();
    let mut s = store("b05");
    let (a, b, c, d) = (mk(&mut s, &ns, "A"), mk(&mut s, &ns, "B"), mk(&mut s, &ns, "C"), mk(&mut s, &ns, "D"));
    edge(&mut s, &ns, a, b, "blocks");
    edge(&mut s, &ns, a, c, "blocks");
    edge(&mut s, &ns, b, d, "blocks");
    edge(&mut s, &ns, c, d, "blocks");
    let map = [("A", a), ("B", b), ("C", c), ("D", d)];
    let before = names(&readiness(&spec(), s.projection(), &ns), &map);
    s.apply(&ns, vec![Mutation::on(d, Op::Tombstone)]).unwrap();
    let r = readiness(&spec(), s.projection(), &ns);
    obs("B-05", "S-F05-01", json!({
        "frontier_before": before, "frontier_after": names(&r, &map), "A_blocked": r.is_blocked(&a),
        "A_blockers": r.nodes[&a].blockers.len(),
    }));
}

#[test]
fn b06_readd_is_new_identity() {
    let ns = Namespace::default();
    let mut s = store("b06");
    let (a, d) = (mk(&mut s, &ns, "A"), mk(&mut s, &ns, "D"));
    let e1 = edge(&mut s, &ns, a, d, "blocks");
    s.apply(&ns, vec![Mutation::on(a, Op::EdgeRemove { id: e1 })]).unwrap();
    let e3 = edge(&mut s, &ns, a, d, "blocks");
    let live: Vec<String> = s.projection().edges_out(&a).map(|e| e.id.short()).collect();
    obs("B-06", "S-F07-02", json!({
        "ids_distinct": e1 != e3, "live_edges": live.len(), "old_id_live": s.projection().find_edge(&a, &e1).is_some(),
        "old_id_in_journal": s.journal().replay(&ns).unwrap().iter().any(|i| matches!(&i.op, Op::EdgeAdd(e) if e.id == e1)),
    }));
}

#[test]
fn b07_restore_and_edge_update_unsupported() {
    let ns = Namespace::default();
    let mut s = store("b07");
    let (a, d) = (mk(&mut s, &ns, "A"), mk(&mut s, &ns, "D"));
    let id = edge(&mut s, &ns, a, d, "blocks");
    s.apply(&ns, vec![Mutation::on(d, Op::Tombstone)]).unwrap();
    let parse = |v: Value| serde_json::from_value::<Op>(v).is_ok();
    obs("B-07", "S-F12-01", json!({
        "op_restore_parses": parse(json!({"op": "restore"})),
        "op_untombstone_parses": parse(json!({"op": "untombstone"})),
        "op_edge_update_parses": parse(json!({"op": "edge_update", "id": id.to_hex(), "props": {"weight": 2}})),
        "reopen_tombstoned": err_code(s.apply(&ns, vec![Mutation::on(d, Op::Reopen)])),
        "set_on_tombstoned": err_code(s.apply(&ns, vec![Mutation::on(d, Op::Set { field: "x".into(), value: json!(1) })])),
        "readd_edge_to_tombstoned": err_code(s.apply(&ns, vec![Mutation::edge_add(a, d, "blocks", Props::new())])),
    }));
}

fn crafted(base: &Iota, lamport: u64, replica: &str, target: NodeId, op: Op) -> Iota {
    let mut i = base.clone();
    i.lamport = lamport;
    i.replica = ReplicaId::new(replica);
    i.target = target;
    i.op = op;
    i
}

#[test]
fn b08_merged_parent_cycle_issue15() {
    let ns = Namespace::default();
    let mut s = store("b08");
    let p = mk_kind(&mut s, &ns, "epic", "P");
    let q = mk_kind(&mut s, &ns, "epic", "Q");
    let z = mk(&mut s, &ns, "Z");
    edge(&mut s, &ns, p, q, "parent-child");
    edge(&mut s, &ns, p, z, "blocks");
    // Q -> P parent-child arriving by merge (would be refused locally only if parent-child is a
    // configured blocking type on the store; folded directly here as a merged record).
    let base = s.journal().replay(&ns).unwrap()[0].clone();
    let add = crafted(&base, 100, "r2", q, Op::EdgeAdd(Edge {
        id: EdgeId::from_bytes([7u8; 32]), from: q, to: p, ty: "parent-child".into(), props: Props::new(),
    }));
    let mut proj = s.projection().clone();
    proj.fold(&add, &MergeTable::new());
    let r = readiness(&spec(), &proj, &ns);
    let cycles: Vec<String> = r.cycles.iter().map(|n| if *n == p { "P".into() } else if *n == q { "Q".into() } else { "?".into() }).collect();
    let tomb = crafted(&base, 101, "r1", q, Op::Tombstone);
    proj.fold(&tomb, &MergeTable::new());
    let r2 = readiness(&spec(), &proj, &ns);
    obs("B-08", "S-F06-03", json!({
        "cycle_nodes_reported": cycles, "cycle_size": 2,
        "P_blocked_before": r.is_blocked(&p), "Q_blocked_before": r.is_blocked(&q),
        "P_blocked_after_Q_tombstone": r2.is_blocked(&p),
        "P_blockers_after": r2.nodes[&p].blockers.iter().map(|b| b.edge_type.clone()).collect::<Vec<_>>(),
    }));
}

#[test]
fn b09_merged_blocks_cycle_issue16() {
    let ns = Namespace::default();
    let mut s = store("b09");
    let (x, y, z) = (mk(&mut s, &ns, "X"), mk(&mut s, &ns, "Y"), mk(&mut s, &ns, "Z"));
    edge(&mut s, &ns, x, y, "blocks");
    edge(&mut s, &ns, z, y, "blocks");
    let base = s.journal().replay(&ns).unwrap()[0].clone();
    let add = crafted(&base, 100, "r2", y, Op::EdgeAdd(Edge {
        id: EdgeId::from_bytes([9u8; 32]), from: y, to: x, ty: "blocks".into(), props: Props::new(),
    }));
    let mut proj = s.projection().clone();
    proj.fold(&add, &MergeTable::new());
    let r = readiness(&spec(), &proj, &ns);
    let tomb = crafted(&base, 101, "r1", x, Op::Tombstone);
    proj.fold(&tomb, &MergeTable::new());
    let r2 = readiness(&spec(), &proj, &ns);
    obs("B-09", "S-F06-02", json!({
        "cycles_reported": r.cycles.len(), "X_blocked": r.is_blocked(&x), "Y_blocked": r.is_blocked(&y),
        "Y_ready_after_X_tombstone": r2.is_ready(&y), "Z_blocked_after": r2.is_blocked(&z),
        "release_mechanism": if r2.is_ready(&y) { "tombstone-satisfaction" } else { "none" },
    }));
}

#[test]
fn b12_stale_incoming_index_issue14() {
    let ns = Namespace::default();
    let mut s = store("b12");
    let (a, t1, t2) = (mk(&mut s, &ns, "A"), mk(&mut s, &ns, "T1"), mk(&mut s, &ns, "T2"));
    let id = edge(&mut s, &ns, a, t1, "related");
    let base = s.journal().replay(&ns).unwrap()[0].clone();
    // Historical same-id record with a changed endpoint (pre-immutability data).
    let again = crafted(&base, 100, "r2", a, Op::EdgeAdd(Edge { id, from: a, to: t2, ty: "related".into(), props: Props::new() }));
    let mut proj = s.projection().clone();
    proj.fold(&again, &MergeTable::new());
    let stale: Vec<bool> = proj.edges_in(&t1).map(|e| e.to != t1).collect();
    obs("B-12", "S-F07-02", json!({
        "edges_in_T1_count": stale.len(), "edges_in_T1_point_elsewhere": stale.iter().any(|b| *b),
        "edges_in_T2_count": proj.edges_in(&t2).count(),
    }));
}

#[test]
fn b13_controls() {
    // Positive control: completion releases. Negative control: an AD-8-style expectation
    // ("dependent stays blocked after tombstone") is contradicted by shipped behaviour.
    let ns = Namespace::default();
    let mut s = store("b13");
    let (a, d) = (mk(&mut s, &ns, "A"), mk(&mut s, &ns, "D"));
    edge(&mut s, &ns, a, d, "blocks");
    let mut c = Store::open(s.journal().clone(), ReplicaId::new("b13c")).unwrap();
    c.apply(&ns, vec![Mutation::on(d, Op::Close { reason: None })]).unwrap();
    s.apply(&ns, vec![Mutation::on(d, Op::Tombstone)]).unwrap();
    obs("B-13", "S-F01-01", json!({
        "positive_completion_releases": readiness(&spec(), c.projection(), &ns).is_ready(&a),
        "negative_ad8_expectation_blocked_after_tombstone": readiness(&spec(), s.projection(), &ns).is_blocked(&a),
    }));
}
