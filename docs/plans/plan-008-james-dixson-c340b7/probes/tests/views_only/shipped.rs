//! Candidate `V-shipped` (layer `current-library`): SHIPPED declarative
//! selection only - `node list` select arguments (`ListArgs`, the same
//! filter shape app `[commands.list]` templates expand into: kind, status,
//! labels-all, open/closed register, app stamp), AppSpec-declared
//! `[commands.list]` views (guidance `recall`), `AppSpec::from_toml`
//! validation of a probe-authored `[commands.list]` declaration, and the
//! shipped readiness builtins (`ready` / `pending`, which call
//! `readiness_with`). Point reads and edge lists are the shipped verbs.
//!
//! Where a scenario needs a capability the shipped API lacks the verdict is
//! `unsupported` with note `library-limitation`: a statement about the
//! shipped API surface, NOT evidence against views-only semantics (see
//! `rich.rs` for the same scenario as a pure function of the same state).
//! Domain writes a scenario relies on (e.g. deferral of t2) are separately
//! declared domain writes made before the selection, never part of it.
//!
//! MIT, James Dixson.

use std::collections::{BTreeMap, BTreeSet};

use pim_app::dag::{EdgeCommand, EdgeListArgs, EdgeRmArgs, LabelCommand, LabelRmArgs};
use pim_app::node::{CloseArgs, ListArgs, NodeCommand, ReopenArgs, RmArgs};
use pim_core::appspec::readiness::readiness;
use pim_core::{AppSpec, Mutation, NodeId, Op, Props};
use pim_plan008_probes::{Check, Suite, strip_time};
use serde_json::{Value, json};

use crate::fixture::*;

const LIB: &str = "library-limitation";
const BYD: &str = "by-design (per-object override/participation is excluded from views-only; not a library limitation)";
const TECH: &str = "probe-technique: Journal::replay prefix over public crate APIs; library-limitation: no history query API";

/// One unsupported result per assertion of `scenario`.
fn all_unsupported(su: &mut Suite, scenario: &str, case: &str, why: &'static str) {
    for a in su.oracle().assertions(scenario) {
        su.emit(
            Check::unsupported(
                &a,
                case,
                LIB,
                json!({"expressible": true}),
                json!({"expressible": false}),
            )
            .note(why),
        );
    }
}

// ================================================================ F-01

pub fn s01(su: &mut Suite) {
    let mut w = fx_issue("vs-s01", Backend::Sqlite, "probe-r1");
    let (j0, _) = w.fp();
    let default = w.list(default_task());
    let record = w.list(kind("task"));
    let t3 = w.show("t3").unwrap();
    let (j1, _) = w.fp();
    let missing: Vec<&str> = ["t1", "t2", "t4", "t5", "t6", "t7", "t8", "t9"]
        .into_iter()
        .filter(|x| !has(&record, x))
        .collect();
    su.emit(
        Check::unsupported(
            "S-01.a",
            "default-work-view",
            LIB,
            json!({"listing": set(&["t1", "t2", "t4", "t5", "t6", "t7", "t8", "t9"])}),
            json!({"listing": default}),
        )
        .detail(json!({"view": "node list --kind task --open (no label negation; issue@v1 declares no [commands.list] work view)"}))
        .note("the ephemeral clause (label wisp absent) is not expressible: w1 is listed"),
    );
    su.emit(
        Check::measure(
            "S-01.b",
            "record-view",
            json!({"t3_listed": true, "missing": []}),
            json!({"t3_listed": has(&record, "t3"), "missing": missing}),
        )
        .detail(json!({"view": "node list --kind task", "listing": record}))
        .control("NC-01-1", json!({"t3_listed": false, "missing": []})),
    );
    su.emit(Check::measure(
        "S-01.c",
        "point-read-t3",
        json!({"found": true, "status": "closed", "close_reason": "postmortem: root cause X"}),
        json!({"found": true, "status": t3["effective_status"], "close_reason": t3["close_reason"]}),
    ));
    su.emit(
        Check::measure(
            "S-01.d",
            "t3-not-removed-by-selection",
            json!({"tombstoned": false, "in_record_view": true, "hidden_from_work_view_only": true}),
            json!({"tombstoned": t3["tombstoned"], "in_record_view": has(&record, "t3"), "hidden_from_work_view_only": !has(&default, "t3")}),
        )
        .note("V-shipped has no participation read: t3 is hidden by the --open view clause only, never excluded from memory"),
    );
    su.emit(Check::measure(
        "S-01.e",
        "journal-after-reads",
        json!({"len_unchanged": true, "hash_unchanged": true}),
        json!({"len_unchanged": j0.len == j1.len, "hash_unchanged": j0.hash == j1.hash}),
    ));
}

pub fn s02(su: &mut Suite) {
    let mut w = fx_guide("vs-s02");
    let all = w.app("recall", &[], None).unwrap();
    let r_all = w.ids_of(&all);
    let scoped = w.app("recall", &[("scope", "repo")], None).unwrap();
    let r_repo = w.ids_of(&scoped);
    su.emit(
        Check::measure("S-02.a", "recall-default", json!({"recall": set(&["r2", "gd1"])}), json!({"recall": r_all}))
            .detail(json!({"view": "guidance recall = AppSpec-declared [commands.list] filter {status=active, kind={kind}, labels=[scope:{scope}]}"}))
            .control("NC-01-2", json!({"recall": set(&["r1", "r2", "gd1"])})),
    );
    su.emit(Check::measure(
        "S-02.b",
        "recall-scope-repo",
        json!({"recall": set(&["r2", "gd1"])}),
        json!({"recall": r_repo}),
    ));
    let r1 = w.show("r1").unwrap();
    su.emit(Check::measure(
        "S-02.c",
        "point-read-r1",
        json!({"found": true, "status": "superseded", "core_closed": false, "tombstoned": false}),
        json!({"found": true, "status": r1["effective_status"], "core_closed": r1["status"] == "closed", "tombstoned": r1["tombstoned"]}),
    ));
    let inc = w.edges_of("r1", true);
    su.emit(Check::measure(
        "S-02.d",
        "edges-of-r1",
        json!({"incoming": ["s1"]}),
        json!({"incoming": inc}),
    ));
    let (j0, _) = w.fp();
    let mut always = true;
    for _ in 0..5 {
        let v = w.app("recall", &[], None).unwrap();
        always &= has(&w.ids_of(&v), "r2");
    }
    let (j1, _) = w.fp();
    su.emit(Check::measure(
        "S-02.e",
        "r2-recalled-indefinitely",
        json!({"r2_in_recall_every_read": true, "journal_unchanged": true}),
        json!({"r2_in_recall_every_read": always, "journal_unchanged": j0 == j1}),
    ));
}

pub fn s03(su: &mut Suite) {
    let mut w = fx_prov("vs-s03");
    w.update("c1", Some("accepted"), &[], Some("assessor"))
        .expect("accept c1 (declared domain write)");
    let p = w.ready_explain("pending");
    let ready = w.ready_set(&p);
    let blocked = w.blocked_map(&p);
    let c2_held = blocked
        .get("c2")
        .and_then(Value::as_array)
        .is_some_and(|a| a.iter().any(|b| b["node"] == "c1"));
    su.emit(
        Check::measure(
            "S-03.a",
            "pending-after-acceptance",
            json!({"c1_pending": false, "c2_held_by_c1": false}),
            json!({"c1_pending": has(&ready, "c1"), "c2_held_by_c1": c2_held}),
        )
        .detail(json!({"pending_ready": ready, "blocked": blocked}))
        .note("c1_pending := c1 in the pending ready list (shipped builtin)"),
    );
    let acc = w.list(ListArgs {
        kind: Some("claim".into()),
        status: Some("accepted".into()),
        ..ListArgs::default()
    });
    su.emit(Check::measure(
        "S-03.b",
        "claims-of-record-view",
        json!({"listing": ["c1"]}),
        json!({"listing": acc}),
    ));
    let all = w.list(kind("claim"));
    su.emit(Check::measure(
        "S-03.c",
        "all-claims-view",
        json!({"listing": set(&["c1", "c2"])}),
        json!({"listing": all}),
    ));
    let c1 = w.show("c1").unwrap();
    su.emit(Check::measure(
        "S-03.d",
        "c1-not-excluded",
        json!({"tombstoned": false, "listed": true}),
        json!({"tombstoned": c1["tombstoned"], "listed": has(&all, "c1")}),
    ));
}

// ================================================================ F-02

