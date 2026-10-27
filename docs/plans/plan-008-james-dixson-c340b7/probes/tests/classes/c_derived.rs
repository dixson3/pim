//! Candidate `C-derived` MODEL (layer `candidate-model`), plan-008 Issue
//! 2.3: an OPTIONAL progress class that is a PURE FUNCTION of authoritative
//! app state through a mapping table DECLARED WITH THE APP SPEC. Nothing is
//! stored: there is no class register, no class write operation and no
//! class field on any node. Every element below is a PROPOSED MODEL, not
//! shipped pim support.
//!
//! Declared mapping tables (a proposed AppSpec `[classes]` table; the
//! shipped and variant spec files do NOT contain one, so the model keys each
//! table by the identity label of the spec it is declared with, [`table`]):
//!
//! * `CM-1@H1` (issue@v1) and `CM-1@H3` (issue@v3x): every issue kind,
//!   open|blocked|deferred -> to-do, in_progress -> in-progress,
//!   closed -> done (scenarios.json policy CM-1).
//! * `CM-2@H2` (issue@v2x): as CM-1 but blocked -> in-progress and
//!   review -> in-progress (policy CM-2).
//! * `CM-1@P1` (provenance@v1): claim proposed|contested -> in-progress,
//!   accepted|retracted -> done; source/evidence open -> to-do,
//!   closed -> done.
//! * guidance@v1 (G1) declares NO table: CM-1 deliberately leaves guidance
//!   unmapped, so every guidance record is "no-class" - a first-class
//!   answer, never an error and never a default class.
//!
//! Derivation (`CD-RULE`): class = table[kind][status] where status is the
//! library EFFECTIVE status (core close register outranks props.status; the
//! legacy-interpretation rule LEGACY-CLASS-1 reports a divergence
//! diagnostic when the two disagree instead of resolving it silently). A
//! kind or status the bound spec does not declare yields NO class plus an
//! explicit diagnostic; an unbound namespace yields "no class / unbound".
//!
//! Class events (`CD-EVENTS`, candidate model; the shipped library emits
//! only Close / GateResolved): a class-boundary event is DERIVED on read by
//! folding the journal and diffing the class before and after each iota of
//! the node; each boundary is linked to the iota (ordinary transition) that
//! caused it. Re-deriving dispatches nothing. A mapping change (rebind) is a
//! RECLASSIFICATION reported by comparing two interpretations of the same
//! state; it writes nothing and emits no event unless a contract proposes
//! one (none is proposed here).
//!
//! MIT, James Dixson.

#![allow(dead_code)]

use serde_json::{Value, json};

use crate::common::{Binds, NodeRec, Snap};

/// New schema elements this candidate needs (none shipped).
pub const SCHEMA: &[&str] = &[
    "AppSpec [classes] table per app/kind/status (CM-*), versioned with the spec; optional per app",
    "class query (pure function of state + bound spec)",
    "derived class-boundary trace (diff of the class across journal positions; read-time, proposed)",
];

fn issue_rows(cm2: bool) -> Value {
    let mut r = json!({"open": "to-do", "blocked": "to-do", "deferred": "to-do", "in_progress": "in-progress", "closed": "done"});
    if cm2 {
        r["blocked"] = json!("in-progress");
        r["review"] = json!("in-progress");
    }
    r
}

/// The class table declared with the spec labelled `spec_label`, or None
/// when that app declares no classes.
pub fn table(spec_label: &str) -> Option<Value> {
    let (name, app, rows) = match spec_label {
        // NOT a declared mapping: the FORCED universal table used only by
        // the S-49.b counterexample (guidance forced into classes).
        "G1-FORCED" => (
            "CM-U (FORCED universal mapping; not app-declared)",
            "guidance",
            json!({"*": {"active": "in-progress", "superseded": "done", "retired": "done"}}),
        ),
        "H1" => ("CM-1@H1", "issue", json!({"*": issue_rows(false)})),
        "H3" => ("CM-1@H3", "issue", json!({"*": issue_rows(false)})),
        "H2" => ("CM-2@H2", "issue", json!({"*": issue_rows(true)})),
        "P1" => (
            "CM-1@P1",
            "provenance",
            json!({
                "claim": {"proposed": "in-progress", "contested": "in-progress", "accepted": "done", "retracted": "done"},
                "source": {"open": "to-do", "closed": "done"},
                "evidence": {"open": "to-do", "closed": "done"}
            }),
        ),
        _ => return None,
    };
    Some(json!({"name": name, "app": app, "rows": rows}))
}

