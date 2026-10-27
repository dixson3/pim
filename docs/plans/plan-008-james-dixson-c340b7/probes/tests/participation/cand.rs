//! Candidate DISPATCH for the participation suite: `Cand::P` routes to
//! `p_model.rs`, `Cand::D` to `d_model.rs`. This file only forwards calls
//! and renders results with fixture labels; it computes no participation,
//! precedence or membership itself (execution brief rule 5). The scenario
//! drivers (`scen_a.rs`, `scen_b.rs`) perform the same user-visible
//! operations against either candidate and compare with the frozen oracle.
//!
//! MIT, James Dixson.

#![allow(dead_code)]

use std::path::{Path, PathBuf};

use pim_core::{AppSpec, Iota, Op, Projection};
use serde_json::{Value, json};

use crate::common::{Binds, EdgeSel, Pol, Snap, explain};
use crate::d_model as d;
use crate::fixture::*;
use crate::p_model as p;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Cand {
    P,
    D,
}

impl Cand {
    pub fn name(self) -> &'static str {
        match self {
            Cand::P => "P",
            Cand::D => "D",
        }
    }
    /// Property key of the node-level shared decision.
    pub fn key(self) -> &'static str {
        match self {
            Cand::P => p::NODE_REG,
            Cand::D => d::OVR,
        }
    }
    pub fn edge_prefix(self) -> &'static str {
        match self {
            Cand::P => p::EDGE_REG,
            Cand::D => d::EDGE_OVR,
        }
    }
    pub fn schema(self) -> &'static [&'static str] {
        match self {
            Cand::P => p::SCHEMA,
            Cand::D => d::SCHEMA,
        }
    }
    /// What the shared decision is called in this candidate.
    pub fn decision(self) -> &'static str {
        match self {
            Cand::P => "register",
            Cand::D => "override",
        }
    }
    pub fn part(self, st: &Snap, b: &Binds, id: &str) -> Value {
        match self {
            Cand::P => p::node_part(st, id),
            Cand::D => d::node_part(st, b, id),
        }
    }
    pub fn epart(self, st: &Snap, b: &Binds, eid: &str) -> Value {
        match self {
            Cand::P => p::edge_part(st, eid),
            Cand::D => d::edge_part(st, b, eid),
        }
    }
    pub fn list(
        self,
        st: &Snap,
        b: &Binds,
        pol: &Pol,
        local: Option<&Path>,
        inc_x: bool,
    ) -> Vec<String> {
        match self {
            Cand::P => {
                let l = local.map(p::read_local);
                p::listing(st, pol, l.as_ref(), inc_x)
            }
            Cand::D => {
                let l = local.map(d::read_local);
                d::listing(st, b, pol, l.as_ref(), inc_x)
            }
        }
    }
    pub fn why(self, st: &Snap, b: &Binds, pol: &Pol, id: &str, local: Option<&Path>) -> Value {
        let r = match self {
            Cand::P => {
                let l = local.map(p::read_local);
                p::member(st, pol, id, l.as_ref(), false)
            }
            Cand::D => {
                let l = local.map(d::read_local);
                d::member(st, b, pol, id, l.as_ref(), false)
            }
        };
        r.unwrap_or(json!({"member": false, "reason": "out of listing scope"}))
    }
    pub fn compose(
        self,
        st: &Snap,
        b: &Binds,
        ids: &[String],
        local: Option<&Path>,
    ) -> Vec<String> {
        match self {
            Cand::P => {
                let l = local.map(p::read_local);
                p::compose(st, ids, l.as_ref())
            }
            Cand::D => {
                let l = local.map(d::read_local);
                d::compose(st, b, ids, l.as_ref())
            }
        }
    }
    pub fn edges(self, st: &Snap, b: &Binds, scope: &[&str], sel: &EdgeSel) -> Vec<String> {
        match self {
            Cand::P => p::edges(st, b, scope, sel, false),
            Cand::D => d::edges(st, b, scope, sel, false),
        }
    }
}

/// A scratch store, the bindings the models read, and the candidate.
pub struct R {
    pub w: W,
    pub b: Binds,
    pub c: Cand,
}

pub fn bind(space: &str, label: &str, spec: AppSpec) -> (String, (String, AppSpec, String)) {
    (space.into(), (label.into(), spec, d::map_for(label)))
}
pub fn b_w() -> Binds {
    [bind("w", "H1", issue())].into_iter().collect()
}
pub fn b_g() -> Binds {
    [bind("g", "G1", guidance())].into_iter().collect()
}
pub fn b_p() -> Binds {
    [bind("p", "P1", provenance())].into_iter().collect()
}
pub fn b_all() -> Binds {
    [
        bind("w", "H1", issue()),
        bind("g", "G1", guidance()),
        bind("p", "P1", provenance()),
    ]
    .into_iter()
    .collect()
}

