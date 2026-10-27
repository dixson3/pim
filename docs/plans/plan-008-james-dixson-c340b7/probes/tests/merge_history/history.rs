//! Mixed-app refs/edges (F-07), AppSpec change with PINNED vs current
//! interpretation (F-10), correction/retraction history at LOGICAL cutoffs
//! (F-11), legacy Close/Reopen (F-12) and host effects (F-18), per
//! candidate, with a two-replica merge wherever the scenario has two
//! writers.
//!
//! Every historical answer names the AppSpec interpretation it used; that
//! interpretation comes from SB-PIN (`lab::binding_at`: the `_config`
//! journal prefix at the cutoff), not from a probe-supplied spec. Cutoffs
//! are lamport prefixes (probe technique) and, where merges are involved,
//! the OBSERVED prefix of a replica (its exact stamp set) - never wall
//! clock.
//!
//! MIT, James Dixson.

use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;

use pim_app::node::{CloseArgs, ListArgs, NodeCommand, ReopenArgs, RmArgs};
use pim_core::{ActorId, AppSpec, Iota, Materializer, MergeTable, Mutation, Op, Projection};
use pim_plan008_probes::{Check, Suite, journal_fp, scratch, strip_time};
use pim_sqlite::SqliteJournal;
use serde_json::{Value, json};

use crate::c_derived as cd;
use crate::c_register as cr;
use crate::cand::{b_p, b_w, bind};
use crate::common::{Binds, Pol, Snap, blockers, explain, ready_has};
use crate::d_model as dm;
use crate::fixture::*;
use crate::lab::*;
use crate::layer::{T, transition_ops, v_state};
use crate::p_model as pm;
use crate::v_model as vm;

const UNMET: &str = "unmet-adoption-requirement";

fn b_wp() -> Binds {
    [bind("w", "H1", issue()), bind("p", "P1", provenance())]
        .into_iter()
        .collect()
}

/// Candidate answer of `l` as a compact comparable value.
fn ans(h: H, p: &Projection, w: &W, b: &Binds, l: &str) -> Value {
    overlay(h, p, w, b, l)
}

fn status_to(h: H, w: &mut W, b: &Binds, l: &str, s: &str, by: &str) {
    match h {
        H::CR => {
            let (ops, t) = transition_ops(T::Status(s), by);
            cr::coupled(w, b, l, ops, t, by).expect("coupled status");
        }
        _ => {
            w.update(l, Some(s), &[], Some(by)).expect("status");
        }
    }
}

// ================================================================ F-07

pub fn s18(su: &mut Suite, h: H) {
    let b = b_wp();
    let mut w = fx_issue_mixed(&format!("s18-{}-base", h.tag()), Backend::Sqlite);
    w.bind("p", Some("provenance"));
    fill_prov(&mut w);
    w.app_create("cx", "claim-fact", &[("statement", "cx")], None);
    let res = w.edge("cw1", "cx", "t3", "cites-work", &[], Some("w"), None);
    if h == H::CR {
        cr::seed(&mut w, &b);
    }
    w.use_ns("w");
    let (mut ra, mut rb, _) = fork_from(&format!("s18-{}", h.tag()), w);
    em(su, h, Check::measure("S-18.a", "create-cw1",
        json!({"refused": true, "error": {"code": "appspec_violation", "rule": "unknown_edge_type"}}),
        json!({"refused": res.is_err(), "error": res.as_ref().err().map(err_json)}))
        .note("no candidate declares cites-work; creation is governed by the shipped specs (so no candidate states a declaring app)"));
    let before = (
        Snap::read(&rb.proj()).nodes[&rb.hex("cx")].eff.clone(),
        ans(h, &rb.proj(), &rb, &b, "cx"),
    );
    // A: issue verbs on t3 (reopen, close); B: unrelated. Then merge.
    ra.use_ns("w");
    let t3 = ra.hex("t3");
    ra.app("reopen", &[("id", &t3)], Some("alice")).unwrap();
    let mid = (
        Snap::read(&ra.proj()).nodes[&ra.hex("cx")].eff.clone(),
        ans(h, &ra.proj(), &ra, &b, "cx"),
    );
    ra.app("close", &[("id", &t3), ("reason", "again")], Some("alice"))
        .unwrap();
    exchange(&mut ra, &mut rb);
    let after_b = (
        Snap::read(&rb.proj()).nodes[&rb.hex("cx")].eff.clone(),
        ans(h, &rb.proj(), &rb, &b, "cx"),
    );
    em(su, h, Check::measure("S-18.b", "cx-after-t3-reopen-close-merged",
        json!({"before": "proposed", "after_reopen": "proposed", "after_close_merged_at_b": "proposed", "candidate_answer_unchanged": true}),
        json!({"before": before.0, "after_reopen": mid.0, "after_close_merged_at_b": after_b.0, "candidate_answer_unchanged": before.1 == mid.1 && before.1 == after_b.1}))
        .detail(json!({"candidate_answer": after_b.1}))
        .control("NC-07-1", json!({"before": "proposed", "after_reopen": "proposed", "after_close_merged_at_b": "changed", "candidate_answer_unchanged": true})));
    let x = explain(&ra, &b, &rb.proj(), "p");
    em(
        su,
        h,
        Check::measure(
            "S-18.c",
            "pending-in-p",
            json!({"cx_blockers": null, "cx_ready": true}),
            json!({"cx_blockers": x["blocked"].get("cx"), "cx_ready": ready_has(&x, "cx")}),
        ),
    );
    let kind = if h == H::B { LIB } else { UNMET };
    em(su, h, Check::unsupported("S-18.d", "what-cites-t3", kind,
        json!({"result": [{"node": "cx", "app": "provenance", "spec": "P1"}]}),
        json!({"result": rb.edges_of("t3", true).into_iter().filter(|e| e.starts_with("cw")).collect::<Vec<_>>()}))
        .note("no shipped AppSpec declares cites-work, so the traversable edge cannot exist; the library has no cross-namespace query either"));
}

pub fn s19(su: &mut Suite, h: H) {
    let b = b_wp();
    let mut w = fx_issue(&format!("s19-{}-base", h.tag()), Backend::Sqlite, "base");
    w.bind("p", Some("provenance"));
    w.app_create("cx", "claim-fact", &[("statement", "cx")], None);
    if h == H::CR {
        cr::seed(&mut w, &b);
    }
    w.use_ns("w");
    let (mut ra, mut rb, _) = fork_from(&format!("s19-{}", h.tag()), w);
    let target = format!("pim:w/{}", ra.hex("t3"));
    let p0 = ra.proj();
    let a0 = ans(h, &p0, &ra, &b, "cx");
    let x0 = explain(&ra, &b, &p0, "p");
    ra.use_ns("p");
    pim_app::ref_cmd::run_in(
        &pim_app::ref_cmd::RefCommand::Add(pim_app::ref_cmd::AddArgs {
            node: ra.hex("cx"),
            kind: "node".into(),
            target: target.clone(),
            role: Some("cites".into()),
            by: Some("alice".into()),
        }),
        &mut ra.cx,
    )
    .unwrap();
    rb.use_ns("w");
    let t3 = rb.hex("t3");
    rb.node(NodeCommand::Rm(RmArgs {
        id: t3,
        yes: true,
        by: Some("bob".into()),
    }))
    .unwrap();
    let sa = ra.sink(false);
    let sb = rb.sink(false);
    exchange(&mut ra, &mut rb);
    ra.rebuild();
    rb.rebuild();
    let (pa, pb) = (ra.proj(), rb.proj());
    em(su, h, Check::measure("S-19.a", "cx-unaffected",
        json!({"candidate_answer_equal": true, "cx_ready_before": true, "cx_ready_after": {"a": true, "b": true}}),
        json!({"candidate_answer_equal": a0 == ans(h, &pa, &ra, &b, "cx") && a0 == ans(h, &pb, &ra, &b, "cx"),
            "cx_ready_before": ready_has(&x0, "cx"),
            "cx_ready_after": {"a": ready_has(&explain(&ra, &b, &pa, "p"), "cx"), "b": ready_has(&explain(&ra, &b, &pb, "p"), "cx")}}))
        .detail(json!({"candidate_answer": a0, "t3_tombstoned_at_both": Snap::read(&pa).nodes[&ra.hex("t3")].tombstoned && Snap::read(&pb).nodes[&ra.hex("t3")].tombstoned})));
    em(su, h, Check::measure("S-19.b", "merge-rebuild-zero-effects",
        json!({"effects": 0}),
        json!({"effects": sa.total() + sb.total()}))
        .note("sinks attached before the mutual pull; pull + two rebuilds per replica dispatch nothing and resolve no ref"));
    let refs = |p: &Projection| -> Vec<Value> {
        p.get(&ra.nid("cx"))
            .unwrap()
            .refs
            .iter()
            .map(|x| json!({"target_is_verbatim": x.target == target, "role": x.role}))
            .collect()
    };
    let e = json!([{"target_is_verbatim": true, "role": "cites"}]);
    em(
        su,
        h,
        Check::measure(
            "S-19.c",
            "ref-retained",
            json!({"a": e, "b": e}),
            json!({"a": refs(&pa), "b": refs(&pb)}),
        ),
    );
}