pub fn s04(su: &mut Suite) {
    let mut w = fx_issue("vs-s04", Backend::Sqlite, "probe-r1");
    // Declared DOMAIN write made for domain reasons before any selection.
    w.update("t2", Some("deferred"), &[], Some("planner"))
        .expect("defer t2");
    let (j0, p0) = w.fp();
    let open_view = w.list(default_task());
    let status_open_view = w.list(ListArgs {
        kind: Some("task".into()),
        status: Some("open".into()),
        ..ListArgs::default()
    });
    let r = w.ready_explain("ready");
    let ready = w.ready_set(&r);
    let blocked = w.blocked_map(&r);
    let t2 = w.show("t2").unwrap();
    let (j1, p1) = w.fp();
    su.emit(
        Check::unsupported(
            "S-04.a",
            "default-view-hides-t2",
            LIB,
            json!({"t2_listed": false, "other_unfinished_work_listed": true}),
            json!({"t2_listed": has(&status_open_view, "t2"), "other_unfinished_work_listed": has(&status_open_view, "t6")}),
        )
        .detail(json!({"--kind task --open": open_view, "--kind task --status open": status_open_view}))
        .note("POL-ISSUE-DEFAULT-2 needs 'status != deferred'; ListArgs has no negation: --open lists t2, and the positive --status open hides t2 only by also hiding in_progress t6"),
    );
    su.emit(
        Check::measure(
            "S-04.b",
            "readiness-of-t4",
            json!({"t4_ready": false, "t4_blockers": [{"node": "t2", "edge": "d1", "type": "blocks"}]}),
            json!({"t4_ready": has(&ready, "t4"), "t4_blockers": blocked["t4"]}),
        )
        .detail(json!({"reason_field": "absent (shipped Blocker: node, edge_type, role, via)"}))
        .control("NC-02-1", json!({"t4_ready": true, "t4_blockers": []})),
    );
    let t2_blocks_t4 = blocked["t4"]
        .as_array()
        .is_some_and(|a| a.iter().any(|b| b["node"] == "t2"));
    su.emit(
        Check::measure(
            "S-04.c",
            "t2-unsatisfied",
            json!({"t2_satisfied": false}),
            json!({"t2_satisfied": !t2_blocks_t4}),
        )
        .note("satisfaction is private in the library; inferred from t2 appearing as a blocker"),
    );
    su.emit(Check::measure(
        "S-04.d",
        "point-read-t2",
        json!({"found": true, "tombstoned": false, "status": "deferred"}),
        json!({"found": true, "tombstoned": t2["tombstoned"], "status": t2["effective_status"]}),
    ));
    su.emit(
        Check::measure(
            "S-04.e",
            "selection-adds-no-entries",
            json!({"selection_entries": 0, "projection_unchanged": true}),
            json!({"selection_entries": j1.len as i64 - j0.len as i64, "projection_unchanged": p0 == p1}),
        )
        .note("the deferral of t2 (actor planner) is a separately declared domain write made before the selection"),
    );
}

pub fn s05(su: &mut Suite) {
    let mut w = fx_issue("vs-s05", Backend::Sqlite, "probe-r1");
    let t2 = w.hex("t2");
    w.node(NodeCommand::Rm(RmArgs {
        id: t2,
        yes: true,
        by: None,
    }))
    .expect("rm t2");
    let r = w.ready_explain("ready");
    su.emit(
        Check::measure(
            "S-05.a",
            "tombstone-releases",
            json!({"t4_ready": true}),
            json!({"t4_ready": has(&w.ready_set(&r), "t4")}),
        )
        .note("existence-removal property of the library, not a selection outcome"),
    );
    // V's exclusion: a view under which t2 is absent. With shipped
    // positive filters that requires a domain deferral (declared) plus
    // `--status open`.
    let mut v = fx_issue("vs-s05-view", Backend::Sqlite, "probe-r1");
    v.update("t2", Some("deferred"), &[], Some("planner"))
        .unwrap();
    let (j0, _) = v.fp();
    let view = v.list(ListArgs {
        kind: Some("task".into()),
        status: Some("open".into()),
        ..ListArgs::default()
    });
    let r = v.ready_explain("ready");
    let t2n = v.show("t2").unwrap();
    let (j1, _) = v.fp();
    su.emit(Check::measure(
        "S-05.b",
        "view-exclusion-of-t2",
        json!({"t2_hidden": true, "t2_tombstoned": false, "t4_blockers": [{"node": "t2", "edge": "d1", "type": "blocks"}]}),
        json!({"t2_hidden": !has(&view, "t2"), "t2_tombstoned": t2n["tombstoned"], "t4_blockers": v.blocked_map(&r)["t4"]}),
    ).note("V-shipped exclusion = view --kind task --status open over a declared domain deferral"));
    let tomb_ops = v
        .all_ops()
        .iter()
        .filter(|i| matches!(i.op, Op::Tombstone))
        .count();
    su.emit(Check::measure(
        "S-05.c",
        "no-tombstone-for-selection",
        json!({"selection_entries": 0, "tombstone_ops": 0}),
        json!({"selection_entries": j1.len - j0.len, "tombstone_ops": tomb_ops}),
    ));
}

pub fn s06(su: &mut Suite) {
    let mut w = fx_prov("vs-s06");
    let p = w.ready_explain("pending");
    let blocked = w.blocked_map(&p);
    su.emit(Check::measure(
        "S-06.a",
        "pending-c1",
        json!({"c1_blockers": [{"node": "ev2", "edge": "rf1", "type": "refutes"}, {"node": "ev1", "edge": "sp1", "type": "supports"}]}),
        json!({"c1_blockers": blocked["c1"]}),
    ));
    su.emit(Check::measure(
        "S-06.b",
        "pending-c2",
        json!({"c2_blockers": [{"node": "c1", "edge": "df1", "type": "derived-from"}]}),
        json!({"c2_blockers": blocked["c2"]}),
    ));
    let claims = w.list(kind("claim"));
    let leaked: Vec<&String> = claims
        .iter()
        .filter(|x| ["ev1", "ev2", "src1"].contains(&x.as_str()))
        .collect();
    su.emit(
        Check::measure(
            "S-06.c",
            "claim-view",
            json!({"evidence_or_source_listed": [], "c1_still_held": true}),
            json!({"evidence_or_source_listed": leaked, "c1_still_held": blocked.get("c1").is_some()}),
        )
        .detail(json!({"claim_view": claims})),
    );
    let c1_in = pim_app::dag::run_edge_in(
        &EdgeCommand::List(EdgeListArgs {
            id: w.hex("c1"),
            incoming: true,
        }),
        &mut w.cx,
    )
    .unwrap()
    .0;
    let mut conf = BTreeMap::new();
    for e in c1_in["edges"].as_array().unwrap() {
        if e["props"].get("confidence").is_some() {
            conf.insert(
                w.l.name(e["id"].as_str().unwrap()),
                e["props"]["confidence"].clone(),
            );
        }
    }
    su.emit(Check::measure(
        "S-06.d",
        "edge-props",
        json!({"sp1": 0.8, "rf1": 0.6}),
        json!(conf),
    ));
}

// ================================================================ F-03 (disposition unsupported)

pub fn s07(su: &mut Suite) {
    let mut w = fx_issue("vs-s07", Backend::Sqlite, "probe-r1");
    su.emit(
        Check::unsupported("S-07.a", "planning-graph-edge-view", LIB,
            json!({"edges": set(&["d1", "d2", "c1", "c2", "d3"])}), json!({"edges": null}))
        .note("ListFilter/ListArgs are node-only: no declarative edge predicate (library limitation, not a rejection of V)"),
    );
    su.emit(
        Check::unsupported(
            "S-07.b",
            "provenance-trail-edge-view",
            LIB,
            json!({"edges": ["x1"]}),
            json!({"edges": null}),
        )
        .note("no declarative edge predicate"),
    );
    let all = w.list(ListArgs::default());
    su.emit(
        Check::measure(
            "S-07.c",
            "node-view-independent-of-edges",
            json!({"t1": true, "t2": true, "t9": true}),
            json!({"t1": has(&all, "t1"), "t2": has(&all, "t2"), "t9": has(&all, "t9")}),
        )
        .note("no edge views exist; node selection has no edge input")
        .control("NC-03-2", json!({"t1": true, "t2": true, "t9": false})),
    );
    su.emit(
        Check::unsupported(
            "S-07.d",
            "readiness-under-edge-view",
            LIB,
            json!({"readiness_under_view_equals_no_view": true}),
            json!({"readiness_under_view_equals_no_view": null}),
        )
        .note("no edge view to evaluate readiness under"),
    );
}

pub fn s08(su: &mut Suite) {
    let mut w = fx_issue("vs-s08", Backend::Sqlite, "probe-r1");
    let r = w.ready_explain("ready");
    su.emit(
        Check::unsupported(
            "S-08.a",
            "t4-while-d1-hidden",
            LIB,
            json!({"d1_hidden_by_a_view": true, "t4_ready": false}),
            json!({"d1_hidden_by_a_view": false, "t4_ready": has(&w.ready_set(&r), "t4")}),
        )
        .detail(json!({"t4_blockers": w.blocked_map(&r)["t4"]}))
        .note("no shipped view can hide d1; readiness measured with d1 present"),
    );
    let (j0, _) = w.fp();
    let t4 = w.hex("t4");
    let d1 = w.hex("d1");
    pim_app::dag::run_edge_in(
        &EdgeCommand::Rm(EdgeRmArgs {
            from: t4,
            edge: d1.clone(),
            by: Some("alice".into()),
        }),
        &mut w.cx,
    )
    .expect("edge rm");
    let (j1, _) = w.fp();
    let last = w.ops("w").pop().unwrap();
    let r = w.ready_explain("ready");
    su.emit(Check::measure(
        "S-08.b",
        "release-is-named-op",
        json!({"op": "edge_remove", "actor": "alice", "entries": 1, "t4_ready_after": true}),
        json!({"op": op_tag(&last.op), "actor": last.by.as_ref().map(|a| a.as_str().to_string()), "entries": j1.len - j0.len, "t4_ready_after": has(&w.ready_set(&r), "t4")}),
    ).note("the only shipped release is the named journaled EdgeRemove; no view choice exists that could release t4"));
    let hist: Vec<Value> = w
        .ops("w")
        .iter()
        .filter_map(|i| match &i.op {
            Op::EdgeAdd(e) if e.id.to_hex() == d1 => {
                Some(json!({"op": "edge_add", "by": i.by.as_ref().map(|a| a.as_str())}))
            }
            Op::EdgeRemove { id } if id.to_hex() == d1 => {
                Some(json!({"op": "edge_remove", "by": i.by.as_ref().map(|a| a.as_str())}))
            }
            _ => None,
        })
        .collect();
    su.emit(
        Check::measure(
            "S-08.c",
            "d1-history",
            json!({"history": [{"op": "edge_add", "by": "probe"}, {"op": "edge_remove", "by": "alice"}]}),
            json!({"history": hist}),
        )
        .note(TECH),
    );
}

