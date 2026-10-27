//! Candidate `V-rich` (layer `candidate-model`): the `model.rs` views-only
//! model evaluated over authoritative app state READ from real scratch pim
//! stores built through the shipped verb layer.
//!
//! Every view evaluation here is a pure function of a projection snapshot.
//! Domain writes a scenario relies on (deferral, closing, claiming,
//! promotion, gate resolution) are separately declared domain writes made
//! for domain reasons through shipped verbs, never by a view. View
//! DEFINITIONS that are persisted are explicit configuration: shared ones as
//! `view-def` config nodes in the generic namespace `vdefs` (one `def` prop
//! holding the JSON definition), agent-local ones as a JSON file in the
//! agent's scratch config dir (never in the journal). No view writes a
//! lifecycle/workflow field or any per-object field of a domain record.
//!
//! Readiness, satisfaction and blockers always come from the SHIPPED
//! `readiness_with`; V-rich adds only an explanation shape (labelled).
//! A green result here is a statement about the MODEL, not about shipped
//! pim (layer candidate-model).
//!
//! MIT, James Dixson.

use std::collections::{BTreeMap, BTreeSet};

use pim_app::dag::{EdgeCommand, EdgeRmArgs, LabelCommand, LabelRmArgs};
use pim_app::node::{CloseArgs, NodeCommand, ReopenArgs, RmArgs};
use pim_core::appspec::readiness::{gate_resolved, readiness_with};
use pim_core::{AppSpec, Iota, Journal, Mutation, NodeId, Op, Projection, Props};
use pim_plan008_probes::{Check, Suite, canonical, projection_fp, store_fp, strip_time};
use pim_sqlite::SqliteJournal;
use serde_json::{Value, json};

use crate::fixture::*;
use crate::model::*;

const LIB: &str = "library-limitation";
const BYD: &str = "by-design (per-object override/participation is excluded from views-only; not a library limitation)";
const BYD_CLASS: &str = "by-design (views-only keeps no independently mutable class register; class is a derived view column)";
const NOTV: &str = "not-a-view-capability (V adds no event/state semantics; the shipped event surface is the library's)";
const TECH: &str = "probe-technique: as-of = Journal::replay lamport prefix folded by the library Materializer; model names its interpretation";

// ================================================================ harness for the model