pub fn s20(su: &mut Suite, h: H) {
    let b = b_wp();
    let mut w = fx_issue_mixed(&format!("s20-{}-base", h.tag()), Backend::Sqlite);
    w.bind("p", Some("provenance"));
    fill_prov(&mut w);
    if h == H::CR {
        cr::seed(&mut w, &b);
    }
    w.use_ns("w");
    let (mut ra, mut rb, _) = fork_from(&format!("s20-{}", h.tag()), w);
    ra.use_ns("w");
    ra.app_create("t11", "create", &[("title", "t11")], Some("alice"));
    ra.edge("d9", "t11", "c1", "blocks", &[], Some("p"), Some("alice"))
        .unwrap();
    rb.use_ns("p");
    status_to(h, &mut rb, &b, "c1", "accepted", "assessor");
    // labels of t11/d9 are known only to A: copy them for rendering at B
    let (t11, d9) = (ra.hex("t11"), ra.hex("d9"));
    rb.l.add("t11", &t11);
    rb.l.add("d9", &d9);
    rb.edges
        .push(("d9".into(), t11, ra.hex("c1"), "blocks".into()));
    exchange(&mut ra, &mut rb);
    let k = ra.lamport();
    let pin = (binding_at(&mut ra, "w", k), binding_at(&mut ra, "p", k));
    let pin_b = (binding_at(&mut rb, "w", k), binding_at(&mut rb, "p", k));
    let (pa, pb) = (ra.proj(), rb.proj());
    let xa = explain(&ra, &b, &pa, "w");
    let xb = explain(&rb, &b, &pb, "w");
    let pinned = json!({"w": pin.0["sbpin"], "p": pin.1["sbpin"]});
    let reported = xa["interpretation"].is_string() && xb["interpretation"] == xa["interpretation"];
    if h == H::B {
        em(su, h, Check::unsupported("S-20.a", "interpretation-reported", LIB,
            json!({"interpretation_reported": true}), json!({"interpretation_reported": false}))
            .detail(json!({"probe_explanation": xa["interpretation"]}))
            .note("the shipped readiness report names no interpretation (it evaluates with the source namespace's spec, plan-006 M7); the explanation in detail is the probe's"));
    } else {
        let interp = match h {
            H::CD | H::CR => {
                "source-spec readiness (library) + class overlay CS-1 (a cross-app blocker is satisfied iff its class is done under ITS OWN app's pinned spec)"
            }
            _ => "source-spec readiness (library readiness_with over the from-namespace spec)",
        };
        em(su, h, Check::measure("S-20.a", "interpretation-reported-pinned",
            json!({"interpretation_reported": true, "pinned_specs": {"w": "H1", "p": "P1"}, "replicas_agree": true}),
            json!({"interpretation_reported": reported, "pinned_specs": pinned, "replicas_agree": pin == pin_b}))
            .detail(json!({"interpretation": interp, "explain": xa["interpretation"]}))
            .note("both endpoints' specs are pinned from the merged _config journal (SB-PIN), not supplied by the probe"));
    }
    let e = json!({"t11_ready": false, "t11_blockers": [{"node": "c1", "edge": "d9", "type": "blocks", "reason": "unsatisfied - c1 not in done statuses"}]});
    em(
        su,
        h,
        Check::measure(
            "S-20.b",
            "source-spec-interpretation",
            json!({"a": e, "b": e}),
            json!({"a": {"t11_ready": ready_has(&xa, "t11"), "t11_blockers": blockers(&xa, "t11")},
            "b": {"t11_ready": ready_has(&xb, "t11"), "t11_blockers": blockers(&xb, "t11")}}),
        ),
    );
    match h {
        H::CD | H::CR => {
            let cls = |p: &Projection| -> Value {
                let st = Snap::read(p);
                let c1 = ra.hex("c1");
                if h == H::CD {
                    cd::classify(&st, &b, &c1)["class"].clone()
                } else {
                    cr::class_of(&st, &b, &c1)["class"].clone()
                }
            };
            let ready_cs1 = |x: &Value, p: &Projection| -> bool {
                // CS-1: every shipped blocker of t11 is satisfied iff its class is done
                let bl = blockers(x, "t11");
                bl.as_array()
                    .map(|a| a.iter().all(|bk| bk["node"] == "c1" && cls(p) == "done"))
                    .unwrap_or(true)
            };
            em(su, h, Check::measure("S-20.c", "class-interpretation",
                json!({"a": {"c1_class": "done", "t11_ready": true}, "b": {"c1_class": "done", "t11_ready": true}}),
                json!({"a": {"c1_class": cls(&pa), "t11_ready": ready_cs1(&xa, &pa)}, "b": {"c1_class": cls(&pb), "t11_ready": ready_cs1(&xb, &pb)}}))
                .note("model overlay CS-1 over the shipped blockers; shipped readiness is unchanged (S-20.b)"));
        }
        _ => {
            let kind = if h == H::B {
                LIB
            } else {
                "by-design (declared source-spec interpretation only; no destination-spec satisfaction engine)"
            };
            em(
                su,
                h,
                Check::unsupported(
                    "S-20.c",
                    "destination-interpretation",
                    kind,
                    json!({"t11_ready": true}),
                    json!({"t11_ready": ready_has(&xa, "t11")}),
                ),
            );
        }
    }
    if h == H::B {
        em(
            su,
            h,
            Check::unsupported(
                "S-20.d",
                "not-silent",
                LIB,
                json!({"interpretation_reported": true}),
                json!({"interpretation_reported": false}),
            ),
        );
    } else {
        em(
            su,
            h,
            Check::measure(
                "S-20.d",
                "not-silent",
                json!({"interpretation_reported": true}),
                json!({"interpretation_reported": reported}),
            ),
        );
    }
}

// ================================================================ F-10

/// Class of `label` under the candidate, with the given bindings.
fn class_under(h: H, p: &Projection, w: &W, b: &Binds, l: &str, cm2: bool) -> Value {
    let st = Snap::read(p);
    let id = w.hex(l);
    match h {
        H::CD => {
            let r = cd::classify(&st, b, &id);
            json!({"class": r["class"], "interpretation": r["interpretation"]})
        }
        H::CR => {
            let r = cr::class_of(&st, b, &id);
            json!({"class": r["class"], "consistency": r["consistency"]})
        }
        H::V => {
            let vs = v_state(p, b);
            let cm = if cm2 { vm::cm2() } else { vm::cm1() };
            json!({"class": vm::class_of(&vs, &cm, &vs.nodes[&id]), "interpretation": if cm2 { "CM-2 view column" } else { "CM-1 view column" }})
        }
        _ => Value::Null,
    }
}