impl R {
    pub fn new(c: Cand, w: W, b: Binds) -> R {
        R { w, b, c }
    }
    pub fn issue(c: Cand, label: &str) -> R {
        R::new(
            c,
            fx_issue(
                &format!("{}-{label}", c.name()),
                Backend::Sqlite,
                "probe-r1",
            ),
            b_w(),
        )
    }
    pub fn st(&mut self) -> Snap {
        Snap::read(&self.w.proj())
    }
    pub fn part(&mut self, l: &str) -> Value {
        let st = self.st();
        let id = self.w.hex(l);
        self.c.part(&st, &self.b, &id)
    }
    pub fn pv(&mut self, l: &str) -> Value {
        self.part(l)["participation"].clone()
    }
    pub fn epart(&mut self, el: &str) -> Value {
        let st = self.st();
        let id = self.w.hex(el);
        self.c.epart(&st, &self.b, &id)
    }
    /// Write the shared decision of node `l` (None = clear). Journaled.
    pub fn set(&mut self, l: &str, v: Option<&str>, by: &str) -> pim_core::Result<usize> {
        match self.c {
            Cand::P => p::write(&mut self.w, l, v, by),
            Cand::D => d::write(&mut self.w, l, v, by),
        }
    }
    pub fn excl(&mut self, l: &str, by: &str) -> usize {
        self.set(l, Some("Excluded"), by).expect("exclude")
    }
    pub fn incl(&mut self, l: &str, by: &str) -> usize {
        self.set(l, Some("Included"), by).expect("include")
    }
    pub fn clear(&mut self, l: &str, by: &str) -> usize {
        self.set(l, None, by).expect("clear")
    }
    pub fn set_edge(&mut self, el: &str, v: Option<&str>, by: &str) -> pim_core::Result<usize> {
        match self.c {
            Cand::P => p::write_edge(&mut self.w, el, v, by),
            Cand::D => d::write_edge(&mut self.w, el, v, by),
        }
    }
    pub fn coupled(&mut self, l: &str, op: Op, v: &str, by: &str) -> pim_core::Result<usize> {
        match self.c {
            Cand::P => p::coupled(&mut self.w, l, op, v, by),
            Cand::D => d::coupled(&mut self.w, l, op, v, by),
        }
    }
    pub fn local(&mut self, agent: &str, labels: &[&str]) -> PathBuf {
        let hexes: Vec<String> = labels.iter().map(|l| self.w.hex(l)).collect();
        match self.c {
            Cand::P => p::write_local(&self.w, agent, &hexes),
            Cand::D => d::write_local(&self.w, agent, &hexes),
        }
    }
    pub fn list(&mut self, pol: &Pol, local: Option<&Path>) -> Vec<String> {
        let st = self.st();
        let ids = self.c.list(&st, &self.b, pol, local, false);
        self.w.l.names(ids)
    }
    pub fn list_x(&mut self, pol: &Pol) -> Vec<String> {
        let st = self.st();
        let ids = self.c.list(&st, &self.b, pol, None, true);
        self.w.l.names(ids)
    }
    pub fn why(&mut self, pol: &Pol, l: &str, local: Option<&Path>) -> Value {
        let st = self.st();
        let id = self.w.hex(l);
        self.c.why(&st, &self.b, pol, &id, local)
    }
    pub fn compose(&mut self, ids: &[String], local: Option<&Path>) -> Vec<String> {
        let st = self.st();
        let v = self.c.compose(&st, &self.b, ids, local);
        self.w.l.names(v)
    }
    pub fn edges(&mut self, scope: &[&str], sel: &EdgeSel) -> Vec<String> {
        let st = self.st();
        let v = self.c.edges(&st, &self.b, scope, sel);
        self.w.l.names(v)
    }
    pub fn explain(&mut self, space: &str) -> Value {
        let p = self.w.proj();
        explain(&self.w, &self.b, &p, space)
    }
    pub fn explain_of(&self, p: &Projection, space: &str) -> Value {
        explain(&self.w, &self.b, p, space)
    }
    /// Shipped app list verb (e.g. guidance `recall`) as node hexes.
    pub fn verb_ids(&mut self, verb: &str, args: &[(&str, &str)]) -> Vec<String> {
        let v = self.w.app(verb, args, None).expect("list verb");
        v["nodes"]
            .as_array()
            .unwrap()
            .iter()
            .map(|n| n["id"].as_str().unwrap().to_string())
            .collect()
    }
    /// Journal entries of `space` appended after the first `n0`, rendered.
    pub fn new_ops(&mut self, space: &str, n0: usize) -> Vec<Value> {
        let ops = self.w.ops(space);
        ops.iter().skip(n0).map(|i| render(&self.w, i)).collect()
    }
    /// Representational cost record for one user intent.
    pub fn cost(&self, intent: &str, writes: usize) -> Value {
        json!({"candidate": self.c.name(), "user_intent": intent, "journal_writes": writes})
    }
}

/// Field name with a trailing edge/node hex replaced by its fixture label.
pub fn relabel(w: &W, field: &str) -> String {
    if let Some((pre, hex)) = field.rsplit_once('.')
        && hex.len() >= 32
        && hex.chars().all(|c| c.is_ascii_hexdigit())
    {
        return format!("{pre}.{}", w.l.name(hex));
    }
    field.to_string()
}

/// One journal entry as `{op, [field, value], target, by}` with labels.
pub fn render(w: &W, i: &Iota) -> Value {
    let by = i.by.as_ref().map(|a| a.as_str().to_string());
    let target = w.l.name(&i.target.to_hex());
    match &i.op {
        Op::Set { field, value } => {
            json!({"op": "set", "field": relabel(w, field), "value": value, "target": target, "by": by})
        }
        o => json!({"op": op_tag(o), "target": target, "by": by}),
    }
}

/// True for an entry that is a workflow/lifecycle transition
/// (status Set, Close, Reopen, Tombstone).
pub fn is_workflow(i: &Iota) -> bool {
    matches!(&i.op, Op::Set { field, .. } if field == "status")
        || matches!(i.op, Op::Close { .. } | Op::Reopen | Op::Tombstone)
}
