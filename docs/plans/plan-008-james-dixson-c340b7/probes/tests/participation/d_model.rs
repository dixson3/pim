//! Candidate `D` MODEL (layer `candidate-model`), plan-008 Issue 2.2:
//! participation DERIVED from per-app mappings declared with the AppSpec,
//! plus an explicit OVERRIDE policy. Every operation and schema element
//! below is a PROPOSED MODEL, not shipped pim support. No code is shared
//! with `p_model.rs`.
//!
//! Declared mappings (proposed AppSpec `[participation]` table; the shipped
//! and variant spec files do NOT contain it, so the model keys each mapping
//! by the identity of the spec it is declared with - [`dmap`]):
//!
//! * `D-MAP-H1` (issue@v1): task/epic every status -> Included (closed MUST
//!   stay Included: NB-5, F-12 - Close is never mapped to exclusion); gate
//!   (every status) -> Excluded (the POL-ISSUE-DEFAULT-1 gate filter
//!   expressed as a derived mapping). Edge rule `independent`.
//! * `D-MAP-H1+couple-edges`: as H1 with the app's opt-in edge rule
//!   `endpoint-coupled` (S-12.b).
//! * `D-MAP-H2` (issue@v2x, POL-ISSUE-DEFAULT-2): as H1 + review Included,
//!   deferred -> Excluded.
//! * `D-MAP-H3` (issue@v3x): as H1 without the removed status deferred.
//! * `D-MAP-G1` (guidance): rule/guidance active|superseded|retired ->
//!   Included. `D-MAP-P1` (provenance): every declared status -> Included.
//!
//! Precedence D-PREC (node): agent-local narrowing (agent only) > explicit
//! shared override > derived mapping row > D-UNMAPPED default (Included
//! WITH an explicit `unmapped` diagnostic) > D-UNBOUND default (Included
//! WITH an explicit `unbound` diagnostic). Derivation reads the library
//! effective status (core close outranks props.status) of the CURRENT
//! binding; a historical query names the mapping it used.
//!
//! Edges (no AppSpec state): derived by the mapping's edge rule -
//! `independent`: an edge type declared by the from-namespace's spec ->
//! Included, undeclared -> Included + `unmapped` diagnostic, unbound ->
//! Included + `unbound` diagnostic; `endpoint-coupled`: Excluded iff either
//! endpoint's effective node participation is Excluded. Explicit edge
//! override > rule. The SOURCE (from) namespace's mapping governs a
//! cross-app edge (declared; S-20).
//!
//! Storage: shared override = property `p8.d.override` on the node
//! (`Included` | `Excluded`, cleared = `null` -> derivation applies again);
//! edge override = `p8.d.edge.<edge-hex>` hosted on the from-node (no
//! edge-level Set op exists). Both are real `Op::Set`s through
//! `Store::apply`. Derived values are NEVER written: re-deriving after a
//! state change or a rebind writes nothing. Agent-local narrowing = a JSON
//! file, never journaled.
//!
//! Listings: default listings drop Excluded (explicit or derived); an
//! explicit Included override PINS a node over the closed view clause; the
//! closed and ephemeral clauses stay VIEW clauses (closed cannot be a
//! mapping without violating S-38/S-53; ephemerality is retention). Record
//! listings list existing records regardless of participation (annotated).
//! Participation never feeds readiness (shipped `readiness_with` only).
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

pub const OVR: &str = "p8.d.override";
pub const EDGE_OVR: &str = "p8.d.edge.";

/// New schema elements this candidate needs (none shipped).
pub const SCHEMA: &[&str] = &[
    "AppSpec [participation] mapping table per app/kind/status (D-MAP-*), versioned with the spec",
    "edge derivation rule per app (independent | endpoint-coupled)",
    "override prop p8.d.override (Included|Excluded|null)",
    "edge override prop p8.d.edge.<edge> hosted on the from-node (needs a proposed edge-level Set op)",
    "agent-local narrowing file (unjournaled)",
];

