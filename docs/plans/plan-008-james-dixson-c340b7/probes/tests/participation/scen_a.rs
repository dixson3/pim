//! Participation scenarios F-01..F-08 (S-01..S-24) for candidates P and D
//! (layer `candidate-model`). Each function performs the scenario's
//! user-visible operations through the candidate's OWN model (via
//! `cand.rs`) over real scratch pim stores built with the shipped verb
//! layer, and compares with the frozen oracle. Where the oracle's literal
//! observable presupposes a mechanism, the expectation is the candidate's
//! declared reading of the same required outcome and the note says so.
//!
//! Readiness, satisfaction and blockers are ALWAYS the shipped
//! `readiness_with` (`common::explain`); participation never feeds them.
//! A green result here is a statement about the MODEL, not about shipped
//! pim.
//!
//! MIT, James Dixson.

use pim_app::dag::{EdgeCommand, EdgeRmArgs};
use pim_app::node::{NodeCommand, RmArgs};
use pim_core::Op;
use pim_plan008_probes::{Check, Suite, strip_time};
use serde_json::{Value, json};

use crate::cand::*;
use crate::common::*;
use crate::fixture::*;
use crate::p_model as p;

pub const LIB: &str = "library-limitation";
pub const NOTP: &str = "not-a-participation-capability (progress classes/class events are C, Issue 2.3; P/D answer participation only)";
pub const TECH: &str = "probe-technique: history = Journal::replay (lamport prefix) folded by the library Materializer";

fn t2_d1() -> Value {
    json!([{"node": "t2", "edge": "d1", "type": "blocks", "reason": "unsatisfied - t2 not in done statuses"}])
}

// ================================================================ F-01

pub fn s01(su: &mut Suite, c: Cand) {
    let mut r = R::issue(c, "s01");
    let (j0, p0) = r.w.fp();
    let work_pol = Pol::default1("w", Some("task"), false, false, false);
    let work = r.list(&work_pol, None);
    let rec = r.list(&Pol::record("w", Some("task"), false), None);
    let t3 = r.w.show("t3").unwrap();
    let why_t3 = r.why(&work_pol, "t3", None);
    let part_t3 = r.part("t3");
    let (j1, p1) = r.w.fp();
    su.emit(
        Check::measure("S-01.a", "default-work-listing",
            json!({"listing": set(&["t1", "t2", "t4", "t5", "t6", "t7", "t8", "t9"])}), json!({"listing": work}))
            .detail(json!({"t3_reason": why_t3["reason"]}))
            .note("closed hidden by the POL-ISSUE-DEFAULT-1 VIEW clause over Included nodes, w1 by the ephemeral clause; participation untouched"),
    );
    su.emit(
        Check::measure(
            "S-01.b",
            "record-listing",
            json!({"listing": set(&["t1", "t2", "t3", "t4", "t5", "t6", "t7", "t8", "t9"])}),
            json!({"listing": rec}),
        )
        .control(
            "NC-01-1",
            json!({"listing": set(&["t1", "t2", "t4", "t5", "t6", "t7", "t8", "t9"])}),
        ),
    );
    su.emit(Check::measure("S-01.c", "point-read-t3",
        json!({"found": true, "status": "closed", "close_reason": "postmortem: root cause X"}),
        json!({"found": true, "status": t3["effective_status"], "close_reason": t3["close_reason"]})));
    let d_note = match c {
        Cand::P => "P: register absent -> Included by absence; closed affects only the view clause",
        Cand::D => {
            "D: D-MAP-H1 maps task/closed -> Included (a closed->Excluded row would report t3 Excluded and fail this cell and S-38.a/S-53.d)"
        }
    };
    su.emit(Check::measure("S-01.d", "t3-participation",
        json!({"participation": "Included", "excluded_because_closed": false, "tombstoned": false}),
        json!({"participation": part_t3["participation"], "excluded_because_closed": part_t3["participation"] == "Excluded", "tombstoned": t3["tombstoned"]}))
        .detail(json!({"t3": part_t3})).note(d_note));
    su.emit(Check::measure(
        "S-01.e",
        "journal-unchanged",
        json!({"journal_equal": true, "projection_equal": true}),
        json!({"journal_equal": j0 == j1, "projection_equal": p0 == p1}),
    ));
}

pub fn s02(su: &mut Suite, c: Cand) {
    let mut r = R::new(c, fx_guide(&format!("{}-s02", c.name())), b_g());
    let (j0, _) = r.w.fp();
    let ids = r.verb_ids("recall", &[]);
    let rec = r.compose(&ids, None);
    let ids_repo = r.verb_ids("recall", &[("scope", "repo")]);
    let rec_repo = r.compose(&ids_repo, None);
    su.emit(
        Check::measure(
            "S-02.a",
            "recall-default",
            json!({"recall": set(&["r2", "gd1"])}),
            json!({"recall": rec}),
        )
        .note("shipped recall view composed with participation (Included)")
        .control("NC-01-2", json!({"recall": set(&["r1", "r2", "gd1"])})),
    );
    su.emit(Check::measure(
        "S-02.b",
        "recall-scope-repo",
        json!({"recall": set(&["r2", "gd1"])}),
        json!({"recall": rec_repo}),
    ));
    let r1 = r.w.show("r1").unwrap();
    let pr1 = r.part("r1");
    su.emit(Check::measure("S-02.c", "point-read-r1",
        json!({"found": true, "status": "superseded", "core_closed": false, "tombstoned": false, "participation": "Included"}),
        json!({"found": true, "status": r1["effective_status"], "core_closed": r1["status"] == "closed", "tombstoned": r1["tombstoned"], "participation": pr1["participation"]}))
        .detail(json!({"r1": pr1})));
    su.emit(Check::measure(
        "S-02.d",
        "edges-of-r1",
        json!({"incoming": ["s1"]}),
        json!({"incoming": r.w.edges_of("r1", true)}),
    ));
    for _ in 0..5 {
        let ids = r.verb_ids("recall", &[]);
        r.compose(&ids, None);
    }
    let ids = r.verb_ids("recall", &[]);
    let again = r.compose(&ids, None);
    let (j1, _) = r.w.fp();
    su.emit(Check::measure("S-02.e", "r2-stays-recalled",
        json!({"r2_recalled": true, "writes": 0, "r2_participation": "Included"}),
        json!({"r2_recalled": has(&again, "r2"), "writes": j1.len - j0.len, "r2_participation": r.pv("r2")})));
}

pub fn s03(su: &mut Suite, c: Cand) {
    let mut r = R::new(c, fx_prov(&format!("{}-s03", c.name())), b_p());
    r.w.update("c1", Some("accepted"), &[], Some("assessor"))
        .unwrap();
    let x = r.explain("p");
    let c2_held = x["blocked"]["c2"]
        .as_array()
        .is_some_and(|a| a.iter().any(|b| b["node"] == "c1"));
    su.emit(
        Check::measure(
            "S-03.a",
            "pending-after-acceptance",
            json!({"c1_pending": false, "c2_held_by_c1": false}),
            json!({"c1_pending": ready_has(&x, "c1"), "c2_held_by_c1": c2_held}),
        )
        .note("pending = membership of the shipped ready list (isolation.md confounder)"),
    );
    let rec = r.list(&Pol::record("p", Some("claim"), false), None);
    let st = r.st();
    su.emit(Check::measure(
        "S-03.b",
        "claims-of-record",
        json!({"c1_listed": true, "c1_status": "accepted"}),
        json!({"c1_listed": has(&rec, "c1"), "c1_status": st.nodes[&r.w.hex("c1")].eff}),
    ));
    let all = r.list(&Pol::plain("claims", "p", Some("claim"), false), None);
    su.emit(Check::measure(
        "S-03.c",
        "all-claims",
        json!({"listing": set(&["c1", "c2"])}),
        json!({"listing": all}),
    ));
    let pc1 = r.part("c1");
    su.emit(
        Check::measure(
            "S-03.d",
            "c1-not-excluded-because-done",
            json!({"participation": "Included"}),
            json!({"participation": pc1["participation"]}),
        )
        .detail(json!({"c1": pc1})),
    );
}