/// Core register and `props.status` disagree (legacy dual state).
pub fn divergence(n: &NodeRec) -> Option<String> {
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

/// Which status the derivation reads.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Read {
    /// Library effective status (default).
    Effective,
    /// `props.status` only (core register ignored), S-39.
    AppStatus,
}

/// Class of node record `n` under the bindings: `{class, source,
/// interpretation, diagnostics}`. `class` is null whenever no class
/// applies; the reason is always stated.
pub fn of_node(binds: &Binds, n: &NodeRec, read: Read) -> Value {
    if n.tombstoned {
        return json!({"class": null, "source": "existence-removed (tombstoned); no class", "interpretation": null, "diagnostics": []});
    }
    let Some((label, spec, _)) = binds.get(&n.ns) else {
        let mut d = vec![format!(
            "unbound namespace {}: no spec, no class table",
            n.ns
        )];
        d.extend(divergence(n));
        return json!({"class": null, "source": "no class / unbound",
            "interpretation": null, "diagnostics": d});
    };
    let Some(t) = table(label) else {
        return json!({"class": null, "source": format!("no-class (unmapped app {})", spec.app.name),
            "interpretation": format!("{}@{} ({label}) declares no class table", spec.app.name, spec.app.version),
            "diagnostics": [format!("no-class: app {} declares no progress classes", spec.app.name)]});
    };
    let tname = t["name"].as_str().unwrap().to_string();
    let status = match read {
        Read::Effective => n.eff.clone(),
        Read::AppStatus => n.app_status.clone().unwrap_or_else(|| "(unset)".into()),
    };
    let mut diags: Vec<String> = vec![];
    if let Some(d) = divergence(n) {
        diags.push(d);
    }
    let Some(k) = spec.kind(&n.kind) else {
        diags.push(format!(
            "unmapped: kind {} not declared by {}@{} ({label}); no {tname} row",
            n.kind, spec.app.name, spec.app.version
        ));
        return json!({"class": null, "source": "unmapped", "interpretation": tname, "diagnostics": diags});
    };
    if !k.statuses.iter().any(|s| s == &status) {
        diags.push(format!(
            "status {status} not declared by current spec {}@{} ({label}); no class derived",
            spec.app.name, spec.app.version
        ));
        return json!({"class": null, "source": "unmapped", "interpretation": tname, "diagnostics": diags});
    }
    let row = t["rows"].get(&n.kind).or_else(|| t["rows"].get("*"));
    match row.and_then(|r| r.get(&status)).and_then(Value::as_str) {
        Some(c) => json!({"class": c, "source": format!("derived: {tname} {}/{status}", n.kind),
            "interpretation": tname, "diagnostics": diags}),
        None => {
            diags.push(format!(
                "unmapped: {}/{status} has no row in {tname}",
                n.kind
            ));
            json!({"class": null, "source": "unmapped", "interpretation": tname, "diagnostics": diags})
        }
    }
}

/// Class of node `id` in snapshot `st` (effective-status reading).
pub fn classify(st: &Snap, binds: &Binds, id: &str) -> Value {
    match st.nodes.get(id) {
        None => {
            json!({"class": null, "source": "absent from state", "interpretation": null, "diagnostics": []})
        }
        Some(n) => of_node(binds, n, Read::Effective),
    }
}

/// The only way to change a derived class is a state transition: a class
/// write is refused by construction (no operation exists; nothing is
/// journaled).
pub fn write_attempt(requested: &str) -> Value {
    json!({"outcome": "refused", "requested": requested,
        "diagnostic": "class is derived from app status; no class register or class write operation exists (change the state instead)",
        "journal_writes": 0})
}

/// Every declared status of `kind` that maps to `class` under the table
/// bound to `ns` (a representational property of the mapping).
pub fn statuses_mapping_to(binds: &Binds, ns: &str, kind: &str, class: &str) -> Vec<String> {
    let Some((label, spec, _)) = binds.get(ns) else {
        return vec![];
    };
    let (Some(t), Some(k)) = (table(label), spec.kind(kind)) else {
        return vec![];
    };
    let row = t["rows"].get(kind).or_else(|| t["rows"].get("*")).cloned();
    k.statuses
        .iter()
        .filter(|s| {
            row.as_ref()
                .and_then(|r| r.get(s.as_str()))
                .and_then(Value::as_str)
                == Some(class)
        })
        .cloned()
        .collect()
}
