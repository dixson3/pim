use pim_core::{Iota,Op};
use serde_json::{json,Value};
fn main(){
let z="0".repeat(64);
let ops=vec![json!({"op":"create","kind":"thing"}),json!({"op":"set","field":"x","value":{"future":{"k":1}}}),json!({"op":"close"}),json!({"op":"reopen"}),json!({"op":"tombstone"}),json!({"op":"edge_add","id":z,"from":z,"to":z,"type":"x"}),json!({"op":"edge_remove","id":z}),json!({"op":"label_add","label":"x"}),json!({"op":"label_remove","label":"x"}),json!({"op":"ref_add","id":z,"kind":{"custom":"jira"},"target":"x"}),json!({"op":"ref_remove","id":z}),json!({"op":"comment","body":"x"}),json!({"op":"gate_resolve","by":"alice"})];
for mut op in ops {op["unknown"]=json!(true); let decoded:Op=serde_json::from_value(op.clone()).unwrap(); println!("op={} unknown_dropped={}",op["op"],serde_json::to_value(decoded).unwrap().get("unknown").is_none());}
let mut wire=json!({"lamport":1,"replica":"r","at":0,"ns":"n","target":z,"by":"alice","op":{"op":"create","kind":"thing","props":{"future":{"arbitrary":[1,2]}}}});
let original:Iota=serde_json::from_value(wire.clone()).unwrap();wire["target"]=json!(original.derived_node_id());
let good:Iota=serde_json::from_value(wire.clone()).unwrap();println!("nested_props_roundtrip={} birth_identity={}",serde_json::to_value(&good).unwrap()==wire,good.target==good.derived_node_id());
wire["unknown"]=json!(true);let d:Iota=serde_json::from_value(wire.clone()).unwrap();println!("iota_unknown_dropped={}",serde_json::to_value(d).unwrap().get("unknown").is_none());
let payload=serde_cbor_2::to_vec(&vec![wire]).unwrap();let decoded=pim_git::decode_chunk(&pim_git::encode_chunk_payload(&payload)).unwrap();println!("git_chunk_iota_unknown_dropped={}",serde_json::to_value(&decoded[0]).unwrap().get("unknown").is_none());
for (name,text) in [("duplicate_typed",r#"{"op":"comment","body":"a","body":"b"}"#),("duplicate_props",r#"{"op":"create","kind":"thing","props":{"x":1,"x":2}}"#)] {let r=serde_json::from_str::<Op>(text); println!("{name}={r:?}");}
for (name,mut v) in [("outer_unknown",json!({"op":{"op":"create","kind":"thing"},"unknown":1})),("by_number",json!({"by":42,"op":{"op":"create","kind":"thing"}})),("target_number",json!({"target":42,"op":{"op":"create","kind":"thing"}}))] {println!("facade_{name}={:?}",pim_node::facade::parse_mutation(&v));v=Value::Null;let _=v;}
let mut patch=good.clone();patch.op=Op::Set{field:"x".into(),value:json!(2)};println!("patch_target_equals_birth={} patch_target_equals_rehash={}",patch.target==good.target,patch.target==patch.derived_node_id());
let upper=format!("\"{}\"","AB".repeat(32));let id: pim_core::NodeId=serde_json::from_str(&upper).unwrap();println!("uppercase_id_accepted_normalized={}",id.to_hex()=="ab".repeat(32));
}
