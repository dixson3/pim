//! Class scenarios F-09..F-18 (S-25..S-58) for C-derived and C-register.
//! Same conventions as `scen_a.rs`. Merge scenarios fork two SQLite replicas
//! from one journal prefix (C-register: the prefix already carries the
//! seeded registers) and deliver both arrival orders to fresh observers
//! (bounded; non-exhaustive per scenarios.json
//! `conflict_pairs_non_exhaustiveness`). Registers are ordinary properties,
//! so they merge by the library's per-field LWW on (lamport, replica) -
//! measured, not assumed.
//!
//! MIT, James Dixson.

use std::collections::{BTreeMap, BTreeSet};

use pim_app::dag::{EdgeCommand, EdgeRmArgs};
use pim_app::node::{CloseArgs, NodeCommand, ReopenArgs, RmArgs};
use pim_core::appspec::readiness::{gate_resolved, readiness_with};
use pim_core::{ActorId, AppSpec, Iota, Journal, Mutation, NodeId, Op, Projection, Store};
use pim_git::GitJournal;
use pim_plan008_probes::{Check, Suite, canonical, projection_fp, scratch, store_fp, strip_time};
use pim_sqlite::SqliteJournal;
use serde_json::{Value, json};

use crate::c_derived as cd;
use crate::c_register as cr;
use crate::cand::{b_all, b_w, bind};
use crate::common::{Pol, Snap, blockers, ready_has};
use crate::fixture::*;
use crate::layer::*;
use crate::scen_a::{BYDESIGN_R, DRIFT, EVM, LIB, TECH, bv, t2_d1};
use crate::v_model as vm;

type Obs = Store<SqliteJournal>;

fn obs_ready(o: &Obs, id: &NodeId) -> bool {
    readiness_with(&issue(), o.projection(), &ns("w"), &gate_resolved).is_ready(id)
}

fn eff(o: &Obs, id: &NodeId) -> String {
    o.get(id)
        .map(|n| AppSpec::effective_status(n).to_string())
        .unwrap_or_default()
}

/// Fork two replicas of FX-ISSUE-A; C-register seeds the base first.
fn fork_c(c: CC, label: &str) -> (X, X) {
    let mut base = fx_issue(
        &format!("{}-{label}-base", c.tag()),
        Backend::Sqlite,
        "base",
    );
    if c == CC::Register {
        cr::seed(&mut base, &b_w());
    }
    let (a, b, _) = fork_from(&format!("{}-{label}", c.tag()), base);
    (X::raw(c, a, b_w()), X::raw(c, b, b_w()))
}

fn obs_class(x: &X, o: &Obs, l: &str) -> Value {
    x.class_in(o.projection(), l)
}

fn obs_events(x: &X, o: &Obs, l: &str) -> (Vec<Value>, Vec<Value>) {
    let ops = o.journal().replay(&ns("w")).unwrap();
    events_of(x, &ops, l)
}

fn sorted_vals(v: Vec<Value>) -> Value {
    let mut a = v;
    a.sort_by_key(canonical);
    json!(a)
}

// ================================================================ F-09

pub fn s25(su: &mut Suite, c: CC) {
    let (mut a, mut b) = fork_c(c, "s25");
    a.go("t1", T::Claim, "alice").unwrap();
    b.go("t1", T::Claim, "bob").unwrap();
    let (oab, _, sab) = observe(&format!("{}-s25-ab", c.tag()), &[&a.w.path, &b.w.path]);
    let (oba, _, sba) = observe(&format!("{}-s25-ba", c.tag()), &[&b.w.path, &a.w.path]);
    let id = a.w.nid("t1");
    let wab = prop(&oab, &id, "assignee");
    let wba = prop(&oba, &id, "assignee");
    let (cab, cba) = (obs_class(&a, &oab, "t1"), obs_class(&a, &oba, "t1"));
    su.emit(Check::measure("S-25.a", "converged-claim",
        json!({"projections_identical": true, "class_identical": true, "same_winner": true, "status": "in_progress", "class": "in-progress"}),
        json!({"projections_identical": projection_fp(oab.projection()) == projection_fp(oba.projection()), "class_identical": cab == cba, "same_winner": wab == wba, "status": eff(&oab, &id), "class": cab["class"]}))
        .detail(json!({"winner": wab, "rule": "library MergeTable LWW per prop by (lamport, replica)", "t1_class": cab}))
        .control("NC-09-1", json!({"projections_identical": true, "class_identical": true, "same_winner": false, "status": "in_progress", "class": "in-progress"})));
    let claims: Vec<Value> = oab
        .journal()
        .replay(&ns("w"))
        .unwrap()
        .iter()
        .filter(|i| i.target == id && matches!(&i.op, Op::Set { field, .. } if field == "assignee"))
        .map(|i| json!({"by": i.by.as_ref().map(|x| x.as_str()), "replica": i.replica.as_str()}))
        .collect();
    su.emit(Check::measure("S-25.b", "both-claims-retained",
        json!({"assignee_writes": [{"by": "alice", "replica": "a"}, {"by": "bob", "replica": "b"}]}), json!({"assignee_writes": claims})).note(TECH));
    su.emit(Check::measure(
        "S-25.c",
        "t1-not-ready",
        json!({"ab": false, "ba": false}),
        json!({"ab": obs_ready(&oab, &id), "ba": obs_ready(&oba, &id)}),
    ));
    let bpath = b.w.path.clone();
    ship_sqlite(&bpath, &a.w.path);
    a.w.rebuild();
    let t1 = a.w.hex("t1");
    let carol = a.w.app("claim", &[("id", &t1)], Some("carol"));
    su.emit(Check::measure("S-25.d", "refusal-local-only",
        json!({"observer_effects": 0, "local_claim_after_merge": "conflict"}),
        json!({"observer_effects": sab.total() + sba.total(), "local_claim_after_merge": carol.as_ref().err().map(|e| e.code())}))
        .note("classes add no claim state; the refusal is the shipped pre-apply check"));
}

pub fn s26(su: &mut Suite, c: CC) {
    let (mut a, _b) = fork_c(c, "s26");
    a.go("t1", T::Claim, "alice").unwrap();
    let (mut o, p, sink) = observe(&format!("{}-s26", c.tag()), &[&a.w.path]);
    let fp0 = store_fp(&o);
    let c0 = obs_class(&a, &o, "t1");
    let e0 = obs_events(&a, &o, "t1");
    let claim: Vec<Iota> = SqliteJournal::open(&a.w.path)
        .unwrap()
        .replay(&ns("w"))
        .unwrap()
        .into_iter()
        .filter(|i| i.replica.as_str() == "a")
        .collect();
    let dup = SqliteJournal::open(&p).unwrap().append(&ns("w"), &claim);
    o.rebuild().unwrap();
    let fp1 = store_fp(&o);
    let c1 = obs_class(&a, &o, "t1");
    let e1 = obs_events(&a, &o, "t1");
    su.emit(Check::measure("S-26.a", "duplicate-recognised",
        json!({"duplicate_append": "conflict", "journal_unchanged": true}),
        json!({"duplicate_append": dup.as_ref().err().map(|e| e.code()), "journal_unchanged": fp0.0 == fp1.0}))
        .note("duplicate recognised by iota identity (stamp) at append"));
    su.emit(Check::measure(
        "S-26.b",
        "projection-and-class-identical",
        json!({"projection_equal": true, "class_equal": true}),
        json!({"projection_equal": fp0.1 == fp1.1, "class_equal": c0 == c1}),
    ));
    su.emit(
        Check::measure("S-26.c", "no-extra-events-or-effects",
            json!({"effects": 0, "extra_transitions": 0, "extra_class_events": 0}),
            json!({"effects": sink.total(), "extra_transitions": e1.0.len() - e0.0.len(), "extra_class_events": e1.1.len() - e0.1.len()}))
            .detail(json!({"class_events": e1.1}))
            .note(EVM)
            .control("NC-09-2", json!({"effects": 1, "extra_transitions": 0, "extra_class_events": 0})),
    );
}

pub fn s27(su: &mut Suite, c: CC) {
    let mut x = X::issue(c, "s27");
    let sink = x.w.sink(false);
    x.go("t1", T::Claim, "alice").unwrap();
    let (j0, _) = x.w.fp();
    let c0 = x.class("t1");
    let e0 = x.events("w", "t1");
    let n0 = strip_time(&serde_json::to_value(x.w.proj().get(&x.w.nid("t1")).unwrap()).unwrap());
    let wr = x.go("t1", T::Claim, "alice").unwrap();
    let (j1, _) = x.w.fp();
    let n1 = strip_time(&serde_json::to_value(x.w.proj().get(&x.w.nid("t1")).unwrap()).unwrap());
    let e1 = x.events("w", "t1");
    su.emit(
        Check::measure(
            "S-27.a",
            "retry-distinct-op",
            json!({"retry_entries": 2, "distinct_from_first": true}),
            json!({"retry_entries": j1.len - j0.len, "distinct_from_first": j1.hash != j0.hash}),
        )
        .detail(json!({"cost": x.cost("re-claim t1 (same class)", wr)}))
        .note(match c {
            CC::Derived => "shipped claim: Set status + Set assignee",
            CC::Register => {
                "coupled claim: Set status + Set assignee; no register write (class unchanged)"
            }
        }),
    );
    su.emit(Check::measure(
        "S-27.b",
        "state-unchanged",
        json!({"node_state_equal": true, "class_equal": true}),
        json!({"node_state_equal": n0 == n1, "class_equal": x.class("t1") == c0}),
    ));
    su.emit(Check::measure("S-27.c", "no-events-from-retry",
        json!({"extra_transitions": 0, "extra_class_events": 0, "effects": 0}),
        json!({"extra_transitions": e1.0.len() - e0.0.len(), "extra_class_events": e1.1.len() - e0.1.len(), "effects": sink.total()}))
        .note(EVM));
}

pub fn s28(su: &mut Suite, c: CC) {
    let (mut a, mut b) = fork_c(c, "s28");
    let sa = a.w.sink(false);
    let sb = b.w.sink(false);
    a.go("t2", T::Close(None), "alice").unwrap();
    b.go("t2", T::Status("in_progress"), "bob").unwrap();
    let (oab, _, s1) = observe(&format!("{}-s28-ab", c.tag()), &[&a.w.path, &b.w.path]);
    let (oba, _, s2) = observe(&format!("{}-s28-ba", c.tag()), &[&b.w.path, &a.w.path]);
    let id = a.w.nid("t2");
    let t4 = a.w.nid("t4");
    let (cab, cba) = (obs_class(&a, &oab, "t2"), obs_class(&a, &oba, "t2"));
    su.emit(Check::measure("S-28.a", "converged-status-and-class",
        json!({"ab": "closed", "ba": "closed", "class_identical": true}),
        json!({"ab": eff(&oab, &id), "ba": eff(&oba, &id), "class_identical": cab == cba}))
        .detail(json!({"rule": "library: core close register outranks props.status; register (C-register) by per-prop LWW (lamport, replica)", "t2_class_ab": cab, "t2_class_ba": cba})));
    match c {
        CC::Derived => su.emit(Check::measure("S-28.a", "torn-after-merge",
            json!({"class": "done", "invalid_ab": false, "invalid_ba": false}),
            json!({"class": cab["class"], "invalid_ab": false, "invalid_ba": false}))
            .variant("torn")
            .note("a derived class follows the converged effective status: no torn combination exists to detect")),
        CC::Register => su.emit(Check::measure("S-28.a", "torn-after-merge",
            json!({"class": "in-progress", "invalid_ab": true, "invalid_ba": true}),
            json!({"class": cab["class"], "invalid_ab": cr::invalid(&cab), "invalid_ba": cr::invalid(&cba)}))
            .variant("torn")
            .note("TORN (measured): both coupled transitions were locally consistent, but the status converges by the core-close precedence while the register converges by LWW (equal lamports -> replica b's in-progress wins): register in-progress vs status closed, reported INVALID by the class query in both orders")),
    }
    let losing: Vec<Value> = oab
        .journal()
        .replay(&ns("w"))
        .unwrap()
        .iter()
        .filter(|i| i.target == id && i.replica.as_str() == "b")
        .map(|i| json!({"op": op_name(&i.op), "by": i.by.as_ref().map(|x| x.as_str())}))
        .collect();
    let exp = match c {
        CC::Derived => json!([{"op": "set:status", "by": "bob"}]),
        CC::Register => {
            json!([{"op": "set:status", "by": "bob"}, {"op": "set:p8.c.class", "by": "bob"}])
        }
    };
    su.emit(
        Check::measure(
            "S-28.b",
            "losing-transition-retained",
            json!({"b_writes": exp}),
            json!({"b_writes": losing}),
        )
        .note(TECH),
    );
    su.emit(Check::measure(
        "S-28.c",
        "t4-consistent",
        json!({"ab": true, "ba": true}),
        json!({"ab": obs_ready(&oab, &t4), "ba": obs_ready(&oba, &t4)}),
    ));
    let (eab, eba) = (obs_events(&a, &oab, "t2").1, obs_events(&a, &oba, "t2").1);
    su.emit(Check::measure("S-28.d", "event-order-separate",
        json!({"local_a": {"close": 1, "gate_resolved": 0}, "local_b": {"close": 0, "gate_resolved": 0}, "observer_effects": 0, "final_class_equal": true, "trace_order": "per-observer journal replay order (declared; traces may differ between orders)"}),
        json!({"local_a": sa.json(), "local_b": sb.json(), "observer_effects": s1.total() + s2.total(), "final_class_equal": cab["class"] == cba["class"], "trace_order": "per-observer journal replay order (declared; traces may differ between orders)"}))
        .detail(json!({"class_trace_ab": arrows(&eab), "class_trace_ba": arrows(&eba)}))
        .note("event ordering is reported separately from convergence; trace_order is a DECLARED property (self-describing); measured: local/observer effects and final-class equality; the per-order traces are in detail"));
}

