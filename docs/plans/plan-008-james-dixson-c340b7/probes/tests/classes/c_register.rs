//! Candidate `C-register` MODEL (layer `candidate-model`), plan-008 Issue
//! 2.3: an OPTIONAL progress class held in an INDEPENDENTLY MUTABLE
//! REGISTER with its own writes. Every operation and schema element below
//! is a PROPOSED MODEL, not shipped pim support. No code is shared with
//! `c_derived.rs` (execution brief rule 5).
//!
//! Storage: model-namespaced property `p8.c.class` on the node itself
//! (values `to-do` | `in-progress` | `done` | `none` = explicit no-class;
//! absent/`null` = no register), written with a real `Op::Set` through
//! `Store::apply` in the node's own namespace, so it journals, replicates
//! and merges like any property (library per-field LWW on (lamport,
//! replica)) - measured, not assumed.
//!
//! Declared policy:
//!
//! * CR-AUTH: the register is the declared authority for the progress
//!   CLASS; app status stays the authority for workflow (and the shipped
//!   readiness keeps reading status - a second progress-like answer, which
//!   is reported, not hidden).
//! * CR-CONS: a consistency table declared with the spec (rows equal to
//!   CM-1 / CM-2, deliberately re-declared here, not imported). Without it a
//!   register cannot be checked at all; with it the register restates what
//!   the table already derives - measured as representational cost.
//! * CR-GUARD (S-51.a declaration): LOCAL register writes are guarded - a
//!   write that contradicts CR-CONS for the node's current status is
//!   REFUSED atomically with diagnostic `class_state_mismatch` (nothing is
//!   journaled). Writes that arrive by merge, or from an unguarded writer,
//!   are ACCEPTED and then reported INVALID by every class query. Where no
//!   table exists (guidance, unbound namespaces) the guard cannot check and
//!   accepts anything (reported `unchecked`).
//! * CR-COUPLE: the app's transition verbs are coupled: ONE `Store::apply`
//!   batch = the verb's state ops + a register Set when the CR-CONS class of
//!   the target status differs from the current register value (same-class
//!   moves write no register). Shipped verbs used directly write no
//!   register and the register DRIFTS - measured as torn-state exposure.
//! * CR-SEED: a fixture node created before the register existed gets its
//!   register from CR-CONS in one batch per namespace (counted as cost);
//!   legacy fixtures are NOT seeded (default-by-absence, F-12).
//! * Class events (`CR-EVENTS`, candidate model): a class event IS a
//!   register write that changes the register value; a no-op re-write is
//!   not an event. Folding / rebuilding / syncing register writes dispatches
//!   no effect (no event type exists in the library for them).
//!
//! MIT, James Dixson.

#![allow(dead_code)]

use pim_core::{ActorId, Mutation, NodeId, Op};
use serde_json::{Value, json};

use crate::common::{Binds, NodeRec, Snap};
use crate::fixture::W;

pub const REG: &str = "p8.c.class";

/// New schema elements this candidate needs (none shipped).
pub const SCHEMA: &[&str] = &[
    "class register prop p8.c.class (to-do|in-progress|done|none|null)",
    "consistency table CR-CONS per app/kind/status, versioned with the spec (needed to detect torn states)",
    "guarded register write verb (local refusal class_state_mismatch)",
    "coupled transition verbs (state ops + register Set in one batch)",
    "seed / migration writes when a spec or mapping changes",
];

/// CR-CONS table declared with the spec labelled `l` (None = no table).
pub fn cons(l: &str) -> Option<(String, Value)> {
    let issue = |review: bool| {
        let mut r = json!({"open": "to-do", "blocked": "to-do", "deferred": "to-do", "in_progress": "in-progress", "closed": "done"});
        if review {
            r["blocked"] = json!("in-progress");
            r["review"] = json!("in-progress");
        }
        json!({"*": r})
    };
    Some(match l {
        "H1" => ("CR-CONS@H1".into(), issue(false)),
        "H3" => ("CR-CONS@H3".into(), issue(false)),
        "H2" => ("CR-CONS@H2".into(), issue(true)),
        "P1" => (
            "CR-CONS@P1".into(),
            json!({
                "claim": {"proposed": "in-progress", "contested": "in-progress", "accepted": "done", "retracted": "done"},
                "source": {"open": "to-do", "closed": "done"},
                "evidence": {"open": "to-do", "closed": "done"}
            }),
        ),
        _ => return None,
    })
}

