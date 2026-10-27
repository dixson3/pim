//! Candidate DISPATCH and NEUTRAL helpers for the classes suite (Issue 2.3).
//!
//! * [`CC`] routes class queries / transitions / event traces to
//!   `c_derived.rs` (C-derived) or `c_register.rs` (C-register). This file
//!   computes no class itself (execution brief rule 5).
//! * [`X`] = a scratch store + the spec bindings + the candidate. C is a
//!   cross-cutting OPTIONAL dimension: visibility / participation answers
//!   come from a named BASE candidate re-used from Issues 2.1/2.2
//!   ([`Base`]: V-rich = `views_only/model.rs`, P = `participation/p_model.rs`,
//!   D = `participation/d_model.rs`, all included unchanged by `#[path]`),
//!   and every result that relies on one names it in `detail.base`.
//! * [`steps`] folds a journal iota by iota (library `Materializer::fold`,
//!   probe technique) so ordinary transitions can be read as status changes;
//!   neither candidate's class logic lives there.
//!
//! MIT, James Dixson.

#![allow(dead_code)]

use std::collections::BTreeMap;

use pim_core::{AppSpec, Iota, Materializer, MergeTable, NodeId, Op, Projection};
use serde_json::{Value, json};

use crate::c_derived as cd;
use crate::c_register as cr;
use crate::cand::{b_g, b_p, b_w, bind};
use crate::common::{Binds, NodeRec, Pol, Snap, explain};
use crate::fixture::*;
use crate::v_model as vm;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CC {
    Derived,
    Register,
}

impl CC {
    pub fn name(self) -> &'static str {
        match self {
            CC::Derived => "C-derived",
            CC::Register => "C-register",
        }
    }
    pub fn tag(self) -> &'static str {
        match self {
            CC::Derived => "cd",
            CC::Register => "cr",
        }
    }
    pub fn schema(self) -> &'static [&'static str] {
        match self {
            CC::Derived => cd::SCHEMA,
            CC::Register => cr::SCHEMA,
        }
    }
}

/// Visibility / participation base a class result is layered on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Base {
    V,
    P,
    D,
}

impl Base {
    pub fn name(self) -> &'static str {
        match self {
            Base::V => "V-rich (Issue 2.1 model, views_only/model.rs)",
            Base::P => "P (Issue 2.2 model, participation/p_model.rs)",
            Base::D => "D (Issue 2.2 model, participation/d_model.rs)",
        }
    }
}

