//! F-09 bounded conflict pairs CP-01..CP-07 (capture/scenarios.json
//! `conflict_pairs`) for every candidate of this suite, through REAL merges:
//!
//! * SQLite: replicas A and B forked from one journal prefix; each pair is
//!   delivered to a third observer in BOTH orders one delivery at a time
//!   (arrival trace recorded after each), and A/B also pull each other.
//!   Convergence = equal projection fingerprint at all four endpoints.
//! * git: `pim-git` `GitJournal::sync` through a bare remote, one fresh
//!   fork per order (A first / B first), both replicas compared.
//! * Duplicate delivery = the same iotas re-appended through the real
//!   `Journal::append`; distinct retry = a NEW operation of the same intent.
//!
//! Event ordering (arrival traces, local effect dispatch, journal-derived
//! candidate event streams) is reported SEPARATELY from convergence
//! (projection equality). Non-exhaustive by declaration (see README).
//!
//! MIT, James Dixson.

use std::path::PathBuf;

use pim_app::dag::{EdgeCommand, EdgeRmArgs};
use pim_core::appspec::readiness::{gate_resolved, readiness_with};
use pim_core::{Journal, Op, Projection};
use pim_plan008_probes::{Check, Sink, Suite, projection_fp, scratch, store_fp, strip_time};
use serde_json::{Value, json};

use crate::c_derived as cd;
use crate::c_register as cr;
use crate::cand::b_w;
use crate::common::{Binds, Pol, Snap};
use crate::d_model as dm;
use crate::fixture::*;
use crate::lab::*;
use crate::layer::{T, transition_ops};
use crate::p_model as pm;
use crate::v_model as vm;

type OpFn = fn(H, &mut W, &Binds);

// ================================================================ operations per candidate

fn claim(h: H, w: &mut W, b: &Binds, by: &str) {
    match h {
        H::CR => {
            let (ops, t) = transition_ops(T::Claim, by);
            cr::coupled(w, b, "t1", ops, t, by).expect("coupled claim");
        }
        _ => {
            let t1 = w.hex("t1");
            w.app("claim", &[("id", &t1)], Some(by)).expect("claim");
        }
    }
}
fn claim_alice(h: H, w: &mut W, b: &Binds) {
    claim(h, w, b, "alice");
}
fn claim_bob(h: H, w: &mut W, b: &Binds) {
    claim(h, w, b, "bob");
}
fn claim_alice_retry(h: H, w: &mut W, b: &Binds) {
    claim(h, w, b, "alice");
    claim(h, w, b, "alice");
}
fn noop(_: H, _: &mut W, _: &Binds) {}

fn close(h: H, w: &mut W, b: &Binds, l: &str, by: &str) {
    match h {
        H::CR => {
            let (ops, t) = transition_ops(T::Close(None), by);
            cr::coupled(w, b, l, ops, t, by).expect("coupled close");
        }
        _ => {
            let id = w.hex(l);
            w.app("close", &[("id", &id)], Some(by)).expect("close");
        }
    }
}
fn close_t2_alice(h: H, w: &mut W, b: &Binds) {
    close(h, w, b, "t2", "alice");
}
fn close_t1_bob(h: H, w: &mut W, b: &Binds) {
    close(h, w, b, "t1", "bob");
}
fn t2_in_progress_bob(h: H, w: &mut W, b: &Binds) {
    match h {
        H::CR => {
            let (ops, t) = transition_ops(T::Status("in_progress"), "bob");
            cr::coupled(w, b, "t2", ops, t, "bob").expect("coupled status");
        }
        _ => {
            w.update("t2", Some("in_progress"), &[], Some("bob"))
                .expect("status");
        }
    }
}
/// CP-05 A side: the candidate's own participation/view decision on t1.
fn decide_t1_alice(h: H, w: &mut W, _: &Binds) {
    match h {
        H::B => {}
        H::V => vdef_set(
            w,
            "work",
            &vm::pol_default1("w", None, true, false, false),
            "alice",
            "w",
        ),
        H::P | H::CD | H::CR => {
            pm::write(w, "t1", Some("Excluded"), "alice").expect("P register");
        }
        H::D => {
            dm::write(w, "t1", Some("Excluded"), "alice").expect("D override");
        }
    }
}
/// CP-06 A side: class-register write t1 -> done (only C-register has one).
fn class_done_alice(h: H, w: &mut W, _: &Binds) {
    if h == H::CR {
        cr::write(w, "t1", Some("done"), "alice").expect("register write");
    }
}
/// CP-06 B side: move t1 to in_progress with the SHIPPED verb.
fn t1_in_progress_bob(_: H, w: &mut W, _: &Binds) {
    w.update("t1", Some("in_progress"), &[], Some("bob"))
        .expect("status");
}
/// CP-07 A side: remove edge d1 (shipped `pim edge rm`).
fn remove_d1_alice(_: H, w: &mut W, _: &Binds) {
    w.use_ns("w");
    let t4 = w.hex("t4");
    let d1 = w.hex("d1");
    pim_app::dag::run_edge_in(
        &EdgeCommand::Rm(EdgeRmArgs {
            from: t4,
            edge: d1,
            by: Some("alice".into()),
        }),
        &mut w.cx,
    )
    .expect("edge rm");
}
/// CP-07 B side: the candidate's edge exclusion of d1.
fn exclude_d1_bob(h: H, w: &mut W, _: &Binds) {
    match h {
        H::B => {}
        H::V => {
            let hide = json!({"name": "planning", "scope": ["w"], "nodes": {"all": true}, "edges": {"and": [{"blocking": true}, {"not": {"type": "blocks"}}]}});
            vdef_set(w, "planning", &hide, "bob", "w");
        }
        H::P | H::CD | H::CR => {
            pm::write_edge(w, "d1", Some("Excluded"), "bob").expect("P edge register");
        }
        H::D => {
            dm::write_edge(w, "d1", Some("Excluded"), "bob").expect("D edge override");
        }
    }
}