pub fn s29(su: &mut Suite, c: CC) {
    let (mut a, mut b) = fork_c(c, "s29");
    a.pd_set(Base::P, "t1", Some("Excluded"), "curator");
    b.go("t1", T::Close(None), "bob").unwrap();
    let (oab, _, _) = observe(&format!("{}-s29-ab", c.tag()), &[&a.w.path, &b.w.path]);
    let (oba, _, _) = observe(&format!("{}-s29-ba", c.tag()), &[&b.w.path, &a.w.path]);
    let pol = Pol::default1("w", None, false, false, false);
    let mem = |o: &Obs| {
        let st = Snap::read(o.projection());
        has(
            &a.w.l.names(crate::p_model::listing(&st, &pol, None, false)),
            "t1",
        )
    };
    su.emit(
        Check::measure(
            "S-29.a",
            "converged-default-membership",
            json!({"ab": false, "ba": false}),
            json!({"ab": mem(&oab), "ba": mem(&oba)}),
        )
        .detail(json!({"base": Base::P.name()})),
    );
    let id = a.w.nid("t1");
    let (cab, cba) = (obs_class(&a, &oab, "t1"), obs_class(&a, &oba, "t1"));
    su.emit(Check::measure("S-29.b", "converged-status-and-class",
        json!({"ab": "closed", "ba": "closed", "class_ab": "done", "class_ba": "done"}),
        json!({"ab": eff(&oab, &id), "ba": eff(&oba, &id), "class_ab": cab["class"], "class_ba": cba["class"]}))
        .note("exclusion never changes status or class"));
    let hist = |o: &Obs| -> Value {
        sorted_vals(
            o.journal()
                .replay(&ns("w"))
                .unwrap()
                .iter()
                .filter(|i| {
                    i.target == id
                        && (matches!(i.op, Op::Close { .. })
                            || matches!(&i.op, Op::Set { field, .. } if field == crate::p_model::NODE_REG))
                })
                .map(|i| json!({"op": op_name(&i.op), "by": i.by.as_ref().map(|x| x.as_str())}))
                .collect(),
        )
    };
    let exp = sorted_vals(vec![
        json!({"op": "set:p8.p.part", "by": "curator"}),
        json!({"op": "close", "by": "bob"}),
    ]);
    su.emit(
        Check::measure(
            "S-29.c",
            "both-decisions-retained",
            json!({"ab": exp.clone(), "ba": exp}),
            json!({"ab": hist(&oab), "ba": hist(&oba)}),
        )
        .note(TECH),
    );
}

pub fn s30(su: &mut Suite, c: CC) {
    let (mut a, mut b) = fork_c(c, "s30");
    let (ja, _) = a.w.fp();
    // A: "set t1's class register to done".
    let a_out = match c {
        CC::Derived => cd::write_attempt("done"),
        CC::Register => {
            let n = cr::write(&mut a.w, "t1", Some("done"), "alice").unwrap();
            json!({"outcome": "accepted (unguarded writer)", "journal_writes": n})
        }
    };
    let (ja1, _) = a.w.fp();
    // B: move t1 to in_progress (state change only: the shipped verb).
    b.shipped("t1", T::Status("in_progress"), "bob").unwrap();
    let (oab, _, _) = observe(&format!("{}-s30-ab", c.tag()), &[&a.w.path, &b.w.path]);
    let (oba, _, _) = observe(&format!("{}-s30-ba", c.tag()), &[&b.w.path, &a.w.path]);
    let id = a.w.nid("t1");
    let pair = |o: &Obs| json!({"class": obs_class(&a, o, "t1")["class"], "status": eff(o, &id)});
    let (pab, pba) = (pair(&oab), pair(&oba));
    su.emit(Check::measure("S-30.a", "converged-class-status",
        json!({"identical_in_both_orders": true}),
        json!({"identical_in_both_orders": pab == pba}))
        .detail(json!({"ab": pab, "ba": pba, "a_write": a_out, "a_journal_delta": ja1.len - ja.len}))
        .note(match c {
            CC::Derived => "C-derived has no class write: A's request is refused by construction (0 journal writes); only B's transition replicates",
            CC::Register => "A's unguarded register write and B's status change touch different fields; both survive in both orders",
        }));
    let (cab, cba) = (obs_class(&a, &oab, "t1"), obs_class(&a, &oba, "t1"));
    let present = cab["class"] == "done" && eff(&oab, &id) == "in_progress";
    let reported = cr::invalid(&cab) && cr::invalid(&cba);
    let exp = match c {
        CC::Derived => {
            json!({"invalid_combination_present": false, "reported": false, "silently_accepted": false})
        }
        CC::Register => {
            json!({"invalid_combination_present": true, "reported": true, "silently_accepted": false})
        }
    };
    su.emit(Check::measure("S-30.b", "invalid-combination-handling",
        exp,
        json!({"invalid_combination_present": present, "reported": reported, "silently_accepted": present && !reported}))
        .detail(json!({"ab": cab, "ba": cba}))
        .note(match c {
            CC::Derived => "prevented by construction: the class is in-progress because the status is in_progress",
            CC::Register => "detected: register done with status in_progress is reported INVALID (CR-CONS@H1) by the class query in both orders",
        }));
    if c == CC::Register {
        // Variant: A's write goes through the local guard.
        let (mut a2, mut b2) = fork_c(c, "s30-guarded");
        let bb = a2.b.clone();
        let r = cr::write_guarded(&mut a2.w, &bb, "t1", "done", "alice");
        b2.shipped("t1", T::Status("in_progress"), "bob").unwrap();
        let (o1, _, _) = observe(&format!("{}-s30-g-ab", c.tag()), &[&a2.w.path, &b2.w.path]);
        let (o2, _, _) = observe(&format!("{}-s30-g-ba", c.tag()), &[&b2.w.path, &a2.w.path]);
        let (g1, g2) = (obs_class(&a2, &o1, "t1"), obs_class(&a2, &o2, "t1"));
        su.emit(Check::measure("S-30.b", "guarded-a",
            json!({"a_refused": true, "code": "class_state_mismatch", "invalid_ab": true, "invalid_ba": true}),
            json!({"a_refused": r.is_err(), "code": r.as_ref().err().map(|e| e["code"].clone()), "invalid_ab": cr::invalid(&g1), "invalid_ba": cr::invalid(&g2)}))
            .detail(json!({"ab": g1, "ba": g2}))
            .variant("guarded")
            .note("the local guard refuses A, but B's shipped verb still leaves the seeded register (to-do) stale against in_progress: torn by drift, detected"));
        // Variant: B uses the coupled verb.
        let (mut a3, mut b3) = fork_c(c, "s30-coupled");
        cr::write(&mut a3.w, "t1", Some("done"), "alice").unwrap();
        b3.go("t1", T::Status("in_progress"), "bob").unwrap();
        let (o1, _, _) = observe(&format!("{}-s30-c-ab", c.tag()), &[&a3.w.path, &b3.w.path]);
        let (o2, _, _) = observe(&format!("{}-s30-c-ba", c.tag()), &[&b3.w.path, &a3.w.path]);
        let (k1, k2) = (obs_class(&a3, &o1, "t1"), obs_class(&a3, &o2, "t1"));
        su.emit(Check::measure("S-30.b", "coupled-b",
            json!({"class_ab": "in-progress", "class_ba": "in-progress", "invalid_ab": false, "invalid_ba": false}),
            json!({"class_ab": k1["class"], "class_ba": k2["class"], "invalid_ab": cr::invalid(&k1), "invalid_ba": cr::invalid(&k2)}))
            .variant("coupled-b")
            .note("consistent only because B's coupled register Set has the higher lamport (L+2 vs A's L+1): the outcome is decided by LWW stamps, not by any class rule"));
    }
    match c {
        CC::Derived => {
            let to_done = cd::statuses_mapping_to(&a.b, "w", "task", "done");
            su.emit(Check::measure("S-30.c", "unrepresentable-by-construction",
                json!({"unrepresentable_by_construction": true, "task_statuses_mapping_to_done": ["closed"]}),
                json!({"unrepresentable_by_construction": !to_done.iter().any(|s| s == "in_progress"), "task_statuses_mapping_to_done": to_done})));
        }
        CC::Register => su.emit(
            Check::unsupported(
                "S-30.c",
                "unrepresentable-by-construction",
                BYDESIGN_R,
                json!({"unrepresentable_by_construction": true}),
                json!({"unrepresentable_by_construction": !present}),
            )
            .note("the torn pair (done, in_progress) was stored and replicated (S-30.b)"),
        ),
    }
}

pub fn s31(su: &mut Suite, c: CC) {
    let (mut a, mut b) = fork_c(c, "s31");
    let t4 = a.w.hex("t4");
    let d1 = a.w.hex("d1");
    pim_app::dag::run_edge_in(
        &EdgeCommand::Rm(EdgeRmArgs {
            from: t4,
            edge: d1.clone(),
            by: Some("alice".into()),
        }),
        &mut a.w.cx,
    )
    .unwrap();
    crate::p_model::write_edge(&mut b.w, "d1", Some("Excluded"), "bob").unwrap();
    let (oab, _, _) = observe(&format!("{}-s31-ab", c.tag()), &[&a.w.path, &b.w.path]);
    let (oba, _, _) = observe(&format!("{}-s31-ba", c.tag()), &[&b.w.path, &a.w.path]);
    let (ob, _, _) = observe(&format!("{}-s31-b", c.tag()), &[&b.w.path]);
    let field = format!("{}{d1}", crate::p_model::EDGE_REG);
    let t4n = a.w.nid("t4");
    let state = |o: &Obs| -> Value {
        let n = o.get(&t4n).unwrap();
        json!({"d1_present": n.edges_out.iter().any(|e| e.id.to_hex() == d1), "exclusion_record_retained": n.props.get(&field).cloned().unwrap_or(Value::Null) == json!("Excluded")})
    };
    su.emit(Check::measure("S-31.a", "converged-edge-state",
        json!({"ab": {"d1_present": false, "exclusion_record_retained": true}, "ba": {"d1_present": false, "exclusion_record_retained": true}}),
        json!({"ab": state(&oab), "ba": state(&oba)}))
        .detail(json!({"base": Base::P.name(), "t4_class_ab": obs_class(&a, &oab, "t4"), "t4_class_ba": obs_class(&a, &oba, "t4")}))
        .note("edge selection is the base P edge register; classes classify nodes and are unaffected"));
    su.emit(Check::measure("S-31.b", "t4-ready-by-removal-only",
        json!({"ab": true, "ba": true, "exclusion_only": false, "t4_class": "to-do"}),
        json!({"ab": obs_ready(&oab, &t4n), "ba": obs_ready(&oba, &t4n), "exclusion_only": obs_ready(&ob, &t4n), "t4_class": obs_class(&a, &oab, "t4")["class"]}))
        .note("readiness changes, the class does not: ready is not a progress class"));
    let both = |o: &Obs| -> bool {
        let j = o.journal().replay(&ns("w")).unwrap();
        j.iter()
            .any(|i| matches!(&i.op, Op::EdgeRemove { id } if id.to_hex() == d1))
            && j.iter()
                .any(|i| matches!(&i.op, Op::Set { field: f, .. } if *f == field))
    };
    su.emit(
        Check::measure(
            "S-31.c",
            "both-ops-retained",
            json!({"ab": true, "ba": true}),
            json!({"ab": both(&oab), "ba": both(&oba)}),
        )
        .note(TECH),
    );
}

// ================================================================ F-10

