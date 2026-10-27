//! Class scenarios F-01..F-08 (S-01..S-24) for C-derived and C-register
//! (layer `candidate-model`). Each function performs the scenario's
//! user-visible operations against real scratch stores, asks the
//! candidate's OWN class model (`layer.rs` dispatch), takes visibility /
//! participation answers from a named BASE (V-rich, P or D of Issues
//! 2.1/2.2, recorded in `detail.base`) and compares with the frozen oracle.
//! Where the oracle's literal observable presupposes a mechanism, the
//! expectation is the candidate's declared reading of the same required
//! outcome and the note says so.
//!
//! Readiness, satisfaction and blockers are ALWAYS the shipped
//! `readiness_with`; classes never feed it (S-20 reports a class
//! interpretation as a separate, labelled model overlay).
//!
//! MIT, James Dixson.

use pim_app::node::{NodeCommand, RmArgs};
use pim_core::{ActorId, Mutation, NodeId, Op, Props};
use pim_plan008_probes::{Check, Suite};
use serde_json::{Value, json};

use crate::c_derived as cd;
use crate::c_register as cr;
use crate::cand::{b_all, b_g, b_w, is_workflow};
use crate::common::{Binds, blockers, ready_has};
use crate::fixture::*;
use crate::layer::*;
use crate::v_model as vm;

pub const LIB: &str = "library-limitation";
pub const TECH: &str = "probe-technique: history = Journal::replay (lamport prefix) folded by the library Materializer";
pub const EVM: &str = "class events are a CANDIDATE-MODEL stream (C-derived: derived on read by diffing the class across journal positions; C-register: register writes that change the value); the shipped library emits only Close/GateResolved";
pub const DRIFT: &str =
    "torn-state-exposure (shipped verbs write no class register; the register drifts)";
pub const BYDESIGN_R: &str =
    "by-design (C-register: the class is a stored value, independent of spec and state)";

pub fn bv() -> Value {
    json!(Base::V.name())
}

fn base(b: Base) -> Value {
    json!(b.name())
}

pub fn t2_d1() -> Value {
    json!([{"node": "t2", "edge": "d1", "type": "blocks", "reason": "unsatisfied - t2 not in done statuses"}])
}

fn note2(c: CC, d: &str, r: &str) -> String {
    match c {
        CC::Derived => d.to_string(),
        CC::Register => r.to_string(),
    }
}

// ================================================================ F-01

pub fn s01(su: &mut Suite, c: CC) {
    let mut x = X::issue(c, "s01");
    let (j0, p0) = x.w.fp();
    let work = x.v_list(&vm::pol_default1("w", Some("task"), false, false, false));
    let rec = x.v_list(&vm::pol_record("w", Some("task"), false));
    let t3 = x.w.show("t3").unwrap();
    let ct3 = x.class("t3");
    let all = x.classes("w");
    let (j1, p1) = x.w.fp();
    su.emit(
        Check::measure("S-01.a", "default-work-listing",
            json!({"listing": set(&["t1", "t2", "t4", "t5", "t6", "t7", "t8", "t9"])}), json!({"listing": work}))
            .detail(json!({"base": bv(), "t3_class": ct3, "seed_register_writes": x.seed_writes}))
            .note("listing = base V-rich POL-ISSUE-DEFAULT-1 view; the class column is computed alongside and hides nothing"),
    );
    su.emit(
        Check::measure(
            "S-01.b",
            "record-listing",
            json!({"listing": set(&["t1", "t2", "t3", "t4", "t5", "t6", "t7", "t8", "t9"])}),
            json!({"listing": rec}),
        )
        .detail(json!({"base": bv()}))
        .control(
            "NC-01-1",
            json!({"listing": set(&["t1", "t2", "t4", "t5", "t6", "t7", "t8", "t9"])}),
        ),
    );
    su.emit(Check::measure("S-01.c", "point-read-t3",
        json!({"found": true, "status": "closed", "close_reason": "postmortem: root cause X", "class": "done"}),
        json!({"found": true, "status": t3["effective_status"], "close_reason": t3["close_reason"], "class": ct3["class"]}))
        .detail(json!({"t3_class": ct3})));
    su.emit(Check::measure("S-01.d", "t3-done-not-excluded",
        json!({"class": "done", "in_record_listing": true, "excluded_because_done": false, "tombstoned": false}),
        json!({"class": ct3["class"], "in_record_listing": has(&rec, "t3"), "excluded_because_done": !has(&rec, "t3"), "tombstoned": t3["tombstoned"]}))
        .detail(json!({"base": bv()}))
        .note("done is a progress answer only; the class layer has no selection effect"));
    su.emit(
        Check::measure(
            "S-01.e",
            "journal-unchanged",
            json!({"journal_equal": true, "projection_equal": true}),
            json!({"journal_equal": j0 == j1, "projection_equal": p0 == p1}),
        )
        .detail(json!({"class_queries": all.as_object().map(|m| m.len())}))
        .note("reads include a class query of every node of w"),
    );
}