pub fn s09(su: &mut Suite) {
    let (mut w, outcomes) = fx_onto("vs-s09");
    su.emit(Check::measure(
        "S-09.a",
        "ontology-2-cycle-accepted",
        json!({"o2": true, "o3": true}),
        json!({"o2": outcomes[1]["accepted"], "o3": outcomes[2]["accepted"]}),
    ));
    let out = w.edges_of("dog", false);
    let inc = w.edges_of("dog", true);
    su.emit(Check::measure(
        "S-09.b",
        "edges-of-dog",
        json!({"outgoing": set(&["o1", "o3"]), "incoming": ["o2"]}),
        json!({"outgoing": out, "incoming": inc}),
    ));
    let concepts = w.list(kind("concept"));
    su.emit(
        Check::unsupported(
            "S-09.c",
            "ontology-view-hiding-equivalentTo",
            LIB,
            json!({"edges": set(&["o1", "o4", "o5"])}),
            json!({"edges": null}),
        )
        .detail(json!({"concepts_listed": concepts}))
        .note("no declarative edge predicate"),
    );
    let ready = w.app("ready", &[], None);
    su.emit(
        Check::measure(
            "S-09.d",
            "scheduling-cycle-report",
            json!({"ontology_cycle_reported_as_invalid_scheduling_dependency": false}),
            json!({"ontology_cycle_reported_as_invalid_scheduling_dependency": outcomes.iter().any(|o| o["accepted"] == false)}),
        )
        .detail(json!({"readiness_on_unbound_namespace": ready.as_ref().err().map(|e| e.code())})),
    );
}

// ================================================================ F-04

pub fn s10(su: &mut Suite) {
    let mut w = fx_issue("vs-s10", Backend::Sqlite, "probe-r1");
    let sink = w.sink(false);
    let (j0, _) = w.fp();
    let t1 = w.hex("t1");
    w.app("close", &[("id", &t1), ("reason", "done")], None)
        .expect("close t1");
    let (j1, _) = w.fp();
    let new_ops: Vec<String> = w
        .ops("w")
        .iter()
        .rev()
        .take(j1.len - j0.len)
        .map(|i| op_tag(&i.op))
        .collect();
    let t1n = w.show("t1").unwrap();
    let work = w.list(default_task());
    let rec = w.list(kind("task"));
    su.emit(
        Check::measure(
            "S-10.a",
            "coupled-close-applied",
            json!({"t1_status": "closed", "in_work_view": false, "in_record_view": true}),
            json!({"t1_status": t1n["effective_status"], "in_work_view": has(&work, "t1"), "in_record_view": has(&rec, "t1")}),
        )
        .note("visibility is derived from state: no second register, coupling inherent"),
    );
    su.emit(
        Check::measure(
            "S-10.b",
            "close-journal-growth",
            json!({"entries_added": 1, "ops": ["close"]}),
            json!({"entries_added": j1.len - j0.len, "ops": new_ops}),
        )
        .note("iotas carry no batch identity; a single iota trivially shares one"),
    );
    let before = w.fp();
    let default0 = w.list(default_task());
    let ready0 = w.ready_explain("ready");
    let e = w.update("t7", Some("bogus"), &[], None).unwrap_err();
    let after = w.fp();
    let default1 = w.list(default_task());
    let ready1 = w.ready_explain("ready");
    su.emit(Check::measure(
        "S-10.c",
        "invalid-op-refused",
        json!({"refused": true, "error": {"code": "appspec_violation", "rule": "unknown_status"}}),
        json!({"refused": true, "error": err_json(&e)}),
    ));
    su.emit(
        Check::measure(
            "S-10.d",
            "refusal-invariance",
            json!({"journal_len_delta": 0, "journal_hash_equal": true, "projection_equal": true, "default_view_equal": true, "readiness_equal": true, "effects": 1}),
            json!({"journal_len_delta": after.0.len as i64 - before.0.len as i64, "journal_hash_equal": after.0.hash == before.0.hash, "projection_equal": after.1 == before.1, "default_view_equal": default0 == default1, "readiness_equal": ready0 == ready1, "effects": sink.total()}),
        )
        .note("effects=1 is the Close of t1 in (a); the refused (b) adds none")
        .control("NC-04-1", json!({"journal_len_delta": 1, "journal_hash_equal": true, "projection_equal": true, "default_view_equal": true, "readiness_equal": true, "effects": 1})),
    );
}