// ================================================================ F-02

pub fn s04(su: &mut Suite, c: Cand) {
    let mut r = R::issue(c, "s04");
    let sink = r.w.sink(false);
    let n0 = r.w.ops("w").len();
    let writes = r.excl("t2", "planner");
    let decl = r.new_ops("w", n0);
    let (j0, p0) = r.w.fp();
    let pol = Pol::default2("w", Some("task"));
    let work = r.list(&pol, None);
    let x = r.explain("w");
    let t2 = r.w.show("t2").unwrap();
    let (j1, p1) = r.w.fp();
    su.emit(Check::measure("S-04.a", "default-listing-without-t2",
        json!({"t2_listed": false, "t1_listed": true}),
        json!({"t2_listed": has(&work, "t2"), "t1_listed": has(&work, "t1")}))
        .detail(json!({"t2_reason": r.why(&pol, "t2", None)["reason"]}))
        .note(match c { Cand::P => "t2 made absent by an Excluded REGISTER (P mechanism per representation_freedom)", Cand::D => "t2 made absent by an explicit Excluded OVERRIDE (D mechanism per representation_freedom)" }));
    su.emit(
        Check::measure(
            "S-04.b",
            "readiness-of-t4",
            json!({"t4_ready": false, "t4_blockers": t2_d1()}),
            json!({"t4_ready": ready_has(&x, "t4"), "t4_blockers": blockers(&x, "t4")}),
        )
        .detail(json!({"interpretation": x["interpretation"]}))
        .note(
            "blockers from the shipped readiness_with; exclusion never satisfies (P-SAT / D-PREC)",
        )
        .control("NC-02-1", json!({"t4_ready": true, "t4_blockers": []})),
    );
    let t2_blocks = x["blocked"]["t4"]
        .as_array()
        .is_some_and(|a| a.iter().any(|b| b["node"] == "t2"));
    su.emit(Check::measure(
        "S-04.c",
        "t2-unsatisfied",
        json!({"t2_satisfied": false, "t2_participation": "Excluded"}),
        json!({"t2_satisfied": !t2_blocks, "t2_participation": r.pv("t2")}),
    ));
    su.emit(Check::measure(
        "S-04.d",
        "point-read-t2",
        json!({"found": true, "tombstoned": false, "status": "open"}),
        json!({"found": true, "tombstoned": t2["tombstoned"], "status": t2["effective_status"]}),
    ));
    let key = c.key();
    su.emit(Check::measure("S-04.e", "declared-entries-only",
        json!({"participation_entries": [{"op": "set", "field": key, "value": "Excluded", "target": "t2", "by": "planner"}], "workflow_entries": 0, "query_entries": 0, "projection_unchanged_by_queries": true, "effects": 0}),
        json!({"participation_entries": decl, "workflow_entries": decl.iter().filter(|o| o["op"] != "set" || o["field"] == "status").count(), "query_entries": j1.len as i64 - j0.len as i64, "projection_unchanged_by_queries": p0 == p1, "effects": sink.total()}))
        .detail(json!({"cost": r.cost("hide t2 from default", writes), "new_schema": c.schema()})));
}

pub fn s05(su: &mut Suite, c: Cand) {
    let mut r = R::issue(c, "s05");
    let t2 = r.w.hex("t2");
    r.w.node(NodeCommand::Rm(RmArgs {
        id: t2.clone(),
        yes: true,
        by: None,
    }))
    .unwrap();
    let x = r.explain("w");
    let rec = r.list(&Pol::record("w", None, true), None);
    su.emit(Check::measure("S-05.a", "tombstone-releases",
        json!({"t4_ready": true, "t2_in_any_listing": false}),
        json!({"t4_ready": ready_has(&x, "t4"), "t2_in_any_listing": has(&rec, "t2")}))
        .note("existence-removal property of the library (Tombstone satisfies dependents), not a participation outcome"));
    let mut v = R::issue(c, "s05-excl");
    let n0 = v.w.ops("w").len();
    v.excl("t2", "planner");
    let x = v.explain("w");
    let t2s = v.w.show("t2").unwrap();
    su.emit(Check::measure("S-05.b", "exclusion-of-t2",
        json!({"t2_participation": "Excluded", "t2_tombstoned": false, "t4_blockers": t2_d1()}),
        json!({"t2_participation": v.pv("t2"), "t2_tombstoned": t2s["tombstoned"], "t4_blockers": blockers(&x, "t4")})));
    let ops = v.w.ops("w");
    let new: Vec<_> = ops.iter().skip(n0).collect();
    su.emit(Check::measure("S-05.c", "exclusion-is-not-tombstone",
        json!({"tombstone_ops": 0, "exclusion_ops": ["set"]}),
        json!({"tombstone_ops": ops.iter().filter(|i| matches!(i.op, Op::Tombstone)).count(), "exclusion_ops": new.iter().map(|i| op_tag(&i.op)).collect::<Vec<_>>()})));
}

pub fn s06(su: &mut Suite, c: Cand) {
    let mut r = R::new(c, fx_prov(&format!("{}-s06", c.name())), b_p());
    r.excl("ev1", "curator");
    r.excl("ev2", "curator");
    let x = r.explain("p");
    let strip = |v: &Value| -> Value {
        json!(v.as_array().map(|a| a.iter().map(|b| json!({"node": b["node"], "edge": b["edge"], "type": b["type"], "role": b["role"]})).collect::<Vec<_>>()))
    };
    su.emit(Check::measure("S-06.a", "pending-c1",
        // Set semantics (R-36): compared in canonical order.
        json!({"c1_blockers": [{"node": "ev2", "edge": "rf1", "type": "refutes", "role": "blocker"}, {"node": "ev1", "edge": "sp1", "type": "supports", "role": "blocker"}]}),
        json!({"c1_blockers": strip(&x["blocked"]["c1"])}))
        .note("ev1 and ev2 are Excluded from participation and still hold c1 (exclusion never satisfies)"));
    su.emit(Check::measure("S-06.b", "pending-c2",
        json!({"c2_blockers": [{"node": "c1", "edge": "df1", "type": "derived-from", "role": "dependency"}]}),
        json!({"c2_blockers": strip(&x["blocked"]["c2"])})));
    let claims = r.list(&Pol::plain("claims", "p", Some("claim"), false), None);
    su.emit(Check::measure("S-06.c", "claim-listing",
        json!({"listing": set(&["c1", "c2"]), "c1_still_held": true, "ev1": "Excluded", "ev2": "Excluded"}),
        json!({"listing": claims, "c1_still_held": x["blocked"].get("c1").is_some(), "ev1": r.pv("ev1"), "ev2": r.pv("ev2")})));
    let st = r.st();
    let mut conf = serde_json::Map::new();
    for e in st.edges.values() {
        if let Some(cf) = e.props.get("confidence") {
            conf.insert(r.w.l.name(&e.id), cf.clone());
        }
    }
    su.emit(Check::measure(
        "S-06.d",
        "edge-props",
        json!({"sp1": 0.8, "rf1": 0.6}),
        Value::Object(conf),
    ));
}

// ================================================================ F-03