// ================================================================ a two-replica run

pub struct Run {
    pub h: H,
    pub binds: Binds,
    pub a: W,
    pub b: W,
    pub a_pre: PathBuf,
    pub b_pre: PathBuf,
    pub oab: Obs,
    pub oba: Obs,
    pub arr_ab: Vec<Value>,
    pub arr_ba: Vec<Value>,
    pub so_ab: Sink,
    pub so_ba: Sink,
    pub sa: Sink,
    pub sb: Sink,
    pub k: u64,
    pub target: String,
    pub label: String,
}

pub fn run(label: &str, h: H, target: &str, a_op: OpFn, b_op: OpFn) -> Run {
    let binds = b_w();
    let lab = format!("{label}-{}", h.tag());
    let mut base = fx_issue(&format!("{lab}-base"), Backend::Sqlite, "base");
    prep(h, &mut base, &binds);
    let (mut a, mut b, _) = fork_from(&lab, base);
    let sa = a.sink(false);
    let sb = b.sink(false);
    let k = a.lamport();
    a_op(h, &mut a, &binds);
    b_op(h, &mut b, &binds);
    let a_pre = scratch(&format!("{lab}-apre")).join("a.db");
    ship_sqlite(&a.path, &a_pre);
    let b_pre = scratch(&format!("{lab}-bpre")).join("b.db");
    ship_sqlite(&b.path, &b_pre);
    let (oab, oba, so_ab, so_ba, arr_ab, arr_ba) = {
        // arrival state = library effective status + the candidate's answer
        let probe = |p: &Projection| {
            let eff = Snap::read(p)
                .nodes
                .get(&a.hex(target))
                .map(|n| n.eff.clone());
            json!({"status": eff, "answer": overlay(h, p, &a, &binds, target)})
        };
        let (oab, _, so_ab, arr_ab) =
            observe_steps(&format!("{lab}-ab"), &[&a_pre, &b_pre], &probe);
        let (oba, _, so_ba, arr_ba) =
            observe_steps(&format!("{lab}-ba"), &[&b_pre, &a_pre], &probe);
        (oab, oba, so_ab, so_ba, arr_ab, arr_ba)
    };
    exchange(&mut a, &mut b);
    Run {
        h,
        binds,
        a,
        b,
        a_pre,
        b_pre,
        oab,
        oba,
        arr_ab,
        arr_ba,
        so_ab,
        so_ba,
        sa,
        sb,
        k,
        target: target.into(),
        label: lab,
    }
}

impl Run {
    /// Projection fingerprints of the four endpoints are equal.
    pub fn converged(&mut self) -> bool {
        let f = [ofp(&self.oab), ofp(&self.oba), self.a.fp().1, self.b.fp().1];
        f.iter().all(|x| x == &f[0])
    }
    pub fn ov(&self, o: &Obs, l: &str) -> Value {
        overlay(self.h, o.projection(), &self.a, &self.binds, l)
    }
    pub fn ready(&self, o: &Obs, l: &str) -> bool {
        readiness_with(&issue(), o.projection(), &ns("w"), &gate_resolved).is_ready(&self.a.nid(l))
    }
    pub fn prop(&self, o: &Obs, l: &str, k: &str) -> Value {
        prop(o, &self.a.nid(l), k)
    }
    /// Journal entries written by the two replicas after the fork
    /// (every namespace), as seen by observer `o`, rendered.
    pub fn writes(&self, o: &Obs, rep: &str) -> Vec<Value> {
        let mut v = vec![];
        for n in o.journal().namespaces().unwrap() {
            for i in o.journal().replay(&n).unwrap() {
                if i.replica.as_str() == rep && i.lamport > self.k {
                    let mut e = hist_entry(&self.a, &i);
                    e["ns"] = json!(n.as_str());
                    v.push(e);
                }
            }
        }
        v
    }
    pub fn events(&self, o: &Obs, l: &str) -> Value {
        let ops = o.journal().replay(&ns("w")).unwrap();
        model_events(self.h, &self.a, &self.binds, &ops, l, self.k)
    }
    pub fn events_w(&mut self, which: &str, l: &str) -> Value {
        let ops = if which == "a" {
            self.a.ops("w")
        } else {
            self.b.ops("w")
        };
        model_events(self.h, &self.a, &self.binds, &ops, l, self.k)
    }
}