pub fn s11(su: &mut Suite) {
    let mut w = fx_issue("vs-s11", Backend::Sqlite, "probe-r1");
    let sink = w.sink(false);
    let before = w.fp();
    let list0 = w.list(ListArgs::default());
    let n = ns("w");
    let create = Mutation::create("task", props(json!({"title": "t10"})));
    let t10 = pim_app::with_store!(w.cx.opened(), s => s.predict_create_ids(&n, std::slice::from_ref(&create))).unwrap()[0];
    let missing = NodeId::from_bytes([7; 32]);
    let r = w.apply(
        "w",
        vec![
            create,
            Mutation::edge_add(t10, w.nid("t2"), "blocks", Props::new()),
            Mutation::edge_add(t10, missing, "blocks", Props::new()),
        ],
    );
    let after = w.fp();
    let list1 = w.list(ListArgs::default());
    su.emit(Check::measure(
        "S-11.a",
        "batch-refused",
        json!({"refused": true, "code": "not_found"}),
        json!({"refused": r.is_err(), "code": r.as_ref().err().map(|e| e.code())}),
    ));
    su.emit(Check::measure(
        "S-11.b",
        "no-t10-in-views",
        json!({"t10_exists": false, "listing_equal": true}),
        json!({"t10_exists": pim_app::with_store!(w.cx.opened(), s => s.get(&t10).is_some()), "listing_equal": list0 == list1}),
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

pub fn s12(su: &mut Suite) {
    all_unsupported(
        su,
        "S-12",
        "node-exclusion-edge-coupling",
        "no per-object exclusion (excluded from V by definition) and no edge predicate to express the coupled view",
    );
}

// ================================================================ F-05 (disposition unsupported)

fn byd(su: &mut Suite, a: &str, case: &str, why: &str) {
    su.emit(
        Check::unsupported(
            a,
            case,
            BYD,
            json!({"expressible": true}),
            json!({"expressible": false}),
        )
        .note(why.to_string()),
    );
}

pub fn f05(su: &mut Suite) {
    for a in ["S-13.a", "S-13.b", "S-13.c", "S-13.f"] {
        byd(
            su,
            a,
            "shared-override",
            "a shared per-object override is participation; views-only has none",
        );
    }
    for a in ["S-13.d", "S-13.e"] {
        su.emit(
            Check::unsupported(a, "agent-local-narrowing", LIB, json!({"persisted_local_view": true}), json!({"persisted_local_view": false}))
                .note("ad-hoc node list args narrow per invocation but there is no persisted agent-local view definition to compose with a default"),
        );
    }
    for a in ["S-14.a", "S-14.b", "S-14.c"] {
        byd(
            su,
            a,
            "override-precedence",
            "override > state-derived default precedence needs a per-object override",
        );
    }
}

pub fn s15(su: &mut Suite) {
    let mut w = fx_issue("vs-s15", Backend::Sqlite, "probe-r1");
    let (j0, _) = w.fp();
    // V analogue of exclude/re-include t3: switching between shipped views.
    let work = w.list(default_task());
    let rec = w.list(kind("task"));
    let t3 = w.show("t3").unwrap();
    let (j1, _) = w.fp();
    su.emit(
        Check::measure(
            "S-15.a",
            "t3-after-view-switch",
            json!({"hidden_in_work_view": true, "listed_in_record_view": true, "status": "closed", "close_reason": "postmortem: root cause X"}),
            json!({"hidden_in_work_view": !has(&work, "t3"), "listed_in_record_view": has(&rec, "t3"), "status": t3["effective_status"], "close_reason": t3["close_reason"]}),
        )
        .note("V analogue = choosing a different shipped view (--kind task --open vs --kind task); no per-object re-include op exists")
        .control("NC-05-1", json!({"hidden_in_work_view": true, "listed_in_record_view": true, "status": "open", "close_reason": "postmortem: root cause X"})),
    );
    su.emit(
        Check::unsupported("S-15.b", "tombstoned-t5-explicit-diagnostic", LIB,
            json!({"explicit_diagnostic": true}), json!({"explicit_diagnostic": false}))
        .note("shipped views cannot name a record, so there is no request to refuse with a diagnostic (a tombstoned node is simply absent)"),
    );
    let reopens = w
        .all_ops()
        .iter()
        .filter(|i| matches!(i.op, Op::Reopen))
        .count();
    su.emit(Check::measure(
        "S-15.c",
        "no-reopen-from-view-switch",
        json!({"view_switch_entries": 0, "reopen_ops": 0}),
        json!({"view_switch_entries": j1.len - j0.len, "reopen_ops": reopens}),
    ));
}

// ================================================================ F-06

pub fn s16(su: &mut Suite) {
    let mut w = W::new("vs-s16", Backend::Sqlite, "w", None, "probe-r1");
    w.create("n1", "note", &[], &["title=n1"], &[]);
    w.bind("w", Some("issue"));
    w.app_create("t1", "create", &[("title", "a")], None);
    let tasks = w.list(default_task());
    let all = w.list(ListArgs::default());
    let r = w.ready_explain("ready");
    su.emit(Check::measure(
        "S-16.a",
        "kind-task-view",
        json!({"n1_listed": false}),
        json!({"n1_listed": has(&tasks, "n1")}),
    ));
    su.emit(Check::measure(
        "S-16.b",
        "all-nodes-view",
        json!({"n1_listed": true}),
        json!({"n1_listed": has(&all, "n1")}),
    ));
    su.emit(
        Check::unsupported(
            "S-16.c",
            "n1-readiness-treatment",
            LIB,
            json!({"n1_treatment_reported": true}),
            json!({"n1_treatment_reported": false}),
        )
        .detail(json!({"n1_ready": has(&w.ready_set(&r), "n1")}))
        .note("shipped readiness does not check kind declaration: undeclared kind silently ready"),
    );
    su.emit(
        Check::unsupported(
            "S-16.d",
            "n1-unmapped-diagnostic",
            LIB,
            json!({"unmapped_diagnostic": true}),
            json!({"unmapped_diagnostic": false}),
        )
        .note("no shipped view/list emits an undeclared-kind diagnostic"),
    );
}

pub fn s17(su: &mut Suite) {
    let (mut w, _) = fx_onto("vs-s17");
    let all = w.list(ListArgs::default());
    su.emit(Check::measure(
        "S-17.a",
        "default-view",
        json!({"listing": set(&["dog", "canine", "mammal", "organ"])}),
        json!({"listing": all}),
    ));
    su.emit(
        Check::unsupported(
            "S-17.b",
            "class-of-dog",
            LIB,
            json!({"class": "no class / unbound"}),
            json!({"class": null}),
        )
        .note("no class concept in shipped views"),
    );
    let r = w.app("ready", &[], None);
    su.emit(Check::measure(
        "S-17.c",
        "readiness-request",
        json!({"reported": "not-applicable", "code": "invalid_args"}),
        json!({"reported": if r.is_err() { "not-applicable" } else { "answered" }, "code": r.as_ref().err().map(|e| e.code())}),
    ));
    su.emit(
        Check::unsupported(
            "S-17.d",
            "membership-of-dog",
            LIB,
            json!({"membership": "included-by-declared-unbound-default"}),
            json!({"membership": null}),
        )
        .note("no declared unbound default view; membership is only implicit"),
    );
}

// ================================================================ F-07

pub fn s18(su: &mut Suite) {
    let mut w = fx_issue_mixed("vs-s18", Backend::Sqlite);
    w.bind("p", Some("provenance"));
    fill_prov(&mut w);
    w.app_create("cx", "claim-fact", &[("statement", "cx")], None);
    let r = w.edge("cw1", "cx", "t3", "cites-work", &[], Some("w"), None);
    su.emit(Check::measure(
        "S-18.a",
        "create-cw1",
        json!({"refused": true, "error": {"code": "appspec_violation", "rule": "unknown_edge_type"}}),
        json!({"refused": r.is_err(), "error": r.as_ref().err().map(err_json)}),
    ));
    let before = w.show("cx").unwrap()["effective_status"].clone();
    w.use_ns("w");
    let t3 = w.hex("t3");
    w.app("reopen", &[("id", &t3)], None).expect("reopen t3");
    w.app("close", &[("id", &t3), ("reason", "again")], None)
        .expect("close t3");
    w.use_ns("p");
    let after = w.show("cx").unwrap()["effective_status"].clone();
    su.emit(
        Check::measure(
            "S-18.b",
            "cx-status-after-t3-close-reopen",
            json!({"before": "proposed", "after": "proposed"}),
            json!({"before": before, "after": after}),
        )
        .control("NC-07-1", json!({"before": "proposed", "after": "changed"})),
    );
    let p = w.ready_explain("pending");
    let blocked = w.blocked_map(&p);
    su.emit(Check::measure(
        "S-18.c",
        "pending-in-p",
        json!({"cx_blockers": null, "cx_ready": true}),
        json!({"cx_blockers": blocked.get("cx"), "cx_ready": has(&w.ready_set(&p), "cx")}),
    ));
    su.emit(
        Check::unsupported("S-18.d", "what-cites-t3", LIB,
            json!({"result": [{"node": "cx", "app": "provenance", "spec": "P1"}]}), json!({"result": null}))
        .note("shipped views are namespace-scoped node filters: no cross-namespace edge query (and cites-work is undeclared)"),
    );
}

pub fn s19(su: &mut Suite) {
    let mut w = fx_issue("vs-s19", Backend::Sqlite, "probe-r1");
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
    .expect("ref add");
    let p0 = w.ready_explain("pending");
    let v0 = w.list(kind("claim"));
    w.use_ns("w");
    let t3 = w.hex("t3");
    w.node(NodeCommand::Rm(RmArgs {
        id: t3,
        yes: true,
        by: None,
    }))
    .expect("rm t3");
    w.use_ns("p");
    let sink = w.sink(false);
    w.rebuild();
    let p1 = w.ready_explain("pending");
    let v1 = w.list(kind("claim"));
    su.emit(Check::measure(
        "S-19.a",
        "cx-unaffected",
        json!({"cx_ready_before": true, "cx_ready_after": true, "cx_in_claim_view_before": true, "cx_in_claim_view_after": true}),
        json!({"cx_ready_before": has(&w.ready_set(&p0), "cx"), "cx_ready_after": has(&w.ready_set(&p1), "cx"), "cx_in_claim_view_before": has(&v0, "cx"), "cx_in_claim_view_after": has(&v1, "cx")}),
    ).note("class/participation parts: no such concepts in V-shipped; readiness and view membership measured"));
    su.emit(Check::measure(
        "S-19.b",
        "rebuild-zero-effects",
        json!({"effects": 0}),
        json!({"effects": sink.total()}),
    ));
    let cx = w.show("cx").unwrap();
    let refs: Vec<Value> = cx["refs"].as_array().unwrap().iter().map(|r| json!({"kind": r["kind"], "target_is_verbatim": r["target"] == json!(target), "role": r["role"]})).collect();
    su.emit(Check::measure(
        "S-19.c",
        "ref-retained",
        json!({"refs": [{"kind": "node", "target_is_verbatim": true, "role": "cites"}]}),
        json!({"refs": refs}),
    ));
}

pub fn s20(su: &mut Suite) {
    let mut w = fx_issue_mixed("vs-s20", Backend::Sqlite);
    w.bind("p", Some("provenance"));
    fill_prov(&mut w);
    w.update("c1", Some("accepted"), &[], Some("assessor"))
        .expect("accept c1");
    w.use_ns("w");
    w.app_create("t11", "create", &[("title", "t11")], None);
    w.edge("d9", "t11", "c1", "blocks", &[], Some("p"), None)
        .expect("cross-ns edge d9");
    let r = w.ready_explain("ready");
    let blocked = w.blocked_map(&r);
    su.emit(
        Check::unsupported(
            "S-20.a",
            "interpretation-reported",
            LIB,
            json!({"interpretation_reported": true}),
            json!({"interpretation_reported": r.get("interpretation").is_some()}),
        )
        .note("the shipped readiness envelope names no interpretation"),
    );
    su.emit(Check::measure(
        "S-20.b",
        "source-spec-interpretation",
        json!({"t11_ready": false, "t11_blockers": [{"node": "c1", "edge": "d9", "type": "blocks"}]}),
        json!({"t11_ready": has(&w.ready_set(&r), "t11"), "t11_blockers": blocked["t11"]}),
    ));
    su.emit(
        Check::unsupported(
            "S-20.c",
            "destination-spec-interpretation",
            LIB,
            json!({"t11_ready": true}),
            json!({"t11_ready": false}),
        )
        .note("no destination-spec or cross-app class interpretation"),
    );
    su.emit(
        Check::unsupported(
            "S-20.d",
            "silence",
            LIB,
            json!({"interpretation_reported": true}),
            json!({"interpretation_reported": false}),
        )
        .note("silent about its interpretation"),
    );
}

// ================================================================ F-10

pub fn s32(su: &mut Suite) {
    let mut w = fx_issue("vs-s32", Backend::Sqlite, "probe-r1");
    w.update("t1", Some("blocked"), &[], None).unwrap();
    let sink = w.sink(false);
    let wfp0 = w.ns_fp("w");
    let view0 = w.list(default_task());
    let cfg0 = w.ops("_config").len();
    let (out, h2) = rebind(&mut w, "issue-v2x.toml", ISSUE_V2X, "rebinder");
    if !h2.is_empty() {
        w.l.add("H2", &h2);
    }
    let cfg: Vec<Value> = w
        .ops("_config")
        .into_iter()
        .skip(cfg0)
        .map(|i| json!({"op": op_tag(&i.op), "by": i.by.as_ref().map(|x| x.as_str())}))
        .collect();
    w.use_ns("w");
    let wfp1 = w.ns_fp("w");
    let view1 = w.list(default_task());
    su.emit(
        Check::measure(
            "S-32.a",
            "rebind-recorded",
            json!({"rebind": {"import": "ok", "bind": null}, "recorded_in_journal": true, "actor": "rebinder"}),
            json!({"rebind": out, "recorded_in_journal": !cfg.is_empty(), "actor": if cfg.iter().all(|c| c["by"] == "rebinder") { "rebinder" } else { "mixed" }}),
        )
        .detail(json!({"config_iotas": cfg})),
    );
    let stamp = |w: &mut W, l: &str| -> String {
        let h = w.show(l).unwrap()["props"]["app_hash"]
            .as_str()
            .unwrap_or("")
            .to_string();
        w.l.name(&h)
    };
    let st = json!({"t1": stamp(&mut w, "t1"), "t2": stamp(&mut w, "t2")});
    su.emit(
        Check::measure(
            "S-32.b",
            "creation-stamps",
            json!({"t1": "H1", "t2": "H1"}),
            st,
        )
        .control("NC-10-1", json!({"t1": "H2", "t2": "H2"})),
    );
    su.emit(Check::unsupported("S-32.c", "class-of-t1-now", LIB,
        json!({"class": "in-progress", "kind": "mapping-induced-reclassification", "node_write": false}),
        json!({"class": null, "kind": null, "node_write": wfp0 != wfp1}))
        .detail(json!({"work_view_equal_across_rebind": view0 == view1}))
        .note("no class mapping in shipped views; the rebind wrote nothing to namespace w and the shipped view output followed the bound spec unchanged"));
    su.emit(
        Check::unsupported(
            "S-32.d",
            "historical-class-at-K0",
            LIB,
            json!({"as_of_K0": {"H1/CM-1": "to-do", "H2/CM-2": "in-progress"}}),
            json!({"as_of_K0": null}),
        )
        .note("shipped views have no historical cutoff and no class mapping"),
    );
    su.emit(
        Check::unsupported("S-32.e", "rebind-effects", LIB, json!({"effects": 0}), json!({"effects": sink.total()}))
            .detail(json!({"events": sink.events()}))
            .note("measured: app bind retires the old binding with Op::Close in _config, dispatching one Close event (isolation.md mismatch 6)"),
    );
}

pub fn s33(su: &mut Suite) {
    let mut w = fx_issue("vs-s33", Backend::Sqlite, "probe-r1");
    w.update("t2", Some("deferred"), &[], None).unwrap();
    let wfp0 = w.ns_fp("w");
    let t2_0 = w.show("t2").unwrap();
    let (out, _) = rebind(&mut w, "issue-v3x.toml", ISSUE_V3X, "rebinder");
    w.use_ns("w");
    let wfp1 = w.ns_fp("w");
    let t2_1 = w.show("t2").unwrap();
    su.emit(
        Check::unsupported(
            "S-33.a",
            "t2-undeclared-status-diagnostic",
            LIB,
            json!({"diagnostic": "status not declared by current spec", "data_rewritten": false}),
            json!({"diagnostic": null, "data_rewritten": strip_time(&t2_0) != strip_time(&t2_1)}),
        )
        .detail(json!({"rebind": out, "t2_status": t2_1["effective_status"]}))
        .note("shipped views/readiness emit no undeclared-status diagnostic"),
    );
    let tasks = w.list(default_task());
    let r = w.ready_explain("ready");
    su.emit(
        Check::unsupported(
            "S-33.b",
            "t2-treatment-stated",
            LIB,
            json!({"treatment_stated": true}),
            json!({"treatment_stated": false}),
        )
        .detail(json!({"t2_in_view": has(&tasks, "t2"), "t4_blockers": w.blocked_map(&r)["t4"]}))
        .note("t2 silently listed and silently unsatisfied"),
    );
    su.emit(Check::measure(
        "S-33.c",
        "rebind-writes-nothing-to-t2",
        json!({"namespace_w_journal_unchanged": true}),
        json!({"namespace_w_journal_unchanged": wfp0 == wfp1}),
    ));
}

pub fn s34(su: &mut Suite) {
    byd(
        su,
        "S-34.a",
        "explicit-decision-persists",
        "an explicit per-object membership decision is participation",
    );
    su.emit(
        Check::unsupported("S-34.b", "default-follows-policy-switch", LIB, json!({"persisted_default_policy": true}), json!({"persisted_default_policy": false}))
            .note("no persisted default view policy to switch, and POL-ISSUE-DEFAULT-2 (status != deferred) is not expressible"),
    );
    byd(
        su,
        "S-34.c",
        "explicit-vs-default-explanation",
        "with no explicit decisions there is nothing to distinguish",
    );
}

// ================================================================ F-11 (disposition unsupported)

pub fn f11(su: &mut Suite) {
    for s in ["S-35", "S-36", "S-37"] {
        all_unsupported(
            su,
            s,
            "as-of-view",
            "shipped views have no historical cutoff parameter (no history query API)",
        );
    }
}

// ================================================================ F-12

pub fn s38(su: &mut Suite) {
    let mut w = W::new("vs-s38", Backend::Sqlite, "l", None, "probe-r1");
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
    let (j0, _) = w.fp();
    w.use_ns("l");
    let l_all = w.list(ListArgs::default());
    let mut eff = BTreeMap::new();
    let mut nodes = BTreeMap::new();
    for l in ["la", "lb", "lc", "ld"] {
        let n = w.show(l).unwrap();
        eff.insert(l.to_string(), n["effective_status"].clone());
        nodes.insert(l.to_string(), n);
    }
    w.use_ns("lw");
    let lw_all = w.list(ListArgs::default());
    eff.insert(
        "le".into(),
        w.show("le").unwrap()["effective_status"].clone(),
    );
    let (j1, _) = w.fp();
    let hidden: Vec<&str> = ["la", "lb", "lc", "ld", "le"]
        .into_iter()
        .filter(|x| !has(&l_all, x) && !has(&lw_all, x))
        .collect();
    su.emit(
        Check::measure(
            "S-38.a",
            "no-close-exclusion",
            json!({"hidden": []}),
            json!({"hidden": hidden}),
        )
        .note("record view = node list without --open")
        .control("NC-12-1", json!({"hidden": ["la"]})),
    );
    su.emit(Check::measure(
        "S-38.b",
        "la-close-reason",
        json!({"close_reason": "done"}),
        json!({"close_reason": nodes["la"]["close_reason"]}),
    ));
    su.emit(Check::unsupported("S-38.c", "dual-state-reported", LIB,
        json!({"ld_divergence_reported": true, "le_divergence_reported": true}),
        json!({"ld_divergence_reported": false, "le_divergence_reported": false}))
        .detail(json!({"ld": {"core": nodes["ld"]["status"], "props_status": nodes["ld"]["props"]["status"], "effective": nodes["ld"]["effective_status"]}}))
        .note("shipped views silently resolve core closed over props.status"));
    su.emit(Check::measure(
        "S-38.d",
        "effective-status",
        json!({"la": "closed", "lb": "open", "lc": "closed", "lc_core": "open", "ld": "closed", "le": "open"}),
        json!({"la": eff["la"], "lb": eff["lb"], "lc": eff["lc"], "lc_core": nodes["lc"]["status"], "ld": eff["ld"], "le": eff["le"]}),
    ));
    su.emit(Check::measure(
        "S-38.e",
        "fixture-immutable",
        json!({"journal_unchanged": true}),
        json!({"journal_unchanged": j0 == j1}),
    ));
}

pub fn s39(su: &mut Suite) {
    let mut w = fx_combined("vs-s39", Backend::Sqlite);
    let t1 = w.hex("t1");
    w.app("close", &[("id", &t1)], None).unwrap();
    let last = w.ops("w").pop().unwrap();
    su.emit(
        Check::unsupported(
            "S-39.a",
            "completion-in-app-state",
            LIB,
            json!({"completion_register": "app status"}),
            json!({"completion_register": format!("core {} op", op_tag(&last.op))}),
        )
        .note(
            "issue close verb writes core Op::Close; shipped --open view reads the core register",
        ),
    );
    su.emit(
        Check::unsupported(
            "S-39.b",
            "no-core-register-dependence",
            LIB,
            json!({"computable_without_core_register": true}),
            json!({"computable_without_core_register": false}),
        )
        .note("ListArgs --open/--closed and effective_status read the core register"),
    );
    let closes = ["g", "p"]
        .iter()
        .map(|s| {
            w.ops(s)
                .iter()
                .filter(|i| matches!(i.op, Op::Close { .. }))
                .count()
        })
        .sum::<usize>();
    su.emit(Check::measure(
        "S-39.c",
        "guidance-provenance-no-core-close",
        json!({"close_ops_in_g_and_p": 0}),
        json!({"close_ops_in_g_and_p": closes}),
    ));
    su.emit(Check::unsupported("S-39.d", "legacy-close-declared-rule", LIB,
        json!({"rule_declared": true}), json!({"rule_declared": false}))
        .note("Close is interpreted by a hard-coded core rule; never mapped to exclusion by shipped views"));
}

// ================================================================ F-13

fn queries(w: &mut W) -> Vec<Value> {
    let mut out = vec![];
    w.use_ns("w");
    for a in [
        ListArgs::default(),
        default_task(),
        kind("task"),
        kind("gate"),
        status("in_progress"),
        ListArgs {
            labels: vec!["wisp".into()],
            ..ListArgs::default()
        },
        ListArgs {
            closed: true,
            ..ListArgs::default()
        },
        ListArgs {
            stamp: Some("issue".into()),
            ..ListArgs::default()
        },
    ] {
        out.push(json!(w.list(a)));
    }
    out.push(strip_time(&w.show("t3").unwrap()));
    out.push(json!(w.edges_of("t9", false)));
    out.push(json!(w.edges_of("t2", true)));
    out.push(strip_time(&w.ready_explain("ready")));
    out.push(strip_time(&w.app("ready", &[], None).unwrap()));
    w.use_ns("g");
    out.push(strip_time(&w.app("recall", &[], None).unwrap()["nodes"]));
    out.push(strip_time(
        &w.app("recall", &[("scope", "repo")], None).unwrap()["nodes"],
    ));
    out.push(strip_time(&w.show("r1").unwrap()));
    w.use_ns("p");
    out.push(strip_time(&w.ready_explain("pending")));
    out.push(json!(w.list(kind("claim"))));
    w.use_ns("w");
    out
}

pub fn s40_on(su: &mut Suite, b: Backend, variant: &str) {
    let mut w = fx_combined(&format!("vs-s40-{variant}"), b);
    let sink = w.sink(false);
    let (j0, p0) = w.fp();
    let q1 = queries(&mut w);
    let q2 = queries(&mut w);
    let (j1, p1) = w.fp();
    let v = |c: Check| {
        if variant.is_empty() {
            c
        } else {
            c.variant(variant)
        }
    };
    let mut a = Check::measure("S-40.a", "journal-invariant", json!({"len_delta": 0, "hash_equal": true}),
        json!({"len_delta": j1.len as i64 - j0.len as i64, "hash_equal": j0.hash == j1.hash}))
        .detail(json!({"queries_run": q1.len() * 2}))
        .note("V-shipped selections: node list x8 (ListArgs), show, edge list x2, ready --explain, ready, recall x2, show r1, pending --explain, claim list; each run twice");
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
        "repeat-equal",
        json!({"repeat_equal": true}),
        json!({"repeat_equal": q1 == q2}),
    )));
}