fn issue_rows(deferred: Option<&str>, review: bool) -> Value {
    let mut t = json!({"open": "Included", "in_progress": "Included", "blocked": "Included", "closed": "Included"});
    if let Some(d) = deferred {
        t["deferred"] = json!(d);
    }
    if review {
        t["review"] = json!("Included");
    }
    json!({"task": t, "epic": t, "gate": {"open": "Excluded", "closed": "Excluded"}})
}

/// The declared mapping `id` (see module docs). None = unknown mapping.
pub fn dmap(id: &str) -> Option<Value> {
    let m = match id {
        "D-MAP-H1" => {
            json!({"app": "issue", "nodes": issue_rows(Some("Included"), false), "edge_rule": "independent"})
        }
        "D-MAP-H1+couple-edges" => {
            json!({"app": "issue", "nodes": issue_rows(Some("Included"), false), "edge_rule": "endpoint-coupled"})
        }
        "D-MAP-H2" => {
            json!({"app": "issue", "nodes": issue_rows(Some("Excluded"), true), "edge_rule": "independent"})
        }
        "D-MAP-H3" => {
            json!({"app": "issue", "nodes": issue_rows(None, false), "edge_rule": "independent"})
        }
        "D-MAP-G1" => {
            let r = json!({"active": "Included", "superseded": "Included", "retired": "Included"});
            json!({"app": "guidance", "nodes": {"rule": r, "guidance": r}, "edge_rule": "independent"})
        }
        "D-MAP-P1" => json!({"app": "provenance", "nodes": {
            "claim": {"proposed": "Included", "contested": "Included", "accepted": "Included", "retracted": "Included"},
            "evidence": {"open": "Included", "closed": "Included"},
            "source": {"open": "Included", "closed": "Included"}}, "edge_rule": "independent"}),
        _ => return None,
    };
    let mut m = m;
    m["name"] = json!(id);
    Some(m)
}

/// Default mapping id declared with a spec label.
pub fn map_for(spec_label: &str) -> String {
    format!("D-MAP-{spec_label}")
}

fn s(v: Option<&Value>) -> Option<String> {
    v.and_then(Value::as_str).map(String::from)
}

/// Explicit shared override of a node.
pub fn override_of(st: &Snap, id: &str) -> Option<String> {
    s(st.nodes.get(id).and_then(|n| n.props.get(OVR)))
}

/// Derivation only (no override): `{participation, source, diagnostics}`.
pub fn derive(st: &Snap, binds: &Binds, id: &str) -> Value {
    let Some(n) = st.nodes.get(id) else {
        return json!({"participation": null, "source": "absent", "diagnostics": []});
    };
    let Some((sl, spec, mid)) = binds.get(&n.ns) else {
        return json!({"participation": "Included", "source": "D-UNBOUND default",
            "diagnostics": [format!("unbound namespace {}: no spec, no participation mapping", n.ns)]});
    };
    let Some(m) = dmap(mid) else {
        return json!({"participation": "Included", "source": "D-UNMAPPED default",
            "diagnostics": [format!("no participation mapping {mid} declared with {sl}")]});
    };
    match m["nodes"].get(&n.kind) {
        None => json!({"participation": "Included", "source": "D-UNMAPPED default",
            "diagnostics": [format!("unmapped: kind {} not in {mid} (declared kinds of {}@{}: {})", n.kind, spec.app.name, spec.app.version,
                spec.kinds.iter().map(|k| k.name.clone()).collect::<Vec<_>>().join(","))]}),
        Some(row) => match row.get(&n.eff).and_then(Value::as_str) {
            Some(v) => {
                json!({"participation": v, "source": format!("derived: {mid} {}/{}", n.kind, n.eff), "diagnostics": []})
            }
            None => {
                let declared = spec
                    .kind(&n.kind)
                    .is_some_and(|k| k.statuses.iter().any(|x| x == &n.eff));
                json!({"participation": "Included", "source": "D-UNMAPPED default",
                    "diagnostics": [format!("unmapped: status {} of kind {} not in {mid}{}", n.eff, n.kind,
                        if declared { "" } else { "; status not declared by the current spec" })]})
            }
        },
    }
}

