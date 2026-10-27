//! Participation scenarios F-09..F-18 (S-25..S-58) for candidates P and D
//! (layer `candidate-model`). Same conventions as `scen_a.rs`.
//!
//! Merge scenarios fork two SQLite replicas from one journal prefix and
//! deliver both arrival orders to fresh observers (bounded; non-exhaustive
//! per scenarios.json `conflict_pairs_non_exhaustiveness`). Registers and
//! overrides are ordinary properties, so they merge by the library's
//! per-field LWW on (lamport, replica) - measured, not assumed.
//!
//! MIT, James Dixson.

use std::collections::{BTreeMap, BTreeSet};

use pim_app::dag::{EdgeCommand, EdgeRmArgs, LabelCommand, LabelRmArgs};
use pim_app::node::{CloseArgs, NodeCommand, ReopenArgs, RmArgs};
use pim_core::appspec::readiness::{gate_resolved, readiness_with};
use pim_core::{AppSpec, Iota, Journal, NodeId, Op, Projection, Store};
use pim_git::GitJournal;
use pim_plan008_probes::{Check, Suite, canonical, projection_fp, scratch, store_fp, strip_time};
use pim_sqlite::SqliteJournal;
use serde_json::{Value, json};

use crate::cand::*;
use crate::common::*;
use crate::fixture::*;
use crate::scen_a::{LIB, NOTP, TECH};

type Obs = Store<SqliteJournal>;

fn obs_part(r: &R, o: &Obs, l: &str) -> Value {
    let st = Snap::read(o.projection());
    r.c.part(&st, &r.b, &r.w.hex(l))["participation"].clone()
}

fn obs_list(r: &R, o: &Obs, pol: &Pol) -> Vec<String> {
    let st = Snap::read(o.projection());
    r.w.l.names(r.c.list(&st, &r.b, pol, None, false))
}

fn obs_ready(o: &Obs, id: &NodeId) -> bool {
    readiness_with(&issue(), o.projection(), &ns("w"), &gate_resolved).is_ready(id)
}

fn eff(o: &Obs, id: &NodeId) -> String {
    o.get(id)
        .map(|n| AppSpec::effective_status(n).to_string())
        .unwrap_or_default()
}

/// Wrap an already-forked replica as an R of candidate `c`.
fn wrap(c: Cand, w: W) -> R {
    R::new(c, w, b_w())
}

// ================================================================ F-09

pub fn s25(su: &mut Suite, c: Cand) {
    let (mut a, mut b, _) = fork(&format!("{}-s25", c.name()));
    let t1 = a.hex("t1");
    a.app("claim", &[("id", &t1)], Some("alice")).unwrap();
    b.app("claim", &[("id", &t1)], Some("bob")).unwrap();
    let (oab, _, sab) = observe(&format!("{}-s25-ab", c.name()), &[&a.path, &b.path]);
    let (oba, _, sba) = observe(&format!("{}-s25-ba", c.name()), &[&b.path, &a.path]);
    let id = a.nid("t1");
    let r = wrap(c, a);
    let wab = prop(&oab, &id, "assignee");
    let wba = prop(&oba, &id, "assignee");
    su.emit(Check::measure("S-25.a", "converged-claim",
        json!({"projections_identical": true, "participation_identical": true, "same_winner": true, "status": "in_progress"}),
        json!({"projections_identical": projection_fp(oab.projection()) == projection_fp(oba.projection()), "participation_identical": obs_part(&r, &oab, "t1") == obs_part(&r, &oba, "t1"), "same_winner": wab == wba, "status": eff(&oab, &id)}))
        .detail(json!({"winner": wab, "rule": "library MergeTable LWW per prop by (lamport, replica)", "t1_participation": obs_part(&r, &oab, "t1")}))
        .control("NC-09-1", json!({"projections_identical": true, "participation_identical": true, "same_winner": false, "status": "in_progress"})));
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
    let mut a = r.w;
    let bpath = b.path.clone();
    ship_sqlite(&bpath, &a.path);
    a.rebuild();
    let carol = a.app("claim", &[("id", &t1)], Some("carol"));
    su.emit(Check::measure("S-25.d", "refusal-local-only",
        json!({"observer_effects": 0, "local_claim_after_merge": "conflict"}),
        json!({"observer_effects": sab.total() + sba.total(), "local_claim_after_merge": carol.as_ref().err().map(|e| e.code())}))
        .note("P/D add no state to a claim; the refusal is the shipped pre-apply check"));
}

pub fn s26(su: &mut Suite, c: Cand) {
    let (mut a, _b, _) = fork(&format!("{}-s26", c.name()));
    let t1 = a.hex("t1");
    a.app("claim", &[("id", &t1)], Some("alice")).unwrap();
    let (mut o, p, sink) = observe(&format!("{}-s26", c.name()), &[&a.path]);
    let r = wrap(c, a);
    let pol = Pol::default1("w", None, false, false, false);
    let fp0 = store_fp(&o);
    let v0 = obs_list(&r, &o, &pol);
    let claim: Vec<Iota> = SqliteJournal::open(&r.w.path)
        .unwrap()
        .replay(&ns("w"))
        .unwrap()
        .into_iter()
        .filter(|i| i.replica.as_str() == "a")
        .collect();
    let dup = SqliteJournal::open(&p).unwrap().append(&ns("w"), &claim);
    o.rebuild().unwrap();
    let fp1 = store_fp(&o);
    let v1 = obs_list(&r, &o, &pol);
    su.emit(Check::measure("S-26.a", "duplicate-recognised",
        json!({"duplicate_append": "conflict", "journal_unchanged": true}),
        json!({"duplicate_append": dup.as_ref().err().map(|e| e.code()), "journal_unchanged": fp0.0 == fp1.0}))
        .note("duplicate recognised by iota identity (stamp) at append"));
    su.emit(Check::measure(
        "S-26.b",
        "projection-and-listing-identical",
        json!({"projection_equal": true, "default_listing_equal": true}),
        json!({"projection_equal": fp0.1 == fp1.1, "default_listing_equal": v0 == v1}),
    ));
    su.emit(
        Check::measure(
            "S-26.c",
            "no-extra-effects",
            json!({"effects": 0}),
            json!({"effects": sink.total()}),
        )
        .control("NC-09-2", json!({"effects": 1})),
    );
}

pub fn s27(su: &mut Suite, c: Cand) {
    let mut r = R::issue(c, "s27");
    let sink = r.w.sink(false);
    let t1 = r.w.hex("t1");
    r.w.app("claim", &[("id", &t1)], Some("alice")).unwrap();
    let (j0, _) = r.w.fp();
    let pol = Pol::default1("w", None, false, false, false);
    let v0 = (r.list(&pol, None), r.part("t1"));
    let n0 = strip_time(&serde_json::to_value(r.w.proj().get(&r.w.nid("t1")).unwrap()).unwrap());
    r.w.app("claim", &[("id", &t1)], Some("alice")).unwrap();
    let (j1, _) = r.w.fp();
    let v1 = (r.list(&pol, None), r.part("t1"));
    let n1 = strip_time(&serde_json::to_value(r.w.proj().get(&r.w.nid("t1")).unwrap()).unwrap());
    su.emit(Check::measure(
        "S-27.a",
        "retry-distinct-op",
        json!({"retry_entries": 2}),
        json!({"retry_entries": j1.len - j0.len}),
    ));
    su.emit(Check::measure(
        "S-27.b",
        "state-unchanged",
        json!({"node_state_equal": true, "listing_and_participation_equal": true}),
        json!({"node_state_equal": n0 == n1, "listing_and_participation_equal": v0 == v1}),
    ));
    su.emit(Check::measure(
        "S-27.c",
        "no-events",
        json!({"effects": 0, "participation_records": 0}),
        json!({"effects": sink.total(), "participation_records": (v0.1 != v1.1) as usize}),
    ));
}