pub fn s40(su: &mut Suite) {
    s40_on(su, Backend::Sqlite, "");
}
pub fn s40_git(su: &mut Suite) {
    s40_on(su, Backend::Git, "git");
}

pub fn s41(su: &mut Suite) {
    let mut w = fx_issue("vs-s41", Backend::Sqlite, "probe-r1");
    let sink = w.sink(false);
    let (j0, p0) = w.fp();
    let mut outs_ab = vec![];
    let mut outs_ba = vec![];
    for i in 0..10 {
        // default, record, in-progress views; both orders alternately.
        let d = w.list(default_task());
        let r = w.list(kind("task"));
        let ip = w.list(status("in_progress"));
        if i % 2 == 0 {
            outs_ab.push(json!([d, r, ip]));
        } else {
            let ip2 = w.list(status("in_progress"));
            let r2 = w.list(kind("task"));
            let d2 = w.list(default_task());
            outs_ba.push(json!([d2, r2, ip2]));
        }
        w.ready_explain("ready");
    }
    let (j1, p1) = w.fp();
    su.emit(Check::measure(
        "S-41.a",
        "node-state-unchanged",
        json!({"projection_equal": true}),
        json!({"projection_equal": p0 == p1}),
    ));
    su.emit(Check::measure(
        "S-41.b",
        "no-writes-from-view-choice",
        json!({"journal_equal": true, "effects": 0, "order_independent": true}),
        json!({"journal_equal": j0 == j1, "effects": sink.total(), "order_independent": outs_ab.iter().all(|x| x == &outs_ab[0]) && outs_ba.iter().all(|x| x == &outs_ab[0])}),
    ).note("planning (edge) and agent-local views are not expressible in V-shipped; switched among default/record/in-progress views in both orders"));
    su.emit(
        Check::measure(
            "S-41.c",
            "no-lifecycle-or-per-object-write",
            json!({"entries_written": 0}),
            json!({"entries_written": j1.len - j0.len}),
        )
        .detail(json!({"journal_len": j1.len}))
        .note("journal length equal before/after: no Set/Close/Reopen/label write of any kind"),
    );
}