pub fn s07(su: &mut Suite, c: Cand) {
    let mut r = R::issue(c, "s07");
    let pe = r.edges(&["w"], &EdgeSel::Blocking);
    let te = r.edges(&["w"], &EdgeSel::Type("discovered-from"));
    su.emit(
        Check::measure(
            "S-07.a",
            "planning-graph-edges",
            json!({"edges": set(&["d1", "d2", "c1", "c2", "d3"])}),
            json!({"edges": pe}),
        )
        .note(
            "edge VIEW (spec-declared blocking types) over edges whose participation is Included",
        ),
    );
    su.emit(Check::measure(
        "S-07.b",
        "provenance-trail-edges",
        json!({"edges": ["x1"]}),
        json!({"edges": te}),
    ));
    let x0 = r.explain("w");
    let n0 = r.w.ops("w").len();
    r.set_edge("r1", Some("Excluded"), "curator").unwrap();
    r.set_edge("x1", Some("Excluded"), "curator").unwrap();
    let writes = r.w.ops("w").len() - n0;
    let nodes = r.list(&Pol::record("w", None, true), None);
    let all_e = r.edges(&["w"], &EdgeSel::All);
    su.emit(
        Check::measure("S-07.c", "node-listing-after-edge-exclusion",
            json!({"t1": true, "t2": true, "t9": true, "r1_selected": false, "x1_selected": false}),
            json!({"t1": has(&nodes, "t1"), "t2": has(&nodes, "t2"), "t9": has(&nodes, "t9"), "r1_selected": has(&all_e, "r1"), "x1_selected": has(&all_e, "x1")}))
            .detail(json!({"r1": r.epart("r1"), "x1": r.epart("x1"), "t9": r.part("t9"), "cost": r.cost("exclude edges r1 and x1", writes)}))
            .note("independent EDGE registers/overrides: excluding r1/x1 changes no node participation")
            .control("NC-03-2", json!({"t1": true, "t2": true, "t9": false, "r1_selected": false, "x1_selected": false})),
    );
    let x1 = r.explain("w");
    su.emit(Check::measure(
        "S-07.d",
        "readiness-unchanged",
        json!({"readiness_equal_after_edge_exclusion": true}),
        json!({"readiness_equal_after_edge_exclusion": x0 == x1}),
    ));
}

pub fn s08(su: &mut Suite, c: Cand) {
    let mut r = R::issue(c, "s08");
    let n0 = r.w.ops("w").len();
    r.set_edge("d1", Some("Excluded"), "alice").unwrap();
    let all_e = r.edges(&["w"], &EdgeSel::All);
    let x = r.explain("w");
    su.emit(
        Check::measure("S-08.a", "t4-while-d1-excluded",
            json!({"d1_in_view": false, "t4_ready": false, "t4_blockers": t2_d1()}),
            json!({"d1_in_view": has(&all_e, "d1"), "t4_ready": ready_has(&x, "t4"), "t4_blockers": blockers(&x, "t4")}))
            .detail(json!({"d1": r.epart("d1")}))
            .control("NC-03-1", json!({"d1_in_view": false, "t4_ready": true, "t4_blockers": []})),
    );
    let t4 = r.w.hex("t4");
    let d1 = r.w.hex("d1");
    pim_app::dag::run_edge_in(
        &EdgeCommand::Rm(EdgeRmArgs {
            from: t4,
            edge: d1.clone(),
            by: Some("alice".into()),
        }),
        &mut r.w.cx,
    )
    .unwrap();
    let last = r.w.ops("w").pop().unwrap();
    let x2 = r.explain("w");
    su.emit(Check::measure("S-08.b", "release-is-named-op",
        json!({"exclusion_released_t4": false, "release_op": "edge_remove", "actor": "alice", "t4_ready_after": true}),
        json!({"exclusion_released_t4": ready_has(&x, "t4"), "release_op": op_tag(&last.op), "actor": last.by.as_ref().map(|a| a.as_str()), "t4_ready_after": ready_has(&x2, "t4")}))
        .note(match c { Cand::P => "default P policy (view/participation exclusion only); the operational-edge policy is measured separately as variant op-edge", Cand::D => "D proposes no operational edge policy: the only release is the named EdgeRemove" }));
    let hist: Vec<Value> = r.new_ops("w", n0);
    let d1_hist: Vec<Value> = {
        let ops = r.w.ops("w");
        ops.iter().filter_map(|i| match &i.op {
            Op::EdgeAdd(e) if e.id.to_hex() == d1 => Some(json!({"op": "edge_add", "by": i.by.as_ref().map(|a| a.as_str())})),
            Op::EdgeRemove { id } if id.to_hex() == d1 => Some(json!({"op": "edge_remove", "by": i.by.as_ref().map(|a| a.as_str())})),
            Op::Set { field, .. } if field.ends_with(&d1) => Some(json!({"op": "exclude", "field": relabel(&r.w, field), "by": i.by.as_ref().map(|a| a.as_str())})),
            _ => None,
        }).collect()
    };
    let ef = format!("{}d1", c.edge_prefix());
    su.emit(Check::measure("S-08.c", "d1-history",
        json!({"history": [{"op": "edge_add", "by": "probe"}, {"op": "exclude", "field": ef, "by": "alice"}, {"op": "edge_remove", "by": "alice"}]}),
        json!({"history": d1_hist})).detail(json!({"entries_since_exclusion": hist})).note(TECH));
    if c == Cand::P {
        // P-operational-edge sub-variant: a SEPARATELY LABELLED policy.
        let mut o = R::issue(c, "s08-opedge");
        let n0 = o.w.ops("w").len();
        p::op_edge_exclude(&mut o.w, "d1", "alice").unwrap();
        let named = o.new_ops("w", n0);
        let x = o.explain("w");
        let st = o.st();
        let (ready_pol, rem) = p::operational_ready(&o.w, &st, &x, "t4");
        su.emit(Check::measure("S-08.b", "P-operational-edge-policy",
            json!({"policy": "P-operational-edge", "named_op": [{"op": "set", "field": "p8.p.opedge.d1", "value": "Excluded", "target": "t4", "by": "alice"}], "t4_ready_under_policy": true, "t4_ready_library": false}),
            json!({"policy": "P-operational-edge", "named_op": named, "t4_ready_under_policy": ready_pol, "t4_ready_library": ready_has(&x, "t4")}))
            .detail(json!({"remaining_blockers_under_policy": rem}))
            .variant("op-edge")
            .note("SEPARATE POLICY, compared not assumed: under P-operational-edge an excluded edge stops blocking in the MODEL's readiness only, via a distinct named journaled op with actor; shipped readiness still blocks t4 (a real adoption needs a readiness hook - proposed). P-operational-edge releases an unfinished prerequisite without t2 finishing, which views and default P never do."));
        let hist: Vec<Value> = o.new_ops("w", n0);
        su.emit(Check::measure("S-08.c", "P-operational-edge-history",
            json!({"history": [{"op": "set", "field": "p8.p.opedge.d1", "value": "Excluded", "target": "t4", "by": "alice"}], "d1_still_present": true}),
            json!({"history": hist, "d1_still_present": o.st().edges.contains_key(&o.w.hex("d1"))}))
            .variant("op-edge").note(TECH));
    }
}

pub fn s09(su: &mut Suite, c: Cand) {
    let (w, outcomes) = fx_onto(&format!("{}-s09", c.name()));
    let mut r = R::new(c, w, Binds::new());
    su.emit(Check::measure(
        "S-09.a",
        "ontology-2-cycle-accepted",
        json!({"o2": true, "o3": true}),
        json!({"o2": outcomes[1]["accepted"], "o3": outcomes[2]["accepted"]}),
    ));
    su.emit(Check::measure(
        "S-09.b",
        "edges-of-dog",
        json!({"outgoing": set(&["o1", "o3"]), "incoming": ["o2"]}),
        json!({"outgoing": r.w.edges_of("dog", false), "incoming": r.w.edges_of("dog", true)}),
    ));
    let e = r.edges(&["o"], &EdgeSel::NotType("equivalentTo"));
    let n = r.list(&Pol::plain("ontology", "o", None, true), None);
    su.emit(Check::measure("S-09.c", "ontology-view",
        json!({"edges": set(&["o1", "o4", "o5"]), "concepts": set(&["dog", "canine", "mammal", "organ"])}),
        json!({"edges": e, "concepts": n}))
        .detail(json!({"o2": r.epart("o2"), "dog": r.part("dog")}))
        .note("edge-type VIEW over Included edges; participation of unbound nodes/edges by the candidate's declared unbound default"));
    let ready = r.w.app("ready", &[], None);
    su.emit(Check::measure("S-09.d", "scheduling-cycle-report",
        json!({"readiness": "not-applicable (unbound)", "ontology_cycle_reported_invalid": false}),
        json!({"readiness": if ready.is_err() { "not-applicable (unbound)" } else { "applicable" }, "ontology_cycle_reported_invalid": outcomes.iter().any(|o| o["accepted"] == false)})));
}