/// Effective shared participation under D-PREC.
pub fn node_part(st: &Snap, binds: &Binds, id: &str) -> Value {
    let d = derive(st, binds, id);
    match override_of(st, id) {
        Some(v) => {
            json!({"participation": v, "source": "explicit-override", "derived_beneath": d["participation"], "diagnostics": d["diagnostics"]})
        }
        None => d,
    }
}

/// Effective participation of an edge.
pub fn edge_part(st: &Snap, binds: &Binds, eid: &str) -> Value {
    let Some(e) = st.edges.get(eid) else {
        return json!({"participation": null, "source": "absent"});
    };
    if let Some(v) = s(st
        .nodes
        .get(&e.from)
        .and_then(|n| n.props.get(&format!("{EDGE_OVR}{eid}"))))
    {
        return json!({"participation": v, "source": "explicit-edge-override"});
    }
    let Some((sl, spec, mid)) = binds.get(&e.from_ns) else {
        return json!({"participation": "Included", "source": "D-UNBOUND default", "diagnostics": [format!("unbound namespace {}", e.from_ns)]});
    };
    let rule = dmap(mid)
        .map(|m| m["edge_rule"].as_str().unwrap().to_string())
        .unwrap_or_default();
    if rule == "endpoint-coupled" {
        for end in [&e.from, &e.to] {
            if node_part(st, binds, end)["participation"] == "Excluded" {
                return json!({"participation": "Excluded", "source": format!("derived: {mid} endpoint-coupled (an endpoint is Excluded)")});
            }
        }
    }
    if spec.edge_type(&e.ty).is_some() {
        json!({"participation": "Included", "source": format!("derived: {mid} {rule} edge type {} (governing spec: from-namespace {} {sl})", e.ty, e.from_ns)})
    } else {
        json!({"participation": "Included", "source": "D-UNMAPPED default", "diagnostics": [format!("unmapped: edge type {} not declared by {sl}", e.ty)]})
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
    v.map(|x| json!(x)).unwrap_or(Value::Null)
}

fn ns_of(w: &mut W, id: &NodeId) -> String {
    w.proj()
        .get(id)
        .map(|n| n.ns.as_str().to_string())
        .unwrap_or_else(|| "w".into())
}

/// Set / clear (None) the shared override of `label`. One `Op::Set`.
pub fn write(w: &mut W, label: &str, v: Option<&str>, by: &str) -> pim_core::Result<usize> {
    let id = w.nid(label);
    let space = ns_of(w, &id);
    w.apply(&space, vec![set(id, OVR, val(v), by)])
        .map(|r| r.iotas)
}

/// Set / clear the override of edge `elabel` (hosted on its from-node).
pub fn write_edge(w: &mut W, elabel: &str, v: Option<&str>, by: &str) -> pim_core::Result<usize> {
    let eid = w.hex(elabel);
    let (_, f, _, _) = w
        .edges
        .iter()
        .find(|(l, ..)| l == elabel)
        .cloned()
        .expect("fixture edge");
    let from = NodeId::parse(&f).unwrap();
    let space = ns_of(w, &from);
    w.apply(
        &space,
        vec![set(from, &format!("{EDGE_OVR}{eid}"), val(v), by)],
    )
    .map(|r| r.iotas)
}

/// Opt-in coupling: the domain state op on `label` plus the override
/// `value` in ONE `Store::apply` batch (all-or-nothing). Derived values are
/// recomputed, never written.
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
    w.apply(&space, vec![m0, set(id, OVR, json!(value), by)])
        .map(|r| r.iotas)
}