// ================================================================ F-14

pub fn s42(su: &mut Suite) {
    let mut w = fx_issue("vs-s42", Backend::Sqlite, "probe-r1");
    let all = w.list(ListArgs::default());
    let open = w.list(ListArgs {
        open: true,
        ..ListArgs::default()
    });
    let excluded: Vec<String> = all.iter().filter(|x| !open.contains(x)).cloned().collect();
    // Shipped declaration surface: a probe-authored [commands.list] view.
    let base = ISSUE.to_string();
    let ok_decl = format!(
        "{base}\n[[commands]]\nname = \"work\"\n[commands.list]\nfilter = {{ kind = \"task\", open = true }}\n"
    );
    let neg_decl = format!(
        "{base}\n[[commands]]\nname = \"work\"\n[commands.list]\nfilter = {{ kind = \"task\", open = true, not_labels = [\"wisp\"] }}\n"
    );
    let ok = AppSpec::from_toml(&ok_decl).is_ok();
    let neg = AppSpec::from_toml(&neg_decl)
        .err()
        .map(|e| e.code().to_string());
    su.emit(Check::unsupported("S-42.a", "default", LIB,
        json!({"excluded": set(&["t3", "g1", "w1"])}), json!({"excluded": excluded.clone()}))
        .detail(json!({"positive_list_declaration_parses": ok, "negated_list_declaration": neg}))
        .note("best shipped default = --open; 'kind != gate' and 'label wisp absent' need negation, which ListFilter rejects (deny_unknown_fields)"));
    su.emit(
        Check::measure(
            "S-42.b",
            "include-closed",
            json!({"added": ["t3"]}),
            json!({"added": excluded}),
        )
        .note("the closed clause (--open) toggles independently: dropping it adds exactly t3"),
    );
    su.emit(
        Check::unsupported(
            "S-42.c",
            "include-gates",
            LIB,
            json!({"added": ["g1"]}),
            json!({"added": null}),
        )
        .note("no gate-exclusion clause to toggle (no negation)"),
    );
    su.emit(
        Check::unsupported(
            "S-42.d",
            "include-ephemeral",
            LIB,
            json!({"added": ["w1"]}),
            json!({"added": null}),
        )
        .note("no label-absence clause"),
    );
    su.emit(
        Check::unsupported(
            "S-42.e",
            "all-three",
            LIB,
            json!({"added": set(&["t3", "g1", "w1"])}),
            json!({"added": null}),
        )
        .note("only the closed clause exists"),
    );
    let views: Vec<String> = issue()
        .commands
        .iter()
        .filter(|c| c.list.is_some())
        .map(|c| c.name.clone())
        .collect();
    su.emit(Check::unsupported("S-42.f", "declaration", LIB,
        json!({"app_declared_filters": 3, "per_object_fields_written": 0}), json!({"app_declared_filters": views.len(), "per_object_fields_written": 0}))
        .detail(json!({"issue_list_commands": views}))
        .note("issue@v1 declares no [commands.list] view; V-shipped writes no per-object field either way"));
}

pub fn s43(su: &mut Suite) {
    let mut w = fx_prov("vs-s43");
    w.create("h1", "claim", &[], &["statement=h1"], &["wisp"]);
    let before = w.list(kind("claim"));
    let readable = w.show("h1").is_ok();
    su.emit(
        Check::unsupported(
            "S-43.a",
            "h1-hidden-before-promotion",
            LIB,
            json!({"h1_in_default": false, "h1_readable": true}),
            json!({"h1_in_default": has(&before, "h1"), "h1_readable": readable}),
        )
        .note("label-absence not expressible in ListArgs"),
    );
    let h1 = w.hex("h1");
    pim_app::dag::run_label_in(
        &LabelCommand::Rm(LabelRmArgs {
            id: h1,
            label: "wisp".into(),
            by: None,
        }),
        &mut w.cx,
    )
    .unwrap();
    let after = w.list(kind("claim"));
    let st = w.show("h1").unwrap()["effective_status"].clone();
    su.emit(Check::measure("S-43.b", "promoted", json!({"h1_listed": true, "status": "proposed"}),
        json!({"h1_listed": has(&after, "h1"), "status": st}))
        .note("promotion = removing the wisp label (declared domain/retention write); no assessment state implied"));
    su.emit(
        Check::unsupported(
            "S-43.c",
            "participation-vs-ephemerality",
            LIB,
            json!({"independent": true}),
            json!({"independent": null}),
        )
        .note("no ephemeral clause in shipped views to switch independently of the marker"),
    );
}

// ================================================================ F-15

pub fn s44(su: &mut Suite) {
    let mut w = fx_issue("vs-s44", Backend::Sqlite, "probe-r1");
    let r = w.ready_explain("ready");
    let ready = w.ready_set(&r);
    let blocked = w.blocked_map(&r);
    let rep =
        pim_app::with_store!(w.cx.opened(), s => readiness(&issue(), s.projection(), &ns("w")));
    su.emit(Check::measure(
        "S-44.a",
        "ready-set",
        json!({"ready": set(&["t1", "t2", "t5", "t7", "t9", "w1", "e1"])}),
        json!({"ready": ready.clone()}),
    ));
    su.emit(Check::measure("S-44.b", "blocked-with-ids",
        json!({"blocked": {"t4": [{"node": "t2", "edge": "d1", "type": "blocks"}], "t8": [{"node": "g1", "edge": "d3", "type": "blocks"}]}}),
        json!({"blocked": blocked})).note("edge label mapped from unique (from, to, type); shipped Blocker has no edge id"));
    let info = |l: &str| -> Value {
        let n = &rep.nodes[&w.nid(l)];
        json!({"status": n.status, "ready": n.ready, "blocked": n.blocked, "reason": null})
    };
    su.emit(
        Check::unsupported(
            "S-44.c",
            "ineligible-with-reason",
            LIB,
            json!({"t6": "status in_progress", "t3": "status closed", "g1": "kind excluded"}),
            json!({"t6": info("t6"), "t3": info("t3"), "g1": info("g1")}),
        )
        .note("NodeReadiness has no eligibility-reason field"),
    );
    let mut soft = BTreeSet::new();
    for n in rep.nodes.values() {
        for bl in &n.blockers {
            if bl.edge_type == "related" || bl.edge_type == "discovered-from" {
                soft.insert(w.edge_label(&n.id.to_hex(), &bl.node.to_hex(), &bl.edge_type));
            }
        }
    }
    su.emit(
        Check::measure(
            "S-44.d",
            "soft-edges-never-block",
            json!({"soft_blockers": []}),
            json!({"soft_blockers": soft}),
        )
        .control("NC-15-1", json!({"soft_blockers": ["r1"]})),
    );
    su.emit(
        Check::unsupported(
            "S-44.e",
            "frontier-excludes-containers",
            LIB,
            json!({"e1_in_frontier": false}),
            json!({"e1_in_frontier": has(&ready, "e1")}),
        )
        .note("POL-ISSUE-ELIG-1 not declared by issue@v1 and not expressible (needs kind != epic)"),
    );
    su.emit(Check::measure(
        "S-44.f",
        "satisfaction-vs-eligibility",
        json!({"t3_ready": false, "t5_ready": true}),
        json!({"t3_ready": has(&ready, "t3"), "t5_ready": has(&ready, "t5")}),
    ));
}