/// Expected class of `n` at `status` per CR-CONS: Ok(Some(class)),
/// Ok(None) = no table (unchecked), Err(reason) = undeclared kind/status.
pub fn expected(binds: &Binds, n: &NodeRec, status: &str) -> Result<Option<String>, String> {
    let Some((l, spec, _)) = binds.get(&n.ns) else {
        return Ok(None);
    };
    let Some((tn, t)) = cons(l) else {
        return Ok(None);
    };
    let Some(k) = spec.kind(&n.kind) else {
        return Err(format!("kind {} not declared by {l}; no {tn} row", n.kind));
    };
    if !k.statuses.iter().any(|s| s == status) {
        return Err(format!(
            "status {status} not declared by current spec {}@{} ({l})",
            spec.app.name, spec.app.version
        ));
    }
    let row = t.get(&n.kind).or_else(|| t.get("*"));
    Ok(row
        .and_then(|r| r.get(status))
        .and_then(Value::as_str)
        .map(String::from))
}

/// Raw register value of a node.
pub fn reg(n: &NodeRec) -> Option<String> {
    n.props.get(REG).and_then(Value::as_str).map(String::from)
}

/// Class query: `{class, source, consistency, authority}`.
pub fn class_of(st: &Snap, binds: &Binds, id: &str) -> Value {
    let Some(n) = st.nodes.get(id) else {
        return json!({"class": null, "source": "absent from state", "consistency": null, "authority": "register"});
    };
    if n.tombstoned {
        return json!({"class": null, "source": "existence-removed (tombstoned)", "consistency": null, "authority": "register",
            "register_retained": reg(n)});
    }
    let r = reg(n);
    let bound = binds.get(&n.ns).map(|(l, _, _)| l.clone());
    let consistency = match (&r, expected(binds, n, &n.eff)) {
        (None, _) if bound.is_none() => "no class / unbound (register absent)".to_string(),
        (None, _) => "register-absent (no class recorded)".to_string(),
        (Some(_), Ok(None)) if bound.is_none() => {
            "unchecked: unbound namespace, no consistency table".into()
        }
        (Some(_), Ok(None)) => "unchecked: app declares no consistency table".into(),
        (Some(_), Err(e)) => format!("INVALID: {e}"),
        (Some(v), Ok(Some(x))) if v == &x => "consistent".into(),
        (Some(v), Ok(Some(x))) => format!(
            "INVALID: register {v} but status {} maps to {x} under CR-CONS@{}",
            n.eff,
            bound.unwrap_or_default()
        ),
    };
    json!({
        "class": r,
        "source": if r.is_some() { "explicit-register" } else { "register-absent" },
        "consistency": consistency,
        "authority": "register (CR-AUTH); workflow status authoritative for readiness",
    })
}

/// True when the class query reports an invalid combination.
pub fn invalid(v: &Value) -> bool {
    v["consistency"]
        .as_str()
        .unwrap_or("")
        .starts_with("INVALID")
}

// ================================================================ writes (journaled)

fn set(target: NodeId, value: Value, by: &str) -> Mutation {
    Mutation {
        target: Some(target),
        by: Some(ActorId::new(by)),
        op: Op::Set {
            field: REG.into(),
            value,
        },
    }
}

fn ns_of(w: &mut W, id: &NodeId) -> String {
    w.proj()
        .get(id)
        .map(|n| n.ns.as_str().to_string())
        .unwrap_or_else(|| "w".into())
}

/// UNGUARDED register write (the "independently mutable" property): one
/// `Op::Set`. None clears.
pub fn write(w: &mut W, label: &str, v: Option<&str>, by: &str) -> pim_core::Result<usize> {
    let id = w.nid(label);
    let space = ns_of(w, &id);
    w.apply(
        &space,
        vec![set(id, v.map(|s| json!(s)).unwrap_or(Value::Null), by)],
    )
    .map(|r| r.iotas)
}