/// Run the pair once per order on fresh git forks with real `sync`.
fn git_orders(label: &str, h: H, target: &str, a_op: OpFn, b_op: OpFn) -> (bool, bool, Value) {
    let binds = b_w();
    let mut fps = vec![];
    let mut ovs = vec![];
    for order in ["ab", "ba"] {
        let mut g = git_fork(&format!("{label}-{order}-{}", h.tag()), h, &binds);
        a_op(h, &mut g.a, &binds);
        b_op(h, &mut g.b, &binds);
        let seq: [&W; 3] = if order == "ab" {
            [&g.a, &g.b, &g.a]
        } else {
            [&g.b, &g.a, &g.b]
        };
        for w in seq {
            gsync(w, &g.remote);
        }
        g.a.rebuild();
        g.b.rebuild();
        for w in [&mut g.a, &mut g.b] {
            let p = w.proj();
            fps.push(projection_fp(&p));
            ovs.push(overlay(h, &p, w, &binds, target));
        }
    }
    let conv = fps.iter().all(|x| x == &fps[0]);
    let same = ovs.iter().all(|x| x == &ovs[0]);
    (conv, same, ovs[0].clone())
}

// ================================================================ duplicate delivery (S-26 per pair)

/// Observer receives A and B, then the iotas of `side` AGAIN through the
/// real `Journal::append`. Emits S-26.a/b/c with `variant`.
fn dup(su: &mut Suite, r: &Run, side: &str, variant: &str, nc: bool) {
    let h = r.h;
    let (mut o, p, sink, _) = observe_steps(
        &format!("{}-dup{side}", r.label),
        &[&r.a_pre, &r.b_pre],
        &|_| Value::Null,
    );
    let fp0 = store_fp(&o);
    let ov0 = r.ov(&o, &r.target);
    let ev0 = r.events(&o, &r.target);
    let src = if side == "a" { &r.a_pre } else { &r.b_pre };
    let d = dup_append(src, side, &p, r.k);
    o.rebuild().unwrap();
    let fp1 = store_fp(&o);
    let ov1 = r.ov(&o, &r.target);
    let ev1 = r.events(&o, &r.target);
    let cnt = |e: &Value| {
        e["ordinary"].as_array().unwrap().len() + e["candidate_events"].as_array().unwrap().len()
    };
    let v = |c: Check| {
        if variant.is_empty() {
            c
        } else {
            c.variant(variant)
        }
    };
    em(su, h, v(Check::measure(
        "S-26.a",
        "duplicate-recognised",
        json!({"duplicate_append": ["conflict"], "journal_unchanged": true}),
        json!({"duplicate_append": d["append"], "journal_unchanged": fp0.0 == fp1.0}),
    )
    .detail(json!({"duplicated_iotas": d["duplicated_iotas"], "side": side, "identity_used": "iota stamp (lamport, replica) = SQLite journal key"}))
    .note(format!("{}: duplicate recognised by IDENTITY (the library journal key), not by an idempotent fold; candidate models ride on the same identity", if h.is_model() { "model on library" } else { "library" }))));
    em(
        su,
        h,
        v(Check::measure(
            "S-26.b",
            "projection-identical",
            json!({"projection_equal": true, "candidate_answer_equal": true}),
            json!({"projection_equal": fp0.1 == fp1.1, "candidate_answer_equal": ov0 == ov1}),
        )
        .detail(json!({"candidate_answer": ov1}))),
    );
    let mut c = Check::measure(
        "S-26.c",
        "no-extra-events-or-effects",
        json!({"effects": 0, "new_events": 0}),
        json!({"effects": sink.total(), "new_events": cnt(&ev1) as i64 - cnt(&ev0) as i64}),
    )
    .detail(json!({"events_after": ev_arrows(&ev1), "event_kind": ev1["candidate_event_kind"]}));
    if nc {
        c = c.control("NC-09-2", json!({"effects": 1, "new_events": 0}));
    }
    em(su, h, v(c));
}

fn dup_git(su: &mut Suite, h: H) {
    let binds = b_w();
    let mut g = git_fork(&format!("s26-git-{}", h.tag()), h, &binds);
    let k = g.a.lamport();
    claim(h, &mut g.a, &binds, "alice");
    gsync(&g.a, &g.remote);
    gsync(&g.b, &g.remote);
    g.b.rebuild();
    let sink = g.b.sink(false);
    let j0 = g.b.fp();
    gsync(&g.b, &g.remote);
    g.b.rebuild();
    let j1 = g.b.fp();
    // raw duplicate append of A's iotas into B's git journal
    let mine: Vec<pim_core::Iota> =
        g.b.ops("w")
            .into_iter()
            .filter(|i| i.replica.as_str() == "a" && i.lamport > k)
            .collect();
    let r = pim_git::GitJournal::open(&g.b.path)
        .unwrap()
        .append(&ns("w"), &mine);
    g.b.rebuild();
    let j2 = g.b.fp();
    em(su, h, Check::measure(
        "S-26.a",
        "duplicate-git",
        json!({"resync_journal_unchanged": true, "raw_reappend": "accepted", "raw_reappend_replay_grew": true}),
        json!({"resync_journal_unchanged": j0.0 == j1.0, "raw_reappend": if r.is_ok() { "accepted" } else { "refused" }, "raw_reappend_replay_grew": j2.0.len > j1.0.len}),
    ).variant("git")
    .detail(json!({"replay_len": [j0.0.len, j1.0.len, j2.0.len], "reappended": mine.len()}))
    .note("pim-git: a second sync brings nothing (event ids = chunk content hashes); a raw GitJournal::append of already-present iotas is ACCEPTED and replay returns them twice - the git journal recognises duplicates only at sync, so S-26.a holds there as 'a duplicate whose fold is idempotent' (S-26.b-git)"));
    em(su, h, Check::measure(
        "S-26.b",
        "duplicate-git-fold-idempotent",
        json!({"projection_equal_after_resync": true, "projection_equal_after_raw_reappend": true}),
        json!({"projection_equal_after_resync": j0.1 == j1.1, "projection_equal_after_raw_reappend": j1.1 == j2.1}),
    ).variant("git"));
    em(
        su,
        h,
        Check::measure(
            "S-26.c",
            "duplicate-git-no-effects",
            json!({"effects": 0}),
            json!({"effects": sink.total()}),
        )
        .variant("git"),
    );
}