// ================================================================ F-04

pub fn s10(su: &mut Suite, c: Cand) {
    let mut r = R::issue(c, "s10");
    let sink = r.w.sink(false);
    let (j0, _) = r.w.fp();
    let n0 = r.w.ops("w").len();
    let res = r.coupled(
        "t1",
        Op::Close {
            reason: Some("done".into()),
        },
        "Included",
        "alice",
    );
    let (j1, _) = r.w.fp();
    let work = r.list(&Pol::default1("w", None, false, false, false), None);
    let rec = r.list(&Pol::record("w", None, false), None);
    let t1 = r.w.show("t1").unwrap();
    su.emit(Check::measure("S-10.a", "coupled-close-and-pin",
        json!({"applied": true, "t1_status": "closed", "close_reason": "done", "t1_decision": "Included", "pinned_in_default": true, "in_record": true}),
        json!({"applied": res.is_ok(), "t1_status": t1["effective_status"], "close_reason": t1["close_reason"], "t1_decision": t1["props"][c.key()], "pinned_in_default": has(&work, "t1"), "in_record": has(&rec, "t1")}))
        .note("declared opt-in coupling COUP-*-PIN (model app verb 'close-and-pin'): close with reason AND an explicit Included decision in ONE Store::apply batch; Close is NOT mapped to exclusion"));
    let new = r.new_ops("w", n0);
    let ops: Vec<Value> = new.iter().map(|o| o["op"].clone()).collect();
    su.emit(Check::unsupported("S-10.b", "coupled-journal-growth", LIB,
        json!({"entries": 2, "ops": ["close", "set"], "operation_identity": "shared"}),
        json!({"entries": j1.len - j0.len, "ops": ops, "operation_identity": "none (one Store::apply append; iotas carry no batch/operation id)"}))
        .detail(json!({"entries": new, "cost": r.cost("close t1 and keep it visible", j1.len - j0.len)}))
        .note("entries are exactly the declared two and are appended atomically by one Store::apply, but the shipped Iota has no operation identity (isolation.md mismatch 3); a durable op id is a proposed schema element"));
    let before = r.w.fp();
    let v0 = (
        r.list(&Pol::default1("w", None, false, false, false), None),
        r.explain("w"),
        r.pv("t7"),
    );
    let e = r
        .coupled(
            "t7",
            Op::Set {
                field: "status".into(),
                value: json!("bogus"),
            },
            "Included",
            "alice",
        )
        .unwrap_err();
    let after = r.w.fp();
    let v1 = (
        r.list(&Pol::default1("w", None, false, false, false), None),
        r.explain("w"),
        r.pv("t7"),
    );
    su.emit(Check::measure(
        "S-10.c",
        "invalid-coupled-op-refused",
        json!({"refused": true, "error": {"code": "appspec_violation", "rule": "unknown_status"}}),
        json!({"refused": true, "error": err_json(&e)}),
    ));
    su.emit(
        Check::measure("S-10.d", "refusal-invariance",
            json!({"journal_len_delta": 0, "journal_hash_equal": true, "projection_equal": true, "default_listing_equal": true, "readiness_equal": true, "t7_decision_unchanged": true, "effects": 1}),
            json!({"journal_len_delta": after.0.len as i64 - before.0.len as i64, "journal_hash_equal": after.0.hash == before.0.hash, "projection_equal": after.1 == before.1, "default_listing_equal": v0.0 == v1.0, "readiness_equal": v0.1 == v1.1, "t7_decision_unchanged": v0.2 == v1.2, "effects": sink.total()}))
            .note("effects=1 is the Close of t1 in (a); the refused batch wrote neither the state change nor the participation decision")
            .control("NC-04-1", json!({"journal_len_delta": 1, "journal_hash_equal": true, "projection_equal": true, "default_listing_equal": true, "readiness_equal": true, "t7_decision_unchanged": true, "effects": 1})),
    );
}

pub fn s11(su: &mut Suite, c: Cand) {
    use pim_core::{ActorId, Mutation, NodeId, Props};
    let mut r = R::issue(c, "s11");
    let sink = r.w.sink(false);
    let before = r.w.fp();
    let p0 = r.pv("t2");
    let n = ns("w");
    let create = Mutation::create("task", props(json!({"title": "t10"})));
    let t10 = pim_app::with_store!(r.w.cx.opened(), s => s.predict_create_ids(&n, std::slice::from_ref(&create))).unwrap()[0];
    let missing = NodeId::from_bytes([7; 32]);
    let t2 = r.w.nid("t2");
    let res = r.w.apply(
        "w",
        vec![
            create,
            Mutation {
                target: Some(t2),
                by: Some(ActorId::new("alice")),
                op: Op::Set {
                    field: c.key().into(),
                    value: json!("Excluded"),
                },
            },
            Mutation::edge_add(t10, t2, "blocks", Props::new()),
            Mutation::edge_add(t10, missing, "blocks", Props::new()),
        ],
    );
    let after = r.w.fp();
    let st = r.st();
    su.emit(
        Check::measure(
            "S-11.a",
            "batch-refused",
            json!({"refused": true, "code": "not_found"}),
            json!({"refused": res.is_err(), "code": res.as_ref().err().map(|e| e.code())}),
        )
        .note("the batch also carried a participation write on t2 (candidate addition)"),
    );
    su.emit(Check::measure("S-11.b", "no-t10",
        json!({"t10_in_state": false, "t2_participation_unchanged": true}),
        json!({"t10_in_state": st.nodes.contains_key(&t10.to_hex()), "t2_participation_unchanged": r.pv("t2") == p0})));
    su.emit(Check::measure(
        "S-11.c",
        "journal-projection-unchanged",
        json!({"journal_equal": true, "projection_equal": true}),
        json!({"journal_equal": before.0 == after.0, "projection_equal": before.1 == after.1}),
    ));
    su.emit(Check::measure(
        "S-11.d",
        "zero-effects",
        json!({"effects": 0}),
        json!({"effects": sink.total()}),
    ));
}