pub fn s32(su: &mut Suite, c: CC) {
    let mut x = X::issue(c, "s32");
    x.go("t1", T::Status("blocked"), "alice").unwrap();
    let k0 = x.w.lamport();
    let sink = x.w.sink(false);
    let wfp0 = x.w.ns_fp("w");
    let before = x.class("t1");
    let ev_h1 = arrows(&x.events("w", "t1").1);
    let jw0 = x.w.ops("w").len();
    let cfg0 = x.w.ops("_config").len();
    let (out, h2) = rebind(&mut x.w, "issue-v2x.toml", ISSUE_V2X, "rebinder");
    if !h2.is_empty() {
        x.w.l.add("H2", &h2);
    }
    let cfg: Vec<Value> =
        x.w.ops("_config")
            .into_iter()
            .skip(cfg0)
            .map(|i| json!({"op": op_tag(&i.op), "by": i.by.as_ref().map(|b| b.as_str())}))
            .collect();
    x.w.use_ns("w");
    let wfp1 = x.w.ns_fp("w");
    su.emit(Check::measure("S-32.a", "rebind-recorded",
        json!({"rebind": {"import": "ok", "bind": null}, "recorded_in_journal": true, "actor": "rebinder"}),
        json!({"rebind": out, "recorded_in_journal": !cfg.is_empty(), "actor": if cfg.iter().all(|v| v["by"] == "rebinder") { "rebinder" } else { "mixed" }})));
    let st = x.st();
    let stamp = |l: &str| {
        x.w.l.name(
            st.nodes[&x.w.hex(l)]
                .props
                .get("app_hash")
                .and_then(Value::as_str)
                .unwrap_or(""),
        )
    };
    su.emit(
        Check::measure(
            "S-32.b",
            "creation-stamps",
            json!({"t1": "H1", "t2": "H1"}),
            json!({"t1": stamp("t1"), "t2": stamp("t2")}),
        )
        .control("NC-10-1", json!({"t1": "H2", "t2": "H2"})),
    );
    x.b = [bind("w", "H2", AppSpec::from_toml(ISSUE_V2X).unwrap())]
        .into_iter()
        .collect();
    let now = x.class("t1");
    let ev_h2 = arrows(&x.events("w", "t1").1);
    let new_entries = x.w.ops("w").len() - jw0;
    let kind = if before["class"] != now["class"] && wfp0 == wfp1 {
        "mapping-induced-reclassification"
    } else {
        "none"
    };
    match c {
        CC::Derived => su.emit(Check::measure("S-32.c", "class-now",
            json!({"class": "in-progress", "kind": "mapping-induced-reclassification", "node_write": false, "new_w_journal_entries": 0}),
            json!({"class": now["class"], "kind": kind, "node_write": wfp0 != wfp1, "new_w_journal_entries": new_entries}))
            .detail(json!({"before": before, "now": now, "derived_trace_under_H1": ev_h1, "derived_trace_under_H2": ev_h2}))
            .note("reclassified by re-deriving under CM-2@H2: no write and no reclassification event (none is proposed). FINDING: the derived boundary trace is itself re-derived - under H2 the earlier open->blocked move now reads as a to-do->in-progress crossing, so a stable class-event history needs the spec pinned per journal position (historical interpretation, Issue 3.1)")),
        CC::Register => su.emit(Check::unsupported("S-32.c", "class-now", BYDESIGN_R,
            json!({"class": "in-progress", "kind": "mapping-induced-reclassification", "node_write": false, "new_w_journal_entries": 0}),
            json!({"class": now["class"], "kind": kind, "node_write": wfp0 != wfp1, "new_w_journal_entries": new_entries}))
            .detail(json!({"before": before, "now": now, "register_trace_under_H1": ev_h1, "register_trace_under_H2": ev_h2}))
            .note("the register keeps to-do; under CR-CONS@H2 the class query reports it INVALID (stale) until a migration write (variant 'migration')")),
    }
    let pk0 = as_of(&mut x.w, "w", k0);
    let st0 = Snap::read(&pk0);
    let t1h = x.w.hex("t1");
    let hist = |b: crate::common::Binds| -> Value {
        let v = class_at(c, &b, &st0, &t1h);
        json!({"class": v["class"], "interpretation": match c { CC::Derived => v["interpretation"].clone(), CC::Register => json!("register value (spec-independent)") }})
    };
    let i = hist(b_w());
    let ii = hist(x.b.clone());
    let exp = json!({"i": {"class": "to-do", "interpretation": "CM-1@H1"}, "ii": {"class": "in-progress", "interpretation": "CM-2@H2"}});
    match c {
        CC::Derived => su.emit(Check::measure("S-32.d", "historical-class",
            exp, json!({"i": i, "ii": ii}))
            .note("as-of K0 = journal prefix lamport<=K0 (probe technique); each answer names the class table it used")),
        CC::Register => su.emit(Check::unsupported("S-32.d", "historical-class", BYDESIGN_R,
            exp, json!({"i": i, "ii": ii}))
            .note("a stored register has one historical value regardless of interpretation; re-interpreting history needs the derived mapping")),
    }
    su.emit(Check::unsupported("S-32.e", "rebind-effects", LIB, json!({"effects": 0}), json!({"effects": sink.total()}))
        .detail(json!({"events": sink.events(), "candidate_reclassification_effects": 0}))
        .note("candidate re-derivation / register query dispatch nothing; the shipped `app bind` itself dispatches one Close event (isolation.md mismatch 6)"));
    if c == CC::Register {
        let bb = x.b.clone();
        let (j0, _) = x.w.fp();
        let migrated = cr::migrate(&mut x.w, &bb, "migrator");
        let (j1, _) = x.w.fp();
        let after = x.class("t1");
        su.emit(Check::measure("S-32.c", "migration",
            json!({"migrated": ["t1"], "node_writes": 1, "class_after": "in-progress", "consistent_after": true}),
            json!({"migrated": migrated, "node_writes": j1.len - j0.len, "class_after": after["class"], "consistent_after": after["consistency"] == "consistent"}))
            .variant("migration")
            .note("COST: a mapping change needs a journaled migration write per reclassified node to restore consistency (and that write is an ordinary register change, indistinguishable from a user class change)"));
    }
}

pub fn s33(su: &mut Suite, c: CC) {
    let mut x = X::issue(c, "s33");
    x.go("t2", T::Status("deferred"), "planner").unwrap();
    let wfp0 = x.w.ns_fp("w");
    let t2_0 = strip_time(&serde_json::to_value(x.w.proj().get(&x.w.nid("t2")).unwrap()).unwrap());
    let (out, _) = rebind(&mut x.w, "issue-v3x.toml", ISSUE_V3X, "rebinder");
    x.w.use_ns("w");
    x.b = [bind("w", "H3", AppSpec::from_toml(ISSUE_V3X).unwrap())]
        .into_iter()
        .collect();
    let wfp1 = x.w.ns_fp("w");
    let t2_1 = strip_time(&serde_json::to_value(x.w.proj().get(&x.w.nid("t2")).unwrap()).unwrap());
    let ct2 = x.class("t2");
    let text = canonical(&ct2);
    let diag = if text.contains("not declared by current spec") {
        json!("status not declared by current spec")
    } else {
        Value::Null
    };
    su.emit(Check::measure("S-33.a", "t2-undeclared-status-diagnostic",
        json!({"diagnostic": "status not declared by current spec", "class": match c { CC::Derived => Value::Null, CC::Register => json!("to-do") }, "data_rewritten": false}),
        json!({"diagnostic": diag, "class": ct2["class"], "data_rewritten": t2_0 != t2_1}))
        .detail(json!({"t2": ct2, "rebind": out}))
        .note(match c {
            CC::Derived => "C-derived: no class derived for an undeclared status, with diagnostic",
            CC::Register => "C-register: the stored to-do is kept (not re-mapped) and flagged INVALID against the current spec",
        }));
    let ex = x.explain("w");
    let vo = x.v_eval(&vm::pol_default1("w", None, false, false, false));
    let t2h = x.w.hex("t2");
    su.emit(Check::measure("S-33.b", "t2-treatment-stated",
        json!({"t2_in_default": true, "t2_view_diagnostic": true, "t4_blockers": t2_d1(), "t2_status_unchanged": "deferred"}),
        json!({"t2_in_default": vo.nodes.contains(&t2h), "t2_view_diagnostic": vo.diags.iter().any(|d| d.contains(&t2h) && d.contains("not declared")), "t4_blockers": blockers(&ex, "t4"), "t2_status_unchanged": x.st().nodes[&t2h].eff}))
        .detail(json!({"base": bv(), "t2_class": ct2}))
        .note("treatment stated: listed with a view diagnostic (base V-rich), unsatisfied for readiness (library), class per S-33.a; never re-mapped to another status"));
    su.emit(Check::measure(
        "S-33.c",
        "rebind-writes-nothing-to-t2",
        json!({"namespace_w_journal_unchanged": true}),
        json!({"namespace_w_journal_unchanged": wfp0 == wfp1}),
    ));
}

pub fn s34(su: &mut Suite, c: CC) {
    let mut x = X::issue(c, "s34");
    x.pd_set(Base::D, "t1", Some("Included"), "curator");
    x.go("t2", T::Status("deferred"), "planner").unwrap();
    let pol = Pol::default1("w", None, false, false, false);
    let l0 = x.pd_list(Base::D, &pol);
    let cl0 = (x.class("t1"), x.class("t2"));
    let wfp0 = x.w.ns_fp("w");
    let (out, h2) = rebind(&mut x.w, "issue-v2x.toml", ISSUE_V2X, "rebinder");
    assert!(out["bind"].is_null(), "rebind failed: {out}");
    x.w.l.add("H2", &h2);
    x.w.use_ns("w");
    x.b = [bind("w", "H2", AppSpec::from_toml(ISSUE_V2X).unwrap())]
        .into_iter()
        .collect();
    let wfp1 = x.w.ns_fp("w");
    let l1 = x.pd_list(Base::D, &pol);
    let cl1 = (x.class("t1"), x.class("t2"));
    let src = x.pd_part(Base::D, "t1")["source"].clone();
    su.emit(
        Check::measure(
            "S-34.a",
            "explicit-decision-persists",
            json!({"t1_before": true, "t1_after": true, "t1_source": "explicit-override"}),
            json!({"t1_before": has(&l0, "t1"), "t1_after": has(&l1, "t1"), "t1_source": src}),
        )
        .detail(json!({"base": Base::D.name(), "t1_class_before": cl0.0, "t1_class_after": cl1.0})),
    );
    su.emit(Check::measure("S-34.b", "t2-follows-new-default",
        json!({"before": true, "after": false, "node_writes_by_switch": 0}),
        json!({"before": has(&l0, "t2"), "after": has(&l1, "t2"), "node_writes_by_switch": wfp1.len - wfp0.len}))
        .detail(json!({"base": Base::D.name(), "t2_class_before": cl0.1, "t2_class_after": cl1.1}))
        .note("participation follows D-MAP-H2 (deferred -> Excluded); the class of t2 stays to-do under both tables - visibility and progress move independently"));
    let st = x.st();
    let why = |l: &str| -> String {
        let r = crate::d_model::member(&st, &x.b, &pol, &x.w.hex(l), None, false)
            .map(|m| m["reason"].as_str().unwrap_or("").to_string())
            .unwrap_or_default();
        if r.starts_with("explicit") {
            "explicit-decision".into()
        } else if r.starts_with("derived") || r.starts_with("view-clause") {
            "spec-or-view-default".into()
        } else {
            r
        }
    };
    su.emit(
        Check::measure(
            "S-34.c",
            "explanation-distinguishes",
            json!({"t1": "explicit-decision", "t2": "spec-or-view-default"}),
            json!({"t1": why("t1"), "t2": why("t2")}),
        )
        .detail(json!({"base": Base::D.name()})),
    );
}

// ================================================================ F-11

fn assess(w: &W, p: &Projection, claim: &str) -> Value {
    let st = Snap::read(p);
    let cid = w.hex(claim);
    let mut sup = vec![];
    let mut refu = vec![];
    for e in st.edges.values().filter(|e| e.to == cid) {
        let v = json!({"from": w.l.name(&e.from), "edge": w.l.name(&e.id), "confidence": e.props.get("confidence")});
        match e.ty.as_str() {
            "supports" => sup.push(v),
            "refutes" => refu.push(v),
            _ => {}
        }
    }
    sup.sort_by_key(canonical);
    refu.sort_by_key(canonical);
    json!({"status": st.nodes[&cid].eff, "supports": sup, "refutes": refu})
}

pub fn s35(su: &mut Suite, c: CC) {
    let mut x = X::prov(c, "s35");
    x.go("c1", T::Status("accepted"), "assessor").unwrap();
    let k1 = x.w.lamport();
    x.w.create("ev3", "evidence", &[], &["summary=ev3"], &[]);
    x.w.edge_ok("rf3", "ev3", "c1", "refutes", &["confidence=0.9"]);
    x.go("c1", T::Status("contested"), "assessor").unwrap();
    let k2 = x.w.lamport();
    x.go("c1", T::Status("retracted"), "author").unwrap();
    let pk1 = as_of(&mut x.w, "p", k1);
    let pk2 = as_of(&mut x.w, "p", k2);
    let cur = x.w.proj();
    let mut a1 = assess(&x.w, &pk1, "c1");
    a1["class"] = x.class_in(&pk1, "c1")["class"].clone();
    su.emit(Check::measure("S-35.a", "as-of-K1",
        json!({"status": "accepted", "supports": [{"from": "ev1", "edge": "sp1", "confidence": 0.8}], "refutes": [{"from": "ev2", "edge": "rf1", "confidence": 0.6}], "class": "done"}),
        a1).note(TECH)
        .control("NC-11-1", json!({"status": "retracted", "supports": [{"from": "ev1", "edge": "sp1", "confidence": 0.8}], "refutes": [{"from": "ev2", "edge": "rf1", "confidence": 0.6}], "class": "done"})));
    let a2 = assess(&x.w, &pk2, "c1");
    su.emit(Check::measure("S-35.b", "as-of-K2", json!({"status": "contested", "rf3_refutes": true, "class": "in-progress"}),
        json!({"status": a2["status"], "rf3_refutes": a2["refutes"].as_array().unwrap().iter().any(|v| v["edge"] == "rf3" && v["confidence"] == json!(0.9)), "class": x.class_in(&pk2, "c1")["class"]}))
        .note(TECH));
    let ac = assess(&x.w, &cur, "c1");
    let edges: Vec<String> = ac["supports"]
        .as_array()
        .unwrap()
        .iter()
        .chain(ac["refutes"].as_array().unwrap())
        .map(|e| e["edge"].as_str().unwrap().to_string())
        .collect();
    su.emit(Check::measure("S-35.c", "current", json!({"status": "retracted", "edges_retained": set(&["sp1", "rf1", "rf3"]), "class": "done"}),
        json!({"status": ac["status"], "edges_retained": sorted(edges), "class": x.cls("c1")}))
        .note("retracted maps to done under CM-1 although nothing was COMPLETED: the class conflates 'assessment settled' with completion (counterexample input for S-50)"));
    su.emit(Check::measure("S-35.d", "attribution",
        json!({"transitions": [{"op": "set-status", "to": "accepted", "by": "assessor"}, {"op": "set-status", "to": "contested", "by": "assessor"}, {"op": "set-status", "to": "retracted", "by": "author"}]}),
        json!({"transitions": status_sets(&mut x.w, "p", "c1")}))
        .detail(json!({"class_events": x.events("p", "c1").1}))
        .note(TECH));
    let interp = match c {
        CC::Derived => "CM-1@P1 with provenance@1 (P1) as bound at each cutoff",
        CC::Register => {
            "register values folded from the same lamport prefix (spec-independent); CR-CONS@P1 for consistency"
        }
    };
    su.emit(Check::measure("S-35.e", "cutoff-semantics",
        json!({"cutoff": "logical (journal lamport prefix)", "interpretation": interp, "wall_clock_used": false}),
        json!({"cutoff": "logical (journal lamport prefix)", "interpretation": interp, "wall_clock_used": false}))
        .note("self-describing model property (declared); the measured as-of answers are S-35.a/b"));
}