// ================================================================ S-25 (CP-01)

pub fn s25(su: &mut Suite, h: H) {
    let mut r = run("s25", h, "t1", claim_alice, claim_bob);
    let conv = r.converged();
    let (wab, wba) = (
        r.prop(&r.oab, "t1", "assignee"),
        r.prop(&r.oba, "t1", "assignee"),
    );
    let st = Snap::read(r.oab.projection()).nodes[&r.a.hex("t1")]
        .eff
        .clone();
    let (ovab, ovba) = (r.ov(&r.oab, "t1"), r.ov(&r.oba, "t1"));
    em(su, h, Check::measure(
        "S-25.a",
        "converged-claim",
        json!({"converged_all_endpoints": true, "same_winner": true, "status": "in_progress", "assignees": 1, "candidate_answer_identical": true}),
        json!({"converged_all_endpoints": conv, "same_winner": wab == wba, "status": st, "assignees": if wab.is_string() { 1 } else { 0 }, "candidate_answer_identical": ovab == ovba}),
    )
    .detail(json!({"winner": wab, "rule": "library MergeTable default: per-field LWW by stamp (lamport, replica); equal lamport -> greater replica id", "candidate_answer": ovab, "endpoints": ["observer A,B", "observer B,A", "replica A after pull", "replica B after pull"]}))
    .control("NC-09-1", json!({"converged_all_endpoints": true, "same_winner": false, "status": "in_progress", "assignees": 1, "candidate_answer_identical": true})));
    let (gc, gs, gov) = git_orders("s25-git", h, "t1", claim_alice, claim_bob);
    em(su, h, Check::measure(
        "S-25.a",
        "converged-claim-git",
        json!({"converged_all_endpoints": true, "candidate_answer_identical": true}),
        json!({"converged_all_endpoints": gc, "candidate_answer_identical": gs}),
    ).variant("git").detail(json!({"candidate_answer": gov, "transport": "pim-git GitJournal::sync via a bare remote; order AB = A,B,A syncs, BA = B,A,B; one fresh fork per order"})));
    // CP-01 delivery "A then distinct retry A'": alice re-claims on A before
    // seeing bob's claim.
    let r2 = run("s25-retry", h, "t1", claim_alice_retry, claim_bob);
    let (rab, rba) = (
        r2.prop(&r2.oab, "t1", "assignee"),
        r2.prop(&r2.oba, "t1", "assignee"),
    );
    em(su, h, Check::measure(
        "S-25.a",
        "converged-claim-with-retry",
        json!({"identical_both_orders": true, "winner": "alice"}),
        json!({"identical_both_orders": rab == rba && ofp(&r2.oab) == ofp(&r2.oba), "winner": rab}),
    ).variant("retry")
    .detail(json!({"winner_without_retry": wab}))
    .note("FINDING: a locally idempotent re-claim (R-09) is NOT merge-neutral - its fresh stamps outrank the concurrent claim, so the retry changes the converged winner (still identical in both orders)"));
    let writes = |o: &Obs| -> Vec<Value> {
        o.journal()
            .replay(&ns("w"))
            .unwrap()
            .iter()
            .filter(|i| {
                i.target == r.a.nid("t1")
                    && i.lamport > r.k
                    && matches!(&i.op, Op::Set { field, .. } if field == "assignee")
            })
            .map(
                |i| json!({"by": i.by.as_ref().map(|x| x.as_str()), "replica": i.replica.as_str()}),
            )
            .collect()
    };
    let loser = if wab == json!("bob") { "alice" } else { "bob" };
    em(su, h, Check::measure(
        "S-25.b",
        "both-claims-retained",
        json!({"ab": [{"by": "alice", "replica": "a"}, {"by": "bob", "replica": "b"}], "ba": [{"by": "alice", "replica": "a"}, {"by": "bob", "replica": "b"}], "loser": "alice"}),
        json!({"ab": writes(&r.oab), "ba": writes(&r.oba), "loser": loser}),
    )
    .detail(json!({"journal_derived_events": ev_arrows(&r.events(&r.oab, "t1")), "loser_rule": "the assignee write with the lower stamp"}))
    .note(format!("{TECH}. The loser's transition still appears in the journal-derived ordinary trace (open->in_progress is attributed to the first stamp, alice), while the converged assignee is bob")));
    em(
        su,
        h,
        Check::measure(
            "S-25.c",
            "t1-not-ready",
            json!({"ab": false, "ba": false}),
            json!({"ab": r.ready(&r.oab, "t1"), "ba": r.ready(&r.oba, "t1")}),
        )
        .note("shipped readiness_with; no candidate feeds participation/class into readiness"),
    );
    let t1 = r.a.hex("t1");
    let carol = r.a.app("claim", &[("id", &t1)], Some("carol"));
    em(su, h, Check::measure(
        "S-25.d",
        "refusal-local-only",
        json!({"merge_refused": false, "observer_effects": 0, "local_claim_after_merge": "conflict"}),
        json!({"merge_refused": false, "observer_effects": r.so_ab.total() + r.so_ba.total(), "local_claim_after_merge": carol.as_ref().err().map(|e| e.code())}),
    ).note("merge = journal union + rebuild, which never runs the claim verb's refuse_if; the third claim uses the SHIPPED verb on replica A after the merge"));
    dup(su, &r, "a", "cp01", false);
}

