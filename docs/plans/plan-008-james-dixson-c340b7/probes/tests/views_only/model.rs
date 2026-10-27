//! V-rich CANDIDATE MODEL (layer `candidate-model`). Plan-008 Issue 2.1.
//!
//! Views-only selection with explicitly PROPOSED richer predicates,
//! evaluated as a PURE FUNCTION of authoritative app state read from a real
//! pim store's projection. Nothing in this module writes anything: it takes
//! `&Projection` / `&St` and returns values. In particular it never writes a
//! lifecycle/workflow field or any per-object hide/participation field
//! (execution brief rule 4; plan-006 A1 is NOT reused).
//!
//! PROPOSED (not shipped) capabilities modelled here:
//!
//! * node predicates with negation (`not`), status/kind sets (`status_in`,
//!   `kind_in`), label and label-prefix predicates, app-identity (`app`
//!   creation stamp) and namespace predicates, explicit id sets (used only
//!   in AGENT-LOCAL narrowing), undeclared-kind / undeclared-status
//!   predicates, and edge-neighbourhood predicates (`has_edge`,
//!   `children_all`);
//! * edge predicates (edge type / type sets, spec-declared `blocking`,
//!   endpoint predicates `from` / `to`, `cross_ns`, `endpoints_visible`);
//! * mixed-app scope (a view may span several namespaces);
//! * local narrowing = composition of a local view with a default view
//!   ([`narrow`]); view definitions are JSON configuration objects that can
//!   be persisted as explicit configuration (agent-local file or a shared
//!   `view-def` config node), never as fields of domain records;
//! * a readiness EXPLANATION shape ([`explain`]) that adds real edge ids,
//!   blocker reason text, eligibility reasons, the interpretation used and
//!   undeclared-kind diagnostics on top of the SHIPPED library's
//!   `readiness_with` (V owns no satisfaction engine: ready/blocked/blockers
//!   come from the library unchanged; views never feed into readiness);
//! * a derived progress-class COLUMN computed from app status by a declared
//!   mapping (CM-1/CM-2 as configuration) - a view over state, not a stored
//!   class and not a claim that classes are universal.
//!
//! MIT, James Dixson.

#![allow(dead_code)]

use std::collections::{BTreeMap, BTreeSet};

use pim_core::appspec::ReadinessRole;
use pim_core::appspec::readiness::{gate_resolved, readiness_with};
use pim_core::{AppSpec, Namespace, NodeId, Projection};
use serde_json::{Map, Value, json};

/// How app state is read.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Interp {
    /// The library's effective status (core close register outranks
    /// `props.status`), i.e. the shipped authoritative reading.
    Effective,
    /// `props.status` only (core open/closed register ignored); used for the
    /// legacy-fixture interpretation (S-38/S-39).
    AppStatus,
}

impl Interp {
    pub fn name(self) -> &'static str {
        match self {
            Interp::Effective => "effective-status (library AppSpec::effective_status)",
            Interp::AppStatus => "app-status-only (props.status; core register ignored)",
        }
    }
}

/// One live (non-tombstoned) node of authoritative state.
#[derive(Clone, Debug)]
pub struct NodeRec {
    pub id: String,
    pub ns: String,
    pub kind: String,
    /// Status under the snapshot's [`Interp`].
    pub status: String,
    /// Library effective status.
    pub eff: String,
    /// `props.status` if present.
    pub app_status: Option<String>,
    /// Core register says closed.
    pub core_closed: bool,
    pub labels: BTreeSet<String>,
    pub props: Map<String, Value>,
    pub close_reason: Option<String>,
}

/// One edge whose `from` node is live.
#[derive(Clone, Debug)]
pub struct EdgeRec {
    pub id: String,
    pub from: String,
    pub to: String,
    pub ty: String,
    pub props: Value,
    pub from_ns: String,
    /// Namespace of `to`, None if `to` is absent from the projection.
    pub to_ns: Option<String>,
}

/// Snapshot of authoritative app state (read-only).
pub struct St {
    pub nodes: BTreeMap<String, NodeRec>,
    pub edges: BTreeMap<String, EdgeRec>,
    /// Existence-removed node ids (never visible in any view).
    pub tombstoned: BTreeSet<String>,
    /// Namespace -> bound AppSpec (absent = unbound / generic).
    pub specs: BTreeMap<String, AppSpec>,
    pub interp: Interp,
}