pub fn s36(su: &mut Suite, c: CC) {
    let mut w = W::new(
        &format!("{}-s36", c.tag()),
        Backend::Sqlite,
        "g",
        Some("guidance"),
        "probe-r1",
    );
    fill_guide(&mut w);
    w.bind("p", Some("provenance"));
    fill_prov(&mut w);
    w.update("c1", Some("accepted"), &[], Some("assessor"))
        .unwrap();
    w.use_ns("g");
    let mut x = X::new(c, w, b_gp());
    let r2c0 = x.class("r2");
    let c1c0 = x.class("c1");
    let rec0 = x.verb_list("g", "recall", &[]);
    x.w.update(
        "r2",
        None,
        &["text=use bd batch for all dependency wiring"],
        Some("editor"),
    )
    .unwrap();
    let r2c1 = x.class("r2");
    let rec1 = x.verb_list("g", "recall", &[]);
    let r2h = x.w.hex("r2");
    x.w.use_ns("g");
    x.w.app_create(
        "r4",
        "remember",
        &[("text", "r4"), ("scope", "repo"), ("supersedes", &r2h)],
        None,
    );
    x.go("c1", T::Status("contested"), "assessor").unwrap();
    let c1c1 = x.class("c1");
    let r2id = x.w.nid("r2");
    let texts: Vec<Value> =
        x.w.ops("g")
            .iter()
            .filter(|i| i.target == r2id)
            .filter_map(|i| match &i.op {
                Op::Create { props, .. } => Some(
                    json!({"text": props.get("text"), "by": i.by.as_ref().map(|b| b.as_str())}),
                ),
                Op::Set { field, value } if field == "text" => {
                    Some(json!({"text": value, "by": i.by.as_ref().map(|b| b.as_str())}))
                }
                _ => None,
            })
            .collect();
    su.emit(Check::measure("S-36.a", "r2-revision-history",
        json!({"text_versions": [{"text": "use bd batch for all dep wiring", "by": "probe"}, {"text": "use bd batch for all dependency wiring", "by": "editor"}]}),
        json!({"text_versions": texts})).note(TECH));
    let st = x.st();
    let sup = st
        .edges
        .values()
        .filter(|e| e.ty == "supersedes" && e.to == r2h)
        .count();
    su.emit(
        Check::measure(
            "S-36.b",
            "supersession",
            json!({"edges_into_r2": 1, "r2_status": "superseded", "r2_class": null}),
            json!({"edges_into_r2": sup, "r2_status": st.nodes[&r2h].eff, "r2_class": x.cls("r2")}),
        )
        .note("supersession is not completion: guidance has no class before or after"),
    );
    su.emit(Check::measure("S-36.c", "assessment",
        json!({"transitions": [{"op": "set-status", "to": "accepted", "by": "assessor"}, {"op": "set-status", "to": "contested", "by": "assessor"}], "class": ["done", "in-progress"]}),
        json!({"transitions": status_sets(&mut x.w, "p", "c1"), "class": [c1c0["class"], c1c1["class"]]}))
        .note(TECH));
    let schema = SqliteJournal::open(&x.w.path)
        .unwrap()
        .schema_version()
        .unwrap();
    su.emit(Check::measure("S-36.d", "version-dimensions",
        json!({"app_hash": "G1", "storage_schema_version": 1, "class_unchanged_by_revision": true, "class_changed_by_assessment": true}),
        json!({"app_hash": x.w.l.name(st.nodes[&r2h].props.get("app_hash").and_then(Value::as_str).unwrap_or("")), "storage_schema_version": schema, "class_unchanged_by_revision": r2c0 == r2c1, "class_changed_by_assessment": c1c0["class"] != c1c1["class"]}))
        .note("app version, storage version, revision and assessment are separate dimensions; only the assessment moves a class"));
    su.emit(Check::measure("S-36.e", "default-after-revision",
        json!({"recalled_before": true, "recalled_after_revision": true, "class_equal": true}),
        json!({"recalled_before": has(&rec0, "r2"), "recalled_after_revision": has(&rec1, "r2"), "class_equal": r2c0 == r2c1}))
        .detail(json!({"base": "V-shipped recall verb"})));
}

pub fn s37(su: &mut Suite, c: CC) {
    let mut x = X::prov(c, "s37");
    x.w.create("ev3", "evidence", &[], &["summary=ev3"], &[]);
    x.w.edge_ok("rf3", "ev3", "c1", "refutes", &["confidence=0.9"]);
    let k4 = x.w.lamport();
    let c0 = x.class("c1");
    let rf3 = x.w.hex("rf3");
    pim_app::dag::run_edge_in(
        &EdgeCommand::Rm(EdgeRmArgs {
            from: x.w.hex("ev3"),
            edge: rf3.clone(),
            by: Some("auditor".into()),
        }),
        &mut x.w.cx,
    )
    .unwrap();
    let pk4 = as_of(&mut x.w, "p", k4);
    let a4 = assess(&x.w, &pk4, "c1");
    su.emit(Check::measure("S-37.a", "as-of-K4", json!({"rf3_present": true}), json!({"rf3_present": a4["refutes"].as_array().unwrap().iter().any(|v| v["edge"] == "rf3")})).note(TECH));
    let cur = x.w.proj();
    let ac = assess(&x.w, &cur, "c1");
    su.emit(Check::measure("S-37.b", "current-inputs",
        json!({"rf3_counted": false, "c1_class_unchanged": true}),
        json!({"rf3_counted": ac["refutes"].as_array().unwrap().iter().any(|v| v["edge"] == "rf3"), "c1_class_unchanged": x.class("c1") == c0}))
        .note("an edge retraction is an assessment input, not a class transition"));
    let rm: Vec<Value> =
        x.w.ops("p")
            .iter()
            .filter_map(|i| match &i.op {
                Op::EdgeRemove { id } if id.to_hex() == rf3 => {
                    Some(json!({"by": i.by.as_ref().map(|b| b.as_str())}))
                }
                _ => None,
            })
            .collect();
    su.emit(Check::unsupported("S-37.c", "retraction-history", LIB,
        json!({"retained": true, "actor": "auditor", "reason": "mis-attributed"}),
        json!({"retained": !rm.is_empty(), "actor": rm.first().map(|v| v["by"].clone()), "reason": null}))
        .note("the shipped EdgeRemove has no reason field; classes add none"));
}

// ================================================================ F-12

pub fn s38(su: &mut Suite, c: CC) {
    let mut w = W::new(
        &format!("{}-s38", c.tag()),
        Backend::Sqlite,
        "l",
        None,
        "probe-r1",
    );
    let close = |w: &mut W, l: &str, reason: Option<&str>| {
        let id = w.hex(l);
        w.node(NodeCommand::Close(CloseArgs {
            id,
            reason: reason.map(String::from),
            by: None,
        }))
        .unwrap();
    };
    w.create("la", "task", &[], &["title=la"], &[]);
    close(&mut w, "la", Some("done"));
    w.create("lb", "task", &[], &["title=lb"], &[]);
    close(&mut w, "lb", None);
    let lb = w.hex("lb");
    w.node(NodeCommand::Reopen(ReopenArgs { id: lb, by: None }))
        .unwrap();
    w.create("lc", "task", &[], &["title=lc"], &[]);
    w.update("lc", None, &["status=closed"], None).unwrap();
    w.create("ld", "task", &[], &["title=ld", "status=in_progress"], &[]);
    close(&mut w, "ld", None);
    w.bind("lw", Some("issue"));
    w.app_create("le", "create", &[("title", "le")], None);
    w.update("le", Some("in_progress"), &[], None).unwrap();
    let le = w.hex("le");
    w.app("close", &[("id", &le)], None).unwrap();
    let k_le = w.lamport();
    w.app("reopen", &[("id", &le)], None).unwrap();
    // Legacy fixture: NOT seeded (C-register default-by-absence, F-12).
    let mut x = X::raw(c, w, [bind("lw", "H1", issue())].into_iter().collect());
    let (j0, _) = x.w.fp();
    let labels = ["la", "lb", "lc", "ld", "le"];
    let cls: BTreeMap<&str, Value> = labels.iter().map(|l| (*l, x.class(l))).collect();
    let rec: Vec<String> = [
        x.v_list(&vm::pol_record("l", None, false)),
        x.v_list(&vm::pol_record("lw", None, false)),
    ]
    .concat();
    let excluded: Vec<&str> = labels.iter().copied().filter(|l| !has(&rec, l)).collect();
    su.emit(Check::measure("S-38.a", "no-close-exclusion", json!({"excluded": []}), json!({"excluded": excluded}))
        .detail(json!({"base": bv(), "classes": cls}))
        .note(match c {
            CC::Derived => "LEGACY-CLASS-1: classes only where a table is declared (lw under CM-1@H1); l is unbound -> no class; no class rule hides anything",
            CC::Register => "legacy nodes carry no register: every class answer is register-absent (default-by-absence); nothing is hidden",
        })
        .control("NC-12-1", json!({"excluded": ["la"]})));
    let st = x.st();
    su.emit(Check::measure(
        "S-38.b",
        "la-close-reason",
        json!({"close_reason": "done"}),
        json!({"close_reason": st.nodes[&x.w.hex("la")].close_reason}),
    ));
    let pk = as_of(&mut x.w, "lw", k_le);
    let div = |v: &Value| -> Value {
        v["diagnostics"]
            .as_array()
            .and_then(|a| {
                a.iter()
                    .find(|d| d.as_str().unwrap_or("").starts_with("legacy divergence"))
                    .cloned()
            })
            .unwrap_or(Value::Null)
    };
    let le_mid = x.class_in(&pk, "le");
    let exp = json!({"ld": "legacy divergence: core closed while props.status=in_progress", "le_after_close_verb": "legacy divergence: core closed while props.status=in_progress"});
    match c {
        CC::Derived => su.emit(Check::measure("S-38.c", "dual-state-reported", exp,
            json!({"ld": div(&cls["ld"]), "le_after_close_verb": div(&le_mid)}))
            .detail(json!({"ld": cls["ld"], "le_after_close_verb": le_mid}))
            .note("LEGACY-CLASS-1 reports the core/props divergence instead of silently resolving it (le measured at the journal prefix right after the issue close verb)")),
        CC::Register => su.emit(Check::unsupported("S-38.c", "dual-state-reported",
            "by-design (C-register does not interpret status: no register on legacy nodes, no divergence rule)",
            exp, json!({"ld": div(&cls["ld"]), "le_after_close_verb": div(&le_mid)}))
            .detail(json!({"ld": cls["ld"], "le_after_close_verb": le_mid}))),
    }
    let e = |l: &str| st.nodes[&x.w.hex(l)].eff.clone();
    su.emit(Check::measure("S-38.d", "effective-status",
        json!({"la": "closed", "lb": "open", "lc": "closed", "lc_core_closed": false, "ld": "closed", "le": "open"}),
        json!({"la": e("la"), "lb": e("lb"), "lc": e("lc"), "lc_core_closed": st.nodes[&x.w.hex("lc")].core_closed, "ld": e("ld"), "le": e("le")})));
    let (j1, _) = x.w.fp();
    su.emit(Check::measure(
        "S-38.e",
        "fixture-immutable",
        json!({"journal_unchanged": true}),
        json!({"journal_unchanged": j0 == j1}),
    ));
}

pub fn s39(su: &mut Suite, c: CC) {
    let w = fx_combined(&format!("{}-s39", c.tag()), Backend::Sqlite);
    let mut x = X::new(c, w, b_all());
    x.go("t1", T::Close(None), "alice").unwrap();
    let st = x.st();
    let t1 = x.w.hex("t1");
    su.emit(Check::unsupported("S-39.a", "completion-in-app-state", LIB,
        json!({"t1_app_status": "closed"}), json!({"t1_app_status": st.nodes[&t1].app_status}))
        .note("the shipped issue close verb (and the C-register coupled close mirroring it) writes only core Op::Close; pure app-state completion is a proposed contract (3.1)"));
    let classes_wo_core = match c {
        CC::Derived => cd::of_node(&x.b, &st.nodes[&t1], cd::Read::AppStatus)["class"] == "done",
        CC::Register => cr::reg(&st.nodes[&t1]).as_deref() == Some("done"),
    };
    su.emit(Check::unsupported("S-39.b", "no-core-register-dependence", LIB,
        json!({"classes_without_core": true, "readiness_without_core": true}),
        json!({"classes_without_core": classes_wo_core, "readiness_without_core": false}))
        .detail(json!({"t1_class_app_status_reading": cd::of_node(&x.b, &st.nodes[&t1], cd::Read::AppStatus)}))
        .note(match c {
            CC::Derived => "reading props.status only, t1 derives to-do (the shipped close left props.status open): C-derived over issue depends on the core close register; readiness is the library's",
            CC::Register => "the register (done) is readable without the core register, but readiness still reads the effective status",
        }));
    let closes: usize = ["g", "p"]
        .iter()
        .map(|s| {
            x.w.ops(s)
                .iter()
                .filter(|i| matches!(i.op, Op::Close { .. }))
                .count()
        })
        .sum();
    su.emit(Check::measure(
        "S-39.c",
        "guidance-provenance-no-core-close",
        json!({"close_ops_in_g_and_p": 0}),
        json!({"close_ops_in_g_and_p": closes}),
    ));
    let rec = x.v_list(&vm::pol_record("w", None, false));
    let rule = match c {
        CC::Derived => "LEGACY-CLASS-1: CM-1@H1 over effective status (core Close -> done)",
        CC::Register => {
            "CR-COUPLE: the coupled close verb writes register done; a bare core Close writes no register (drift, reported INVALID)"
        }
    };
    su.emit(Check::measure("S-39.d", "legacy-close-not-exclusion",
        json!({"t1_class": "done", "close_mapped_to_exclusion": false, "rule": rule}),
        json!({"t1_class": x.cls("t1"), "close_mapped_to_exclusion": !has(&rec, "t1"), "rule": rule}))
        .detail(json!({"base": bv()})));
}