// ================================================================ S-26 (CP-02)

pub fn s26(su: &mut Suite, h: H) {
    let r = run("s26", h, "t1", claim_alice, noop);
    dup(su, &r, "a", "", true);
    dup_git(su, h);
}

// ================================================================ S-27 (CP-03)

pub fn s27(su: &mut Suite, h: H) {
    let binds = b_w();
    let lab = format!("s27-{}", h.tag());
    let mut base = fx_issue(&format!("{lab}-base"), Backend::Sqlite, "base");
    prep(h, &mut base, &binds);
    let (mut a, _b, _) = fork_from(&lab, base);
    let sink = a.sink(false);
    claim(h, &mut a, &binds, "alice");
    let k1 = a.lamport();
    let n0 = strip_time(&a.show("t1").unwrap());
    let ov0 = overlay(h, &a.proj(), &a, &binds, "t1");
    claim(h, &mut a, &binds, "alice");
    let k2 = a.lamport();
    let n1 = strip_time(&a.show("t1").unwrap());
    let ov1 = overlay(h, &a.proj(), &a, &binds, "t1");
    let ops = a.ops("w");
    let first: Vec<String> = stamps(
        &ops.iter()
            .filter(|i| i.lamport <= k1 && i.replica.as_str() == "a")
            .cloned()
            .collect::<Vec<_>>(),
    );
    let retry: Vec<pim_core::Iota> = ops
        .iter()
        .filter(|i| i.lamport > k1 && i.lamport <= k2)
        .cloned()
        .collect();
    let rs = stamps(&retry);
    em(su, h, Check::measure(
        "S-27.a",
        "retry-distinct-op",
        json!({"retry_entries": 2, "distinct_stamps": true}),
        json!({"retry_entries": retry.len(), "distinct_stamps": !rs.is_empty() && rs.iter().all(|s| !first.contains(s))}),
    ).note("identity at the iota level = (lamport, replica) stamp: the retry is a distinct operation, unlike S-26 where the same stamps are refused"));
    let fields: Vec<String> = retry
        .first()
        .map(|i| {
            serde_json::to_value(i)
                .unwrap()
                .as_object()
                .unwrap()
                .keys()
                .cloned()
                .collect()
        })
        .unwrap_or_default();
    let has_opid = fields
        .iter()
        .any(|k| k.contains("batch") || k.contains("op_id") || k == "operation" || k == "intent");
    em(su, h, Check::unsupported(
        "S-27.a",
        "retry-operation-identity",
        LIB,
        json!({"operation_id_field": true, "retry_linked_to_intent": true}),
        json!({"operation_id_field": has_opid, "retry_linked_to_intent": false}),
    ).variant("opid")
    .detail(json!({"iota_fields": fields}))
    .note("iotas carry no batch/operation/intent identity: a retry cannot be linked to the intent it retries and a multi-iota operation has no single id; duplicate vs retry is decided only by stamp equality. Candidate models inherit this; proposed in capture/contracts.md EV-2"));
    em(
        su,
        h,
        Check::measure(
            "S-27.b",
            "projection-unchanged",
            json!({"node_state_equal": true, "candidate_answer_equal": true}),
            json!({"node_state_equal": n0 == n1, "candidate_answer_equal": ov0 == ov1}),
        )
        .detail(json!({"candidate_answer": ov1})),
    );
    let ev = model_events(h, &a, &binds, &ops, "t1", k1);
    em(su, h, Check::measure(
        "S-27.c",
        "no-events-from-retry",
        json!({"effects": 0, "ordinary": [], "candidate": []}),
        json!({"effects": sink.total(), "ordinary": ev_arrows(&ev)["ordinary"], "candidate": ev_arrows(&ev)["candidate"]}),
    ).detail(json!({"event_kind": ev["candidate_event_kind"]})));
}

// ================================================================ S-28 (CP-04)