pub fn s02(su: &mut Suite, c: CC) {
    let mut x = X::guide(c, "s02");
    let (j0, _) = x.w.fp();
    let rec = x.verb_list("g", "recall", &[]);
    let rec_repo = x.verb_list("g", "recall", &[("scope", "repo")]);
    let cl = json!({"r2": x.class("r2"), "gd1": x.class("gd1")});
    su.emit(
        Check::measure(
            "S-02.a",
            "recall-default",
            json!({"recall": set(&["r2", "gd1"])}),
            json!({"recall": rec}),
        )
        .detail(json!({"base": "V-shipped recall verb (shipped declarative view)", "classes": cl, "seed_register_writes": x.seed_writes}))
        .note("guidance declares no class table: recall needs no class")
        .control("NC-01-2", json!({"recall": set(&["r1", "r2", "gd1"])})),
    );
    su.emit(Check::measure(
        "S-02.b",
        "recall-scope-repo",
        json!({"recall": set(&["r2", "gd1"])}),
        json!({"recall": rec_repo}),
    ));
    let r1 = x.w.show("r1").unwrap();
    let c1 = x.class("r1");
    su.emit(Check::measure("S-02.c", "point-read-r1",
        json!({"found": true, "status": "superseded", "core_closed": false, "tombstoned": false, "class": null, "reported_done": false}),
        json!({"found": true, "status": r1["effective_status"], "core_closed": r1["status"] == "closed", "tombstoned": r1["tombstoned"], "class": c1["class"], "reported_done": c1["class"] == "done"}))
        .detail(json!({"r1_class": c1})));
    su.emit(Check::measure(
        "S-02.d",
        "edges-of-r1",
        json!({"incoming": ["s1"]}),
        json!({"incoming": x.w.edges_of("r1", true)}),
    ));
    let c0 = x.class("r2");
    for _ in 0..5 {
        x.verb_list("g", "recall", &[]);
        x.class("r2");
    }
    let again = x.verb_list("g", "recall", &[]);
    let (j1, _) = x.w.fp();
    su.emit(Check::measure("S-02.e", "r2-stays-recalled",
        json!({"r2_recalled": true, "writes": 0, "class_unchanged": true}),
        json!({"r2_recalled": has(&again, "r2"), "writes": j1.len - j0.len, "class_unchanged": x.class("r2") == c0})));
}

pub fn s03(su: &mut Suite, c: CC) {
    let mut x = X::prov(c, "s03");
    let wr = x.go("c1", T::Status("accepted"), "assessor").unwrap();
    let ex = x.explain("p");
    let c2_held = ex["blocked"]["c2"]
        .as_array()
        .is_some_and(|a| a.iter().any(|b| b["node"] == "c1"));
    let cc1 = x.class("c1");
    su.emit(
        Check::measure(
            "S-03.a",
            "pending-after-acceptance",
            json!({"c1_pending": false, "c2_held_by_c1": false}),
            json!({"c1_pending": ready_has(&ex, "c1"), "c2_held_by_c1": c2_held}),
        )
        .detail(json!({"c1_class": cc1, "cost": x.cost("accept c1", wr), "seed_register_writes": x.seed_writes}))
        .note("pending = membership of the shipped ready list; the class is not consulted"),
    );
    let claims = json!({"name": "claims", "scope": ["p"], "nodes": {"kind": "claim"}});
    let all = x.v_list(&claims);
    let st = x.st();
    su.emit(Check::measure("S-03.b", "claims-of-record",
        json!({"c1_listed": true, "c1_status": "accepted", "c1_class": "done"}),
        json!({"c1_listed": has(&all, "c1"), "c1_status": st.nodes[&x.w.hex("c1")].eff, "c1_class": cc1["class"]}))
        .detail(json!({"base": bv()})));
    su.emit(Check::measure(
        "S-03.c",
        "all-claims",
        json!({"listing": set(&["c1", "c2"])}),
        json!({"listing": all}),
    ));
    su.emit(
        Check::measure(
            "S-03.d",
            "c1-not-excluded-because-done",
            json!({"class": "done", "listed": true}),
            json!({"class": cc1["class"], "listed": has(&all, "c1")}),
        )
        .detail(json!({"base": bv(), "c2_class": x.class("c2")})),
    );
}

// ================================================================ F-04 (C-register only)