/// A user-visible transition, performed by C-derived through the SHIPPED
/// verb and by C-register through its coupled verb (same state ops + a
/// register Set in one batch).
#[derive(Clone, Copy, Debug)]
pub enum T<'a> {
    Status(&'a str),
    Claim,
    Close(Option<&'a str>),
    Reopen,
}

pub struct X {
    pub w: W,
    pub b: Binds,
    pub c: CC,
    /// Register writes made by CR-SEED (0 for C-derived).
    pub seed_writes: usize,
    /// Journal length per namespace when the scenario window opened (after
    /// fixture construction and CR-SEED): [`X::events`] reports only steps
    /// inside the window.
    pub marks: BTreeMap<String, usize>,
}

fn marks_of(w: &mut W, b: &Binds) -> BTreeMap<String, usize> {
    b.keys().map(|s| (s.clone(), w.ops(s).len())).collect()
}

pub fn b_gp() -> Binds {
    [bind("g", "G1", guidance()), bind("p", "P1", provenance())]
        .into_iter()
        .collect()
}

impl X {
    /// Wrap a store; C-register seeds its registers (CR-SEED).
    pub fn new(c: CC, mut w: W, b: Binds) -> X {
        let seed_writes = match c {
            CC::Derived => 0,
            CC::Register => cr::seed(&mut w, &b),
        };
        let marks = marks_of(&mut w, &b);
        X {
            w,
            b,
            c,
            seed_writes,
            marks,
        }
    }
    /// Wrap a store WITHOUT seeding (legacy fixtures, replicas).
    pub fn raw(c: CC, mut w: W, b: Binds) -> X {
        let marks = marks_of(&mut w, &b);
        X {
            w,
            b,
            c,
            seed_writes: 0,
            marks,
        }
    }
    pub fn issue(c: CC, label: &str) -> X {
        let w = fx_issue(&format!("{}-{label}", c.tag()), Backend::Sqlite, "probe-r1");
        X::new(c, w, b_w())
    }
    pub fn prov(c: CC, label: &str) -> X {
        X::new(c, fx_prov(&format!("{}-{label}", c.tag())), b_p())
    }
    pub fn guide(c: CC, label: &str) -> X {
        X::new(c, fx_guide(&format!("{}-{label}", c.tag())), b_g())
    }
    pub fn st(&mut self) -> Snap {
        Snap::read(&self.w.proj())
    }
    /// Class query of node `l` (candidate's own model).
    pub fn class(&mut self, l: &str) -> Value {
        let st = self.st();
        let id = self.w.hex(l);
        self.class_in_snap(&st, &id)
    }
    pub fn class_in_snap(&self, st: &Snap, id: &str) -> Value {
        class_at(self.c, &self.b, st, id)
    }
    pub fn class_in(&self, p: &Projection, l: &str) -> Value {
        let st = Snap::read(p);
        self.class_in_snap(&st, &self.w.hex(l))
    }
    /// Class value (string or null).
    pub fn cls(&mut self, l: &str) -> Value {
        self.class(l)["class"].clone()
    }
    /// Progress answer: the class, or "none" when no class applies.
    pub fn prog(&mut self, l: &str) -> String {
        progress(&self.class(l))
    }
    fn space_of(&mut self, l: &str) -> String {
        let id = self.w.nid(l);
        self.w
            .proj()
            .get(&id)
            .map(|n| n.ns.as_str().to_string())
            .unwrap_or_else(|| "w".into())
    }
    /// Perform transition `t` on `l` as actor `by`. Returns journal entries.
    pub fn go(&mut self, l: &str, t: T, by: &str) -> pim_core::Result<usize> {
        let space = self.space_of(l);
        self.w.use_ns(&space);
        let n0 = self.w.ops(&space).len();
        let hex = self.w.hex(l);
        match self.c {
            CC::Derived => {
                match t {
                    T::Status(s) => self.w.update(l, Some(s), &[], Some(by)).map(|_| ())?,
                    T::Claim => self.w.app("claim", &[("id", &hex)], Some(by)).map(|_| ())?,
                    T::Close(Some(r)) => self
                        .w
                        .app("close", &[("id", &hex), ("reason", r)], Some(by))
                        .map(|_| ())?,
                    T::Close(None) => self.w.app("close", &[("id", &hex)], Some(by)).map(|_| ())?,
                    T::Reopen => self
                        .w
                        .app("reopen", &[("id", &hex)], Some(by))
                        .map(|_| ())?,
                }
                Ok(self.w.ops(&space).len() - n0)
            }
            CC::Register => {
                let (ops, target) = transition_ops(t, by);
                cr::coupled(&mut self.w, &self.b, l, ops, target, by).map(|x| x.0)
            }
        }
    }
    /// Shipped verb regardless of candidate (C-register: register drifts).
    pub fn shipped(&mut self, l: &str, t: T, by: &str) -> pim_core::Result<usize> {
        let c = self.c;
        self.c = CC::Derived;
        let r = self.go(l, t, by);
        self.c = c;
        r
    }
    pub fn explain(&mut self, space: &str) -> Value {
        let p = self.w.proj();
        explain(&self.w, &self.b, &p, space)
    }
    /// Ordinary transitions and class events of node `l` in `space`, within
    /// the scenario window (journal positions after [`X::marks`]).
    pub fn events(&mut self, space: &str, l: &str) -> (Vec<Value>, Vec<Value>) {
        let ops = self.w.ops(space);
        let from = self.marks.get(space).copied().unwrap_or(0);
        events_from(self, &ops, l, from)
    }
    pub fn cost(&self, intent: &str, writes: usize) -> Value {
        json!({"candidate": self.c.name(), "user_intent": intent, "journal_writes": writes})
    }
    /// Classes of every node of `space` as {label: class value}.
    pub fn classes(&mut self, space: &str) -> Value {
        let st = self.st();
        let m: BTreeMap<String, Value> = st
            .nodes
            .values()
            .filter(|n| n.ns == space)
            .map(|n| (self.w.l.name(&n.id), self.class_in_snap(&st, &n.id)))
            .collect();
        json!(m)
    }
    /// Base listing (labels) of `def` / `pol` in the named base.
    pub fn v_list(&mut self, def: &Value) -> Vec<String> {
        let p = self.w.proj();
        let st = v_state(&p, &self.b);
        self.w.l.names(vm::eval(&st, def).nodes)
    }
    pub fn v_eval(&mut self, def: &Value) -> vm::ViewOut {
        let p = self.w.proj();
        let st = v_state(&p, &self.b);
        vm::eval(&st, def)
    }
    pub fn pd_list(&mut self, base: Base, pol: &Pol) -> Vec<String> {
        let st = self.st();
        let ids = match base {
            Base::P => crate::p_model::listing(&st, pol, None, false),
            Base::D => crate::d_model::listing(&st, &self.b, pol, None, false),
            Base::V => panic!("use v_list for V"),
        };
        self.w.l.names(ids)
    }
    /// Shared participation decision of the base (P register / D override).
    pub fn pd_set(&mut self, base: Base, l: &str, v: Option<&str>, by: &str) -> usize {
        match base {
            Base::P => crate::p_model::write(&mut self.w, l, v, by).expect("P register"),
            Base::D => crate::d_model::write(&mut self.w, l, v, by).expect("D override"),
            Base::V => panic!("V has no per-object decision"),
        }
    }
    pub fn pd_part(&mut self, base: Base, l: &str) -> Value {
        let st = self.st();
        let id = self.w.hex(l);
        match base {
            Base::P => crate::p_model::node_part(&st, &id),
            Base::D => crate::d_model::node_part(&st, &self.b, &id),
            Base::V => json!({"participation": null, "source": "V has no participation"}),
        }
    }
    /// Shipped app list verb (e.g. guidance `recall`) as labels.
    pub fn verb_list(&mut self, space: &str, verb: &str, args: &[(&str, &str)]) -> Vec<String> {
        self.w.use_ns(space);
        let v = self.w.app(verb, args, None).expect("list verb");
        self.w.ids_of(&v)
    }
}

/// Class query of candidate `c` under bindings `b` (dispatch only).
pub fn class_at(c: CC, b: &Binds, st: &Snap, id: &str) -> Value {
    match c {
        CC::Derived => cd::classify(st, b, id),
        CC::Register => cr::class_of(st, b, id),
    }
}

/// The state ops the shipped verbs write, and the status they lead to.
pub fn transition_ops(t: T, by: &str) -> (Vec<Op>, &'static str) {
    let set = |f: &str, v: Value| Op::Set {
        field: f.into(),
        value: v,
    };
    match t {
        T::Status(s) => (
            vec![set("status", json!(s))],
            match s {
                "open" => "open",
                "in_progress" => "in_progress",
                "blocked" => "blocked",
                "deferred" => "deferred",
                "closed" => "closed",
                "review" => "review",
                "accepted" => "accepted",
                "contested" => "contested",
                "retracted" => "retracted",
                "proposed" => "proposed",
                "active" => "active",
                "retired" => "retired",
                "superseded" => "superseded",
                other => panic!("unknown target status {other}"),
            },
        ),
        T::Claim => (
            vec![
                set("status", json!("in_progress")),
                set("assignee", json!(by)),
            ],
            "in_progress",
        ),
        T::Close(r) => (
            vec![Op::Close {
                reason: r.map(String::from),
            }],
            "closed",
        ),
        T::Reopen => (vec![set("status", json!("open")), Op::Reopen], "open"),
    }
}

/// V-rich snapshot of a projection under the bindings.
pub fn v_state(p: &Projection, b: &Binds) -> vm::St {
    let specs: Vec<(&str, AppSpec)> = b
        .iter()
        .map(|(n, (_, s, _))| (n.as_str(), s.clone()))
        .collect();
    vm::St::read(p, &specs, vm::Interp::Effective)
}

/// Progress answer of a class query value.
pub fn progress(v: &Value) -> String {
    v["class"]
        .as_str()
        .filter(|c| *c != "none")
        .map(String::from)
        .unwrap_or_else(|| "none".into())
}

// ================================================================ journal steps (neutral)

pub struct Step {
    pub at: u64,
    pub replica: String,
    pub by: Option<String>,
    pub op: String,
    pub before: Option<NodeRec>,
    pub after: Option<NodeRec>,
}

/// Fold `ops` in order (library `Materializer::fold`); one [`Step`] per
/// iota targeting `id`. PROBE TECHNIQUE (no history/event API exists).
pub fn steps(ops: &[Iota], id: &NodeId, from: usize) -> Vec<Step> {
    let mut p = Projection::new();
    let mt = MergeTable::new();
    let hex = id.to_hex();
    let mut out = vec![];
    for (k, i) in ops.iter().enumerate() {
        if k < from {
            p.fold(i, &mt);
            continue;
        }
        let before = if i.target == *id {
            Snap::read(&p).nodes.get(&hex).cloned()
        } else {
            None
        };
        p.fold(i, &mt);
        if i.target == *id {
            out.push(Step {
                at: i.lamport,
                replica: i.replica.as_str().to_string(),
                by: i.by.as_ref().map(|a| a.as_str().to_string()),
                op: op_name(&i.op),
                before,
                after: Snap::read(&p).nodes.get(&hex).cloned(),
            });
        }
    }
    out
}

pub fn op_name(op: &Op) -> String {
    match op {
        Op::Set { field, .. } => format!("set:{field}"),
        o => op_tag(o),
    }
}

/// Ordinary transitions (effective-status changes) among `steps`.
pub fn transitions(steps: &[Step], label: &str) -> Vec<Value> {
    steps
        .iter()
        .filter_map(|s| match (&s.before, &s.after) {
            (Some(b), Some(a)) if b.eff != a.eff => Some(json!({
                "node": label, "from": b.eff, "to": a.eff, "by": s.by, "op": s.op,
                "identity": format!("{}@{}", s.at, s.replica),
            })),
            _ => None,
        })
        .collect()
}

/// Ordinary transitions and the candidate's class events for node `l`.
pub fn events_of(x: &X, ops: &[Iota], l: &str) -> (Vec<Value>, Vec<Value>) {
    events_from(x, ops, l, 0)
}

/// As [`events_of`], reporting only journal positions `>= from`.
pub fn events_from(x: &X, ops: &[Iota], l: &str, from: usize) -> (Vec<Value>, Vec<Value>) {
    let id = x.w.nid(l);
    let ss = steps(ops, &id, from);
    let tr = transitions(&ss, l);
    let ev = match x.c {
        CC::Derived => ss
            .iter()
            .filter_map(|s| {
                let (b, a) = (s.before.as_ref()?, s.after.as_ref()?);
                let cb = cd::of_node(&x.b, b, cd::Read::Effective)["class"].clone();
                let ca = cd::of_node(&x.b, a, cd::Read::Effective)["class"].clone();
                (cb != ca).then(|| {
                    json!({"node": l, "from": cb, "to": ca, "kind": "derived-boundary",
                        "caused_by": {"op": s.op, "transition": format!("{}->{}", b.eff, a.eff), "identity": format!("{}@{}", s.at, s.replica)}})
                })
            })
            .collect(),
        CC::Register => {
            let mut out = vec![];
            for (k, s) in ss.iter().enumerate() {
                let (Some(b), Some(a)) = (s.before.as_ref(), s.after.as_ref()) else {
                    continue;
                };
                let (rb, ra) = (cr::reg(b), cr::reg(a));
                if rb == ra {
                    continue;
                }
                // Link to the transition in the same apply batch: walk back
                // over contiguous lamports of the same actor.
                let mut cause = Value::Null;
                let mut at = s.at;
                for p in ss[..k].iter().rev() {
                    if p.at + 1 != at || p.by != s.by {
                        break;
                    }
                    at = p.at;
                    if let (Some(pb), Some(pa)) = (&p.before, &p.after)
                        && pb.eff != pa.eff
                    {
                        cause = json!({"op": p.op, "transition": format!("{}->{}", pb.eff, pa.eff), "identity": format!("{}@{}", p.at, p.replica)});
                        break;
                    }
                }
                out.push(json!({"node": l, "from": rb, "to": ra, "kind": "register-write", "by": s.by,
                    "identity": format!("{}@{}", s.at, s.replica), "caused_by": cause}));
            }
            out
        }
    };
    (tr, ev)
}

/// `"from->to"` strings of an event list.
pub fn arrows(v: &[Value]) -> Vec<String> {
    v.iter()
        .map(|e| {
            format!(
                "{}->{}",
                e["from"].as_str().unwrap_or("null"),
                e["to"].as_str().unwrap_or("null")
            )
        })
        .collect()
}

// ================================================================ single-axis analysis

/// One record of the S-48 matrix: (label, progress, work-visible,
/// record-visible).
pub type Rec = (String, String, bool, bool);

/// Encode the measured (progress, visibility) pairs on ONE
/// Included/Active/Excluded axis under both readings of "Active" and report
/// what that axis cannot carry. Declared encodings (analysis only):
///
/// * progress reading: hidden -> Excluded, else in-progress -> Active, else
///   Included. A hidden record with a class loses its class; a hidden
///   in-progress record needs Excluded AND Active (collision).
/// * participation reading: Active = participating/live (visible in its
///   default listing), Excluded = hidden; no value carries progress, so
///   every record with a class loses it, and a done record listed in its
///   record listing is "Active" while done.
pub fn single_axis(recs: &[Rec]) -> Value {
    let mut enc_p = BTreeMap::new();
    let mut enc_q = BTreeMap::new();
    let mut unrep = vec![];
    let mut collide = vec![];
    let mut lost = vec![];
    let mut active_done = vec![];
    for (l, pr, vis, rec) in recs {
        let e = if !vis {
            "Excluded"
        } else if pr == "in-progress" {
            "Active"
        } else {
            "Included"
        };
        enc_p.insert(l.clone(), e);
        if !vis && pr != "none" {
            unrep.push(l.clone());
        }
        if !vis && pr == "in-progress" {
            collide.push(l.clone());
        }
        enc_q.insert(l.clone(), if *vis { "Active" } else { "Excluded" });
        if pr != "none" {
            lost.push(l.clone());
        }
        if pr == "done" && *rec {
            active_done.push(l.clone());
        }
    }
    for v in [&mut unrep, &mut collide, &mut lost, &mut active_done] {
        v.sort();
    }
    json!({
        "progress_reading": {"encoding": enc_p, "unrepresentable": unrep, "collision_excluded_plus_active": collide},
        "participation_reading": {"encoding": enc_q, "progress_lost": lost, "active_while_done_in_record_listing": active_done},
    })
}