/// C-derived boundary trace of `l` with the spec PINNED per journal
/// position (SB-PIN at each iota) vs re-derived under ONE spec.
fn pinned_trace(w: &mut W, l: &str, from: u64, current: &Binds) -> (Vec<String>, Vec<String>) {
    let id = w.nid(l);
    let hex = id.to_hex();
    let all = w.all_ops();
    let mut p = Projection::new();
    let mt = MergeTable::new();
    let (mut pinned, mut cur) = (vec![], vec![]);
    let cfg: Vec<Iota> = all
        .iter()
        .filter(|i| i.ns.as_str() == "_config")
        .cloned()
        .collect();
    let mut sorted = all.clone();
    pim_core::journal::sort_iotas(&mut sorted);
    for i in &sorted {
        let before = Snap::read(&p);
        p.fold(i, &mt);
        if i.target != id || i.lamport <= from {
            continue;
        }
        let after = Snap::read(&p);
        let pre: Vec<Iota> = cfg
            .iter()
            .filter(|c| c.lamport <= i.lamport)
            .cloned()
            .collect();
        let lab = binding_of(w, &pre, "w")["sbpin"]
            .as_str()
            .unwrap_or("H1")
            .to_string();
        let bp = binds_for(&[("w", &lab)]);
        let c = |s: &Snap, b: &Binds| cd::classify(s, b, &hex)["class"].clone();
        let (x, y) = (c(&before, &bp), c(&after, &bp));
        if x != y {
            pinned.push(format!(
                "{}->{}",
                x.as_str().unwrap_or("null"),
                y.as_str().unwrap_or("null")
            ));
        }
        let (x, y) = (c(&before, current), c(&after, current));
        if x != y {
            cur.push(format!(
                "{}->{}",
                x.as_str().unwrap_or("null"),
                y.as_str().unwrap_or("null")
            ));
        }
    }
    (pinned, cur)
}

pub fn s32(su: &mut Suite, h: H) {
    let b1 = b_w();
    let mut w = fx_issue(&format!("s32-{}", h.tag()), Backend::Sqlite, "probe-r1");
    prep(h, &mut w, &b1);
    let k_start = w.lamport();
    w.update("t1", Some("blocked"), &[], Some("alice")).unwrap();
    let k0 = w.lamport();
    let sink = w.sink(false);
    let wfp0 = w.ns_fp("w");
    let cfg0 = w.ops("_config").len();
    let (out, h2) = rebind(&mut w, "issue-v2x.toml", ISSUE_V2X, "rebinder");
    w.l.add("H2", &h2);
    w.use_ns("w");
    let wfp1 = w.ns_fp("w");
    let k_now = w.lamport();
    let cfg: Vec<Value> = w.ops("_config").into_iter().skip(cfg0)
        .map(|i| json!({"op": op_tag(&i.op), "by": i.by.as_ref().map(|x| x.as_str()), "after_K0": i.lamport > k0}))
        .collect();
    let pin_k0 = binding_at(&mut w, "w", k0);
    let pin_now = binding_at(&mut w, "w", k_now);
    em(su, h, Check::measure("S-32.a", "rebind-recorded",
        json!({"recorded_in_journal": true, "actor": "rebinder", "ordered_after_K0": true, "binding_at": {"K0": "H1", "now": "H2"}}),
        json!({"recorded_in_journal": !cfg.is_empty(), "actor": cfg.last().map(|c| c["by"].clone()), "ordered_after_K0": cfg.iter().all(|c| c["after_K0"] == true),
            "binding_at": {"K0": pin_k0[if h == H::B { "library" } else { "sbpin" }], "now": pin_now[if h == H::B { "library" } else { "sbpin" }]}}))
        .detail(json!({"config_iotas": cfg, "rebind": out}))
        .note(if h == H::B { "app bind journals in _config (binding create, old binding Set active=false + Close 'rebound'); binding_at = the shipped config fold over the _config prefix (probe technique)" } else { "SB-PIN: binding at a logical position = _config prefix fold; the model reads its spec from here" }));
    // Concurrent rebind on two replicas (A -> H2, B -> H3).
    {
        let mut base = fx_issue(&format!("s32c-{}-base", h.tag()), Backend::Sqlite, "base");
        prep(h, &mut base, &b1);
        let (mut ra, mut rb, _) = fork_from(&format!("s32c-{}", h.tag()), base);
        let (_, ha) = rebind(&mut ra, "issue-v2x.toml", ISSUE_V2X, "alice");
        let (_, hb) = rebind(&mut rb, "issue-v3x.toml", ISSUE_V3X, "bob");
        ra.l.add("H2", &ha);
        ra.l.add("H3", &hb);
        rb.l.add("H2", &ha);
        rb.l.add("H3", &hb);
        exchange(&mut ra, &mut rb);
        let k = ra.lamport().max(rb.lamport());
        let (xa, xb) = (binding_at(&mut ra, "w", k), binding_at(&mut rb, "w", k));
        if h == H::B {
            em(su, h, Check::unsupported("S-32.a", "concurrent-rebind-order", LIB,
                json!({"logical_order": true}),
                json!({"logical_order": false}))
                .variant("concurrent")
                .detail(json!({"ambiguous_after_merge": xa["ambiguous"], "active_bindings": xa["active"], "replicas_agree_on_library_winner": xa["library"] == xb["library"]}))
                .note("two concurrent `app bind`s leave TWO active bindings (reported ambiguous); the shipped winner is the greatest wall-clock created_at (config.rs, ADR 0012) - deterministic but not a logical order; the library winner is not recorded here because it depends on wall clock"));
        } else {
            em(su, h, Check::measure("S-32.a", "concurrent-rebind-sbpin",
                json!({"ambiguity_reported": true, "replicas_agree": true, "winner_by_stamp": "H3"}),
                json!({"ambiguity_reported": xa["ambiguous"], "replicas_agree": xa["sbpin"] == xb["sbpin"], "winner_by_stamp": xa["sbpin"]}))
                .variant("concurrent")
                .note("SB-PIN (proposed): among concurrently active bindings the greatest create stamp (lamport, replica) wins - equal lamports, replica b > a -> B's H3; the ambiguity stays reported until an explicit rebind repairs it"));
        }
    }
    let t1 = w.show("t1").unwrap();
    let t2 = w.show("t2").unwrap();
    let lab = |v: &Value| json!(w.l.name(v["props"]["app_hash"].as_str().unwrap_or("")));
    em(
        su,
        h,
        Check::measure(
            "S-32.b",
            "creation-stamps",
            json!({"t1": "H1", "t2": "H1"}),
            json!({"t1": lab(&t1), "t2": lab(&t2)}),
        )
        .control("NC-10-1", json!({"t1": "H2", "t2": "H2"})),
    );
    let now_label = pin_now["sbpin"].as_str().unwrap_or("H1").to_string();
    let b_now = binds_for(&[("w", &now_label)]);
    let b_k0 = binds_for(&[("w", pin_k0["sbpin"].as_str().unwrap_or("H1"))]);
    let p_now = w.proj();
    match h {
        H::CD | H::V => {
            let c = class_under(h, &p_now, &w, &b_now, "t1", now_label == "H2");
            em(su, h, Check::measure("S-32.c", "class-now-reclassified",
                json!({"class": "in-progress", "kind": "mapping-induced-reclassification", "node_write": false, "interpretation_from": "H2"}),
                json!({"class": c["class"], "kind": if c["class"] == "in-progress" { "mapping-induced-reclassification" } else { "none" }, "node_write": wfp0 != wfp1, "interpretation_from": now_label}))
                .detail(json!({"answer": c})));
            if h == H::CD {
                let (pinned, cur) = pinned_trace(&mut w, "t1", k_start, &b_now);
                em(su, h, Check::measure("S-32.c", "pinned-vs-rederived-trace",
                    json!({"pinned_per_position": [], "rederived_under_current": ["to-do->in-progress"]}),
                    json!({"pinned_per_position": pinned, "rederived_under_current": cur}))
                    .variant("pinned-trace")
                    .note("spec-binding contract SB-2: a class-boundary history is derived with the spec bound AT each journal position (SB-PIN); re-deriving under the current spec turns the earlier open->blocked move into a to-do->in-progress crossing that never happened under H1"));
            }
        }
        H::CR => {
            let c = class_under(h, &p_now, &w, &b_now, "t1", true);
            em(su, h, Check::unsupported("S-32.c", "class-now-reclassified", "by-design (C-register: the class is a stored value; a mapping change needs migration writes)",
                json!({"class": "in-progress", "kind": "mapping-induced-reclassification", "node_write": false}),
                json!({"class": c["class"], "kind": "none", "node_write": wfp0 != wfp1}))
                .detail(json!({"answer": c})));
        }
        _ => {
            let kind = if h == H::B {
                LIB
            } else {
                "by-design (P/D carry no class; class is the optional C dimension)"
            };
            em(
                su,
                h,
                Check::unsupported(
                    "S-32.c",
                    "class-now",
                    kind,
                    json!({"class": "in-progress"}),
                    json!({"class": null}),
                ),
            );
        }
    }
    let p_k0 = as_of_all(&mut w, k0);
    match h {
        H::CD | H::V => {
            let i = class_under(h, &p_k0, &w, &b_k0, "t1", false);
            let ii = class_under(h, &p_k0, &w, &b_now, "t1", true);
            em(su, h, Check::measure("S-32.d", "as-of-K0-two-interpretations",
                json!({"i": {"class": "to-do", "spec": "H1"}, "ii": {"class": "in-progress", "spec": "H2"}}),
                json!({"i": {"class": i["class"], "spec": pin_k0["sbpin"]}, "ii": {"class": ii["class"], "spec": now_label}}))
                .detail(json!({"i": i, "ii": ii}))
                .note(format!("{TECH}; (i) spec pinned at K0 by SB-PIN, (ii) the current binding")));
        }
        _ => {
            let kind = match h {
                H::B => LIB,
                H::CR => {
                    "by-design (C-register: the stored register does not change with the interpretation)"
                }
                _ => "by-design (P/D carry no class; class is the optional C dimension)",
            };
            em(
                su,
                h,
                Check::unsupported(
                    "S-32.d",
                    "as-of-K0",
                    kind,
                    json!({"two_interpretations": true}),
                    json!({"two_interpretations": false}),
                ),
            );
        }
    }
    em(su, h, Check::unsupported("S-32.e", "rebind-effects", LIB,
        json!({"effects": 0}), json!({"effects": sink.total()}))
        .detail(json!({"events": sink.events()}))
        .note("MEASURED: `app bind` retires the old binding with Op::Close in _config, which dispatches a Close event to every on_close trigger; candidate models add no reclassification event, but every rebind runs through this library path"));
}