impl St {
    /// Read a snapshot from a projection. `specs` names the AppSpec bound
    /// to each namespace (the probe supplies the same spec text the store
    /// was bound with).
    pub fn read(p: &Projection, specs: &[(&str, AppSpec)], interp: Interp) -> St {
        let mut nodes = BTreeMap::new();
        let mut tomb = BTreeSet::new();
        let mut edges = BTreeMap::new();
        for n in p.nodes() {
            let id = n.id.to_hex();
            if n.tombstoned {
                tomb.insert(id);
                continue;
            }
            let eff = AppSpec::effective_status(n).to_string();
            let app_status = n
                .props
                .get("status")
                .and_then(Value::as_str)
                .map(String::from);
            let status = match interp {
                Interp::Effective => eff.clone(),
                Interp::AppStatus => app_status.clone().unwrap_or_else(|| "(unset)".into()),
            };
            let props: Map<String, Value> = n
                .props
                .iter()
                .map(|(k, v)| (k.clone(), v.clone()))
                .collect();
            nodes.insert(
                id.clone(),
                NodeRec {
                    id: id.clone(),
                    ns: n.ns.as_str().to_string(),
                    kind: n.kind.clone(),
                    status,
                    eff,
                    app_status,
                    core_closed: n.status == "closed",
                    labels: n.labels.clone(),
                    props,
                    close_reason: n.close_reason.clone(),
                },
            );
            for e in &n.edges_out {
                edges.insert(
                    e.id.to_hex(),
                    EdgeRec {
                        id: e.id.to_hex(),
                        from: e.from.to_hex(),
                        to: e.to.to_hex(),
                        ty: e.ty.clone(),
                        props: serde_json::to_value(&e.props).unwrap(),
                        from_ns: n.ns.as_str().to_string(),
                        to_ns: p.get(&e.to).map(|t| t.ns.as_str().to_string()),
                    },
                );
            }
        }
        St {
            nodes,
            edges,
            tombstoned: tomb,
            specs: specs
                .iter()
                .map(|(n, s)| (n.to_string(), s.clone()))
                .collect(),
            interp,
        }
    }

    fn spec(&self, ns: &str) -> Option<&AppSpec> {
        self.specs.get(ns)
    }

    fn kind_declared(&self, n: &NodeRec) -> Option<bool> {
        self.spec(&n.ns)
            .map(|s| s.kinds.iter().any(|k| k.name == n.kind))
    }

    fn status_declared(&self, n: &NodeRec) -> Option<bool> {
        self.spec(&n.ns).map(|s| {
            s.kinds
                .iter()
                .find(|k| k.name == n.kind)
                .is_some_and(|k| k.statuses.iter().any(|x| x == &n.status))
        })
    }
}

// ================================================================ views

/// Result of evaluating one view definition.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ViewOut {
    pub name: String,
    pub nodes: BTreeSet<String>,
    pub edges: BTreeSet<String>,
    /// Deterministic diagnostics (canonical JSON strings, sorted).
    pub diags: BTreeSet<String>,
}

fn strs(v: &Value) -> Vec<String> {
    v.as_array()
        .unwrap_or_else(|| panic!("expected array: {v}"))
        .iter()
        .map(|x| x.as_str().unwrap().to_string())
        .collect()
}

fn in_scope(def: &Value, n: &NodeRec) -> bool {
    match &def["scope"] {
        Value::String(s) if s == "all" => true,
        Value::Array(_) => strs(&def["scope"]).contains(&n.ns),
        other => panic!("view scope must be \"all\" or [ns]: {other}"),
    }
}