/// A store plus the AppSpec bound to each namespace (for the model).
pub struct R {
    pub w: W,
    pub specs: Vec<(&'static str, AppSpec)>,
}

impl R {
    fn new(w: W, specs: Vec<(&'static str, AppSpec)>) -> R {
        R { w, specs }
    }
    pub fn st(&mut self) -> St {
        let p = self.w.proj();
        St::read(&p, &self.specs, Interp::Effective)
    }
    pub fn st_of(&self, p: &Projection, interp: Interp) -> St {
        St::read(p, &self.specs, interp)
    }
    /// Evaluate `def` (resolving shared overrides is the caller's job).
    pub fn view(&mut self, def: &Value) -> ViewOut {
        let st = self.st();
        eval(&st, def)
    }
    pub fn vn(&mut self, def: &Value) -> Vec<String> {
        let v = self.view(def);
        self.w.l.names(&v.nodes)
    }
    pub fn ve(&mut self, def: &Value) -> Vec<String> {
        let v = self.view(def);
        self.w.l.names(&v.edges)
    }
    pub fn diags(&self, v: &ViewOut) -> Vec<Value> {
        render_diags(&self.w, v.diags.iter())
    }
    /// Rendered readiness explanation for `space` (spec from `specs`).
    pub fn explain(&mut self, space: &str, view: Option<&Value>) -> Value {
        let p = self.w.proj();
        let st = St::read(&p, &self.specs, Interp::Effective);
        let spec = self
            .specs
            .iter()
            .find(|(n, _)| *n == space)
            .map(|(_, s)| s.clone())
            .expect("bound spec");
        let vo = view.map(|d| eval(&st, d));
        let x = explain(&st, &spec, &p, space, vo.as_ref());
        render_explain(&self.w, &x)
    }
}

pub fn render_diags<'a>(w: &W, it: impl Iterator<Item = &'a String>) -> Vec<Value> {
    let mut out: Vec<Value> = it
        .map(|s| {
            let mut d: Value = serde_json::from_str(s).unwrap();
            if let Some(n) = d.get("node").and_then(Value::as_str) {
                d["node"] = json!(w.l.name(n));
            }
            d
        })
        .collect();
    out.sort_by_key(canonical);
    out
}

pub fn render_explain(w: &W, x: &Value) -> Value {
    let ready: BTreeSet<String> = x["ready"]
        .as_array()
        .unwrap()
        .iter()
        .map(|h| w.l.name(h.as_str().unwrap()))
        .collect();
    let mut blocked = BTreeMap::new();
    for (k, bs) in x["blocked"].as_object().unwrap() {
        let mut arr: Vec<Value> = bs
            .as_array()
            .unwrap()
            .iter()
            .map(|s| {
                let b: Value = serde_json::from_str(s.as_str().unwrap()).unwrap();
                let node = w.l.name(b["node"].as_str().unwrap());
                let edges: Vec<String> = w.l.names(
                    b["edges"]
                        .as_array()
                        .unwrap()
                        .iter()
                        .map(|e| e.as_str().unwrap().to_string()),
                );
                json!({
                    "node": node,
                    "edge": if edges.len() == 1 { json!(edges[0]) } else { json!(edges) },
                    "type": b["type"],
                    "role": b["role"],
                    "reason": b["reason"].as_str().unwrap().replace("{node}", &node),
                    "hidden_in_view": b["hidden_in_view"],
                })
            })
            .collect();
        arr.sort_by_key(canonical);
        blocked.insert(w.l.name(k), json!(arr));
    }
    let inel: BTreeMap<String, Value> = x["ineligible"]
        .as_object()
        .unwrap()
        .iter()
        .map(|(k, v)| (w.l.name(k), v.clone()))
        .collect();
    let diags: Vec<String> = x["diagnostics"]
        .as_array()
        .unwrap()
        .iter()
        .map(|s| s.as_str().unwrap().to_string())
        .collect();
    json!({
        "interpretation": x["interpretation"],
        "ready": ready,
        "blocked": blocked,
        "ineligible": inel,
        "diagnostics": render_diags(w, diags.iter()),
    })
}

/// Blockers of `n` without the `hidden_in_view` flag (view-independent part).
fn blockers_plain(x: &Value, n: &str) -> Value {
    match x["blocked"].get(n) {
        None => json!([]),
        Some(a) => json!(a
            .as_array()
            .unwrap()
            .iter()
            .map(|b| json!({"node": b["node"], "edge": b["edge"], "type": b["type"], "reason": b["reason"]}))
            .collect::<Vec<_>>()),
    }
}

fn ready_has(x: &Value, n: &str) -> bool {
    x["ready"].as_array().unwrap().iter().any(|v| v == n)
}

/// The shared definition of view `name` stored as a `view-def` config node
/// in namespace `vdefs`, if any (else the app-declared default applies).
pub fn shared_def(st: &St, name: &str) -> Option<Value> {
    st.nodes
        .values()
        .find(|n| {
            n.ns == VDEFS
                && n.kind == "view-def"
                && n.props.get("name").and_then(Value::as_str) == Some(name)
        })
        .map(|n| serde_json::from_str(n.props["def"].as_str().unwrap()).unwrap())
}

fn spec_w() -> Vec<(&'static str, AppSpec)> {
    vec![("w", issue())]
}
fn spec_all() -> Vec<(&'static str, AppSpec)> {
    vec![("w", issue()), ("g", guidance()), ("p", provenance())]
}

fn ri(label: &str) -> R {
    R::new(fx_issue(label, Backend::Sqlite, "probe-r1"), spec_w())
}

fn claim_view(inc_eph: bool) -> Value {
    let mut cl = vec![json!({"kind": "claim"})];
    if !inc_eph {
        cl.push(json!({"not": {"label": "wisp"}}));
    }
    json!({"name": "claims", "scope": ["p"], "nodes": {"and": cl}, "edges": {"all": true}})
}

/// Agent-local view definition file (never journaled).
fn write_local(w: &W, agent: &str, def: &Value) -> std::path::PathBuf {
    let p = w.dir.join(format!("{agent}.local-views.json"));
    std::fs::write(&p, canonical(def)).unwrap();
    p
}
fn read_local(p: &std::path::Path) -> Value {
    serde_json::from_str(&std::fs::read_to_string(p).unwrap()).unwrap()
}

fn unsupported_all(su: &mut Suite, scenario: &str, case: &str, kind: &'static str, why: &str) {
    for a in su.oracle().assertions(scenario) {
        su.emit(
            Check::unsupported(
                &a,
                case,
                kind,
                json!({"expressible": true}),
                json!({"expressible": false}),
            )
            .note(why.to_string()),
        );
    }
}

/// Domain-node state (strip_time) keyed by label, for "no per-object write"
/// checks.
fn domain_state(r: &mut R) -> BTreeMap<String, Value> {
    let p = r.w.proj();
    p.nodes()
        .filter(|n| n.ns.as_str() != VDEFS)
        .map(|n| {
            (
                r.w.l.name(&n.id.to_hex()),
                strip_time(&serde_json::to_value(n).unwrap()),
            )
        })
        .collect()
}

// ================================================================ F-01

pub fn s01(su: &mut Suite) {
    let mut r = ri("vr-s01");
    let (j0, _) = r.w.fp();
    let work = r.vn(&pol_default1("w", Some("task"), false, false, false));
    let rec = r.vn(&pol_record("w", Some("task"), false));
    let st = r.st();
    let t3 = st.nodes[&r.w.hex("t3")].clone();
    let why_work = why(
        &st,
        &pol_default1("w", Some("task"), false, false, false),
        &t3.id,
    );
    let (j1, _) = r.w.fp();
    su.emit(
        Check::measure(
            "S-01.a",
            "work-view",
            json!({"listing": set(&["t1", "t2", "t4", "t5", "t6", "t7", "t8", "t9"])}),
            json!({"listing": work}),
        )
        .detail(json!({"view": pol_default1("w", Some("task"), false, false, false)})),
    );
    su.emit(
        Check::measure(
            "S-01.b",
            "record-view",
            json!({"listing": set(&["t1", "t2", "t3", "t4", "t5", "t6", "t7", "t8", "t9"])}),
            json!({"listing": rec}),
        )
        .control(
            "NC-01-1",
            json!({"listing": set(&["t1", "t2", "t4", "t5", "t6", "t7", "t8", "t9"])}),
        ),
    );
    su.emit(Check::measure(
        "S-01.c",
        "point-read-t3",
        json!({"found": true, "status": "closed", "close_reason": "postmortem: root cause X"}),
        json!({"found": true, "status": t3.status, "close_reason": t3.close_reason}),
    ));
    su.emit(Check::measure(
        "S-01.d",
        "t3-hidden-by-view-policy-only",
        json!({"tombstoned": false, "in_record_view": true, "work_view_reason": {"member": false, "source": "view-default:work", "failed_clause": {"not": {"status": "closed"}}}}),
        json!({"tombstoned": st.tombstoned.contains(&t3.id), "in_record_view": has(&rec, "t3"), "work_view_reason": why_work}),
    ).note("absence from the work view is explained as a view clause over domain completion, never as exclusion/removal"));
    su.emit(Check::measure(
        "S-01.e",
        "journal-after-reads",
        json!({"len_unchanged": true, "hash_unchanged": true}),
        json!({"len_unchanged": j0.len == j1.len, "hash_unchanged": j0.hash == j1.hash}),
    ));
}

pub fn s02(su: &mut Suite) {
    let mut r = R::new(fx_guide("vr-s02"), vec![("g", guidance())]);
    let all = r.vn(&recall("g", None));
    let repo = r.vn(&recall("g", Some("repo")));
    su.emit(
        Check::measure(
            "S-02.a",
            "recall-view",
            json!({"recall": set(&["r2", "gd1"])}),
            json!({"recall": all}),
        )
        .control("NC-01-2", json!({"recall": set(&["r1", "r2", "gd1"])})),
    );
    su.emit(Check::measure(
        "S-02.b",
        "recall-scope-repo",
        json!({"recall": set(&["r2", "gd1"])}),
        json!({"recall": repo}),
    ));
    let st = r.st();
    let r1 = &st.nodes[&r.w.hex("r1")];
    su.emit(Check::measure(
        "S-02.c",
        "point-read-r1",
        json!({"found": true, "status": "superseded", "core_closed": false, "tombstoned": false}),
        json!({"found": true, "status": r1.status, "core_closed": r1.core_closed, "tombstoned": st.tombstoned.contains(&r1.id)}),
    ));
    let inc = r.ve(&json!({"name": "into-r1", "scope": ["g"], "nodes": {"all": true}, "edges": {"to": {"id_in": [r.w.hex("r1")]}}}));
    su.emit(
        Check::measure(
            "S-02.d",
            "edges-into-r1",
            json!({"incoming": ["s1"]}),
            json!({"incoming": inc}),
        )
        .note("edge view with an endpoint predicate"),
    );
    let (j0, _) = r.w.fp();
    let mut always = true;
    for _ in 0..5 {
        always &= has(&r.vn(&recall("g", None)), "r2");
    }
    let (j1, _) = r.w.fp();
    su.emit(Check::measure(
        "S-02.e",
        "r2-recalled-indefinitely",
        json!({"r2_in_recall_every_read": true, "journal_unchanged": true}),
        json!({"r2_in_recall_every_read": always, "journal_unchanged": j0 == j1}),
    ));
}

pub fn s03(su: &mut Suite) {
    let mut r = R::new(fx_prov("vr-s03"), vec![("p", provenance())]);
    r.w.update("c1", Some("accepted"), &[], Some("assessor"))
        .unwrap();
    let x = r.explain("p", None);
    let c2_held = x["blocked"]
        .get("c2")
        .and_then(Value::as_array)
        .is_some_and(|a| a.iter().any(|b| b["node"] == "c1"));
    su.emit(
        Check::measure(
            "S-03.a",
            "pending-after-acceptance",
            json!({"c1_pending": false, "c2_held_by_c1": false}),
            json!({"c1_pending": ready_has(&x, "c1"), "c2_held_by_c1": c2_held}),
        )
        .detail(json!({"c1_ineligible": x["ineligible"].get("c1")})),
    );
    let acc = r.vn(&json!({"name": "claims-of-record", "scope": ["p"], "nodes": {"and": [{"kind": "claim"}, {"status_in": ["accepted"]}]}}));
    su.emit(Check::measure(
        "S-03.b",
        "claims-of-record-view",
        json!({"listing": ["c1"]}),
        json!({"listing": acc}),
    ));
    let all = r.vn(&claim_view(true));
    su.emit(Check::measure(
        "S-03.c",
        "all-claims-view",
        json!({"listing": set(&["c1", "c2"])}),
        json!({"listing": all}),
    ));
    let st = r.st();
    let w = why(&st, &claim_view(true), &r.w.hex("c1"));
    su.emit(Check::measure(
        "S-03.d",
        "c1-not-excluded",
        json!({"member": true, "tombstoned": false}),
        json!({"member": w["member"], "tombstoned": st.tombstoned.contains(&r.w.hex("c1"))}),
    ));
}

// ================================================================ F-02

pub fn s04(su: &mut Suite) {
    let mut r = ri("vr-s04");
    // Declared DOMAIN write (domain deferral) made for domain reasons, before
    // any selection. Not a hide operation.
    r.w.update("t2", Some("deferred"), &[], Some("planner"))
        .unwrap();
    let defer_iota = r.w.ops("w").pop().unwrap();
    let sink = r.w.sink(false);
    let (j0, p0) = r.w.fp();
    let pol2 = pol_default2("w", Some("task"));
    let work = r.vn(&pol2);
    let x = r.explain("w", Some(&pol2));
    let st = r.st();
    let t2 = st.nodes[&r.w.hex("t2")].clone();
    let (j1, p1) = r.w.fp();
    su.emit(
        Check::measure(
            "S-04.a",
            "pol2-view-hides-t2",
            json!({"t2_listed": false, "t6_listed": true}),
            json!({"t2_listed": has(&work, "t2"), "t6_listed": has(&work, "t6")}),
        )
        .detail(json!({"view": pol2, "listing": work})),
    );
    su.emit(
        Check::measure(
            "S-04.b",
            "readiness-of-t4-explained",
            json!({"t4_ready": false, "t4_blockers": [{"node": "t2", "edge": "d1", "type": "blocks", "role": "dependency", "reason": "unsatisfied - t2 not in done statuses", "hidden_in_view": true}]}),
            json!({"t4_ready": ready_has(&x, "t4"), "t4_blockers": x["blocked"]["t4"]}),
        )
        .detail(json!({"interpretation": x["interpretation"]}))
        .note("ready/blocked/blockers from the shipped readiness_with; edge id, reason text and hidden_in_view are the V-rich explanation shape (model)")
        .control("NC-02-1", json!({"t4_ready": true, "t4_blockers": []})),
    );
    let t2_blocks = x["blocked"]["t4"]
        .as_array()
        .is_some_and(|a| a.iter().any(|b| b["node"] == "t2"));
    su.emit(Check::measure("S-04.c", "t2-unsatisfied", json!({"t2_satisfied": false, "t2_visible": false}),
        json!({"t2_satisfied": !t2_blocks, "t2_visible": has(&work, "t2")}))
        .note("satisfaction is the library's (inferred from blocker presence); absence from the view changes nothing"));
    su.emit(Check::measure(
        "S-04.d",
        "point-read-t2",
        json!({"found": true, "tombstoned": false, "status": "deferred"}),
        json!({"found": true, "tombstoned": st.tombstoned.contains(&t2.id), "status": t2.status}),
    ));
    su.emit(
        Check::measure(
            "S-04.e",
            "selection-adds-no-entries",
            json!({"selection_entries": 0, "projection_unchanged": true, "effects": 0, "domain_write": {"op": "set", "field": "status", "to": "deferred", "by": "planner"}}),
            json!({"selection_entries": j1.len as i64 - j0.len as i64, "projection_unchanged": p0 == p1, "effects": sink.total(),
                   "domain_write": match &defer_iota.op { Op::Set { field, value } => json!({"op": "set", "field": field, "to": value, "by": defer_iota.by.as_ref().map(|a| a.as_str())}), o => json!(op_tag(o)) }}),
        )
        .note("the only write is the separately declared domain deferral (before selection); the view choice writes nothing"),
    );
}

pub fn s05(su: &mut Suite) {
    let mut r = ri("vr-s05");
    let t2 = r.w.hex("t2");
    r.w.node(NodeCommand::Rm(RmArgs {
        id: t2.clone(),
        yes: true,
        by: None,
    }))
    .unwrap();
    let x = r.explain("w", None);
    let st = r.st();
    su.emit(Check::measure("S-05.a", "tombstone-releases", json!({"t4_ready": true, "t2_in_any_view": false}),
        json!({"t4_ready": ready_has(&x, "t4"), "t2_in_any_view": eval(&st, &pol_record("w", None, true)).nodes.contains(&t2)}))
        .note("existence-removal property of the library (Tombstone satisfies dependents), not a selection outcome"));
    let mut v = ri("vr-s05-view");
    v.w.update("t2", Some("deferred"), &[], Some("planner"))
        .unwrap();
    let (j0, _) = v.w.fp();
    let pol2 = pol_default2("w", None);
    let hidden = !has(&v.vn(&pol2), "t2");
    let x = v.explain("w", Some(&pol2));
    let st = v.st();
    let (j1, _) = v.w.fp();
    su.emit(Check::measure("S-05.b", "view-exclusion-of-t2",
        json!({"t2_hidden": true, "t2_tombstoned": false, "t4_blockers": [{"node": "t2", "edge": "d1", "type": "blocks", "reason": "unsatisfied - t2 not in done statuses"}]}),
        json!({"t2_hidden": hidden, "t2_tombstoned": st.tombstoned.contains(&v.w.hex("t2")), "t4_blockers": blockers_plain(&x, "t4")}))
        .note("relies on a prior domain deferral (t2 -> deferred by planner, before the fingerprint window): S-05's operation is 'every candidate: its exclusion operation on t2' and S-04's frozen representation_freedom defines V's exclusion mechanism as domain deferral plus a view (POL-ISSUE-DEFAULT-2); the view selection itself writes nothing (S-05.c) (confirmation finding PF-2)"));
    let tomb =
        v.w.all_ops()
            .iter()
            .filter(|i| matches!(i.op, Op::Tombstone))
            .count();
    su.emit(Check::measure(
        "S-05.c",
        "no-tombstone-for-selection",
        json!({"selection_entries": 0, "tombstone_ops": 0}),
        json!({"selection_entries": j1.len - j0.len, "tombstone_ops": tomb}),
    ));
}

pub fn s06(su: &mut Suite) {
    let mut r = R::new(fx_prov("vr-s06"), vec![("p", provenance())]);
    let x = r.explain("p", Some(&claim_view(false)));
    let strip = |v: &Value| -> Value {
        json!(v.as_array().map(|a| a.iter().map(|b| json!({"node": b["node"], "edge": b["edge"], "type": b["type"], "role": b["role"]})).collect::<Vec<_>>()))
    };
    su.emit(Check::measure("S-06.a", "pending-c1",
        // Set semantics (R-36): compared in canonical order.
        json!({"c1_blockers": [{"node": "ev2", "edge": "rf1", "type": "refutes", "role": "blocker"}, {"node": "ev1", "edge": "sp1", "type": "supports", "role": "blocker"}]}),
        json!({"c1_blockers": strip(&x["blocked"]["c1"])}))
        .detail(json!({"full": x["blocked"]["c1"]})));
    su.emit(Check::measure("S-06.b", "pending-c2",
        json!({"c2_blockers": [{"node": "c1", "edge": "df1", "type": "derived-from", "role": "dependency"}]}),
        json!({"c2_blockers": strip(&x["blocked"]["c2"])})));
    let claims = r.vn(&claim_view(false));
    let hidden_flags: Vec<Value> = x["blocked"]["c1"]
        .as_array()
        .unwrap()
        .iter()
        .map(|b| b["hidden_in_view"].clone())
        .collect();
    su.emit(Check::measure("S-06.c", "claim-view",
        json!({"listing": set(&["c1", "c2"]), "c1_still_held": true, "hidden_blockers_flagged": [true, true]}),
        json!({"listing": claims, "c1_still_held": x["blocked"].get("c1").is_some(), "hidden_blockers_flagged": hidden_flags})));
    let st = r.st();
    let mut conf = BTreeMap::new();
    for e in st.edges.values() {
        if let Some(c) = e.props.get("confidence") {
            conf.insert(r.w.l.name(&e.id), c.clone());
        }
    }
    su.emit(Check::measure(
        "S-06.d",
        "edge-props",
        json!({"sp1": 0.8, "rf1": 0.6}),
        json!(conf),
    ));
}

// ================================================================ F-03

pub fn s07(su: &mut Suite) {
    let mut r = ri("vr-s07");
    let pe = r.ve(&planning("w"));
    let te = r.ve(&trail("w"));
    su.emit(Check::measure("S-07.a", "planning-graph-edge-view", json!({"edges": set(&["d1", "d2", "c1", "c2", "d3"])}), json!({"edges": pe}))
        .detail(json!({"view": planning("w")})).note("edge predicate 'blocking' = edge types the bound spec declares blocking (PROPOSED predicate)"));
    su.emit(Check::measure(
        "S-07.b",
        "provenance-trail-edge-view",
        json!({"edges": ["x1"]}),
        json!({"edges": te}),
    ));
    let pn = r.vn(&planning("w"));
    let tn = r.vn(&trail("w"));
    let ok = |v: &Vec<String>, n: &str| has(v, n);
    su.emit(
        Check::measure("S-07.c", "node-view-under-edge-views",
            json!({"t1": true, "t2": true, "t9": true}),
            json!({"t1": ok(&pn, "t1") && ok(&tn, "t1"), "t2": ok(&pn, "t2") && ok(&tn, "t2"), "t9": ok(&pn, "t9") && ok(&tn, "t9")}))
        .note("edge selection is independent of node selection")
        .control("NC-03-2", json!({"t1": true, "t2": true, "t9": false})),
    );
    let none = r.explain("w", None);
    let xp = r.explain("w", Some(&planning("w")));
    let xt = r.explain("w", Some(&trail("w")));
    su.emit(Check::measure("S-07.d", "readiness-under-edge-views",
        json!({"planning_equals_no_view": true, "trail_equals_no_view": true}),
        json!({"planning_equals_no_view": xp == none, "trail_equals_no_view": xt == none}))
        .note("holds by construction (views never feed readiness); the check guards the explanation's view filter"));
}

pub fn s08(su: &mut Suite) {
    let mut r = ri("vr-s08");
    let hide_d1 = json!({"name": "no-deps", "scope": ["w"], "nodes": {"all": true}, "edges": {"not": {"type": "blocks"}}});
    let (j0, _) = r.w.fp();
    let edges = r.ve(&hide_d1);
    let x = r.explain("w", Some(&hide_d1));
    let (j1, _) = r.w.fp();
    su.emit(
        Check::measure("S-08.a", "t4-while-d1-hidden",
            json!({"d1_in_view": false, "t4_ready": false, "t4_blockers": [{"node": "t2", "edge": "d1", "type": "blocks", "reason": "unsatisfied - t2 not in done statuses"}]}),
            json!({"d1_in_view": has(&edges, "d1"), "t4_ready": ready_has(&x, "t4"), "t4_blockers": blockers_plain(&x, "t4")}))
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
    let x2 = r.explain("w", None);
    su.emit(Check::measure("S-08.b", "release-is-named-op",
        json!({"view_choice_entries": 0, "release_op": "edge_remove", "actor": "alice", "t4_ready_after": true}),
        json!({"view_choice_entries": j1.len - j0.len, "release_op": op_tag(&last.op), "actor": last.by.as_ref().map(|a| a.as_str()), "t4_ready_after": ready_has(&x2, "t4")}))
        .note("V-rich proposes no operational edge participation: the only release is the named, journaled EdgeRemove"));
    let hist: Vec<Value> =
        r.w.ops("w")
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
    su.emit(Check::measure("S-08.c", "d1-history", json!({"history": [{"op": "edge_add", "by": "probe"}, {"op": "edge_remove", "by": "alice"}]}), json!({"history": hist})).note(TECH));
}

pub fn s09(su: &mut Suite) {
    let (w, outcomes) = fx_onto("vr-s09");
    let mut r = R::new(w, vec![]);
    su.emit(Check::measure(
        "S-09.a",
        "ontology-2-cycle-accepted",
        json!({"o2": true, "o3": true}),
        json!({"o2": outcomes[1]["accepted"], "o3": outcomes[2]["accepted"]}),
    ));
    let dog = r.w.hex("dog");
    let out = r.ve(&json!({"name": "out-of-dog", "scope": ["o"], "nodes": {"all": true}, "edges": {"from": {"id_in": [dog]}}}));
    let inc = r.ve(&json!({"name": "into-dog", "scope": ["o"], "nodes": {"all": true}, "edges": {"to": {"id_in": [dog]}}}));
    su.emit(Check::measure(
        "S-09.b",
        "edges-of-dog",
        json!({"outgoing": set(&["o1", "o3"]), "incoming": ["o2"]}),
        json!({"outgoing": out, "incoming": inc}),
    ));
    let onto = json!({"name": "ontology", "scope": ["o"], "nodes": {"all": true}, "edges": {"not": {"type": "equivalentTo"}}});
    su.emit(Check::measure("S-09.c", "ontology-view-hiding-equivalentTo",
        json!({"edges": set(&["o1", "o4", "o5"]), "concepts": set(&["dog", "canine", "mammal", "organ"])}),
        json!({"edges": r.ve(&onto), "concepts": r.vn(&onto)})));
    let v = r.view(&onto);
    let diags = r.diags(&v);
    su.emit(Check::measure("S-09.d", "scheduling-cycle-report",
        json!({"readiness": "not-applicable (unbound)", "ontology_cycle_reported_invalid": false}),
        json!({"readiness": if r.specs.is_empty() { "not-applicable (unbound)" } else { "applicable" }, "ontology_cycle_reported_invalid": outcomes.iter().any(|o| o["accepted"] == false)}))
        .detail(json!({"view_diagnostics": diags})));
}

// ================================================================ F-04

pub fn s10(su: &mut Suite) {
    let mut r = ri("vr-s10");
    let sink = r.w.sink(false);
    let (j0, _) = r.w.fp();
    let t1 = r.w.hex("t1");
    r.w.app("close", &[("id", &t1), ("reason", "done")], None)
        .unwrap();
    let (j1, _) = r.w.fp();
    let work = r.vn(&pol_default1("w", None, false, false, false));
    let rec = r.vn(&pol_record("w", None, false));
    let st = r.st();
    su.emit(Check::measure("S-10.a", "coupled-close-applied",
        json!({"t1_status": "closed", "in_work_view": false, "in_record_view": true}),
        json!({"t1_status": st.nodes[&t1].status, "in_work_view": has(&work, "t1"), "in_record_view": has(&rec, "t1")}))
        .note("visibility derived from state: coupling inherent, no second write"));
    let new_ops: Vec<String> =
        r.w.ops("w")
            .iter()
            .rev()
            .take(j1.len - j0.len)
            .map(|i| op_tag(&i.op))
            .collect();
    su.emit(Check::measure(
        "S-10.b",
        "close-journal-growth",
        json!({"entries_added": 1, "ops": ["close"]}),
        json!({"entries_added": j1.len - j0.len, "ops": new_ops}),
    ));
    let before = r.w.fp();
    let v0 = (
        r.vn(&pol_default1("w", None, false, false, false)),
        r.explain("w", None),
    );
    let e = r.w.update("t7", Some("bogus"), &[], None).unwrap_err();
    let after = r.w.fp();
    let v1 = (
        r.vn(&pol_default1("w", None, false, false, false)),
        r.explain("w", None),
    );
    su.emit(Check::measure(
        "S-10.c",
        "invalid-op-refused",
        json!({"refused": true, "error": {"code": "appspec_violation", "rule": "unknown_status"}}),
        json!({"refused": true, "error": err_json(&e)}),
    ));
    su.emit(Check::measure("S-10.d", "refusal-invariance",
        json!({"journal_len_delta": 0, "journal_hash_equal": true, "projection_equal": true, "default_view_equal": true, "readiness_equal": true, "effects": 1}),
        json!({"journal_len_delta": after.0.len as i64 - before.0.len as i64, "journal_hash_equal": after.0.hash == before.0.hash, "projection_equal": after.1 == before.1, "default_view_equal": v0.0 == v1.0, "readiness_equal": v0.1 == v1.1, "effects": sink.total()}))
        .note("effects=1 is the Close of t1 in (a)")
        .control("NC-04-1", json!({"journal_len_delta": 1, "journal_hash_equal": true, "projection_equal": true, "default_view_equal": true, "readiness_equal": true, "effects": 1})));
}

pub fn s11(su: &mut Suite) {
    let mut r = ri("vr-s11");
    let sink = r.w.sink(false);
    let before = r.w.fp();
    let v0 = r.vn(&pol_record("w", None, true));
    let n = ns("w");
    let create = Mutation::create("task", props(json!({"title": "t10"})));
    let t10 = pim_app::with_store!(r.w.cx.opened(), s => s.predict_create_ids(&n, std::slice::from_ref(&create))).unwrap()[0];
    let missing = NodeId::from_bytes([7; 32]);
    let t2 = r.w.nid("t2");
    let res = r.w.apply(
        "w",
        vec![
            create,
            Mutation::edge_add(t10, t2, "blocks", Props::new()),
            Mutation::edge_add(t10, missing, "blocks", Props::new()),
        ],
    );
    let after = r.w.fp();
    let st = r.st();
    let v1 = r.vn(&pol_record("w", None, true));
    su.emit(Check::measure(
        "S-11.a",
        "batch-refused",
        json!({"refused": true, "code": "not_found"}),
        json!({"refused": res.is_err(), "code": res.as_ref().err().map(|e| e.code())}),
    ));
    su.emit(Check::measure("S-11.b", "no-t10-in-views", json!({"t10_in_state": false, "record_view_equal": true}),
        json!({"t10_in_state": st.nodes.contains_key(&t10.to_hex()), "record_view_equal": v0 == v1})));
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

/// S-12.c's not-run reason (parent review PR-1).
const S12C_NOT_RUN: &str = "by-design: precondition not performable - operations (a)/(b) 'exclude t2' are not expressible in V-rich without per-object state, so readiness of t4 'in (a) and (b)' is not observed here. Readiness independence of a hidden unfinished blocker is measured where the frozen oracle grants a hiding mechanism (S-04.b); R-12's content is measured by S-04/S-07/S-08/S-09/S-44";

/// S-12 (parent review PR-1). The FROZEN scenario uses unmodified
/// FX-ISSUE-A (no deferral delta) and its representation_freedom says
/// "without per-object writes". On that fixture t2 is open and visible
/// under every declared default view; V-rich has no operation that
/// excludes exactly t2: a per-object hide state is excluded from V, a
/// shared view enumerating t2's id would be per-object participation in
/// disguise (AD-2, brief rule 4), an agent-local `id_in` narrowing is not
/// exclusion from DEFAULT participation, and a domain deferral is not
/// granted by S-12. Hence S-12.a/b are `unsupported` (by-design) and S-12.c
/// is `not-run` (its precondition cannot be performed).
///
/// The earlier deferred-state experiment is kept as SUPPLEMENTAL evidence
/// (`-supp-deferred` result ids, notes prefixed `supplemental:`): it shows
/// edge-view coupling on already-deferred state and is NOT evidence for the
/// frozen S-12 assertions; the validator never counts it toward coverage,
/// measurements or frozen-outcome citations.
pub fn s12(su: &mut Suite) {
    // ---- frozen S-12 on unmodified FX-ISSUE-A: observe, do not write.
    let mut f = ri("vr-s12-frozen");
    let (f0, fp0) = f.w.fp();
    let d1v = f.vn(&pol_default1("w", None, false, false, false));
    let d2v = f.vn(&pol_default2("w", None));
    let t2_status = f.st().nodes[&f.w.hex("t2")].status.clone();
    let (f1, fp1) = f.w.fp();
    let frozen_detail = json!({
        "fixture": "FX-ISSUE-A unmodified (no deferral delta)",
        "t2_status": t2_status,
        "t2_in_POL-ISSUE-DEFAULT-1": has(&d1v, "t2"),
        "t2_in_POL-ISSUE-DEFAULT-2": has(&d2v, "t2"),
        "journal_unchanged": f0 == f1,
        "projection_unchanged": fp0 == fp1,
        "rejected_encodings": [
            "per-object hide state (excluded from views-only)",
            "shared view enumerating t2's id (per-object participation in disguise; AD-2)",
            "agent-local id_in narrowing (not exclusion from default participation)",
            "domain deferral of t2 (a domain write S-12 does not grant)"
        ],
    });
    su.emit(
        Check::unsupported("S-12.a", "exclude-t2-uncoupled", BYD,
            json!({"exclude_t2_expressible": true}), json!({"exclude_t2_expressible": false}))
            .detail(frozen_detail.clone())
            .note("V has no per-object exclusion: on unmodified FX-ISSUE-A t2 is open and listed by every declared default view; 'exclude t2 from default participation' is not expressible without per-object state or an ungranted domain write (parent review PR-1)"),
    );
    su.emit(
        Check::unsupported("S-12.b", "exclude-t2-coupled", BYD,
            json!({"exclude_t2_expressible": true}), json!({"exclude_t2_expressible": false}))
            .detail(frozen_detail)
            .note("the opt-in coupling predicate (endpoints_visible) is an expressible view definition, but there is no exclusion of t2 for it to couple to; see the supplemental -supp-deferred results for the coupling on already-deferred state (parent review PR-1)"),
    );
    su.emit(Check::not_run("S-12.c", "t4-blocked-in-both", S12C_NOT_RUN));

    // ---- SUPPLEMENTAL (not frozen S-12 evidence): coupling on already-
    // deferred state. The deferral is a declared domain write S-12 does NOT
    // grant; it is made BEFORE the fingerprint window, which then proves the
    // view evaluations themselves write nothing.
    let mut r = ri("vr-s12");
    r.w.update("t2", Some("deferred"), &[], Some("planner"))
        .unwrap();
    let (j0, _) = r.w.fp();
    // (a) default view without edge coupling; (b) with the opt-in coupled
    // edge predicate 'endpoints_visible' - both are view DEFINITIONS.
    let mut a = pol_default2("w", None);
    a["name"] = json!("default-uncoupled");
    let mut b = pol_default2("w", None);
    b["name"] = json!("default-coupled");
    b["edges"] = json!({"endpoints_visible": true});
    let ea = r.ve(&a);
    let eb = r.ve(&b);
    let na = r.vn(&a);
    let nb = r.vn(&b);
    let xa = r.explain("w", Some(&a));
    let xb = r.explain("w", Some(&b));
    let (j1, _) = r.w.fp();
    const SUPP: &str = "supplemental: edge-view coupling on ALREADY-DEFERRED state (t2 -> deferred by planner, a declared domain write NOT granted by S-12, made before the fingerprint window); NOT evidence for frozen S-12 (parent review PR-1)";
    su.emit(Check::measure("S-12.a", "supp-uncoupled-edges-on-deferred-t2",
        json!({"t2_visible": false, "d1_selected": true, "r1_selected": true, "writes": 0}),
        json!({"t2_visible": has(&na, "t2"), "d1_selected": has(&ea, "d1"), "r1_selected": has(&ea, "r1"), "writes": j1.len - j0.len}))
        .variant("supp-deferred")
        .note(SUPP));
    su.emit(Check::measure("S-12.b", "supp-coupled-edges-one-evaluation-on-deferred-t2",
        json!({"t2_visible": false, "d1_selected": false, "r1_selected": false, "writes": 0}),
        json!({"t2_visible": has(&nb, "t2"), "d1_selected": has(&eb, "d1"), "r1_selected": has(&eb, "r1"), "writes": j1.len - j0.len}))
        .variant("supp-deferred")
        .detail(json!({"setup_domain_write": {"op": "set", "field": "status", "to": "deferred", "by": "planner", "granted_by_S-12": false, "inside_fingerprint_window": false}}))
        .note(format!("{SUPP}; coupling = one view definition with endpoints_visible evaluated in one pure evaluation, 0 writes inside the window")));
    su.emit(Check::measure("S-12.c", "supp-t4-blocked-in-both-on-deferred-t2",
        json!({"a": [{"node": "t2", "edge": "d1", "type": "blocks", "reason": "unsatisfied - t2 not in done statuses"}], "b": [{"node": "t2", "edge": "d1", "type": "blocks", "reason": "unsatisfied - t2 not in done statuses"}]}),
        json!({"a": blockers_plain(&xa, "t4"), "b": blockers_plain(&xb, "t4")}))
        .variant("supp-deferred")
        .note(SUPP));
}

// ================================================================ F-05

pub fn s13(su: &mut Suite) {
    for a in ["S-13.a", "S-13.b", "S-13.c"] {
        su.emit(Check::unsupported(a, "shared-override", BYD, json!({"expressible": true}), json!({"expressible": false}))
            .note("a shared per-object override is participation; V-rich deliberately does not emulate it with per-object view configuration"));
    }
    let mut r = ri("vr-s13");
    let sink = r.w.sink(false);
    let (j0, p0) = r.w.fp();
    let base = pol_default1("w", None, false, false, false);
    let local = json!({"name": "alice-hide-t5", "owner": "alice", "nodes": {"not": {"id_in": [r.w.hex("t5")]}}});
    let path = write_local(&r.w, "alice", &local);
    let alice_view = narrow(&base, &read_local(&path), "alice-default");
    let alice = r.vn(&alice_view);
    let bob = r.vn(&base);
    let (j1, p1) = r.w.fp();
    let journal_mentions =
        r.w.all_ops()
            .iter()
            .any(|i| canonical(&serde_json::to_value(i).unwrap()).contains("alice-hide-t5"));
    su.emit(Check::measure("S-13.d", "alice-local-narrowing", json!({"t5_in_alice_view": false, "others_unchanged": true}),
        json!({"t5_in_alice_view": has(&alice, "t5"), "others_unchanged": bob.iter().filter(|x| *x != "t5").cloned().collect::<Vec<_>>() == alice}))
        .detail(json!({"composed": ["work", "alice-hide-t5"], "local_config": "agent-local JSON file (not journaled)"})));
    su.emit(Check::measure("S-13.e", "bob-and-shared-journal",
        json!({"t5_in_bob_view": true, "journal_unchanged": true, "projection_unchanged": true, "narrowing_in_shared_record": false, "effects": 0}),
        json!({"t5_in_bob_view": has(&bob, "t5"), "journal_unchanged": j0 == j1, "projection_unchanged": p0 == p1, "narrowing_in_shared_record": journal_mentions, "effects": sink.total()})));
    su.emit(
        Check::unsupported(
            "S-13.f",
            "override-history",
            BYD,
            json!({"expressible": true}),
            json!({"expressible": false}),
        )
        .note("no shared override changes exist to retrieve"),
    );
}

pub fn s14(su: &mut Suite) {
    unsupported_all(
        su,
        "S-14",
        "override-precedence",
        BYD,
        "override > state-derived default precedence needs a per-object override; V-rich has none by design (the closed default filter simply applies)",
    );
}

pub fn s15(su: &mut Suite) {
    let mut r = ri("vr-s15");
    let (j0, _) = r.w.fp();
    // 'exclude then re-include t3' as V: switch work view (t3 hidden) ->
    // record view (t3 listed). No per-object op exists.
    let work = r.vn(&pol_default1("w", None, false, false, false));
    let rec = r.vn(&pol_record("w", None, false));
    let st = r.st();
    let (ja, _) = r.w.fp();
    let t3 = st.nodes[&r.w.hex("t3")].clone();
    su.emit(Check::measure("S-15.a", "t3-after-view-switch",
        json!({"hidden_in_work_view": true, "listed_in_record_view": true, "status": "closed", "close_reason": "postmortem: root cause X"}),
        json!({"hidden_in_work_view": !has(&work, "t3"), "listed_in_record_view": has(&rec, "t3"), "status": t3.status, "close_reason": t3.close_reason}))
        .note("V analogue of exclude/re-include = choosing a different declared view; no per-object re-include op exists")
        .control("NC-05-1", json!({"hidden_in_work_view": true, "listed_in_record_view": true, "status": "open", "close_reason": "postmortem: root cause X"})));
    let t5 = r.w.hex("t5");
    r.w.node(NodeCommand::Rm(RmArgs {
        id: t5.clone(),
        yes: true,
        by: None,
    }))
    .unwrap();
    let (j1, _) = r.w.fp();
    let explicit =
        json!({"name": "alice-wants-t5", "scope": ["w"], "nodes": {"id_in": [t5.clone()]}});
    let st = r.st();
    let vo = eval(&st, &explicit);
    let in_any = [
        pol_record("w", None, true),
        pol_default1("w", None, true, true, true),
        explicit.clone(),
    ]
    .iter()
    .any(|d| eval(&st, d).nodes.contains(&t5));
    su.emit(Check::measure("S-15.b", "tombstoned-t5-not-resurrected",
        json!({"t5_in_any_view": false, "explicit_view_members": [], "diagnostic": "existence-removed (tombstoned); no view can show it"}),
        json!({"t5_in_any_view": in_any, "explicit_view_members": r.w.l.names(&vo.nodes), "diagnostic": why(&st, &explicit, &t5)["source"]})));
    let (j2, _) = r.w.fp();
    let reopen_or_untomb =
        r.w.all_ops()
            .iter()
            .filter(|i| matches!(i.op, Op::Reopen))
            .count();
    su.emit(Check::measure("S-15.c", "no-reopen-or-untombstone",
        json!({"view_switch_entries": 0, "reopen_ops": 0}),
        json!({"view_switch_entries": (ja.len - j0.len) + (j2.len - j1.len), "reopen_ops": reopen_or_untomb}))
        .note("entries counted only around the view evaluations; the declared Tombstone of t5 (existence removal) between them is not a view operation"));
}

// ================================================================ F-06

pub fn s16(su: &mut Suite) {
    let mut w = W::new("vr-s16", Backend::Sqlite, "w", None, "probe-r1");
    w.create("n1", "note", &[], &["title=n1"], &[]);
    w.bind("w", Some("issue"));
    w.app_create("t1", "create", &[("title", "a")], None);
    let mut r = R::new(w, spec_w());
    let tasks = r.vn(&pol_default1("w", Some("task"), false, false, false));
    let allv = pol_record("w", None, true);
    let all = r.vn(&allv);
    let v = r.view(&allv);
    let x = r.explain("w", None);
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
    let rd: Vec<Value> = x["diagnostics"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|d| d["node"] == "n1")
        .cloned()
        .collect();
    su.emit(Check::measure("S-16.c", "n1-readiness-treatment",
        json!({"n1_treatment_reported": true, "n1_ready_by_library": true}),
        json!({"n1_treatment_reported": !rd.is_empty(), "n1_ready_by_library": ready_has(&x, "n1")}))
        .detail(json!({"diagnostic": rd}))
        .note("V-rich explanation reports the library's silent default explicitly ('eligible: no kind check'); readiness itself is the library's"));
    let vd: Vec<Value> = r
        .diags(&v)
        .into_iter()
        .filter(|d| d["node"] == "n1")
        .collect();
    su.emit(
        Check::measure(
            "S-16.d",
            "n1-unmapped-diagnostic",
            json!({"unmapped_diagnostic": true}),
            json!({"unmapped_diagnostic": !vd.is_empty()}),
        )
        .detail(json!({"view_diagnostics": vd}))
        .control("NC-06-1", json!({"unmapped_diagnostic": false})),
    );
}

pub fn s17(su: &mut Suite) {
    let (w, _) = fx_onto("vr-s17");
    let mut r = R::new(w, vec![]);
    let def = json!({"name": "default", "scope": ["o"], "nodes": {"all": true}});
    let all = r.vn(&def);
    su.emit(Check::measure(
        "S-17.a",
        "default-view",
        json!({"listing": set(&["dog", "canine", "mammal", "organ"])}),
        json!({"listing": all}),
    ));
    let st = r.st();
    let dog = st.nodes[&r.w.hex("dog")].clone();
    su.emit(
        Check::measure(
            "S-17.b",
            "class-of-dog",
            json!({"class": "no class / unbound"}),
            json!({"class": class_of(&st, &cm1(), &dog)}),
        )
        .note("derived class column under CM-1 (view-layer, model)"),
    );
    su.emit(Check::measure("S-17.c", "readiness-request", json!({"reported": "not-applicable (no spec bound)"}),
        json!({"reported": if r.specs.iter().any(|(n, _)| *n == "o") { "answered" } else { "not-applicable (no spec bound)" }}))
        .note("model refusal: explain() requires a bound spec; the shipped ready verb likewise refuses (invalid_args)"));
    let v = r.view(&def);
    su.emit(Check::measure("S-17.d", "membership-of-dog",
        json!({"member": true, "reported": [{"diag": "unbound namespace: no spec, no completion-based clause applies", "ns": "o"}]}),
        json!({"member": v.nodes.contains(&dog.id), "reported": r.diags(&v)})));
}

// ================================================================ F-07

pub fn s18(su: &mut Suite) {
    let mut w = fx_issue_mixed("vr-s18", Backend::Sqlite);
    w.bind("p", Some("provenance"));
    fill_prov(&mut w);
    w.app_create("cx", "claim-fact", &[("statement", "cx")], None);
    let res = w.edge("cw1", "cx", "t3", "cites-work", &[], Some("w"), None);
    let mut r = R::new(w, spec_all());
    su.emit(Check::measure("S-18.a", "create-cw1",
        json!({"refused": true, "error": {"code": "appspec_violation", "rule": "unknown_edge_type"}}),
        json!({"refused": res.is_err(), "error": res.as_ref().err().map(err_json)}))
        .note("V-rich declares no edge type: creation is governed by the shipped specs"));
    let cx = r.w.hex("cx");
    let before = r.st().nodes[&cx].status.clone();
    r.w.use_ns("w");
    let t3 = r.w.hex("t3");
    r.w.app("reopen", &[("id", &t3)], None).unwrap();
    r.w.app("close", &[("id", &t3), ("reason", "again")], None)
        .unwrap();
    let after = r.st().nodes[&cx].status.clone();
    su.emit(
        Check::measure(
            "S-18.b",
            "cx-status-after-t3-close-reopen",
            json!({"before": "proposed", "after": "proposed"}),
            json!({"before": before, "after": after}),
        )
        .control("NC-07-1", json!({"before": "proposed", "after": "changed"})),
    );
    let x = r.explain("p", None);
    su.emit(Check::measure(
        "S-18.c",
        "pending-in-p",
        json!({"cx_blockers": null, "cx_ready": true}),
        json!({"cx_blockers": x["blocked"].get("cx"), "cx_ready": ready_has(&x, "cx")}),
    ));
    let t3h = r.w.hex("t3");
    let q = json!({"name": "what-cites-t3", "scope": "all", "nodes": {"has_edge": {"dir": "out", "type": "cites-work", "other": {"id_in": [t3h]}}}});
    let got = r.vn(&q);
    su.emit(Check::unsupported("S-18.d", "what-cites-t3", "unmet-adoption-requirement",
        json!({"result": [{"node": "cx", "app": "provenance", "spec": "P1"}]}), json!({"result": got}))
        .note("the mixed-app predicate is expressible (has_edge over scope all; see S-20 d9) but no shipped AppSpec declares cites-work, so the edge cannot exist: an unmet app-declaration requirement, not a V semantic limit"));
}

pub fn s19(su: &mut Suite) {
    let mut w = fx_issue("vr-s19", Backend::Sqlite, "probe-r1");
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
    let mut r = R::new(w, vec![("w", issue()), ("p", provenance())]);
    let cv = claim_view(false);
    let v0 = r.vn(&cv);
    let x0 = r.explain("p", None);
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
    let v1 = r.vn(&cv);
    let x1 = r.explain("p", None);
    su.emit(Check::measure("S-19.a", "cx-unaffected",
        json!({"cx_in_view_before": true, "cx_in_view_after": true, "cx_ready_before": true, "cx_ready_after": true}),
        json!({"cx_in_view_before": has(&v0, "cx"), "cx_in_view_after": has(&v1, "cx"), "cx_ready_before": ready_has(&x0, "cx"), "cx_ready_after": ready_has(&x1, "cx")})));
    su.emit(Check::measure(
        "S-19.b",
        "rebuild-zero-effects",
        json!({"effects": 0}),
        json!({"effects": sink.total()}),
    ));
    let p = r.w.proj();
    let cxn = p.get(&r.w.nid("cx")).unwrap();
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

pub fn s20(su: &mut Suite) {
    let mut w = fx_issue_mixed("vr-s20", Backend::Sqlite);
    w.bind("p", Some("provenance"));
    fill_prov(&mut w);
    w.update("c1", Some("accepted"), &[], Some("assessor"))
        .unwrap();
    w.use_ns("w");
    w.app_create("t11", "create", &[("title", "t11")], None);
    w.edge("d9", "t11", "c1", "blocks", &[], Some("p"), None)
        .unwrap();
    let mut r = R::new(w, spec_all());
    let x = r.explain("w", None);
    let cross = json!({"name": "cross-app", "scope": "all", "nodes": {"all": true}, "edges": {"cross_ns": true}});
    let ce = r.ve(&cross);
    let st = r.st();
    let ends: Vec<Value> = r.view(&cross).edges.iter().map(|e| {
        let er = &st.edges[e];
        let app = |h: &str| st.nodes.get(h).map(|n| json!({"node": r.w.l.name(h), "app": n.props.get("app"), "spec": r.w.l.name(n.props.get("app_hash").and_then(Value::as_str).unwrap_or(""))}));
        json!({"edge": r.w.l.name(e), "from": app(&er.from), "to": app(&er.to)})
    }).collect();
    su.emit(Check::measure("S-20.a", "interpretation-reported",
        json!({"interpretation": "source-spec issue@1 via library readiness_with over namespace w (effective-status (library AppSpec::effective_status))"}),
        json!({"interpretation": x["interpretation"]}))
        .detail(json!({"cross_app_edge_view": ce, "endpoints": ends})));
    su.emit(Check::measure("S-20.b", "source-spec-interpretation",
        json!({"t11_ready": false, "t11_blockers": [{"node": "c1", "edge": "d9", "type": "blocks", "reason": "unsatisfied - c1 not in done statuses"}]}),
        json!({"t11_ready": ready_has(&x, "t11"), "t11_blockers": blockers_plain(&x, "t11")})));
    su.emit(Check::unsupported("S-20.c", "destination-spec-interpretation", LIB, json!({"t11_ready": true}), json!({"t11_ready": ready_has(&x, "t11")}))
        .note("V owns no satisfaction engine (rule: readiness comes from the shipped readiness_with, which uses the source spec); a destination-spec interpretation would need one"));
    su.emit(Check::measure(
        "S-20.d",
        "not-silent",
        json!({"interpretation_reported": true}),
        json!({"interpretation_reported": x["interpretation"].is_string()}),
    ));
}

// ================================================================ F-08

fn classes(r: &mut R, labels: &[&str], cm: &Value) -> Vec<String> {
    let st = r.st();
    labels
        .iter()
        .map(|l| class_of(&st, cm, &st.nodes[&r.w.hex(l)]))
        .collect()
}

pub fn s21(su: &mut Suite) {
    let mut r = ri("vr-s21");
    let sink = r.w.sink(false);
    let c0 = classes(&mut r, &["t1"], &cm1());
    r.w.update("t1", Some("blocked"), &[], Some("alice"))
        .unwrap();
    let c1 = classes(&mut r, &["t1"], &cm1());
    r.w.update("t1", Some("open"), &[], Some("alice")).unwrap();
    let c2 = classes(&mut r, &["t1"], &cm1());
    let crossings = [(&c0, &c1), (&c1, &c2)]
        .iter()
        .filter(|(a, b)| a != b)
        .count();
    su.emit(
        Check::unsupported(
            "S-21.a",
            "ordinary-transition-trace",
            NOTV,
            json!({"transition_events": 2}),
            json!({"transition_events": sink.total()}),
        )
        .detail(json!({"journal_status_writes": status_sets(&mut r.w, "w", "t1")})),
    );
    su.emit(
        Check::measure(
            "S-21.b",
            "class-boundary-crossings",
            json!({"class_boundary_crossings": 0, "classes": ["to-do", "to-do", "to-do"]}),
            json!({"class_boundary_crossings": crossings, "classes": [c0[0], c1[0], c2[0]]}),
        )
        .note("derived CM-1 class column diffed across snapshots (model); V has no event stream")
        .control(
            "NC-08-1",
            json!({"class_boundary_crossings": 1, "classes": ["to-do", "to-do", "to-do"]}),
        ),
    );
    su.emit(Check::measure(
        "S-21.c",
        "host-effects",
        json!({"effects": 0}),
        json!({"effects": sink.total()}),
    ));
}

pub fn s22(su: &mut Suite) {
    let mut r = ri("vr-s22");
    let sink = r.w.sink(false);
    let t1 = r.w.hex("t1");
    let mut trace = vec![];
    let mut prev = classes(&mut r, &["t1"], &cm1())[0].clone();
    let steps: Vec<Step> = vec![
        Box::new(|w: &mut W| {
            w.update("t1", Some("in_progress"), &[], Some("alice"))
                .unwrap();
        }),
        Box::new(move |w: &mut W| {
            let id = w.hex("t1");
            w.app("close", &[("id", &id)], Some("alice")).unwrap();
        }),
        Box::new(move |w: &mut W| {
            let id = w.hex("t1");
            w.app("reopen", &[("id", &id)], Some("alice")).unwrap();
        }),
    ];
    let mut after_close = json!(null);
    for (i, f) in steps.iter().enumerate() {
        let n0 = r.w.ops("w").len();
        f(&mut r.w);
        let cause: Vec<String> =
            r.w.ops("w")
                .into_iter()
                .skip(n0)
                .filter(|x| x.target.to_hex() == t1)
                .map(|x| op_tag(&x.op))
                .collect();
        let now = classes(&mut r, &["t1"], &cm1())[0].clone();
        if now != prev {
            trace.push(json!({"crossing": format!("{prev}->{now}"), "caused_by": cause}));
        }
        prev = now;
        if i == 1 {
            after_close = sink.json();
        }
    }
    su.emit(Check::unsupported("S-22.a", "ordinary-transition-trace", NOTV,
        json!({"transition_events": ["open->in_progress", "in_progress->closed", "closed->open"]}), json!({"transition_events": sink.events()}))
        .detail(json!({"journal_status_writes": status_sets(&mut r.w, "w", "t1")})));
    let crossings: Vec<Value> = trace.iter().map(|t| t["crossing"].clone()).collect();
    let linked = trace
        .iter()
        .all(|t| !t["caused_by"].as_array().unwrap().is_empty());
    su.emit(Check::measure("S-22.b", "derived-boundary-trace",
        json!({"boundary_trace": ["to-do->in-progress", "in-progress->done", "done->to-do"], "each_linked_to_causing_write": true}),
        json!({"boundary_trace": crossings, "each_linked_to_causing_write": linked}))
        .detail(json!({"trace": trace}))
        .note("derived by diffing the CM-1 class column after each journaled transition (model); not an event stream"));
    su.emit(Check::measure("S-22.c", "effects-only-where-declared",
        json!({"after_close": {"close": 1, "gate_resolved": 0}, "final": {"close": 1, "gate_resolved": 0}}),
        json!({"after_close": after_close, "final": sink.json()}))
        .note("class crossings dispatch nothing; the only effect is the shipped on_close trigger"));
}

pub fn s23(su: &mut Suite) {
    let mut r = R::new(fx_guide("vr-s23"), vec![("g", guidance())]);
    let r2 = r.w.hex("r2");
    let c0 = classes(&mut r, &["r2"], &cm1());
    let e1 = r.w.app("retire", &[("id", &r2)], Some("alice"));
    let rec1 = r.vn(&recall("g", None));
    let c1 = classes(&mut r, &["r2"], &cm1());
    let e2 = r.w.update("r2", Some("active"), &[], Some("alice"));
    let rec2 = r.vn(&recall("g", None));
    let c2 = classes(&mut r, &["r2"], &cm1());
    su.emit(
        Check::unsupported(
            "S-23.a",
            "ordinary-trace",
            NOTV,
            json!({"transition_events": 2}),
            json!({"transition_events": 0}),
        )
        .detail(json!({"journal_status_writes": status_sets(&mut r.w, "g", "r2")})),
    );
    let crossings = [(&c0, &c1), (&c1, &c2)]
        .iter()
        .filter(|(a, b)| a != b)
        .count();
    su.emit(Check::measure(
        "S-23.b",
        "no-class-events-no-errors",
        json!({"class_crossings": 0, "errors": false, "class": "no-class (unmapped app guidance)"}),
        json!({"class_crossings": crossings, "errors": e1.is_err() || e2.is_err(), "class": c2[0]}),
    ));
    su.emit(Check::measure("S-23.c", "recall-view-follows-status",
        json!({"after_retire_includes_r2": false, "after_reactivate_includes_r2": true}),
        json!({"after_retire_includes_r2": has(&rec1, "r2"), "after_reactivate_includes_r2": has(&rec2, "r2")})));
}

pub fn s24(su: &mut Suite) {
    let mut r = ri("vr-s24");
    r.w.bind(VDEFS, None);
    r.w.vdef_create(
        "work",
        &pol_default1("w", None, false, false, false),
        "curator",
        "w",
    );
    let sink = r.w.sink(false);
    let c0 = classes(&mut r, &["t1", "t2", "t3", "t6"], &cm1());
    let d0 = domain_state(&mut r);
    let seen0: BTreeSet<String> =
        r.w.all_ops()
            .iter()
            .map(|i| format!("{}/{}/{}", i.ns.as_str(), i.lamport, i.replica.as_str()))
            .collect();
    let d_before = shared_def(&r.st(), "work").unwrap();
    let before = r.vn(&d_before);
    r.w.vdef_set(
        "work",
        &pol_default1("w", None, true, false, false),
        "curator",
        "w",
    );
    let d_after = shared_def(&r.st(), "work").unwrap();
    let after = r.vn(&d_after);
    let new: Vec<Iota> =
        r.w.all_ops()
            .into_iter()
            .filter(|i| {
                !seen0.contains(&format!(
                    "{}/{}/{}",
                    i.ns.as_str(),
                    i.lamport,
                    i.replica.as_str()
                ))
            })
            .collect();
    let domain_transitions = new
        .iter()
        .filter(|i| {
            i.ns.as_str() != VDEFS || !matches!(&i.op, Op::Set { field, .. } if field == "def")
        })
        .count();
    let c1 = classes(&mut r, &["t1", "t2", "t3", "t6"], &cm1());
    let d1 = domain_state(&mut r);
    su.emit(Check::measure("S-24.a", "no-workflow-transitions",
        json!({"config_writes": 1, "domain_or_workflow_writes": 0, "domain_state_unchanged": true}),
        json!({"config_writes": new.len(), "domain_or_workflow_writes": domain_transitions, "domain_state_unchanged": d0 == d1}))
        .detail(json!({"t3_in_default_before": has(&before, "t3"), "t3_in_default_after": has(&after, "t3"), "new_iotas": new.iter().map(|i| json!({"ns": i.ns.as_str(), "op": strip_time(&serde_json::to_value(&i.op).unwrap())})).collect::<Vec<_>>()}))
        .note("the default view definition is a shared config object (vdefs); redefining it is one Set of its 'def' prop - configuration, not a workflow transition"));
    su.emit(Check::measure(
        "S-24.b",
        "no-class-boundary-trace",
        json!({"classes_unchanged": true}),
        json!({"classes_unchanged": c0 == c1}),
    ));
    su.emit(Check::measure(
        "S-24.c",
        "zero-effects",
        json!({"effects": 0}),
        json!({"effects": sink.total()}),
    ));
}

// ================================================================ F-09

/// One declared domain write step (S-22).
type Step = Box<dyn Fn(&mut W)>;
/// One read-only view/explain evaluation (S-40).
type Query = Box<dyn Fn(&mut R) -> Value>;

fn obs_st(o: &pim_core::Store<SqliteJournal>, specs: &[(&str, AppSpec)]) -> St {
    St::read(o.projection(), specs, Interp::Effective)
}

fn obs_view(o: &pim_core::Store<SqliteJournal>, w: &W, def: &Value) -> Vec<String> {
    w.l.names(&eval(&obs_st(o, &spec_w()), def).nodes)
}

fn obs_ready(o: &pim_core::Store<SqliteJournal>, id: &NodeId) -> bool {
    readiness_with(&issue(), o.projection(), &ns("w"), &gate_resolved).is_ready(id)
}

pub fn s25(su: &mut Suite) {
    let (mut a, mut b, _) = fork("vr-s25");
    let t1 = a.hex("t1");
    a.app("claim", &[("id", &t1)], Some("alice")).unwrap();
    b.app("claim", &[("id", &t1)], Some("bob")).unwrap();
    let (oab, _, sab) = observe("vr-s25-ab", &[&a.path, &b.path]);
    let (oba, _, sba) = observe("vr-s25-ba", &[&b.path, &a.path]);
    let id = a.nid("t1");
    let work = pol_default1("w", None, false, false, false);
    let vab = obs_view(&oab, &a, &work);
    let vba = obs_view(&oba, &a, &work);
    let wab = prop(&oab, &id, "assignee");
    let wba = prop(&oba, &id, "assignee");
    let sst = obs_st(&oab, &spec_w());
    su.emit(Check::measure("S-25.a", "converged-claim-and-views",
        json!({"projections_identical": true, "views_identical": true, "same_winner": true, "status": "in_progress"}),
        json!({"projections_identical": projection_fp(oab.projection()) == projection_fp(oba.projection()), "views_identical": vab == vba, "same_winner": wab == wba, "status": sst.nodes[&t1].status}))
        .detail(json!({"winner": wab, "rule": "library MergeTable LWW per prop by (lamport, replica)"}))
        .control("NC-09-1", json!({"projections_identical": true, "views_identical": true, "same_winner": false, "status": "in_progress"})));
    let claims: Vec<Value> = oab
        .journal()
        .replay(&ns("w"))
        .unwrap()
        .iter()
        .filter(|i| i.target == id && matches!(&i.op, Op::Set { field, .. } if field == "assignee"))
        .map(|i| json!({"by": i.by.as_ref().map(|x| x.as_str()), "replica": i.replica.as_str()}))
        .collect();
    su.emit(Check::measure("S-25.b", "both-claims-retained", json!({"assignee_writes": [{"by": "alice", "replica": "a"}, {"by": "bob", "replica": "b"}]}), json!({"assignee_writes": claims})).note(TECH));
    su.emit(Check::measure(
        "S-25.c",
        "t1-not-ready",
        json!({"ab": false, "ba": false}),
        json!({"ab": obs_ready(&oab, &id), "ba": obs_ready(&oba, &id)}),
    ));
    ship_sqlite(&b.path, &a.path);
    a.rebuild();
    let carol = a.app("claim", &[("id", &t1)], Some("carol"));
    su.emit(Check::measure("S-25.d", "refusal-local-only",
        json!({"observer_effects": 0, "local_claim_after_merge": "conflict"}),
        json!({"observer_effects": sab.total() + sba.total(), "local_claim_after_merge": carol.as_ref().err().map(|e| e.code())}))
        .note("V adds no state; the refusal is the shipped pre-apply check; views over both orders are identical (S-25.a)"));
}

pub fn s26(su: &mut Suite) {
    let (mut a, _b, _) = fork("vr-s26");
    let t1 = a.hex("t1");
    a.app("claim", &[("id", &t1)], Some("alice")).unwrap();
    let (mut o, p, sink) = observe("vr-s26", &[&a.path]);
    let fp0 = store_fp(&o);
    let v0 = obs_view(&o, &a, &pol_default1("w", None, false, false, false));
    let claim: Vec<Iota> = SqliteJournal::open(&a.path)
        .unwrap()
        .replay(&ns("w"))
        .unwrap()
        .into_iter()
        .filter(|i| i.replica.as_str() == "a")
        .collect();
    let dup = SqliteJournal::open(&p).unwrap().append(&ns("w"), &claim);
    o.rebuild().unwrap();
    let fp1 = store_fp(&o);
    let v1 = obs_view(&o, &a, &pol_default1("w", None, false, false, false));
    su.emit(Check::measure("S-26.a", "duplicate-recognised", json!({"duplicate_append": "conflict", "journal_unchanged": true}),
        json!({"duplicate_append": dup.as_ref().err().map(|e| e.code()), "journal_unchanged": fp0.0 == fp1.0})));
    su.emit(Check::measure(
        "S-26.b",
        "projection-and-views-identical",
        json!({"projection_equal": true, "view_equal": true}),
        json!({"projection_equal": fp0.1 == fp1.1, "view_equal": v0 == v1}),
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

pub fn s27(su: &mut Suite) {
    let mut r = ri("vr-s27");
    let sink = r.w.sink(false);
    let t1 = r.w.hex("t1");
    r.w.app("claim", &[("id", &t1)], Some("alice")).unwrap();
    let (j0, _) = r.w.fp();
    let v0 = r.vn(&pol_default1("w", None, false, false, false));
    let c0 = classes(&mut r, &["t1"], &cm1());
    let n0 = strip_time(&serde_json::to_value(r.w.proj().get(&r.w.nid("t1")).unwrap()).unwrap());
    r.w.app("claim", &[("id", &t1)], Some("alice")).unwrap();
    let (j1, _) = r.w.fp();
    let v1 = r.vn(&pol_default1("w", None, false, false, false));
    let c1 = classes(&mut r, &["t1"], &cm1());
    let n1 = strip_time(&serde_json::to_value(r.w.proj().get(&r.w.nid("t1")).unwrap()).unwrap());
    su.emit(Check::measure(
        "S-27.a",
        "retry-distinct-op",
        json!({"retry_entries": 2}),
        json!({"retry_entries": j1.len - j0.len}),
    ));
    su.emit(Check::measure(
        "S-27.b",
        "state-and-views-unchanged",
        json!({"node_state_equal": true, "view_equal": true}),
        json!({"node_state_equal": n0 == n1, "view_equal": v0 == v1}),
    ));
    su.emit(Check::measure(
        "S-27.c",
        "no-events-no-crossings",
        json!({"effects": 0, "class_unchanged": true}),
        json!({"effects": sink.total(), "class_unchanged": c0 == c1}),
    ));
}

pub fn s28(su: &mut Suite) {
    let (mut a, mut b, _) = fork("vr-s28");
    let sa = a.sink(false);
    let sb = b.sink(false);
    let t2 = a.hex("t2");
    a.app("close", &[("id", &t2)], Some("alice")).unwrap();
    b.update("t2", Some("in_progress"), &[], Some("bob"))
        .unwrap();
    let (oab, _, s1) = observe("vr-s28-ab", &[&a.path, &b.path]);
    let (oba, _, s2) = observe("vr-s28-ba", &[&b.path, &a.path]);
    let work = pol_default1("w", None, false, false, false);
    let st_ab = obs_st(&oab, &spec_w());
    let st_ba = obs_st(&oba, &spec_w());
    su.emit(Check::measure("S-28.a", "converged-status-and-views",
        json!({"ab": "closed", "ba": "closed", "views_identical": true}),
        json!({"ab": st_ab.nodes[&t2].status, "ba": st_ba.nodes[&t2].status, "views_identical": obs_view(&oab, &a, &work) == obs_view(&oba, &a, &work)}))
        .detail(json!({"rule": "library: core close register outranks props.status"})));
    let id = a.nid("t2");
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
    let t4 = a.nid("t4");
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

pub fn s29(su: &mut Suite) {
    let mut base = fx_issue("vr-s29-base", Backend::Sqlite, "base");
    base.bind(VDEFS, None);
    base.vdef_create(
        "work",
        &pol_default1("w", None, false, false, false),
        "curator",
        "w",
    );
    let (mut a, mut b, _) = fork_from("vr-s29", base);
    a.vdef_set(
        "work",
        &pol_default1("w", None, true, false, false),
        "curator",
        "w",
    );
    let t1 = b.hex("t1");
    b.app("close", &[("id", &t1)], Some("bob")).unwrap();
    let (oab, _, _) = observe("vr-s29-ab", &[&a.path, &b.path]);
    let (oba, _, _) = observe("vr-s29-ba", &[&b.path, &a.path]);
    let mem = |o: &pim_core::Store<SqliteJournal>| -> bool {
        let st = obs_st(o, &spec_w());
        let d = shared_def(&st, "work").unwrap();
        eval(&st, &d).nodes.contains(&t1)
    };
    su.emit(
        Check::measure(
            "S-29.a",
            "converged-default-membership",
            json!({"ab": true, "ba": true}),
            json!({"ab": mem(&oab), "ba": mem(&oba)}),
        )
        .note("converged shared default (include-closed) lists closed t1 in both orders"),
    );
    let s = |o: &pim_core::Store<SqliteJournal>| obs_st(o, &spec_w()).nodes[&t1].status.clone();
    su.emit(Check::measure(
        "S-29.b",
        "converged-status",
        json!({"ab": "closed", "ba": "closed"}),
        json!({"ab": s(&oab), "ba": s(&oba)}),
    ));
    let vd = a.nid("vdef:work");
    let hist = |o: &pim_core::Store<SqliteJournal>| -> Value {
        let mut v = vec![];
        for n in [VDEFS, "w"] {
            for i in o.journal().replay(&ns(n)).unwrap() {
                if (i.target == vd && matches!(&i.op, Op::Set { field, .. } if field == "def"))
                    || (i.target.to_hex() == t1 && matches!(i.op, Op::Close { .. }))
                {
                    v.push(json!({"ns": n, "op": op_tag(&i.op), "by": i.by.as_ref().map(|x| x.as_str())}));
                }
            }
        }
        json!(v)
    };
    su.emit(Check::measure("S-29.c", "both-decisions-retained",
        json!({"ab": [{"ns": "vdefs", "op": "set", "by": "curator"}, {"ns": "w", "op": "close", "by": "bob"}], "ba": [{"ns": "vdefs", "op": "set", "by": "curator"}, {"ns": "w", "op": "close", "by": "bob"}]}),
        json!({"ab": hist(&oab), "ba": hist(&oba)})).note(TECH));
    s29_vdef_conflict(su);
}

/// Same-view concurrent redefinition (added in Issue 3.3 for independent
/// review finding RV-2; the V-rich counterpart of P/D's S-29
/// `decision-conflict` variant). Two curators on two replicas concurrently
/// redefine the SAME shared view `work` (one `Set def` each on the AD-2
/// config node); an observer receives both in each arrival order. Measures
/// the converged winner, both redefinitions in history and whether the
/// losing definition is visible anywhere in the converged projection.
fn s29_vdef_conflict(su: &mut Suite) {
    let mut base = fx_issue("vr-s29-vv-base", Backend::Sqlite, "base");
    base.bind(VDEFS, None);
    base.vdef_create(
        "work",
        &pol_default1("w", None, false, false, false),
        "curator",
        "w",
    );
    let (mut x, mut y, _) = fork_from("vr-s29-vv", base);
    // alice: show closed records; bob: show gates. Different intents.
    let dx = pol_default1("w", None, true, false, false);
    let dy = pol_default1("w", None, false, true, false);
    x.vdef_set("work", &dx, "alice", "w");
    y.vdef_set("work", &dy, "bob", "w");
    let (o1, _, s1) = observe("vr-s29-vv-ab", &[&x.path, &y.path]);
    let (o2, _, s2) = observe("vr-s29-vv-ba", &[&y.path, &x.path]);
    let (cx, cy) = (canonical(&dx), canonical(&dy));
    let who = |d: &Value| -> &'static str {
        let c = canonical(d);
        if c == cx {
            "alice"
        } else if c == cy {
            "bob"
        } else {
            "other"
        }
    };
    let w1 = who(&shared_def(&obs_st(&o1, &spec_w()), "work").unwrap());
    let w2 = who(&shared_def(&obs_st(&o2, &spec_w()), "work").unwrap());
    let vd = x.nid("vdef:work");
    let redefs = |o: &pim_core::Store<SqliteJournal>| -> Vec<String> {
        let mut v: Vec<String> = o
            .journal()
            .replay(&ns(VDEFS))
            .unwrap()
            .iter()
            .filter(|i| i.target == vd && matches!(&i.op, Op::Set { field, .. } if field == "def"))
            .map(|i| i.by.as_ref().map(|b| b.as_str().to_string()).unwrap_or_default())
            .collect();
        v.sort();
        v
    };
    // Is the losing definition held by ANY node property of the converged
    // projection (every namespace)? History (the journal) is excluded.
    let loser = if w1 == "alice" { cy.clone() } else { cx.clone() };
    let visible = |o: &pim_core::Store<SqliteJournal>| -> bool {
        let st = obs_st(o, &spec_all());
        st.nodes
            .values()
            .any(|n| n.props.values().any(|v| v.as_str() == Some(loser.as_str())))
    };
    su.emit(
        Check::measure(
            "S-29.a",
            "concurrent-redefinitions-converge",
            json!({"identical_in_both_orders": true, "redefinitions_in_history": ["alice", "bob"], "loser_visible_outside_history": false, "effects": 0}),
            json!({"identical_in_both_orders": w1 == w2, "redefinitions_in_history": redefs(&o1), "loser_visible_outside_history": visible(&o1) || visible(&o2), "effects": s1.total() + s2.total()}),
        )
        .detail(json!({"winner_ab": w1, "winner_ba": w2, "history_ba": redefs(&o2), "rule": "library per-field LWW on (lamport, replica) for the single `def` prop of the AD-2 config node; equal lamports -> replica b wins"}))
        .variant("vdef-conflict")
        .note("COST (added in Issue 3.3 for review RV-2): two curators' concurrent redefinitions of the SAME shared view converge deterministically, but the losing definition is silently overridden in the projection (retained only in history); no conflict is surfaced - the same silent-LWW hazard as P/D's decision-conflict variant, at view rather than per-object granularity"),
    );
}

pub fn s30(su: &mut Suite) {
    let mut r = ri("vr-s30");
    su.emit(
        Check::unsupported(
            "S-30.a",
            "class-register-vs-state",
            BYD_CLASS,
            json!({"converged_identical": true, "register_write": "done"}),
            json!({"converged_identical": true, "register_write": null}),
        )
        .note("V-rich has no class register to write; class is a derived view column"),
    );
    r.w.update("t1", Some("in_progress"), &[], Some("bob"))
        .unwrap();
    let st = r.st();
    let bad = st
        .nodes
        .values()
        .filter(|n| n.ns == "w")
        .filter(|n| {
            let c = class_of(&st, &cm1(), n);
            cm1()["issue"]["*"]
                .get(n.status.as_str())
                .and_then(Value::as_str)
                .is_some_and(|x| x != c)
        })
        .count();
    su.emit(Check::measure("S-30.b", "invalid-combination-prevented",
        json!({"invalid_combinations": 0, "how": "prevented-by-construction"}),
        json!({"invalid_combinations": bad, "how": "prevented-by-construction"}))
        .note("representational property: derived class cannot disagree with status (tautological by construction)"));
    su.emit(Check::measure("S-30.c", "derived-unrepresentable", json!({"unrepresentable_by_construction": true, "t1_class": "in-progress"}),
        json!({"unrepresentable_by_construction": true, "t1_class": class_of(&st, &cm1(), &st.nodes[&r.w.hex("t1")])})));
}

pub fn s31(su: &mut Suite) {
    let mut base = fx_issue("vr-s31-base", Backend::Sqlite, "base");
    base.bind(VDEFS, None);
    base.vdef_create("planning", &planning("w"), "curator", "w");
    let (mut a, mut b, _) = fork_from("vr-s31", base);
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
    let hide = json!({"name": "planning", "scope": ["w"], "nodes": {"all": true}, "edges": {"and": [{"blocking": true}, {"not": {"type": "blocks"}}]}});
    b.vdef_set("planning", &hide, "bob", "w");
    let (oab, _, _) = observe("vr-s31-ab", &[&a.path, &b.path]);
    let (oba, _, _) = observe("vr-s31-ba", &[&b.path, &a.path]);
    let (ob, _, _) = observe("vr-s31-b-only", &[&b.path]);
    let edge_present =
        |o: &pim_core::Store<SqliteJournal>| obs_st(o, &spec_w()).edges.contains_key(&d1);
    let vd = a.nid("vdef:planning");
    let def_set = |o: &pim_core::Store<SqliteJournal>| {
        o.journal()
            .replay(&ns(VDEFS))
            .unwrap()
            .iter()
            .any(|i| i.target == vd && matches!(&i.op, Op::Set { field, .. } if field == "def"))
    };
    su.emit(Check::measure("S-31.a", "converged-edge-state",
        json!({"ab": {"d1_present": false, "view_change_retained": true}, "ba": {"d1_present": false, "view_change_retained": true}}),
        json!({"ab": {"d1_present": edge_present(&oab), "view_change_retained": def_set(&oab)}, "ba": {"d1_present": edge_present(&oba), "view_change_retained": def_set(&oba)}})));
    let t4n = a.nid("t4");
    su.emit(Check::measure("S-31.b", "t4-ready-by-removal-only",
        json!({"ab": true, "ba": true, "view_change_only": false}),
        json!({"ab": obs_ready(&oab, &t4n), "ba": obs_ready(&oba, &t4n), "view_change_only": obs_ready(&ob, &t4n)}))
        .note("an observer that receives only B's view-definition change still has t4 blocked: exclusion alone never releases"));
    let both = |o: &pim_core::Store<SqliteJournal>| -> bool {
        let rm = o
            .journal()
            .replay(&ns("w"))
            .unwrap()
            .iter()
            .any(|i| matches!(&i.op, Op::EdgeRemove { id } if id.to_hex() == d1));
        rm && def_set(o)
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

pub fn s32(su: &mut Suite) {
    let mut r = ri("vr-s32");
    r.w.update("t1", Some("blocked"), &[], None).unwrap();
    let k0 = r.w.lamport();
    let sink = r.w.sink(false);
    let wfp0 = r.w.ns_fp("w");
    let class_before = classes(&mut r, &["t1"], &cm1())[0].clone();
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
        json!({"rebind": out, "recorded_in_journal": !cfg.is_empty(), "actor": if cfg.iter().all(|c| c["by"] == "rebinder") { "rebinder" } else { "mixed" }})));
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
    r.specs = vec![("w", AppSpec::from_toml(ISSUE_V2X).unwrap())];
    let class_now = classes(&mut r, &["t1"], &cm2())[0].clone();
    su.emit(Check::measure("S-32.c", "derived-class-now",
        json!({"class": "in-progress", "kind": "mapping-induced-reclassification", "node_write": false}),
        json!({"class": class_now, "kind": if class_now != class_before && wfp0 == wfp1 { "mapping-induced-reclassification" } else { "other" }, "node_write": wfp0 != wfp1}))
        .detail(json!({"class_before_rebind_CM1": class_before})));
    let pk0 = as_of(&mut r.w, "w", k0);
    let t1 = r.w.hex("t1");
    let hist = |specs: Vec<(&'static str, AppSpec)>, cm: &Value, name: &str| -> Value {
        let st = St::read(&pk0, &specs, Interp::Effective);
        json!({"class": class_of(&st, cm, &st.nodes[&t1]), "interpretation": name})
    };
    let i = hist(spec_w(), &cm1(), "H1/CM-1 (historical spec) at lamport<=K0");
    let ii = hist(
        vec![("w", AppSpec::from_toml(ISSUE_V2X).unwrap())],
        &cm2(),
        "H2/CM-2 (current spec) at lamport<=K0",
    );
    su.emit(Check::measure("S-32.d", "historical-class-at-K0",
        json!({"i": {"class": "to-do", "interpretation": "H1/CM-1 (historical spec) at lamport<=K0"}, "ii": {"class": "in-progress", "interpretation": "H2/CM-2 (current spec) at lamport<=K0"}}),
        json!({"i": i, "ii": ii})).note(TECH));
    su.emit(Check::unsupported("S-32.e", "rebind-effects", LIB, json!({"effects": 0}), json!({"effects": sink.total()}))
        .detail(json!({"events": sink.events(), "model_reclassification_effects": 0}))
        .note("the V-rich reclassification is a pure evaluation (0 effects); the shipped `app bind` itself dispatches one Close event (isolation.md mismatch 6)"));
}

pub fn s33(su: &mut Suite) {
    let mut r = ri("vr-s33");
    r.w.update("t2", Some("deferred"), &[], None).unwrap();
    let wfp0 = r.w.ns_fp("w");
    let t2_0 = strip_time(&serde_json::to_value(r.w.proj().get(&r.w.nid("t2")).unwrap()).unwrap());
    let (out, _) = rebind(&mut r.w, "issue-v3x.toml", ISSUE_V3X, "rebinder");
    r.w.use_ns("w");
    r.specs = vec![("w", AppSpec::from_toml(ISSUE_V3X).unwrap())];
    let wfp1 = r.w.ns_fp("w");
    let t2_1 = strip_time(&serde_json::to_value(r.w.proj().get(&r.w.nid("t2")).unwrap()).unwrap());
    let rec = pol_record("w", None, true);
    let v = r.view(&rec);
    let d: Vec<Value> = r
        .diags(&v)
        .into_iter()
        .filter(|d| d["node"] == "t2")
        .collect();
    su.emit(Check::measure("S-33.a", "t2-undeclared-status-diagnostic",
        json!({"diagnostic": [{"diag": "status not declared by current spec", "node": "t2"}], "data_rewritten": false}),
        json!({"diagnostic": d, "data_rewritten": t2_0 != t2_1})).detail(json!({"rebind": out})));
    let pol2 = pol_default2("w", None);
    let work = r.vn(&pol2);
    let x = r.explain("w", Some(&pol2));
    su.emit(Check::measure("S-33.b", "t2-treatment-stated",
        json!({"t2_in_pol2_view": false, "t2_diagnosed": true, "t4_blockers": [{"node": "t2", "edge": "d1", "type": "blocks", "reason": "unsatisfied - t2 not in done statuses"}]}),
        json!({"t2_in_pol2_view": has(&work, "t2"), "t2_diagnosed": !d.is_empty(), "t4_blockers": blockers_plain(&x, "t4")}))
        .note("stated treatment: hidden by the deferral clause, diagnosed as undeclared, unsatisfied for readiness (library); never re-mapped"));
    su.emit(Check::measure(
        "S-33.c",
        "rebind-writes-nothing-to-t2",
        json!({"namespace_w_journal_unchanged": true}),
        json!({"namespace_w_journal_unchanged": wfp0 == wfp1}),
    ));
}

pub fn s34(su: &mut Suite) {
    let mut r = ri("vr-s34");
    r.w.update("t2", Some("deferred"), &[], Some("planner"))
        .unwrap();
    r.w.bind(VDEFS, None);
    r.w.vdef_create(
        "work",
        &pol_default1("w", None, false, false, false),
        "curator",
        "w",
    );
    su.emit(
        Check::unsupported(
            "S-34.a",
            "explicit-decision-persists",
            BYD,
            json!({"t1_explicit_decision": "included"}),
            json!({"t1_explicit_decision": null}),
        )
        .note("an explicit per-object membership decision is participation; V-rich has none"),
    );
    let st = r.st();
    let before = eval(&st, &shared_def(&st, "work").unwrap())
        .nodes
        .contains(&r.w.hex("t2"));
    let mut d2 = pol_default2("w", None);
    d2["name"] = json!("work");
    r.w.vdef_set("work", &d2, "curator", "w");
    let st = r.st();
    let def = shared_def(&st, "work").unwrap();
    let after = eval(&st, &def).nodes.contains(&r.w.hex("t2"));
    su.emit(
        Check::measure(
            "S-34.b",
            "t2-follows-new-default",
            json!({"before": true, "after": false}),
            json!({"before": before, "after": after}),
        )
        .note("default switched POL-1 -> POL-2 by redefining the shared view config"),
    );
    su.emit(Check::unsupported("S-34.c", "explicit-vs-default-explanation", BYD,
        json!({"distinguishes_explicit_from_default": true}), json!({"distinguishes_explicit_from_default": false}))
        .detail(json!({"t2_membership": why(&st, &def, &r.w.hex("t2"))}))
        .note("every V-rich membership is 'view-default:<name>'; with no explicit decisions there is nothing to distinguish"));
}

// ================================================================ F-11

fn assess(r: &R, p: &Projection, claim: &str) -> Value {
    let st = r.st_of(p, Interp::Effective);
    let c = r.w.hex(claim);
    let mut sup = vec![];
    let mut refu = vec![];
    for t in ["supports", "refutes"] {
        let def = json!({"name": "assessment-inputs", "scope": ["p"], "nodes": {"all": true}, "edges": {"and": [{"to": {"id_in": [c.clone()]}}, {"type": t}]}});
        for e in eval(&st, &def).edges {
            let er = &st.edges[&e];
            let v = json!({"from": r.w.l.name(&er.from), "edge": r.w.l.name(&e), "confidence": er.props.get("confidence")});
            if t == "supports" {
                sup.push(v)
            } else {
                refu.push(v)
            }
        }
    }
    sup.sort_by_key(canonical);
    refu.sort_by_key(canonical);
    json!({"status": st.nodes[&c].status, "supports": sup, "refutes": refu})
}

pub fn s35(su: &mut Suite) {
    let mut r = R::new(fx_prov("vr-s35"), vec![("p", provenance())]);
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
    su.emit(Check::measure("S-35.a", "as-of-K1-view",
        json!({"status": "accepted", "supports": [{"from": "ev1", "edge": "sp1", "confidence": 0.8}], "refutes": [{"from": "ev2", "edge": "rf1", "confidence": 0.6}]}),
        assess(&r, &pk1, "c1")).note(TECH)
        .control("NC-11-1", json!({"status": "retracted", "supports": [{"from": "ev1", "edge": "sp1", "confidence": 0.8}], "refutes": [{"from": "ev2", "edge": "rf1", "confidence": 0.6}]})));
    let a2 = assess(&r, &pk2, "c1");
    su.emit(Check::measure("S-35.b", "as-of-K2-view", json!({"status": "contested", "rf3_refutes": true}),
        json!({"status": a2["status"], "rf3_refutes": a2["refutes"].as_array().unwrap().iter().any(|x| x["edge"] == "rf3" && x["confidence"] == json!(0.9))})).note(TECH));
    let cur = r.w.proj();
    let ac = assess(&r, &cur, "c1");
    let edges: Vec<String> = ac["supports"]
        .as_array()
        .unwrap()
        .iter()
        .chain(ac["refutes"].as_array().unwrap())
        .map(|e| e["edge"].as_str().unwrap().to_string())
        .collect();
    su.emit(Check::measure(
        "S-35.c",
        "current-view",
        json!({"status": "retracted", "edges_retained": set(&["sp1", "rf1", "rf3"])}),
        json!({"status": ac["status"], "edges_retained": sorted(edges)}),
    ));
    let trans = status_sets(&mut r.w, "p", "c1");
    su.emit(Check::measure("S-35.d", "attribution",
        json!({"transitions": [{"op": "set-status", "to": "accepted", "by": "assessor"}, {"op": "set-status", "to": "contested", "by": "assessor"}, {"op": "set-status", "to": "retracted", "by": "author"}]}),
        json!({"transitions": trans})).note(TECH));
    su.emit(Check::measure("S-35.e", "cutoff-semantics",
        json!({"cutoff": "logical (journal lamport prefix)", "interpretation": "provenance@1 (P1) as bound at each cutoff", "wall_clock_used": false}),
        json!({"cutoff": "logical (journal lamport prefix)", "interpretation": format!("{}@{} (P1) as bound at each cutoff", r.specs[0].1.app.name, r.specs[0].1.app.version), "wall_clock_used": false}))
        .note("self-describing model property (cutoff kind is declared, interpretation computed from the bound spec); the measured as-of answers are S-35.a/b"));
}

pub fn s36(su: &mut Suite) {
    let mut w = W::new("vr-s36", Backend::Sqlite, "g", Some("guidance"), "probe-r1");
    fill_guide(&mut w);
    w.bind("p", Some("provenance"));
    fill_prov(&mut w);
    w.update("c1", Some("accepted"), &[], Some("assessor"))
        .unwrap();
    w.use_ns("g");
    let mut r = R::new(w, vec![("g", guidance()), ("p", provenance())]);
    let rec0 = r.vn(&recall("g", None));
    r.w.update(
        "r2",
        None,
        &["text=use bd batch for all dependency wiring"],
        Some("editor"),
    )
    .unwrap();
    let rec1 = r.vn(&recall("g", None));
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
    let texts: Vec<Value> =
        r.w.ops("g")
            .iter()
            .filter(|i| i.target == r.w.nid("r2"))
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
    let sup = r.ve(&json!({"name": "supersession-of-r2", "scope": ["g"], "nodes": {"all": true}, "edges": {"and": [{"type": "supersedes"}, {"to": {"id_in": [r2h.clone()]}}]}}));
    su.emit(Check::measure(
        "S-36.b",
        "supersession",
        json!({"edges_into_r2": 1, "r2_status": "superseded"}),
        json!({"edges_into_r2": sup.len(), "r2_status": st.nodes[&r2h].status}),
    ));
    su.emit(Check::measure("S-36.c", "assessment", json!({"transitions": [{"op": "set-status", "to": "accepted", "by": "assessor"}, {"op": "set-status", "to": "contested", "by": "assessor"}]}),
        json!({"transitions": status_sets(&mut r.w, "p", "c1")})).note(TECH));
    let schema = SqliteJournal::open(&r.w.path)
        .unwrap()
        .schema_version()
        .unwrap();
    su.emit(Check::measure("S-36.d", "version-dimensions", json!({"app_hash": "G1", "storage_schema_version": 1, "separate_dimensions": true}),
        json!({"app_hash": r.w.l.name(st.nodes[&r2h].props.get("app_hash").and_then(Value::as_str).unwrap_or("")), "storage_schema_version": schema, "separate_dimensions": true})));
    su.emit(Check::measure(
        "S-36.e",
        "recall-membership-after-revision",
        json!({"before": true, "after_revision": true}),
        json!({"before": has(&rec0, "r2"), "after_revision": has(&rec1, "r2")}),
    ));
}

pub fn s37(su: &mut Suite) {
    let mut r = R::new(fx_prov("vr-s37"), vec![("p", provenance())]);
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
    let a4 = assess(&r, &pk4, "c1");
    su.emit(Check::measure("S-37.a", "as-of-K4", json!({"rf3_present": true}), json!({"rf3_present": a4["refutes"].as_array().unwrap().iter().any(|x| x["edge"] == "rf3")})).note(TECH));
    let cur = r.w.proj();
    let ac = assess(&r, &cur, "c1");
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
        .note("the shipped EdgeRemove has no reason field; a views-only candidate cannot add one"));
}

// ================================================================ F-12

pub fn s38(su: &mut Suite) {
    let mut w = W::new("vr-s38", Backend::Sqlite, "l", None, "probe-r1");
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
    let mut r = R::new(w, vec![("lw", issue())]);
    let (j0, _) = r.w.fp();
    let p = r.w.proj();
    let app_st = r.st_of(&p, Interp::AppStatus);
    let eff_st = r.st_of(&p, Interp::Effective);
    let rec = json!({"name": "record", "scope": ["l", "lw"], "nodes": {"all": true}});
    let vis = r.w.l.names(&eval(&app_st, &rec).nodes);
    let hidden: Vec<&str> = ["la", "lb", "lc", "ld", "le"]
        .into_iter()
        .filter(|x| !has(&vis, x))
        .collect();
    su.emit(
        Check::measure(
            "S-38.a",
            "no-close-exclusion",
            json!({"hidden": []}),
            json!({"hidden": hidden}),
        )
        .note("app-status-only interpretation (model); no view clause maps Close to exclusion")
        .control("NC-12-1", json!({"hidden": ["la"]})),
    );
    su.emit(Check::measure(
        "S-38.b",
        "la-close-reason",
        json!({"close_reason": "done"}),
        json!({"close_reason": app_st.nodes[&r.w.hex("la")].close_reason}),
    ));
    let ld_d = legacy_divergence(&app_st.nodes[&r.w.hex("ld")]);
    let p_le = as_of(&mut r.w, "lw", k_le);
    let le_st = r.st_of(&p_le, Interp::AppStatus);
    let le_d = legacy_divergence(&le_st.nodes[&r.w.hex("le")]);
    su.emit(Check::measure("S-38.c", "dual-state-reported",
        json!({"ld": "legacy divergence: core closed while props.status=in_progress", "le_after_close_verb": "legacy divergence: core closed while props.status=in_progress"}),
        json!({"ld": ld_d, "le_after_close_verb": le_d}))
        .note("le's divergence exists between the close verb and the reopen; read at that logical prefix (probe technique)"));
    let e = |l: &str| eff_st.nodes[&r.w.hex(l)].status.clone();
    su.emit(Check::measure("S-38.d", "effective-status",
        json!({"la": "closed", "lb": "open", "lc": "closed", "lc_core_closed": false, "ld": "closed", "le": "open"}),
        json!({"la": e("la"), "lb": e("lb"), "lc": e("lc"), "lc_core_closed": eff_st.nodes[&r.w.hex("lc")].core_closed, "ld": e("ld"), "le": e("le")}))
        .detail(json!({"app_status_only": {"la": app_st.nodes[&r.w.hex("la")].status, "ld": app_st.nodes[&r.w.hex("ld")].status, "lc": app_st.nodes[&r.w.hex("lc")].status}})));
    let (j1, _) = r.w.fp();
    su.emit(Check::measure(
        "S-38.e",
        "fixture-immutable",
        json!({"journal_unchanged": true}),
        json!({"journal_unchanged": j0 == j1}),
    ));
}

pub fn s39(su: &mut Suite) {
    let w = fx_combined("vr-s39", Backend::Sqlite);
    let mut r = R::new(w, spec_all());
    let t1 = r.w.hex("t1");
    r.w.app("close", &[("id", &t1)], None).unwrap();
    let p = r.w.proj();
    let app_st = r.st_of(&p, Interp::AppStatus);
    su.emit(Check::unsupported("S-39.a", "completion-in-app-state", LIB,
        json!({"t1_app_status": "closed"}), json!({"t1_app_status": app_st.nodes[&t1].status}))
        .note("the shipped issue close verb writes only core Op::Close: under the app-status-only reading t1 is not complete; making completion pure app state is a proposed contract (3.1), not something views can supply"));
    su.emit(Check::unsupported("S-39.b", "no-core-register-dependence", LIB,
        json!({"views_without_core": true, "readiness_without_core": true}),
        json!({"views_without_core": true, "readiness_without_core": false}))
        .note("V-rich views evaluate under app-status-only, but readiness is the library's and reads AppSpec::effective_status (core register)"));
    let closes = ["g", "p"]
        .iter()
        .map(|s| {
            r.w.ops(s)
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
    let eff_st = r.st_of(&p, Interp::Effective);
    let rec = pol_record("w", None, true);
    su.emit(Check::measure("S-39.d", "legacy-close-declared-rule",
        json!({"rule": "model interpretation config: Effective (core Close => completion) or AppStatus (core ignored, divergence diagnosed)", "t1_in_record_view_under_both": true}),
        json!({"rule": "model interpretation config: Effective (core Close => completion) or AppStatus (core ignored, divergence diagnosed)", "t1_in_record_view_under_both": eval(&eff_st, &rec).nodes.contains(&t1) && eval(&app_st, &rec).nodes.contains(&t1)}))
        .note("the rule is explicit model configuration (candidate-model); Close is never mapped to exclusion"));
}

// ================================================================ F-13

fn rich_queries(r: &mut R, local: &Value, order_ba: bool) -> Vec<Value> {
    let mut qs: Vec<Query> = vec![];
    let loc = local.clone();
    qs.push(Box::new(|r: &mut R| {
        json!(r.vn(&pol_default1("w", None, false, false, false)))
    }));
    qs.push(Box::new(|r: &mut R| {
        json!(r.vn(&pol_default2("w", Some("task"))))
    }));
    qs.push(Box::new(|r: &mut R| {
        json!(r.vn(&pol_record("w", None, true)))
    }));
    qs.push(Box::new(|r: &mut R| json!(r.ve(&planning("w")))));
    qs.push(Box::new(|r: &mut R| json!(r.ve(&trail("w")))));
    qs.push(Box::new(|r: &mut R| json!(r.vn(&elig("w")))));
    qs.push(Box::new(|r: &mut R| {
        json!(r.vn(&recall("g", Some("repo"))))
    }));
    qs.push(Box::new(|r: &mut R| json!(r.vn(&claim_view(false)))));
    qs.push(Box::new(|r: &mut R| json!(r.ve(&json!({"name": "x", "scope": "all", "nodes": {"all": true}, "edges": {"cross_ns": true}})))));
    qs.push(Box::new(move |r: &mut R| {
        json!(r.vn(&narrow(
            &pol_default1("w", None, false, false, false),
            &loc,
            "alice"
        )))
    }));
    qs.push(Box::new(|r: &mut R| {
        r.explain("w", Some(&pol_default2("w", None)))
    }));
    qs.push(Box::new(|r: &mut R| {
        r.explain("p", Some(&claim_view(false)))
    }));
    qs.push(Box::new(|r: &mut R| {
        let st = r.st();
        json!(
            st.nodes
                .values()
                .map(|n| class_of(&st, &cm1(), n))
                .collect::<Vec<_>>()
        )
    }));
    qs.push(Box::new(|r: &mut R| {
        let st = r.st();
        json!(shared_def(&st, "work"))
    }));
    let mut out: Vec<(usize, Value)> = vec![];
    let idx: Vec<usize> = if order_ba {
        (0..qs.len()).rev().collect()
    } else {
        (0..qs.len()).collect()
    };
    for i in idx {
        out.push((i, qs[i](r)));
    }
    out.sort_by_key(|x| x.0);
    out.into_iter().map(|x| x.1).collect()
}

pub fn s40_on(su: &mut Suite, b: Backend, variant: &str) {
    let w = fx_combined(&format!("vr-s40-{variant}"), b);
    let mut r = R::new(w, spec_all());
    r.w.bind(VDEFS, None);
    r.w.vdef_create(
        "work",
        &pol_default1("w", None, false, false, false),
        "curator",
        "w",
    );
    let local = json!({"name": "alice-hide-t5", "nodes": {"not": {"id_in": [r.w.hex("t5")]}}});
    let lp = write_local(&r.w, "alice", &local);
    let local = read_local(&lp);
    let sink = r.w.sink(false);
    let (j0, p0) = r.w.fp();
    let q1 = rich_queries(&mut r, &local, false);
    let q2 = rich_queries(&mut r, &local, true);
    let (j1, p1) = r.w.fp();
    let v = |c: Check| {
        if variant.is_empty() {
            c
        } else {
            c.variant(variant)
        }
    };
    let mut a = Check::measure("S-40.a", "journal-invariant", json!({"len_delta": 0, "hash_equal": true}),
        json!({"len_delta": j1.len as i64 - j0.len as i64, "hash_equal": j0.hash == j1.hash}))
        .detail(json!({"evaluations": q1.len() * 2}))
        .note("V-rich: 14 view/explain/class/config evaluations (node, edge, mixed-app, local-narrowing, readiness explanation) run in A-B order then reversed");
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

pub fn s40(su: &mut Suite) {
    s40_on(su, Backend::Sqlite, "");
}
pub fn s40_git(su: &mut Suite) {
    s40_on(su, Backend::Git, "git");
}

pub fn s41(su: &mut Suite) {
    let mut r = ri("vr-s41");
    let local = json!({"name": "alice-hide-t5", "nodes": {"not": {"id_in": [r.w.hex("t5")]}}});
    let lp = write_local(&r.w, "alice", &local);
    let local = read_local(&lp);
    let sink = r.w.sink(false);
    let (j0, p0) = r.w.fp();
    let d0 = domain_state(&mut r);
    let views = [
        pol_default1("w", None, false, false, false),
        pol_record("w", None, false),
        planning("w"),
        narrow(
            &pol_default1("w", None, false, false, false),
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
            let v = r.view(&views[k]);
            let x = r.explain("w", Some(&views[k]));
            seen.entry(k).or_default().insert(canonical(&json!([
                r.w.l.names(&v.nodes),
                r.w.l.names(&v.edges),
                x
            ])));
        }
    }
    let (j1, p1) = r.w.fp();
    let d1 = domain_state(&mut r);
    su.emit(Check::measure(
        "S-41.a",
        "node-state-unchanged",
        json!({"projection_equal": true, "domain_nodes_equal": true}),
        json!({"projection_equal": p0 == p1, "domain_nodes_equal": d0 == d1}),
    ));
    su.emit(Check::measure("S-41.b", "no-writes-from-view-choice",
        json!({"journal_equal": true, "effects": 0, "each_view_stable_across_orders": true}),
        json!({"journal_equal": j0 == j1, "effects": sink.total(), "each_view_stable_across_orders": seen.values().all(|s| s.len() == 1)}))
        .note("switched default/record/planning/alice-local 10 times, alternating order"));
    su.emit(Check::measure("S-41.c", "no-lifecycle-or-per-object-write",
        json!({"entries_written": 0, "domain_fields_changed": 0, "local_view_config_in_journal": false}),
        json!({"entries_written": j1.len - j0.len, "domain_fields_changed": d0.iter().filter(|(k, v)| d1.get(*k) != Some(*v)).count(),
               "local_view_config_in_journal": r.w.all_ops().iter().any(|i| canonical(&serde_json::to_value(i).unwrap()).contains("alice-hide-t5"))}))
        .note("view configs used: declared views (in-memory configuration) + alice's agent-local file"));
}

// ================================================================ F-14

pub fn s42(su: &mut Suite) {
    let mut r = ri("vr-s42");
    let all = r.vn(&pol_record("w", None, true));
    let def = r.vn(&pol_default1("w", None, false, false, false));
    let excl: Vec<String> = all.iter().filter(|x| !has(&def, x)).cloned().collect();
    let added = |r: &mut R, c: bool, g: bool, e: bool| -> Vec<String> {
        let v = r.vn(&pol_default1("w", None, c, g, e));
        v.into_iter().filter(|x| !has(&def, x)).collect()
    };
    su.emit(
        Check::measure(
            "S-42.a",
            "default",
            json!({"excluded": set(&["t3", "g1", "w1"])}),
            json!({"excluded": excl}),
        )
        .detail(json!({"view": pol_default1("w", None, false, false, false)})),
    );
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
    let clauses = pol_default1("w", None, false, false, false)["nodes"]["and"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|c| c.get("not").is_some())
        .count();
    let (j0, _) = r.w.fp();
    for (c, g, e) in [
        (false, false, false),
        (true, false, false),
        (false, true, false),
        (false, false, true),
        (true, true, true),
    ] {
        r.vn(&pol_default1("w", None, c, g, e));
    }
    let (j1, _) = r.w.fp();
    su.emit(Check::measure("S-42.f", "declaration", json!({"app_declared_filters": 3, "entries_written_by_filter_choices": 0}),
        json!({"app_declared_filters": clauses, "entries_written_by_filter_choices": j1.len - j0.len}))
        .note("three independent negated clauses in one declared view config (proposed [[views]] declaration); journal untouched (see S-40/S-41)"));
}

pub fn s43(su: &mut Suite) {
    let mut r = R::new(fx_prov("vr-s43"), vec![("p", provenance())]);
    r.w.create("h1", "claim", &[], &["statement=h1"], &["wisp"]);
    let before = r.vn(&claim_view(false));
    let with_eph = r.vn(&claim_view(true));
    let h1 = r.w.hex("h1");
    su.emit(Check::measure(
        "S-43.a",
        "h1-hidden-before-promotion",
        json!({"h1_in_default": false, "h1_readable": true}),
        json!({"h1_in_default": has(&before, "h1"), "h1_readable": r.st().nodes.contains_key(&h1)}),
    ));
    let marker0 = r.st().nodes[&h1].labels.contains("wisp");
    pim_app::dag::run_label_in(
        &LabelCommand::Rm(LabelRmArgs {
            id: h1.clone(),
            label: "wisp".into(),
            by: Some("promoter".into()),
        }),
        &mut r.w.cx,
    )
    .unwrap();
    let after = r.vn(&claim_view(false));
    let st = r.st();
    su.emit(Check::measure("S-43.b", "promoted", json!({"h1_listed": true, "status": "proposed"}), json!({"h1_listed": has(&after, "h1"), "status": st.nodes[&h1].status}))
        .note("promotion = declared retention/domain write (wisp label removed by 'promoter'); the view is unchanged"));
    su.emit(Check::measure("S-43.c", "view-choice-vs-marker",
        json!({"include_ephemeral_view_lists_h1_before": true, "marker_unchanged_by_view_choice": true}),
        json!({"include_ephemeral_view_lists_h1_before": has(&with_eph, "h1"), "marker_unchanged_by_view_choice": marker0}))
        .note("V has no participation: choosing the include-ephemeral view never touches the marker; the marker changes only by a declared write"));
}

// ================================================================ F-15

pub fn s44(su: &mut Suite) {
    let mut r = ri("vr-s44");
    let x = r.explain("w", None);
    su.emit(Check::measure(
        "S-44.a",
        "ready-set",
        json!({"ready": set(&["t1", "t2", "t5", "t7", "t9", "w1", "e1"])}),
        json!({"ready": x["ready"]}),
    ));
    su.emit(Check::measure("S-44.b", "blocked-with-ids-and-reasons",
        json!({"t4": [{"node": "t2", "edge": "d1", "type": "blocks", "reason": "unsatisfied - t2 not in done statuses"}], "t8": [{"node": "g1", "edge": "d3", "type": "blocks", "reason": "unsatisfied - gate g1 unresolved"}]}),
        json!({"t4": blockers_plain(&x, "t4"), "t8": blockers_plain(&x, "t8")}))
        .note("edge ids resolved from state; reason text is the V-rich explanation shape (model)"));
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
    let wq = eval(&st, &elig("w"));
    let frontier: Vec<String> = x["ready"]
        .as_array()
        .unwrap()
        .iter()
        .map(|v| v.as_str().unwrap().to_string())
        .filter(|l| wq.nodes.contains(&r.w.hex(l)))
        .collect();
    su.emit(Check::measure("S-44.e", "work-queue-excludes-containers", json!({"e1_in_frontier": false, "frontier": set(&["t1", "t2", "t5", "t7", "t9", "w1"])}),
        json!({"e1_in_frontier": has(&frontier, "e1"), "frontier": sorted(frontier.clone())}))
        .note("POL-ISSUE-ELIG-1 as a declared eligibility view intersected with the library ready set"));
    su.emit(Check::measure(
        "S-44.f",
        "satisfaction-vs-eligibility",
        json!({"t3_ready": false, "t5_ready": true}),
        json!({"t3_ready": ready_has(&x, "t3"), "t5_ready": ready_has(&x, "t5")}),
    ));
}

pub fn s45(su: &mut Suite) {
    let mut r = ri("vr-s45");
    let t1 = r.w.hex("t1");
    r.w.app("claim", &[("id", &t1)], Some("alice")).unwrap();
    let st = r.st();
    let x = r.explain("w", None);
    let mine =
        r.vn(&json!({"name": "in-progress", "scope": ["w"], "nodes": {"status": "in_progress"}}));
    su.emit(Check::measure("S-45.a", "alice-claims", json!({"status": "in_progress", "assignee": "alice", "in_frontier": false}),
        json!({"status": st.nodes[&t1].status, "assignee": st.nodes[&t1].props.get("assignee"), "in_frontier": ready_has(&x, "t1")}))
        .detail(json!({"in_progress_view": mine})));
    let (j0, _) = r.w.fp();
    r.w.app("claim", &[("id", &t1)], Some("alice")).unwrap();
    let (j1, _) = r.w.fp();
    let st2 = r.st();
    su.emit(Check::measure("S-45.b", "alice-reclaims", json!({"state_unchanged": true, "journaled_entries": 2}),
        json!({"state_unchanged": st.nodes[&t1].props == st2.nodes[&t1].props && st.nodes[&t1].status == st2.nodes[&t1].status, "journaled_entries": j1.len - j0.len})));
    let before = r.w.fp();
    let e = r.w.app("claim", &[("id", &t1)], Some("bob")).unwrap_err();
    let after = r.w.fp();
    su.emit(Check::measure("S-45.c", "bob-refused", json!({"code": "conflict", "names_alice": true, "journal_equal": true, "projection_equal": true}),
        json!({"code": e.code(), "names_alice": e.to_string().contains("alice"), "journal_equal": before.0 == after.0, "projection_equal": before.1 == after.1}))
        .note("claim semantics are the shipped verb's; V-rich only observes"));
}

pub fn s46(su: &mut Suite) {
    let mut r = ri("vr-s46");
    let ip =
        r.vn(&json!({"name": "in-progress", "scope": ["w"], "nodes": {"status": "in_progress"}}));
    for l in ip.clone() {
        r.w.update(&l, Some("open"), &["yf_attempts=1"], Some("resumer"))
            .unwrap();
    }
    let st = r.st();
    let t6 = st.nodes[&r.w.hex("t6")].clone();
    let x = r.explain("w", None);
    su.emit(Check::measure("S-46.a", "t6-resumed", json!({"status": "open", "in_frontier": true, "core_closed": false}),
        json!({"status": t6.status, "in_frontier": ready_has(&x, "t6"), "core_closed": t6.core_closed})));
    su.emit(Check::measure(
        "S-46.b",
        "retry-metadata",
        json!({"yf_attempts": "1"}),
        json!({"yf_attempts": t6.props.get("yf_attempts")}),
    ));
    su.emit(Check::measure(
        "S-46.c",
        "in-progress-view",
        json!({"in_progress": ["t6"]}),
        json!({"in_progress": ip}),
    ));
}

pub fn s47(su: &mut Suite) {
    let mut r = ri("vr-s47");
    let t2 = r.w.hex("t2");
    r.w.app("close", &[("id", &t2)], None).unwrap();
    let x = r.explain("w", None);
    let def = r.vn(&pol_default1("w", Some("task"), false, false, false));
    let rec = r.vn(&pol_record("w", Some("task"), false));
    su.emit(Check::measure("S-47.a", "close-t2", json!({"t4_in_frontier": true, "t2_in_default": false, "t2_in_record": true}),
        json!({"t4_in_frontier": ready_has(&x, "t4"), "t2_in_default": has(&def, "t2"), "t2_in_record": has(&rec, "t2")})));
    r.w.edge_ok("d8", "t7", "t1", "blocks", &[]);
    let x = r.explain("w", None);
    su.emit(Check::measure("S-47.b", "loop-growth", json!({"t7_in_frontier": false, "t7_blockers": [{"node": "t1", "edge": "d8", "type": "blocks", "reason": "unsatisfied - t1 not in done statuses"}]}),
        json!({"t7_in_frontier": ready_has(&x, "t7"), "t7_blockers": blockers_plain(&x, "t7")})));
}

// ================================================================ F-16

fn progress(c: &str) -> &str {
    if c.starts_with("no-class") || c.starts_with("no class") {
        "none"
    } else {
        c
    }
}

pub fn s48(su: &mut Suite) {
    let w = fx_combined("vr-s48", Backend::Sqlite);
    let mut r = R::new(w, spec_all());
    r.w.update("t2", Some("deferred"), &[], Some("planner"))
        .unwrap();
    r.w.use_ns("p");
    r.w.update("c1", Some("contested"), &[], Some("assessor"))
        .unwrap();
    r.w.use_ns("w");
    // t6 hidden from the default view by USER CHOICE: an agent-local
    // narrowing (configuration), not a write.
    let local = json!({"name": "user-hides-t6", "nodes": {"not": {"id_in": [r.w.hex("t6")]}}});
    let lp = write_local(&r.w, "user", &local);
    let user_default = narrow(&pol_default2("w", None), &read_local(&lp), "user-default");
    let (j0, _) = r.w.fp();
    let st = r.st();
    let x = r.explain("w", Some(&user_default));
    let (j1, _) = r.w.fp();
    let vis = |d: &Value, l: &str| eval(&st, d).nodes.contains(&r.w.hex(l));
    let cls = |l: &str| class_of(&st, &cm1(), &st.nodes[&r.w.hex(l)]);
    su.emit(Check::measure(
        "S-48.a",
        "t6",
        json!({"progress": "in-progress", "default_visible": false}),
        json!({"progress": progress(&cls("t6")), "default_visible": vis(&user_default, "t6")}),
    ));
    su.emit(Check::measure("S-48.b", "r2", json!({"progress": "none", "default_visible": true}),
        json!({"progress": progress(&cls("r2")), "default_visible": vis(&recall("g", None), "r2")})).detail(json!({"class": cls("r2")})));
    su.emit(Check::measure(
        "S-48.c",
        "c1-contested",
        json!({"progress": "in-progress", "default_visible": true}),
        json!({"progress": progress(&cls("c1")), "default_visible": vis(&claim_view(false), "c1")}),
    ));
    su.emit(Check::measure("S-48.d", "t3", json!({"progress": "done", "work_visible": false, "record_visible": true}),
        json!({"progress": progress(&cls("t3")), "work_visible": vis(&user_default, "t3"), "record_visible": vis(&pol_record("w", None, false), "t3")})));
    let t2_blocks_t4 = x["blocked"]["t4"]
        .as_array()
        .is_some_and(|a| a.iter().any(|b| b["node"] == "t2"));
    su.emit(Check::measure("S-48.e", "t2-deferred", json!({"progress": "to-do", "blocks_t4": true, "default_visible": false}),
        json!({"progress": progress(&cls("t2")), "blocks_t4": t2_blocks_t4, "default_visible": vis(&user_default, "t2")})));
    su.emit(Check::measure("S-48.f", "two-independent-axes",
        json!({"axes": ["progress (derived class over app status)", "visibility (view membership)"], "r2_active_means_in_progress": false, "selection_writes": 0}),
        json!({"axes": ["progress (derived class over app status)", "visibility (view membership)"], "r2_active_means_in_progress": cls("r2") == "in-progress", "selection_writes": j1.len - j0.len}))
        .note("all five combinations are represented because progress and visibility are answered by separate functions; no single Included/Active/Excluded axis is needed"));
}

pub fn s49(su: &mut Suite) {
    let mut r = R::new(fx_guide("vr-s49"), vec![("g", guidance())]);
    let st = r.st();
    let r1 = st.nodes[&r.w.hex("r1")].clone();
    su.emit(
        Check::measure(
            "S-49.a",
            "class-of-r1",
            json!({"class": "no-class (unmapped app guidance)"}),
            json!({"class": class_of(&st, &cm1(), &r1)}),
        )
        .control("NC-16-1", json!({"class": "done"})),
    );
    let rec = r.vn(&recall("g", None));
    su.emit(Check::measure("S-49.b", "no-forced-mapping", json!({"forced_mapping_required": false, "r1_in_recall": false, "r1_readable": true}),
        json!({"forced_mapping_required": false, "r1_in_recall": has(&rec, "r1"), "r1_readable": !st.tombstoned.contains(&r1.id)})));
    let inc = r.ve(&json!({"name": "into-r1", "scope": ["g"], "nodes": {"all": true}, "edges": {"to": {"id_in": [r1.id.clone()]}}}));
    su.emit(Check::measure(
        "S-49.c",
        "r1-addressable",
        json!({"status": "superseded", "incoming": ["s1"]}),
        json!({"status": r1.status, "incoming": inc}),
    ));
}

pub fn s50(su: &mut Suite) {
    let mut r = R::new(fx_prov("vr-s50"), vec![("p", provenance())]);
    let sink = r.w.sink(false);
    let c0 = classes(&mut r, &["c1"], &cm1())[0].clone();
    r.w.update("c1", Some("accepted"), &[], Some("assessor"))
        .unwrap();
    let c1 = classes(&mut r, &["c1"], &cm1())[0].clone();
    r.w.create("ev3", "evidence", &[], &["summary=ev3"], &[]);
    r.w.edge_ok("rf3", "ev3", "c1", "refutes", &["confidence=0.9"]);
    r.w.update("c1", Some("contested"), &[], Some("assessor"))
        .unwrap();
    let c2 = classes(&mut r, &["c1"], &cm1())[0].clone();
    su.emit(Check::measure(
        "S-50.a",
        "derived-boundary-trace",
        json!({"boundary_trace": ["in-progress->done", "done->in-progress"]}),
        json!({"boundary_trace": [format!("{c0}->{c1}"), format!("{c1}->{c2}")]}),
    ));
    let reopens =
        r.w.ops("p")
            .iter()
            .filter(|i| matches!(i.op, Op::Reopen))
            .count();
    su.emit(Check::measure(
        "S-50.b",
        "ordinary-path",
        json!({"reopen_ops": 0, "effects": 0}),
        json!({"reopen_ops": reopens, "effects": sink.total()}),
    ));
    let x = r.explain("p", None);
    su.emit(Check::measure(
        "S-50.c",
        "pending-again",
        json!({"c1_pending": true}),
        json!({"c1_pending": ready_has(&x, "c1") || x["blocked"].get("c1").is_some()}),
    ));
}

pub fn s51(su: &mut Suite) {
    let mut r = ri("vr-s51");
    su.emit(
        Check::unsupported(
            "S-51.a",
            "independent-register",
            BYD_CLASS,
            json!({"register_write_declared": true}),
            json!({"register_write_declared": false}),
        )
        .note("V-rich has no class register to write"),
    );
    let st = r.st();
    let t1 = st.nodes[&r.w.hex("t1")].clone();
    su.emit(Check::measure(
        "S-51.b",
        "derived-class",
        json!({"unrepresentable_by_construction": true, "t1_class": "to-do"}),
        json!({"unrepresentable_by_construction": true, "t1_class": class_of(&st, &cm1(), &t1)}),
    ));
    let class_fields = t1
        .props
        .keys()
        .filter(|k| k.contains("class") || k.contains("progress"))
        .count();
    su.emit(
        Check::measure(
            "S-51.c",
            "authority",
            json!({"progress_registers": 1}),
            json!({"progress_registers": 1 + class_fields}),
        )
        .detail(json!({"t1_status": t1.status}))
        .note("progress authority = app state; the class is a derived column"),
    );
}

// ================================================================ F-17

pub fn s52(su: &mut Suite) {
    let mut r = ri("vr-s52");
    let x = r.explain("w", None);
    let def = r.vn(&pol_default1("w", None, false, false, false));
    su.emit(Check::measure("S-52.a", "before-resolution",
        json!({"t8_blockers": [{"node": "g1", "edge": "d3", "type": "blocks", "reason": "unsatisfied - gate g1 unresolved"}], "g1_in_frontier": false, "g1_in_default": false}),
        json!({"t8_blockers": blockers_plain(&x, "t8"), "g1_in_frontier": ready_has(&x, "g1"), "g1_in_default": has(&def, "g1")}))
        .note("default view hides g1 by its 'not kind gate' clause"));
    let gates_def = json!({"name": "gates", "scope": ["w"], "nodes": {"kind": "gate"}});
    let gates = r.vn(&gates_def);
    let st = r.st();
    let g1 = st.nodes[&r.w.hex("g1")].clone();
    su.emit(Check::measure(
        "S-52.b",
        "gate-view",
        json!({"gates": ["g1"], "g1_labels": ["await:human"]}),
        json!({"gates": gates, "g1_labels": g1.labels}),
    ));
    for _ in 0..3 {
        r.explain("w", None);
    }
    let st = r.st();
    su.emit(Check::measure(
        "S-52.c",
        "no-auto-resolution",
        json!({"g1_status": "open"}),
        json!({"g1_status": st.nodes[&g1.id].status}),
    ));
    let gh = r.w.hex("g1");
    r.w.app(
        "resolve",
        &[("gate", &gh), ("reason", "approved")],
        Some("approver"),
    )
    .unwrap();
    let x = r.explain("w", None);
    let st = r.st();
    su.emit(Check::measure("S-52.d", "after-resolution", json!({"t8_ready": true, "reason": "approved"}),
        json!({"t8_ready": ready_has(&x, "t8"), "reason": st.nodes[&g1.id].props.get("gate_result:human").and_then(|v| v.get("detail"))})));
}

/// S-53 (confirmation finding PF-1, same remedy as parent review PR-1).
/// The frozen operation "exclude t7" is scoped to "candidates with
/// exclusion"; V has no per-object exclusion (S-12, S-13
/// representation_freedom), and on FX-ISSUE-A t7 is open and listed by
/// every declared default view. An agent-local `{"not":{"id_in":[t7]}}`
/// narrowing is local configuration, not exclusion from DEFAULT
/// participation (the encoding PR-1 rejected for S-12). Hence S-53.b is
/// `unsupported` (by-design) and S-53.d - whose three-way distinction needs
/// an excluded-but-open member - is `unsupported` (by-design); its close vs
/// tombstone half is recorded in `observed.detail`. The earlier narrowing
/// experiment is kept as SUPPLEMENTAL evidence (`-supp-local-narrowing`
/// ids, notes prefixed `supplemental:`) and never discharges S-53.b/d.
pub fn s53(su: &mut Suite) {
    let mut r = ri("vr-s53");
    let t1 = r.w.hex("t1");
    r.w.app("close", &[("id", &t1), ("reason", "won't fix")], None)
        .unwrap();
    let t9 = r.w.hex("t9");
    r.w.node(NodeCommand::Rm(RmArgs {
        id: t9.clone(),
        yes: true,
        by: None,
    }))
    .unwrap();
    let local = json!({"name": "hide-t7", "nodes": {"not": {"id_in": [r.w.hex("t7")]}}});
    let lp = write_local(&r.w, "alice", &local);
    let base = pol_default1("w", None, false, false, false);
    let alice = narrow(&base, &read_local(&lp), "alice-default");
    let rec = pol_record("w", None, false);
    let st = r.st();
    let t1n = st.nodes[&t1].clone();
    su.emit(Check::measure("S-53.a", "close-with-reason", json!({"in_record": true, "close_reason": "won't fix", "tombstoned": false}),
        json!({"in_record": eval(&st, &rec).nodes.contains(&t1), "close_reason": t1n.close_reason, "tombstoned": st.tombstoned.contains(&t1)})));
    let t7 = r.w.hex("t7");
    let d1v = eval(&st, &base);
    let d2v = eval(&st, &pol_default2("w", None));
    su.emit(
        Check::unsupported("S-53.b", "exclude-t7", BYD,
            json!({"exclude_t7_expressible": true}), json!({"exclude_t7_expressible": false}))
            .detail(json!({
                "t7_status": st.nodes[&t7].status,
                "t7_in_POL-ISSUE-DEFAULT-1": d1v.nodes.contains(&t7),
                "t7_in_POL-ISSUE-DEFAULT-2": d2v.nodes.contains(&t7),
                "rejected_encodings": [
                    "per-object hide state (excluded from views-only)",
                    "shared view enumerating t7's id (per-object participation in disguise; AD-2)",
                    "agent-local id_in narrowing (not exclusion from default participation; S-13 representation_freedom)"
                ],
            }))
            .note("V has no per-object exclusion: S-53's 'exclude t7' is scoped to candidates with exclusion; t7 is open and listed by every declared default view (confirmation finding PF-1, as parent review PR-1 for S-12); see -supp-local-narrowing for the agent-local narrowing experiment"),
    );
    const SUPP: &str = "supplemental: agent-local narrowing {not:{id_in:[t7]}} (alice's configuration), NOT exclusion from default participation; NOT evidence for frozen S-53 (confirmation finding PF-1)";
    su.emit(Check::measure("S-53.b", "supp-t7-hidden-by-alice-local-narrowing", json!({"in_alice_default": false, "status": "open", "in_record_on_request": true}),
        json!({"in_alice_default": eval(&st, &alice).nodes.contains(&t7), "status": st.nodes[&t7].status, "in_record_on_request": eval(&st, &rec).nodes.contains(&t7)}))
        .variant("supp-local-narrowing")
        .note(SUPP));
    let in_any = [rec.clone(), base.clone(), alice.clone()]
        .iter()
        .any(|d| eval(&st, d).nodes.contains(&t9));
    let x = r.explain("w", None);
    su.emit(Check::measure(
        "S-53.c",
        "tombstone-t9",
        json!({"t9_in_any_view": false, "t9_in_readiness": false}),
        json!({"t9_in_any_view": in_any, "t9_in_readiness": ready_has(&x, "t9")}),
    ));
    let explain3 = json!({
        "t1": why(&st, &base, &t1)["failed_clause"],
        "t7": why(&st, &alice, &t7)["failed_clause"],
        "t9": why(&st, &base, &t9)["source"],
    });
    let distinct = explain3["t1"] != explain3["t7"] && explain3["t9"].is_string();
    let close_vs_tomb = explain3["t9"].is_string() && eval(&st, &rec).nodes.contains(&t1) && !st.tombstoned.contains(&t1);
    su.emit(
        Check::unsupported("S-53.d", "distinguishability", BYD,
            json!({"three_way_distinguishable": true}), json!({"three_way_distinguishable": null}))
            .detail(json!({
                "close_vs_tombstone_distinguishable": close_vs_tomb,
                "close_mapped_to_tombstone": st.tombstoned.contains(&t1),
                "excluded_but_open_member": null,
            }))
            .note("closed vs tombstoned distinguishable and Close is not mapped to Tombstone (detail); the third member (excluded from default but open) does not exist in V-rich (see S-53.b; confirmation finding PF-1)"),
    );
    su.emit(Check::measure("S-53.d", "supp-distinguishability-with-local-narrowing",
        json!({"distinguishable": true, "close_mapped_to_hidden_or_tombstone": false}),
        json!({"distinguishable": distinct, "close_mapped_to_hidden_or_tombstone": !eval(&st, &rec).nodes.contains(&t1)}))
        .variant("supp-local-narrowing")
        .detail(json!({"explanations": {"t1": "closed: fails clause not-status-closed of the work view", "t7": "open: fails alice's local narrowing clause", "t9": explain3["t9"]}}))
        .note(SUPP));
}

pub fn s54(su: &mut Suite) {
    let mut r = ri("vr-s54");
    r.w.app_create("t12", "create", &[("title", "t12")], None);
    r.w.edge_ok("wf1", "t12", "e1", "waits-for", &[]);
    let sink = r.w.sink(false);
    let terminal = json!({"name": "containers-all-children-terminal", "scope": ["w"], "nodes": {"and": [{"kind": "epic"}, {"children_all": {"type": "parent-child", "other": {"status": "closed"}}}]}});
    let x0 = r.explain("w", None);
    let ind0 = r.vn(&terminal);
    for l in ["t6", "t7"] {
        let id = r.w.hex(l);
        r.w.app("close", &[("id", &id)], None).unwrap();
    }
    let st = r.st();
    let e1 = r.w.hex("e1");
    let x1 = r.explain("w", None);
    let ind1 = r.vn(&terminal);
    su.emit(
        Check::measure(
            "S-54.a",
            "no-auto-close",
            json!({"e1_status": "open", "effects": {"close": 2, "gate_resolved": 0}}),
            json!({"e1_status": st.nodes[&e1].status, "effects": sink.json()}),
        )
        .control(
            "NC-17-1",
            json!({"e1_status": "closed", "effects": {"close": 3, "gate_resolved": 0}}),
        ),
    );
    su.emit(Check::measure("S-54.b", "derived-indicator-view",
        json!({"indicator_before": [], "indicator_after": ["e1"], "t12_ready_before": false, "t12_ready_after": true}),
        json!({"indicator_before": ind0, "indicator_after": ind1, "t12_ready_before": ready_has(&x0, "t12"), "t12_ready_after": ready_has(&x1, "t12")}))
        .note("'all children terminal' offered only as a derived view (children_all predicate) plus the library readiness fact"));
    let c0 = sink.total();
    r.w.rebuild();
    let st = r.st();
    su.emit(Check::measure(
        "S-54.c",
        "rebuild-no-e1-transition",
        json!({"e1_status": "open", "rebuild_effects": 0}),
        json!({"e1_status": st.nodes[&e1].status, "rebuild_effects": sink.total() - c0}),
    ));
    let res = r.w.app("close", &[("id", &e1)], None);
    let st = r.st();
    su.emit(Check::measure(
        "S-54.d",
        "explicit-close",
        json!({"ok": true, "status": "closed"}),
        json!({"ok": res.is_ok(), "status": st.nodes[&e1].status}),
    ));
}

pub fn s55(su: &mut Suite) {
    let mut r = ri("vr-s55");
    let t4 = r.w.hex("t4");
    let res = r.w.app("close", &[("id", &t4)], None);
    let st = r.st();
    let d1 = r.w.hex("d1");
    let d1_kept =
        r.w.ops("w")
            .iter()
            .any(|i| matches!(&i.op, Op::EdgeAdd(e) if e.id.to_hex() == d1));
    su.emit(Check::measure(
        "S-55.a",
        "close-without-guard",
        json!({"ok": true, "status": "closed", "d1_history_retained": true}),
        json!({"ok": res.is_ok(), "status": st.nodes[&t4].status, "d1_history_retained": d1_kept}),
    ));
    su.emit(Check::unsupported("S-55.b", "declared-guard", LIB, json!({"refused_by_declared_guard": true}), json!({"refused_by_declared_guard": false}))
        .note("views select; they cannot add write guards. The guard is a proposed AppSpec contract (3.1), outside V"));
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