pub fn s12(su: &mut Suite, c: Cand) {
    // (a) no coupling.
    let mut a = R::issue(c, "s12a");
    let n0 = a.w.ops("w").len();
    a.excl("t2", "planner");
    let wa = a.w.ops("w").len() - n0;
    let xa = a.explain("w");
    su.emit(Check::measure("S-12.a", "uncoupled",
        json!({"t2": "Excluded", "d1": "Included", "r1": "Included", "entries": 1}),
        json!({"t2": a.pv("t2"), "d1": a.epart("d1")["participation"], "r1": a.epart("r1")["participation"], "entries": wa}))
        .detail(json!({"d1": a.epart("d1"), "r1": a.epart("r1")})));
    // (b) the app's opt-in coupling.
    let mut b = R::issue(c, "s12b");
    if c == Cand::D {
        b.b.get_mut("w").unwrap().2 = "D-MAP-H1+couple-edges".into();
    }
    let n0 = b.w.ops("w").len();
    let lam0: Vec<u64> = b.w.ops("w").iter().map(|i| i.lamport).collect();
    let res = match c {
        Cand::P => p::exclude_coupled(&mut b.w, "t2", "planner"),
        Cand::D => b.set("t2", Some("Excluded"), "planner"),
    };
    let ops = b.w.ops("w");
    let new: Vec<_> = ops.iter().skip(n0).collect();
    let lams: Vec<u64> = new.iter().map(|i| i.lamport).collect();
    let contiguous = lams.windows(2).all(|w| w[1] == w[0] + 1)
        && lams
            .first()
            .is_some_and(|f| *f > *lam0.iter().max().unwrap_or(&0));
    let xb = b.explain("w");
    let entries = new.len();
    let exp_entries = match c {
        Cand::P => 3,
        Cand::D => 1,
    };
    su.emit(Check::measure("S-12.b", "coupled",
        json!({"applied": true, "t2": "Excluded", "d1": "Excluded", "r1": "Excluded", "entries": exp_entries, "one_apply_batch": true}),
        json!({"applied": res.is_ok(), "t2": b.pv("t2"), "d1": b.epart("d1")["participation"], "r1": b.epart("r1")["participation"], "entries": entries, "one_apply_batch": res.as_ref().ok() == Some(&entries) && contiguous}))
        .detail(json!({"entries": new.iter().map(|i| render(&b.w, i)).collect::<Vec<_>>(), "d1": b.epart("d1"), "r1": b.epart("r1"), "cost": b.cost("exclude t2 with incident edges", entries)}))
        .note(match c {
            Cand::P => "candidate's declared reading of 'one operation identity': ONE atomic Store::apply batch (node register + 2 edge registers hosted on t4/t9); the library has no durable operation id (S-10.b); atomic refusal measured in variant 'atomic'",
            Cand::D => "D: the app's opt-in edge rule endpoint-coupled (mapping D-MAP-H1+couple-edges) re-derives d1/r1 from t2's override - one write, edges change in the same evaluation, nothing to tear",
        }));
    if c == Cand::P {
        let mut f = R::issue(c, "s12b-atomic");
        // An incident edge hosted in ANOTHER namespace (unbound 'o').
        f.w.bind("o", None);
        f.w.create("n9", "concept", &[], &["title=n9"], &[]);
        f.w.edge("x9", "n9", "t2", "related", &[], Some("w"), None)
            .unwrap();
        f.w.use_ns("w");
        let before = f.w.fp();
        let e = p::exclude_coupled(&mut f.w, "t2", "planner");
        let after = f.w.fp();
        su.emit(Check::measure("S-12.b", "coupled-refusal-is-atomic",
            json!({"refused": true, "code": "invalid_args", "t2_register": "Included", "journal_equal": true, "projection_equal": true}),
            json!({"refused": e.is_err(), "code": e.as_ref().err().map(|x| x.code()), "t2_register": f.pv("t2"), "journal_equal": before.0 == after.0, "projection_equal": before.1 == after.1}))
            .variant("atomic")
            .note("t2 also has an incident edge x9 from namespace o: the edge register must be hosted on n9 (namespace o) but Store::apply batches ONE namespace, so the whole coupled batch is refused and t2's node register is NOT written - all-or-nothing holds, but COST: P's opt-in edge coupling cannot be applied atomically across namespaces (mixed-app edges) without a proposed multi-namespace batch"));
    }
    su.emit(Check::measure(
        "S-12.c",
        "t4-blocked-in-both",
        json!({"a": t2_d1(), "b": t2_d1()}),
        json!({"a": blockers(&xa, "t4"), "b": blockers(&xb, "t4")}),
    ));
}

// ================================================================ F-05

pub fn s13(su: &mut Suite, c: Cand) {
    let mut r = R::issue(c, "s13");
    let pol = Pol::default1("w", None, false, false, false);
    let sink = r.w.sink(false);
    let wa = r.excl("t1", "curator");
    let la = r.list(&pol, None);
    let t1a = r.w.show("t1").unwrap();
    su.emit(Check::measure("S-13.a", "shared-exclusion",
        json!({"t1_listed": false, "t1_readable": true, "status": "open"}),
        json!({"t1_listed": has(&la, "t1"), "t1_readable": !t1a.is_null(), "status": t1a["effective_status"]}))
        .detail(json!({"reason": r.why(&pol, "t1", None)["reason"], "cost": r.cost("hide t1 for everyone", wa)})));
    r.clear("t1", "bob");
    let lb = r.list(&pol, None);
    let pb = r.part("t1");
    su.emit(Check::measure("S-13.b", "clear",
        json!({"t1_listed": true, "decision_source": match c { Cand::P => "default-by-absence", Cand::D => "derived: D-MAP-H1 task/open" }}),
        json!({"t1_listed": has(&lb, "t1"), "decision_source": pb["source"]}))
        .note(match c { Cand::P => "P: clear = register null -> default Included by absence", Cand::D => "D: clear = override null -> the mapping applies again (open -> Included)" }));
    r.incl("t1", "alice");
    let lc = r.list(&pol, None);
    let t1c = r.w.show("t1").unwrap();
    let reopens =
        r.w.ops("w")
            .iter()
            .filter(|i| matches!(i.op, Op::Reopen))
            .count();
    su.emit(Check::measure("S-13.c", "explicit-re-include",
        json!({"t1_listed": true, "status": "open", "reopen_ops": 0, "tombstoned": false}),
        json!({"t1_listed": has(&lc, "t1"), "status": t1c["effective_status"], "reopen_ops": reopens, "tombstoned": t1c["tombstoned"]})));
    let (j0, p0) = r.w.fp();
    let path = r.local("alice", &["t5"]);
    let alice = r.list(&pol, Some(&path));
    let bob = r.list(&pol, None);
    let (j1, p1) = r.w.fp();
    let fname = path.file_name().unwrap().to_string_lossy().to_string();
    let mentions =
        r.w.all_ops().iter().any(|i| {
            pim_plan008_probes::canonical(&serde_json::to_value(i).unwrap()).contains(&fname)
        });
    su.emit(Check::measure("S-13.d", "alice-local-narrowing",
        json!({"t5_in_alice_view": false, "others_equal_bob": true}),
        json!({"t5_in_alice_view": has(&alice, "t5"), "others_equal_bob": bob.iter().filter(|x| *x != "t5").cloned().collect::<Vec<_>>() == alice}))
        .detail(json!({"local_file": fname})));
    su.emit(Check::measure("S-13.e", "bob-and-shared-journal",
        json!({"t5_in_bob_view": true, "journal_unchanged": true, "projection_unchanged": true, "narrowing_in_shared_record": false, "effects": 0}),
        json!({"t5_in_bob_view": has(&bob, "t5"), "journal_unchanged": j0 == j1, "projection_unchanged": p0 == p1, "narrowing_in_shared_record": mentions, "effects": sink.total()})));
    let key = c.key();
    let hist: Vec<Value> = r.w.ops("w").iter().filter(|i| i.target == r.w.nid("t1"))
        .filter_map(|i| match &i.op {
            Op::Set { field, value } if field == key => Some(json!({"value": value, "by": i.by.as_ref().map(|a| a.as_str()), "lamport_order": true})),
            _ => None,
        }).collect();
    su.emit(Check::measure("S-13.f", "decision-history",
        json!({"history": [{"value": "Excluded", "by": "curator", "lamport_order": true}, {"value": null, "by": "bob", "lamport_order": true}, {"value": "Included", "by": "alice", "lamport_order": true}]}),
        json!({"history": hist})).note(TECH));
}

