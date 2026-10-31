//! plan-013 C4/C5 (#21): closed typed journal shapes at the shared
//! production deserialization boundary, with positive identity controls.
//!
//! Negative cases: an unrecognized field on the Iota envelope, on every one
//! of the thirteen Op variants (unit variants included) and inside the
//! flattened Edge / ExternalRef payloads must be refused, never silently
//! dropped. Positive cases: free-form props / Set.value, RefKind::Custom,
//! defaulted optionals, ID case normalization, exact birth identities and
//! unchanged patch targets keep decoding exactly as before.

use pim_core::ids::{ActorId, EdgeId, Namespace, NodeId, RefId, ReplicaId};
use pim_core::{Edge, ExternalRef, Iota, Op, RefKind};
use serde_json::{Value, json};

const H1: &str = "1111111111111111111111111111111111111111111111111111111111111111";
const H2: &str = "2222222222222222222222222222222222222222222222222222222222222222";

/// One valid wire form per Op variant (all thirteen).
fn variants() -> Vec<(&'static str, Value)> {
    vec![
        (
            "create",
            json!({"op":"create","kind":"issue","props":{"title":"t"}}),
        ),
        ("set", json!({"op":"set","field":"title","value":"x"})),
        ("close", json!({"op":"close","reason":"done"})),
        ("reopen", json!({"op":"reopen"})),
        ("tombstone", json!({"op":"tombstone"})),
        (
            "edge_add",
            json!({"op":"edge_add","id":H1,"from":H1,"to":H2,"type":"blocks"}),
        ),
        ("edge_remove", json!({"op":"edge_remove","id":H1})),
        ("label_add", json!({"op":"label_add","label":"l"})),
        ("label_remove", json!({"op":"label_remove","label":"l"})),
        (
            "ref_add",
            json!({"op":"ref_add","id":H1,"kind":"url","target":"https://x"}),
        ),
        ("ref_remove", json!({"op":"ref_remove","id":H1})),
        ("comment", json!({"op":"comment","body":"b"})),
        ("gate_resolve", json!({"op":"gate_resolve","by":"alice"})),
    ]
}

fn with(mut v: Value, k: &str, x: Value) -> Value {
    v.as_object_mut().unwrap().insert(k.into(), x);
    v
}

#[test]
fn every_valid_variant_decodes_and_roundtrips() {
    let vs = variants();
    assert_eq!(vs.len(), 13, "all thirteen Op variants are covered");
    for (name, v) in vs {
        let op: Op = serde_json::from_value(v.clone()).unwrap_or_else(|e| panic!("{name}: {e}"));
        assert_eq!(serde_json::to_value(&op).unwrap(), v, "{name} roundtrip");
    }
}

#[test]
fn unknown_field_is_refused_on_every_op_variant() {
    let mut accepted = Vec::new();
    for (name, v) in variants() {
        let bad = with(v, "x_future", json!("identity-bearing"));
        if serde_json::from_value::<Op>(bad).is_ok() {
            accepted.push(name);
        }
    }
    assert!(
        accepted.is_empty(),
        "unknown field silently dropped by: {accepted:?}"
    );
}

#[test]
fn unknown_field_inside_flattened_edge_and_ref_is_refused() {
    let edge = json!({"op":"edge_add","id":H1,"from":H1,"to":H2,"type":"blocks",
                      "props":{"w":1},"weight_v2":3});
    assert!(
        serde_json::from_value::<Op>(edge).is_err(),
        "EdgeAdd extra field dropped"
    );
    let r = json!({"op":"ref_add","id":H1,"kind":{"custom":"jira"},"target":"X-1",
                   "role":"source","checksum":"abc"});
    assert!(
        serde_json::from_value::<Op>(r).is_err(),
        "RefAdd extra field dropped"
    );
    // The standalone shared shapes are closed too.
    assert!(
        serde_json::from_value::<Edge>(json!({"id":H1,"from":H1,"to":H2,"type":"b","x":1}))
            .is_err()
    );
    assert!(
        serde_json::from_value::<ExternalRef>(json!({"id":H1,"kind":"url","target":"t","x":1}))
            .is_err()
    );
}

fn iota_json(op: Value) -> Value {
    json!({"lamport":1,"replica":"r","at":5,"ns":"local","target":H1,"by":"alice","op":op})
}

#[test]
fn unknown_field_on_iota_envelope_is_refused() {
    let bad = with(iota_json(json!({"op":"reopen"})), "signature", json!("sig"));
    assert!(
        serde_json::from_value::<Iota>(bad).is_err(),
        "Iota envelope extra field dropped"
    );
    // Nested inside the envelope's op as well.
    let bad = iota_json(json!({"op":"comment","body":"b","lang":"en"}));
    assert!(
        serde_json::from_value::<Iota>(bad).is_err(),
        "Iota op extra field dropped"
    );
}