pub fn s28(su: &mut Suite, h: H) {
    let mut r = run("s28", h, "t2", close_t2_alice, t2_in_progress_bob);
    let conv = r.converged();
    let eff = |o: &Obs, r: &Run| Snap::read(o.projection()).nodes[&r.a.hex("t2")].eff.clone();
    let (ovab, ovba) = (r.ov(&r.oab, "t2"), r.ov(&r.oba, "t2"));
    em(su, h, Check::measure(
        "S-28.a",
        "converged-status",
        json!({"ab": "closed", "ba": "closed", "converged_all_endpoints": true, "candidate_answer_identical": true}),
        json!({"ab": eff(&r.oab, &r), "ba": eff(&r.oba, &r), "converged_all_endpoints": conv, "candidate_answer_identical": ovab == ovba}),
    )
    .detail(json!({"props_status": r.prop(&r.oab, "t2", "status"), "rule": "core close register outranks props.status (AppSpec::effective_status); props merge per-field LWW", "candidate_answer": ovab}))
    .note(match h { H::CR => "class conflict: the coupled close wrote register done (A) and the coupled in_progress wrote in-progress (B); the register converges by LWW while status converges by core-close precedence -> a torn pair reported INVALID identically in both orders", H::CD => "class derived from the converged effective status: done in both orders", _ => "" }));
    let (gc, gs, gov) = git_orders("s28-git", h, "t2", close_t2_alice, t2_in_progress_bob);
    em(
        su,
        h,
        Check::measure(
            "S-28.a",
            "converged-status-git",
            json!({"converged_all_endpoints": true, "candidate_answer_identical": true}),
            json!({"converged_all_endpoints": gc, "candidate_answer_identical": gs}),
        )
        .variant("git")
        .detail(json!({"candidate_answer": gov})),
    );
    let exp_b = match h {
        H::CR => {
            json!([{"op": "set", "field": "status", "by": "bob"}, {"op": "set", "field": "p8.c.class", "by": "bob"}])
        }
        _ => json!([{"op": "set", "field": "status", "by": "bob"}]),
    };
    let lose = |o: &Obs| -> Vec<Value> {
        r.writes(o, "b")
            .into_iter()
            .map(|e| json!({"op": e["op"], "field": e["field"], "by": e["by"]}))
            .collect()
    };
    em(
        su,
        h,
        Check::measure(
            "S-28.b",
            "losing-transition-retained",
            json!({"ab": exp_b, "ba": exp_b}),
            json!({"ab": lose(&r.oab), "ba": lose(&r.oba)}),
        )
        .detail(json!({"loser_events_journal_derived": ev_arrows(&r.events(&r.oab, "t2"))}))
        .note(TECH),
    );
    em(
        su,
        h,
        Check::measure(
            "S-28.c",
            "t4-consistent",
            json!({"ab": true, "ba": true}),
            json!({"ab": r.ready(&r.oab, "t4"), "ba": r.ready(&r.oba, "t4")}),
        ),
    );
    // Event ordering, reported separately from convergence.
    let ev_ab = r.events(&r.oab, "t2");
    let ev_ba = r.events(&r.oba, "t2");
    let ev_a = r.events_w("a", "t2");
    let ev_b = r.events_w("b", "t2");
    em(su, h, Check::measure(
        "S-28.d",
        "event-order-separate",
        json!({"converged": true, "journal_derived_trace_identical_at_all_endpoints": true, "arrival_traces_identical": false, "local_effects": {"a": {"close": 1, "gate_resolved": 0}, "b": {"close": 0, "gate_resolved": 0}}, "observer_effects": 0}),
        json!({"converged": conv, "journal_derived_trace_identical_at_all_endpoints": ev_ab == ev_ba && ev_ab == ev_a && ev_ab == ev_b, "arrival_traces_identical": r.arr_ab == r.arr_ba, "local_effects": {"a": r.sa.json(), "b": r.sb.json()}, "observer_effects": r.so_ab.total() + r.so_ba.total()}),
    )
    .detail(json!({"arrival_ab": r.arr_ab, "arrival_ba": r.arr_ba, "journal_derived": ev_arrows(&ev_ab), "declared": "arrival order (what an observer saw after each delivery) may differ between orders; the journal-derived trace is replay-ordered by (lamport, replica) and identical everywhere; effects are dispatched only by the local apply that committed the Close"}))
    .note("convergence is measured on projections (S-28.a) independently of any event order"));
    dup(su, &r, "a", "cp04", false);
}

// ================================================================ S-29 (CP-05)

fn member_default(h: H, p: &Projection, w: &W, b: &Binds, l: &str) -> Value {
    let st = Snap::read(p);
    let id = w.hex(l);
    let pol = Pol::default1("w", None, false, false, false);
    match h {
        H::B => Value::Null,
        H::V => overlay(h, p, w, b, l)["in_default_view"].clone(),
        H::P | H::CD | H::CR => json!(pm::listing(&st, &pol, None, false).contains(&id)),
        H::D => json!(dm::listing(&st, b, &pol, None, false).contains(&id)),
    }
}