/// Evaluate a node predicate.
pub fn np(st: &St, n: &NodeRec, p: &Value) -> bool {
    let o = p
        .as_object()
        .unwrap_or_else(|| panic!("node predicate must be an object: {p}"));
    assert_eq!(o.len(), 1, "one key per predicate: {p}");
    let (k, v) = o.iter().next().unwrap();
    match k.as_str() {
        "all" => true,
        "kind" => n.kind == v.as_str().unwrap(),
        "kind_in" => strs(v).contains(&n.kind),
        "status" => n.status == v.as_str().unwrap(),
        "status_in" => strs(v).contains(&n.status),
        "label" => n.labels.contains(v.as_str().unwrap()),
        "label_prefix" => n.labels.iter().any(|l| l.starts_with(v.as_str().unwrap())),
        "app" => n.props.get("app").and_then(Value::as_str) == v.as_str(),
        "ns" => n.ns == v.as_str().unwrap(),
        "id_in" => strs(v).contains(&n.id),
        "undeclared_kind" => st.kind_declared(n) == Some(false),
        "undeclared_status" => {
            st.kind_declared(n) == Some(true) && st.status_declared(n) == Some(false)
        }
        "not" => !np(st, n, v),
        "and" => v.as_array().unwrap().iter().all(|x| np(st, n, x)),
        "or" => v.as_array().unwrap().iter().any(|x| np(st, n, x)),
        // Some edge of type `type` in direction `dir` whose other endpoint
        // satisfies `other`.
        "has_edge" => st.edges.values().any(|e| {
            let (mine, other) = match v["dir"].as_str().unwrap() {
                "out" => (&e.from, &e.to),
                "in" => (&e.to, &e.from),
                d => panic!("dir {d}"),
            };
            mine == &n.id
                && e.ty == v["type"].as_str().unwrap()
                && st.nodes.get(other).is_some_and(|o| np(st, o, &v["other"]))
        }),
        // Derived container indicator: at least one incoming `type` edge and
        // every child (edge `from`) satisfies `other` (tombstoned children
        // count as satisfying: existence removed).
        "children_all" => {
            let kids: Vec<&EdgeRec> = st
                .edges
                .values()
                .filter(|e| e.to == n.id && e.ty == v["type"].as_str().unwrap())
                .collect();
            !kids.is_empty()
                && kids
                    .iter()
                    .all(|e| st.nodes.get(&e.from).is_none_or(|c| np(st, c, &v["other"])))
        }
        other => panic!("unknown node predicate {other}"),
    }
}

/// Evaluate an edge predicate (`vis` = the view's visible node set).
pub fn ep(st: &St, e: &EdgeRec, p: &Value, vis: &BTreeSet<String>) -> bool {
    let o = p
        .as_object()
        .unwrap_or_else(|| panic!("edge predicate must be an object: {p}"));
    assert_eq!(o.len(), 1, "one key per predicate: {p}");
    let (k, v) = o.iter().next().unwrap();
    match k.as_str() {
        "all" => true,
        "none" => false,
        "type" => e.ty == v.as_str().unwrap(),
        "type_in" => strs(v).contains(&e.ty),
        "blocking" => st
            .spec(&e.from_ns)
            .is_some_and(|s| s.edge_types.iter().any(|t| t.name == e.ty && t.blocking)),
        "cross_ns" => e.to_ns.as_deref() != Some(e.from_ns.as_str()),
        "from" => st.nodes.get(&e.from).is_some_and(|n| np(st, n, v)),
        "to" => st.nodes.get(&e.to).is_some_and(|n| np(st, n, v)),
        "endpoints_visible" => vis.contains(&e.from) && vis.contains(&e.to),
        "not" => !ep(st, e, v, vis),
        "and" => v.as_array().unwrap().iter().all(|x| ep(st, e, x, vis)),
        "or" => v.as_array().unwrap().iter().any(|x| ep(st, e, x, vis)),
        other => panic!("unknown edge predicate {other}"),
    }
}