#[test]
fn free_form_payloads_custom_refs_and_defaults_are_preserved() {
    // Props / Set.value are arbitrary nested JSON, including unknown-looking keys.
    let create = json!({"op":"create","kind":"issue",
        "props":{"x_future":{"deep":[1,{"k":null}]},"title":"t"}});
    let op: Op = serde_json::from_value(create.clone()).unwrap();
    assert_eq!(serde_json::to_value(&op).unwrap(), create);
    let set = json!({"op":"set","field":"meta","value":{"anything":{"goes":[true]}}});
    let op: Op = serde_json::from_value(set.clone()).unwrap();
    assert_eq!(serde_json::to_value(&op).unwrap(), set);
    let edge = json!({"op":"edge_add","id":H1,"from":H1,"to":H2,"type":"b","props":{"x":{"y":1}}});
    let op: Op = serde_json::from_value(edge.clone()).unwrap();
    assert_eq!(serde_json::to_value(&op).unwrap(), edge);
    // RefKind::Custom.
    let r = json!({"op":"ref_add","id":H1,"kind":{"custom":"jira"},"target":"X-1","role":"src"});
    match serde_json::from_value::<Op>(r).unwrap() {
        Op::RefAdd(ExternalRef {
            kind: RefKind::Custom(c),
            role,
            ..
        }) => {
            assert_eq!(c, "jira");
            assert_eq!(role.as_deref(), Some("src"));
        }
        other => panic!("{other:?}"),
    }
    // Defaulted / optional members may be omitted.
    assert_eq!(
        serde_json::from_value::<Op>(json!({"op":"close"})).unwrap(),
        Op::Close { reason: None }
    );
    assert!(matches!(
        serde_json::from_value::<Op>(json!({"op":"create","kind":"k"})).unwrap(),
        Op::Create { .. }
    ));
    let no_by: Iota = serde_json::from_value(json!(
        {"lamport":1,"replica":"r","at":5,"ns":"local","target":H1,"op":{"op":"reopen"}}))
    .unwrap();
    assert!(no_by.by.is_none());
    // ID case normalization is current behaviour, not an unknown field.
    let upper = json!({"op":"edge_remove","id":H1.to_uppercase()});
    assert_eq!(
        serde_json::from_value::<Op>(upper).unwrap(),
        Op::EdgeRemove {
            id: EdgeId::parse(H1).unwrap()
        }
    );
}

fn create_iota() -> Iota {
    let mut i = Iota {
        lamport: 7,
        replica: ReplicaId::new("rep"),
        at: 123,
        ns: Namespace::new("work"),
        target: NodeId::ZERO,
        by: Some(ActorId::new("alice")),
        op: serde_json::from_value(json!({"op":"create","kind":"issue","props":{"title":"t"}}))
            .unwrap(),
    };
    i.target = i.derived_node_id();
    i
}

#[test]
fn birth_identities_and_provenance_survive_json_roundtrip() {
    let c = create_iota();
    let back: Iota = serde_json::from_value(serde_json::to_value(&c).unwrap()).unwrap();
    assert_eq!(back, c);
    assert_eq!(back.derived_node_id(), c.target, "create birth id");
    // `at` is display-only and excluded from identity.
    let mut later = back.clone();
    later.at = 999_999;
    assert_eq!(later.derived_node_id(), c.target);

    let mut e = Iota {
        lamport: 8,
        op: Op::EdgeAdd(Edge {
            id: EdgeId::ZERO,
            from: c.target,
            to: NodeId::parse(H2).unwrap(),
            ty: "blocks".into(),
            props: Default::default(),
        }),
        ..c.clone()
    };
    let eid = e.derived_edge_id();
    if let Op::EdgeAdd(edge) = &mut e.op {
        edge.id = eid;
    }
    let e2: Iota = serde_json::from_value(serde_json::to_value(&e).unwrap()).unwrap();
    assert_eq!(e2, e);
    assert_eq!(e2.derived_edge_id(), eid, "edge birth id");

    let mut r = Iota {
        lamport: 9,
        op: Op::RefAdd(ExternalRef {
            id: RefId::ZERO,
            kind: RefKind::Custom("x".into()),
            target: "t".into(),
            role: None,
        }),
        ..c.clone()
    };
    let rid = r.derived_ref_id();
    if let Op::RefAdd(x) = &mut r.op {
        x.id = rid;
    }
    let r2: Iota = serde_json::from_value(serde_json::to_value(&r).unwrap()).unwrap();
    assert_eq!(r2.derived_ref_id(), rid, "ref birth id");
    // Actor / replica / ns / lamport participate in identity.
    for f in [
        |i: &mut Iota| i.by = Some(ActorId::new("bob")),
        |i: &mut Iota| i.replica = ReplicaId::new("other"),
        |i: &mut Iota| i.ns = Namespace::new("other"),
        |i: &mut Iota| i.lamport += 1,
    ] {
        let mut m = c.clone();
        f(&mut m);
        assert_ne!(m.derived_node_id(), c.target);
    }
}

#[test]
fn patch_targets_remain_the_existing_identity() {
    let c = create_iota();
    let patch = Iota {
        lamport: 10,
        target: c.target,
        op: Op::Set {
            field: "title".into(),
            value: json!("u"),
        },
        ..c.clone()
    };
    let back: Iota = serde_json::from_value(serde_json::to_value(&patch).unwrap()).unwrap();
    assert_eq!(back.target, c.target, "patch keeps its target");
    assert_ne!(
        NodeId::from_bytes(back.content_id()),
        back.target,
        "a patch target is not its own hash"
    );
}

#[test]
fn golden_canonical_create_identity_is_unchanged() {
    // Pins the canonical form/hash algorithm so strict decoding cannot
    // silently alter identities. Value computed by the published algorithm.
    let c = create_iota();
    assert_eq!(
        String::from_utf8(c.canonical_bytes())
            .unwrap()
            .replace(&c.target.to_hex(), "T"),
        "{\"by\":\"alice\",\"lamport\":7,\"ns\":\"work\",\"op\":{\"kind\":\"issue\",\"op\":\"create\",\"props\":{\"title\":\"t\"}},\"replica\":\"rep\",\"target\":\"T\"}"
    );
    assert_eq!(c.target.to_hex(), GOLDEN_CREATE_ID);
}

const GOLDEN_CREATE_ID: &str = "ac8b758daf67c900f53fefdadafd93e384e953f86b7c71f8bada8a32ef80cc1e";