pub fn s45(su: &mut Suite) {
    let mut w = fx_issue("vs-s45", Backend::Sqlite, "probe-r1");
    let t1 = w.hex("t1");
    w.app("claim", &[("id", &t1)], Some("alice")).unwrap();
    let n = w.show("t1").unwrap();
    let r = w.ready_explain("ready");
    su.emit(Check::measure("S-45.a", "alice-claims", json!({"status": "in_progress", "assignee": "alice", "in_frontier": false}),
        json!({"status": n["effective_status"], "assignee": n["props"]["assignee"], "in_frontier": has(&w.ready_set(&r), "t1")})));
    let (j0, _) = w.fp();
    w.app("claim", &[("id", &t1)], Some("alice")).unwrap();
    let (j1, _) = w.fp();
    let n2 = w.show("t1").unwrap();
    su.emit(Check::measure("S-45.b", "alice-reclaims", json!({"state_unchanged": true, "journaled_entries": 2}),
        json!({"state_unchanged": strip_time(&n) == strip_time(&n2), "journaled_entries": j1.len - j0.len})));
    let before = w.fp();
    let e = w.app("claim", &[("id", &t1)], Some("bob")).unwrap_err();
    let after = w.fp();
    su.emit(Check::measure("S-45.c", "bob-refused", json!({"code": "conflict", "names_alice": true, "journal_equal": true, "projection_equal": true}),
        json!({"code": e.code(), "names_alice": e.to_string().contains("alice"), "journal_equal": before.0 == after.0, "projection_equal": before.1 == after.1})));
}

pub fn s46(su: &mut Suite) {
    let mut w = fx_issue("vs-s46", Backend::Sqlite, "probe-r1");
    let inprog = w.list(status("in_progress"));
    for l in inprog.clone() {
        w.update(&l, Some("open"), &["yf_attempts=1"], Some("resumer"))
            .unwrap();
    }
    let t6 = w.show("t6").unwrap();
    let r = w.ready_explain("ready");
    su.emit(Check::measure("S-46.a", "t6-resumed", json!({"status": "open", "in_frontier": true, "core_closed": false}),
        json!({"status": t6["effective_status"], "in_frontier": has(&w.ready_set(&r), "t6"), "core_closed": t6["status"] == "closed"})));
    su.emit(
        Check::measure(
            "S-46.b",
            "retry-metadata",
            json!({"yf_attempts": "1"}),
            json!({"yf_attempts": t6["props"]["yf_attempts"]}),
        )
        .note("update --set-str stores a string (isolation.md confounder)"),
    );
    su.emit(
        Check::measure(
            "S-46.c",
            "in-progress-view",
            json!({"in_progress": ["t6"]}),
            json!({"in_progress": inprog}),
        )
        .note("enumeration = shipped view node list --status in_progress"),
    );
}

pub fn s47(su: &mut Suite) {
    let mut w = fx_issue("vs-s47", Backend::Sqlite, "probe-r1");
    let t2 = w.hex("t2");
    w.app("close", &[("id", &t2)], None).unwrap();
    let r = w.ready_explain("ready");
    let def = w.list(default_task());
    let rec = w.list(kind("task"));
    su.emit(Check::measure("S-47.a", "close-t2", json!({"t4_in_frontier": true, "t2_in_default": false, "t2_in_record": true}),
        json!({"t4_in_frontier": has(&w.ready_set(&r), "t4"), "t2_in_default": has(&def, "t2"), "t2_in_record": has(&rec, "t2")})));
    w.edge_ok("d8", "t7", "t1", "blocks", &[]);
    let r = w.ready_explain("ready");
    su.emit(Check::measure("S-47.b", "loop-growth", json!({"t7_in_frontier": false, "t7_blockers": [{"node": "t1", "edge": "d8", "type": "blocks"}]}),
        json!({"t7_in_frontier": has(&w.ready_set(&r), "t7"), "t7_blockers": w.blocked_map(&r)["t7"]})));
}

// ================================================================ F-16

pub fn s48(su: &mut Suite) {
    let mut w = fx_combined("vs-s48", Backend::Sqlite);
    w.update("t2", Some("deferred"), &[], Some("planner"))
        .unwrap();
    w.use_ns("p");
    w.update("c1", Some("contested"), &[], Some("assessor"))
        .unwrap();
    w.use_ns("w");
    let work = w.list(default_task());
    let rec = w.list(kind("task"));
    let mut st = BTreeMap::new();
    for l in ["t6", "t3", "t2"] {
        st.insert(l, w.show(l).unwrap()["effective_status"].clone());
    }
    w.use_ns("g");
    let recall = w.app("recall", &[], None).unwrap();
    let rc = w.ids_of(&recall);
    let r2 = w.show("r2").unwrap()["effective_status"].clone();
    w.use_ns("p");
    let claims = w.list(kind("claim"));
    let c1 = w.show("c1").unwrap()["effective_status"].clone();
    let note = "no class mapping in shipped views: progress is answerable only as app status; visibility answered separately by a shipped view";
    su.emit(
        Check::unsupported(
            "S-48.a",
            "t6",
            LIB,
            json!({"progress": "in-progress", "default_visible": false}),
            json!({"progress": null, "status": st["t6"], "default_visible": has(&work, "t6")}),
        )
        .note(
            "hiding t6 by user choice needs a persisted agent-local view (not shipped); "
                .to_string()
                + note,
        ),
    );
    su.emit(
        Check::unsupported(
            "S-48.b",
            "r2",
            LIB,
            json!({"progress": "none", "default_visible": true}),
            json!({"progress": null, "status": r2, "default_visible": has(&rc, "r2")}),
        )
        .note(note),
    );
    su.emit(
        Check::unsupported(
            "S-48.c",
            "c1-contested",
            LIB,
            json!({"progress": "in-progress", "default_visible": true}),
            json!({"progress": null, "status": c1, "default_visible": has(&claims, "c1")}),
        )
        .note(note),
    );
    su.emit(Check::unsupported("S-48.d", "t3", LIB, json!({"progress": "done", "work_visible": false, "record_visible": true}),
        json!({"progress": null, "status": st["t3"], "work_visible": has(&work, "t3"), "record_visible": has(&rec, "t3")})).note(note));
    su.emit(
        Check::unsupported(
            "S-48.e",
            "t2-deferred",
            LIB,
            json!({"progress": "to-do", "default_visible": false}),
            json!({"progress": null, "status": st["t2"], "default_visible": has(&work, "t2")}),
        )
        .note(
            "POL-ISSUE-DEFAULT-2 not expressible (--open lists deferred t2); ".to_string() + note,
        ),
    );
    su.emit(Check::measure("S-48.f", "single-axis", json!({"single_axis_required": false, "active_required_to_mean_in_progress_for_r2": false}),
        json!({"single_axis_required": false, "active_required_to_mean_in_progress_for_r2": r2 != "active"}))
        .note("V-shipped answers status (progress) and view membership (visibility) through separate shipped interfaces; r2's 'active' is guidance status, not progress"));
}

pub fn s49(su: &mut Suite) {
    let mut w = fx_guide("vs-s49");
    su.emit(
        Check::unsupported(
            "S-49.a",
            "class-of-r1",
            LIB,
            json!({"class": "no-class (unmapped)"}),
            json!({"class": null}),
        )
        .note("no class concept in shipped views"),
    );
    let rec = w.app("recall", &[], None).unwrap();
    let r1 = w.show("r1").unwrap();
    su.emit(Check::measure("S-49.b", "no-forced-mapping", json!({"forced_mapping_required": false, "r1_in_recall": false, "r1_readable": true}),
        json!({"forced_mapping_required": false, "r1_in_recall": has(&w.ids_of(&rec), "r1"), "r1_readable": r1["tombstoned"] == false}))
        .note("V-shipped requires no class; r1 stays out of recall (status superseded) and readable"));
    let inc = w.edges_of("r1", true);
    su.emit(Check::measure(
        "S-49.c",
        "r1-addressable",
        json!({"status": "superseded", "incoming": ["s1"]}),
        json!({"status": r1["effective_status"], "incoming": inc}),
    ));
}