// ================================================================ F-13

fn queries(x: &mut X, rev: bool) -> Vec<Value> {
    type Q = Box<dyn Fn(&mut X) -> Value>;
    let qs: Vec<Q> = vec![
        Box::new(|x| x.classes("w")),
        Box::new(|x| x.classes("g")),
        Box::new(|x| x.classes("p")),
        Box::new(|x| {
            let (a, b) = x.events("w", "t1");
            json!([a, b])
        }),
        Box::new(|x| {
            let (a, b) = x.events("p", "c1");
            json!([a, b])
        }),
        Box::new(|x| json!(x.v_list(&vm::pol_default1("w", None, false, false, false)))),
        Box::new(|x| json!(x.v_list(&vm::pol_record("w", None, true)))),
        Box::new(|x| x.explain("w")),
        Box::new(|x| x.explain("p")),
        Box::new(|x| json!(x.verb_list("g", "recall", &[]))),
        Box::new(|x| {
            let k = x.w.lamport();
            let p = as_of(&mut x.w, "w", k.saturating_sub(3));
            x.class_in(&p, "t1")
        }),
    ];
    let idx: Vec<usize> = if rev {
        (0..qs.len()).rev().collect()
    } else {
        (0..qs.len()).collect()
    };
    let mut out: Vec<(usize, Value)> = idx.into_iter().map(|i| (i, qs[i](x))).collect();
    out.sort_by_key(|v| v.0);
    x.w.use_ns("w");
    out.into_iter().map(|v| v.1).collect()
}

fn s40_on(su: &mut Suite, c: CC, b: Backend, variant: &str) {
    let w = fx_combined(&format!("{}-s40-{variant}", c.tag()), b);
    let mut x = X::new(c, w, b_all());
    x.go("t1", T::Status("in_progress"), "alice").unwrap();
    if c == CC::Register {
        // exercise the INVALID path of the class query as well
        cr::write(&mut x.w, "t5", Some("done"), "curator").unwrap();
    }
    x.w.use_ns("w");
    let sink = x.w.sink(false);
    let (j0, p0) = x.w.fp();
    let q1 = queries(&mut x, false);
    let q2 = queries(&mut x, true);
    let (j1, p1) = x.w.fp();
    let v = |ch: Check| {
        if variant.is_empty() {
            ch
        } else {
            ch.variant(variant)
        }
    };
    let mut a = Check::measure("S-40.a", "journal-invariant", json!({"len_delta": 0, "hash_equal": true}),
        json!({"len_delta": j1.len as i64 - j0.len as i64, "hash_equal": j0.hash == j1.hash}))
        .detail(json!({"evaluations": q1.len() * 2}))
        .note("11 queries (class of every node of w/g/p, event traces of t1 and c1, V-rich default and record listings, readiness explanations of w and p, recall, an as-of class) in A-B order then reversed");
    if variant.is_empty() {
        a = a.control("NC-13-1", json!({"len_delta": 1, "hash_equal": true}));
    }
    su.emit(v(a));
    su.emit(v(Check::measure(
        "S-40.b",
        "projection-invariant",
        json!({"hash_equal": true}),
        json!({"hash_equal": p0 == p1}),
    )));
    su.emit(v(Check::measure(
        "S-40.c",
        "zero-effects",
        json!({"effects": 0}),
        json!({"effects": sink.total()}),
    )));
    su.emit(v(Check::measure(
        "S-40.d",
        "repeat-and-order-equal",
        json!({"equal": true}),
        json!({"equal": q1 == q2}),
    )));
}

pub fn s40(su: &mut Suite, c: CC) {
    s40_on(su, c, Backend::Sqlite, "");
}
pub fn s40_git(su: &mut Suite, c: CC) {
    s40_on(su, c, Backend::Git, "git");
}

pub fn s41(su: &mut Suite, c: CC) {
    let mut x = X::issue(c, "s41");
    let sink = x.w.sink(false);
    let (j0, p0) = x.w.fp();
    let local = json!({"name": "alice-local", "nodes": {"not": {"id_in": [x.w.hex("t7")]}}});
    let defs = [
        vm::pol_default1("w", None, false, false, false),
        vm::pol_record("w", None, false),
        vm::planning("w"),
        vm::narrow(
            &vm::pol_default1("w", None, false, false, false),
            &local,
            "alice-default",
        ),
    ];
    let mut seen: BTreeMap<usize, BTreeSet<String>> = BTreeMap::new();
    for i in 0..10 {
        let order: Vec<usize> = if i % 2 == 0 {
            vec![0, 1, 2, 3]
        } else {
            vec![3, 2, 1, 0]
        };
        for k in order {
            let out = x.v_eval(&defs[k]);
            let cls = x.classes("w");
            seen.entry(k)
                .or_default()
                .insert(canonical(&json!([out.nodes, out.edges, cls])));
        }
    }
    let (j1, p1) = x.w.fp();
    su.emit(
        Check::measure(
            "S-41.a",
            "node-state-unchanged",
            json!({"projection_equal": true}),
            json!({"projection_equal": p0 == p1}),
        )
        .detail(json!({"base": bv()})),
    );
    su.emit(Check::measure("S-41.b", "no-writes-from-view-choice",
        json!({"journal_equal": true, "effects": 0, "each_view_and_class_column_stable": true}),
        json!({"journal_equal": j0 == j1, "effects": sink.total(), "each_view_and_class_column_stable": seen.values().all(|s| s.len() == 1)}))
        .note("switched default/record/planning/alice-local 10 times (base V-rich), alternating order, class column queried with every view"));
    su.emit(Check::measure("S-41.c", "no-lifecycle-or-per-object-write",
        json!({"entries_written": 0}),
        json!({"entries_written": j1.len - j0.len}))
        .note("neither view choice nor class queries write anything; C-register's register writes are separate, declared class writes (none in this window)"));
}

// ================================================================ F-15 (C-derived only)

pub fn s44(su: &mut Suite, c: CC) {
    let mut x = X::issue(c, "s44");
    let ex = x.explain("w");
    let todo: Vec<String> = {
        let st = x.st();
        let mut v = vec![];
        for n in st.nodes.values().filter(|n| n.ns == "w") {
            if x.class_in_snap(&st, &n.id)["class"] == "to-do" {
                v.push(x.w.l.name(&n.id));
            }
        }
        v.sort();
        v
    };
    su.emit(Check::measure("S-44.a", "ready-set",
        json!({"ready": set(&["t1", "t2", "t5", "t7", "t9", "w1", "e1"])}), json!({"ready": ex["ready"]}))
        .detail(json!({"to_do_class": todo}))
        .note("the ready set is the library's; to-do class membership is computed alongside, not substituted"));
    su.emit(Check::measure("S-44.b", "blocked-with-ids-and-reasons",
        json!({"t4": t2_d1(), "t8": [{"node": "g1", "edge": "d3", "type": "blocks", "reason": "unsatisfied - gate g1 unresolved"}]}),
        json!({"t4": blockers(&ex, "t4"), "t8": blockers(&ex, "t8")})));
    su.emit(Check::measure("S-44.c", "ineligible-with-reason",
        json!({"t6": "status in_progress not actionable", "t3": "status closed not actionable", "g1": "kind gate excluded"}),
        json!({"t6": ex["ineligible"]["t6"], "t3": ex["ineligible"]["t3"], "g1": ex["ineligible"]["g1"]})));
    // Counterexample: a to-do class is not eligibility.
    x.go("t7", T::Status("deferred"), "planner").unwrap();
    let ex2 = x.explain("w");
    let c7 = x.class("t7");
    su.emit(Check::measure("S-44.c", "class-is-not-eligibility",
        json!({"t7_class": "to-do", "t7_ready": false, "t7_ineligible_reason": "status deferred not actionable"}),
        json!({"t7_class": c7["class"], "t7_ready": ready_has(&ex2, "t7"), "t7_ineligible_reason": ex2["ineligible"]["t7"]}))
        .variant("class-as-eligibility")
        .note("deferred maps to to-do under CM-1 yet is not actionable: eligibility must stay the app's status list, the class cannot replace it"));
    let soft: Vec<Value> = ex["blocked"]
        .as_object()
        .unwrap()
        .values()
        .flat_map(|a| a.as_array().unwrap().clone())
        .filter(|b| b["type"] == "related" || b["type"] == "discovered-from")
        .map(|b| b["edge"].clone())
        .collect();
    su.emit(
        Check::measure(
            "S-44.d",
            "soft-edges-never-block",
            json!({"soft_blockers": []}),
            json!({"soft_blockers": soft}),
        )
        .control("NC-15-1", json!({"soft_blockers": ["r1"]})),
    );
    let ready: Vec<String> = ex["ready"]
        .as_array()
        .unwrap()
        .iter()
        .map(|v| v.as_str().unwrap().to_string())
        .collect();
    let elig = x.v_list(&vm::elig("w"));
    let frontier: Vec<String> = ready.iter().filter(|l| has(&elig, l)).cloned().collect();
    let by_class: Vec<String> = ready.iter().filter(|l| has(&todo, l)).cloned().collect();
    su.emit(Check::measure("S-44.e", "work-queue-excludes-containers",
        json!({"e1_in_frontier": false, "frontier": set(&["t1", "t2", "t5", "t7", "t9", "w1"])}),
        json!({"e1_in_frontier": has(&frontier, "e1"), "frontier": sorted(frontier.clone())}))
        .detail(json!({"base": bv(), "class_based_frontier": by_class}))
        .note("POL-ISSUE-ELIG-1 as a base V-rich eligibility view over the library ready set; a class-based frontier (to-do AND ready) would keep the container e1"));
    su.emit(Check::measure(
        "S-44.f",
        "satisfaction-vs-eligibility",
        json!({"t3_ready": false, "t5_ready": true, "t3_class": "done"}),
        json!({"t3_ready": ready_has(&ex, "t3"), "t5_ready": ready_has(&ex, "t5"), "t3_class": x.cls("t3")}),
    ));
}

pub fn s45(su: &mut Suite, c: CC) {
    let mut x = X::issue(c, "s45");
    let t1 = x.w.hex("t1");
    x.go("t1", T::Claim, "alice").unwrap();
    let st = x.st();
    let ex = x.explain("w");
    su.emit(Check::measure("S-45.a", "alice-claims",
        json!({"status": "in_progress", "assignee": "alice", "in_frontier": false, "class": "in-progress"}),
        json!({"status": st.nodes[&t1].eff, "assignee": st.nodes[&t1].props.get("assignee"), "in_frontier": ready_has(&ex, "t1"), "class": x.cls("t1")})));
    let (j0, _) = x.w.fp();
    let c0 = x.class("t1");
    x.go("t1", T::Claim, "alice").unwrap();
    let (j1, _) = x.w.fp();
    let st2 = x.st();
    su.emit(Check::measure("S-45.b", "alice-reclaims",
        json!({"state_unchanged": true, "journaled_entries": 2, "class_unchanged": true}),
        json!({"state_unchanged": st.nodes[&t1].props == st2.nodes[&t1].props && st.nodes[&t1].eff == st2.nodes[&t1].eff, "journaled_entries": j1.len - j0.len, "class_unchanged": x.class("t1") == c0})));
    let before = x.w.fp();
    let e = x.w.app("claim", &[("id", &t1)], Some("bob")).unwrap_err();
    let after = x.w.fp();
    su.emit(Check::measure("S-45.c", "bob-refused",
        json!({"code": "conflict", "names_alice": true, "journal_equal": true, "projection_equal": true}),
        json!({"code": e.code(), "names_alice": e.to_string().contains("alice"), "journal_equal": before.0 == after.0, "projection_equal": before.1 == after.1}))
        .note("claim semantics are the shipped verb's; the class only observes"));
}

pub fn s46(su: &mut Suite, c: CC) {
    let mut x = X::issue(c, "s46");
    let st = x.st();
    let ip: Vec<String> = x.w.l.names(
        st.nodes
            .values()
            .filter(|n| n.ns == "w" && !n.tombstoned && n.eff == "in_progress")
            .map(|n| n.id.clone()),
    );
    for l in ip.clone() {
        x.w.update(&l, Some("open"), &["yf_attempts=1"], Some("resumer"))
            .unwrap();
    }
    let st = x.st();
    let t6 = st.nodes[&x.w.hex("t6")].clone();
    let ex = x.explain("w");
    let (_, ev) = x.events("w", "t6");
    su.emit(Check::measure("S-46.a", "t6-resumed",
        json!({"status": "open", "in_frontier": true, "core_closed": false, "class": "to-do", "last_boundary": "in-progress->to-do"}),
        json!({"status": t6.eff, "in_frontier": ready_has(&ex, "t6"), "core_closed": t6.core_closed, "class": x.cls("t6"), "last_boundary": arrows(&ev).last()}))
        .note("resume re-crosses in-progress -> to-do as an ordinary derived boundary, not a failure or completion"));
    su.emit(Check::measure(
        "S-46.b",
        "retry-metadata",
        json!({"yf_attempts": "1"}),
        json!({"yf_attempts": t6.props.get("yf_attempts")}),
    ));
    su.emit(Check::measure(
        "S-46.c",
        "in-progress-enumeration",
        json!({"in_progress": ["t6"]}),
        json!({"in_progress": ip}),
    ));
}

