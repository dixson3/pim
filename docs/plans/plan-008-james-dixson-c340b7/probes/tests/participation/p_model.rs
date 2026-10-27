//! Candidate `P` MODEL (layer `candidate-model`), plan-008 Issue 2.2:
//! independent, reversible Included/Excluded REGISTERS for nodes AND edges,
//! opt-in app coupling and agent-local narrowing. Every operation and every
//! schema element below is a PROPOSED MODEL, not shipped pim support.
//!
//! Storage (choice, documented in README.md):
//!
//! * node register = model-namespaced property `p8.p.part` on the node
//!   itself, values `"Included"` / `"Excluded"`, CLEARED = `null` (reset to
//!   the default). Written with a real `Op::Set` through `Store::apply` in
//!   the node's own namespace, so it journals, replicates and merges like
//!   any property (library per-field LWW on (lamport, replica)).
//! * edge register = property `p8.p.edge.<edge-hex>` HOSTED ON THE EDGE'S
//!   `from` NODE. pim has no edge-level Set op; hosting is a workaround the
//!   model must disclose (a real P needs a new `EdgeSet`-like op).
//! * P-operational-edge sub-variant (separately labelled policy, S-08.b):
//!   property `p8.p.opedge.<edge-hex>` = `"Excluded"` on the `from` node; ONLY
//!   under this policy does an excluded edge stop blocking, and only in the
//!   model's operational readiness - the shipped readiness is unchanged.
//! * agent-local narrowing = a JSON file `<agent>.local-participation.json`
//!   in the agent's scratch dir; never journaled, never replicated.
//!
//! Semantics (declared):
//!
//! * P-DEFAULT: absent/cleared register = Included (default-by-absence) for
//!   every node and edge in every namespace, bound or not, mapped or not.
//!   P has no kind/status mapping, so it cannot tell an unmapped kind from a
//!   mapped one: the source tag `default-by-absence` is its only report.
//! * P-PREC (default listings): local narrowing > register Excluded >
//!   register Included (PINNED: overrides the closed/gate/deferred view
//!   clauses, never the ephemeral retention clause) > view clauses.
//!   Record listings (POL-ISSUE-RECORD-1) are the "explicit request": they
//!   list existing records regardless of participation (annotated).
//! * P-SAT: participation never feeds readiness or satisfaction; blockers
//!   always come from the shipped `readiness_with`.
//! * Exclusion never deletes, tombstones, closes or reopens anything.
//! * COUP-P-PIN (S-10) and COUP-P-EDGES (S-12): app-declared opt-in
//!   couplings, applied as ONE `Store::apply` batch (all-or-nothing).
//!
//! MIT, James Dixson.

#![allow(dead_code)]

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use pim_core::{ActorId, Mutation, NodeId, Op};
use pim_plan008_probes::canonical;
use serde_json::{Value, json};

use crate::common::{Binds, EdgeSel, Pol, Snap, edge_sel};
use crate::fixture::W;

pub const NODE_REG: &str = "p8.p.part";
pub const EDGE_REG: &str = "p8.p.edge.";
pub const OP_EDGE_REG: &str = "p8.p.opedge.";

/// New schema elements this candidate needs (reported as representational
/// cost; none is shipped).
pub const SCHEMA: &[&str] = &[
    "node register prop p8.p.part (Included|Excluded|null)",
    "edge register prop p8.p.edge.<edge> hosted on the from-node (needs a proposed edge-level Set op)",
    "app coupling declarations COUP-P-PIN / COUP-P-EDGES (proposed AppSpec verbs)",
    "agent-local narrowing file (unjournaled)",
];

fn reg_str(v: Option<&Value>) -> Option<String> {
    v.and_then(Value::as_str).map(String::from)
}

/// Raw node register value (None = absent or cleared).
pub fn node_reg(st: &Snap, id: &str) -> Option<String> {
    reg_str(st.nodes.get(id).and_then(|n| n.props.get(NODE_REG)))
}

/// Raw edge register value.
pub fn edge_reg(st: &Snap, eid: &str) -> Option<String> {
    let e = st.edges.get(eid)?;
    reg_str(
        st.nodes
            .get(&e.from)
            .and_then(|n| n.props.get(&format!("{EDGE_REG}{eid}"))),
    )
}

/// Effective shared participation of a node: `{participation, source}`.
pub fn node_part(st: &Snap, id: &str) -> Value {
    match node_reg(st, id) {
        Some(v) => json!({"participation": v, "source": "explicit-register"}),
        None => json!({"participation": "Included", "source": "default-by-absence"}),
    }
}