pub fn s14(su: &mut Suite, c: Cand) {
    let mut r = R::issue(c, "s14");
    let pol = Pol::default1("w", None, false, false, false);
    r.incl("t1", "curator");
    let t1 = r.w.hex("t1");
    r.w.app("close", &[("id", &t1)], None).unwrap();
    let st_a = r.w.show("t1").unwrap()["effective_status"].clone();
    let la = r.list(&pol, None);
    let wa = r.why(&pol, "t1", None);
    su.emit(Check::measure("S-14.a", "override-wins-before-clear",
        json!({"t1_in_default": true, "precedence": "explicit"}),
        json!({"t1_in_default": has(&la, "t1"), "precedence": if wa["reason"].as_str().unwrap_or("").starts_with("explicit") { "explicit" } else { "other" }}))
        .detail(json!({"reason": wa["reason"]}))
        .note(match c { Cand::P => "P-PREC: explicit register Included pins over the closed view clause", Cand::D => "D-PREC: explicit override Included pins over the closed view clause" }));
    r.clear("t1", "curator");
    let lb = r.list(&pol, None);
    let rec = r.list(&Pol::record("w", None, false), None);
    let st_b = r.w.show("t1").unwrap()["effective_status"].clone();
    su.emit(
        Check::measure(
            "S-14.b",
            "after-clear",
            json!({"t1_in_default": false, "t1_in_record": true}),
            json!({"t1_in_default": has(&lb, "t1"), "t1_in_record": has(&rec, "t1")}),
        )
        .detail(json!({"reason": r.why(&pol, "t1", None)["reason"]})),
    );
    su.emit(Check::measure(
        "S-14.c",
        "status-throughout",
        json!({"after_close": "closed", "after_clear": "closed"}),
        json!({"after_close": st_a, "after_clear": st_b}),
    ));
}

pub fn s15(su: &mut Suite, c: Cand) {
    let mut r = R::issue(c, "s15");
    let pol = Pol::default1("w", None, false, false, false);
    let n0 = r.w.ops("w").len();
    r.excl("t3", "curator");
    let hidden = !has(&r.list(&pol, None), "t3");
    r.incl("t3", "curator");
    let work = r.list(&pol, None);
    let rec = r.list(&Pol::record("w", None, false), None);
    let t3 = r.w.show("t3").unwrap();
    su.emit(
        Check::measure("S-15.a", "t3-after-re-include",
            json!({"hidden_while_excluded": true, "listed_in_record": true, "in_default": true, "status": "closed", "close_reason": "postmortem: root cause X"}),
            json!({"hidden_while_excluded": hidden, "listed_in_record": has(&rec, "t3"), "in_default": has(&work, "t3"), "status": t3["effective_status"], "close_reason": t3["close_reason"]}))
            .note("candidate's declared reading of 'listed per policy': an explicit re-include is an Included decision, which PINS the closed t3 into the default listing (precedence); to return to the policy default the user must CLEAR instead - two distinct user intents (re-include vs clear), a usability cost")
            .control("NC-05-1", json!({"hidden_while_excluded": true, "listed_in_record": true, "in_default": true, "status": "open", "close_reason": "postmortem: root cause X"})),
    );
    let t5 = r.w.hex("t5");
    r.w.node(NodeCommand::Rm(RmArgs {
        id: t5,
        yes: true,
        by: None,
    }))
    .unwrap();
    let e = r.set("t5", Some("Included"), "curator");
    let in_any = [
        Pol::record("w", None, true),
        Pol::default1("w", None, true, true, true),
    ]
    .iter()
    .any(|p| has(&r.list_x(p), "t5"));
    su.emit(Check::measure("S-15.b", "re-include-tombstoned-t5",
        json!({"refused": true, "code": "conflict", "diagnostic_names_tombstone": true, "t5_in_any_listing": false}),
        json!({"refused": e.is_err(), "code": e.as_ref().err().map(|x| x.code()), "diagnostic_names_tombstone": e.as_ref().err().is_some_and(|x| x.to_string().contains("tombstoned")), "t5_in_any_listing": in_any})));
    let ops = r.w.ops("w");
    let new: Vec<_> = ops.iter().skip(n0).collect();
    su.emit(Check::measure("S-15.c", "no-reopen-or-untombstone",
        json!({"reopen_ops": 0, "decision_ops": ["set", "set"], "tombstone_ops_by_participation": 0}),
        json!({"reopen_ops": new.iter().filter(|i| matches!(i.op, Op::Reopen)).count(), "decision_ops": new.iter().filter(|i| matches!(&i.op, Op::Set { field, .. } if field == c.key())).map(|i| op_tag(&i.op)).collect::<Vec<_>>(), "tombstone_ops_by_participation": new.iter().filter(|i| matches!(i.op, Op::Tombstone) && i.target != r.w.nid("t5")).count()}))
        .note("the only Tombstone is the declared existence removal of t5 (not a participation op)"));
}

// ================================================================ F-06

pub fn s16(su: &mut Suite, c: Cand) {
    let mut w = W::new(
        &format!("{}-s16", c.name()),
        Backend::Sqlite,
        "w",
        None,
        "probe-r1",
    );
    w.create("n1", "note", &[], &["title=n1"], &[]);
    w.bind("w", Some("issue"));
    w.app_create("t1", "create", &[("title", "a")], None);
    let mut r = R::new(c, w, b_w());
    let tasks = r.list(&Pol::default1("w", Some("task"), false, false, false), None);
    let all = r.list(&Pol::record("w", None, true), None);
    let x = r.explain("w");
    su.emit(Check::measure(
        "S-16.a",
        "kind-task-default",
        json!({"n1_listed": false}),
        json!({"n1_listed": has(&tasks, "n1")}),
    ));
    su.emit(Check::measure(
        "S-16.b",
        "all-nodes",
        json!({"n1_listed": true}),
        json!({"n1_listed": has(&all, "n1")}),
    ));
    let rd: Vec<Value> = x["diagnostics"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|d| d.as_str().unwrap_or("").starts_with("n1:"))
        .cloned()
        .collect();
    su.emit(Check::measure("S-16.c", "n1-readiness-treatment",
        json!({"n1_treatment_reported": true, "n1_ready_by_library": true}),
        json!({"n1_treatment_reported": !rd.is_empty(), "n1_ready_by_library": ready_has(&x, "n1")}))
        .detail(json!({"diagnostic": rd}))
        .note("the explanation (copied from V-rich, neutral) reports the library's silent default explicitly; readiness itself is the library's"));
    let pn = r.part("n1");
    let pt = r.part("t1");
    let src = pn["source"].as_str().unwrap_or("").to_string();
    let explicit = match c {
        Cand::P => src == "default-by-absence",
        Cand::D => {
            src.starts_with("D-UNMAPPED")
                && pn["diagnostics"].as_array().is_some_and(|a| !a.is_empty())
        }
    };
    su.emit(
        Check::measure("S-16.d", "n1-participation-diagnostic",
            json!({"explicit": true, "included_by_mapping": false}),
            json!({"explicit": explicit, "included_by_mapping": src.starts_with("derived")}))
            .detail(json!({"n1": pn, "t1": pt, "distinguishes_unmapped_from_mapped": pn["source"] != pt["source"]}))
            .note(match c {
                Cand::P => "P reports its DECLARED default (default-by-absence) for n1 - accepted by the oracle's 'or declared-default' - but P cannot tell an unmapped kind from a mapped one (t1 gets the identical answer): P has no unmapped diagnostic at all",
                Cand::D => "D reports an explicit 'unmapped' diagnostic and the declared D-UNMAPPED default (Included); burden: every app must keep its mapping complete or emit diagnostics",
            })
            .control("NC-06-1", json!({"explicit": false, "included_by_mapping": true})),
    );
}