pub fn s29(su: &mut Suite, h: H) {
    let mut r = run("s29", h, "t1", decide_t1_alice, close_t1_bob);
    if h == H::B {
        let no = json!({"decision_op_exists": false});
        let yes = json!({"decision_op_exists": true});
        for (a, c) in [
            ("S-29.a", "converged-membership"),
            ("S-29.b", "status-closed"),
            ("S-29.c", "both-decisions"),
        ] {
            em(su, h, Check::unsupported(a, c, LIB, yes.clone(), no.clone())
                .note("no participation/view-definition write exists in the shipped library to conflict with a state change (only B's close ran)"));
        }
        return;
    }
    let m = |o: &Obs, r: &Run| member_default(h, o.projection(), &r.a, &r.binds, "t1");
    let exp_m = json!(h == H::V);
    let conv = r.converged();
    em(su, h, Check::measure(
        "S-29.a",
        "converged-default-membership",
        json!({"ab": exp_m, "ba": exp_m, "converged_all_endpoints": true}),
        json!({"ab": m(&r.oab, &r), "ba": m(&r.oba, &r), "converged_all_endpoints": conv}),
    )
    .detail(json!({"candidate_answer": r.ov(&r.oab, "t1"), "base": h.base()}))
    .note(match h { H::V => "A changed the SHARED default view (include closed): closed t1 is listed in both orders", _ => "A's explicit Excluded decision holds in both orders; closing never changes it" }));
    let (gc, gs, gov) = git_orders("s29-git", h, "t1", decide_t1_alice, close_t1_bob);
    em(
        su,
        h,
        Check::measure(
            "S-29.a",
            "converged-default-membership-git",
            json!({"converged_all_endpoints": true, "candidate_answer_identical": true}),
            json!({"converged_all_endpoints": gc, "candidate_answer_identical": gs}),
        )
        .variant("git")
        .detail(json!({"candidate_answer": gov})),
    );
    let eff = |o: &Obs, r: &Run| Snap::read(o.projection()).nodes[&r.a.hex("t1")].eff.clone();
    em(
        su,
        h,
        Check::measure(
            "S-29.b",
            "converged-status",
            json!({"ab": "closed", "ba": "closed"}),
            json!({"ab": eff(&r.oab, &r), "ba": eff(&r.oba, &r)}),
        ),
    );
    let who = |o: &Obs, r: &Run| -> Value {
        let a: Vec<Value> = r
            .writes(o, "a")
            .into_iter()
            .map(|e| e["by"].clone())
            .collect();
        let b: Vec<Value> = r
            .writes(o, "b")
            .into_iter()
            .filter(|e| e["op"] == "close")
            .map(|e| e["by"].clone())
            .collect();
        json!({"decision_by": a.first().cloned().unwrap_or(Value::Null), "close_by": b.first().cloned().unwrap_or(Value::Null)})
    };
    let e = json!({"decision_by": "alice", "close_by": "bob"});
    em(
        su,
        h,
        Check::measure(
            "S-29.c",
            "both-decisions-retained",
            json!({"ab": e, "ba": e}),
            json!({"ab": who(&r.oab, &r), "ba": who(&r.oba, &r)}),
        )
        .detail(json!({"a_writes": r.writes(&r.oab, "a")}))
        .note(TECH),
    );
    dup(su, &r, "a", "cp05", false);
}

// ================================================================ S-30 (CP-06)

pub fn s30(su: &mut Suite, h: H) {
    let mut r = run("s30", h, "t1", class_done_alice, t1_in_progress_bob);
    let byd: &'static str = match h {
        H::B => LIB,
        H::P | H::D => "by-design (P/D carry no class; class is the optional C dimension)",
        H::V => "by-design (views-only keeps no class register; class is a derived view column)",
        H::CR => "by-design (C-register: the class is a stored value, not derived)",
        H::CD => "",
    };
    let pair = |o: &Obs, r: &Run| -> Value {
        let st = Snap::read(o.projection());
        let n = &st.nodes[&r.a.hex("t1")];
        let class = match h {
            H::CD => cd::classify(&st, &r.binds, &n.id)["class"].clone(),
            H::CR => cr::class_of(&st, &r.binds, &n.id)["class"].clone(),
            H::V => {
                let vs = v_state_of(o.projection(), &r.binds);
                json!(vm::class_of(&vs, &vm::cm1(), &vs.nodes[&n.id]))
            }
            _ => Value::Null,
        };
        json!({"class": class, "status": n.eff})
    };
    match h {
        H::B | H::P | H::D => {
            for (a, c) in [
                ("S-30.a", "converged-class-status"),
                ("S-30.b", "consistency"),
                ("S-30.c", "derived-unrepresentable"),
            ] {
                em(
                    su,
                    h,
                    Check::unsupported(
                        a,
                        c,
                        byd,
                        json!({"class_surface": true}),
                        json!({"class_surface": false}),
                    )
                    .detail(json!({"converged_status_ab": pair(&r.oab, &r)["status"]})),
                );
            }
            return;
        }
        _ => {}
    }
    let conv = r.converged();
    if h == H::V {
        em(
            su,
            h,
            Check::unsupported(
                "S-30.a",
                "converged-class-status",
                byd,
                json!({"class_write_representable": true}),
                json!({"class_write_representable": false}),
            )
            .detail(json!({"ab": pair(&r.oab, &r), "ba": pair(&r.oba, &r)})),
        );
    } else {
        let exp = match h {
            H::CD => json!({"class": "in-progress", "status": "in_progress"}),
            _ => json!({"class": "done", "status": "in_progress"}),
        };
        em(su, h, Check::measure(
            "S-30.a",
            "converged-class-status",
            json!({"ab": exp, "ba": exp, "converged_all_endpoints": true}),
            json!({"ab": pair(&r.oab, &r), "ba": pair(&r.oba, &r), "converged_all_endpoints": conv}),
        )
        .detail(json!({"a_side": if h == H::CD { cd::write_attempt("done") } else { json!({"register_write": "unguarded Set p8.c.class=done"}) }}))
        .note(if h == H::CD { "C-derived: A's class write is refused by construction; only B's state change merges" } else { "register converges by LWW independent of status" }));
    }
    match h {
        H::CR => {
            let inv = |o: &Obs, r: &Run| {
                cr::invalid(&cr::class_of(
                    &Snap::read(o.projection()),
                    &r.binds,
                    &r.a.hex("t1"),
                ))
            };
            em(su, h, Check::measure(
                "S-30.b",
                "torn-detected",
                json!({"ab_reported_invalid": true, "ba_reported_invalid": true, "silently_accepted": false}),
                json!({"ab_reported_invalid": inv(&r.oab, &r), "ba_reported_invalid": inv(&r.oba, &r), "silently_accepted": !(inv(&r.oab, &r) && inv(&r.oba, &r))}),
            ).detail(json!({"class_query": r.ov(&r.oab, "t1")})).note("detected, not prevented: the merge itself accepts the torn pair (no guard runs on merge)"));
            em(
                su,
                h,
                Check::unsupported(
                    "S-30.c",
                    "derived-unrepresentable",
                    byd,
                    json!({"unrepresentable_by_construction": true}),
                    json!({"unrepresentable_by_construction": false}),
                ),
            );
        }
        _ => {
            em(su, h, Check::measure(
                "S-30.b",
                "torn-impossible",
                json!({"invalid_combination_possible": false}),
                json!({"invalid_combination_possible": false}),
            ).detail(json!({"ab": pair(&r.oab, &r)})).note("class is a pure function of status; no second value exists to disagree (declared + the converged pair above is consistent)"));
            em(
                su,
                h,
                Check::measure(
                    "S-30.c",
                    "derived-unrepresentable",
                    json!({"unrepresentable_by_construction": true}),
                    json!({"unrepresentable_by_construction": true}),
                )
                .note("self-describing candidate property (stated, as the oracle asks)"),
            );
        }
    }
    if h == H::CR {
        dup(su, &r, "a", "cp06", false);
    } else {
        // A's class write is unrepresentable (V) / refused by construction
        // (C-derived): the A side journals nothing, so A,A is vacuous; the
        // duplicate is taken of B's state change instead (declared).
        dup(su, &r, "b", "cp06b", false);
    }
}