pub fn s50(su: &mut Suite) {
    let mut w = fx_prov("vs-s50");
    let sink = w.sink(false);
    w.update("c1", Some("accepted"), &[], Some("assessor"))
        .unwrap();
    w.create("ev3", "evidence", &[], &["summary=ev3"], &[]);
    w.edge_ok("rf3", "ev3", "c1", "refutes", &["confidence=0.9"]);
    w.update("c1", Some("contested"), &[], Some("assessor"))
        .unwrap();
    su.emit(
        Check::unsupported(
            "S-50.a",
            "boundary-trace",
            LIB,
            json!({"boundary_trace": ["in-progress->done", "done->in-progress"]}),
            json!({"boundary_trace": null}),
        )
        .note("no class concept"),
    );
    let reopens = w
        .ops("p")
        .iter()
        .filter(|i| matches!(i.op, Op::Reopen))
        .count();
    su.emit(
        Check::measure(
            "S-50.b",
            "ordinary-path",
            json!({"reopen_ops": 0, "effects": 0}),
            json!({"reopen_ops": reopens, "effects": sink.total()}),
        )
        .note(
            "re-assessment is an ordinary status Set; nothing reopened, no effect run or reversed",
        ),
    );
    let p = w.ready_explain("pending");
    su.emit(Check::measure("S-50.c", "pending-again", json!({"c1_pending": true}), json!({"c1_pending": has(&w.ready_set(&p), "c1") || w.blocked_map(&p).get("c1").is_some()}))
        .note("pending = ready or held (contested is actionable; held by open evidence)"));
}

pub fn s51(su: &mut Suite) {
    let mut w = fx_issue("vs-s51", Backend::Sqlite, "probe-r1");
    su.emit(
        Check::unsupported(
            "S-51.a",
            "independent-register",
            LIB,
            json!({"register_write_declared": true}),
            json!({"register_write_declared": false}),
        )
        .note("no class register in shipped views"),
    );
    su.emit(
        Check::unsupported(
            "S-51.b",
            "derived-class",
            LIB,
            json!({"unrepresentable_by_construction": true}),
            json!({"unrepresentable_by_construction": null}),
        )
        .note("no class concept"),
    );
    let t1 = w.show("t1").unwrap();
    let class_fields = t1["props"]
        .as_object()
        .unwrap()
        .keys()
        .filter(|k| k.contains("class") || k.contains("progress"))
        .count();
    su.emit(Check::measure("S-51.c", "authority", json!({"progress_registers": 1}),
        json!({"progress_registers": usize::from(t1["effective_status"].is_string()) + class_fields}))
        .detail(json!({"t1_effective_status": t1["effective_status"]}))
        .note("progress is answered only from app state; no second register exists"));
}

// ================================================================ F-17

pub fn s52(su: &mut Suite) {
    let mut w = fx_issue("vs-s52", Backend::Sqlite, "probe-r1");
    let r = w.ready_explain("ready");
    let def = w.list(default_task());
    su.emit(Check::measure("S-52.a", "before-resolution",
        json!({"t8_blockers": [{"node": "g1", "edge": "d3", "type": "blocks"}], "g1_in_frontier": false, "g1_in_default": false}),
        json!({"t8_blockers": w.blocked_map(&r)["t8"], "g1_in_frontier": has(&w.ready_set(&r), "g1"), "g1_in_default": has(&def, "g1")}))
        .note("default = --kind task --open: g1 hidden by the kind clause, not a gate predicate"));
    let gates = w.list(kind("gate"));
    let g1 = w.show("g1").unwrap();
    su.emit(Check::measure(
        "S-52.b",
        "gate-view",
        json!({"gates": ["g1"], "g1_labels": ["await:human"]}),
        json!({"gates": gates, "g1_labels": g1["labels"]}),
    ));
    for _ in 0..3 {
        w.ready_explain("ready");
    }
    let g1b = w.show("g1").unwrap();
    su.emit(Check::measure(
        "S-52.c",
        "no-auto-resolution",
        json!({"g1_status": "open", "resolved_by": null}),
        json!({"g1_status": g1b["effective_status"], "resolved_by": g1b.get("gate_resolved_by")}),
    ));
    let g1h = w.hex("g1");
    w.app(
        "resolve",
        &[("gate", &g1h), ("reason", "approved")],
        Some("approver"),
    )
    .expect("resolve g1");
    let r = w.ready_explain("ready");
    let g1c = w.show("g1").unwrap();
    su.emit(Check::measure("S-52.d", "after-resolution", json!({"t8_ready": true, "reason": "approved"}),
        json!({"t8_ready": has(&w.ready_set(&r), "t8"), "reason": g1c["props"]["gate_result:human"]["detail"]})));
}

pub fn s53(su: &mut Suite) {
    let mut w = fx_issue("vs-s53", Backend::Sqlite, "probe-r1");
    let t1 = w.hex("t1");
    w.app("close", &[("id", &t1), ("reason", "won't fix")], None)
        .unwrap();
    let t9 = w.hex("t9");
    w.node(NodeCommand::Rm(RmArgs {
        id: t9,
        yes: true,
        by: None,
    }))
    .unwrap();
    let rec = w.list(kind("task"));
    let n1 = w.show("t1").unwrap();
    su.emit(Check::measure("S-53.a", "close-with-reason", json!({"in_record": true, "close_reason": "won't fix", "tombstoned": false}),
        json!({"in_record": has(&rec, "t1"), "close_reason": n1["close_reason"], "tombstoned": n1["tombstoned"]})));
    // Confirmation finding PF-1: S-53's 'exclude t7' is scoped to candidates
    // with exclusion; V has none, and a persisted agent-local narrowing would
    // not be exclusion from default participation either - so this is
    // by-design, not a gap that shipping persisted local views would close.
    su.emit(Check::unsupported("S-53.b", "t7-hidden-while-open", BYD, json!({"t7_hidden_from_default_but_open": true}), json!({"t7_hidden_from_default_but_open": null}))
        .note("views-only has no per-object exclusion of an open record; an agent-local narrowing (not shipped) would be local configuration, not exclusion from default participation (confirmation finding PF-1)"));
    let all = w.list(ListArgs::default());
    let r = w.ready_explain("ready");
    su.emit(Check::measure(
        "S-53.c",
        "tombstone-t9",
        json!({"t9_in_listing": false, "t9_in_readiness": false}),
        json!({"t9_in_listing": has(&all, "t9"), "t9_in_readiness": has(&w.ready_set(&r), "t9")}),
    ));
    su.emit(Check::unsupported("S-53.d", "distinguishability", BYD,
        json!({"closed_viewhidden_tombstoned_distinguishable": true}), json!({"closed_viewhidden_tombstoned_distinguishable": false}))
        .note("closed vs tombstoned distinguishable; no excluded-but-open member exists in views-only (see S-53.b; confirmation finding PF-1)"));
}

pub fn s54(su: &mut Suite) {
    let mut w = fx_issue("vs-s54", Backend::Sqlite, "probe-r1");
    w.app_create("t12", "create", &[("title", "t12")], None);
    w.edge_ok("wf1", "t12", "e1", "waits-for", &[]);
    let sink = w.sink(false);
    let r0 = w.ready_explain("ready");
    for l in ["t6", "t7"] {
        let id = w.hex(l);
        w.app("close", &[("id", &id)], None).unwrap();
    }
    let e1 = w.show("e1").unwrap();
    let r1 = w.ready_explain("ready");
    su.emit(
        Check::measure(
            "S-54.a",
            "no-auto-close",
            json!({"e1_status": "open", "effects": {"close": 2, "gate_resolved": 0}}),
            json!({"e1_status": e1["effective_status"], "effects": sink.json()}),
        )
        .control(
            "NC-17-1",
            json!({"e1_status": "closed", "effects": {"close": 3, "gate_resolved": 0}}),
        ),
    );
    su.emit(Check::measure("S-54.b", "derived-indicator", json!({"t12_ready_before": false, "t12_ready_after": true}),
        json!({"t12_ready_before": has(&w.ready_set(&r0), "t12"), "t12_ready_after": has(&w.ready_set(&r1), "t12")}))
        .note("'all children terminal' surfaces only as a readiness fact (waits-for children role)"));
    let c0 = sink.total();
    w.rebuild();
    let e1r = w.show("e1").unwrap();
    su.emit(Check::measure(
        "S-54.c",
        "rebuild-no-e1-transition",
        json!({"e1_status": "open", "rebuild_effects": 0}),
        json!({"e1_status": e1r["effective_status"], "rebuild_effects": sink.total() - c0}),
    ));
    let e1h = w.hex("e1");
    let r = w.app("close", &[("id", &e1h)], None);
    su.emit(Check::measure(
        "S-54.d",
        "explicit-close",
        json!({"ok": true, "status": "closed"}),
        json!({"ok": r.is_ok(), "status": w.show("e1").unwrap()["effective_status"]}),
    ));
}

pub fn s55(su: &mut Suite) {
    let mut w = fx_issue("vs-s55", Backend::Sqlite, "probe-r1");
    let t4 = w.hex("t4");
    let r = w.app("close", &[("id", &t4)], None);
    let t4n = w.show("t4").unwrap();
    let d1 = w.hex("d1");
    let d1_kept = w
        .ops("w")
        .iter()
        .any(|i| matches!(&i.op, Op::EdgeAdd(e) if e.id.to_hex() == d1));
    su.emit(Check::measure(
        "S-55.a",
        "close-without-guard",
        json!({"ok": true, "status": "closed", "d1_history_retained": true}),
        json!({"ok": r.is_ok(), "status": t4n["effective_status"], "d1_history_retained": d1_kept}),
    ));
    su.emit(
        Check::unsupported(
            "S-55.b",
            "declared-guard",
            LIB,
            json!({"refused_by_declared_guard": true}),
            json!({"refused_by_declared_guard": false}),
        )
        .note("no ordering-guard declaration in AppSpec; views cannot add write guards"),
    );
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
