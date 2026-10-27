//! Disposable EXP-001 probes; not production changes.
use pim_core::{AppSpec, Journal, MemoryJournal, Mutation, Namespace, Op, Props, ReplicaId, Store, Materializer, Projection, MergeTable};
use pim_core::appspec::readiness::readiness;
fn store() -> Store<MemoryJournal> { Store::new(MemoryJournal::new(), ReplicaId::new("exp001")) }
fn create(s: &mut Store<MemoryJournal>, ns: &Namespace) -> pim_core::NodeId { s.apply(ns, vec![Mutation::create("task", Props::new())]).unwrap().created[0] }
#[test]
fn tombstone_keeps_both_indexes_releases_without_completion_and_late_fold_converges() {
    let ns=Namespace::default(); let mut s=store();
    let a=create(&mut s,&ns); let b=create(&mut s,&ns); let c=create(&mut s,&ns);
    s.apply(&ns,vec![Mutation::edge_add(a,b,"blocks",Props::new()), Mutation::edge_add(b,c,"related",Props::new())]).unwrap();
    let spec=AppSpec::from_toml(include_str!("../../../apps/issue.toml")).unwrap();
    assert!(readiness(&spec,s.projection(),&ns).is_blocked(&a));
    let before=s.journal().len();
    s.apply(&ns,vec![Mutation::on(b,Op::Tombstone)]).unwrap();
    assert_eq!(s.journal().len(),before+1);
    assert!(readiness(&spec,s.projection(),&ns).is_ready(&a));
    assert_eq!(s.get(&b).unwrap().status,"open"); assert!(s.get(&b).unwrap().closed_at.is_none());
    assert_eq!(s.projection().edges_in(&b).count(),1); assert_eq!(s.projection().edges_out(&b).count(),1);
    assert_eq!(s.projection().edges_in(&c).count(),1);
    let stream=s.journal().replay(&ns).unwrap(); let mut reverse=Projection::new();
    for i in stream.iter().rev() { reverse.fold(i,&MergeTable::new()); }
    assert_eq!(&reverse,s.projection());
    let edge=s.projection().edges_out(&b).next().unwrap().id;
    assert_eq!(s.apply(&ns,vec![Mutation::on(b,Op::EdgeRemove{id:edge})]).unwrap_err().code(),"conflict");
    assert_eq!(s.apply(&ns,vec![Mutation::on(b,Op::Reopen)]).unwrap_err().code(),"conflict");
    println!("one tombstone iota; retained incoming=1 outgoing=1; dependent ready; deleted status=open; reverse replay equal; outgoing cleanup/reopen=conflict");
}
#[test]
fn same_namespace_remove_then_tombstone_is_atomic_but_reverse_order_fails() {
    let ns=Namespace::default(); let mut s=store(); let a=create(&mut s,&ns); let b=create(&mut s,&ns);
    s.apply(&ns,vec![Mutation::edge_add(a,b,"blocks",Props::new())]).unwrap();
    let id=s.projection().edges_out(&a).next().unwrap().id; let before=s.projection().clone(); let count=s.journal().len();
    assert!(s.apply(&ns,vec![Mutation::on(a,Op::Tombstone),Mutation::on(a,Op::EdgeRemove{id})]).is_err());
    assert_eq!(&before,s.projection()); assert_eq!(count,s.journal().len());
    s.apply(&ns,vec![Mutation::on(a,Op::EdgeRemove{id}),Mutation::on(a,Op::Tombstone)]).unwrap();
    assert_eq!(s.projection().edges_in(&b).count(),0);
    println!("tombstone-first batch refused with unchanged journal/projection; remove-first succeeds");
}
#[test]
fn cross_namespace_incoming_cleanup_cannot_share_apply_namespace() {
    let na=Namespace::new("a"); let nb=Namespace::new("b"); let mut s=store();
    let a=create(&mut s,&na); let b=create(&mut s,&nb);
    s.apply(&na,vec![Mutation::edge_add(a,b,"blocks",Props::new())]).unwrap();
    let id=s.projection().edges_out(&a).next().unwrap().id; let before=s.projection().clone(); let count=s.journal().len();
    assert_eq!(s.apply(&nb,vec![Mutation::on(b,Op::Tombstone),Mutation::on(a,Op::EdgeRemove{id})]).unwrap_err().code(),"invalid_args");
    assert_eq!(&before,s.projection()); assert_eq!(count,s.journal().len());
    println!("cross-namespace edge exists; cascade batch invalid_args; journal/projection unchanged");
}