pub fn s17(su: &mut Suite, c: Cand) {
    let (w, _) = fx_onto(&format!("{}-s17", c.name()));
    let mut r = R::new(c, w, Binds::new());
    let all = r.list(&Pol::plain("default", "o", None, false), None);
    su.emit(Check::measure(
        "S-17.a",
        "default-listing",
        json!({"listing": set(&["dog", "canine", "mammal", "organ"])}),
        json!({"listing": all}),
    ));
    let st = r.st();
    let dog = st.nodes[&r.w.hex("dog")].clone();
    su.emit(Check::measure("S-17.b", "class-of-dog", json!({"class": "no class / unbound"}), json!({"class": cm_lookup(&r.b, &dog, false)}))
        .note("P/D define no progress class; the answer is the CM-1 fixture lookup (unbound -> no class), not a P/D capability"));
    let ready = r.w.app("ready", &[], None);
    su.emit(Check::measure("S-17.c", "readiness-request",
        json!({"reported": "not-applicable (no spec bound)", "code": "invalid_args"}),
        json!({"reported": if ready.is_err() { "not-applicable (no spec bound)" } else { "answered" }, "code": ready.as_ref().err().map(|e| e.code())}))
        .note("shipped ready verb refuses on an unbound namespace"));
    let pd = r.part("dog");
    su.emit(Check::measure("S-17.d", "participation-of-dog",
        json!({"participation": "Included", "reported_as": match c { Cand::P => "default-by-absence", Cand::D => "D-UNBOUND default" }, "member": true}),
        json!({"participation": pd["participation"], "reported_as": pd["source"], "member": has(&all, "dog")}))
        .detail(json!({"dog": pd})));
}

// ================================================================ F-07

pub fn s18(su: &mut Suite, c: Cand) {
    let mut w = fx_issue_mixed(&format!("{}-s18", c.name()), Backend::Sqlite);
    w.bind("p", Some("provenance"));
    fill_prov(&mut w);
    w.app_create("cx", "claim-fact", &[("statement", "cx")], None);
    let res = w.edge("cw1", "cx", "t3", "cites-work", &[], Some("w"), None);
    let mut r = R::new(c, w, b_all());
    su.emit(Check::measure("S-18.a", "create-cw1",
        json!({"refused": true, "error": {"code": "appspec_violation", "rule": "unknown_edge_type"}}),
        json!({"refused": res.is_err(), "error": res.as_ref().err().map(err_json)}))
        .note("P/D declare no edge type; creation is governed by the shipped specs"));
    let st0 = r.st();
    let cx = r.w.hex("cx");
    let before = (st0.nodes[&cx].eff.clone(), r.pv("cx"));
    r.w.use_ns("w");
    let t3 = r.w.hex("t3");
    r.w.app("reopen", &[("id", &t3)], None).unwrap();
    r.w.app("close", &[("id", &t3), ("reason", "again")], None)
        .unwrap();
    let after = (r.st().nodes[&cx].eff.clone(), r.pv("cx"));
    su.emit(
        Check::measure("S-18.b", "cx-after-t3-close-reopen",
            json!({"before": "proposed", "after": "proposed", "participation_before": "Included", "participation_after": "Included"}),
            json!({"before": before.0, "after": after.0, "participation_before": before.1, "participation_after": after.1}))
            .control("NC-07-1", json!({"before": "proposed", "after": "changed", "participation_before": "Included", "participation_after": "Included"})),
    );
    let x = r.explain("p");
    su.emit(Check::measure(
        "S-18.c",
        "pending-in-p",
        json!({"cx_blockers": null, "cx_ready": true}),
        json!({"cx_blockers": x["blocked"].get("cx"), "cx_ready": ready_has(&x, "cx")}),
    ));
    su.emit(Check::unsupported("S-18.d", "what-cites-t3", "unmet-adoption-requirement",
        json!({"result": [{"node": "cx", "app": "provenance", "spec": "P1"}]}), json!({"result": r.w.edges_of("t3", true).into_iter().filter(|e| e.starts_with("cw")).collect::<Vec<_>>()}))
        .note("no shipped AppSpec declares cites-work, so the edge cannot exist (unmet app-declaration requirement); P/D add no cross-namespace query either"));
}

pub fn s19(su: &mut Suite, c: Cand) {
    let mut w = fx_issue(&format!("{}-s19", c.name()), Backend::Sqlite, "probe-r1");
    w.bind("p", Some("provenance"));
    w.app_create("cx", "claim-fact", &[("statement", "cx")], None);
    let target = format!("pim:w/{}", w.hex("t3"));
    pim_app::ref_cmd::run_in(
        &pim_app::ref_cmd::RefCommand::Add(pim_app::ref_cmd::AddArgs {
            node: w.hex("cx"),
            kind: "node".into(),
            target: target.clone(),
            role: Some("cites".into()),
            by: None,
        }),
        &mut w.cx,
    )
    .unwrap();
    let mut r = R::new(
        c,
        w,
        [bind("w", "H1", issue()), bind("p", "P1", provenance())]
            .into_iter()
            .collect(),
    );
    let p0 = r.part("cx");
    let x0 = r.explain("p");
    r.w.use_ns("w");
    let t3 = r.w.hex("t3");
    r.w.node(NodeCommand::Rm(RmArgs {
        id: t3,
        yes: true,
        by: None,
    }))
    .unwrap();
    r.w.use_ns("p");
    let sink = r.w.sink(false);
    r.w.rebuild();
    let p1 = r.part("cx");
    let x1 = r.explain("p");
    su.emit(Check::measure("S-19.a", "cx-unaffected",
        json!({"participation_equal": true, "cx_ready_before": true, "cx_ready_after": true}),
        json!({"participation_equal": p0 == p1, "cx_ready_before": ready_has(&x0, "cx"), "cx_ready_after": ready_has(&x1, "cx")}))
        .detail(json!({"cx": p1})));
    su.emit(Check::measure(
        "S-19.b",
        "rebuild-zero-effects",
        json!({"effects": 0}),
        json!({"effects": sink.total()}),
    ));
    let pr = r.w.proj();
    let cxn = pr.get(&r.w.nid("cx")).unwrap();
    let refs: Vec<Value> = cxn
        .refs
        .iter()
        .map(|x| json!({"target_is_verbatim": x.target == target, "role": x.role}))
        .collect();
    su.emit(Check::measure(
        "S-19.c",
        "ref-retained",
        json!({"refs": [{"target_is_verbatim": true, "role": "cites"}]}),
        json!({"refs": refs}),
    ));
}

pub fn s20(su: &mut Suite, c: Cand) {
    let mut w = fx_issue_mixed(&format!("{}-s20", c.name()), Backend::Sqlite);
    w.bind("p", Some("provenance"));
    fill_prov(&mut w);
    w.update("c1", Some("accepted"), &[], Some("assessor"))
        .unwrap();
    w.use_ns("w");
    w.app_create("t11", "create", &[("title", "t11")], None);
    w.edge("d9", "t11", "c1", "blocks", &[], Some("p"), None)
        .unwrap();
    let mut r = R::new(c, w, b_all());
    let x = r.explain("w");
    let d9 = r.epart("d9");
    su.emit(Check::measure("S-20.a", "interpretation-reported",
        json!({"interpretation": "source-spec issue@1 (H1) via library readiness_with over namespace w (effective status)"}),
        json!({"interpretation": x["interpretation"]}))
        .detail(json!({"d9_participation": d9}))
        .note(match c { Cand::P => "P: edge participation of d9 is its own register (default-by-absence), independent of either endpoint's app", Cand::D => "D declares that the SOURCE (from) namespace's mapping governs a cross-app edge (d9 derived under D-MAP-H1)" }));
    su.emit(Check::measure("S-20.b", "source-spec-interpretation",
        json!({"t11_ready": false, "t11_blockers": [{"node": "c1", "edge": "d9", "type": "blocks", "reason": "unsatisfied - c1 not in done statuses"}]}),
        json!({"t11_ready": ready_has(&x, "t11"), "t11_blockers": blockers(&x, "t11")})));
    su.emit(Check::unsupported("S-20.c", "destination-spec-interpretation", LIB, json!({"t11_ready": true}), json!({"t11_ready": ready_has(&x, "t11")}))
        .note("P/D own no satisfaction engine (readiness is the shipped readiness_with, source spec); participation of c1/d9 cannot and must not satisfy"));
    su.emit(Check::measure(
        "S-20.d",
        "not-silent",
        json!({"interpretation_reported": true}),
        json!({"interpretation_reported": x["interpretation"].is_string()}),
    ));
}