/// Evaluate view definition `def` = `{"name", "scope", "nodes", "edges"}`.
/// Tombstoned (existence-removed) nodes are never visible; a view cannot
/// resurrect them.
pub fn eval(st: &St, def: &Value) -> ViewOut {
    let name = def["name"].as_str().unwrap_or("?").to_string();
    let mut nodes = BTreeSet::new();
    let mut diags = BTreeSet::new();
    let mut scoped_ns = BTreeSet::new();
    for n in st.nodes.values() {
        if !in_scope(def, n) {
            continue;
        }
        scoped_ns.insert(n.ns.clone());
        if np(st, n, &def["nodes"]) {
            nodes.insert(n.id.clone());
            if st.kind_declared(n) == Some(false) {
                diags.insert(canonical_s(
                    &json!({"node": n.id, "diag": "kind not declared by bound spec (unmapped)"}),
                ));
            } else if st.status_declared(n) == Some(false) {
                diags.insert(canonical_s(
                    &json!({"node": n.id, "diag": "status not declared by current spec"}),
                ));
            }
            if let Some(d) = legacy_divergence(n) {
                diags.insert(canonical_s(&json!({"node": n.id, "diag": d})));
            }
        }
    }
    for s in scoped_ns {
        if st.spec(&s).is_none() {
            diags.insert(canonical_s(&json!({"ns": s, "diag": "unbound namespace: no spec, no completion-based clause applies"})));
        }
    }
    let edp = def.get("edges").cloned().unwrap_or(json!({"all": true}));
    let edges = st
        .edges
        .values()
        .filter(|e| {
            st.nodes.get(&e.from).is_some_and(|n| in_scope(def, n)) && ep(st, e, &edp, &nodes)
        })
        .map(|e| e.id.clone())
        .collect();
    ViewOut {
        name,
        nodes,
        edges,
        diags,
    }
}

fn canonical_s(v: &Value) -> String {
    pim_plan008_probes::canonical(v)
}

/// Core register and `props.status` disagree (legacy dual state).
pub fn legacy_divergence(n: &NodeRec) -> Option<String> {
    match (&n.app_status, n.core_closed) {
        (Some(s), true) if s != "closed" => Some(format!(
            "legacy divergence: core closed while props.status={s}"
        )),
        (Some(s), false) if s == "closed" => {
            Some("legacy divergence: props.status=closed while core open".into())
        }
        _ => None,
    }
}

/// Local narrowing: compose `local` (a view fragment with `nodes`/`edges`)
/// with `base`. Pure composition of two configuration objects.
pub fn narrow(base: &Value, local: &Value, name: &str) -> Value {
    json!({
        "name": name,
        "scope": base["scope"],
        "composed_from": [base["name"], local["name"]],
        "nodes": {"and": [base["nodes"], local.get("nodes").cloned().unwrap_or(json!({"all": true}))]},
        "edges": {"and": [base.get("edges").cloned().unwrap_or(json!({"all": true})), local.get("edges").cloned().unwrap_or(json!({"all": true}))]},
    })
}

/// Why `id` is or is not a member of the view: the first failing top-level
/// clause of an `and` node predicate.
pub fn why(st: &St, def: &Value, id: &str) -> Value {
    let Some(n) = st.nodes.get(id) else {
        return if st.tombstoned.contains(id) {
            json!({"member": false, "source": "existence-removed (tombstoned); no view can show it"})
        } else {
            json!({"member": false, "source": "absent from state"})
        };
    };
    if !in_scope(def, n) {
        return json!({"member": false, "source": "out of view scope"});
    }
    let p = &def["nodes"];
    let member = np(st, n, p);
    let failed: Option<Value> = match p.get("and") {
        Some(Value::Array(cl)) => cl.iter().find(|c| !np(st, n, c)).cloned(),
        _ if !member => Some(p.clone()),
        _ => None,
    };
    json!({
        "member": member,
        "source": format!("view-default:{}", def["name"].as_str().unwrap_or("?")),
        "failed_clause": failed,
    })
}

// ================================================================ readiness explanation