pub fn s28(su: &mut Suite, c: Cand) {
    let (mut a, mut b, _) = fork(&format!("{}-s28", c.name()));
    let sa = a.sink(false);
    let sb = b.sink(false);
    let t2 = a.hex("t2");
    a.app("close", &[("id", &t2)], Some("alice")).unwrap();
    b.update("t2", Some("in_progress"), &[], Some("bob"))
        .unwrap();
    let (oab, _, s1) = observe(&format!("{}-s28-ab", c.name()), &[&a.path, &b.path]);
    let (oba, _, s2) = observe(&format!("{}-s28-ba", c.name()), &[&b.path, &a.path]);
    let id = a.nid("t2");
    let t4 = a.nid("t4");
    let r = wrap(c, a);
    su.emit(Check::measure("S-28.a", "converged-status",
        json!({"ab": "closed", "ba": "closed", "participation_identical": true}),
        json!({"ab": eff(&oab, &id), "ba": eff(&oba, &id), "participation_identical": obs_part(&r, &oab, "t2") == obs_part(&r, &oba, "t2")}))
        .detail(json!({"rule": "library: core close register outranks props.status", "t2_participation": obs_part(&r, &oab, "t2")})));
    let losing: Vec<Value> = oab
        .journal()
        .replay(&ns("w"))
        .unwrap()
        .iter()
        .filter(|i| i.target == id && i.replica.as_str() == "b")
        .map(|i| json!({"op": op_tag(&i.op), "by": i.by.as_ref().map(|x| x.as_str())}))
        .collect();
    su.emit(
        Check::measure(
            "S-28.b",
            "losing-transition-retained",
            json!({"b_writes": [{"op": "set", "by": "bob"}]}),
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
    su.emit(Check::measure("S-28.d", "event-order-separate",
        json!({"local_a": {"close": 1, "gate_resolved": 0}, "local_b": {"close": 0, "gate_resolved": 0}, "observer_ab": 0, "observer_ba": 0}),
        json!({"local_a": sa.json(), "local_b": sb.json(), "observer_ab": s1.total(), "observer_ba": s2.total()})));
}

pub fn s29(su: &mut Suite, c: Cand) {
    let (a, mut b, _) = fork(&format!("{}-s29", c.name()));
    let mut ra = wrap(c, a);
    ra.excl("t1", "curator");
    let t1 = b.hex("t1");
    b.app("close", &[("id", &t1)], Some("bob")).unwrap();
    let (oab, _, _) = observe(&format!("{}-s29-ab", c.name()), &[&ra.w.path, &b.path]);
    let (oba, _, _) = observe(&format!("{}-s29-ba", c.name()), &[&b.path, &ra.w.path]);
    let pol = Pol::default1("w", None, false, false, false);
    let mem = |o: &Obs| has(&obs_list(&ra, o, &pol), "t1");
    su.emit(Check::measure("S-29.a", "converged-default-membership",
        json!({"ab": false, "ba": false, "participation_ab": "Excluded", "participation_ba": "Excluded"}),
        json!({"ab": mem(&oab), "ba": mem(&oba), "participation_ab": obs_part(&ra, &oab, "t1"), "participation_ba": obs_part(&ra, &oba, "t1")}))
        .note("the exclusion (a property) and the close (core register) touch different registers: both survive in both orders"));
    let id = ra.w.nid("t1");
    su.emit(Check::measure(
        "S-29.b",
        "converged-status",
        json!({"ab": "closed", "ba": "closed"}),
        json!({"ab": eff(&oab, &id), "ba": eff(&oba, &id)}),
    ));
    let key = c.key();
    let hist = |o: &Obs| -> Value {
        json!(
            o.journal()
                .replay(&ns("w"))
                .unwrap()
                .iter()
                .filter(|i| i.target == id
                    && (matches!(i.op, Op::Close { .. })
                        || matches!(&i.op, Op::Set { field, .. } if field == key)))
                .map(|i| json!({"op": op_tag(&i.op), "by": i.by.as_ref().map(|x| x.as_str())}))
                .collect::<Vec<_>>()
        )
    };
    let exp = json!([{"op": "set", "by": "curator"}, {"op": "close", "by": "bob"}]);
    let norm = |v: Value| -> Value {
        let mut a: Vec<Value> = v.as_array().unwrap().clone();
        a.sort_by_key(canonical);
        json!(a)
    };
    su.emit(
        Check::measure(
            "S-29.c",
            "both-decisions-retained",
            json!({"ab": norm(exp.clone()), "ba": norm(exp)}),
            json!({"ab": norm(hist(&oab)), "ba": norm(hist(&oba))}),
        )
        .note(TECH),
    );
    // Register-vs-register conflict (candidate cost, reported as a variant).
    let (a2, b2, _) = fork(&format!("{}-s29-rr", c.name()));
    let mut x = wrap(c, a2);
    let mut y = wrap(c, b2);
    x.excl("t1", "alice");
    y.incl("t1", "bob");
    let (o1, _, _) = observe(&format!("{}-s29-rr-ab", c.name()), &[&x.w.path, &y.w.path]);
    let (o2, _, _) = observe(&format!("{}-s29-rr-ba", c.name()), &[&y.w.path, &x.w.path]);
    let v1 = obs_part(&x, &o1, "t1");
    let v2 = obs_part(&x, &o2, "t1");
    let writes = o1
        .journal()
        .replay(&ns("w"))
        .unwrap()
        .iter()
        .filter(|i| matches!(&i.op, Op::Set { field, .. } if field == key))
        .count();
    su.emit(Check::measure("S-29.a", "concurrent-decisions-converge",
        json!({"identical_in_both_orders": true, "both_decisions_retained_in_history": true}),
        json!({"identical_in_both_orders": v1 == v2, "both_decisions_retained_in_history": writes == 2}))
        .detail(json!({"winner": v1, "rule": "library per-field LWW on (lamport, replica); equal lamports -> replica b wins"}))
        .variant("decision-conflict")
        .note(match c {
            Cand::P => "COST: two users' concurrent explicit register writes on the same node converge deterministically, but the loser's decision is silently overridden in the projection (retained only in history); no conflict is surfaced",
            Cand::D => "COST: concurrent explicit overrides converge by LWW; the losing override is silently dropped from the projection (history only); no conflict is surfaced",
        }));
}

pub fn s30(su: &mut Suite, c: Cand) {
    let _ = c;
    su.emit(
        Check::unsupported(
            "S-30.a",
            "class-register-vs-state",
            NOTP,
            json!({"converged_identical": true, "register_write": "done"}),
            json!({"converged_identical": null, "register_write": null}),
        )
        .note("P/D have no class register; CP-06 is a C conflict (Issue 2.3)"),
    );
    su.emit(Check::unsupported(
        "S-30.b",
        "invalid-combination",
        NOTP,
        json!({"invalid_combination_detected_or_prevented": true}),
        json!({"invalid_combination_detected_or_prevented": null}),
    ));
    su.emit(Check::unsupported("S-30.c", "derived-class-unrepresentable", NOTP,
        json!({"unrepresentable_by_construction": true}), json!({"unrepresentable_by_construction": null}))
        .note(match c { Cand::P => "P has no derived anything", Cand::D => "D derives PARTICIPATION, not a progress class; the analogous D property (a derived value cannot disagree with its mapping) does not hold for overrides, which may disagree by design" }));
}

pub fn s31(su: &mut Suite, c: Cand) {
    let (mut a, b, _) = fork(&format!("{}-s31", c.name()));
    let t4 = a.hex("t4");
    let d1 = a.hex("d1");
    pim_app::dag::run_edge_in(
        &EdgeCommand::Rm(EdgeRmArgs {
            from: t4,
            edge: d1.clone(),
            by: Some("alice".into()),
        }),
        &mut a.cx,
    )
    .unwrap();
    let mut rb = wrap(c, b);
    rb.set_edge("d1", Some("Excluded"), "bob").unwrap();
    let (oab, _, _) = observe(&format!("{}-s31-ab", c.name()), &[&a.path, &rb.w.path]);
    let (oba, _, _) = observe(&format!("{}-s31-ba", c.name()), &[&rb.w.path, &a.path]);
    let (ob, _, _) = observe(&format!("{}-s31-b", c.name()), &[&rb.w.path]);
    let field = format!("{}{d1}", c.edge_prefix());
    let t4n = a.nid("t4");
    let state = |o: &Obs| -> Value {
        let n = o.get(&t4n).unwrap();
        json!({"d1_present": n.edges_out.iter().any(|e| e.id.to_hex() == d1), "exclusion_record_retained": n.props.get(&field).cloned().unwrap_or(Value::Null) == json!("Excluded")})
    };
    su.emit(Check::measure("S-31.a", "converged-edge-state",
        json!({"ab": {"d1_present": false, "exclusion_record_retained": true}, "ba": {"d1_present": false, "exclusion_record_retained": true}}),
        json!({"ab": state(&oab), "ba": state(&oba)}))
        .note("COST: the edge exclusion survives as a DANGLING register/override on the host node t4 after d1's removal (no edge-level lifecycle for registers)"));
    su.emit(Check::measure("S-31.b", "t4-ready-by-removal-only",
        json!({"ab": true, "ba": true, "exclusion_only": false}),
        json!({"ab": obs_ready(&oab, &t4n), "ba": obs_ready(&oba, &t4n), "exclusion_only": obs_ready(&ob, &t4n)}))
        .note("an observer receiving only B's edge exclusion still has t4 blocked"));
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

pub fn s32(su: &mut Suite, c: Cand) {
    let mut r = R::issue(c, "s32");
    r.w.update("t1", Some("blocked"), &[], None).unwrap();
    let k0 = r.w.lamport();
    let sink = r.w.sink(false);
    let wfp0 = r.w.ns_fp("w");
    let p_before = r.part("t1");
    let cfg0 = r.w.ops("_config").len();
    let (out, h2) = rebind(&mut r.w, "issue-v2x.toml", ISSUE_V2X, "rebinder");
    if !h2.is_empty() {
        r.w.l.add("H2", &h2);
    }
    let cfg: Vec<Value> =
        r.w.ops("_config")
            .into_iter()
            .skip(cfg0)
            .map(|i| json!({"op": op_tag(&i.op), "by": i.by.as_ref().map(|x| x.as_str())}))
            .collect();
    r.w.use_ns("w");
    let wfp1 = r.w.ns_fp("w");
    su.emit(Check::measure("S-32.a", "rebind-recorded",
        json!({"rebind": {"import": "ok", "bind": null}, "recorded_in_journal": true, "actor": "rebinder"}),
        json!({"rebind": out, "recorded_in_journal": !cfg.is_empty(), "actor": if cfg.iter().all(|x| x["by"] == "rebinder") { "rebinder" } else { "mixed" }})));
    let st = r.st();
    let stamp = |l: &str| {
        r.w.l.name(
            st.nodes[&r.w.hex(l)]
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
    r.b = [bind("w", "H2", AppSpec::from_toml(ISSUE_V2X).unwrap())]
        .into_iter()
        .collect();
    let p_after = r.part("t1");
    su.emit(Check::unsupported("S-32.c", "class-now", NOTP,
        json!({"class": "in-progress", "kind": "mapping-induced-reclassification", "node_write": false}),
        json!({"class": null, "kind": null, "node_write": wfp0 != wfp1}))
        .detail(json!({"t1_participation_before_rebind": p_before, "t1_participation_after_rebind": p_after}))
        .note(match c { Cand::P => "P registers are spec-independent: the rebind changes no participation", Cand::D => "D re-derives t1 under D-MAP-H2 (blocked -> Included, unchanged) with no node write" }));
    let pk0 = as_of(&mut r.w, "w", k0);
    let hist = |b: Binds, name: &str| -> Value {
        let st = Snap::read(&pk0);
        json!({"participation": c.part(&st, &b, &r.w.hex("t1")), "interpretation": name})
    };
    let i = hist(b_w(), "H1/D-MAP-H1 (historical spec) at lamport<=K0");
    let ii = hist(
        [bind("w", "H2", AppSpec::from_toml(ISSUE_V2X).unwrap())]
            .into_iter()
            .collect(),
        "H2/D-MAP-H2 (current spec) at lamport<=K0",
    );
    su.emit(Check::unsupported("S-32.d", "historical-class", NOTP,
        json!({"i": "to-do", "ii": "in-progress"}), json!({"i": null, "ii": null}))
        .detail(json!({"historical_participation_i": i, "historical_participation_ii": ii}))
        .note("historical CLASS is C; detail shows the candidate's historical PARTICIPATION at K0 under both named interpretations (probe technique)"));
    su.emit(Check::unsupported("S-32.e", "rebind-effects", LIB, json!({"effects": 0}), json!({"effects": sink.total()}))
        .detail(json!({"events": sink.events(), "candidate_recomputation_effects": 0}))
        .note("candidate re-derivation is a pure evaluation (0 effects); the shipped `app bind` itself dispatches one Close event (isolation.md mismatch 6)"));
}

pub fn s33(su: &mut Suite, c: Cand) {
    let mut r = R::issue(c, "s33");
    r.w.update("t2", Some("deferred"), &[], None).unwrap();
    let wfp0 = r.w.ns_fp("w");
    let t2_0 = strip_time(&serde_json::to_value(r.w.proj().get(&r.w.nid("t2")).unwrap()).unwrap());
    let (out, _) = rebind(&mut r.w, "issue-v3x.toml", ISSUE_V3X, "rebinder");
    r.w.use_ns("w");
    r.b = [bind("w", "H3", AppSpec::from_toml(ISSUE_V3X).unwrap())]
        .into_iter()
        .collect();
    let wfp1 = r.w.ns_fp("w");
    let t2_1 = strip_time(&serde_json::to_value(r.w.proj().get(&r.w.nid("t2")).unwrap()).unwrap());
    let pt2 = r.part("t2");
    match c {
        Cand::P => su.emit(Check::unsupported("S-33.a", "t2-undeclared-status-diagnostic",
            "by-design (P registers are spec-independent; P derives nothing from status, so it has no status-declaration diagnostic)",
            json!({"diagnostic": "status not declared by current spec", "data_rewritten": false}),
            json!({"diagnostic": null, "data_rewritten": t2_0 != t2_1}))
            .detail(json!({"t2": pt2, "rebind": out}))),
        Cand::D => su.emit(Check::measure("S-33.a", "t2-undeclared-status-diagnostic",
            json!({"diagnostic": ["unmapped: status deferred of kind task not in D-MAP-H3; status not declared by the current spec"], "data_rewritten": false}),
            json!({"diagnostic": pt2["diagnostics"], "data_rewritten": t2_0 != t2_1}))
            .detail(json!({"t2": pt2, "rebind": out}))),
    }
    let x = r.explain("w");
    let work = r.list(&Pol::default1("w", None, false, false, false), None);
    su.emit(Check::measure("S-33.b", "t2-treatment-stated",
        json!({"t2_participation": "Included", "t2_source": match c { Cand::P => "default-by-absence", Cand::D => "D-UNMAPPED default" }, "t2_in_default": true, "t4_blockers": [{"node": "t2", "edge": "d1", "type": "blocks", "reason": "unsatisfied - t2 not in done statuses"}]}),
        json!({"t2_participation": pt2["participation"], "t2_source": pt2["source"], "t2_in_default": has(&work, "t2"), "t4_blockers": blockers(&x, "t4")}))
        .note("stated treatment: participation by the candidate's declared default (D adds the unmapped diagnostic), unsatisfied for readiness (library); never re-mapped to another status"));
    su.emit(Check::measure(
        "S-33.c",
        "rebind-writes-nothing-to-t2",
        json!({"namespace_w_journal_unchanged": true}),
        json!({"namespace_w_journal_unchanged": wfp0 == wfp1}),
    ));
}

pub fn s34(su: &mut Suite, c: Cand) {
    let mut r = R::issue(c, "s34");
    r.incl("t1", "curator");
    r.w.update("t2", Some("deferred"), &[], Some("planner"))
        .unwrap();
    let pol1 = Pol::default1("w", None, false, false, false);
    let before = (
        has(&r.list(&pol1, None), "t1"),
        has(&r.list(&pol1, None), "t2"),
    );
    let wfp0 = r.w.ns_fp("w");
    // The switch POL-ISSUE-DEFAULT-1 -> -2.
    let pol_after = match c {
        Cand::P => Pol::default2("w", None),
        Cand::D => {
            let (out, h2) = rebind(&mut r.w, "issue-v2x.toml", ISSUE_V2X, "rebinder");
            assert!(out["bind"].is_null(), "rebind failed: {out}");
            r.w.l.add("H2", &h2);
            r.w.use_ns("w");
            r.b = [bind("w", "H2", AppSpec::from_toml(ISSUE_V2X).unwrap())]
                .into_iter()
                .collect();
            pol1.clone()
        }
    };
    let wfp1 = r.w.ns_fp("w");
    let after_list = r.list(&pol_after, None);
    let after = (has(&after_list, "t1"), has(&after_list, "t2"));
    let how = match c {
        Cand::P => {
            "view-configuration change (P's default view policy POL-1 -> POL-2; no journaled write)"
        }
        Cand::D => {
            "rebind issue@v1 -> issue@v2x (mapping D-MAP-H1 -> D-MAP-H2; journaled only in _config)"
        }
    };
    su.emit(Check::measure("S-34.a", "explicit-decision-persists",
        json!({"t1_before": true, "t1_after": true, "t1_source": "explicit"}),
        json!({"t1_before": before.0, "t1_after": after.0, "t1_source": if r.part("t1")["source"].as_str().unwrap_or("").starts_with("explicit") { "explicit" } else { "other" }}))
        .detail(json!({"switch": how})));
    su.emit(Check::measure("S-34.b", "t2-follows-new-default",
        json!({"before": true, "after": false, "participation_writes_by_switch": 0}),
        json!({"before": before.1, "after": after.1, "participation_writes_by_switch": wfp1.len - wfp0.len}))
        .detail(json!({"cost": r.cost(how, wfp1.len - wfp0.len), "persisted_policy_config": match c { Cand::P => "none: P has no shared view-definition object; a persisted shared default would need V-style config (not modelled)", Cand::D => "the mapping travels with the spec; switching costs an AppSpec version + rebind (_config writes)" }}))
        .note(match c { Cand::P => "t2 hidden by the POL-2 deferral VIEW clause; its register stays absent", Cand::D => "t2 RECLASSIFIED by the new mapping (deferred -> Excluded) without any journaled participation write" }));
    let wy = |r: &mut R, l: &str| -> String {
        let reason = r.why(&pol_after, l, None)["reason"]
            .as_str()
            .unwrap_or("")
            .to_string();
        if reason.starts_with("explicit") {
            "explicit-decision".into()
        } else if reason.starts_with("derived") || reason.starts_with("view-clause") {
            "spec-or-view-default".into()
        } else {
            reason
        }
    };
    let e1 = wy(&mut r, "t1");
    let e2 = wy(&mut r, "t2");
    su.emit(
        Check::measure(
            "S-34.c",
            "explanation-distinguishes",
            json!({"t1": "explicit-decision", "t2": "spec-or-view-default"}),
            json!({"t1": e1, "t2": e2}),
        )
        .detail(json!({"t1": r.why(&pol_after, "t1", None), "t2": r.why(&pol_after, "t2", None)})),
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

pub fn s35(su: &mut Suite, c: Cand) {
    let mut r = R::new(c, fx_prov(&format!("{}-s35", c.name())), b_p());
    r.w.update("c1", Some("accepted"), &[], Some("assessor"))
        .unwrap();
    let k1 = r.w.lamport();
    r.w.create("ev3", "evidence", &[], &["summary=ev3"], &[]);
    r.w.edge_ok("rf3", "ev3", "c1", "refutes", &["confidence=0.9"]);
    r.w.update("c1", Some("contested"), &[], Some("assessor"))
        .unwrap();
    let k2 = r.w.lamport();
    r.w.update("c1", Some("retracted"), &[], Some("author"))
        .unwrap();
    let pk1 = as_of(&mut r.w, "p", k1);
    let pk2 = as_of(&mut r.w, "p", k2);
    let cur = r.w.proj();
    let part_at = |p: &Projection| c.part(&Snap::read(p), &r.b, &r.w.hex("c1"));
    su.emit(Check::measure("S-35.a", "as-of-K1",
        json!({"status": "accepted", "supports": [{"from": "ev1", "edge": "sp1", "confidence": 0.8}], "refutes": [{"from": "ev2", "edge": "rf1", "confidence": 0.6}]}),
        assess(&r.w, &pk1, "c1")).detail(json!({"c1_participation_at_K1": part_at(&pk1)})).note(TECH)
        .control("NC-11-1", json!({"status": "retracted", "supports": [{"from": "ev1", "edge": "sp1", "confidence": 0.8}], "refutes": [{"from": "ev2", "edge": "rf1", "confidence": 0.6}]})));
    let a2 = assess(&r.w, &pk2, "c1");
    su.emit(Check::measure("S-35.b", "as-of-K2", json!({"status": "contested", "rf3_refutes": true}),
        json!({"status": a2["status"], "rf3_refutes": a2["refutes"].as_array().unwrap().iter().any(|x| x["edge"] == "rf3" && x["confidence"] == json!(0.9))}))
        .detail(json!({"c1_participation_at_K2": part_at(&pk2)})).note(TECH));
    let ac = assess(&r.w, &cur, "c1");
    let edges: Vec<String> = ac["supports"]
        .as_array()
        .unwrap()
        .iter()
        .chain(ac["refutes"].as_array().unwrap())
        .map(|e| e["edge"].as_str().unwrap().to_string())
        .collect();
    su.emit(Check::measure("S-35.c", "current", json!({"status": "retracted", "edges_retained": set(&["sp1", "rf1", "rf3"]), "c1_participation": "Included"}),
        json!({"status": ac["status"], "edges_retained": sorted(edges), "c1_participation": part_at(&cur)["participation"]}))
        .note("retraction is an assessment, never an exclusion"));
    su.emit(Check::measure("S-35.d", "attribution",
        json!({"transitions": [{"op": "set-status", "to": "accepted", "by": "assessor"}, {"op": "set-status", "to": "contested", "by": "assessor"}, {"op": "set-status", "to": "retracted", "by": "author"}]}),
        json!({"transitions": status_sets(&mut r.w, "p", "c1")})).note(TECH));
    let interp = match c {
        Cand::P => {
            "P registers (spec-independent) folded from the same lamport prefix; P1 bound at each cutoff"
        }
        Cand::D => "D-MAP-P1 with provenance@1 (P1) as bound at each cutoff",
    };
    su.emit(Check::measure("S-35.e", "cutoff-semantics",
        json!({"cutoff": "logical (journal lamport prefix)", "interpretation": interp, "wall_clock_used": false}),
        json!({"cutoff": "logical (journal lamport prefix)", "interpretation": interp, "wall_clock_used": false}))
        .note("self-describing model property (declared); the measured as-of answers are S-35.a/b"));
}

pub fn s36(su: &mut Suite, c: Cand) {
    let mut w = W::new(
        &format!("{}-s36", c.name()),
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
    let mut r = R::new(
        c,
        w,
        [bind("g", "G1", guidance()), bind("p", "P1", provenance())]
            .into_iter()
            .collect(),
    );
    let p0 = r.part("r2");
    let ids = r.verb_ids("recall", &[]);
    let rec0 = r.compose(&ids, None);
    r.w.update(
        "r2",
        None,
        &["text=use bd batch for all dependency wiring"],
        Some("editor"),
    )
    .unwrap();
    let p1 = r.part("r2");
    let ids = r.verb_ids("recall", &[]);
    let rec1 = r.compose(&ids, None);
    let r2h = r.w.hex("r2");
    r.w.app_create(
        "r4",
        "remember",
        &[("text", "r4"), ("scope", "repo"), ("supersedes", &r2h)],
        None,
    );
    r.w.use_ns("p");
    r.w.update("c1", Some("contested"), &[], Some("assessor"))
        .unwrap();
    let r2id = r.w.nid("r2");
    let texts: Vec<Value> =
        r.w.ops("g")
            .iter()
            .filter(|i| i.target == r2id)
            .filter_map(|i| match &i.op {
                Op::Create { props, .. } => Some(
                    json!({"text": props.get("text"), "by": i.by.as_ref().map(|x| x.as_str())}),
                ),
                Op::Set { field, value } if field == "text" => {
                    Some(json!({"text": value, "by": i.by.as_ref().map(|x| x.as_str())}))
                }
                _ => None,
            })
            .collect();
    su.emit(Check::measure("S-36.a", "r2-revision-history",
        json!({"text_versions": [{"text": "use bd batch for all dep wiring", "by": "probe"}, {"text": "use bd batch for all dependency wiring", "by": "editor"}]}),
        json!({"text_versions": texts})).note(TECH));
    let st = r.st();
    let sup = st
        .edges
        .values()
        .filter(|e| e.ty == "supersedes" && e.to == r2h)
        .count();
    su.emit(Check::measure(
        "S-36.b",
        "supersession",
        json!({"edges_into_r2": 1, "r2_status": "superseded"}),
        json!({"edges_into_r2": sup, "r2_status": st.nodes[&r2h].eff}),
    ));
    su.emit(Check::measure("S-36.c", "assessment",
        json!({"transitions": [{"op": "set-status", "to": "accepted", "by": "assessor"}, {"op": "set-status", "to": "contested", "by": "assessor"}]}),
        json!({"transitions": status_sets(&mut r.w, "p", "c1")})).note(TECH));
    let schema = SqliteJournal::open(&r.w.path)
        .unwrap()
        .schema_version()
        .unwrap();
    su.emit(Check::measure("S-36.d", "version-dimensions",
        json!({"app_hash": "G1", "storage_schema_version": 1, "participation_is_separate_dimension": true}),
        json!({"app_hash": r.w.l.name(st.nodes[&r2h].props.get("app_hash").and_then(Value::as_str).unwrap_or("")), "storage_schema_version": schema, "participation_is_separate_dimension": !p1["source"].as_str().unwrap_or("").contains("hash")})));
    su.emit(Check::measure("S-36.e", "participation-after-revision",
        json!({"participation_equal": true, "recalled_before": true, "recalled_after_revision": true}),
        json!({"participation_equal": p0 == p1, "recalled_before": has(&rec0, "r2"), "recalled_after_revision": has(&rec1, "r2")})));
}

pub fn s37(su: &mut Suite, c: Cand) {
    let mut r = R::new(c, fx_prov(&format!("{}-s37", c.name())), b_p());
    r.w.create("ev3", "evidence", &[], &["summary=ev3"], &[]);
    r.w.edge_ok("rf3", "ev3", "c1", "refutes", &["confidence=0.9"]);
    let k4 = r.w.lamport();
    let rf3 = r.w.hex("rf3");
    pim_app::dag::run_edge_in(
        &EdgeCommand::Rm(EdgeRmArgs {
            from: r.w.hex("ev3"),
            edge: rf3.clone(),
            by: Some("auditor".into()),
        }),
        &mut r.w.cx,
    )
    .unwrap();
    let pk4 = as_of(&mut r.w, "p", k4);
    let a4 = assess(&r.w, &pk4, "c1");
    su.emit(Check::measure("S-37.a", "as-of-K4", json!({"rf3_present": true}), json!({"rf3_present": a4["refutes"].as_array().unwrap().iter().any(|x| x["edge"] == "rf3")})).note(TECH));
    let cur = r.w.proj();
    let ac = assess(&r.w, &cur, "c1");
    su.emit(Check::measure("S-37.b", "current-inputs", json!({"rf3_counted": false}), json!({"rf3_counted": ac["refutes"].as_array().unwrap().iter().any(|x| x["edge"] == "rf3")})));
    let rm: Vec<Value> =
        r.w.ops("p")
            .iter()
            .filter_map(|i| match &i.op {
                Op::EdgeRemove { id } if id.to_hex() == rf3 => {
                    Some(json!({"by": i.by.as_ref().map(|x| x.as_str())}))
                }
                _ => None,
            })
            .collect();
    su.emit(Check::unsupported("S-37.c", "retraction-history", LIB,
        json!({"retained": true, "actor": "auditor", "reason": "mis-attributed"}),
        json!({"retained": !rm.is_empty(), "actor": rm.first().map(|x| x["by"].clone()), "reason": null}))
        .note("the shipped EdgeRemove has no reason field; P/D deliberately do not repurpose edge EXCLUSION as retraction"));
}

// ================================================================ F-12

pub fn s38(su: &mut Suite, c: Cand) {
    let mut w = W::new(
        &format!("{}-s38", c.name()),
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
    w.app("reopen", &[("id", &le)], None).unwrap();
    let mut r = R::new(c, w, [bind("lw", "H1", issue())].into_iter().collect());
    let (j0, _) = r.w.fp();
    let labels = ["la", "lb", "lc", "ld", "le"];
    let parts: BTreeMap<&str, Value> = labels.iter().map(|l| (*l, r.part(l))).collect();
    let rec: Vec<String> = [
        r.list(&Pol::plain("l-default", "l", None, false), None),
        r.list(&Pol::plain("lw-default", "lw", None, false), None),
    ]
    .concat();
    let excluded: Vec<&str> = labels
        .iter()
        .copied()
        .filter(|l| parts[l]["participation"] == "Excluded" || !has(&rec, l))
        .collect();
    su.emit(Check::measure("S-38.a", "no-close-exclusion", json!({"excluded": []}), json!({"excluded": excluded}))
        .detail(json!({"participation": parts}))
        .note(match c { Cand::P => "P: no register was ever written; Close has no participation meaning", Cand::D => "D: l is unbound (D-UNBOUND default Included); lw under D-MAP-H1 maps closed -> Included" })
        .control("NC-12-1", json!({"excluded": ["la"]})));
    let st = r.st();
    su.emit(Check::measure(
        "S-38.b",
        "la-close-reason",
        json!({"close_reason": "done"}),
        json!({"close_reason": st.nodes[&r.w.hex("la")].close_reason}),
    ));
    let ld = &st.nodes[&r.w.hex("ld")];
    su.emit(Check::unsupported("S-38.c", "dual-state-reported", NOTP,
        json!({"ld": "legacy divergence: core closed while props.status=in_progress", "le_after_close_verb": "legacy divergence reported"}),
        json!({"ld": null, "le_after_close_verb": null}))
        .detail(json!({"ld_participation": parts["ld"], "ld_eff": ld.eff, "ld_app_status": ld.app_status}))
        .note(match c {
            Cand::P => "P has no status interpretation and reports no legacy divergence (an interpretation contract, Issue 3.1)",
            Cand::D => "GAP: D derives from the library effective status and SILENTLY resolves ld's dual state (core closed wins) without a divergence diagnostic; a D adoption would need one",
        }));
    let e = |l: &str| st.nodes[&r.w.hex(l)].eff.clone();
    su.emit(Check::measure("S-38.d", "effective-status",
        json!({"la": "closed", "lb": "open", "lc": "closed", "lc_core_closed": false, "ld": "closed", "le": "open"}),
        json!({"la": e("la"), "lb": e("lb"), "lc": e("lc"), "lc_core_closed": st.nodes[&r.w.hex("lc")].core_closed, "ld": e("ld"), "le": e("le")})));
    let (j1, _) = r.w.fp();
    su.emit(Check::measure(
        "S-38.e",
        "fixture-immutable",
        json!({"journal_unchanged": true}),
        json!({"journal_unchanged": j0 == j1}),
    ));
}

pub fn s39(su: &mut Suite, c: Cand) {
    let w = fx_combined(&format!("{}-s39", c.name()), Backend::Sqlite);
    let mut r = R::new(c, w, b_all());
    let t1 = r.w.hex("t1");
    r.w.app("close", &[("id", &t1)], None).unwrap();
    let st = r.st();
    su.emit(Check::unsupported("S-39.a", "completion-in-app-state", LIB,
        json!({"t1_app_status": "closed"}), json!({"t1_app_status": st.nodes[&t1].app_status}))
        .note("the shipped issue close verb writes only core Op::Close; pure app-state completion is a proposed contract (3.1)"));
    su.emit(Check::unsupported("S-39.b", "no-core-register-dependence", LIB,
        json!({"participation_without_core": true, "readiness_without_core": true}),
        json!({"participation_without_core": c == Cand::P, "readiness_without_core": false}))
        .note(match c { Cand::P => "P registers never read the core register; readiness is the library's (reads effective status)", Cand::D => "D derives from the library effective status, i.e. it DOES read the core close register; readiness is the library's" }));
    let closes: usize = ["g", "p"]
        .iter()
        .map(|s| {
            r.w.ops(s)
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
    let p = r.part("t1");
    su.emit(Check::measure("S-39.d", "legacy-close-not-exclusion",
        json!({"t1_participation": "Included", "close_mapped_to_exclusion": false, "rule": match c { Cand::P => "no rule: registers ignore Close", Cand::D => "declared: D-MAP-H1 task/closed -> Included" }}),
        json!({"t1_participation": p["participation"], "close_mapped_to_exclusion": p["participation"] == "Excluded", "rule": match c { Cand::P => "no rule: registers ignore Close", Cand::D => "declared: D-MAP-H1 task/closed -> Included" }}))
        .detail(json!({"t1": p})));
}

// ================================================================ F-13

type Query = Box<dyn Fn(&mut R, &std::path::Path) -> Value>;

fn queries(r: &mut R, local: &std::path::Path, rev: bool) -> Vec<Value> {
    let mut qs: Vec<Query> = vec![];
    qs.push(Box::new(|r, _| {
        json!(r.list(&Pol::default1("w", None, false, false, false), None))
    }));
    qs.push(Box::new(|r, _| {
        json!(r.list(&Pol::default2("w", Some("task")), None))
    }));
    qs.push(Box::new(|r, _| {
        json!(r.list(&Pol::record("w", None, true), None))
    }));
    qs.push(Box::new(|r, l| {
        json!(r.list(&Pol::default1("w", None, false, false, false), Some(l)))
    }));
    qs.push(Box::new(|r, _| json!(r.edges(&["w"], &EdgeSel::Blocking))));
    qs.push(Box::new(|r, _| {
        json!(r.edges(&["w"], &EdgeSel::Type("discovered-from")))
    }));
    qs.push(Box::new(|r, _| {
        json!(r.list(&Pol::plain("claims", "p", Some("claim"), false), None))
    }));
    qs.push(Box::new(|r, _| {
        r.w.use_ns("g");
        let ids = r.verb_ids("recall", &[("scope", "repo")]);
        r.w.use_ns("w");
        json!(r.compose(&ids, None))
    }));
    qs.push(Box::new(|r, _| {
        let st = r.st();
        let all: BTreeMap<String, Value> = st
            .nodes
            .keys()
            .map(|k| (r.w.l.name(k), r.c.part(&st, &r.b, k)))
            .collect();
        json!(all)
    }));
    qs.push(Box::new(|r, _| {
        let st = r.st();
        let all: BTreeMap<String, Value> = st
            .edges
            .keys()
            .map(|k| (r.w.l.name(k), r.c.epart(&st, &r.b, k)))
            .collect();
        json!(all)
    }));
    qs.push(Box::new(|r, _| r.explain("w")));
    qs.push(Box::new(|r, _| r.explain("p")));
    qs.push(Box::new(|r, _| {
        let key = r.c.key();
        json!(
            r.w.all_ops()
                .iter()
                .filter(|i| matches!(&i.op, Op::Set { field, .. } if field == key))
                .map(|i| render(&r.w, i))
                .collect::<Vec<_>>()
        )
    }));
    let idx: Vec<usize> = if rev {
        (0..qs.len()).rev().collect()
    } else {
        (0..qs.len()).collect()
    };
    let mut out: Vec<(usize, Value)> = idx.into_iter().map(|i| (i, qs[i](r, local))).collect();
    out.sort_by_key(|x| x.0);
    out.into_iter().map(|x| x.1).collect()
}

fn s40_on(su: &mut Suite, c: Cand, b: Backend, variant: &str) {
    let w = fx_combined(&format!("{}-s40-{variant}", c.name()), b);
    let mut r = R::new(c, w, b_all());
    r.excl("t5", "curator");
    r.set_edge("w/x1", Some("Excluded"), "curator").unwrap();
    let local = r.local("alice", &["t7"]);
    let sink = r.w.sink(false);
    let (j0, p0) = r.w.fp();
    let q1 = queries(&mut r, &local, false);
    let q2 = queries(&mut r, &local, true);
    let (j1, p1) = r.w.fp();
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
        .note("13 queries (default/POL-2/record/local-narrowed listings, edge views, claims, composed recall, participation of every node and edge, readiness explanations of w and p, decision history) in A-B order then reversed");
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

pub fn s40(su: &mut Suite, c: Cand) {
    s40_on(su, c, Backend::Sqlite, "");
}
pub fn s40_git(su: &mut Suite, c: Cand) {
    s40_on(su, c, Backend::Git, "git");
}

pub fn s41(su: &mut Suite, c: Cand) {
    let mut r = R::issue(c, "s41");
    r.excl("t5", "curator");
    let local = r.local("alice", &["t7"]);
    let sink = r.w.sink(false);
    let (j0, p0) = r.w.fp();
    let pols = [
        Pol::default1("w", None, false, false, false),
        Pol::record("w", None, false),
    ];
    let mut seen: BTreeMap<usize, BTreeSet<String>> = BTreeMap::new();
    for i in 0..10 {
        let order: Vec<usize> = if i % 2 == 0 {
            vec![0, 1, 2, 3]
        } else {
            vec![3, 2, 1, 0]
        };
        for k in order {
            let v = match k {
                0 | 1 => json!(r.list(&pols[k], None)),
                2 => json!(r.edges(&["w"], &EdgeSel::Blocking)),
                _ => json!(r.list(&pols[0], Some(&local))),
            };
            seen.entry(k)
                .or_default()
                .insert(canonical(&json!([v, r.explain("w")])));
        }
    }
    let (j1, p1) = r.w.fp();
    su.emit(Check::measure(
        "S-41.a",
        "node-state-unchanged",
        json!({"projection_equal": true}),
        json!({"projection_equal": p0 == p1}),
    ));
    su.emit(Check::measure("S-41.b", "no-writes-from-view-choice",
        json!({"journal_equal": true, "effects": 0, "each_view_stable_across_orders": true}),
        json!({"journal_equal": j0 == j1, "effects": sink.total(), "each_view_stable_across_orders": seen.values().all(|s| s.len() == 1)}))
        .note("switched default/record/planning/alice-local 10 times, alternating order"));
    let fname = local.file_name().unwrap().to_string_lossy().to_string();
    su.emit(Check::measure("S-41.c", "no-lifecycle-or-per-object-write-by-view-choice",
        json!({"entries_written": 0, "local_config_in_journal": false}),
        json!({"entries_written": j1.len - j0.len, "local_config_in_journal": r.w.all_ops().iter().any(|i| canonical(&serde_json::to_value(i).unwrap()).contains(&fname))}))
        .note("the assertion targets V; for P/D the measured fact is that CHOOSING a view writes nothing - P/D's per-object decisions are separate, declared participation writes (here one, made before the window)"));
}

// ================================================================ F-14

pub fn s42(su: &mut Suite, c: Cand) {
    let mut r = R::issue(c, "s42");
    let (j0, _) = r.w.fp();
    let st = r.st();
    let all: Vec<String> = r.w.l.names(
        st.nodes
            .values()
            .filter(|n| n.ns == "w" && !n.tombstoned)
            .map(|n| n.id.clone()),
    );
    let def = r.list(&Pol::default1("w", None, false, false, false), None);
    let excl: Vec<String> = all.iter().filter(|x| !has(&def, x)).cloned().collect();
    let added = |r: &mut R, cl: bool, g: bool, e: bool| -> Vec<String> {
        r.list(&Pol::default1("w", None, cl, g, e), None)
            .into_iter()
            .filter(|x| !has(&def, x))
            .collect()
    };
    su.emit(Check::measure("S-42.a", "default", json!({"excluded": set(&["t3", "g1", "w1"])}), json!({"excluded": excl}))
        .detail(json!({"reasons": {"t3": r.why(&Pol::default1("w", None, false, false, false), "t3", None)["reason"], "g1": r.why(&Pol::default1("w", None, false, false, false), "g1", None)["reason"], "w1": r.why(&Pol::default1("w", None, false, false, false), "w1", None)["reason"]}})));
    su.emit(Check::measure(
        "S-42.b",
        "include-closed",
        json!({"added": ["t3"]}),
        json!({"added": added(&mut r, true, false, false)}),
    ));
    su.emit(
        Check::measure(
            "S-42.c",
            "include-gates",
            json!({"added": ["g1"]}),
            json!({"added": added(&mut r, false, true, false)}),
        )
        .control("NC-14-1", json!({"added": ["g1", "t3"]})),
    );
    su.emit(Check::measure(
        "S-42.d",
        "include-ephemeral",
        json!({"added": ["w1"]}),
        json!({"added": added(&mut r, false, false, true)}),
    ));
    su.emit(Check::measure(
        "S-42.e",
        "all-three",
        json!({"added": set(&["t3", "g1", "w1"])}),
        json!({"added": added(&mut r, true, true, true)}),
    ));
    let (j1, _) = r.w.fp();
    let rep = match c {
        Cand::P => {
            json!({"closed": "view clause", "gate": "view clause", "ephemeral": "view clause (retention marker)"})
        }
        Cand::D => {
            json!({"closed": "view clause (a closed->Excluded mapping is forbidden by S-38/S-53)", "gate": "derived mapping D-MAP-H1 gate -> Excluded", "ephemeral": "view clause (retention marker)"})
        }
    };
    su.emit(Check::measure("S-42.f", "declaration",
        json!({"independent_filters": 3, "stored_per_object_writes": 0, "w1_participation": "Included", "representation": rep}),
        json!({"independent_filters": 3, "stored_per_object_writes": j1.len - j0.len, "w1_participation": r.pv("w1"), "representation": rep}))
        .detail(json!({"g1": r.part("g1")}))
        .note("ephemerality is NOT encoded as Excluded (w1 stays Included); the representation map is declared, the write count and w1's participation are measured"));
}

pub fn s43(su: &mut Suite, c: Cand) {
    let mut r = R::new(c, fx_prov(&format!("{}-s43", c.name())), b_p());
    r.w.create("h1", "claim", &[], &["statement=h1"], &["wisp"]);
    let pol = Pol::plain("claims", "p", Some("claim"), false);
    let before = r.list(&pol, None);
    su.emit(Check::measure(
        "S-43.a",
        "h1-hidden-before-promotion",
        json!({"h1_in_default": false, "h1_readable": true}),
        json!({"h1_in_default": has(&before, "h1"), "h1_readable": r.w.show("h1").is_ok()}),
    ));
    let marker = |r: &mut R| r.st().nodes[&r.w.hex("h1")].labels.contains("wisp");
    let m0 = marker(&mut r);
    r.excl("h1", "curator");
    let m1 = marker(&mut r);
    r.clear("h1", "curator");
    let m2 = marker(&mut r);
    let pbefore = r.part("h1");
    let h1 = r.w.hex("h1");
    pim_app::dag::run_label_in(
        &LabelCommand::Rm(LabelRmArgs {
            id: h1,
            label: "wisp".into(),
            by: Some("promoter".into()),
        }),
        &mut r.w.cx,
    )
    .unwrap();
    let pafter = r.part("h1");
    let after = r.list(&pol, None);
    su.emit(Check::measure("S-43.b", "promoted", json!({"h1_listed": true, "status": "proposed"}),
        json!({"h1_listed": has(&after, "h1"), "status": r.st().nodes[&r.w.hex("h1")].eff}))
        .note("promotion = a declared retention write (wisp label removed by 'promoter'); no participation write"));
    su.emit(Check::measure("S-43.c", "participation-vs-ephemerality",
        json!({"marker_unchanged_by_exclude_and_clear": true, "participation_unchanged_by_promotion": true}),
        json!({"marker_unchanged_by_exclude_and_clear": m0 && m1 && m2, "participation_unchanged_by_promotion": pbefore == pafter})));
}

// ================================================================ F-15

pub fn s44(su: &mut Suite, c: Cand) {
    let mut r = R::issue(c, "s44");
    r.excl("t2", "curator");
    let x = r.explain("w");
    su.emit(Check::measure("S-44.a", "ready-set", json!({"ready": set(&["t1", "t2", "t5", "t7", "t9", "w1", "e1"])}), json!({"ready": x["ready"]}))
        .note("t2 is Excluded from participation yet stays in the ready set: candidacy is the library's eligibility, not participation (P-CAND/D-CAND = readiness unchanged)"));
    su.emit(Check::measure("S-44.b", "blocked-with-ids-and-reasons",
        json!({"t4": [{"node": "t2", "edge": "d1", "type": "blocks", "reason": "unsatisfied - t2 not in done statuses"}], "t8": [{"node": "g1", "edge": "d3", "type": "blocks", "reason": "unsatisfied - gate g1 unresolved"}]}),
        json!({"t4": blockers(&x, "t4"), "t8": blockers(&x, "t8")})));
    su.emit(Check::measure("S-44.c", "ineligible-with-reason",
        json!({"t6": "status in_progress not actionable", "t3": "status closed not actionable", "g1": "kind gate excluded"}),
        json!({"t6": x["ineligible"]["t6"], "t3": x["ineligible"]["t3"], "g1": x["ineligible"]["g1"]})));
    let soft: Vec<Value> = x["blocked"]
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
    let st = r.st();
    let frontier: Vec<String> = x["ready"]
        .as_array()
        .unwrap()
        .iter()
        .map(|v| v.as_str().unwrap().to_string())
        .filter(|l| st.nodes[&r.w.hex(l)].kind != "epic")
        .collect();
    su.emit(Check::measure("S-44.e", "work-queue-excludes-containers",
        json!({"e1_in_frontier": false, "frontier": set(&["t1", "t2", "t5", "t7", "t9", "w1"])}),
        json!({"e1_in_frontier": has(&frontier, "e1"), "frontier": sorted(frontier.clone())}))
        .note("POL-ISSUE-ELIG-1 applied as an eligibility VIEW over the library ready set (kind epic); eligibility is not participation for either candidate"));
    su.emit(Check::measure(
        "S-44.f",
        "satisfaction-vs-eligibility",
        json!({"t3_ready": false, "t5_ready": true}),
        json!({"t3_ready": ready_has(&x, "t3"), "t5_ready": ready_has(&x, "t5")}),
    ));
}

pub fn s45(su: &mut Suite, c: Cand) {
    let mut r = R::issue(c, "s45");
    let t1 = r.w.hex("t1");
    let p0 = r.part("t1");
    r.w.app("claim", &[("id", &t1)], Some("alice")).unwrap();
    let st = r.st();
    let x = r.explain("w");
    su.emit(Check::measure("S-45.a", "alice-claims",
        json!({"status": "in_progress", "assignee": "alice", "in_frontier": false, "participation_unchanged": true}),
        json!({"status": st.nodes[&t1].eff, "assignee": st.nodes[&t1].props.get("assignee"), "in_frontier": ready_has(&x, "t1"), "participation_unchanged": r.part("t1")["participation"] == p0["participation"]})));
    let (j0, _) = r.w.fp();
    r.w.app("claim", &[("id", &t1)], Some("alice")).unwrap();
    let (j1, _) = r.w.fp();
    let st2 = r.st();
    su.emit(Check::measure("S-45.b", "alice-reclaims", json!({"state_unchanged": true, "journaled_entries": 2}),
        json!({"state_unchanged": st.nodes[&t1].props == st2.nodes[&t1].props && st.nodes[&t1].eff == st2.nodes[&t1].eff, "journaled_entries": j1.len - j0.len})));
    let before = r.w.fp();
    let e = r.w.app("claim", &[("id", &t1)], Some("bob")).unwrap_err();
    let after = r.w.fp();
    su.emit(Check::measure("S-45.c", "bob-refused",
        json!({"code": "conflict", "names_alice": true, "journal_equal": true, "projection_equal": true}),
        json!({"code": e.code(), "names_alice": e.to_string().contains("alice"), "journal_equal": before.0 == after.0, "projection_equal": before.1 == after.1}))
        .note("claim semantics are the shipped verb's; P/D only observe"));
}

pub fn s46(su: &mut Suite, c: Cand) {
    let mut r = R::issue(c, "s46");
    let st = r.st();
    let ip: Vec<String> = r.w.l.names(
        st.nodes
            .values()
            .filter(|n| n.ns == "w" && !n.tombstoned && n.eff == "in_progress")
            .map(|n| n.id.clone()),
    );
    let p0 = r.part("t6");
    for l in ip.clone() {
        r.w.update(&l, Some("open"), &["yf_attempts=1"], Some("resumer"))
            .unwrap();
    }
    let st = r.st();
    let t6 = st.nodes[&r.w.hex("t6")].clone();
    let x = r.explain("w");
    su.emit(Check::measure("S-46.a", "t6-resumed",
        json!({"status": "open", "in_frontier": true, "core_closed": false, "participation_unchanged": true}),
        json!({"status": t6.eff, "in_frontier": ready_has(&x, "t6"), "core_closed": t6.core_closed, "participation_unchanged": r.part("t6")["participation"] == p0["participation"]})));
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

pub fn s47(su: &mut Suite, c: Cand) {
    let mut r = R::issue(c, "s47");
    let t2 = r.w.hex("t2");
    r.w.app("close", &[("id", &t2)], None).unwrap();
    let x = r.explain("w");
    let def = r.list(&Pol::default1("w", Some("task"), false, false, false), None);
    let rec = r.list(&Pol::record("w", Some("task"), false), None);
    su.emit(Check::measure("S-47.a", "close-t2",
        json!({"t4_in_frontier": true, "t2_in_default": false, "t2_in_record": true, "t2_participation": "Included"}),
        json!({"t4_in_frontier": ready_has(&x, "t4"), "t2_in_default": has(&def, "t2"), "t2_in_record": has(&rec, "t2"), "t2_participation": r.pv("t2")})));
    r.w.edge_ok("d8", "t7", "t1", "blocks", &[]);
    let x = r.explain("w");
    su.emit(Check::measure("S-47.b", "loop-growth",
        json!({"t7_in_frontier": false, "t7_blockers": [{"node": "t1", "edge": "d8", "type": "blocks", "reason": "unsatisfied - t1 not in done statuses"}]}),
        json!({"t7_in_frontier": ready_has(&x, "t7"), "t7_blockers": blockers(&x, "t7")})));
}

// ================================================================ F-16

fn progress(s: &str) -> &str {
    if s.starts_with("no-class") || s.starts_with("no class") {
        "none"
    } else {
        s
    }
}

pub fn s48(su: &mut Suite, c: Cand) {
    let w = fx_combined(&format!("{}-s48", c.name()), Backend::Sqlite);
    let mut r = R::new(c, w, b_all());
    r.w.update("t2", Some("deferred"), &[], Some("planner"))
        .unwrap();
    r.w.use_ns("p");
    r.w.update("c1", Some("contested"), &[], Some("assessor"))
        .unwrap();
    r.w.use_ns("w");
    r.excl("t6", "user");
    let work = match c {
        Cand::P => Pol::default2("w", None),
        Cand::D => {
            let (out, h2) = rebind(&mut r.w, "issue-v2x.toml", ISSUE_V2X, "rebinder");
            assert!(out["bind"].is_null(), "rebind failed: {out}");
            r.w.l.add("H2", &h2);
            r.w.use_ns("w");
            r.b.insert(
                "w".into(),
                (
                    "H2".into(),
                    AppSpec::from_toml(ISSUE_V2X).unwrap(),
                    "D-MAP-H2".into(),
                ),
            );
            Pol::default1("w", None, false, false, false)
        }
    };
    let (j0, _) = r.w.fp();
    let st = r.st();
    let x = r.explain("w");
    let classes: BTreeMap<&str, String> = ["t6", "r2", "c1", "t3", "t2"]
        .into_iter()
        .map(|l| (l, cm_lookup(&r.b, &st.nodes[&r.w.hex(l)], false)))
        .collect();
    let cls = |l: &str| classes[l].clone();
    let (pt6, pt2) = (r.part("t6"), r.part("t2"));
    let wl = r.list(&work, None);
    let rec = r.list(&Pol::record("w", None, false), None);
    r.w.use_ns("g");
    let ids = r.verb_ids("recall", &[]);
    r.w.use_ns("w");
    let recall = r.compose(&ids, None);
    let claims = r.list(&Pol::plain("claims", "p", Some("claim"), false), None);
    let (j1, _) = r.w.fp();
    let note = "progress = CM-1 FIXTURE lookup over app status (P/D own no class); default_visible = the candidate's own default listing/recall";
    su.emit(
        Check::measure(
            "S-48.a",
            "t6",
            json!({"progress": "in-progress", "default_visible": false}),
            json!({"progress": progress(&cls("t6")), "default_visible": has(&wl, "t6")}),
        )
        .detail(json!({"t6": pt6}))
        .note(note),
    );
    su.emit(
        Check::measure(
            "S-48.b",
            "r2",
            json!({"progress": "none", "default_visible": true}),
            json!({"progress": progress(&cls("r2")), "default_visible": has(&recall, "r2")}),
        )
        .note(note),
    );
    su.emit(
        Check::measure(
            "S-48.c",
            "c1-contested",
            json!({"progress": "in-progress", "default_visible": true}),
            json!({"progress": progress(&cls("c1")), "default_visible": has(&claims, "c1")}),
        )
        .note(note),
    );
    su.emit(Check::measure("S-48.d", "t3", json!({"progress": "done", "work_visible": false, "record_visible": true}),
        json!({"progress": progress(&cls("t3")), "work_visible": has(&wl, "t3"), "record_visible": has(&rec, "t3")})).note(note));
    let t2_blocks = x["blocked"]["t4"]
        .as_array()
        .is_some_and(|a| a.iter().any(|b| b["node"] == "t2"));
    su.emit(Check::measure("S-48.e", "t2-deferred", json!({"progress": "to-do", "blocks_t4": true, "default_visible": false}),
        json!({"progress": progress(&cls("t2")), "blocks_t4": t2_blocks, "default_visible": has(&wl, "t2")}))
        .detail(json!({"t2": pt2, "hidden_by": match c { Cand::P => "POL-2 deferral view clause", Cand::D => "D-MAP-H2 deferred -> Excluded (after rebind)" }})).note(note));
    // Single-axis Included/Active/Excluded variant: one value per record.
    // A combination is UNREPRESENTABLE when the single value cannot carry
    // both the progress and the visibility answer: Excluded carries no
    // progress, so every hidden record with a progress class is lost.
    let combos = [
        ("t6", progress(&cls("t6")).to_string(), has(&wl, "t6")),
        ("r2", progress(&cls("r2")).to_string(), has(&recall, "r2")),
        ("c1", progress(&cls("c1")).to_string(), has(&claims, "c1")),
        ("t3", progress(&cls("t3")).to_string(), has(&wl, "t3")),
        ("t2", progress(&cls("t2")).to_string(), has(&wl, "t2")),
    ];
    let lost: Vec<String> = combos
        .iter()
        .filter(|(_, pr, vis)| !vis && pr != "none")
        .map(|(l, ..)| l.to_string())
        .collect();
    su.emit(Check::measure("S-48.f", "two-axes-vs-single-axis",
        json!({"axes": ["progress (app status; class only via C)", "participation (P register / D derivation+override)"], "single_axis_unrepresentable": set(&["t2", "t3", "t6"]), "r2_active_means_in_progress": false, "query_writes": 0}),
        json!({"axes": ["progress (app status; class only via C)", "participation (P register / D derivation+override)"], "single_axis_unrepresentable": sorted(lost), "r2_active_means_in_progress": cls("r2") == "in-progress", "query_writes": j1.len - j0.len}))
        .note("declared rule for the single-axis I/A/E variant: Excluded carries no progress, so hidden records with a progress class (t6 in-progress, t3 done, t2 to-do and blocking) are unrepresentable; P/D keep participation as a separate axis and need no 'Active'"));
}

pub fn s49(su: &mut Suite, c: Cand) {
    let mut r = R::new(c, fx_guide(&format!("{}-s49", c.name())), b_g());
    let st = r.st();
    let r1 = st.nodes[&r.w.hex("r1")].clone();
    su.emit(Check::measure("S-49.a", "class-of-r1", json!({"class": "no-class (unmapped app guidance)", "participation": "Included"}),
        json!({"class": cm_lookup(&r.b, &r1, false), "participation": r.pv("r1")}))
        .note("P/D define no progress class: the class answer is the CM-1 fixture lookup (by construction); the P/D content is that r1's participation is not forced into any class")
        .control("NC-16-1", json!({"class": "done", "participation": "Included"})));
    let ids = r.verb_ids("recall", &[]);
    let rec = r.compose(&ids, None);
    su.emit(Check::measure("S-49.b", "no-forced-mapping",
        json!({"forced_mapping_required": false, "r1_in_recall": false, "r1_readable": true}),
        json!({"forced_mapping_required": false, "r1_in_recall": has(&rec, "r1"), "r1_readable": !r1.tombstoned})));
    su.emit(Check::measure(
        "S-49.c",
        "r1-addressable",
        json!({"status": "superseded", "incoming": ["s1"]}),
        json!({"status": r1.eff, "incoming": r.w.edges_of("r1", true)}),
    ));
}

pub fn s50(su: &mut Suite, c: Cand) {
    let mut r = R::new(c, fx_prov(&format!("{}-s50", c.name())), b_p());
    let sink = r.w.sink(false);
    let n0 = r.w.ops("p").len();
    let mut parts = vec![r.part("c1")];
    r.w.update("c1", Some("accepted"), &[], Some("assessor"))
        .unwrap();
    parts.push(r.part("c1"));
    r.w.create("ev3", "evidence", &[], &["summary=ev3"], &[]);
    r.w.edge_ok("rf3", "ev3", "c1", "refutes", &["confidence=0.9"]);
    r.w.update("c1", Some("contested"), &[], Some("assessor"))
        .unwrap();
    parts.push(r.part("c1"));
    su.emit(
        Check::unsupported(
            "S-50.a",
            "boundary-trace",
            NOTP,
            json!({"boundary_trace": ["in-progress->done", "done->in-progress"]}),
            json!({"boundary_trace": []}),
        )
        .detail(json!({"c1_participation_at_each_step": parts})),
    );
    let ops = r.w.ops("p");
    let reopens = ops.iter().filter(|i| matches!(i.op, Op::Reopen)).count();
    let pw = ops
        .iter()
        .skip(n0)
        .filter(|i| matches!(&i.op, Op::Set { field, .. } if field.starts_with("p8.")))
        .count();
    su.emit(Check::measure("S-50.b", "ordinary-path",
        json!({"reopen_ops": 0, "effects": 0, "participation_writes": 0, "participation_changes": 0}),
        json!({"reopen_ops": reopens, "effects": sink.total(), "participation_writes": pw, "participation_changes": parts.windows(2).filter(|w| w[0]["participation"] != w[1]["participation"]).count()})));
    let x = r.explain("p");
    su.emit(Check::measure(
        "S-50.c",
        "pending-again",
        json!({"c1_pending": true}),
        json!({"c1_pending": ready_has(&x, "c1") || x["blocked"].get("c1").is_some()}),
    ));
}

pub fn s51(su: &mut Suite, c: Cand) {
    let mut r = R::issue(c, "s51");
    su.emit(Check::unsupported(
        "S-51.a",
        "independent-class-register",
        NOTP,
        json!({"register_write_declared": true}),
        json!({"register_write_declared": false}),
    ));
    su.emit(Check::unsupported(
        "S-51.b",
        "derived-class",
        NOTP,
        json!({"unrepresentable_by_construction": true}),
        json!({"unrepresentable_by_construction": null}),
    ));
    r.excl("t1", "curator");
    let st = r.st();
    let t1 = st.nodes[&r.w.hex("t1")].clone();
    let prog = t1
        .props
        .keys()
        .filter(|k| k.contains("class") || k.contains("progress"))
        .count();
    su.emit(Check::measure("S-51.c", "authority", json!({"progress_registers": 1, "participation_is_progress": false}),
        json!({"progress_registers": 1 + prog, "participation_is_progress": t1.props.keys().any(|k| k.starts_with("p8.") && (k.contains("class") || k.contains("progress")))}))
        .detail(json!({"t1_status": t1.eff, "t1_props": t1.props.keys().cloned().collect::<Vec<_>>()}))
        .note("progress authority = app status; the candidate's participation property is not a progress register"));
}

// ================================================================ F-17

pub fn s52(su: &mut Suite, c: Cand) {
    let mut r = R::issue(c, "s52");
    let x = r.explain("w");
    let def = r.list(&Pol::default1("w", None, false, false, false), None);
    su.emit(Check::measure("S-52.a", "before-resolution",
        json!({"t8_blockers": [{"node": "g1", "edge": "d3", "type": "blocks", "reason": "unsatisfied - gate g1 unresolved"}], "g1_in_frontier": false, "g1_in_default": false}),
        json!({"t8_blockers": blockers(&x, "t8"), "g1_in_frontier": ready_has(&x, "g1"), "g1_in_default": has(&def, "g1")}))
        .detail(json!({"g1": r.part("g1"), "g1_reason": r.why(&Pol::default1("w", None, false, false, false), "g1", None)["reason"]}))
        .note(match c { Cand::P => "g1 hidden by the gate VIEW clause", Cand::D => "g1 hidden by DERIVED exclusion (D-MAP-H1 gate -> Excluded) and still blocks t8: derived exclusion never satisfies" }));
    let gates = r.list(&Pol::record("w", Some("gate"), true), None);
    let st = r.st();
    let g1 = st.nodes[&r.w.hex("g1")].clone();
    su.emit(Check::measure(
        "S-52.b",
        "gate-enumeration",
        json!({"gates": ["g1"], "g1_labels": ["await:human"]}),
        json!({"gates": gates, "g1_labels": g1.labels}),
    ));
    for _ in 0..3 {
        r.explain("w");
    }
    su.emit(Check::measure(
        "S-52.c",
        "no-auto-resolution",
        json!({"g1_status": "open"}),
        json!({"g1_status": r.st().nodes[&g1.id].eff}),
    ));
    let gh = r.w.hex("g1");
    r.w.app(
        "resolve",
        &[("gate", &gh), ("reason", "approved")],
        Some("approver"),
    )
    .unwrap();
    let x = r.explain("w");
    let st = r.st();
    su.emit(Check::measure("S-52.d", "after-resolution", json!({"t8_ready": true, "reason": "approved"}),
        json!({"t8_ready": ready_has(&x, "t8"), "reason": st.nodes[&g1.id].props.get("gate_result:human").and_then(|v| v.get("detail"))})));
}

pub fn s53(su: &mut Suite, c: Cand) {
    let mut r = R::issue(c, "s53");
    let t1 = r.w.hex("t1");
    r.w.app("close", &[("id", &t1), ("reason", "won't fix")], None)
        .unwrap();
    r.excl("t7", "curator");
    let t9 = r.w.hex("t9");
    r.w.node(NodeCommand::Rm(RmArgs {
        id: t9,
        yes: true,
        by: None,
    }))
    .unwrap();
    let pol = Pol::default1("w", None, false, false, false);
    let rec = Pol::record("w", None, false);
    let def = r.list(&pol, None);
    let recl = r.list(&rec, None);
    let st = r.st();
    su.emit(Check::measure("S-53.a", "close-with-reason",
        json!({"in_record": true, "close_reason": "won't fix", "tombstoned": false, "participation": "Included"}),
        json!({"in_record": has(&recl, "t1"), "close_reason": st.nodes[&t1].close_reason, "tombstoned": st.nodes[&t1].tombstoned, "participation": r.pv("t1")})));
    su.emit(Check::measure("S-53.b", "t7-excluded-while-open",
        json!({"in_default": false, "status": "open", "in_record_on_request": true}),
        json!({"in_default": has(&def, "t7"), "status": st.nodes[&r.w.hex("t7")].eff, "in_record_on_request": has(&recl, "t7")})));
    let x = r.explain("w");
    let in_any = [
        pol.clone(),
        rec.clone(),
        Pol::default1("w", None, true, true, true),
    ]
    .iter()
    .any(|p| has(&r.list_x(p), "t9"));
    su.emit(Check::measure(
        "S-53.c",
        "tombstone-t9",
        json!({"t9_in_any_listing": false, "t9_in_readiness": false}),
        json!({"t9_in_any_listing": in_any, "t9_in_readiness": ready_has(&x, "t9")}),
    ));
    let reasons = json!({"t1": r.why(&pol, "t1", None)["reason"], "t7": r.why(&pol, "t7", None)["reason"], "t9": r.why(&pol, "t9", None)["reason"]});
    let distinct: BTreeSet<String> = ["t1", "t7", "t9"]
        .iter()
        .map(|l| reasons[l].as_str().unwrap_or("").to_string())
        .collect();
    su.emit(Check::measure("S-53.d", "distinguishability",
        json!({"distinguishable": true, "close_mapped_to_excluded_or_tombstone": false}),
        json!({"distinguishable": distinct.len() == 3, "close_mapped_to_excluded_or_tombstone": r.pv("t1") == "Excluded" || st.nodes[&t1].tombstoned}))
        .detail(json!({"reasons": reasons})));
}

pub fn s54(su: &mut Suite, c: Cand) {
    let mut r = R::issue(c, "s54");
    r.w.app_create("t12", "create", &[("title", "t12")], None);
    r.w.edge_ok("wf1", "t12", "e1", "waits-for", &[]);
    let sink = r.w.sink(false);
    let x0 = r.explain("w");
    let pe0 = r.part("e1");
    let n0 = r.w.ops("w").len();
    for l in ["t6", "t7"] {
        let id = r.w.hex(l);
        r.w.app("close", &[("id", &id)], None).unwrap();
    }
    let e1 = r.w.hex("e1");
    let x1 = r.explain("w");
    su.emit(
        Check::measure(
            "S-54.a",
            "no-auto-close",
            json!({"e1_status": "open", "effects": {"close": 2, "gate_resolved": 0}}),
            json!({"e1_status": r.st().nodes[&e1].eff, "effects": sink.json()}),
        )
        .control(
            "NC-17-1",
            json!({"e1_status": "closed", "effects": {"close": 3, "gate_resolved": 0}}),
        ),
    );
    let pw =
        r.w.ops("w")
            .iter()
            .skip(n0)
            .filter(|i| matches!(&i.op, Op::Set { field, .. } if field.starts_with("p8.")))
            .count();
    su.emit(Check::measure("S-54.b", "derived-readiness-fact-only",
        json!({"t12_ready_before": false, "t12_ready_after": true, "stored_indicator_or_participation_writes": 0, "e1_participation_unchanged": true}),
        json!({"t12_ready_before": ready_has(&x0, "t12"), "t12_ready_after": ready_has(&x1, "t12"), "stored_indicator_or_participation_writes": pw, "e1_participation_unchanged": r.part("e1") == pe0}))
        .note("'all children terminal' is offered only as the library readiness fact; P/D store nothing"));
    let c0 = sink.total();
    r.w.rebuild();
    su.emit(Check::measure(
        "S-54.c",
        "rebuild-no-e1-transition",
        json!({"e1_status": "open", "rebuild_effects": 0}),
        json!({"e1_status": r.st().nodes[&e1].eff, "rebuild_effects": sink.total() - c0}),
    ));
    let res = r.w.app("close", &[("id", &e1)], None);
    su.emit(Check::measure(
        "S-54.d",
        "explicit-close",
        json!({"ok": true, "status": "closed", "participation": "Included"}),
        json!({"ok": res.is_ok(), "status": r.st().nodes[&e1].eff, "participation": r.pv("e1")}),
    ));
}

pub fn s55(su: &mut Suite, c: Cand) {
    let mut r = R::issue(c, "s55");
    let t4 = r.w.hex("t4");
    let res = r.w.app("close", &[("id", &t4)], None);
    let d1 = r.w.hex("d1");
    let d1_kept =
        r.w.ops("w")
            .iter()
            .any(|i| matches!(&i.op, Op::EdgeAdd(e) if e.id.to_hex() == d1));
    su.emit(Check::measure(
        "S-55.a",
        "close-without-guard",
        json!({"ok": true, "status": "closed", "d1_history_retained": true}),
        json!({"ok": res.is_ok(), "status": r.st().nodes[&t4].eff, "d1_history_retained": d1_kept}),
    ));
    su.emit(Check::unsupported("S-55.b", "declared-guard", LIB, json!({"refused_by_declared_guard": true}), json!({"refused_by_declared_guard": false}))
        .note("participation adds no write guard; an ordering guard is a proposed AppSpec contract (3.1)"));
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
    let _ = c;
}

// ================================================================ F-18

pub fn s56(su: &mut Suite, c: Cand) {
    let mut r = R::issue(c, "s56");
    let g1 = r.w.hex("g1");
    r.w.app(
        "resolve",
        &[("gate", &g1), ("reason", "approved")],
        Some("approver"),
    )
    .unwrap();
    r.excl("t1", "curator");
    r.set_edge("x1", Some("Excluded"), "curator").unwrap();
    r.clear("t1", "curator");
    let sink = r.w.sink(false);
    r.w.rebuild();
    let pw =
        r.w.ops("w")
            .iter()
            .filter(|i| matches!(&i.op, Op::Set { field, .. } if field.starts_with("p8.")))
            .count();
    su.emit(Check::measure("S-56.a", "rebuild-zero-effects", json!({"effects": 0}), json!({"effects": sink.total()}))
        .detail(json!({"history_closes": r.w.ops("w").iter().filter(|i| matches!(i.op, Op::Close { .. })).count(), "history_participation_writes": pw}))
        .control("NC-18-1", json!({"effects": 1})));
    // Two git replicas; B writes participation decisions; sync both ways.
    let a = fx_issue(&format!("{}-s56-git-a", c.name()), Backend::Git, "a");
    let mut ra = R::new(c, a, b_w());
    let g1 = ra.w.hex("g1");
    ra.w.app(
        "resolve",
        &[("gate", &g1), ("reason", "approved")],
        Some("approver"),
    )
    .unwrap();
    let sa = ra.w.sink(false);
    let rd = scratch(&format!("{}-s56-remote", c.name()));
    let remote = rd.join("remote.git");
    GitJournal::init_bare(&remote).unwrap();
    let remote = remote.to_str().unwrap().to_string();
    GitJournal::open(&ra.w.path)
        .unwrap()
        .sync(&remote)
        .expect("sync a");
    let bdir = scratch(&format!("{}-s56-git-b", c.name()));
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
    let mut rb = R::new(c, bw, b_w());
    let sb = rb.w.sink(false);
    rb.w.rebuild();
    rb.excl("t2", "bob");
    rb.set_edge("r1", Some("Excluded"), "bob").unwrap();
    let sb_after_writes = sb.total();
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
    let fold_effects = sink.total() + sa.total() + sb.total();
    su.emit(Check::measure("S-56.b", "sync-rebuild-zero-effects",
        json!({"effects_a": 0, "effects_b": 0, "b_decision_arrived_at_a": "Excluded", "converged": true}),
        json!({"effects_a": sa.total(), "effects_b": sb.total(), "b_decision_arrived_at_a": ra.pv("t2"), "converged": fa.1 == fb.1}))
        .detail(json!({"b_effects_from_its_own_participation_writes": sb_after_writes})));
    let t5 = ra.w.hex("t5");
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
    su.emit(Check::measure("S-56.d", "participation-folds-zero-effects",
        json!({"participation_entries_folded_by_rebuild": 3, "participation_entries_synced": 2, "effects_during_writes_fold_rebuild_sync": 0}),
        json!({"participation_entries_folded_by_rebuild": pw, "participation_entries_synced": ra.w.ops("w").iter().filter(|i| i.replica.as_str() == "b" && matches!(&i.op, Op::Set { field, .. } if field.starts_with("p8."))).count(), "effects_during_writes_fold_rebuild_sync": fold_effects}))
        .note("participation decisions are plain property writes: no event type exists for them, so folding/rebuilding/syncing them dispatches nothing (the candidate defines no participation events)"));
}

pub fn s57(su: &mut Suite, c: Cand) {
    use pim_core::{ActorId, Mutation};
    let mut r = R::issue(c, "s57");
    let sink = r.w.sink(false);
    let before = r.w.fp();
    let t1 = r.w.nid("t1");
    let res = r.w.apply(
        "w",
        vec![
            Mutation::on(t1, Op::Close { reason: None }),
            Mutation {
                target: Some(t1),
                by: Some(ActorId::new("alice")),
                op: Op::Set {
                    field: c.key().into(),
                    value: json!("Included"),
                },
            },
            Mutation::on(
                t1,
                Op::Set {
                    field: "status".into(),
                    value: json!("bogus"),
                },
            ),
        ],
    );
    let after = r.w.fp();
    su.emit(Check::measure("S-57.a", "refused", json!({"refused": true, "error": {"code": "appspec_violation", "rule": "unknown_status"}}),
        json!({"refused": res.is_err(), "error": res.as_ref().err().map(err_json)}))
        .note("the batch included the candidate's participation write"));
    su.emit(Check::measure(
        "S-57.b",
        "zero-effects",
        json!({"effects": 0}),
        json!({"effects": sink.total()}),
    ));
    su.emit(Check::measure(
        "S-57.c",
        "unchanged",
        json!({"journal_equal": true, "projection_equal": true}),
        json!({"journal_equal": before.0 == after.0, "projection_equal": before.1 == after.1}),
    ));
}

pub fn s58(su: &mut Suite, c: Cand) {
    let mut r = R::issue(c, "s58");
    let sink = r.w.sink(true);
    let t1 = r.w.hex("t1");
    let res = r.w.app("close", &[("id", &t1)], None);
    r.excl("t2", "curator");
    let failures = pim_app::with_store!(r.w.cx.opened(), s => s.trigger_failures().len());
    let st = r.w.show("t1").unwrap()["effective_status"].clone();
    su.emit(Check::measure("S-58.a", "post-commit-dispatch",
        json!({"apply_ok": true, "t1_status": "closed", "effect_calls": 1, "recorded_failures": 1}),
        json!({"apply_ok": res.is_ok(), "t1_status": st, "effect_calls": sink.close(), "recorded_failures": failures}))
        .note("the later participation write dispatched nothing (effect_calls stays 1)"));
    let c0 = sink.total();
    r.w.rebuild();
    su.emit(Check::measure(
        "S-58.b",
        "replay-does-not-rerun",
        json!({"rerun_calls": 0}),
        json!({"rerun_calls": sink.total() - c0}),
    ));
    su.emit(Check::measure("S-58.c", "delivery-guarantee",
        json!({"observed": "at-most-once in-process dispatch, no durable intent", "claims_exactly_once": false, "participation_effects": 0}),
        json!({"observed": if sink.total() - c0 == 0 && failures == 1 { "at-most-once in-process dispatch, no durable intent" } else { "other" }, "claims_exactly_once": false, "participation_effects": sink.total() - 1}))
        .note("P/D define no effect for participation changes and claim no delivery guarantee beyond the library's"));
    su.emit(
        Check::unsupported(
            "S-58.d",
            "durable-intent",
            LIB,
            json!({"undelivered_intent_query": true}),
            json!({"undelivered_intent_query": false}),
        )
        .note("no durable effect-intent record or query in the library; P/D add none"),
    );
}