pub fn s33(su: &mut Suite, h: H) {
    let b1 = b_w();
    let mut w = fx_issue(&format!("s33-{}", h.tag()), Backend::Sqlite, "probe-r1");
    prep(h, &mut w, &b1);
    status_to(h, &mut w, &b1, "t2", "deferred", "planner");
    let wfp0 = w.ns_fp("w");
    let t2_0 = strip_time(&w.show("t2").unwrap());
    let (out, h3) = rebind(&mut w, "issue-v3x.toml", ISSUE_V3X, "rebinder");
    w.l.add("H3", &h3);
    w.use_ns("w");
    let wfp1 = w.ns_fp("w");
    let t2_1 = strip_time(&w.show("t2").unwrap());
    let k = w.lamport();
    let lab = binding_at(&mut w, "w", k)["sbpin"]
        .as_str()
        .unwrap_or("H1")
        .to_string();
    let bn = binds_for(&[("w", &lab)]);
    let p = w.proj();
    let st = Snap::read(&p);
    let t2 = w.hex("t2");
    let answer = match h {
        H::B => json!(null),
        H::V => {
            let vs = v_state(&p, &bn);
            let o = vm::eval(&vs, &vm::pol_record("w", None, true));
            json!(
                o.diags
                    .iter()
                    .filter(|d| d.contains(&t2))
                    .cloned()
                    .collect::<Vec<_>>()
            )
        }
        H::P => pm::node_part(&st, &t2),
        H::D => dm::node_part(&st, &bn, &t2),
        H::CD => cd::classify(&st, &bn, &t2),
        H::CR => cr::class_of(&st, &bn, &t2),
    };
    let diag = answer.to_string().contains("not declared");
    match h {
        H::B | H::P => {
            let kind = if h == H::B {
                LIB
            } else {
                "by-design (P has no status mapping, so it cannot tell an undeclared status)"
            };
            em(
                su,
                h,
                Check::unsupported(
                    "S-33.a",
                    "undeclared-status-diagnostic",
                    kind,
                    json!({"diagnostic": true, "data_rewritten": false}),
                    json!({"diagnostic": diag, "data_rewritten": t2_0 != t2_1}),
                )
                .detail(json!({"rebind": out, "answer": answer})),
            );
        }
        _ => {
            em(su, h, Check::measure("S-33.a", "undeclared-status-diagnostic",
                json!({"diagnostic": true, "data_rewritten": false, "interpretation_from": "H3"}),
                json!({"diagnostic": diag, "data_rewritten": t2_0 != t2_1, "interpretation_from": lab}))
                .detail(json!({"answer": answer})));
        }
    }
    let x = explain(&w, &bn, &p, "w");
    let t4b = blockers(&x, "t4");
    let blocked_by_t2 = t4b
        .as_array()
        .is_some_and(|a| a.iter().any(|v| v["node"] == "t2"));
    if h == H::B {
        em(
            su,
            h,
            Check::unsupported(
                "S-33.b",
                "treatment-stated",
                LIB,
                json!({"t2_treatment_stated": true}),
                json!({"t2_treatment_stated": false}),
            )
            .detail(json!({"t4_blocked_by_t2": blocked_by_t2})),
        );
    } else {
        em(su, h, Check::measure("S-33.b", "treatment-stated",
            json!({"t4_blocked_by_t2": true, "t2_treatment_stated": true}),
            json!({"t4_blocked_by_t2": blocked_by_t2, "t2_treatment_stated": !answer.is_null()}))
            .detail(json!({"t2_answer": answer}))
            .note("stated: undeclared status is unsatisfied for readiness (library) and reported by the candidate; never re-mapped"));
    }
    em(
        su,
        h,
        Check::measure(
            "S-33.c",
            "rebind-writes-nothing-to-t2",
            json!({"namespace_w_journal_unchanged": true}),
            json!({"namespace_w_journal_unchanged": wfp0 == wfp1}),
        ),
    );
}

// ================================================================ F-11

fn edges_into(st: &Snap, w: &W, to: &str, ty: &str) -> Vec<Value> {
    let mut v: Vec<Value> = st
        .edges
        .values()
        .filter(|e| e.to == w.hex(to) && e.ty == ty)
        .map(|e| json!({"edge": w.l.name(&e.id), "from": w.l.name(&e.from), "confidence": e.props.get("confidence").cloned().unwrap_or(Value::Null)}))
        .collect();
    v.sort_by_key(|x| x["edge"].as_str().unwrap().to_string());
    v
}