/// V-rich readiness explanation over the SHIPPED library readiness
/// (`readiness_with` + default gate predicate). Ready / blocked / blockers
/// are the library's, unchanged. The model adds (PROPOSED explanation
/// shape): real edge ids resolved from state, reason text, eligibility
/// reasons, undeclared-kind diagnostics and the interpretation used. When
/// `view` is given, the node lists are restricted to visible nodes but
/// blockers are NEVER filtered (a hidden blocker is flagged
/// `hidden_in_view`).
pub fn explain(
    st: &St,
    spec: &AppSpec,
    p: &Projection,
    space: &str,
    view: Option<&ViewOut>,
) -> Value {
    let rep = readiness_with(spec, p, &Namespace::new(space), &gate_resolved);
    let mut ready = BTreeSet::new();
    let mut blocked = BTreeMap::new();
    let mut inel = BTreeMap::new();
    let mut diags = BTreeSet::new();
    let visible = |id: &str| view.is_none_or(|v| v.nodes.contains(id));
    for nr in rep.nodes.values() {
        let id = nr.id.to_hex();
        if !visible(&id) {
            continue;
        }
        if !spec.kinds.iter().any(|k| k.name == nr.kind) {
            diags.insert(canonical_s(&json!({"node": id, "diag": format!("kind {} not declared by {}@{}; library readiness applies no kind check (treated as eligible)", nr.kind, spec.app.name, spec.app.version)})));
        }
        if nr.ready {
            ready.insert(id.clone());
        } else if !nr.blocked {
            let reason = if spec.readiness.exclude_kinds.contains(&nr.kind) {
                format!("kind {} excluded", nr.kind)
            } else {
                format!("status {} not actionable", nr.status)
            };
            inel.insert(id.clone(), reason);
        }
        if nr.blocked {
            let mut bs = BTreeSet::new();
            for b in &nr.blockers {
                let other = b.node.to_hex();
                let (f, t) = match b.role {
                    ReadinessRole::Blocker => (other.clone(), id.clone()),
                    ReadinessRole::Children => {
                        (id.clone(), b.via.map(|v| v.to_hex()).unwrap_or_default())
                    }
                    _ => (id.clone(), other.clone()),
                };
                let eids: Vec<String> = st
                    .edges
                    .values()
                    .filter(|e| e.from == f && e.to == t && e.ty == b.edge_type)
                    .map(|e| e.id.clone())
                    .collect();
                let reason = blocker_reason(st, spec, p, &b.node, b.role);
                bs.insert(canonical_s(&json!({
                    "node": other,
                    "edges": eids,
                    "type": b.edge_type,
                    "role": format!("{:?}", b.role).to_lowercase(),
                    "reason": reason,
                    "hidden_in_view": view.is_some_and(|v| !v.nodes.contains(&other)),
                })));
            }
            blocked.insert(id.clone(), bs);
        }
    }
    json!({
        "interpretation": format!("source-spec {}@{} via library readiness_with over namespace {} ({})", spec.app.name, spec.app.version, space, st.interp.name()),
        "ready": ready,
        "blocked": blocked,
        "ineligible": inel,
        "diagnostics": diags,
        "cycles": rep.cycles.iter().map(|c| c.to_hex()).collect::<Vec<_>>(),
    })
}

fn blocker_reason(
    st: &St,
    spec: &AppSpec,
    p: &Projection,
    b: &NodeId,
    role: ReadinessRole,
) -> String {
    let hex = b.to_hex();
    let Some(n) = p.get(b) else {
        return "unsatisfied - {node} absent from state".into();
    };
    let _ = st;
    if role == ReadinessRole::Parent {
        return "parent {node} is itself blocked".into();
    }
    let r = &spec.readiness;
    let is_gate =
        r.gate_kinds.contains(&n.kind) || n.labels.iter().any(|l| r.gate_labels.contains(l));
    let _ = hex;
    if is_gate
        && !gate_resolved(n)
        && !r
            .done_statuses
            .iter()
            .any(|s| s == AppSpec::effective_status(n))
    {
        "unsatisfied - gate {node} unresolved".into()
    } else {
        "unsatisfied - {node} not in done statuses".into()
    }
}

// ================================================================ derived class column

/// Derived progress class of `n` under a declared class mapping `cm`
/// (`{app: {kind|"*": {status: class}}}`) using the app bound to its
/// namespace. Unbound -> "no class / unbound"; app absent from the mapping
/// -> "no-class (unmapped app <name>)". A view-layer derived column, not a
/// stored register.
pub fn class_of(st: &St, cm: &Value, n: &NodeRec) -> String {
    let Some(spec) = st.spec(&n.ns) else {
        return "no class / unbound".into();
    };
    let app = &spec.app.name;
    let Some(m) = cm.get(app.as_str()) else {
        return format!("no-class (unmapped app {app})");
    };
    let row = m.get(n.kind.as_str()).or_else(|| m.get("*"));
    match row
        .and_then(|r| r.get(n.status.as_str()))
        .and_then(Value::as_str)
    {
        Some(c) => c.to_string(),
        None => format!("no-class (unmapped status {})", n.status),
    }
}