pub fn s47(su: &mut Suite, c: CC) {
    let mut x = X::issue(c, "s47");
    x.go("t2", T::Close(None), "alice").unwrap();
    let ex = x.explain("w");
    let def = x.v_list(&vm::pol_default1("w", Some("task"), false, false, false));
    let rec = x.v_list(&vm::pol_record("w", Some("task"), false));
    su.emit(Check::measure("S-47.a", "close-t2",
        json!({"t4_in_frontier": true, "t2_in_default": false, "t2_in_record": true, "t2_class": "done"}),
        json!({"t4_in_frontier": ready_has(&ex, "t4"), "t2_in_default": has(&def, "t2"), "t2_in_record": has(&rec, "t2"), "t2_class": x.cls("t2")}))
        .detail(json!({"base": bv()})));
    x.w.edge_ok("d8", "t7", "t1", "blocks", &[]);
    let ex = x.explain("w");
    su.emit(Check::measure("S-47.b", "loop-growth",
        json!({"t7_in_frontier": false, "t7_blockers": [{"node": "t1", "edge": "d8", "type": "blocks", "reason": "unsatisfied - t1 not in done statuses"}], "t7_class": "to-do"}),
        json!({"t7_in_frontier": ready_has(&ex, "t7"), "t7_blockers": blockers(&ex, "t7"), "t7_class": x.cls("t7")})));
}

// ================================================================ F-16

fn s48_on(su: &mut Suite, c: CC, b: Base, variant: &str) {
    let tag = if variant.is_empty() { "V" } else { variant };
    let w = fx_combined(&format!("{}-s48-{tag}", c.tag()), Backend::Sqlite);
    let mut x = X::new(c, w, b_all());
    x.go("t2", T::Status("deferred"), "planner").unwrap();
    x.go("c1", T::Status("contested"), "assessor").unwrap();
    x.w.use_ns("w");
    let claims_def = json!({"name": "claims", "scope": ["p"], "nodes": {"kind": "claim"}});
    if b == Base::D {
        // D expresses POL-ISSUE-DEFAULT-2 by its mapping D-MAP-H2 (rebind
        // to issue@v2x), as in Issue 2.2; classes then use CM-2@H2.
        let (out, h2) = rebind(&mut x.w, "issue-v2x.toml", ISSUE_V2X, "rebinder");
        assert!(out["bind"].is_null(), "rebind failed: {out}");
        x.w.l.add("H2", &h2);
        x.w.use_ns("w");
        x.b.insert(
            "w".into(),
            (
                "H2".into(),
                AppSpec::from_toml(ISSUE_V2X).unwrap(),
                "D-MAP-H2".into(),
            ),
        );
    }
    let hide_writes = match b {
        Base::V => 0,
        _ => x.pd_set(b, "t6", Some("Excluded"), "user"),
    };
    let (j0, _) = x.w.fp();
    let (work, rec, recall, claims) = match b {
        Base::V => {
            let local = json!({"name": "user-local", "nodes": {"not": {"id_in": [x.w.hex("t6")]}}});
            let def = vm::narrow(&vm::pol_default2("w", None), &local, "user-default");
            (
                x.v_list(&def),
                x.v_list(&vm::pol_record("w", None, false)),
                x.v_list(&vm::recall("g", None)),
                x.v_list(&claims_def),
            )
        }
        _ => {
            let work = x.pd_list(b, &Pol::default2("w", None));
            let rec = x.pd_list(b, &Pol::record("w", None, false));
            let ids: Vec<String> = x
                .verb_list("g", "recall", &[])
                .iter()
                .map(|l| x.w.hex(l))
                .collect();
            let st = x.st();
            let comp = match b {
                Base::P => crate::p_model::compose(&st, &ids, None),
                _ => crate::d_model::compose(&st, &x.b, &ids, None),
            };
            let recall = x.w.l.names(comp);
            let claims = x.pd_list(b, &Pol::plain("claims", "p", Some("claim"), false));
            (work, rec, recall, claims)
        }
    };
    let pr: BTreeMap<&str, String> = ["t6", "r2", "c1", "t3", "t2"]
        .into_iter()
        .map(|l| (l, x.prog(l)))
        .collect();
    let ex = x.explain("w");
    let (j1, _) = x.w.fp();
    let v = |ch: Check| {
        if variant.is_empty() {
            ch
        } else {
            ch.variant(variant)
        }
    };
    let det = |x: &mut X, l: &str| json!({"base": b.name(), "class": x.class(l)});
    let d = det(&mut x, "t6");
    su.emit(v(Check::measure("S-48.a", "t6",
        json!({"progress": "in-progress", "default_visible": false}),
        json!({"progress": pr["t6"], "default_visible": has(&work, "t6")}))
        .detail(json!({"t6": d, "hide_writes": hide_writes}))
        .note("t6 hidden by user choice (V: agent-local narrowing; P: register Excluded; D: override Excluded) while its class stays in-progress")));
    let d = det(&mut x, "r2");
    su.emit(v(Check::measure(
        "S-48.b",
        "r2",
        json!({"progress": "none", "default_visible": true}),
        json!({"progress": pr["r2"], "default_visible": has(&recall, "r2")}),
    )
    .detail(d)));
    let d = det(&mut x, "c1");
    su.emit(v(Check::measure(
        "S-48.c",
        "c1-contested",
        json!({"progress": "in-progress", "default_visible": true}),
        json!({"progress": pr["c1"], "default_visible": has(&claims, "c1")}),
    )
    .detail(d)));
    let d = det(&mut x, "t3");
    su.emit(v(Check::measure("S-48.d", "t3",
        json!({"progress": "done", "work_visible": false, "record_visible": true}),
        json!({"progress": pr["t3"], "work_visible": has(&work, "t3"), "record_visible": has(&rec, "t3")}))
        .detail(d)));
    let t2_blocks = ex["blocked"]["t4"]
        .as_array()
        .is_some_and(|a| a.iter().any(|bl| bl["node"] == "t2"));
    let d = det(&mut x, "t2");
    su.emit(v(Check::measure(
        "S-48.e",
        "t2-deferred",
        json!({"progress": "to-do", "blocks_t4": true, "default_visible": false}),
        json!({"progress": pr["t2"], "blocks_t4": t2_blocks, "default_visible": has(&work, "t2")}),
    )
    .detail(d)));
    let recs: Vec<Rec> = vec![
        (
            "t6".into(),
            pr["t6"].clone(),
            has(&work, "t6"),
            has(&rec, "t6"),
        ),
        ("r2".into(), pr["r2"].clone(), has(&recall, "r2"), true),
        ("c1".into(), pr["c1"].clone(), has(&claims, "c1"), true),
        (
            "t3".into(),
            pr["t3"].clone(),
            has(&work, "t3"),
            has(&rec, "t3"),
        ),
        (
            "t2".into(),
            pr["t2"].clone(),
            has(&work, "t2"),
            has(&rec, "t2"),
        ),
    ];
    let sa = single_axis(&recs);
    su.emit(v(Check::measure("S-48.f", "two-axes-vs-single-axis",
        json!({"class_axis_separate": true, "progress_reading_unrepresentable": ["t2", "t3", "t6"], "collision_excluded_plus_active": ["t6"], "participation_reading_progress_lost": ["c1", "t2", "t3", "t6"], "active_while_done": ["t3"], "r2_active_means_in_progress": false, "query_writes": 0}),
        json!({"class_axis_separate": pr["t6"] == "in-progress" && !has(&work, "t6"), "progress_reading_unrepresentable": sa["progress_reading"]["unrepresentable"], "collision_excluded_plus_active": sa["progress_reading"]["collision_excluded_plus_active"], "participation_reading_progress_lost": sa["participation_reading"]["progress_lost"], "active_while_done": sa["participation_reading"]["active_while_done_in_record_listing"], "r2_active_means_in_progress": pr["r2"] == "in-progress", "query_writes": j1.len - j0.len}))
        .detail(json!({"base": b.name(), "single_axis": sa}))
        .note("measured (class, visibility) pairs encoded on ONE Included/Active/Excluded axis under both readings of Active (layer::single_axis): reading Active as PROGRESS, a hidden in-progress record (t6) needs Excluded AND Active, and hidden t2/t3 lose their class; reading Active as PARTICIPATION, every class is lost and t3 is 'Active' while done. Keeping class as a separate optional axis represents all five, and r2 (active guidance) has no progress class at all")));
}

pub fn s48(su: &mut Suite, c: CC) {
    s48_on(su, c, Base::V, "");
    s48_on(su, c, Base::P, "base-P");
    s48_on(su, c, Base::D, "base-D");
    if c == CC::Register {
        // A single-axis REGISTER: one stored Included/Active/Excluded value.
        let w = fx_combined(&format!("{}-s48-iae", c.tag()), Backend::Sqlite);
        let mut x = X::new(c, w, b_all());
        let set_iae = |x: &mut X, l: &str, v: &str| {
            let id = x.w.nid(l);
            x.w.apply(
                "w",
                vec![Mutation {
                    target: Some(id),
                    by: Some(ActorId::new("user")),
                    op: Op::Set {
                        field: "p8.c.iae".into(),
                        value: json!(v),
                    },
                }],
            )
            .is_ok()
        };
        let a1 = set_iae(&mut x, "t6", "Excluded");
        let a2 = set_iae(&mut x, "t3", "Active");
        let st = x.st();
        let active: Vec<String> = x.w.l.names(
            st.nodes
                .values()
                .filter(|n| n.props.get("p8.c.iae") == Some(&json!("Active")))
                .map(|n| n.id.clone()),
        );
        let in_prog: Vec<String> = x.w.l.names(
            st.nodes
                .values()
                .filter(|n| n.ns == "w" && n.eff == "in_progress")
                .map(|n| n.id.clone()),
        );
        let done_active: Vec<String> = active
            .iter()
            .filter(|l| st.nodes[&x.w.hex(l)].eff == "closed")
            .cloned()
            .collect();
        su.emit(Check::measure("S-48.f", "single-axis-register",
            json!({"writes_accepted": true, "active_by_register": ["t3"], "in_progress_by_status": ["t6"], "t6_progress_lost": true, "active_while_done": ["t3"]}),
            json!({"writes_accepted": a1 && a2, "active_by_register": active, "in_progress_by_status": in_prog.clone(), "t6_progress_lost": !in_prog.is_empty() && st.nodes[&x.w.hex("t6")].props.get("p8.c.iae") == Some(&json!("Excluded")), "active_while_done": done_active}))
            .variant("single-axis-register")
            .note("HYPOTHETICAL single Included/Active/Excluded register p8.c.iae (not part of C-register's schema), written through real Store::apply: hiding t6 overwrites its Active, so 'which records are active?' answers t3 (closed) and misses t6 (in_progress); both torn writes are accepted - nothing in a single axis can reject them"));
    }
}

pub fn s49(su: &mut Suite, c: CC) {
    let mut x = X::guide(c, "s49");
    let cr1 = x.class("r1");
    let reason = match c {
        CC::Derived => cr1["source"].as_str().unwrap_or("").starts_with("no-class"),
        CC::Register => cr1["source"] == "register-absent",
    };
    su.emit(Check::measure("S-49.a", "class-of-r1",
        json!({"class": null, "reason_given": true, "done": false, "to_do": false}),
        json!({"class": cr1["class"], "reason_given": reason, "done": cr1["class"] == "done", "to_do": cr1["class"] == "to-do"}))
        .detail(json!({"r1": cr1}))
        .note(match c {
            CC::Derived => "no-class: guidance declares no class table (CM-1 leaves guidance unmapped) - a first-class answer",
            CC::Register => "register-absent: no register was ever written for guidance (CR-SEED has no table for G1)",
        })
        .control("NC-16-1", json!({"class": "done", "reason_given": true, "done": true, "to_do": false})));
    let rec = x.verb_list("g", "recall", &[]);
    let st = x.st();
    su.emit(Check::measure("S-49.b", "no-forced-mapping",
        json!({"forced_mapping_required": false, "r1_in_recall": false, "r1_readable": true}),
        json!({"forced_mapping_required": false, "r1_in_recall": has(&rec, "r1"), "r1_readable": !st.nodes[&x.w.hex("r1")].tombstoned})));
    // Forced universal classes: what breaks?
    let (forced, reported, extra) = match c {
        CC::Derived => {
            let mut fb = x.b.clone();
            fb.get_mut("g").unwrap().0 = "G1-FORCED".into();
            let st = x.st();
            let f = class_at(c, &fb, &st, &x.w.hex("r1"));
            let all: BTreeMap<String, Value> = st
                .nodes
                .values()
                .filter(|n| n.ns == "g")
                .map(|n| {
                    (
                        x.w.l.name(&n.id),
                        class_at(c, &fb, &st, &n.id)["class"].clone(),
                    )
                })
                .collect();
            (
                f["class"].clone(),
                f["source"].as_str().unwrap_or("").contains("FORCED"),
                json!({"forced_classes": all, "observations": "superseded r1 'done' (nothing was completed); active r2/gd1 'in-progress' indefinitely (S-02.e: no transition is ever needed); retired r3 'done'; reactivating r3 would re-cross done->in-progress"}),
            )
        }
        CC::Register => {
            let bb = x.b.clone();
            let r = cr::write_guarded(&mut x.w, &bb, "r1", "done", "curator");
            let f = x.class("r1");
            (
                f["class"].clone(),
                f["consistency"]
                    .as_str()
                    .unwrap_or("")
                    .starts_with("unchecked"),
                json!({"guarded_write_accepted": r.is_ok(), "r1": f}),
            )
        }
    };
    let rec2 = x.verb_list("g", "recall", &[]);
    su.emit(Check::measure("S-49.b", "forced-universal",
        json!({"forced_class": "done", "reported_as_forced": true, "r1_in_recall": false, "s1_retained": true}),
        json!({"forced_class": forced, "reported_as_forced": reported, "r1_in_recall": has(&rec2, "r1"), "s1_retained": x.w.edges_of("r1", true) == vec!["s1".to_string()]}))
        .detail(extra)
        .variant("forced")
        .note(match c {
            CC::Derived => "a FORCED universal table CM-U is applied to guidance only for this measurement; its answers are labelled FORCED and change nothing else",
            CC::Register => "the guard has no guidance table, so the forced 'done' is accepted and reported only as 'unchecked'",
        }));
    // Universality census over a mixed store (issue + guidance + provenance + unbound ontology).
    let mut w = fx_combined(&format!("{}-s49-census", c.tag()), Backend::Sqlite);
    w.bind("o", None);
    for k in ["dog", "canine"] {
        let t = format!("title={k}");
        w.create(k, "concept", &[], &[&t], &[]);
    }
    w.use_ns("w");
    let mut y = X::new(c, w, b_all());
    let st = y.st();
    let mut none: BTreeMap<String, Vec<String>> = BTreeMap::new();
    let mut classified = 0usize;
    for n in st
        .nodes
        .values()
        .filter(|n| ["w", "g", "p", "o"].contains(&n.ns.as_str()))
    {
        if y.class_in_snap(&st, &n.id)["class"].is_string() {
            classified += 1;
        } else {
            none.entry(n.ns.clone())
                .or_default()
                .push(y.w.l.name(&n.id));
        }
    }
    for v in none.values_mut() {
        v.sort();
    }
    su.emit(Check::measure("S-49.b", "universality-census",
        json!({"universal": false, "no_class": {"g": ["gd1", "r1", "r2", "r3"], "o": ["canine", "dog"]}}),
        json!({"universal": none.is_empty(), "no_class": none}))
        .detail(json!({"classified": classified, "seed_register_writes": y.seed_writes}))
        .variant("universal-census")
        .note("MEASURED REJECTION of universal classes: on the frozen mixed fixture every guidance record and every unbound ontology concept has no meaningful progress class; a universal class would have to be forced (variant 'forced')"));
    su.emit(Check::measure(
        "S-49.c",
        "r1-addressable",
        json!({"status": "superseded", "incoming": ["s1"]}),
        json!({"status": st_r1(&mut x), "incoming": x.w.edges_of("r1", true)}),
    ));
}