/// Effective participation of an edge.
pub fn edge_part(st: &Snap, eid: &str) -> Value {
    match edge_reg(st, eid) {
        Some(v) => json!({"participation": v, "source": "explicit-edge-register"}),
        None => json!({"participation": "Included", "source": "default-by-absence"}),
    }
}

// ================================================================ writes (journaled)

fn set(target: NodeId, field: &str, value: Value, by: &str) -> Mutation {
    Mutation {
        target: Some(target),
        by: Some(ActorId::new(by)),
        op: Op::Set {
            field: field.into(),
            value,
        },
    }
}

fn val(v: Option<&str>) -> Value {
    v.map(|s| json!(s)).unwrap_or(Value::Null)
}

fn ns_of(w: &mut W, id: &NodeId) -> String {
    w.proj()
        .get(id)
        .map(|n| n.ns.as_str().to_string())
        .unwrap_or_else(|| "w".into())
}

/// Set / clear (None) the node register of `label`. One `Op::Set`.
pub fn write(w: &mut W, label: &str, v: Option<&str>, by: &str) -> pim_core::Result<usize> {
    let id = w.nid(label);
    let space = ns_of(w, &id);
    w.apply(&space, vec![set(id, NODE_REG, val(v), by)])
        .map(|r| r.iotas)
}

/// Set / clear the edge register of edge `elabel` (hosted on its from-node).
pub fn write_edge(w: &mut W, elabel: &str, v: Option<&str>, by: &str) -> pim_core::Result<usize> {
    let eid = w.hex(elabel);
    let from = edge_from(w, &eid);
    let space = ns_of(w, &from);
    w.apply(
        &space,
        vec![set(from, &format!("{EDGE_REG}{eid}"), val(v), by)],
    )
    .map(|r| r.iotas)
}

fn edge_from(w: &mut W, eid: &str) -> NodeId {
    let p = w.proj();
    for n in p.nodes() {
        if n.edges_out.iter().any(|e| e.id.to_hex() == eid) {
            return n.id;
        }
    }
    // Removed edge: find the host in the fixture record.
    let (_, f, _, _) = w
        .edges
        .iter()
        .find(|(l, ..)| w.l.hex(l) == eid)
        .cloned()
        .expect("edge host");
    NodeId::parse(&f).unwrap()
}

/// COUP-P-EDGES: exclude `label` AND every incident edge in ONE apply
/// batch (all-or-nothing). Returns the number of journal entries.
pub fn exclude_coupled(w: &mut W, label: &str, by: &str) -> pim_core::Result<usize> {
    let id = w.nid(label);
    let space = ns_of(w, &id);
    let st = Snap::read(&w.proj());
    let mut muts = vec![set(id, NODE_REG, json!("Excluded"), by)];
    for e in st.incident(&id.to_hex()) {
        let host = NodeId::parse(&e.from).unwrap();
        muts.push(set(
            host,
            &format!("{EDGE_REG}{}", e.id),
            json!("Excluded"),
            by,
        ));
    }
    w.apply(&space, muts).map(|r| r.iotas)
}

/// COUP-P-PIN (S-10): one batch = the domain state op on `label` plus the
/// register write `value`. Atomic by `Store::apply`.
pub fn coupled(
    w: &mut W,
    label: &str,
    state_op: Op,
    value: &str,
    by: &str,
) -> pim_core::Result<usize> {
    let id = w.nid(label);
    let space = ns_of(w, &id);
    let m0 = Mutation {
        target: Some(id),
        by: Some(ActorId::new(by)),
        op: state_op,
    };
    w.apply(&space, vec![m0, set(id, NODE_REG, json!(value), by)])
        .map(|r| r.iotas)
}

/// P-operational-edge sub-variant: the NAMED operation that makes `elabel`
/// stop blocking under that policy (one journaled Set with actor).
pub fn op_edge_exclude(w: &mut W, elabel: &str, by: &str) -> pim_core::Result<usize> {
    let eid = w.hex(elabel);
    let from = edge_from(w, &eid);
    let space = ns_of(w, &from);
    w.apply(
        &space,
        vec![set(
            from,
            &format!("{OP_EDGE_REG}{eid}"),
            json!("Excluded"),
            by,
        )],
    )
    .map(|r| r.iotas)
}

// ================================================================ local narrowing (unjournaled)

/// Agent-local narrowing: node ids the agent hides for itself only.
#[derive(Clone, Debug, Default)]
pub struct Local {
    pub agent: String,
    pub exclude: BTreeSet<String>,
}

pub fn write_local(w: &W, agent: &str, hexes: &[String]) -> PathBuf {
    let p = w.dir.join(format!("{agent}.local-participation.json"));
    std::fs::write(
        &p,
        canonical(&json!({"candidate": "P", "agent": agent, "exclude_nodes": hexes})),
    )
    .unwrap();
    p
}

