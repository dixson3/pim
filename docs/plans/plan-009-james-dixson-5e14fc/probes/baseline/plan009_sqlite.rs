//! plan-009 shipped-baseline probe (pim-sqlite). Copied by run.sh into a disposable export of the
//! pinned baseline as `crates/pim-sqlite/tests/plan009_sqlite.rs`; uses a tempdir database only.
use pim_core::appspec::readiness::readiness;
use pim_core::{AppSpec, Journal, Mutation, Namespace, Op, Props, ReplicaId, Store};
use pim_sqlite::SqliteJournal;
use serde_json::json;

#[test]
fn b10_restricted_tenant_projection_cannot_see_foreign_incoming_edges() {
    let spec = AppSpec::from_toml(include_str!("../../../apps/issue.toml")).unwrap();
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("central.sqlite");
    let (na, nb) = (Namespace::new("a"), Namespace::new("b"));
    // A central (all-namespace) handle can hold a cross-namespace edge X(a) -> D(b).
    let mut admin = Store::new(SqliteJournal::central(&path).unwrap(), ReplicaId::new("admin"));
    let x = admin.apply(&na, vec![Mutation::create("task", Props::new())]).unwrap().created[0];
    let d = admin.apply(&nb, vec![Mutation::create("task", Props::new())]).unwrap().created[0];
    admin.apply(&na, vec![Mutation::edge_add(x, d, "blocks", Props::new())]).unwrap();
    // Tenant-b view: D is visible, its incoming edge (owned by a) is not.
    let mut tb = Store::open(SqliteJournal::open_tenant(&path, nb.clone()).unwrap(), ReplicaId::new("tb")).unwrap();
    let b_sees_incoming = tb.projection().edges_in(&d).count();
    let b_append_a = tb.apply(&na, vec![Mutation::on(x, Op::Tombstone)]).map(|_| "ok").unwrap_or_else(|e| e.code());
    // Tenant-a view: X's edge points at a node it cannot see; missing endpoint is unsatisfied.
    let ta = Store::open(SqliteJournal::open_tenant(&path, na.clone()).unwrap(), ReplicaId::new("ta")).unwrap();
    let a_sees_d = ta.get(&d).is_some();
    let a_x_blocked = readiness(&spec, ta.projection(), &na).is_blocked(&x);
    // Tenant b deletes D; tenant a's view cannot observe it; a central rebuild can.
    tb.apply(&nb, vec![Mutation::on(d, Op::Tombstone)]).unwrap();
    let ta2 = Store::open(SqliteJournal::open_tenant(&path, na.clone()).unwrap(), ReplicaId::new("ta2")).unwrap();
    let central = Store::open(SqliteJournal::central(&path).unwrap(), ReplicaId::new("c")).unwrap();
    println!("PLAN009-OBS {}", json!({"probe": "B-10", "scenario": "S-F08-02", "obs": {
        "tenant_b_sees_incoming_edges": b_sees_incoming,
        "tenant_b_write_into_a": b_append_a,
        "tenant_a_sees_D": a_sees_d,
        "tenant_a_X_blocked_missing_endpoint": a_x_blocked,
        "tenant_a_X_blocked_after_b_tombstone": readiness(&spec, ta2.projection(), &na).is_blocked(&x),
        "central_X_ready_after_b_tombstone": readiness(&spec, central.projection(), &na).is_ready(&x),
        "central_namespaces": central.journal().namespaces().unwrap().iter().map(|n| n.to_string()).collect::<Vec<_>>(),
    }}));
}
