//! NEUTRAL helpers shared by the P and D models of the participation suite
//! (Issue 2.2). Nothing here assigns, reads or presupposes participation
//! (execution brief rule 5):
//!
//! * [`Snap`] - a read-only snapshot of authoritative state from a real
//!   store's projection (adapted from the V-rich `St::read` in
//!   `probes/tests/views_only/model.rs`, commit 9e2a271: same fields minus
//!   the interpretation switch; tombstoned nodes are KEPT and flagged).
//! * [`Pol`] - the app-declared VIEW clauses of POL-ISSUE-DEFAULT-1/-2 and
//!   POL-ISSUE-RECORD-1 (scenarios.json `policies`) as pure per-node tests.
//!   These are view policy, not participation; each candidate decides on
//!   its own how its participation composes with them (`p_model::listing`,
//!   `d_model::listing`).
//! * [`explain`] - a readiness EXPLANATION over the SHIPPED
//!   `readiness_with` (ready / blocked / blockers come from the library
//!   unchanged; this adds real edge labels, reason text, eligibility
//!   reasons, undeclared-kind diagnostics and the interpretation used).
//!   Adapted from V-rich `model::explain` / `blocker_reason` (same commit);
//!   participation never feeds it.
//!
//! MIT, James Dixson.

#![allow(dead_code)]

use std::collections::{BTreeMap, BTreeSet};

use pim_core::appspec::ReadinessRole;
use pim_core::appspec::readiness::{gate_resolved, readiness_with};
use pim_core::{AppSpec, Namespace, NodeId, Projection};
use serde_json::{Map, Value, json};

use crate::fixture::W;

/// One node of authoritative state (tombstoned nodes included, flagged).
#[derive(Clone, Debug)]
pub struct NodeRec {
    pub id: String,
    pub ns: String,
    pub kind: String,
    /// Library effective status (core close register outranks props.status).
    pub eff: String,
    /// `props.status` if present.
    pub app_status: Option<String>,
    pub core_closed: bool,
    pub labels: BTreeSet<String>,
    pub props: Map<String, Value>,
    pub close_reason: Option<String>,
    pub tombstoned: bool,
}

/// One edge whose `from` node is in the projection.
#[derive(Clone, Debug)]
pub struct EdgeRec {
    pub id: String,
    pub from: String,
    pub to: String,
    pub ty: String,
    pub props: Value,
    pub from_ns: String,
    pub to_ns: Option<String>,
}

/// Read-only snapshot.
#[derive(Clone, Debug)]
pub struct Snap {
    pub nodes: BTreeMap<String, NodeRec>,
    pub edges: BTreeMap<String, EdgeRec>,
}