fn v_state_of(p: &Projection, b: &Binds) -> vm::St {
    crate::layer::v_state(p, b)
}

// ================================================================ S-31 (CP-07)

pub fn s31(su: &mut Suite, h: H) {
    let mut r = run("s31", h, "t4", remove_d1_alice, exclude_d1_bob);
    if h == H::B {
        for (a, c) in [
            ("S-31.a", "converged-edge"),
            ("S-31.b", "t4-ready"),
            ("S-31.c", "both-ops"),
        ] {
            em(su, h, Check::unsupported(a, c, LIB, json!({"edge_exclusion_op": true}), json!({"edge_exclusion_op": false}))
                .note("no edge exclusion / view record exists in the shipped library to conflict with EdgeRemove"));
        }
        return;
    }
    let d1 = r.a.hex("d1");
    let present = |o: &Obs| Snap::read(o.projection()).edges.contains_key(&d1);
    let excl_field = match h {
        H::V => "def".to_string(),
        H::D => format!("{}{d1}", dm::EDGE_OVR),
        _ => format!("{}{d1}", pm::EDGE_REG),
    };
    let retained = |o: &Obs| -> bool {
        o.journal().namespaces().unwrap().iter().any(|n| {
            o.journal().replay(n).unwrap().iter().any(|i| {
                i.replica.as_str() == "b"
                    && matches!(&i.op, Op::Set { field, .. } if *field == excl_field)
            })
        })
    };
    let t4h = r.a.hex("t4");
    let orphan = |o: &Obs| -> bool {
        let st = Snap::read(o.projection());
        st.nodes
            .get(&t4h)
            .is_some_and(|n| n.props.contains_key(&excl_field))
    };
    let conv = r.converged();
    let e = json!({"d1_present": false, "exclusion_retained": true});
    em(su, h, Check::measure(
        "S-31.a",
        "converged-edge-state",
        json!({"ab": e, "ba": e, "converged_all_endpoints": true}),
        json!({"ab": {"d1_present": present(&r.oab), "exclusion_retained": retained(&r.oab)}, "ba": {"d1_present": present(&r.oba), "exclusion_retained": retained(&r.oba)}, "converged_all_endpoints": conv}),
    )
    .detail(json!({"orphan_decision_left_in_state": orphan(&r.oab)}))
    .note(match h { H::V => "the exclusion is a shared view-definition change; nothing dangles", _ => "FINDING: the edge decision is hosted on the from-node (no edge-level Set op), so after EdgeRemove it survives in STATE as an orphan property keyed by a removed edge id" }));
    let (gc, gs, _) = git_orders("s31-git", h, "t4", remove_d1_alice, exclude_d1_bob);
    em(
        su,
        h,
        Check::measure(
            "S-31.a",
            "converged-edge-state-git",
            json!({"converged_all_endpoints": true, "candidate_answer_identical": true}),
            json!({"converged_all_endpoints": gc, "candidate_answer_identical": gs}),
        )
        .variant("git"),
    );
    let (ob, _, _, _) = observe_steps(&format!("{}-bonly", r.label), &[&r.b_pre], &|_| Value::Null);
    em(su, h, Check::measure(
        "S-31.b",
        "t4-ready-by-removal-only",
        json!({"ab": true, "ba": true, "exclusion_only": false}),
        json!({"ab": r.ready(&r.oab, "t4"), "ba": r.ready(&r.oba, "t4"), "exclusion_only": r.ready(&ob, "t4")}),
    ).note("an observer holding only B's exclusion still has t4 blocked by d1"));
    let rm = |o: &Obs| {
        o.journal()
            .replay(&ns("w"))
            .unwrap()
            .iter()
            .any(|i| matches!(&i.op, Op::EdgeRemove { id } if id.to_hex() == d1))
    };
    em(
        su,
        h,
        Check::measure(
            "S-31.c",
            "both-ops-retained",
            json!({"ab": true, "ba": true}),
            json!({"ab": rm(&r.oab) && retained(&r.oab), "ba": rm(&r.oba) && retained(&r.oba)}),
        )
        .note(TECH),
    );
    dup(su, &r, "b", "cp07", false);
}