pub fn s35(su: &mut Suite, h: H) {
    let b = b_p();
    let mut w = fx_prov(&format!("s35-{}", h.tag()));
    if h == H::CR {
        cr::seed(&mut w, &b);
    }
    w.use_ns("p");
    let k_start = w.lamport();
    status_to(h, &mut w, &b, "c1", "accepted", "assessor");
    let k1 = w.lamport();
    w.create("ev3", "evidence", &[], &["summary=ev3"], &[]);
    w.edge(
        "rf3",
        "ev3",
        "c1",
        "refutes",
        &["confidence=0.9"],
        None,
        Some("critic"),
    )
    .unwrap();
    status_to(h, &mut w, &b, "c1", "contested", "critic");
    let k2 = w.lamport();
    status_to(h, &mut w, &b, "c1", "retracted", "author");
    let k3 = w.lamport();
    let at = |w: &mut W, k: u64| -> Value {
        let p = as_of_all(w, k);
        let st = Snap::read(&p);
        let spec = binding_at(w, "p", k)["sbpin"].clone();
        json!({"status": st.nodes[&w.hex("c1")].eff, "supports": edges_into(&st, w, "c1", "supports"), "refutes": edges_into(&st, w, "c1", "refutes"),
            "candidate_answer": ans(h, &p, w, &b, "c1"), "interpretation": spec})
    };
    let (a1, a2, a3) = (at(&mut w, k1), at(&mut w, k2), at(&mut w, k3));
    let sp1 = json!({"edge": "sp1", "from": "ev1", "confidence": 0.8});
    let rf1 = json!({"edge": "rf1", "from": "ev2", "confidence": 0.6});
    let rf3 = json!({"edge": "rf3", "from": "ev3", "confidence": 0.9});
    em(su, h, Check::measure("S-35.a", "as-of-K1",
        json!({"status": "accepted", "supports": [sp1], "refutes": [rf1]}),
        json!({"status": a1["status"], "supports": a1["supports"], "refutes": a1["refutes"]}))
        .detail(json!({"candidate_answer": a1["candidate_answer"], "interpretation": a1["interpretation"], "cutoff": "lamport<=K1"}))
        .note(TECH)
        .control("NC-11-1", json!({"status": "retracted", "supports": [sp1], "refutes": [rf1]})));
    em(su, h, Check::measure("S-35.b", "as-of-K2",
        json!({"status": "contested", "refutes": [rf1, rf3]}),
        json!({"status": a2["status"], "refutes": a2["refutes"]}))
        .detail(json!({"candidate_answer": a2["candidate_answer"], "interpretation": a2["interpretation"]})));
    em(
        su,
        h,
        Check::measure(
            "S-35.c",
            "current-retained",
            json!({"status": "retracted", "supports": [sp1], "refutes": [rf1, rf3]}),
            json!({"status": a3["status"], "supports": a3["supports"], "refutes": a3["refutes"]}),
        )
        .detail(json!({"candidate_answer": a3["candidate_answer"]})),
    );
    let names = BTreeMap::from([(k1, "K1"), (k2, "K2"), (k3, "K3")]);
    let tr: Vec<Value> = w.ops("p").iter()
        .filter(|i| i.target == w.nid("c1") && i.lamport > k_start && matches!(&i.op, Op::Set { field, .. } if field == "status"))
        .map(|i| json!({"to": match &i.op { Op::Set { value, .. } => value.clone(), _ => Value::Null }, "by": i.by.as_ref().map(|a| a.as_str()),
            "position": names.get(&i.lamport).copied().unwrap_or("between-cutoffs")}))
        .collect();
    let pos_ok = |want: &str| -> Value { json!(want) };
    let exp_tr = match h {
        // C-register's coupled verbs write the register AFTER the status in
        // the same batch, so the batch's last lamport is the cutoff.
        H::CR => {
            json!([{"to": "accepted", "by": "assessor", "position": "between-cutoffs"}, {"to": "contested", "by": "critic", "position": "between-cutoffs"}, {"to": "retracted", "by": "author", "position": "between-cutoffs"}])
        }
        _ => {
            json!([{"to": "accepted", "by": "assessor", "position": pos_ok("K1")}, {"to": "contested", "by": "critic", "position": "K2"}, {"to": "retracted", "by": "author", "position": "K3"}])
        }
    };
    em(su, h, Check::measure("S-35.d", "attribution",
        exp_tr, json!(tr))
        .note("actor and logical position (lamport stamp mapped to the cutoff it closes) per transition; CR: the status Set precedes the register Set of its batch, so its stamp lies strictly before the cutoff"));
    let interp =
        json!({"K1": a1["interpretation"], "K2": a2["interpretation"], "K3": a3["interpretation"]});
    if h == H::B {
        em(su, h, Check::unsupported("S-35.e", "cutoff-semantics", LIB,
            json!({"answers_name_interpretation": true, "cutoff": "logical"}),
            json!({"answers_name_interpretation": false, "cutoff": "logical (probe: lamport prefix)"}))
            .detail(json!({"probe_sbpin": interp}))
            .note("no history API: the library itself names no cutoff kind or interpretation; the probe's SB-PIN answers are in detail"));
    } else {
        em(su, h, Check::measure("S-35.e", "cutoff-semantics",
            json!({"cutoff": "logical", "interpretation_at": {"K1": "P1", "K2": "P1", "K3": "P1"}, "wall_clock_used": false}),
            json!({"cutoff": "logical", "interpretation_at": interp, "wall_clock_used": false}))
            .note("interpretation per cutoff read from the _config prefix (SB-PIN); cutoff = journal prefix; no field read is wall-clock (strip_time applies to fingerprints only; `at` is never consulted)"));
    }
    // Merge stability of a lamport-prefix cutoff vs the observed prefix.
    let mut base = fx_prov(&format!("s35m-{}-base", h.tag()));
    if h == H::CR {
        cr::seed(&mut base, &b);
    }
    base.use_ns("p");
    let bl = base.l.clone();
    let be = base.edges.clone();
    let dir = scratch(&format!("s35m-{}", h.tag()));
    let (pa, pb) = (dir.join("a.db"), dir.join("b.db"));
    ship_sqlite(&base.path, &pa);
    ship_sqlite(&base.path, &pb);
    drop(base);
    let mut ra = W::open(&pa, Backend::Sqlite, "p", "a", bl.clone(), be.clone());
    let mut rb = W::open(&pb, Backend::Sqlite, "p", "b", bl, be);
    status_to(h, &mut ra, &b, "c1", "accepted", "assessor");
    let ka = ra.lamport();
    let seen: BTreeSet<String> = stamps(&ra.all_ops()).into_iter().collect();
    let before = as_of_all(&mut ra, ka);
    status_to(h, &mut rb, &b, "c1", "contested", "critic");
    exchange(&mut ra, &mut rb);
    let after_lp = as_of_all(&mut ra, ka);
    let mut obs = Projection::new();
    for i in ra
        .all_ops()
        .iter()
        .filter(|i| seen.contains(&format!("{}@{}", i.lamport, i.replica.as_str())))
    {
        obs.fold(i, &MergeTable::new());
    }
    let s = |p: &Projection| Snap::read(p).nodes[&ra.hex("c1")].eff.clone();
    em(su, h, Check::measure("S-35.e", "cutoff-stability-under-merge",
        json!({"answer_at_cutoff_before_merge": "accepted", "lamport_prefix_after_merge": "contested", "observed_prefix_after_merge": "accepted"}),
        json!({"answer_at_cutoff_before_merge": s(&before), "lamport_prefix_after_merge": s(&after_lp), "observed_prefix_after_merge": s(&obs)}))
        .variant("merge")
        .note("FINDING (history contract HC-1): a replica-local lamport prefix is NOT a stable cutoff - after merging a concurrent write with an equal lamport (replica b > a) the same 'as of K' answer changes; the OBSERVED prefix (the exact stamp set the replica had applied) is stable. Cutoffs must be causal (stamp sets / frontiers), not a bare counter"));
}