impl Snap {
    pub fn read(p: &Projection) -> Snap {
        let mut nodes = BTreeMap::new();
        let mut edges = BTreeMap::new();
        for n in p.nodes() {
            let id = n.id.to_hex();
            nodes.insert(
                id.clone(),
                NodeRec {
                    id: id.clone(),
                    ns: n.ns.as_str().to_string(),
                    kind: n.kind.clone(),
                    eff: AppSpec::effective_status(n).to_string(),
                    app_status: n
                        .props
                        .get("status")
                        .and_then(Value::as_str)
                        .map(String::from),
                    core_closed: n.status == "closed",
                    labels: n.labels.clone(),
                    props: n
                        .props
                        .iter()
                        .map(|(k, v)| (k.clone(), v.clone()))
                        .collect(),
                    close_reason: n.close_reason.clone(),
                    tombstoned: n.tombstoned,
                },
            );
            if n.tombstoned {
                continue;
            }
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
        Snap { nodes, edges }
    }

    /// Live (non-tombstoned) node.
    pub fn live(&self, id: &str) -> Option<&NodeRec> {
        self.nodes.get(id).filter(|n| !n.tombstoned)
    }

    /// Edges incident to `id` (either endpoint).
    pub fn incident(&self, id: &str) -> Vec<&EdgeRec> {
        self.edges
            .values()
            .filter(|e| e.from == id || e.to == id)
            .collect()
    }
}

/// Spec bound to a namespace: (label of the spec hash, the spec, the
/// candidate-D mapping id declared with it). P ignores the mapping id.
pub type Binds = BTreeMap<String, (String, AppSpec, String)>;

// ================================================================ POL view clauses

/// The declared VIEW policy clauses (scenarios.json policies). `record`
/// selects POL-ISSUE-RECORD-1 (only the ephemeral clause applies).
#[derive(Clone, Debug)]
pub struct Pol {
    pub name: &'static str,
    pub scope: Vec<String>,
    pub kind: Option<String>,
    pub hide_closed: bool,
    pub hide_gates: bool,
    pub hide_eph: bool,
    pub hide_deferred: bool,
    pub record: bool,
}

impl Pol {
    /// POL-ISSUE-DEFAULT-1 with its three independently overridable clauses.
    pub fn default1(
        space: &str,
        kind: Option<&str>,
        inc_closed: bool,
        inc_gates: bool,
        inc_eph: bool,
    ) -> Pol {
        Pol {
            name: "POL-ISSUE-DEFAULT-1",
            scope: vec![space.into()],
            kind: kind.map(String::from),
            hide_closed: !inc_closed,
            hide_gates: !inc_gates,
            hide_eph: !inc_eph,
            hide_deferred: false,
            record: false,
        }
    }
    /// POL-ISSUE-DEFAULT-2 = DEFAULT-1 + hide effective-status deferred.
    pub fn default2(space: &str, kind: Option<&str>) -> Pol {
        Pol {
            name: "POL-ISSUE-DEFAULT-2",
            hide_deferred: true,
            ..Pol::default1(space, kind, false, false, false)
        }
    }
    /// POL-ISSUE-RECORD-1 (ephemeral only on request).
    pub fn record(space: &str, kind: Option<&str>, inc_eph: bool) -> Pol {
        Pol {
            name: "POL-ISSUE-RECORD-1",
            scope: vec![space.into()],
            kind: kind.map(String::from),
            hide_closed: false,
            hide_gates: false,
            hide_eph: !inc_eph,
            hide_deferred: false,
            record: true,
        }
    }
    /// A generic default listing (no completion clauses), e.g. claims or an
    /// unbound namespace; ephemeral hidden unless requested.
    pub fn plain(name: &'static str, space: &str, kind: Option<&str>, inc_eph: bool) -> Pol {
        Pol {
            name,
            scope: vec![space.into()],
            kind: kind.map(String::from),
            hide_closed: false,
            hide_gates: false,
            hide_eph: !inc_eph,
            hide_deferred: false,
            record: false,
        }
    }

    /// In scope and of the requested kind.
    pub fn selects(&self, n: &NodeRec) -> bool {
        self.scope.iter().any(|s| s == &n.ns) && self.kind.as_ref().is_none_or(|k| k == &n.kind)
    }

    /// Ephemeral clause (retention marker, label `wisp`).
    pub fn eph_fail(&self, n: &NodeRec) -> Option<&'static str> {
        (self.hide_eph && n.labels.contains("wisp"))
            .then_some("view-clause: ephemeral (label wisp)")
    }

    /// Completion / kind / deferral clauses in declaration order.
    pub fn state_fail(&self, n: &NodeRec) -> Option<&'static str> {
        if self.record {
            return None;
        }
        if self.hide_closed && n.eff == "closed" {
            return Some("view-clause: effective status closed");
        }
        if self.hide_gates && n.kind == "gate" {
            return Some("view-clause: kind gate");
        }
        if self.hide_deferred && n.eff == "deferred" {
            return Some("view-clause: effective status deferred");
        }
        None
    }
}