pub fn read_local(p: &Path) -> Local {
    let v: Value = serde_json::from_str(&std::fs::read_to_string(p).unwrap()).unwrap();
    Local {
        agent: v["agent"].as_str().unwrap().to_string(),
        exclude: v["exclude_nodes"]
            .as_array()
            .unwrap()
            .iter()
            .map(|x| x.as_str().unwrap().to_string())
            .collect(),
    }
}

// ================================================================ selection (pure)

/// Membership of `id` in `pol` under P-PREC: `{member, reason}`; None if
/// the node is out of the listing's scope/kind.
pub fn member(
    st: &Snap,
    pol: &Pol,
    id: &str,
    local: Option<&Local>,
    include_excluded: bool,
) -> Option<Value> {
    let n = st.nodes.get(id)?;
    if !pol.selects(n) {
        return None;
    }
    let out = |r: String| Some(json!({"member": false, "reason": r}));
    let inn = |r: String| Some(json!({"member": true, "reason": r}));
    if n.tombstoned {
        return out("tombstoned (existence removed; not a participation outcome)".into());
    }
    if let Some(l) = local
        && l.exclude.contains(id)
    {
        return out(format!("local-narrowing:{}", l.agent));
    }
    if let Some(c) = pol.eph_fail(n) {
        return out(c.into());
    }
    let reg = node_reg(st, id);
    if pol.record {
        return inn(format!(
            "record listing (existence; participation annotated: {})",
            reg.as_deref().unwrap_or("Included by absence")
        ));
    }
    match reg.as_deref() {
        Some("Excluded") if include_excluded => {
            inn("explicit-register Excluded; listed on explicit request".into())
        }
        Some("Excluded") => out("explicit-register Excluded".into()),
        Some("Included") => inn("explicit-register Included (pinned over view clauses)".into()),
        _ => match pol.state_fail(n) {
            Some(c) => out(c.into()),
            None => inn("default-by-absence Included; view clauses pass".into()),
        },
    }
}

/// Node ids listed by `pol`.
pub fn listing(st: &Snap, pol: &Pol, local: Option<&Local>, include_excluded: bool) -> Vec<String> {
    st.nodes
        .keys()
        .filter(|id| {
            member(st, pol, id, local, include_excluded).is_some_and(|m| m["member"] == true)
        })
        .cloned()
        .collect()
}

/// Compose a SHIPPED view's result (e.g. the guidance `recall` verb) with P
/// participation: drop explicit Excluded, local-narrowed and tombstoned ids.
pub fn compose(st: &Snap, ids: &[String], local: Option<&Local>) -> Vec<String> {
    ids.iter()
        .filter(|id| st.live(id).is_some())
        .filter(|id| local.is_none_or(|l| !l.exclude.contains(*id)))
        .filter(|id| node_reg(st, id).as_deref() != Some("Excluded"))
        .cloned()
        .collect()
}

/// Edge view: edges of namespaces `scope` passing `sel` whose edge
/// participation is Included (unless `include_excluded`).
pub fn edges(
    st: &Snap,
    binds: &Binds,
    scope: &[&str],
    sel: &EdgeSel,
    include_excluded: bool,
) -> Vec<String> {
    st.edges
        .values()
        .filter(|e| scope.iter().any(|s| *s == e.from_ns))
        .filter(|e| edge_sel(binds, e, sel))
        .filter(|e| include_excluded || edge_reg(st, &e.id).as_deref() != Some("Excluded"))
        .map(|e| e.id.clone())
        .collect()
}

/// P-operational-edge sub-variant readiness of node label `n`: the shipped
/// blockers minus those whose edge carries `p8.p.opedge.*` = Excluded.
/// Returns (ready_under_policy, remaining blockers).
pub fn operational_ready(w: &W, st: &Snap, x: &Value, n: &str) -> (bool, Value) {
    if crate::common::ready_has(x, n) {
        return (true, json!([]));
    }
    let Some(bs) = x["blocked"].get(n).and_then(Value::as_array) else {
        return (false, json!("ineligible"));
    };
    let rem: Vec<Value> = bs
        .iter()
        .filter(|b| {
            let Some(el) = b["edge"].as_str() else {
                return true;
            };
            if !w.l.has(el) {
                return true;
            }
            let eid = w.l.hex(el);
            let host = st.edges.get(&eid).map(|e| e.from.clone());
            let v = host.and_then(|h| {
                reg_str(
                    st.nodes
                        .get(&h)
                        .and_then(|n| n.props.get(&format!("{OP_EDGE_REG}{eid}"))),
                )
            });
            v.as_deref() != Some("Excluded")
        })
        .cloned()
        .collect();
    (rem.is_empty(), json!(rem))
}
