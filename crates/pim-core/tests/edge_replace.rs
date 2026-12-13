//! #14: a replayed `EdgeAdd` that keeps an edge id but changes its
//! destination (the S-EI-004 shape from plan-006) must move the incoming
//! index entry from the old destination to the new one.
//!
//! `Store::apply` derives a fresh edge id for every `EdgeAdd`, so a same-id
//! replacement only arrives through replay or merge. These tests craft the
//! two iotas and feed them to the fold directly. The stale entry appeared
//! only when the losing (older-stamp) iota was folded first, because a
//! losing iota returns before touching the index; the assertions that
//! detect the defect are therefore made on the loser-then-winner fold.
//!
//! MIT, James Dixson.

use pim_core::appspec::readiness::readiness;
use pim_core::{
    AppSpec, Edge, EdgeId, Iota, Journal, Materializer, MemoryJournal, MergeTable, Mutation,
    Namespace, NodeId, Op, Projection, Props, ReplicaId, Store,
};
use serde_json::json;

const PROVENANCE: &str = include_str!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../apps/compat/provenance.toml"
));

fn ns() -> Namespace {
    Namespace::default()
}

struct Case {
    spec: AppSpec,
    policy: MergeTable,
    /// Journal of the base store: three creates.
    base: Vec<Iota>,
    /// Old destination (the losing `to`).
    k1: NodeId,
    /// New destination (the winning `to`).
    k2: NodeId,
    /// Owner of the edge.
    ev: NodeId,
    /// Shared edge id.
    id: EdgeId,
    /// Older stamp, `ev -supports-> k1`.
    loser: Iota,
    /// Newer stamp, `ev -supports-> k2`.
    winner: Iota,
}

fn supports(lamport: u64, replica: &str, from: NodeId, to: NodeId, id: EdgeId) -> Iota {
    Iota {
        lamport,
        replica: ReplicaId::new(replica),
        at: 1_000 + lamport as i64,
        ns: ns(),
        target: from,
        by: None,
        op: Op::EdgeAdd(Edge {
            id,
            from,
            to,
            ty: "supports".into(),
            props: Props::from([("confidence".to_string(), json!(0.5))]),
        }),
    }
}

fn case() -> Case {
    let spec = AppSpec::from_toml(PROVENANCE).unwrap();
    let mut s = Store::new(MemoryJournal::new(), ReplicaId::new("r1")).with_appspec(spec.clone());
    let mut mk = |kind: &str, field: &str, value: &str| {
        let p = Props::from([(field.to_string(), json!(value))]);
        s.apply(&ns(), vec![Mutation::create(kind, p)])
            .unwrap()
            .created[0]
    };
    let k1 = mk("claim", "statement", "K1 old destination");
    let k2 = mk("claim", "statement", "K2 new destination");
    let ev = mk("evidence", "summary", "E");
    let l = s.clock().lamport() + 1;
    let mut loser = supports(l, "r1", ev, k1, EdgeId::ZERO);
    let id = loser.derived_edge_id();
    if let Op::EdgeAdd(e) = &mut loser.op {
        e.id = id;
    }
    let winner = supports(l + 1, "r2", ev, k2, id);
    Case {
        spec,
        policy: s.policy().clone(),
        base: s.journal().replay(&ns()).unwrap(),
        k1,
        k2,
        ev,
        id,
        loser,
        winner,
    }
}

impl Case {
    fn fold(&self, tail: &[&Iota]) -> Projection {
        let mut p = Projection::new();
        for i in self.base.iter().chain(tail.iter().copied()) {
            p.fold(i, &self.policy);
        }
        p
    }

    /// Loser folded first: the order that left the stale entry.
    fn loser_then_winner(&self) -> Projection {
        self.fold(&[&self.loser, &self.winner])
    }

    fn winner_then_loser(&self) -> Projection {
        self.fold(&[&self.winner, &self.loser])
    }
}