/// Edge-type selection used by the edge views of S-07/S-09 (view config,
/// not participation): `Blocking` = types the bound spec declares
/// blocking; `Type(t)`; `NotType(t)`.
#[derive(Clone, Debug)]
pub enum EdgeSel {
    Blocking,
    Type(&'static str),
    NotType(&'static str),
    All,
}

pub fn edge_sel(binds: &Binds, e: &EdgeRec, sel: &EdgeSel) -> bool {
    match sel {
        EdgeSel::All => true,
        EdgeSel::Type(t) => e.ty == *t,
        EdgeSel::NotType(t) => e.ty != *t,
        EdgeSel::Blocking => binds
            .get(&e.from_ns)
            .and_then(|(_, s, _)| s.edge_type(&e.ty))
            .is_some_and(|t| t.blocking),
    }
}

// ================================================================ readiness explanation

/// Readiness explanation of namespace `space` under its bound spec, from the
/// SHIPPED `readiness_with`, rendered with fixture labels.
pub fn explain(w: &W, binds: &Binds, p: &Projection, space: &str) -> Value {
    let (slabel, spec, _) = binds.get(space).expect("bound spec");
    let st = Snap::read(p);
    let rep = readiness_with(spec, p, &Namespace::new(space), &gate_resolved);
    let mut ready = BTreeSet::new();
    let mut blocked = BTreeMap::new();
    let mut inel = BTreeMap::new();
    let mut diags = BTreeSet::new();
    for nr in rep.nodes.values() {
        let id = nr.id.to_hex();
        let me = w.l.name(&id);
        if !spec.kinds.iter().any(|k| k.name == nr.kind) {
            diags.insert(format!(
                "{me}: kind {} not declared by {}@{}; library readiness applies no kind check (treated as eligible)",
                nr.kind, spec.app.name, spec.app.version
            ));
        }
        if nr.ready {
            ready.insert(me.clone());
        } else if !nr.blocked {
            let reason = if spec.readiness.exclude_kinds.contains(&nr.kind) {
                format!("kind {} excluded", nr.kind)
            } else {
                format!("status {} not actionable", nr.status)
            };
            inel.insert(me.clone(), reason);
        }
        if nr.blocked {
            let mut bs: Vec<Value> = vec![];
            for b in &nr.blockers {
                let other = b.node.to_hex();
                let (f, t) = match b.role {
                    ReadinessRole::Blocker => (other.clone(), id.clone()),
                    ReadinessRole::Children => {
                        (id.clone(), b.via.map(|v| v.to_hex()).unwrap_or_default())
                    }
                    _ => (id.clone(), other.clone()),
                };
                let eids: Vec<String> = w.l.names(
                    st.edges
                        .values()
                        .filter(|e| e.from == f && e.to == t && e.ty == b.edge_type)
                        .map(|e| e.id.clone()),
                );
                let on = w.l.name(&other);
                bs.push(json!({
                    "node": on,
                    "edge": if eids.len() == 1 { json!(eids[0]) } else { json!(eids) },
                    "type": b.edge_type,
                    "role": format!("{:?}", b.role).to_lowercase(),
                    "reason": blocker_reason(spec, p, &b.node, b.role).replace("{node}", &on),
                }));
            }
            bs.sort_by_key(pim_plan008_probes::canonical);
            blocked.insert(me, json!(bs));
        }
    }
    json!({
        "interpretation": format!("source-spec {}@{} ({slabel}) via library readiness_with over namespace {space} (effective status)", spec.app.name, spec.app.version),
        "ready": ready,
        "blocked": blocked,
        "ineligible": inel,
        "diagnostics": diags,
    })
}

fn blocker_reason(spec: &AppSpec, p: &Projection, b: &NodeId, role: ReadinessRole) -> String {
    let Some(n) = p.get(b) else {
        return "unsatisfied - {node} absent from state".into();
    };
    if role == ReadinessRole::Parent {
        return "parent {node} is itself blocked".into();
    }
    let r = &spec.readiness;
    let is_gate =
        r.gate_kinds.contains(&n.kind) || n.labels.iter().any(|l| r.gate_labels.contains(l));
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

/// Blockers of `n` as `{node, edge, type, reason}` (role dropped).
pub fn blockers(x: &Value, n: &str) -> Value {
    match x["blocked"].get(n) {
        None => json!([]),
        Some(a) => json!(
            a.as_array()
                .unwrap()
                .iter()
                .map(|b| json!({"node": b["node"], "edge": b["edge"], "type": b["type"], "reason": b["reason"]}))
                .collect::<Vec<_>>()
        ),
    }
}

pub fn ready_has(x: &Value, n: &str) -> bool {
    x["ready"].as_array().unwrap().iter().any(|v| v == n)
}

/// CM-1 / CM-2 (scenarios.json policies) as a FIXTURE lookup. P and D carry
/// no progress class; this lookup is used only where an assertion pairs a
/// class question with a participation question (S-21.b, S-48, S-49.a) and
/// every such result says so. Not a P/D capability (C is Issue 2.3).
pub fn cm_lookup(binds: &Binds, n: &NodeRec, cm2: bool) -> String {
    let Some((_, spec, _)) = binds.get(&n.ns) else {
        return "no class / unbound".into();
    };
    let row: Value = match spec.app.name.as_str() {
        "issue" => {
            let mut r = json!({"open": "to-do", "blocked": "to-do", "deferred": "to-do", "in_progress": "in-progress", "closed": "done"});
            if cm2 {
                r["blocked"] = json!("in-progress");
                r["review"] = json!("in-progress");
            }
            r
        }
        "provenance" => match n.kind.as_str() {
            "claim" => {
                json!({"proposed": "in-progress", "contested": "in-progress", "accepted": "done", "retracted": "done"})
            }
            _ => json!({"open": "to-do", "closed": "done"}),
        },
        other => return format!("no-class (unmapped app {other})"),
    };
    row.get(n.eff.as_str())
        .and_then(Value::as_str)
        .map(String::from)
        .unwrap_or_else(|| format!("no-class (unmapped status {})", n.eff))
}