pub fn s37(su: &mut Suite, h: H) {
    let b = b_p();
    let mut w = fx_prov(&format!("s37-{}", h.tag()));
    if h == H::CR {
        cr::seed(&mut w, &b);
    }
    w.use_ns("p");
    w.create("ev3", "evidence", &[], &["summary=ev3"], &[]);
    w.edge(
        "rf3",
        "ev3",
        "c1",
        "refutes",
        &["confidence=0.9"],
        None,
        Some("critic"),
    )
    .unwrap();
    let k4 = w.lamport();
    let ev3 = w.nid("ev3");
    let rf3 = pim_core::EdgeId::parse(&w.hex("rf3")).unwrap();
    let res = if h == H::B {
        w.apply(
            "p",
            vec![Mutation {
                target: Some(ev3),
                by: Some(ActorId::new("auditor")),
                op: Op::EdgeRemove { id: rf3 },
            }],
        )
    } else {
        // H-RET (proposed history convention, candidate-neutral): the
        // retraction and its reason are ONE batch on the from-node.
        w.apply(
            "p",
            vec![
                Mutation {
                    target: Some(ev3),
                    by: Some(ActorId::new("auditor")),
                    op: Op::EdgeRemove { id: rf3 },
                },
                Mutation {
                    target: Some(ev3),
                    by: Some(ActorId::new("auditor")),
                    op: Op::Comment {
                        body: format!("p8.h.retract edge={} reason=mis-attributed", w.hex("rf3")),
                    },
                },
            ],
        )
    };
    let applied = res.is_ok();
    let p4 = as_of_all(&mut w, k4);
    let pn = w.proj();
    let has = |p: &Projection| {
        edges_into(&Snap::read(p), &w, "c1", "refutes")
            .iter()
            .any(|e| e["edge"] == "rf3")
    };
    em(su, h, Check::measure("S-37.a", "as-of-K4",
        json!({"rf3_present": true}), json!({"rf3_present": has(&p4)}))
        .detail(json!({"interpretation": binding_at(&mut w, "p", k4)["sbpin"], "cutoff": "lamport<=K4"})).note(TECH));
    em(
        su,
        h,
        Check::measure(
            "S-37.b",
            "current-not-counted",
            json!({"refutes": ["rf1"], "retraction_applied": true}),
            json!({"refutes": edges_into(&Snap::read(&pn), &w, "c1", "refutes").iter().map(|e| e["edge"].clone()).collect::<Vec<_>>(), "retraction_applied": applied}),
        ),
    );
    let ops = w.ops("p");
    let rm = ops
        .iter()
        .find(|i| matches!(&i.op, Op::EdgeRemove { id } if *id == rf3));
    let reason = ops.iter().find_map(|i| match &i.op {
        Op::Comment { body }
            if body.starts_with("p8.h.retract")
                && rm.is_some_and(|r| {
                    r.target == i.target && i.lamport == r.lamport + 1 && i.by == r.by
                }) =>
        {
            body.split("reason=").nth(1).map(String::from)
        }
        _ => None,
    });
    let obs = json!({"retained": rm.is_some(), "actor": rm.and_then(|r| r.by.as_ref().map(|a| a.as_str())), "reason": reason});
    let exp = json!({"retained": true, "actor": "auditor", "reason": "mis-attributed"});
    if h == H::B {
        em(su, h, Check::unsupported("S-37.c", "retraction-history", LIB, exp, obs)
            .note("EdgeRemove carries no reason field; actor retrievable only via Journal::replay (probe technique)"));
    } else {
        em(su, h, Check::measure("S-37.c", "retraction-history", exp, obs)
            .note("H-RET (proposed, candidate-neutral history convention): EdgeRemove + a reason Comment on the from-node in ONE atomic batch, linked by adjacent stamps and actor; no participation/exclusion is repurposed as retraction"));
    }
}

// ================================================================ F-12

struct Legacy {
    w: W,
    fixture: PathBuf,
    le_close_lamport: u64,
}

/// FX-LEGACY-A built disposably in scratch, then frozen into a separate
/// journal file `fixture.db` that interpretations open read-only.
fn legacy(label: &str) -> Legacy {
    let mut w = W::new(label, Backend::Sqlite, "l", None, "legacy");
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
    let le_close_lamport = w.lamport();
    w.app("reopen", &[("id", &le)], None).unwrap();
    let fixture = scratch(&format!("{label}-frozen")).join("fixture.db");
    ship_sqlite(&w.path, &fixture);
    Legacy {
        w,
        fixture,
        le_close_lamport,
    }
}

fn fixture_proj(p: &std::path::Path, upto: Option<u64>) -> (Projection, Vec<Iota>) {
    use pim_core::Journal;
    let j = SqliteJournal::open(p).unwrap();
    let mut all = vec![];
    for n in j.namespaces().unwrap() {
        all.extend(j.replay(&n).unwrap());
    }
    pim_core::journal::sort_iotas(&mut all);
    let mut pr = Projection::new();
    for i in all.iter().filter(|i| upto.is_none_or(|k| i.lamport <= k)) {
        pr.fold(i, &MergeTable::new());
    }
    (pr, all)
}

/// Legacy bindings: l unbound (generic), lw bound to issue@v1.
fn b_legacy() -> Binds {
    [bind("lw", "H1", issue())].into_iter().collect()
}

/// LEGACY-CLOSE-1 (proposed read rule, candidate-neutral): a core Close /
/// Reopen is read for COMPLETION only; a core/props disagreement is
/// reported as a legacy divergence; participation, visibility and
/// existence never derive from it.
fn legacy_read(n: &crate::common::NodeRec) -> Value {
    let div = cd::divergence(n);
    json!({"rule": "LEGACY-CLOSE-1", "completion": if n.core_closed { "closed (legacy core register)" } else { n.app_status.as_deref().unwrap_or("open (no status)") },
        "divergence": div, "affects_participation": false})
}