pub fn s10(su: &mut Suite, c: CC) {
    let mut x = X::issue(c, "s10");
    let sink = x.w.sink(false);
    let (j0, _) = x.w.fp();
    let n0 = x.w.ops("w").len();
    let res = cr::coupled(
        &mut x.w,
        &x.b,
        "t1",
        vec![Op::Close {
            reason: Some("done".into()),
        }],
        "closed",
        "alice",
    );
    let (j1, _) = x.w.fp();
    let t1 = x.w.show("t1").unwrap();
    let ct1 = x.class("t1");
    su.emit(Check::measure("S-10.a", "coupled-close-and-class",
        json!({"applied": true, "t1_status": "closed", "close_reason": "done", "class": "done", "consistency": "consistent"}),
        json!({"applied": res.is_ok(), "t1_status": t1["effective_status"], "close_reason": t1["close_reason"], "class": ct1["class"], "consistency": ct1["consistency"]}))
        .note("CR-COUPLE: the close verb's state op AND the class register Set in ONE Store::apply batch"));
    let new: Vec<Value> =
        x.w.ops("w")
            .iter()
            .skip(n0)
            .map(|i| json!(op_name(&i.op)))
            .collect();
    su.emit(Check::unsupported("S-10.b", "coupled-journal-growth", LIB,
        json!({"entries": 2, "ops": ["close", "set:p8.c.class"], "operation_identity": "shared"}),
        json!({"entries": j1.len - j0.len, "ops": new, "operation_identity": "none (one Store::apply append; iotas carry no batch/operation id)"}))
        .detail(json!({"cost": x.cost("close t1 (class follows)", j1.len - j0.len)}))
        .note("entries are exactly the declared two and are appended atomically, but the shipped Iota has no operation identity (isolation.md mismatch 3)"));
    let before = x.w.fp();
    let v0 = (
        x.v_list(&vm::pol_default1("w", None, false, false, false)),
        x.explain("w"),
        x.class("t7"),
    );
    let t7 = x.w.nid("t7");
    let e =
        x.w.apply(
            "w",
            vec![
                Mutation {
                    target: Some(t7),
                    by: Some(ActorId::new("alice")),
                    op: Op::Set {
                        field: "status".into(),
                        value: json!("bogus"),
                    },
                },
                Mutation {
                    target: Some(t7),
                    by: Some(ActorId::new("alice")),
                    op: Op::Set {
                        field: cr::REG.into(),
                        value: json!("done"),
                    },
                },
            ],
        )
        .unwrap_err();
    let after = x.w.fp();
    let v1 = (
        x.v_list(&vm::pol_default1("w", None, false, false, false)),
        x.explain("w"),
        x.class("t7"),
    );
    su.emit(Check::measure(
        "S-10.c",
        "invalid-coupled-op-refused",
        json!({"refused": true, "error": {"code": "appspec_violation", "rule": "unknown_status"}}),
        json!({"refused": true, "error": err_json(&e)}),
    ));
    su.emit(
        Check::measure("S-10.d", "refusal-invariance",
            json!({"journal_len_delta": 0, "journal_hash_equal": true, "projection_equal": true, "default_listing_equal": true, "readiness_equal": true, "t7_class_unchanged": true, "effects": 1}),
            json!({"journal_len_delta": after.0.len as i64 - before.0.len as i64, "journal_hash_equal": after.0.hash == before.0.hash, "projection_equal": after.1 == before.1, "default_listing_equal": v0.0 == v1.0, "readiness_equal": v0.1 == v1.1, "t7_class_unchanged": v0.2 == v1.2, "effects": sink.total()}))
            .detail(json!({"base": bv()}))
            .note("effects=1 is the Close of t1 in (a); the refused batch wrote neither the bogus status nor the register")
            .control("NC-04-1", json!({"journal_len_delta": 1, "journal_hash_equal": true, "projection_equal": true, "default_listing_equal": true, "readiness_equal": true, "t7_class_unchanged": true, "effects": 1})),
    );
}

