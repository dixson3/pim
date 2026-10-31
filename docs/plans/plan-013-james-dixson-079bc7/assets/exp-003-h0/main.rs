use std::path::Path;
use pim_regression::{loader::Corpus, result::Report, fixture::Expectation, oracle::judge};
use serde_json::json;
fn main() {
 let root=Path::new("/Users/james/workspace/dixson3/pim");
 let mut c=Corpus::load(&root.join("tests/regression")).unwrap();
 let mut r:Report=serde_json::from_slice(&std::fs::read(root.join("docs/plans/plan-012-james-dixson-d1af33/assets/fixtures/direct-delivery-5f8da18/bootstrap-report.json")).unwrap()).unwrap();
 println!("HISTORICAL original report validate errors: {:?}",pim_regression::result::validate_report(&c,&r,false));
 for f in ["D17","D21"] {
   let a=c.oracles.get_mut(f).unwrap().0.assertions.first_mut().unwrap();
   let rec=r.cells.iter_mut().find(|x|x.family==f).unwrap();
   let o=&mut rec.evidence["observation"];
   if f=="D17" {o["post"]=o["pre"].clone();o["target_unchanged"]=json!(true);} else {o["refused"]=json!(true);o["derived_after_decode"]=json!(null);o["decoded_op"]=json!(null);o["actor_preserved"]=json!(null);o["error_code"]=json!("internal_error");}
   println!("SYNTHETIC corrected {f}, original expectation: {:?}",judge(a,o));
   a.expect=Expectation::Pass;
   println!("SYNTHETIC corrected {f}, reviewed pass expectation: {:?}",judge(a,o));
 }
 for k in pim_regression::controls::run(&c,&r.cells).iter().filter(|k|k.id=="NC-unexpected-defect-pass"||k.id=="NC-defect-signature-changed") {println!("SYNTHETIC after-fix old control {} expected={} observed={} detected={}",k.id,k.expected,k.observed,k.detected);}
 let c=Corpus::load(&root.join("tests/regression")).unwrap();
 let s=pim_regression::scratch::Scratch::new(Some(Path::new("/tmp/pim-exp003.tBJmte"))).unwrap();
 for r in pim_regression::run_cells_where(&c,&s,&Default::default(),|x|["D17","D21","D22"].contains(&x.family.as_str())) {println!("FRESH {} {:?} {:?} match={} obs={}",r.cell_id,r.execution_outcome,r.semantic_status,r.expectation_match,r.evidence["observation"]);}
 s.close().unwrap();
}