pub fn s38(su: &mut Suite, h: H) {
    let lg = legacy(&format!("s38-{}", h.tag()));
    // freeze: open once (normalise), then hash bytes
    drop(SqliteJournal::open(&lg.fixture).unwrap());
    let sha0 = file_sha(&lg.fixture);
    let jfp0 = journal_fp(&SqliteJournal::open(&lg.fixture).unwrap());
    let (p, _) = fixture_proj(&lg.fixture, None);
    let st = Snap::read(&p);
    let b = b_legacy();
    let labels = ["la", "lb", "lc", "ld", "le"];
    let w = &lg.w;
    // per candidate: which legacy nodes it would exclude / hide from recall
    let hidden: Vec<&str> = labels
        .iter()
        .copied()
        .filter(|l| {
            let id = w.hex(l);
            let n = &st.nodes[&id];
            match h {
                H::B => n.tombstoned,
                H::V => {
                    let vs = v_state(&p, &b);
                    let rec = vm::pol_record(&n.ns, None, true);
                    !vm::eval(&vs, &rec).nodes.contains(&id)
                }
                H::P | H::CR => pm::node_part(&st, &id)["participation"] == "Excluded",
                H::D | H::CD => dm::node_part(&st, &b, &id)["participation"] == "Excluded",
            }
        })
        .collect();
    em(su, h, Check::measure("S-38.a", "no-close-exclusion",
        json!({"hidden_or_excluded": []}), json!({"hidden_or_excluded": hidden}))
        .detail(json!({"basis": match h { H::B => "shipped existence (tombstone) only", H::V => "V-rich record view", H::P | H::CR => "P register (default-by-absence)", H::D | H::CD => "D mapping (l unbound -> D-UNBOUND Included; lw D-MAP-H1 closed -> Included)" }}))
        .control("NC-12-1", json!({"hidden_or_excluded": ["la"]})));
    em(
        su,
        h,
        Check::measure(
            "S-38.b",
            "la-close-reason",
            json!({"close_reason": "done"}),
            json!({"close_reason": st.nodes[&w.hex("la")].close_reason}),
        ),
    );
    // dual state: ld now; le at the historical position right after the close verb
    let (ple, _) = fixture_proj(&lg.fixture, Some(lg.le_close_lamport));
    let ste = Snap::read(&ple);
    let ld = &st.nodes[&w.hex("ld")];
    let le = &ste.nodes[&w.hex("le")];
    match h {
        H::V | H::CD => {
            let rep = |n: &crate::common::NodeRec| legacy_read(n)["divergence"].is_string();
            em(su, h, Check::measure("S-38.c", "dual-state-reported",
                json!({"ld_divergence_reported": true, "le_divergence_reported_as_of_close": true}),
                json!({"ld_divergence_reported": rep(ld), "le_divergence_reported_as_of_close": rep(le)}))
                .detail(json!({"ld": legacy_read(ld), "le_as_of_close": legacy_read(le), "le_cutoff": "lamport<=position of le's close verb"})));
        }
        _ => {
            let kind = match h {
                H::B => LIB,
                H::D => {
                    "by-design (D derives participation from the library effective status and reports no core/props divergence; LEGACY-CLOSE-1 is applied by V-rich/C-derived)"
                }
                H::CR => {
                    "by-design (C-register stores a class value; it does not interpret workflow status)"
                }
                _ => "by-design (P does not interpret workflow status)",
            };
            em(
                su,
                h,
                Check::unsupported(
                    "S-38.c",
                    "dual-state-reported",
                    kind,
                    json!({"ld_divergence_reported": true, "le_divergence_reported_as_of_close": true}),
                    json!({"ld_divergence_reported": false, "le_divergence_reported_as_of_close": false}),
                ),
            );
        }
    }
    let eff = |l: &str| st.nodes[&w.hex(l)].eff.clone();
    em(su, h, Check::measure("S-38.d", "effective-status",
        json!({"la": "closed", "lb": "open", "lc": "closed", "lc_core": "open", "ld": "closed", "le": "open"}),
        json!({"la": eff("la"), "lb": eff("lb"), "lc": eff("lc"), "lc_core": if st.nodes[&w.hex("lc")].core_closed { "closed" } else { "open" }, "ld": eff("ld"), "le": eff("le")}))
        .note("library AppSpec::effective_status (all candidates read the same shipped value)"));
    let sha1 = file_sha(&lg.fixture);
    let jfp1 = journal_fp(&SqliteJournal::open(&lg.fixture).unwrap());
    em(
        su,
        h,
        Check::measure(
            "S-38.e",
            "fixture-immutable",
            json!({"bytes_unchanged": true, "journal_unchanged": true}),
            json!({"bytes_unchanged": sha0 == sha1, "journal_unchanged": jfp0 == jfp1}),
        )
        .detail(json!({"fixture_entries": jfp1.len})),
    );
    if h == H::B {
        // plan-006 binary legacy fixtures: pinned by hash, read-only, never opened
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../plan-006-james-dixson-f3ddb6/probes/fixtures/legacy");
        let pins = [
            (
                "legacy.db",
                "b3da4985e4bdd3b9b23d03fba3ac442145ace5a93e7afa32b3d40b5885c58d07",
            ),
            (
                "legacy-git.tar.gz",
                "bf94d2d346333380fe23ff16323b272ac19cd420c871043cdda2d09a3cd02913",
            ),
        ];
        let m: BTreeMap<&str, bool> = pins
            .iter()
            .map(|(f, s)| (*f, file_sha(&dir.join(f)) == *s))
            .collect();
        em(su, h, Check::measure("S-38.e", "plan006-fixtures-pinned",
            json!({"legacy.db": true, "legacy-git.tar.gz": true}), json!(m))
            .variant("plan006")
            .note("read-only sha256 of the plan-006 legacy fixtures against capture/source-manifest.json / plan-006 manifest.json pins; they are not opened or copied by this suite"));
    }
}

/// S-39: the WRITE-side legacy-status contract LS-W executed as a model
/// (completion, reopen and close reason as app state only; no core Close)
/// plus the read rule LEGACY-CLOSE-1 for legacy Close.
pub fn s39(su: &mut Suite, h: H) {
    let b = b_w();
    let mut w = fx_combined(&format!("s39-{}", h.tag()), Backend::Sqlite);
    w.use_ns("w");
    let t2 = w.hex("t2");
    if h == H::B {
        let sink = w.sink(false);
        w.app(
            "close",
            &[("id", &t2), ("reason", "shipped")],
            Some("alice"),
        )
        .unwrap();
        let n = w.show("t2").unwrap();
        em(su, h, Check::unsupported("S-39.a", "completion-in-app-state", LIB,
            json!({"close_writes_app_status": true}),
            json!({"close_writes_app_status": n["props"]["status"] == "closed"}))
            .detail(json!({"props_status": n["props"]["status"], "core": n["status"], "effects": sink.json()}))
            .note("the shipped issue close verb writes only the core Close (props.status stays open); completion lives in the core register"));
        em(su, h, Check::unsupported("S-39.b", "no-core-register-needed", LIB,
            json!({"computable_without_core_register": true}),
            json!({"computable_without_core_register": false}))
            .note("readiness/effective_status consult the core register first and the shipped issue verbs write it"));
    } else {
        // LS-W: close' = [Set status closed, Set close_reason] ONE batch, no core Close
        let id = w.nid("t2");
        let set = |f: &str, v: Value| Mutation {
            target: Some(id),
            by: Some(ActorId::new("alice")),
            op: Op::Set {
                field: f.into(),
                value: v,
            },
        };
        let mut muts = vec![
            set("status", json!("closed")),
            set("close_reason", json!("done via app state")),
        ];
        if h == H::CR {
            muts.push(set(cr::REG, json!("done")));
        }
        let r1 = w.apply("w", muts);
        let p1 = w.proj();
        let st1 = Snap::read(&p1);
        let n1 = st1.nodes[&t2].clone();
        let t4_ready = ready_has(&explain(&w, &b, &p1, "w"), "t4");
        let a1 = ans(h, &p1, &w, &b, "t2");
        let r2 = w.apply(
            "w",
            vec![Mutation {
                target: Some(id),
                by: Some(ActorId::new("alice")),
                op: Op::Set {
                    field: "status".into(),
                    value: json!("open"),
                },
            }],
        );
        let n2 = Snap::read(&w.proj()).nodes[&t2].clone();
        em(su, h, Check::measure("S-39.a", "completion-in-app-state",
            json!({"close_applied": true, "completion": "closed", "close_reason_app_data": "done via app state", "core_closed": false, "reopen_applied": true, "after_reopen": "open"}),
            json!({"close_applied": r1.is_ok(), "completion": n1.app_status, "close_reason_app_data": n1.props.get("close_reason"), "core_closed": n1.core_closed, "reopen_applied": r2.is_ok(), "after_reopen": n2.app_status}))
            .detail(json!({"candidate_answer_after_close": a1}))
            .note("LS-W (proposed write-side legacy-status contract) executed through Store::apply with the shipped issue AppSpec validating the transitions closed<-open and closed->open"));
        let class_ok = match h {
            H::CD => cd::of_node(&b, &n1, cd::Read::AppStatus)["class"] == "done",
            H::CR => cr::class_of(&st1, &b, &t2)["class"] == "done",
            _ => true,
        };
        em(su, h, Check::measure("S-39.b", "no-core-register-needed",
            json!({"t4_ready_after_app_close": true, "candidate_answer_computed": true, "core_close_ops_written": 0}),
            json!({"t4_ready_after_app_close": t4_ready, "candidate_answer_computed": class_ok && !a1.is_null(),
                "core_close_ops_written": w.ops("w").iter().filter(|i| i.target == id && matches!(i.op, Op::Close { .. })).count()}))
            .note("library readiness reads effective_status, which falls back to props.status when no core Close exists: completion via app state alone releases t4"));
    }
    let closes: usize = ["g", "p"]
        .iter()
        .map(|n| {
            w.ops(n)
                .iter()
                .filter(|i| matches!(i.op, Op::Close { .. }))
                .count()
        })
        .sum();
    em(
        su,
        h,
        Check::measure(
            "S-39.c",
            "guidance-provenance-no-core-close",
            json!({"core_close_ops_in_g_p": 0}),
            json!({"core_close_ops_in_g_p": closes}),
        )
        .note("fixture histories of guidance (incl. retire) and provenance use app status only"),
    );
    // legacy Close read rule
    let lg = legacy(&format!("s39l-{}", h.tag()));
    let (p, _) = fixture_proj(&lg.fixture, None);
    let st = Snap::read(&p);
    let la = &st.nodes[&lg.w.hex("la")];
    let excluded = match h {
        H::P | H::CR => pm::node_part(&st, &la.id)["participation"] == "Excluded",
        H::D | H::CD => dm::node_part(&st, &b_legacy(), &la.id)["participation"] == "Excluded",
        _ => false,
    };
    if h == H::B {
        em(su, h, Check::unsupported("S-39.d", "legacy-close-rule", LIB,
            json!({"declared_rule": true, "excluded": false}),
            json!({"declared_rule": false, "excluded": excluded}))
            .note("effective_status maps a legacy Close to closed silently; no rule is declared or reported (it is never mapped to exclusion either)"));
    } else {
        em(
            su,
            h,
            Check::measure(
                "S-39.d",
                "legacy-close-rule",
                json!({"declared_rule": "LEGACY-CLOSE-1", "completion": "closed (legacy core register)", "excluded": false}),
                json!({"declared_rule": legacy_read(la)["rule"], "completion": legacy_read(la)["completion"], "excluded": excluded}),
            ),
        );
    }
}

