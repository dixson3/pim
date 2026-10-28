//! plan-009 shipped-baseline probe (pim-git). Copied by run.sh into a disposable export of the
//! pinned baseline as `crates/pim-git/tests/plan009_git.rs`; uses a tempdir bare repository only.
use pim_core::appspec::readiness::readiness;
use pim_core::{AppSpec, Journal, Mutation, Namespace, Op, Props, RefKind, ReplicaId, Store};
use pim_git::GitJournal;
use serde_json::json;

#[test]
fn b11_git_cold_rebuild_after_tombstone_with_inert_ref() {
    let spec = AppSpec::from_toml(include_str!("../../../apps/issue.toml")).unwrap();
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("journal.git");
    let ns = Namespace::default();
    let mut s = Store::new(GitJournal::init_bare(&path).unwrap(), ReplicaId::new("g1"));
    let a = s.apply(&ns, vec![Mutation::create("task", Props::new())]).unwrap().created[0];
    let d = s.apply(&ns, vec![Mutation::create("task", Props::new())]).unwrap().created[0];
    s.apply(&ns, vec![Mutation::edge_add(a, d, "blocks", Props::new())]).unwrap();
    s.apply(&ns, vec![Mutation::ref_add(d, RefKind::Url, "gh:dixson3/pim#24", None)]).unwrap();
    s.apply(&ns, vec![Mutation::on(d, Op::Tombstone)]).unwrap();
    let live = s.projection().clone();
    let cold = Store::open(GitJournal::open(&path).unwrap(), ReplicaId::new("g2")).unwrap();
    let dn = cold.get(&d).unwrap();
    println!("PLAN009-OBS {}", json!({"probe": "B-11", "scenario": "S-F09-01", "obs": {
        "cold_rebuild_equal": &live == cold.projection(),
        "ref_retained": dn.refs.iter().any(|r| r.target == "gh:dixson3/pim#24"),
        "D_tombstoned": dn.tombstoned,
        "A_ready_after_rebuild": readiness(&spec, cold.projection(), &ns).is_ready(&a),
        "journal_records": cold.journal().replay(&ns).unwrap().len(),
    }}));
}