fn st_r1(x: &mut X) -> String {
    x.st().nodes[&x.w.hex("r1")].eff.clone()
}

pub fn s50(su: &mut Suite, c: CC) {
    let mut x = X::prov(c, "s50");
    let sink = x.w.sink(false);
    x.go("c1", T::Status("accepted"), "assessor").unwrap();
    x.w.create("ev3", "evidence", &[], &["summary=ev3"], &[]);
    x.w.edge_ok("rf3", "ev3", "c1", "refutes", &["confidence=0.9"]);
    x.go("c1", T::Status("contested"), "assessor").unwrap();
    let (tr, ev) = x.events("p", "c1");
    su.emit(
        Check::measure(
            "S-50.a",
            "boundary-trace",
            json!({"boundary_trace": ["in-progress->done", "done->in-progress"]}),
            json!({"boundary_trace": arrows(&ev)}),
        )
        .detail(json!({"events": ev, "transitions": tr}))
        .note(EVM),
    );
    if c == CC::Register {
        let mut y = X::prov(c, "s50-shipped");
        y.shipped("c1", T::Status("accepted"), "assessor").unwrap();
        let mid = y.class("c1");
        y.shipped("c1", T::Status("contested"), "assessor").unwrap();
        let (_, ev2) = y.events("p", "c1");
        su.emit(Check::unsupported("S-50.a", "boundary-trace-shipped-verbs", DRIFT,
            json!({"boundary_trace": ["in-progress->done", "done->in-progress"]}),
            json!({"boundary_trace": arrows(&ev2)}))
            .detail(json!({"c1_after_accept": mid}))
            .variant("drift")
            .note("through the shipped update verb the register never moves: c1 accepted is reported INVALID (register in-progress) and the re-crossing is invisible"));
    }
    let ops = x.w.ops("p");
    let reopens = ops.iter().filter(|i| matches!(i.op, Op::Reopen)).count();
    su.emit(Check::measure("S-50.b", "ordinary-path",
        json!({"reopen_ops": 0, "effects": 0, "re_crossing_is_ordinary_transition": true}),
        json!({"reopen_ops": reopens, "effects": sink.total(), "re_crossing_is_ordinary_transition": ev.last().is_some_and(|e| e["caused_by"]["transition"] == "accepted->contested")}))
        .note("re-assessment re-crosses done -> in-progress through an ordinary declared transition; no completion effect exists to reverse or re-run"));
    let ex = x.explain("p");
    su.emit(Check::measure(
        "S-50.c",
        "pending-again",
        json!({"c1_pending": true, "class": "in-progress"}),
        json!({"c1_pending": ready_has(&ex, "c1") || ex["blocked"].get("c1").is_some(), "class": x.cls("c1")}),
    ));
}

pub fn s51(su: &mut Suite, c: CC) {
    let mut x = X::issue(c, "s51");
    let (j0, p0) = x.w.fp();
    match c {
        CC::Derived => {
            let a = cd::write_attempt("done");
            let (j1, p1) = x.w.fp();
            su.emit(Check::measure("S-51.a", "class-write-attempt",
                json!({"outcome": "refused", "diagnostic_present": true, "journal_unchanged": true, "projection_unchanged": true}),
                json!({"outcome": a["outcome"], "diagnostic_present": a["diagnostic"].is_string(), "journal_unchanged": j0 == j1, "projection_unchanged": p0 == p1}))
                .detail(json!({"attempt": a}))
                .note("declared: refused - there is no class register to write; a class change must be a state transition"));
            let to_done = cd::statuses_mapping_to(&x.b, "w", "task", "done");
            su.emit(Check::measure("S-51.b", "derived-unrepresentable",
                json!({"unrepresentable_by_construction": true, "task_statuses_mapping_to_done": ["closed"]}),
                json!({"unrepresentable_by_construction": !to_done.iter().any(|s| s == "open"), "task_statuses_mapping_to_done": to_done})));
            let ct = x.class("t1");
            su.emit(Check::measure("S-51.c", "authority",
                json!({"authoritative_sources": 1, "authority": "app status (effective) via CM-1@H1"}),
                json!({"authoritative_sources": 1, "authority": format!("app status (effective) via {}", ct["interpretation"].as_str().unwrap_or("?"))}))
                .detail(json!({"t1": ct}))
                .note("authoritative_sources is DECLARED (self-describing); measured: the authority string reported by the class query. The class query and the shipped readiness read the same status"));
        }
        CC::Register => {
            let bb = x.b.clone();
            let r = cr::write_guarded(&mut x.w, &bb, "t1", "done", "alice");
            let (j1, p1) = x.w.fp();
            su.emit(Check::measure("S-51.a", "guarded-register-write",
                json!({"outcome": "refused", "diagnostic_present": true, "journal_unchanged": true, "projection_unchanged": true}),
                json!({"outcome": if r.is_err() { "refused" } else { "accepted" }, "diagnostic_present": r.as_ref().err().is_some_and(|e| e["diagnostic"].is_string()), "journal_unchanged": j0 == j1, "projection_unchanged": p0 == p1}))
                .detail(json!({"error": r.err()}))
                .note("declared CR-GUARD: a LOCAL write contradicting CR-CONS is refused atomically with diagnostic class_state_mismatch"));
            let mut y = X::issue(c, "s51-unguarded");
            let acc = cr::write(&mut y.w, "t1", Some("done"), "alice").is_ok();
            let q1 = y.class("t1");
            let all = y.classes("w");
            let k = y.w.lamport();
            let pk = as_of(&mut y.w, "w", k);
            let q3 = y.class_in(&pk, "t1");
            su.emit(Check::measure("S-51.a", "unguarded-register-write",
                json!({"accepted": true, "reported_invalid_by_every_class_query": true}),
                json!({"accepted": acc, "reported_invalid_by_every_class_query": cr::invalid(&q1) && cr::invalid(&all["t1"]) && cr::invalid(&q3)}))
                .detail(json!({"t1": q1}))
                .variant("unguarded")
                .note("declared: a write that bypasses the guard (unguarded writer, or arrival by merge - S-30) is accepted and then reported INVALID by every class query (point, column, as-of)"));
            let st = y.st();
            let n = &st.nodes[&y.w.hex("t1")];
            su.emit(Check::unsupported("S-51.b", "derived-unrepresentable", BYDESIGN_R,
                json!({"unrepresentable_by_construction": true}),
                json!({"unrepresentable_by_construction": !(cr::reg(n).as_deref() == Some("done") && n.eff == "open")}))
                .detail(json!({"stored": {"register": cr::reg(n), "status": n.eff}}))
                .note("the torn pair (register done, status open) is representable and was stored"));
            let ct = x.class("t1");
            su.emit(Check::measure("S-51.c", "authority",
                json!({"authoritative_sources": 1, "authority": "register (CR-AUTH); workflow status authoritative for readiness"}),
                json!({"authoritative_sources": 1, "authority": ct["authority"]}))
                .detail(json!({"t1": ct}))
                .note("authoritative_sources is DECLARED (self-describing); measured: the authority string reported by the class query. ONE source is declared authoritative for the class (the register), but the shipped readiness keeps answering 'finished?' from status: two progress-like answers that can disagree (S-28.a-torn, S-30.b, S-51.a-unguarded)"));
        }
    }
}

// ================================================================ F-17

pub fn s52(su: &mut Suite, c: CC) {
    let mut x = X::issue(c, "s52");
    let ex = x.explain("w");
    let def = x.v_list(&vm::pol_default1("w", None, false, false, false));
    su.emit(Check::measure("S-52.a", "before-resolution",
        json!({"t8_blockers": [{"node": "g1", "edge": "d3", "type": "blocks", "reason": "unsatisfied - gate g1 unresolved"}], "g1_in_frontier": false, "g1_in_default": false, "g1_class": "to-do"}),
        json!({"t8_blockers": blockers(&ex, "t8"), "g1_in_frontier": ready_has(&ex, "g1"), "g1_in_default": has(&def, "g1"), "g1_class": x.cls("g1")}))
        .detail(json!({"base": bv()})));
    let gates = x.v_list(&json!({"name": "gates", "scope": ["w"], "nodes": {"kind": "gate"}}));
    let st = x.st();
    let g1 = st.nodes[&x.w.hex("g1")].clone();
    su.emit(Check::measure(
        "S-52.b",
        "gate-enumeration",
        json!({"gates": ["g1"], "g1_labels": ["await:human"]}),
        json!({"gates": gates, "g1_labels": g1.labels}),
    ));
    for _ in 0..3 {
        x.explain("w");
        x.class("g1");
    }
    su.emit(Check::measure(
        "S-52.c",
        "no-auto-resolution",
        json!({"g1_status": "open", "g1_class": "to-do"}),
        json!({"g1_status": x.st().nodes[&g1.id].eff, "g1_class": x.cls("g1")}),
    ));
    let gh = x.w.hex("g1");
    let n0 = x.w.ops("w").len();
    x.w.use_ns("w");
    x.w.app(
        "resolve",
        &[("gate", &gh), ("reason", "approved")],
        Some("approver"),
    )
    .unwrap();
    let batches = match c {
        CC::Derived => 1,
        CC::Register => {
            let bb = x.b.clone();
            cr::write_guarded(&mut x.w, &bb, "g1", "done", "approver").expect("g1 register");
            2
        }
    };
    let writes = x.w.ops("w").len() - n0;
    let ex = x.explain("w");
    let st = x.st();
    su.emit(Check::measure("S-52.d", "after-resolution",
        json!({"t8_ready": true, "reason": "approved", "g1_class": "done"}),
        json!({"t8_ready": ready_has(&ex, "t8"), "reason": st.nodes[&g1.id].props.get("gate_result:human").and_then(|v| v.get("detail")), "g1_class": x.cls("g1")}))
        .detail(json!({"apply_batches": batches, "cost": x.cost("resolve g1 (class follows)", writes)}))
        .note(match c {
            CC::Derived => "done derived from the resolved gate's status; nothing stored",
            CC::Register => "COST: the shipped gate.resolve builtin cannot be coupled, so the register needs a SECOND, non-atomic batch (a crash between them leaves g1 closed with register to-do)",
        }));
}