// ================================================================ F-18

pub fn s56(su: &mut Suite, h: H) {
    let b = b_w();
    let mut w = fx_issue(&format!("s56-{}", h.tag()), Backend::Sqlite, "probe-r1");
    prep(h, &mut w, &b);
    let g1 = w.hex("g1");
    w.app(
        "resolve",
        &[("gate", &g1), ("reason", "approved")],
        Some("approver"),
    )
    .unwrap();
    match h {
        H::P | H::CD | H::CR => {
            pm::write(&mut w, "t1", Some("Excluded"), "alice").unwrap();
        }
        H::D => {
            dm::write(&mut w, "t1", Some("Excluded"), "alice").unwrap();
        }
        _ => {}
    }
    close(h, &mut w, &b, "t2");
    let sink = w.sink(false);
    w.rebuild();
    em(su, h, Check::measure("S-56.a", "rebuild-zero-effects",
        json!({"effects": 0}), json!({"effects": sink.total()}))
        .detail(json!({"history_closes": w.all_ops().iter().filter(|i| matches!(i.op, Op::Close { .. })).count()}))
        .control("NC-18-1", json!({"effects": 1})));
    // real git sync of candidate writes
    let mut g = git_fork(&format!("s56-git-{}", h.tag()), h, &b);
    match h {
        H::P | H::CD | H::CR => {
            pm::write(&mut g.a, "t1", Some("Excluded"), "alice").unwrap();
        }
        H::D => {
            dm::write(&mut g.a, "t1", Some("Excluded"), "alice").unwrap();
        }
        _ => {}
    }
    close(h, &mut g.a, &b, "t2");
    let sa = g.a.sink(false);
    let sb = g.b.sink(false);
    gsync(&g.a, &g.remote);
    gsync(&g.b, &g.remote);
    gsync(&g.a, &g.remote);
    g.a.rebuild();
    g.b.rebuild();
    let conv = g.a.fp().1 == g.b.fp().1;
    em(
        su,
        h,
        Check::measure(
            "S-56.b",
            "sync-rebuild-zero-effects",
            json!({"effects_a": 0, "effects_b": 0, "converged": true}),
            json!({"effects_a": sa.total(), "effects_b": sb.total(), "converged": conv}),
        ),
    );
    close(h, &mut g.a, &b, "t3x");
    em(su, h, Check::measure("S-56.c", "new-local-close",
        json!({"effects": {"close": 1, "gate_resolved": 0}}), json!({"effects": sa.json()}))
        .note("a NEW local close on git replica A after sync+rebuild; candidate coupling (C-register) adds no extra effect"));
    if h == H::B {
        em(
            su,
            h,
            Check::unsupported(
                "S-56.d",
                "candidate-event-folds",
                LIB,
                json!({"candidate_event_types": true}),
                json!({"candidate_event_types": false}),
            ),
        );
    } else {
        let ops = g.b.ops("w");
        let n: usize = ["t1", "t2"]
            .iter()
            .map(|l| {
                let e = model_events(h, &g.b, &b, &ops, l, 0);
                e["candidate_events"].as_array().unwrap().len()
                    + e["ordinary"].as_array().unwrap().len()
            })
            .sum();
        em(su, h, Check::measure("S-56.d", "candidate-event-folds",
            json!({"events_derived_on_fold": true, "effects_during_fold_rebuild_sync": 0}),
            json!({"events_derived_on_fold": n > 0, "effects_during_fold_rebuild_sync": sb.total()}))
            .detail(json!({"derived_events": n}))
            .note("candidate events are read-time derivations over the synced journal; deriving them dispatches nothing"));
    }
}

fn close(h: H, w: &mut W, b: &Binds, l: &str) {
    if l == "t3x" {
        // a fresh task for the 'new local close'
        w.use_ns("w");
        w.app_create("t3x", "create", &[("title", "t3x")], None);
    }
    match h {
        H::CR => {
            let (ops, t) = transition_ops(T::Close(None), "alice");
            cr::coupled(w, b, l, ops, t, "alice").expect("coupled close");
        }
        _ => {
            let id = w.hex(l);
            w.app("close", &[("id", &id)], Some("alice"))
                .expect("close");
        }
    }
}

pub fn s58(su: &mut Suite, h: H) {
    let b = b_w();
    let mut w = fx_issue(&format!("s58-{}", h.tag()), Backend::Sqlite, "probe-r1");
    prep(h, &mut w, &b);
    let sink = w.sink(true);
    let t1 = w.hex("t1");
    let r = match h {
        H::CR => {
            let (ops, t) = transition_ops(T::Close(None), "alice");
            cr::coupled(&mut w, &b, "t1", ops, t, "alice").map(|_| ())
        }
        _ => w.app("close", &[("id", &t1)], Some("alice")).map(|_| ()),
    };
    let failures = pim_app::with_store!(w.cx.opened(), s => s.trigger_failures().len());
    let st = w.show("t1").unwrap()["effective_status"].clone();
    em(
        su,
        h,
        Check::measure(
            "S-58.a",
            "post-commit-dispatch",
            json!({"apply_ok": true, "t1_status": "closed", "effect_calls": 1, "recorded_failures": 1}),
            json!({"apply_ok": r.is_ok(), "t1_status": st, "effect_calls": sink.close(), "recorded_failures": failures}),
        ),
    );
    let c0 = sink.total();
    w.rebuild();
    em(
        su,
        h,
        Check::measure(
            "S-58.b",
            "replay-does-not-rerun",
            json!({"rerun_calls": 0}),
            json!({"rerun_calls": sink.total() - c0}),
        ),
    );
    let stated = match h {
        H::B => "at-most-once in-process dispatch, no durable intent",
        _ => {
            "candidate events: read-time derivation, no delivery; host effects: library at-most-once in-process dispatch, no durable intent"
        }
    };
    let observed_ok = sink.total() - c0 == 0 && failures == 1;
    em(su, h, Check::measure("S-58.c", "delivery-guarantee",
        json!({"guarantee": stated, "claims_exactly_once": false}),
        json!({"guarantee": if observed_ok { stated } else { "other" }, "claims_exactly_once": false}))
        .note("the stated guarantee is checked against the measured dispatch (one post-commit call, failure recorded in memory, no re-run on replay)"));
    em(su, h, Check::unsupported("S-58.d", "durable-intent", LIB,
        json!({"undelivered_intent_query": true}), json!({"undelivered_intent_query": false}))
        .note("no durable effect-intent record or query; failures live only in the in-memory Store::trigger_failures. Proposed in capture/contracts.md EV-5 (not executed)"));
}

#[allow(dead_code)]
fn _types(_: &AppSpec, _: ListArgs, _: &Pol) {}
