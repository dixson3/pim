//! Replay the pinned multi-app stream across a native rebuild and persistent reopen.
use pim_core::{Iota, Op};
use pim_ladybug::{EngineConfig, LadybugStore};
use pim_regression::ladybug::{reference_records, stamp};
/// Birth identities recompute; patch targets name existing nodes.
fn identities_hold(iotas: &[Iota]) {
    let created: Vec<_> = iotas
        .iter()
        .filter(|i| i.op.is_create())
        .map(|i| i.target)
        .collect();
    for i in iotas {
        match &i.op {
            Op::Create { .. } => assert_eq!(i.derived_node_id(), i.target, "create birth id"),
            Op::EdgeAdd(e) => assert_eq!(i.derived_edge_id(), e.id, "edge birth id"),
            Op::RefAdd(r) => assert_eq!(i.derived_ref_id(), r.id, "ref birth id"),
            _ => assert!(
                created.contains(&i.target),
                "patch target is an existing node"
            ),
        }
    }
}

#[test]
fn exact_stream_survives_rebuild_and_reopen() {
    let events: Vec<Iota> = include_str!("../../../tests/regression/streams/pxx-valid.jsonl")
        .lines()
        .map(|line| {
            let v: serde_json::Value = serde_json::from_str(line).unwrap();
            let i: Iota = serde_json::from_value(v.clone()).unwrap();
            assert_eq!(serde_json::to_value(&i).unwrap(), v);
            i
        })
        .collect();
    identities_hold(&events);
    let truth = reference_records(&events).unwrap();
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("store");
    let cfg = EngineConfig::default();
    LadybugStore::create_journal_from_events(&path, &cfg, &events, |_| Ok(())).unwrap();
    let store = LadybugStore::open_journal(&path, &cfg).unwrap();
    assert_eq!(store.records().unwrap(), truth);
    drop(store);
    let report = LadybugStore::rebuild_native(&path, &cfg).unwrap();
    assert_eq!(report.events, events.len());
    let reopened = LadybugStore::open_journal(&path, &cfg).unwrap();
    let mut got = reopened.export().unwrap().events();
    got.sort_by_key(stamp);
    let mut expected = events;
    expected.sort_by_key(stamp);
    assert_eq!(got, expected);
    assert_eq!(reopened.records().unwrap(), truth);
}