// ================================================================ local narrowing (unjournaled)

#[derive(Clone, Debug, Default)]
pub struct Local {
    pub agent: String,
    pub exclude: BTreeSet<String>,
}

pub fn write_local(w: &W, agent: &str, hexes: &[String]) -> PathBuf {
    let p = w.dir.join(format!("{agent}.local-overrides.json"));
    std::fs::write(
        &p,
        canonical(&json!({"candidate": "D", "agent": agent, "local_exclude": hexes})),
    )
    .unwrap();
    p
}

pub fn read_local(p: &Path) -> Local {
    let v: Value = serde_json::from_str(&std::fs::read_to_string(p).unwrap()).unwrap();
    Local {
        agent: v["agent"].as_str().unwrap().to_string(),
        exclude: v["local_exclude"]
            .as_array()
            .unwrap()
            .iter()
            .map(|x| x.as_str().unwrap().to_string())
            .collect(),
    }
}

// ================================================================ selection (pure)

/// Membership under D-PREC: `{member, reason}`; None if out of scope/kind.
/// D expresses the gate clause and the deferral clause through its mapping:
/// `pol.hide_gates == false` (include-gates) lists derived-Excluded gates;
/// `pol.hide_deferred` is ignored (POL-2 is mapping D-MAP-H2 via rebind, or
/// an explicit override).
pub fn member(
    st: &Snap,
    binds: &Binds,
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
    let part = node_part(st, binds, id);
    let src = part["source"].as_str().unwrap_or("").to_string();
    if pol.record {
        return inn(format!(
            "record listing (existence; participation annotated: {} via {src})",
            part["participation"].as_str().unwrap_or("?")
        ));
    }
    let explicit = src == "explicit-override";
    match part["participation"].as_str() {
        Some("Excluded") if include_excluded => {
            inn(format!("{src} Excluded; listed on explicit request"))
        }
        Some("Excluded") if !explicit && !pol.hide_gates && n.kind == "gate" => {
            inn(format!("{src} Excluded; include-gates requested"))
        }
        Some("Excluded") => out(format!("{src} Excluded")),
        Some("Included") if explicit => {
            inn("explicit-override Included (pinned over the closed view clause)".into())
        }
        _ => {
            if pol.hide_closed && n.eff == "closed" {
                out("view-clause: effective status closed".into())
            } else {
                inn(format!("{src} Included; view clauses pass"))
            }
        }
    }
}

pub fn listing(
    st: &Snap,
    binds: &Binds,
    pol: &Pol,
    local: Option<&Local>,
    include_excluded: bool,
) -> Vec<String> {
    st.nodes
        .keys()
        .filter(|id| {
            member(st, binds, pol, id, local, include_excluded).is_some_and(|m| m["member"] == true)
        })
        .cloned()
        .collect()
}

/// Compose a SHIPPED view's result with D participation.
pub fn compose(st: &Snap, binds: &Binds, ids: &[String], local: Option<&Local>) -> Vec<String> {
    ids.iter()
        .filter(|id| st.live(id).is_some())
        .filter(|id| local.is_none_or(|l| !l.exclude.contains(*id)))
        .filter(|id| node_part(st, binds, id)["participation"] != "Excluded")
        .cloned()
        .collect()
}

/// Edge view over edges whose effective participation is Included.
pub fn edges(
    st: &Snap,
    binds: &Binds,
    scope: &[&str],
    sel: &EdgeSel,
    include_excluded: bool,
) -> Vec<String> {
    st.edges
        .values()
        .filter(|e| scope.iter().any(|x| *x == e.from_ns))
        .filter(|e| edge_sel(binds, e, sel))
        .filter(|e| include_excluded || edge_part(st, binds, &e.id)["participation"] != "Excluded")
        .map(|e| e.id.clone())
        .collect()
}