pub fn s11(su: &mut Suite, c: CC) {
    let mut x = X::issue(c, "s11");
    let sink = x.w.sink(false);
    let before = x.w.fp();
    let c0 = x.class("t2");
    let n = ns("w");
    let create = Mutation::create("task", props(json!({"title": "t10"})));
    let t10 = pim_app::with_store!(x.w.cx.opened(), s => s.predict_create_ids(&n, std::slice::from_ref(&create))).unwrap()[0];
    let missing = NodeId::from_bytes([7; 32]);
    let t2 = x.w.nid("t2");
    let res = x.w.apply(
        "w",
        vec![
            create,
            Mutation {
                target: Some(t2),
                by: Some(ActorId::new("alice")),
                op: Op::Set {
                    field: cr::REG.into(),
                    value: json!("in-progress"),
                },
            },
            Mutation::edge_add(t10, t2, "blocks", Props::new()),
            Mutation::edge_add(t10, missing, "blocks", Props::new()),
        ],
    );
    let after = x.w.fp();
    let st = x.st();
    su.emit(
        Check::measure(
            "S-11.a",
            "batch-refused",
            json!({"refused": true, "code": "not_found"}),
            json!({"refused": res.is_err(), "code": res.as_ref().err().map(|e| e.code())}),
        )
        .note("the batch also carried a class-register write on t2"),
    );
    su.emit(Check::measure(
        "S-11.b",
        "no-t10",
        json!({"t10_in_state": false, "t2_class_unchanged": true}),
        json!({"t10_in_state": st.nodes.contains_key(&t10.to_hex()), "t2_class_unchanged": x.class("t2") == c0}),
    ));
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

pub fn s12(su: &mut Suite, c: CC) {
    let mut a = X::issue(c, "s12a");
    let r0 = a.class("t2");
    let n0 = a.w.ops("w").len();
    a.pd_set(Base::P, "t2", Some("Excluded"), "planner");
    let creg =
        a.w.ops("w")
            .iter()
            .skip(n0)
            .filter(|i| matches!(&i.op, Op::Set { field, .. } if field == cr::REG))
            .count();
    let st = a.st();
    let (d1, r1) = (a.w.hex("d1"), a.w.hex("r1"));
    let xa = a.explain("w");
    su.emit(Check::measure("S-12.a", "uncoupled",
        json!({"d1": "Included", "r1": "Included", "t2_class_unchanged": true, "class_register_writes": 0}),
        json!({"d1": crate::p_model::edge_part(&st, &d1)["participation"], "r1": crate::p_model::edge_part(&st, &r1)["participation"], "t2_class_unchanged": a.class("t2") == r0, "class_register_writes": creg}))
        .detail(json!({"base": base(Base::P), "t2": a.pd_part(Base::P, "t2")}))
        .note("participation is the base P register; excluding t2 touches neither its edges nor its class register"));
    let mut b = X::issue(c, "s12b");
    let r0b = b.class("t2");
    let n0 = b.w.ops("w").len();
    let res = crate::p_model::exclude_coupled(&mut b.w, "t2", "planner");
    let new: Vec<_> = b.w.ops("w").into_iter().skip(n0).collect();
    let lams: Vec<u64> = new.iter().map(|i| i.lamport).collect();
    let contiguous = lams.windows(2).all(|w| w[1] == w[0] + 1);
    let st = b.st();
    let xb = b.explain("w");
    su.emit(Check::measure("S-12.b", "coupled",
        json!({"applied": true, "d1": "Excluded", "r1": "Excluded", "one_apply_batch": true, "t2_class_unchanged": true, "class_register_writes": 0}),
        json!({"applied": res.is_ok(), "d1": crate::p_model::edge_part(&st, &d1)["participation"], "r1": crate::p_model::edge_part(&st, &r1)["participation"], "one_apply_batch": res.as_ref().ok() == Some(&new.len()) && contiguous, "t2_class_unchanged": b.class("t2") == r0b, "class_register_writes": new.iter().filter(|i| matches!(&i.op, Op::Set { field, .. } if field == cr::REG)).count()}))
        .detail(json!({"base": base(Base::P), "entries": new.len()}))
        .note("base P's opt-in COUP-P-EDGES (one atomic apply batch, P's declared reading of 'one operation identity'); the class register is not part of participation coupling"));
    su.emit(Check::measure(
        "S-12.c",
        "t4-blocked-in-both",
        json!({"a": t2_d1(), "b": t2_d1(), "t2_class": "to-do"}),
        json!({"a": blockers(&xa, "t4"), "b": blockers(&xb, "t4"), "t2_class": b.cls("t2")}),
    ));
}

// ================================================================ F-06

pub fn s16(su: &mut Suite, c: CC) {
    let mut w = W::new(
        &format!("{}-s16", c.tag()),
        Backend::Sqlite,
        "w",
        None,
        "probe-r1",
    );
    w.create("n1", "note", &[], &["title=n1"], &[]);
    w.bind("w", Some("issue"));
    w.app_create("t1", "create", &[("title", "a")], None);
    let mut x = X::new(c, w, b_w());
    let tasks = x.v_list(&vm::pol_default1("w", Some("task"), false, false, false));
    let all = x.v_list(&vm::pol_record("w", None, true));
    let ex = x.explain("w");
    su.emit(
        Check::measure(
            "S-16.a",
            "kind-task-default",
            json!({"n1_listed": false}),
            json!({"n1_listed": has(&tasks, "n1")}),
        )
        .detail(json!({"base": bv()})),
    );
    su.emit(
        Check::measure(
            "S-16.b",
            "all-nodes",
            json!({"n1_listed": true}),
            json!({"n1_listed": has(&all, "n1")}),
        )
        .detail(json!({"base": bv()})),
    );
    let rd: Vec<Value> = ex["diagnostics"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|d| d.as_str().unwrap_or("").starts_with("n1:"))
        .cloned()
        .collect();
    su.emit(Check::measure("S-16.c", "n1-readiness-treatment",
        json!({"n1_treatment_reported": true, "n1_ready_by_library": true}),
        json!({"n1_treatment_reported": !rd.is_empty(), "n1_ready_by_library": ready_has(&ex, "n1")}))
        .detail(json!({"diagnostic": rd}))
        .note("explanation over the shipped readiness (neutral helper from Issue 2.2); classes do not feed readiness"));
    let cn = x.class("n1");
    let ct = x.class("t1");
    let (explicit, by_mapping) = match c {
        CC::Derived => (
            cn["source"] == "unmapped"
                && cn["diagnostics"].as_array().is_some_and(|a| {
                    a.iter()
                        .any(|d| d.as_str().unwrap_or("").contains("kind note"))
                }),
            cn["class"].is_string(),
        ),
        CC::Register => (
            cn["source"] == "register-absent",
            cn["class"].is_string() && cn["consistency"] == "consistent",
        ),
    };
    su.emit(
        Check::measure("S-16.d", "n1-class-diagnostic",
            json!({"explicit": true, "classified_by_mapping": false}),
            json!({"explicit": explicit, "classified_by_mapping": by_mapping}))
            .detail(json!({"n1": cn, "t1": ct, "distinguishes_n1_from_mapped_t1": cn["source"] != ct["source"], "seed_register_writes": x.seed_writes}))
            .note(note2(c,
                "C-derived: explicit 'unmapped: kind note not declared' diagnostic, no class",
                "C-register: n1 has NO register (CR-SEED skips undeclared kinds) and reports register-absent (its declared default); it cannot say WHY the register is absent - unmapped kind and never-written look identical without the CR-CONS table"))
            .control("NC-06-1", json!({"explicit": false, "classified_by_mapping": true})),
    );
    if c == CC::Register {
        let wr = cr::write(&mut x.w, "n1", Some("none"), "curator").unwrap();
        let cn2 = x.class("n1");
        su.emit(Check::measure("S-16.d", "explicit-no-class-register",
            json!({"source": "explicit-register", "class": "none", "distinguished_from_absent": true, "flagged_undeclared_kind": true}),
            json!({"source": cn2["source"], "class": cn2["class"], "distinguished_from_absent": cn2["source"] != cn["source"], "flagged_undeclared_kind": cn2["consistency"].as_str().unwrap_or("").contains("kind note not declared")}))
            .detail(json!({"n1": cn2, "cost": x.cost("record explicit no-class for n1", wr)}))
            .variant("explicit-none")
            .note("register absent vs explicit no-class (value 'none') are distinguishable; the explicit write costs one journaled Set and is still flagged against the spec"));
    }
}

pub fn s17(su: &mut Suite, c: CC) {
    let (w, _) = fx_onto(&format!("{}-s17", c.tag()));
    let mut x = X::new(c, w, Binds::new());
    let def = json!({"name": "default", "scope": ["o"], "nodes": {"all": true}});
    let out = x.v_eval(&def);
    let all = x.w.l.names(out.nodes.clone());
    su.emit(
        Check::measure(
            "S-17.a",
            "default-listing",
            json!({"listing": set(&["dog", "canine", "mammal", "organ"])}),
            json!({"listing": all}),
        )
        .detail(json!({"base": bv()})),
    );
    let cdog = x.class("dog");
    let answer = |v: &Value| -> Value {
        let s = v["source"].as_str().unwrap_or("");
        let k = v["consistency"].as_str().unwrap_or("");
        if v["class"].is_null()
            && (s == "no class / unbound" || k.starts_with("no class / unbound"))
        {
            json!("no class / unbound")
        } else {
            v["class"].clone()
        }
    };
    su.emit(Check::measure("S-17.b", "class-of-dog",
        json!({"class": "no class / unbound", "to_do": false, "done": false}),
        json!({"class": answer(&cdog), "to_do": cdog["class"] == "to-do", "done": cdog["class"] == "done"}))
        .detail(json!({"dog": cdog})));
    // Counterexample: can a class be forced onto an ontology concept?
    match c {
        CC::Derived => {
            let (j0, _) = x.w.fp();
            let a = cd::write_attempt("done");
            let (j1, _) = x.w.fp();
            su.emit(Check::measure("S-17.b", "forced-class-attempt",
                json!({"outcome": "refused", "journal_unchanged": true, "class_after": "no class / unbound"}),
                json!({"outcome": a["outcome"], "journal_unchanged": j0 == j1, "class_after": answer(&x.class("dog"))}))
                .detail(json!({"attempt": a}))
                .variant("forced")
                .note("a derived class has no write path: nothing can force a progress class onto an unbound ontology concept"));
        }
        CC::Register => {
            let b = x.b.clone();
            let r = cr::write_guarded(&mut x.w, &b, "dog", "done", "curator");
            let cd2 = x.class("dog");
            su.emit(Check::measure("S-17.b", "forced-class-attempt",
                json!({"guarded_write_accepted": true, "class": "done", "consistency": "unchecked: unbound namespace, no consistency table"}),
                json!({"guarded_write_accepted": r.is_ok(), "class": cd2["class"], "consistency": cd2["consistency"]}))
                .variant("forced")
                .note("HAZARD (measured): the guard has no table for an unbound namespace, so a progress class 'done' is accepted on an ontology concept and nothing can ever validate or retire it"));
        }
    }
    let ready = x.w.app("ready", &[], None);
    su.emit(Check::measure("S-17.c", "readiness-request",
        json!({"reported": "not-applicable (no spec bound)", "code": "invalid_args"}),
        json!({"reported": if ready.is_err() { "not-applicable (no spec bound)" } else { "answered" }, "code": ready.as_ref().err().map(|e| e.code())})));
    let unbound_diag = out.diags.iter().any(|d| d.contains("unbound namespace"));
    su.emit(Check::measure("S-17.d", "participation-of-dog",
        json!({"member": true, "reported_as": "view default over an unbound namespace (diagnostic)"}),
        json!({"member": has(&all, "dog"), "reported_as": if unbound_diag { "view default over an unbound namespace (diagnostic)" } else { "silent" }}))
        .detail(json!({"base": bv(), "diags": out.diags}))
        .note("base V-rich has no participation register: dog is listed by the view default and the view reports the unbound namespace"));
}

// ================================================================ F-07

pub fn s18(su: &mut Suite, c: CC) {
    let mut w = fx_issue_mixed(&format!("{}-s18", c.tag()), Backend::Sqlite);
    w.bind("p", Some("provenance"));
    fill_prov(&mut w);
    w.app_create("cx", "claim-fact", &[("statement", "cx")], None);
    let res = w.edge("cw1", "cx", "t3", "cites-work", &[], Some("w"), None);
    let mut x = X::new(c, w, b_all());
    su.emit(Check::measure("S-18.a", "create-cw1",
        json!({"refused": true, "error": {"code": "appspec_violation", "rule": "unknown_edge_type"}}),
        json!({"refused": res.is_err(), "error": res.as_ref().err().map(err_json)}))
        .note("classes declare no edge type; creation is governed by the shipped specs"));
    let cx = x.w.hex("cx");
    let before = (x.st().nodes[&cx].eff.clone(), x.cls("cx"));
    let mut t3c = vec![x.cls("t3")];
    x.go("t3", T::Reopen, "alice").unwrap();
    t3c.push(x.cls("t3"));
    x.go("t3", T::Close(Some("again")), "alice").unwrap();
    t3c.push(x.cls("t3"));
    let after = (x.st().nodes[&cx].eff.clone(), x.cls("cx"));
    su.emit(
        Check::measure("S-18.b", "cx-after-t3-close-reopen",
            json!({"before": "proposed", "after": "proposed", "class_before": "in-progress", "class_after": "in-progress"}),
            json!({"before": before.0, "after": after.0, "class_before": before.1, "class_after": after.1}))
            .detail(json!({"t3_class_trace": t3c}))
            .note("t3 crossed done -> to-do -> done; the claim's class never moved")
            .control("NC-07-1", json!({"before": "proposed", "after": "changed", "class_before": "in-progress", "class_after": "in-progress"})),
    );
    let ex = x.explain("p");
    su.emit(Check::measure(
        "S-18.c",
        "pending-in-p",
        json!({"cx_blockers": null, "cx_ready": true}),
        json!({"cx_blockers": ex["blocked"].get("cx"), "cx_ready": ready_has(&ex, "cx")}),
    ));
    su.emit(Check::unsupported("S-18.d", "what-cites-t3", "unmet-adoption-requirement",
        json!({"result": [{"node": "cx", "app": "provenance", "spec": "P1"}]}),
        json!({"result": x.w.edges_of("t3", true).into_iter().filter(|e| e.starts_with("cw")).collect::<Vec<_>>()}))
        .note("no shipped AppSpec declares cites-work (unmet app-declaration requirement); classes add no cross-namespace query"));
}

pub fn s19(su: &mut Suite, c: CC) {
    let mut w = fx_issue(&format!("{}-s19", c.tag()), Backend::Sqlite, "probe-r1");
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
    let mut x = X::new(
        c,
        w,
        [
            crate::cand::bind("w", "H1", issue()),
            crate::cand::bind("p", "P1", provenance()),
        ]
        .into_iter()
        .collect(),
    );
    let c0 = x.class("cx");
    let x0 = x.explain("p");
    x.w.use_ns("w");
    let t3 = x.w.hex("t3");
    x.w.node(NodeCommand::Rm(RmArgs {
        id: t3,
        yes: true,
        by: None,
    }))
    .unwrap();
    x.w.use_ns("p");
    let sink = x.w.sink(false);
    x.w.rebuild();
    let c1 = x.class("cx");
    let x1 = x.explain("p");
    su.emit(Check::measure("S-19.a", "cx-unaffected",
        json!({"class_equal": true, "class": "in-progress", "cx_ready_before": true, "cx_ready_after": true}),
        json!({"class_equal": c0 == c1, "class": c1["class"], "cx_ready_before": ready_has(&x0, "cx"), "cx_ready_after": ready_has(&x1, "cx")}))
        .detail(json!({"t3_class_after_tombstone": x.class("t3")})));
    su.emit(Check::measure(
        "S-19.b",
        "rebuild-zero-effects",
        json!({"effects": 0}),
        json!({"effects": sink.total()}),
    ));
    let pr = x.w.proj();
    let cxn = pr.get(&x.w.nid("cx")).unwrap();
    let refs: Vec<Value> = cxn
        .refs
        .iter()
        .map(|r| json!({"target_is_verbatim": r.target == target, "role": r.role}))
        .collect();
    su.emit(Check::measure(
        "S-19.c",
        "ref-retained",
        json!({"refs": [{"target_is_verbatim": true, "role": "cites"}]}),
        json!({"refs": refs}),
    ));
}

/// CS-1 (proposed class-satisfaction overlay, model only): a blocker of
/// `n` counts as satisfied iff its class under ITS OWN app is `done`.
fn class_ready(x: &mut X, ex: &Value, n: &str) -> (bool, Value) {
    if ready_has(ex, n) {
        return (true, json!([]));
    }
    let Some(bs) = ex["blocked"].get(n).and_then(Value::as_array).cloned() else {
        return (false, json!("ineligible"));
    };
    let mut rem = vec![];
    for b in bs {
        let bl = b["node"].as_str().unwrap().to_string();
        let cls = x.cls(&bl);
        if cls != "done" {
            rem.push(json!({"node": bl, "class": cls}));
        }
    }
    (rem.is_empty(), json!(rem))
}

pub fn s20(su: &mut Suite, c: CC) {
    let mut w = fx_issue_mixed(&format!("{}-s20", c.tag()), Backend::Sqlite);
    w.bind("p", Some("provenance"));
    fill_prov(&mut w);
    let mut x = X::new(c, w, b_all());
    x.go("c1", T::Status("accepted"), "assessor").unwrap();
    x.w.use_ns("w");
    x.w.app_create("t11", "create", &[("title", "t11")], None);
    x.w.edge("d9", "t11", "c1", "blocks", &[], Some("p"), None)
        .unwrap();
    let ex = x.explain("w");
    let cc1 = x.class("c1");
    let ci = format!(
        "class overlay CS-1 (proposed): a blocker is satisfied iff its class is done under ITS OWN app; c1: {}",
        match c {
            CC::Derived => cc1["source"].as_str().unwrap_or("").to_string(),
            CC::Register => format!(
                "register {} ({})",
                cc1["class"],
                cc1["consistency"].as_str().unwrap_or("")
            ),
        }
    );
    su.emit(Check::measure("S-20.a", "interpretations-reported",
        json!({"library": "source-spec issue@1 (H1) via library readiness_with over namespace w (effective status)", "class_overlay_named": true}),
        json!({"library": ex["interpretation"], "class_overlay_named": ci.contains("CS-1")}))
        .detail(json!({"class_interpretation": ci})));
    su.emit(Check::measure("S-20.b", "source-spec-interpretation",
        json!({"t11_ready": false, "t11_blockers": [{"node": "c1", "edge": "d9", "type": "blocks", "reason": "unsatisfied - c1 not in done statuses"}]}),
        json!({"t11_ready": ready_has(&ex, "t11"), "t11_blockers": blockers(&ex, "t11")})));
    let (r, rem) = class_ready(&mut x, &ex, "t11");
    su.emit(Check::measure("S-20.c", "class-interpretation",
        json!({"t11_ready": true, "remaining": []}),
        json!({"t11_ready": r, "remaining": rem}))
        .detail(json!({"c1_class": cc1}))
        .note(note2(c,
            "MODEL overlay CS-1 over the shipped blockers: c1 is done under CM-1@P1, so the cross-app blocker is satisfied by class; the shipped readiness is unchanged (S-20.b)",
            "MODEL overlay CS-1 over the shipped blockers using c1's REGISTER; satisfaction now depends on a mutable register that can drift from c1's status (torn-state exposure)")));
    su.emit(Check::measure(
        "S-20.d",
        "not-silent",
        json!({"interpretation_reported": true}),
        json!({"interpretation_reported": ex["interpretation"].is_string()}),
    ));
}

// ================================================================ F-08

pub fn s21(su: &mut Suite, c: CC) {
    let mut x = X::issue(c, "s21");
    let sink = x.w.sink(false);
    let n0 = x.w.ops("w").len();
    let mut cls = vec![x.cls("t1")];
    x.go("t1", T::Status("blocked"), "alice").unwrap();
    cls.push(x.cls("t1"));
    x.go("t1", T::Status("open"), "alice").unwrap();
    cls.push(x.cls("t1"));
    let (tr, ev) = x.events("w", "t1");
    let complete = tr
        .iter()
        .all(|t| t["node"] == "t1" && t["by"] == "alice" && t["identity"].is_string());
    let regw =
        x.w.ops("w")
            .iter()
            .skip(n0)
            .filter(|i| matches!(&i.op, Op::Set { field, .. } if field == cr::REG))
            .count();
    su.emit(Check::measure("S-21.a", "ordinary-transition-trace",
        json!({"transitions": ["open->blocked", "blocked->open"], "node_actor_identity": true}),
        json!({"transitions": arrows(&tr), "node_actor_identity": complete}))
        .detail(json!({"trace": tr}))
        .note("ordinary transitions DERIVED from journal status changes (candidate-model trace; identity = iota stamp lamport@replica - the library has no transition event and no batch id)"));
    su.emit(
        Check::measure(
            "S-21.b",
            "no-boundary-event",
            json!({"class_events": 0, "classes": ["to-do", "to-do", "to-do"]}),
            json!({"class_events": ev.len(), "classes": cls}),
        )
        .detail(json!({"events": ev, "class_register_writes": regw}))
        .note(EVM)
        .control(
            "NC-08-1",
            json!({"class_events": 1, "classes": ["to-do", "to-do", "to-do"]}),
        ),
    );
    su.emit(Check::measure(
        "S-21.c",
        "host-effects",
        json!({"effects": 0}),
        json!({"effects": sink.total()}),
    ));
}

pub fn s22(su: &mut Suite, c: CC) {
    let mut x = X::issue(c, "s22");
    let sink = x.w.sink(false);
    x.go("t1", T::Status("in_progress"), "alice").unwrap();
    x.go("t1", T::Close(None), "alice").unwrap();
    let after_close = sink.json();
    x.go("t1", T::Reopen, "alice").unwrap();
    let (tr, ev) = x.events("w", "t1");
    su.emit(
        Check::measure(
            "S-22.a",
            "ordinary-transition-trace",
            json!({"transitions": ["open->in_progress", "in_progress->closed", "closed->open"]}),
            json!({"transitions": arrows(&tr)}),
        )
        .detail(json!({"trace": tr}))
        .note("derived from journal status changes (candidate-model trace)"),
    );
    let linked = !ev.is_empty() && ev.iter().all(|e| e["caused_by"].is_object());
    su.emit(Check::measure("S-22.b", "boundary-trace",
        json!({"boundary_trace": ["to-do->in-progress", "in-progress->done", "done->to-do"], "each_linked_to_cause": true}),
        json!({"boundary_trace": arrows(&ev), "each_linked_to_cause": linked}))
        .detail(json!({"events": ev}))
        .note(note2(c,
            "C-derived: boundaries derived by diffing the class across journal positions, each linked to the iota that caused it",
            "C-register: boundaries = register writes made by the coupled verbs, linked to the state op of the same apply batch (contiguous lamports, same actor)")));
    if c == CC::Register {
        let mut y = X::issue(c, "s22-drift");
        let mut cons = vec![];
        y.shipped("t1", T::Status("in_progress"), "alice").unwrap();
        cons.push(y.class("t1"));
        y.shipped("t1", T::Close(None), "alice").unwrap();
        cons.push(y.class("t1"));
        y.shipped("t1", T::Reopen, "alice").unwrap();
        cons.push(y.class("t1"));
        let (_, ev2) = y.events("w", "t1");
        su.emit(Check::unsupported("S-22.b", "boundary-trace-shipped-verbs", DRIFT,
            json!({"boundary_trace": ["to-do->in-progress", "in-progress->done", "done->to-do"], "each_linked_to_cause": true}),
            json!({"boundary_trace": arrows(&ev2), "each_linked_to_cause": false}))
            .detail(json!({"class_after_each_step": cons, "invalid_steps": cons.iter().filter(|v| cr::invalid(v)).count()}))
            .variant("drift")
            .note("the SAME three transitions through the shipped verbs: no register write, no class event; the register stays to-do and is reported INVALID while t1 is in_progress and closed"));
    }
    su.emit(Check::measure("S-22.c", "effects-only-where-declared",
        json!({"after_close": {"close": 1, "gate_resolved": 0}, "final": {"close": 1, "gate_resolved": 0}, "boundary_events": 3}),
        json!({"after_close": after_close, "final": sink.json(), "boundary_events": ev.len()}))
        .note("three class-boundary crossings dispatched no host effect; the single Close effect is the shipped Close trigger"));
}

pub fn s23(su: &mut Suite, c: CC) {
    let mut x = X::guide(c, "s23");
    let mut cls = vec![x.class("r2")];
    let e1 = x.go("r2", T::Status("retired"), "alice");
    let rec1 = x.verb_list("g", "recall", &[]);
    cls.push(x.class("r2"));
    let e2 = x.go("r2", T::Status("active"), "alice");
    let rec2 = x.verb_list("g", "recall", &[]);
    cls.push(x.class("r2"));
    let (tr, ev) = x.events("g", "r2");
    su.emit(
        Check::measure(
            "S-23.a",
            "ordinary-trace",
            json!({"transitions": ["active->retired", "retired->active"]}),
            json!({"transitions": arrows(&tr)}),
        )
        .detail(json!({"trace": tr})),
    );
    su.emit(Check::measure("S-23.b", "no-class-events-no-errors",
        json!({"class_events": 0, "errors": false, "classes": [null, null, null]}),
        json!({"class_events": ev.len(), "errors": e1.is_err() || e2.is_err(), "classes": cls.iter().map(|v| v["class"].clone()).collect::<Vec<_>>()}))
        .detail(json!({"r2": cls}))
        .note("guidance declares no class table: transitions run, no class answer, no event, no error"));
    su.emit(Check::measure("S-23.c", "recall-follows-status",
        json!({"after_retire_includes_r2": false, "after_reactivate_includes_r2": true}),
        json!({"after_retire_includes_r2": has(&rec1, "r2"), "after_reactivate_includes_r2": has(&rec2, "r2")})));
}

pub fn s24(su: &mut Suite, c: CC) {
    let mut x = X::issue(c, "s24");
    let sink = x.w.sink(false);
    let s0 = x.st().nodes[&x.w.hex("t1")].eff.clone();
    let c0 = x.class("t1");
    let n0 = x.w.ops("w").len();
    x.pd_set(Base::P, "t1", Some("Excluded"), "curator");
    x.pd_set(Base::P, "t1", Some("Included"), "curator");
    x.pd_set(Base::P, "t1", None, "curator");
    // V: switching the default view definition (pure evaluation).
    let v1 = x.v_list(&vm::pol_default1("w", None, false, false, false));
    let v2 = x.v_list(&vm::pol_default2("w", None));
    let ops = x.w.ops("w");
    let new: Vec<_> = ops.iter().skip(n0).collect();
    let wf = new.iter().filter(|i| is_workflow(i)).count();
    let (_, ev) = x.events("w", "t1");
    let s1 = x.st().nodes[&x.w.hex("t1")].eff.clone();
    su.emit(Check::measure("S-24.a", "no-workflow-transitions",
        json!({"participation_writes": 3, "workflow_transitions": 0}),
        json!({"participation_writes": new.iter().filter(|i| matches!(&i.op, Op::Set { field, .. } if field == crate::p_model::NODE_REG)).count(), "workflow_transitions": wf}))
        .detail(json!({"base": [Base::P.name(), Base::V.name()], "v_views_equal": v1 == v2})));
    su.emit(Check::measure("S-24.b", "no-class-boundary",
        json!({"status_unchanged": true, "class_unchanged": true, "class_events": 0}),
        json!({"status_unchanged": s0 == s1, "class_unchanged": x.class("t1") == c0, "class_events": ev.len()}))
        .note(EVM));
    su.emit(Check::measure(
        "S-24.c",
        "zero-effects",
        json!({"effects": 0}),
        json!({"effects": sink.total()}),
    ));
    let _ = b_g();
}