/// CM-1 (scenarios.json policies) as configuration.
pub fn cm1() -> Value {
    json!({
        "issue": {"*": {"open": "to-do", "blocked": "to-do", "deferred": "to-do", "in_progress": "in-progress", "closed": "done"}},
        "provenance": {
            "claim": {"proposed": "in-progress", "contested": "in-progress", "accepted": "done", "retracted": "done"},
            "source": {"open": "to-do", "closed": "done"},
            "evidence": {"open": "to-do", "closed": "done"}
        }
    })
}

/// CM-2: as CM-1 but blocked -> in-progress and review -> in-progress.
pub fn cm2() -> Value {
    json!({
        "issue": {"*": {"open": "to-do", "blocked": "in-progress", "review": "in-progress", "deferred": "to-do", "in_progress": "in-progress", "closed": "done"}},
        "provenance": cm1()["provenance"].clone(),
    })
}

// ================================================================ declared views (configuration)

/// POL-ISSUE-DEFAULT-1 as three independently toggleable clauses, scoped to
/// namespace `space`, optionally restricted to `kind`.
pub fn pol_default1(
    space: &str,
    kind: Option<&str>,
    inc_closed: bool,
    inc_gates: bool,
    inc_eph: bool,
) -> Value {
    let mut cl = vec![];
    if let Some(k) = kind {
        cl.push(json!({"kind": k}));
    }
    if !inc_closed {
        cl.push(json!({"not": {"status": "closed"}}));
    }
    if !inc_gates {
        cl.push(json!({"not": {"kind": "gate"}}));
    }
    if !inc_eph {
        cl.push(json!({"not": {"label": "wisp"}}));
    }
    cl.push(json!({"all": true}));
    json!({"name": "work", "policy": "POL-ISSUE-DEFAULT-1", "scope": [space], "nodes": {"and": cl}, "edges": {"all": true}})
}

/// POL-ISSUE-DEFAULT-2 = POL-ISSUE-DEFAULT-1 + hide effective-status
/// deferred (domain deferral).
pub fn pol_default2(space: &str, kind: Option<&str>) -> Value {
    let mut d = pol_default1(space, kind, false, false, false);
    d["policy"] = json!("POL-ISSUE-DEFAULT-2");
    d["nodes"]["and"]
        .as_array_mut()
        .unwrap()
        .insert(0, json!({"not": {"status": "deferred"}}));
    d
}

/// POL-ISSUE-RECORD-1: all non-tombstoned nodes regardless of completion;
/// ephemeral only on request.
pub fn pol_record(space: &str, kind: Option<&str>, inc_eph: bool) -> Value {
    let mut cl = vec![];
    if let Some(k) = kind {
        cl.push(json!({"kind": k}));
    }
    if !inc_eph {
        cl.push(json!({"not": {"label": "wisp"}}));
    }
    cl.push(json!({"all": true}));
    json!({"name": "record", "policy": "POL-ISSUE-RECORD-1", "scope": [space], "nodes": {"and": cl}, "edges": {"all": true}})
}

/// Planning-graph view: spec-declared blocking edges only.
pub fn planning(space: &str) -> Value {
    json!({"name": "planning", "scope": [space], "nodes": {"all": true}, "edges": {"blocking": true}})
}

/// Provenance-trail view: discovered-from edges only.
pub fn trail(space: &str) -> Value {
    json!({"name": "provenance-trail", "scope": [space], "nodes": {"all": true}, "edges": {"type": "discovered-from"}})
}

/// Work-queue eligibility (POL-ISSUE-ELIG-1) as a view over nodes:
/// containers (kind epic) are not work-queue items.
pub fn elig(space: &str) -> Value {
    json!({"name": "work-queue", "policy": "POL-ISSUE-ELIG-1", "scope": [space], "nodes": {"not": {"kind": "epic"}}, "edges": {"all": true}})
}

/// Guidance recall view (the shipped `recall` filter re-expressed).
pub fn recall(space: &str, scope_label: Option<&str>) -> Value {
    let mut cl = vec![json!({"status": "active"})];
    if let Some(s) = scope_label {
        cl.push(json!({"label": format!("scope:{s}")}));
    }
    json!({"name": "recall", "scope": [space], "nodes": {"and": cl}, "edges": {"all": true}})
}