// ================================================================ F-08

pub fn s21(su: &mut Suite, c: Cand) {
    let mut r = R::issue(c, "s21");
    let sink = r.w.sink(false);
    let snap = |r: &mut R| -> (String, Value) {
        let st = r.st();
        let n = st.nodes[&r.w.hex("t1")].clone();
        (cm_lookup(&r.b, &n, false), r.part("t1"))
    };
    let s0 = snap(&mut r);
    r.w.update("t1", Some("blocked"), &[], Some("alice"))
        .unwrap();
    let s1 = snap(&mut r);
    r.w.update("t1", Some("open"), &[], Some("alice")).unwrap();
    let s2 = snap(&mut r);
    su.emit(
        Check::unsupported(
            "S-21.a",
            "ordinary-transition-trace",
            NOTP,
            json!({"transition_events": 2}),
            json!({"transition_events": sink.total()}),
        )
        .detail(json!({"journal_status_writes": status_sets(&mut r.w, "w", "t1")}))
        .note(
            "P/D add no workflow event stream; the shipped library records only journal Set iotas",
        ),
    );
    let changes = [(&s0, &s1), (&s1, &s2)]
        .iter()
        .filter(|(a, b)| a.0 != b.0 || a.1["participation"] != b.1["participation"])
        .count();
    su.emit(
        Check::measure("S-21.b", "no-boundary-or-participation-record",
            json!({"class_boundary_or_participation_records": 0, "cm1_classes": ["to-do", "to-do", "to-do"]}),
            json!({"class_boundary_or_participation_records": changes, "cm1_classes": [s0.0, s1.0, s2.0]}))
            .detail(json!({"participation": [s0.1, s1.1, s2.1]}))
            .note("P/D emit no class events (no class surface - vacuous for classes, CM-1 is a fixture lookup); the measured P/D content is that a same-class workflow move changes no participation (D: open and blocked both derive Included)")
            .control("NC-08-1", json!({"class_boundary_or_participation_records": 1, "cm1_classes": ["to-do", "to-do", "to-do"]})),
    );
    su.emit(Check::measure(
        "S-21.c",
        "host-effects",
        json!({"effects": 0}),
        json!({"effects": sink.total()}),
    ));
}

pub fn s22(su: &mut Suite, c: Cand) {
    let mut r = R::issue(c, "s22");
    let sink = r.w.sink(false);
    let t1 = r.w.hex("t1");
    let mut parts = vec![r.part("t1")];
    r.w.update("t1", Some("in_progress"), &[], Some("alice"))
        .unwrap();
    parts.push(r.part("t1"));
    r.w.app("close", &[("id", &t1)], Some("alice")).unwrap();
    parts.push(r.part("t1"));
    let after_close = sink.json();
    r.w.app("reopen", &[("id", &t1)], Some("alice")).unwrap();
    parts.push(r.part("t1"));
    su.emit(Check::unsupported("S-22.a", "ordinary-transition-trace", NOTP,
        json!({"transition_events": ["open->in_progress", "in_progress->closed", "closed->open"]}), json!({"transition_events": sink.events()}))
        .detail(json!({"journal_status_writes": status_sets(&mut r.w, "w", "t1")})));
    su.emit(Check::unsupported("S-22.b", "boundary-trace", NOTP,
        json!({"boundary_trace": ["to-do->in-progress", "in-progress->done", "done->to-do"]}), json!({"boundary_trace": []}))
        .detail(json!({"participation_at_each_step": parts}))
        .note("class boundaries are C (Issue 2.3); measured P/D fact: participation stays Included across every crossing (Close is never mapped to exclusion)"));
    su.emit(Check::measure("S-22.c", "effects-only-where-declared",
        json!({"after_close": {"close": 1, "gate_resolved": 0}, "final": {"close": 1, "gate_resolved": 0}, "participation_changes": 0}),
        json!({"after_close": after_close, "final": sink.json(), "participation_changes": parts.windows(2).filter(|w| w[0]["participation"] != w[1]["participation"]).count()})));
}

pub fn s23(su: &mut Suite, c: Cand) {
    let mut r = R::new(c, fx_guide(&format!("{}-s23", c.name())), b_g());
    let r2 = r.w.hex("r2");
    let p0 = r.part("r2");
    let e1 = r.w.app("retire", &[("id", &r2)], Some("alice"));
    let ids = r.verb_ids("recall", &[]);
    let rec1 = r.compose(&ids, None);
    let p1 = r.part("r2");
    let e2 = r.w.update("r2", Some("active"), &[], Some("alice"));
    let ids = r.verb_ids("recall", &[]);
    let rec2 = r.compose(&ids, None);
    let p2 = r.part("r2");
    su.emit(
        Check::unsupported(
            "S-23.a",
            "ordinary-trace",
            NOTP,
            json!({"transition_events": 2}),
            json!({"transition_events": 0}),
        )
        .detail(json!({"journal_status_writes": status_sets(&mut r.w, "g", "r2")})),
    );
    let pchanges = [(&p0, &p1), (&p1, &p2)]
        .iter()
        .filter(|(a, b)| a["participation"] != b["participation"])
        .count();
    su.emit(Check::measure("S-23.b", "no-class-events-no-errors",
        json!({"class_events": 0, "participation_changes": 0, "errors": false}),
        json!({"class_events": 0, "participation_changes": pchanges, "errors": e1.is_err() || e2.is_err()}))
        .detail(json!({"r2": [p0, p1, p2]}))
        .note("class_events is 0 by construction (P/D have no class surface); D maps guidance active/retired -> Included so a lifecycle move is not a participation change"));
    su.emit(Check::measure("S-23.c", "recall-follows-status",
        json!({"after_retire_includes_r2": false, "after_reactivate_includes_r2": true}),
        json!({"after_retire_includes_r2": has(&rec1, "r2"), "after_reactivate_includes_r2": has(&rec2, "r2")})));
}

pub fn s24(su: &mut Suite, c: Cand) {
    let mut r = R::issue(c, "s24");
    let sink = r.w.sink(false);
    let st0 = r.st();
    let status0 = st0.nodes[&r.w.hex("t1")].eff.clone();
    let n0 = r.w.ops("w").len();
    r.excl("t1", "curator");
    r.incl("t1", "curator");
    r.clear("t1", "curator");
    let ops = r.w.ops("w");
    let new: Vec<_> = ops.iter().skip(n0).collect();
    let wf = new.iter().filter(|i| is_workflow(i)).count();
    let status1 = r.st().nodes[&r.w.hex("t1")].eff.clone();
    su.emit(Check::measure("S-24.a", "no-workflow-transitions",
        json!({"participation_writes": 3, "workflow_transitions": 0}),
        json!({"participation_writes": new.iter().filter(|i| matches!(&i.op, Op::Set { field, .. } if field == c.key())).count(), "workflow_transitions": wf}))
        .detail(json!({"entries": new.iter().map(|i| render(&r.w, i)).collect::<Vec<_>>(), "cost": r.cost("exclude, re-include, clear t1", new.len())})));
    su.emit(Check::measure("S-24.b", "no-class-boundary",
        json!({"status_unchanged": true, "class_boundary_records": 0}),
        json!({"status_unchanged": status0 == status1, "class_boundary_records": 0}))
        .note("status (the only progress authority) unchanged, so no class could change; P/D emit no class records"));
    su.emit(Check::measure(
        "S-24.c",
        "zero-effects",
        json!({"effects": 0}),
        json!({"effects": sink.total()}),
    ));
    let _ = strip_time(&json!({}));
}