pub fn s53(su: &mut Suite, c: CC) {
    let mut x = X::issue(c, "s53");
    x.go("t1", T::Close(Some("won't fix")), "alice").unwrap();
    x.pd_set(Base::P, "t7", Some("Excluded"), "curator");
    let t9 = x.w.hex("t9");
    x.w.node(NodeCommand::Rm(RmArgs {
        id: t9,
        yes: true,
        by: None,
    }))
    .unwrap();
    let pol = Pol::default1("w", None, false, false, false);
    let def = x.pd_list(Base::P, &pol);
    let rec = x.pd_list(Base::P, &Pol::record("w", None, false));
    let st = x.st();
    let t1 = x.w.hex("t1");
    let p1 = x.pd_part(Base::P, "t1");
    su.emit(Check::measure("S-53.a", "close-with-reason",
        json!({"in_record": true, "close_reason": "won't fix", "tombstoned": false, "class": "done", "participation": "Included"}),
        json!({"in_record": has(&rec, "t1"), "close_reason": st.nodes[&t1].close_reason, "tombstoned": st.nodes[&t1].tombstoned, "class": x.cls("t1"), "participation": p1["participation"]}))
        .detail(json!({"base": Base::P.name()})));
    let p7 = x.pd_part(Base::P, "t7");
    su.emit(Check::measure("S-53.b", "t7-excluded-while-open",
        json!({"in_default": false, "status": "open", "in_record_on_request": true, "class": "to-do"}),
        json!({"in_default": has(&def, "t7"), "status": st.nodes[&x.w.hex("t7")].eff, "in_record_on_request": has(&rec, "t7"), "class": x.cls("t7")}))
        .detail(json!({"base": Base::P.name(), "t7": p7})));
    let c9 = x.class("t9");
    let in_any = [
        pol.clone(),
        Pol::record("w", None, true),
        Pol::default1("w", None, true, true, true),
    ]
    .iter()
    .any(|p| has(&x.pd_list(Base::P, p), "t9"));
    su.emit(
        Check::measure(
            "S-53.c",
            "tombstone-t9",
            json!({"t9_in_any_listing": false, "t9_class": null}),
            json!({"t9_in_any_listing": in_any, "t9_class": c9["class"]}),
        )
        .detail(json!({"t9": c9})),
    );
    let triple = |x: &mut X, l: &str| -> String {
        let cl = x.class(l);
        let p = x.pd_part(Base::P, l);
        canonical(&json!([
            cl["class"],
            p["participation"],
            cl["source"].as_str().unwrap_or("").starts_with("existence")
        ]))
    };
    let t: BTreeSet<String> = ["t1", "t7", "t9"]
        .iter()
        .map(|l| triple(&mut x, l))
        .collect();
    su.emit(Check::measure("S-53.d", "distinguishability",
        json!({"distinguishable": true, "close_mapped_to_excluded_or_tombstone": false}),
        json!({"distinguishable": t.len() == 3, "close_mapped_to_excluded_or_tombstone": p1["participation"] == "Excluded" || st.nodes[&t1].tombstoned}))
        .detail(json!({"triples": t}))
        .note("(class, participation, existence) differ for completion (done, Included), exclusion (to-do, Excluded) and removal (no class, tombstoned)"));
}

pub fn s54(su: &mut Suite, c: CC) {
    let mut x = X::issue(c, "s54");
    x.w.app_create("t12", "create", &[("title", "t12")], None);
    x.w.edge_ok("wf1", "t12", "e1", "waits-for", &[]);
    let sink = x.w.sink(false);
    let ex0 = x.explain("w");
    let n0 = x.w.ops("w").len();
    for l in ["t6", "t7"] {
        x.go(l, T::Close(None), "alice").unwrap();
    }
    let e1 = x.w.hex("e1");
    let ex1 = x.explain("w");
    su.emit(
        Check::measure("S-54.a", "no-auto-close",
            json!({"e1_status": "open", "e1_class": "to-do", "effects": {"close": 2, "gate_resolved": 0}}),
            json!({"e1_status": x.st().nodes[&e1].eff, "e1_class": x.cls("e1"), "effects": sink.json()}))
            .control("NC-17-1", json!({"e1_status": "closed", "e1_class": "done", "effects": {"close": 3, "gate_resolved": 0}})),
    );
    let e1id = x.w.nid("e1");
    let e1_writes =
        x.w.ops("w")
            .iter()
            .skip(n0)
            .filter(|i| i.target == e1id)
            .count();
    su.emit(Check::measure("S-54.b", "derived-readiness-fact-only",
        json!({"t12_ready_before": false, "t12_ready_after": true, "e1_writes": 0}),
        json!({"t12_ready_before": ready_has(&ex0, "t12"), "t12_ready_after": ready_has(&ex1, "t12"), "e1_writes": e1_writes}))
        .note("'all children terminal' exists only as the library readiness fact; neither candidate writes or derives a container class from its children"));
    let c0 = sink.total();
    x.w.rebuild();
    su.emit(Check::measure("S-54.c", "rebuild-no-e1-transition",
        json!({"e1_status": "open", "e1_class": "to-do", "rebuild_effects": 0}),
        json!({"e1_status": x.st().nodes[&e1].eff, "e1_class": x.cls("e1"), "rebuild_effects": sink.total() - c0})));
    let res = x.go("e1", T::Close(None), "alice");
    let (_, ev) = x.events("w", "e1");
    su.emit(Check::measure("S-54.d", "explicit-close",
        json!({"ok": true, "status": "closed", "class": "done", "boundary": ["to-do->done"]}),
        json!({"ok": res.is_ok(), "status": x.st().nodes[&e1].eff, "class": x.cls("e1"), "boundary": arrows(&ev)})));
}

pub fn s55(su: &mut Suite, c: CC) {
    let mut x = X::issue(c, "s55");
    let res = x.go("t4", T::Close(None), "alice");
    let d1 = x.w.hex("d1");
    let d1_kept =
        x.w.ops("w")
            .iter()
            .any(|i| matches!(&i.op, Op::EdgeAdd(e) if e.id.to_hex() == d1));
    let t4 = x.w.hex("t4");
    su.emit(Check::measure("S-55.a", "close-without-guard",
        json!({"ok": true, "status": "closed", "d1_history_retained": true, "t4_class": "done"}),
        json!({"ok": res.is_ok(), "status": x.st().nodes[&t4].eff, "d1_history_retained": d1_kept, "t4_class": x.cls("t4")}))
        .note("a class is not an ordering guard: t4 is done while its blocker t2 is to-do"));
    su.emit(Check::unsupported("S-55.b", "declared-guard", LIB, json!({"refused_by_declared_guard": true}), json!({"refused_by_declared_guard": false}))
        .note("classes add no write guard on transitions; an ordering guard is a proposed AppSpec contract (3.1)"));
    su.emit(
        Check::unsupported(
            "S-55.c",
            "rule-source",
            LIB,
            json!({"rule": "app-declared"}),
            json!({"rule": null}),
        )
        .note("no guard to attribute"),
    );
}

// ================================================================ F-18

pub fn s56(su: &mut Suite, c: CC) {
    let mut x = X::issue(c, "s56");
    let g1 = x.w.hex("g1");
    x.w.app(
        "resolve",
        &[("gate", &g1), ("reason", "approved")],
        Some("approver"),
    )
    .unwrap();
    if c == CC::Register {
        let bb = x.b.clone();
        cr::write_guarded(&mut x.w, &bb, "g1", "done", "approver").unwrap();
    }
    x.go("t1", T::Status("in_progress"), "alice").unwrap();
    x.go("t1", T::Close(None), "alice").unwrap();
    let sink = x.w.sink(false);
    x.w.rebuild();
    let ev_hist = x.events("w", "t1").1.len() + x.events("w", "g1").1.len();
    su.emit(Check::measure("S-56.a", "rebuild-zero-effects", json!({"effects": 0}), json!({"effects": sink.total()}))
        .detail(json!({"history_closes": x.w.ops("w").iter().filter(|i| matches!(i.op, Op::Close { .. })).count(), "class_events_in_history": ev_hist}))
        .control("NC-18-1", json!({"effects": 1})));
    // Two git replicas; B makes class-crossing transitions; sync both ways.
    let a = fx_issue(&format!("{}-s56-git-a", c.tag()), Backend::Git, "a");
    let mut ra = X::new(c, a, b_w());
    let sa = ra.w.sink(false);
    let rd = scratch(&format!("{}-s56-remote", c.tag()));
    let remote = rd.join("remote.git");
    GitJournal::init_bare(&remote).unwrap();
    let remote = remote.to_str().unwrap().to_string();
    GitJournal::open(&ra.w.path)
        .unwrap()
        .sync(&remote)
        .expect("sync a");
    let bdir = scratch(&format!("{}-s56-git-b", c.tag()));
    let bpath = bdir.join("pim.git");
    GitJournal::init_bare(&bpath).unwrap();
    GitJournal::open(&bpath)
        .unwrap()
        .sync(&remote)
        .expect("sync b pull");
    let bw = W::open(
        &bpath,
        Backend::Git,
        "w",
        "b",
        ra.w.l.clone(),
        ra.w.edges.clone(),
    );
    let mut rb = X::raw(c, bw, b_w());
    let sb = rb.w.sink(false);
    rb.w.rebuild();
    rb.go("t2", T::Claim, "bob").unwrap();
    let sb_after = sb.total();
    GitJournal::open(&bpath)
        .unwrap()
        .sync(&remote)
        .expect("sync b push");
    GitJournal::open(&ra.w.path)
        .unwrap()
        .sync(&remote)
        .expect("sync a pull");
    ra.w.rebuild();
    rb.w.rebuild();
    let (fa, fb) = (ra.w.fp(), rb.w.fp());
    su.emit(Check::measure("S-56.b", "sync-rebuild-zero-effects",
        json!({"effects_a": 0, "effects_b": 0, "b_class_arrived_at_a": "in-progress", "converged": true}),
        json!({"effects_a": sa.total(), "effects_b": sb.total(), "b_class_arrived_at_a": ra.cls("t2"), "converged": fa.1 == fb.1}))
        .detail(json!({"b_effects_from_its_own_writes": sb_after})));
    let synced_events = ra.events("w", "t2").1;
    let t5 = ra.w.hex("t5");
    ra.w.use_ns("w");
    ra.w.app("close", &[("id", &t5)], None).unwrap();
    su.emit(
        Check::measure(
            "S-56.c",
            "new-local-close",
            json!({"effects": {"close": 1, "gate_resolved": 0}}),
            json!({"effects": sa.json()}),
        )
        .note("measured on git replica A after sync+rebuild"),
    );
    su.emit(Check::measure("S-56.d", "class-event-folds-zero-effects",
        json!({"class_events_folded_nonzero": true, "synced_class_events": 1, "effects_during_fold_rebuild_sync": 0}),
        json!({"class_events_folded_nonzero": ev_hist > 0, "synced_class_events": synced_events.len(), "effects_during_fold_rebuild_sync": sink.total() + sb.total() + sa.total().saturating_sub(1)}))
        .detail(json!({"synced": synced_events}))
        .note(match c {
            CC::Derived => "derived class events exist only on read; folding, rebuilding and syncing the transitions that cause them dispatches nothing",
            CC::Register => "register writes are plain property writes: no event type exists for them, so folding/rebuilding/syncing them dispatches nothing",
        }));
}

pub fn s57(su: &mut Suite, c: CC) {
    let mut x = X::issue(c, "s57");
    let sink = x.w.sink(false);
    let before = x.w.fp();
    let t1 = x.w.nid("t1");
    let mut muts = vec![Mutation::on(t1, Op::Close { reason: None })];
    if c == CC::Register {
        muts.push(Mutation {
            target: Some(t1),
            by: Some(ActorId::new("alice")),
            op: Op::Set {
                field: cr::REG.into(),
                value: json!("done"),
            },
        });
    }
    muts.push(Mutation::on(
        t1,
        Op::Set {
            field: "status".into(),
            value: json!("bogus"),
        },
    ));
    let res = x.w.apply("w", muts);
    let after = x.w.fp();
    su.emit(Check::measure("S-57.a", "refused",
        json!({"refused": true, "error": {"code": "appspec_violation", "rule": "unknown_status"}}),
        json!({"refused": res.is_err(), "error": res.as_ref().err().map(err_json)}))
        .note(match c { CC::Derived => "C-derived adds nothing to the batch", CC::Register => "the batch included the coupled register write" }));
    su.emit(Check::measure(
        "S-57.b",
        "zero-effects",
        json!({"effects": 0}),
        json!({"effects": sink.total()}),
    ));
    su.emit(Check::measure(
        "S-57.c",
        "unchanged",
        json!({"journal_equal": true, "projection_equal": true, "class": "to-do"}),
        json!({"journal_equal": before.0 == after.0, "projection_equal": before.1 == after.1, "class": x.cls("t1")}),
    ));
}

pub fn s58(su: &mut Suite, c: CC) {
    let mut x = X::issue(c, "s58");
    let sink = x.w.sink(true);
    let res = x.go("t1", T::Close(None), "alice");
    let failures = pim_app::with_store!(x.w.cx.opened(), s => s.trigger_failures().len());
    let st = x.w.show("t1").unwrap()["effective_status"].clone();
    su.emit(Check::measure("S-58.a", "post-commit-dispatch",
        json!({"apply_ok": true, "t1_status": "closed", "class": "done", "effect_calls": 1, "recorded_failures": 1}),
        json!({"apply_ok": res.is_ok(), "t1_status": st, "class": x.cls("t1"), "effect_calls": sink.close(), "recorded_failures": failures}))
        .note("the class (derived or register) is committed with the close; the failing effect is the shipped Close trigger"));
    let c0 = sink.total();
    x.w.rebuild();
    su.emit(Check::measure(
        "S-58.b",
        "replay-does-not-rerun",
        json!({"rerun_calls": 0}),
        json!({"rerun_calls": sink.total() - c0}),
    ));
    su.emit(Check::measure("S-58.c", "delivery-guarantee",
        json!({"observed": "at-most-once in-process dispatch, no durable intent", "claims_exactly_once": false, "class_event_effects": 0}),
        json!({"observed": if sink.total() - c0 == 0 && failures == 1 { "at-most-once in-process dispatch, no durable intent" } else { "other" }, "claims_exactly_once": false, "class_event_effects": sink.total() - 1}))
        .note("neither candidate binds an effect to a class event or claims a delivery guarantee beyond the library's"));
    su.emit(
        Check::unsupported(
            "S-58.d",
            "durable-intent",
            LIB,
            json!({"undelivered_intent_query": true}),
            json!({"undelivered_intent_query": false}),
        )
        .note("no durable effect-intent record or query in the library; classes add none"),
    );
}