/// CR-GUARD local write: refused (Err diagnostic, nothing journaled) when
/// the value contradicts CR-CONS for the current status.
pub fn write_guarded(
    w: &mut W,
    binds: &Binds,
    label: &str,
    v: &str,
    by: &str,
) -> Result<usize, Value> {
    let st = Snap::read(&w.proj());
    let n = st.nodes[&w.hex(label)].clone();
    match expected(binds, &n, &n.eff) {
        Ok(Some(x)) if x != v => Err(json!({"code": "class_state_mismatch",
            "diagnostic": format!("refused: register {v} contradicts status {} (CR-CONS says {x})", n.eff)})),
        Err(e) => {
            Err(json!({"code": "class_state_mismatch", "diagnostic": format!("refused: {e}")}))
        }
        _ => write(w, label, Some(v), by)
            .map_err(|e| json!({"code": e.code(), "diagnostic": e.to_string()})),
    }
}

/// CR-COUPLE: ONE batch = `ops` on `label` + a register Set when the
/// CR-CONS class of `target_status` differs from the current register.
/// Returns (iotas, register_written).
pub fn coupled(
    w: &mut W,
    binds: &Binds,
    label: &str,
    ops: Vec<Op>,
    target_status: &str,
    by: &str,
) -> pim_core::Result<(usize, bool)> {
    let id = w.nid(label);
    let space = ns_of(w, &id);
    let st = Snap::read(&w.proj());
    let n = st.nodes[&id.to_hex()].clone();
    let mut muts: Vec<Mutation> = ops
        .into_iter()
        .map(|op| Mutation {
            target: Some(id),
            by: Some(ActorId::new(by)),
            op,
        })
        .collect();
    let mut wrote = false;
    if let Ok(Some(x)) = expected(binds, &n, target_status)
        && reg(&n).as_deref() != Some(x.as_str())
    {
        muts.push(set(id, json!(x), by));
        wrote = true;
    }
    w.apply(&space, muts).map(|r| (r.iotas, wrote))
}

/// CR-SEED: register every live node of every namespace with a table, one
/// batch per namespace. Returns the number of register writes.
pub fn seed(w: &mut W, binds: &Binds) -> usize {
    let st = Snap::read(&w.proj());
    let mut total = 0;
    for (space, (l, _, _)) in binds {
        if cons(l).is_none() {
            continue;
        }
        let mut muts = vec![];
        for n in st
            .nodes
            .values()
            .filter(|n| &n.ns == space && !n.tombstoned)
        {
            if let Ok(Some(x)) = expected(binds, n, &n.eff) {
                muts.push(set(
                    NodeId::parse(&n.id).unwrap(),
                    json!(x),
                    "c-register-seed",
                ));
            }
        }
        if muts.is_empty() {
            continue;
        }
        total += muts.len();
        w.apply(space, muts).expect("seed registers");
    }
    total
}

/// Migration after a mapping change: rewrite every register that is now
/// inconsistent with the (new) CR-CONS. One batch per namespace. Returns
/// the labels migrated.
pub fn migrate(w: &mut W, binds: &Binds, by: &str) -> Vec<String> {
    let st = Snap::read(&w.proj());
    let mut out = vec![];
    for (space, (l, _, _)) in binds {
        if cons(l).is_none() {
            continue;
        }
        let mut muts = vec![];
        for n in st
            .nodes
            .values()
            .filter(|n| &n.ns == space && !n.tombstoned)
        {
            if let (Some(r), Ok(Some(x))) = (reg(n), expected(binds, n, &n.eff))
                && r != x
            {
                muts.push(set(NodeId::parse(&n.id).unwrap(), json!(x), by));
                out.push(w.l.name(&n.id));
            }
        }
        if !muts.is_empty() {
            w.apply(space, muts).expect("migrate registers");
        }
    }
    out.sort();
    out
}