fn rebuilt(p: &Projection) -> Projection {
    Projection::from_records(p.records().cloned())
}

/// (1) Folding the two iotas in either order gives equal projections.
#[test]
fn both_fold_orders_converge() {
    let c = case();
    assert_eq!(c.loser_then_winner(), c.winner_then_loser());
}

/// (2) The live projection equals the one rebuilt from its records.
#[test]
fn live_projection_equals_from_records() {
    let c = case();
    for p in [c.loser_then_winner(), c.winner_then_loser()] {
        assert_eq!(p, rebuilt(&p));
    }
}

/// (3) The losing destination has no incoming entry for the edge.
#[test]
fn losing_destination_has_no_incoming_entry() {
    let c = case();
    let p = c.loser_then_winner();
    let out: Vec<&Edge> = p.edges_out(&c.ev).collect();
    assert_eq!(out.len(), 1);
    assert_eq!(out[0].to, c.k2);
    assert_eq!(p.edges_in(&c.k1).count(), 0, "stale entry on K1");
    let into_k2: Vec<EdgeId> = p.edges_in(&c.k2).map(|e| e.id).collect();
    assert_eq!(into_k2, vec![c.id]);
}

/// (4) `supports` has the Blocker role, so the stale entry held the losing
/// destination blocked by open evidence it is no longer linked to.
#[test]
fn readiness_does_not_block_the_losing_destination() {
    let c = case();
    let p = c.loser_then_winner();
    let r = readiness(&c.spec, &p, &ns()).unwrap();
    assert!(!r.is_blocked(&c.k1), "K1 blocked through a stale entry");
    assert!(r.is_blocked(&c.k2));
    let blockers = &r.nodes[&c.k2].blockers;
    assert_eq!(blockers.len(), 1);
    assert_eq!(blockers[0].node, c.ev);
}

/// (5) A losing `EdgeAdd` replayed after the winner changes no edge state
/// and no readiness; it still raises `updated_at`, which is taken before
/// the stamp check.
#[test]
fn losing_replay_after_the_winner_changes_nothing() {
    let c = case();
    let before = c.loser_then_winner();
    let r_before = readiness(&c.spec, &before, &ns()).unwrap();
    let mut late = c.loser.clone();
    late.at = before.get(&c.ev).unwrap().updated_at + 10_000;
    let mut after = before.clone();
    after.fold(&late, &c.policy);

    let edges = |p: &Projection, id: &NodeId| -> (Vec<Edge>, Vec<Edge>) {
        (
            p.edges_out(id).cloned().collect(),
            p.edges_in(id).cloned().collect(),
        )
    };
    for id in [c.ev, c.k1, c.k2] {
        assert_eq!(edges(&before, &id), edges(&after, &id));
    }
    assert_eq!(rebuilt(&after), after);
    assert_eq!(readiness(&c.spec, &after, &ns()).unwrap(), r_before);
    assert_eq!(after.get(&c.ev).unwrap().updated_at, late.at);
}

/// (6) Removing the edge after a replacement leaves no entry under either
/// destination. The public `edges_in` filters stale entries through
/// `find_edge`, so compare with the projection rebuilt from records, whose
/// index holds only live edges.
#[test]
fn remove_after_replacement_leaves_no_entry() {
    let c = case();
    let remove = Iota {
        lamport: c.winner.lamport + 1,
        replica: ReplicaId::new("r1"),
        at: c.winner.at + 1,
        ns: ns(),
        target: c.ev,
        by: None,
        op: Op::EdgeRemove { id: c.id },
    };
    for p in [
        c.fold(&[&c.loser, &c.winner, &remove]),
        c.fold(&[&remove, &c.winner, &c.loser]),
    ] {
        assert_eq!(p.edges_out(&c.ev).count(), 0);
        assert_eq!(p.edges_in(&c.k1).count(), 0);
        assert_eq!(p.edges_in(&c.k2).count(), 0);
        assert_eq!(p, rebuilt(&p));
    }
}
