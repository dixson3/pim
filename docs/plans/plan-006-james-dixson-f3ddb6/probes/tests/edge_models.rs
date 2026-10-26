//! plan-006 Issue 3.1: ISOLATED REFERENCE MODELS of three edge-identity
//! strategies (MODEL layer), run after the lifecycle investigation.
//!
//! Every result printed by this target is a **MODEL** result. The models are
//! pure Rust, self-contained in this file, and never call a production write
//! path. They add no production operation and no public update API, and they
//! certify nothing about pim's backends or any future client. `pim_core` is
//! used only by the MIG-001 cases, which decode the FROZEN fixture iotas
//! (`fixtures/legacy/ops.json`, `fixtures/baseline-ops.json`) and recompute
//! their birth ids with the production hash function.
//!
//! Strategies (plan Issue 3.1; ADR 0004 audit options A/B/C):
//! * I1 fresh replacement ids: every add derives a fresh content-hash id;
//!   "update" = remove + add under a new id (approximates current public
//!   behaviour, A18);
//! * I2 stable birth/instance ids: the birth id survives payload edits,
//!   participation changes and restore. Two sub-variants for the endpoint/
//!   type QUESTION (EI-17): immutable (endpoint change = new instance) and
//!   mutable (identity-preserving retarget/retype registers);
//! * I3 relation-key ids: id = H(ns, from, type, to), so equal relations
//!   dedupe. Extra case `[I3-nsless-key]` drops `ns` from the key.
//!
//! Payload variants (EI-18): `map` = one whole-map LWW register (current
//! edge semantics, EI-04); `key` = one LWW register per top-level key, where
//! `None` = key removed and `Some("null")` = JSON null.
//!
//! Lifecycle input (proposed, NOT accepted, `design/lifecycle-adr.md`): every
//! strategy carries the A2 participation register on edges (keyed by the
//! strategy's edge id) and nodes; readiness never reads participation
//! (P-SAT); normal traversal = present ∧ edge participates ∧ target live ∧
//! target participates; history and audit ignore participation.
//!
//! Indexes (`out`, `inn`) are maintained INCREMENTALLY on every fold, like
//! production, and checked after every single fold against a recomputation
//! from the live edges (EI-11), including readiness read through the index.
//! The naive variant (old incoming entry kept on endpoint change) mirrors
//! production `merge.rs:198-208` (baseline F1) and is the oracle-sensitivity
//! control.
//!
//! Each case declares an expected disposition (S satisfies / V expected
//! counterexample / N unsupported state, with reason). A case passes iff the
//! observed disposition equals the declared one. Any other outcome, or a
//! harness panic, fails the case and the target (harness failure).
//!
//! Run: `bash docs/plans/plan-006-james-dixson-f3ddb6/probes/run.sh edge_models`.
//! MIT, James Dixson.

use std::cell::{Cell, RefCell};
use std::collections::{BTreeMap, BTreeSet};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::thread::LocalKey;

use pim_core::{Iota, Op as CoreOp};
use pim_plan006_probes::{Cases, negative_control};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

const LEGACY_OPS: &str = include_str!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/fixtures/legacy/ops.json"
));
const BASELINE_OPS: &str = include_str!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/fixtures/baseline-ops.json"
));

type Id = &'static str;
type Eid = String;

/// Total event orderings folded by every permutation check in this run.
static PERMS: AtomicUsize = AtomicUsize::new(0);
/// Count of external-reference dereferences. Nothing in fold, rebuild, sync
/// or tenant views may increment it (ADR 0013 inert pointers).
static DEREFS: AtomicUsize = AtomicUsize::new(0);

thread_local! {
    /// Oracle: keep the old incoming-index entry on endpoint change (F1 shape).
    static NAIVE_INDEX: Cell<bool> = const { Cell::new(false) };
    /// Production replay rule (EI-03): the NEWEST same-ID EdgeAdd replaces the
    /// edge wholesale (endpoints and payload). Model default: first birth wins.
    static LEGACY_REPLACE: Cell<bool> = const { Cell::new(false) };
    /// Fold ignores an EdgeAdd whose id is not the strategy's identity
    /// function of its content (production replay does NOT verify, A15).
    static VERIFY_IDS: Cell<bool> = const { Cell::new(true) };
    /// Oracle: registers keep the last ARRIVED write instead of LWW.
    static ARRIVAL_ORDER: Cell<bool> = const { Cell::new(false) };
    /// Oracle: per-key payload encodes key removal as JSON null.
    static DELETE_AS_NULL: Cell<bool> = const { Cell::new(false) };
    /// I3 variant: relation key without the namespace.
    static NSLESS_KEY: Cell<bool> = const { Cell::new(false) };
}

fn flag(f: &'static LocalKey<Cell<bool>>) -> bool {
    f.with(Cell::get)
}

/// Sets a variant flag for a scope; restores it on drop (also on panic).
struct FlagGuard(&'static LocalKey<Cell<bool>>, bool);

impl FlagGuard {
    fn set(f: &'static LocalKey<Cell<bool>>, v: bool) -> FlagGuard {
        let old = f.with(|c| c.replace(v));
        FlagGuard(f, old)
    }
}

impl Drop for FlagGuard {
    fn drop(&mut self) {
        let old = self.1;
        self.0.with(|c| c.set(old));
    }
}

// ================================================================ clocks

/// Lamport stamp; ties are broken by replica id (derived lexicographic Ord).
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
struct Stamp {
    lamport: u64,
    replica: Id,
}

/// Last-writer-wins register ordered by (stamp, value).
#[derive(Clone, Debug, PartialEq, Eq)]
struct Lww<T>(Option<(Stamp, T)>);

impl<T> Default for Lww<T> {
    fn default() -> Self {
        Lww(None)
    }
}

impl<T: Clone + Ord> Lww<T> {
    fn put(&mut self, s: &Stamp, v: &T) {
        if !flag(&ARRIVAL_ORDER)
            && let Some((cs, cv)) = &self.0
            && (cs, cv) >= (s, v)
        {
            return;
        }
        self.0 = Some((s.clone(), v.clone()));
    }
    fn get(&self) -> Option<&T> {
        self.0.as_ref().map(|(_, v)| v)
    }
}

// ================================================================ identity

fn hid(parts: &[&str]) -> Eid {
    let mut h = Sha256::new();
    for p in parts {
        h.update(p.as_bytes());
        h.update([0u8]);
    }
    hex::encode(&h.finalize()[..6])
}

/// I1/I2 birth identity: hash of the creating event's content (EI-01 shape:
/// stamp, namespace, endpoints, type, payload, actor).
#[allow(clippy::too_many_arguments)]
fn birth_id(
    ns: &str,
    lamport: u64,
    replica: &str,
    from: &str,
    to: &str,
    ty: &str,
    props: &str,
    actor: &str,
) -> Eid {
    hid(&[
        "birth",
        ns,
        &lamport.to_string(),
        replica,
        from,
        to,
        ty,
        props,
        actor,
    ])
}

/// I3 relation key: H(ns, from, type, to); `[I3-nsless-key]` drops ns.
fn rel_key(ns: &str, from: &str, ty: &str, to: &str) -> Eid {
    if flag(&NSLESS_KEY) {
        hid(&["rel", from, ty, to])
    } else {
        hid(&["rel", ns, from, ty, to])
    }
}

fn canon(v: &Value) -> String {
    let mut s = String::new();
    pim_core::model::canonical_json(v, &mut s);
    s
}

fn parse(s: &str) -> Value {
    serde_json::from_str(s).expect("model payload is JSON")
}

// ================================================================ candidates

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Strat {
    I1,
    I2,
    I3,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Pay {
    Map,
    Key,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
struct Cand {
    s: Strat,
    /// Identity-preserving endpoint/type change (only I2-mut).
    mutable: bool,
    pay: Pay,
    label: &'static str,
}

const CANDS: [Cand; 6] = [
    Cand {
        s: Strat::I1,
        mutable: false,
        pay: Pay::Map,
        label: "I1-fresh",
    },
    Cand {
        s: Strat::I2,
        mutable: false,
        pay: Pay::Key,
        label: "I2-imm-key",
    },
    Cand {
        s: Strat::I2,
        mutable: false,
        pay: Pay::Map,
        label: "I2-imm-map",
    },
    Cand {
        s: Strat::I2,
        mutable: true,
        pay: Pay::Key,
        label: "I2-mut-key",
    },
    Cand {
        s: Strat::I3,
        mutable: false,
        pay: Pay::Key,
        label: "I3-key",
    },
    Cand {
        s: Strat::I3,
        mutable: false,
        pay: Pay::Map,
        label: "I3-map",
    },
];

// ================================================================ journal

/// Replicated model operations. `EdgeRestore` is emitted only by I2;
/// `EdgeRetarget`/`EdgeRetype` only by I2-mut; `EdgeSetKey`/`EdgeSetMap`
/// only by I2/I3 (I1 has no update op). The model has no untombstone.
#[derive(Clone, Debug, PartialEq, Eq)]
enum EOp {
    Create {
        node: Id,
    },
    Tomb {
        node: Id,
    },
    Close {
        node: Id,
    },
    NodePart {
        node: Id,
        excluded: bool,
    },
    /// A claim/evidence node cites an edge id (inert pointer, never resolved
    /// by fold).
    Cite {
        node: Id,
        edge: Eid,
    },
    RefAdd {
        node: Id,
        locator: Id,
    },
    /// I1/I2: birth of an instance. I3: one assertion of a relation key.
    EdgeAdd {
        id: Eid,
        from: Id,
        to: Id,
        ty: Id,
        props: String,
        actor: Id,
    },
    EdgeRemove {
        id: Eid,
    },
    EdgeRestore {
        id: Eid,
    },
    EdgeSetKey {
        id: Eid,
        key: String,
        val: Option<String>,
    },
    EdgeSetMap {
        id: Eid,
        map: String,
    },
    EdgeRetarget {
        id: Eid,
        to: Id,
    },
    EdgeRetype {
        id: Eid,
        ty: Id,
    },
    EdgePart {
        id: Eid,
        excluded: bool,
    },
}

impl EOp {
    fn edge(&self) -> Option<&Eid> {
        match self {
            EOp::EdgeAdd { id, .. }
            | EOp::EdgeRemove { id }
            | EOp::EdgeRestore { id }
            | EOp::EdgeSetKey { id, .. }
            | EOp::EdgeSetMap { id, .. }
            | EOp::EdgeRetarget { id, .. }
            | EOp::EdgeRetype { id, .. }
            | EOp::EdgePart { id, .. } => Some(id),
            _ => None,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct Ev {
    stamp: Stamp,
    ns: Id,
    op: EOp,
}

fn fmt_ev(e: &Ev) -> String {
    let op = match &e.op {
        EOp::EdgeAdd {
            id,
            from,
            to,
            ty,
            props,
            actor,
        } => format!("EdgeAdd({id} {from}-{ty}->{to} {props} by {actor})"),
        o => format!("{o:?}"),
    };
    format!("{}@{} [{}] {op}", e.stamp.replica, e.stamp.lamport, e.ns)
}

// ================================================================ projection

#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct NodeSt {
    ns: Option<Id>,
    tomb: bool,
    done: bool,
    part: Lww<bool>,
    cites: BTreeSet<Eid>,
    refs: BTreeSet<Id>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct Born {
    ns: Id,
    from: Id,
    to: Id,
    ty: Id,
    props: String,
    actor: Id,
}

/// Mutable registers of an edge, one set per WRITING namespace. Readout uses
/// only the set of the edge's birth namespace, so a foreign-namespace event
/// can never change an edge (EI-14), whatever the fold order.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct Regs {
    present: Lww<bool>,
    to: Lww<Id>,
    ty: Lww<Id>,
    map: Lww<String>,
    keys: BTreeMap<String, Lww<Option<String>>>,
    part: Lww<bool>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct EdgeSt {
    births: BTreeMap<Stamp, Born>,
    regs: BTreeMap<Id, Regs>,
}

/// Edge view returned by explicit-id inspection (any born edge).
#[derive(Clone, Debug, PartialEq)]
struct EV {
    id: Eid,
    ns: Id,
    from: Id,
    to: Id,
    ty: Id,
    present: bool,
    excluded: bool,
    payload: Value,
    asserters: BTreeSet<Id>,
}

#[derive(Clone, Debug)]
struct Proj {
    cand: Cand,
    nodes: BTreeMap<Id, NodeSt>,
    edges: BTreeMap<Eid, EdgeSt>,
    out: BTreeMap<Id, BTreeSet<Eid>>,
    inn: BTreeMap<Id, BTreeSet<Eid>>,
    anomalies: BTreeSet<String>,
    log: BTreeMap<Stamp, Ev>,
    /// Index-consistency faults seen after any fold (EI-11); not part of the
    /// canonical projection.
    faults: Vec<String>,
}

fn blocking(ty: &str) -> bool {
    ty == "blocks" || ty == "supports"
}

impl Proj {
    fn new(cand: Cand) -> Proj {
        Proj {
            cand,
            nodes: BTreeMap::new(),
            edges: BTreeMap::new(),
            out: BTreeMap::new(),
            inn: BTreeMap::new(),
            anomalies: BTreeSet::new(),
            log: BTreeMap::new(),
            faults: Vec::new(),
        }
    }

    fn rebuild<'a>(cand: Cand, evs: impl IntoIterator<Item = &'a Ev>) -> Proj {
        let mut p = Proj::new(cand);
        for e in evs {
            p.fold(e);
        }
        p
    }

    fn expected_id(&self, ns: Id, s: &Stamp, b: &Born) -> Eid {
        match self.cand.s {
            Strat::I3 => rel_key(ns, b.from, b.ty, b.to),
            _ => birth_id(
                ns, s.lamport, s.replica, b.from, b.to, b.ty, &b.props, b.actor,
            ),
        }
    }

    fn fold(&mut self, e: &Ev) {
        self.log.insert(e.stamp.clone(), e.clone());
        let s = &e.stamp;
        let eid = e.op.edge().cloned();
        let before = eid.as_ref().and_then(|i| self.live_ends(i));
        match &e.op {
            EOp::Create { node } => {
                let n = self.nodes.entry(*node).or_default();
                if n.ns.is_none() || Some(e.ns) < n.ns {
                    n.ns = Some(e.ns);
                }
            }
            EOp::Tomb { node } => self.nodes.entry(*node).or_default().tomb = true,
            EOp::Close { node } => self.nodes.entry(*node).or_default().done = true,
            EOp::NodePart { node, excluded } => {
                self.nodes.entry(*node).or_default().part.put(s, excluded)
            }
            EOp::Cite { node, edge } => {
                self.nodes
                    .entry(*node)
                    .or_default()
                    .cites
                    .insert(edge.clone());
            }
            EOp::RefAdd { node, locator } => {
                self.nodes.entry(*node).or_default().refs.insert(*locator);
            }
            EOp::EdgeAdd {
                id,
                from,
                to,
                ty,
                props,
                actor,
            } => {
                let b = Born {
                    ns: e.ns,
                    from,
                    to,
                    ty,
                    props: props.clone(),
                    actor,
                };
                let exp = self.expected_id(e.ns, s, &b);
                if flag(&VERIFY_IDS) && exp != *id {
                    self.anomalies.insert(format!(
                        "ignored {}: id is not the identity function of its content ({exp})",
                        fmt_ev(e)
                    ));
                } else {
                    let x = self.edges.entry(id.clone()).or_default();
                    x.births.insert(s.clone(), b);
                    let r = x.regs.entry(e.ns).or_default();
                    r.present.put(s, &true);
                    r.to.put(s, to);
                    r.ty.put(s, ty);
                    r.map.put(s, props);
                    if let Value::Object(m) = parse(props) {
                        for (k, v) in m {
                            r.keys.entry(k).or_default().put(s, &Some(canon(&v)));
                        }
                    }
                }
            }
            EOp::EdgeRemove { id } => self.regs_mut(id, e.ns).present.put(s, &false),
            EOp::EdgeRestore { id } => self.regs_mut(id, e.ns).present.put(s, &true),
            EOp::EdgeSetKey { id, key, val } => self
                .regs_mut(id, e.ns)
                .keys
                .entry(key.clone())
                .or_default()
                .put(s, val),
            EOp::EdgeSetMap { id, map } => self.regs_mut(id, e.ns).map.put(s, map),
            EOp::EdgeRetarget { id, to } => self.regs_mut(id, e.ns).to.put(s, to),
            EOp::EdgeRetype { id, ty } => self.regs_mut(id, e.ns).ty.put(s, ty),
            EOp::EdgePart { id, excluded } => self.regs_mut(id, e.ns).part.put(s, excluded),
        }
        if let Some(i) = &eid {
            let after = self.live_ends(i);
            if before != after {
                if let Some((f, t)) = before {
                    self.out.entry(f).or_default().remove(i);
                    // Naive (F1 shape): an endpoint change keeps the old
                    // incoming entry; only a removal clears it.
                    if !(flag(&NAIVE_INDEX) && after.is_some()) {
                        self.inn.entry(t).or_default().remove(i);
                    }
                }
                if let Some((f, t)) = after {
                    self.out.entry(f).or_default().insert(i.clone());
                    self.inn.entry(t).or_default().insert(i.clone());
                }
            }
        }
        if let Err(f) = self.index_check() {
            self.faults.push(format!("after {}: {f}", fmt_ev(e)));
        }
    }

    fn regs_mut(&mut self, id: &str, ns: Id) -> &mut Regs {
        self.edges
            .entry(id.to_string())
            .or_default()
            .regs
            .entry(ns)
            .or_default()
    }

    fn born(&self, id: &str) -> Option<&Born> {
        let x = self.edges.get(id)?;
        if flag(&LEGACY_REPLACE) {
            x.births.values().next_back()
        } else {
            x.births.values().next()
        }
    }

    fn regs(&self, id: &str) -> Option<&Regs> {
        let b = self.born(id)?;
        self.edges.get(id)?.regs.get(b.ns)
    }

    /// (from, to, type) of a born edge, per strategy.
    fn ends(&self, id: &str) -> Option<(Id, Id, Id)> {
        let b = self.born(id)?;
        if self.cand.mutable {
            let r = self.regs(id)?;
            Some((b.from, *r.to.get()?, *r.ty.get()?))
        } else {
            Some((b.from, b.to, b.ty))
        }
    }

    fn present(&self, id: &str) -> bool {
        self.regs(id).and_then(|r| r.present.get()) == Some(&true)
    }

    fn excluded(&self, id: &str) -> bool {
        self.regs(id).and_then(|r| r.part.get()) == Some(&true)
    }

    fn live_ends(&self, id: &str) -> Option<(Id, Id)> {
        if !self.present(id) {
            return None;
        }
        self.ends(id).map(|(f, t, _)| (f, t))
    }

    fn payload(&self, id: &str) -> Value {
        let Some(r) = self.regs(id) else {
            return json!({});
        };
        match self.cand.pay {
            Pay::Map => r.map.get().map(|s| parse(s)).unwrap_or(json!({})),
            Pay::Key => {
                let mut m = serde_json::Map::new();
                for (k, reg) in &r.keys {
                    if let Some(Some(v)) = reg.get() {
                        m.insert(k.clone(), parse(v));
                    }
                }
                Value::Object(m)
            }
        }
    }

    /// Explicit-id inspection: any born edge, any presence/participation.
    fn view(&self, id: &str) -> Option<EV> {
        let b = self.born(id)?;
        let (from, to, ty) = self.ends(id)?;
        let asserters = self.edges[id]
            .births
            .values()
            .filter(|x| x.ns == b.ns)
            .map(|x| x.actor)
            .collect();
        Some(EV {
            id: id.to_string(),
            ns: b.ns,
            from,
            to,
            ty,
            present: self.present(id),
            excluded: self.excluded(id),
            payload: self.payload(id),
            asserters,
        })
    }

    fn live_rel(&self, from: Id, ty: Id, to: Id) -> Vec<Eid> {
        self.edges
            .keys()
            .filter(|i| self.present(i) && self.ends(i) == Some((from, to, ty)))
            .cloned()
            .collect()
    }

    fn live_from(&self, from: Id) -> Vec<(Eid, Id, Id)> {
        self.edges
            .keys()
            .filter(|i| self.present(i))
            .filter_map(|i| {
                let (f, t, ty) = self.ends(i)?;
                (f == from).then(|| (i.clone(), t, ty))
            })
            .collect()
    }

    fn node_live(&self, n: Id) -> bool {
        matches!(self.nodes.get(n), Some(x) if x.ns.is_some() && !x.tomb)
    }

    fn node_excluded(&self, n: Id) -> bool {
        self.nodes.get(n).and_then(|x| x.part.get()) == Some(&true)
    }

    /// Normal traversal (proposed P-NORMAL): present ∧ edge participates ∧
    /// target live ∧ target participates.
    fn default_edges(&self) -> BTreeSet<Eid> {
        self.edges
            .keys()
            .filter(|i| {
                self.present(i)
                    && !self.excluded(i)
                    && self
                        .ends(i)
                        .is_some_and(|(_, t, _)| self.node_live(t) && !self.node_excluded(t))
            })
            .cloned()
            .collect()
    }

    /// Historical traversal (proposed P-HIST): every edge ever born with `n`
    /// as an endpoint, including retarget history, any presence/participation.
    fn history(&self, n: Id) -> BTreeSet<Eid> {
        let mut h = BTreeSet::new();
        for (i, x) in &self.edges {
            if x.births.values().any(|b| b.from == n || b.to == n) {
                h.insert(i.clone());
            }
        }
        for e in self.log.values() {
            if let EOp::EdgeRetarget { id, to } = &e.op
                && *to == n
            {
                h.insert(id.clone());
            }
        }
        h
    }

    fn unsat(&self, n: Id) -> bool {
        match self.nodes.get(n) {
            Some(x) if x.ns.is_some() => !(x.tomb || x.done),
            _ => true, // missing / foreign target: unsatisfied (LC-05, LC-20)
        }
    }

    /// Readiness THROUGH THE INDEX (like production: Dependency reads
    /// `out`, Blocker reads `inn`). Participation is never read (P-SAT).
    fn blockers(&self, w: Id) -> BTreeSet<Id> {
        let mut b = BTreeSet::new();
        for i in self.out.get(w).into_iter().flatten() {
            if let Some((_, t, ty)) = self.ends(i)
                && ty == "blocks"
                && self.unsat(t)
            {
                b.insert(t);
            }
        }
        for i in self.inn.get(w).into_iter().flatten() {
            if let Some((f, _, ty)) = self.ends(i)
                && ty == "supports"
                && self.unsat(f)
            {
                b.insert(f);
            }
        }
        b
    }

    /// Readiness recomputed from the live edges (the truth the index must match).
    fn blockers_truth(&self, w: Id) -> BTreeSet<Id> {
        let mut b = BTreeSet::new();
        for i in self.edges.keys() {
            if let Some((f, t)) = self.live_ends(i) {
                let ty = self.ends(i).unwrap().2;
                if ty == "blocks" && f == w && self.unsat(t) {
                    b.insert(t);
                }
                if ty == "supports" && t == w && self.unsat(f) {
                    b.insert(f);
                }
            }
        }
        b
    }

    /// Waits-on adjacency over live edges (blocks: from waits on to;
    /// supports: to waits on from), optionally ignoring one edge.
    fn waits(&self, ignore: Option<&str>) -> BTreeMap<Id, BTreeSet<Id>> {
        let mut g: BTreeMap<Id, BTreeSet<Id>> = BTreeMap::new();
        for i in self.edges.keys() {
            if Some(i.as_str()) == ignore {
                continue;
            }
            if let Some((f, t)) = self.live_ends(i) {
                match self.ends(i).unwrap().2 {
                    "blocks" => {
                        g.entry(f).or_default().insert(t);
                    }
                    "supports" => {
                        g.entry(t).or_default().insert(f);
                    }
                    _ => {}
                }
            }
        }
        g
    }

    fn reach(g: &BTreeMap<Id, BTreeSet<Id>>, start: Id, goal: Id) -> bool {
        let mut seen = BTreeSet::new();
        let mut stack = vec![start];
        while let Some(n) = stack.pop() {
            if n == goal {
                return true;
            }
            if seen.insert(n) {
                stack.extend(g.get(n).into_iter().flatten().copied());
            }
        }
        false
    }

    /// Every member of a merged blocking cycle (model spec; production F2/F3
    /// differ and are baseline follow-ups).
    fn cycles(&self) -> BTreeSet<Id> {
        let g = self.waits(None);
        g.iter()
            .filter(|(n, succ)| succ.iter().any(|s| Proj::reach(&g, s, n)))
            .map(|(n, _)| *n)
            .collect()
    }

    fn index_check(&self) -> Result<(), String> {
        let mut out: BTreeMap<Id, BTreeSet<Eid>> = BTreeMap::new();
        let mut inn: BTreeMap<Id, BTreeSet<Eid>> = BTreeMap::new();
        for i in self.edges.keys() {
            if let Some((f, t)) = self.live_ends(i) {
                out.entry(f).or_default().insert(i.clone());
                inn.entry(t).or_default().insert(i.clone());
            }
        }
        let strip = |m: &BTreeMap<Id, BTreeSet<Eid>>| -> BTreeMap<Id, BTreeSet<Eid>> {
            m.iter()
                .filter(|(_, v)| !v.is_empty())
                .map(|(k, v)| (*k, v.clone()))
                .collect()
        };
        if strip(&self.out) != out {
            return Err(format!(
                "EI-11 outgoing index {:?} != live {:?}",
                strip(&self.out),
                out
            ));
        }
        if strip(&self.inn) != inn {
            return Err(format!(
                "EI-11 STALE incoming index {:?} != live {:?}",
                strip(&self.inn),
                inn
            ));
        }
        let mut ns: BTreeSet<Id> = self.nodes.keys().copied().collect();
        ns.extend(self.out.keys().copied());
        ns.extend(self.inn.keys().copied());
        for n in ns {
            let (a, b) = (self.blockers(n), self.blockers_truth(n));
            if a != b {
                return Err(format!(
                    "EI-11 readiness via index blocks {n} on {a:?}, live edges say {b:?}"
                ));
            }
        }
        Ok(())
    }

    fn canon(&self) -> String {
        format!(
            "{:?}|{:?}|{:?}|{:?}|{:?}|{:?}",
            self.nodes,
            self.edges,
            self.out
                .iter()
                .filter(|(_, v)| !v.is_empty())
                .collect::<Vec<_>>(),
            self.inn
                .iter()
                .filter(|(_, v)| !v.is_empty())
                .collect::<Vec<_>>(),
            self.anomalies,
            self.log.keys().collect::<Vec<_>>()
        )
    }

    fn all_payload_text(&self) -> String {
        self.edges
            .keys()
            .map(|i| self.payload(i).to_string())
            .collect::<Vec<_>>()
            .join(" ")
    }
}

// ================================================================ replicas

#[derive(Clone, Debug)]
enum Patch {
    Set(&'static str, Value),
    Del(&'static str),
}

#[derive(Clone, Debug)]
struct Rep {
    p: Proj,
    rid: Id,
    actor: Id,
    lam: u64,
    mine: Vec<Ev>,
    trace: Vec<String>,
}

impl Rep {
    fn boot(c: Cand, rid: Id, actor: Id) -> Rep {
        Rep {
            p: Proj::new(c),
            rid,
            actor,
            lam: 0,
            mine: Vec::new(),
            trace: Vec::new(),
        }
    }

    fn c(&self) -> Cand {
        self.p.cand
    }

    fn emit(&mut self, ns: Id, op: EOp) -> Ev {
        self.lam += 1;
        let e = Ev {
            stamp: Stamp {
                lamport: self.lam,
                replica: self.rid,
            },
            ns,
            op,
        };
        self.trace.push(fmt_ev(&e));
        self.p.fold(&e);
        self.mine.push(e.clone());
        e
    }

    fn events(&self) -> Vec<Ev> {
        self.p.log.values().cloned().collect()
    }

    fn recv(&mut self, evs: &[Ev]) {
        for e in evs {
            self.lam = self.lam.max(e.stamp.lamport);
            if !self.p.log.contains_key(&e.stamp) {
                self.p.fold(e);
            }
        }
    }

    fn mark(&self) -> usize {
        self.mine.len()
    }

    fn since(&self, m: usize) -> Vec<Ev> {
        self.mine[m..].to_vec()
    }

    fn live_node(&self, n: Id) -> Result<Id, String> {
        match self.p.nodes.get(n) {
            Some(x) if x.ns.is_some() => {
                if x.tomb {
                    Err(format!("conflict: {n} is tombstoned"))
                } else {
                    Ok(x.ns.unwrap())
                }
            }
            _ => Err(format!("not_found: {n}")),
        }
    }

    fn create(&mut self, n: Id, ns: Id) {
        self.emit(ns, EOp::Create { node: n });
    }

    fn tomb(&mut self, n: Id) -> Result<(), String> {
        let ns = self.live_node(n)?;
        self.emit(ns, EOp::Tomb { node: n });
        Ok(())
    }

    fn close(&mut self, n: Id) -> Result<(), String> {
        let ns = self.live_node(n)?;
        self.emit(ns, EOp::Close { node: n });
        Ok(())
    }

    fn cite(&mut self, n: Id, h: &str) -> Result<(), String> {
        let ns = self.live_node(n)?;
        self.emit(
            ns,
            EOp::Cite {
                node: n,
                edge: h.to_string(),
            },
        );
        Ok(())
    }

    fn ref_add(&mut self, n: Id, locator: Id) -> Result<(), String> {
        let ns = self.live_node(n)?;
        self.emit(ns, EOp::RefAdd { node: n, locator });
        Ok(())
    }

    fn exclude_node(&mut self, n: Id, excluded: bool) -> Result<(), String> {
        let ns = self.live_node(n)?;
        self.emit(ns, EOp::NodePart { node: n, excluded });
        Ok(())
    }

    /// Local validation of a new edge (mirrors A14 + write-time cycle check).
    fn check_add(&self, from: Id, to: Id, ty: Id, ignore: Option<&str>) -> Result<Id, String> {
        let ns = self.live_node(from)?;
        self.live_node(to)?;
        if ty.is_empty() {
            return Err("invalid_args: empty edge type".into());
        }
        if blocking(ty) {
            let (waiter, target) = if ty == "blocks" {
                (from, to)
            } else {
                (to, from)
            };
            if Proj::reach(&self.p.waits(ignore), target, waiter) {
                return Err(format!(
                    "conflict: {from}-{ty}->{to} would close a blocking cycle"
                ));
            }
        }
        Ok(ns)
    }

    fn add_raw(&mut self, ns: Id, from: Id, to: Id, ty: Id, props: &Value) -> Eid {
        let props = canon(props);
        let id = match self.c().s {
            Strat::I3 => rel_key(ns, from, ty, to),
            _ => birth_id(ns, self.lam + 1, self.rid, from, to, ty, &props, self.actor),
        };
        let actor = self.actor;
        self.emit(
            ns,
            EOp::EdgeAdd {
                id: id.clone(),
                from,
                to,
                ty,
                props,
                actor,
            },
        );
        id
    }

    fn assert_edge(&mut self, from: Id, to: Id, ty: Id, props: Value) -> Result<Eid, String> {
        let ns = self.check_add(from, to, ty, None)?;
        Ok(self.add_raw(ns, from, to, ty, &props))
    }

    fn view(&self, h: &str) -> Result<EV, String> {
        let v = self
            .p
            .view(h)
            .ok_or_else(|| format!("not_found: edge {h}"))?;
        self.live_node(v.from)?; // the edge op's iota target is `from`
        Ok(v)
    }

    fn put_payload(&mut self, v: &EV, newp: &Value) {
        match self.c().pay {
            Pay::Map => {
                self.emit(
                    v.ns,
                    EOp::EdgeSetMap {
                        id: v.id.clone(),
                        map: canon(newp),
                    },
                );
            }
            Pay::Key => {
                let (old, new) = (
                    v.payload.as_object().cloned().unwrap_or_default(),
                    newp.as_object().cloned().unwrap_or_default(),
                );
                let keys: BTreeSet<String> = old.keys().chain(new.keys()).cloned().collect();
                for k in keys {
                    let (o, n) = (old.get(&k), new.get(&k));
                    if o == n {
                        continue;
                    }
                    let val = match n {
                        Some(x) => Some(canon(x)),
                        None if flag(&DELETE_AS_NULL) => Some("null".into()),
                        None => None,
                    };
                    self.emit(
                        v.ns,
                        EOp::EdgeSetKey {
                            id: v.id.clone(),
                            key: k,
                            val,
                        },
                    );
                }
            }
        }
    }

    /// Replacement (I1 always; I2-imm/I3 for endpoint/type change): validate
    /// the new edge first, then remove the old one and add the new one,
    /// copying the replacer's view of participation.
    fn replace(&mut self, v: &EV, to: Id, ty: Id, props: &Value) -> Result<Eid, String> {
        let ns = self.check_add(v.from, to, ty, Some(&v.id))?;
        if v.present {
            self.emit(v.ns, EOp::EdgeRemove { id: v.id.clone() });
        }
        let h = self.add_raw(ns, v.from, to, ty, props);
        if v.excluded {
            self.emit(
                ns,
                EOp::EdgePart {
                    id: h.clone(),
                    excluded: true,
                },
            );
        }
        Ok(h)
    }

    fn update(&mut self, h: &str, patch: Patch) -> Result<Eid, String> {
        let v = self.view(h)?;
        let mut newp = v.payload.clone();
        let m = newp.as_object_mut().unwrap();
        match &patch {
            Patch::Set(k, val) => {
                m.insert((*k).to_string(), val.clone());
            }
            Patch::Del(k) => {
                m.remove(*k);
            }
        }
        match self.c().s {
            Strat::I1 => {
                if !v.present {
                    return Err("I1: no update op; a removed edge cannot be replaced".into());
                }
                self.replace(&v, v.to, v.ty, &newp)
            }
            _ => {
                self.put_payload(&v, &newp);
                Ok(v.id)
            }
        }
    }

    /// In-place endpoint change; None = not representable (immutable).
    fn retarget_in_place(&mut self, h: &str, to: Id) -> Result<Option<Eid>, String> {
        if !self.c().mutable {
            return Ok(None);
        }
        let v = self.view(h)?;
        self.check_add(v.from, to, v.ty, Some(h))?;
        self.emit(
            v.ns,
            EOp::EdgeRetarget {
                id: v.id.clone(),
                to,
            },
        );
        Ok(Some(v.id))
    }

    fn retarget(&mut self, h: &str, to: Id) -> Result<Eid, String> {
        if let Some(x) = self.retarget_in_place(h, to)? {
            return Ok(x);
        }
        let v = self.view(h)?;
        self.replace(&v, to, v.ty, &v.payload.clone())
    }

    fn retype(&mut self, h: &str, ty: Id) -> Result<Eid, String> {
        let v = self.view(h)?;
        if self.c().mutable {
            self.check_add(v.from, v.to, ty, Some(h))?;
            self.emit(
                v.ns,
                EOp::EdgeRetype {
                    id: v.id.clone(),
                    ty,
                },
            );
            return Ok(v.id);
        }
        self.replace(&v, v.to, ty, &v.payload.clone())
    }

    fn remove(&mut self, h: &str) -> Result<(), String> {
        let v = self.view(h)?;
        if !v.present {
            return Err(format!("conflict: edge {h} already removed"));
        }
        self.emit(v.ns, EOp::EdgeRemove { id: v.id });
        Ok(())
    }

    /// Restore a removed edge, optionally with a different payload.
    fn restore(&mut self, h: &str, payload: Option<Value>) -> Result<Eid, String> {
        let v = self.view(h)?;
        if v.present {
            return Err(format!("conflict: edge {h} is present"));
        }
        let ns = self.check_add(v.from, v.to, v.ty, Some(h))?;
        let p = payload.unwrap_or_else(|| v.payload.clone());
        match self.c().s {
            Strat::I2 => {
                self.emit(v.ns, EOp::EdgeRestore { id: v.id.clone() });
                if p != v.payload {
                    self.put_payload(&v, &p);
                }
                Ok(v.id)
            }
            Strat::I1 => {
                let n = self.add_raw(ns, v.from, v.to, v.ty, &p);
                if v.excluded {
                    self.emit(
                        ns,
                        EOp::EdgePart {
                            id: n.clone(),
                            excluded: true,
                        },
                    );
                }
                Ok(n)
            }
            Strat::I3 => Ok(self.add_raw(ns, v.from, v.to, v.ty, &p)),
        }
    }

    fn exclude(&mut self, h: &str, excluded: bool) -> Result<(), String> {
        let v = self.view(h)?;
        self.emit(v.ns, EOp::EdgePart { id: v.id, excluded });
        Ok(())
    }
}

fn sync(a: &mut Rep, b: &mut Rep) {
    let ea = a.events();
    let eb = b.events();
    a.recv(&eb);
    b.recv(&ea);
}

/// Two synced replicas (ra/alice, rb/bob) holding `nodes`.
fn world(c: Cand, nodes: &[(Id, Id)]) -> (Rep, Rep) {
    let mut a = Rep::boot(c, "ra", "alice");
    let mut b = Rep::boot(c, "rb", "bob");
    for (n, ns) in nodes {
        a.create(n, ns);
    }
    sync(&mut a, &mut b);
    (a, b)
}

// ================================================================ permutations

fn perms<T: Clone>(v: &[T]) -> Vec<Vec<T>> {
    if v.len() <= 1 {
        return vec![v.to_vec()];
    }
    let mut out = Vec::new();
    for i in 0..v.len() {
        let mut rest = v.to_vec();
        let x = rest.remove(i);
        for mut p in perms(&rest) {
            p.insert(0, x.clone());
            out.push(p);
        }
    }
    out
}

fn short(evs: &[Ev]) -> String {
    evs.iter()
        .map(|e| format!("{}@{}", e.stamp.replica, e.stamp.lamport))
        .collect::<Vec<_>>()
        .join(",")
}

/// Fold every ordering of `evs` on top of `base`, checking the index after
/// every single fold, and compare the canonical projection plus `obs`.
/// Ok((orderings, observation)) or Err(counterexample).
fn converge(
    base: &Proj,
    evs: &[Ev],
    obs: impl Fn(&Proj) -> String,
) -> Result<(usize, String), String> {
    let mut first: Option<(Vec<Ev>, String, String)> = None;
    let mut n = 0;
    for p in perms(evs) {
        let mut pr = base.clone();
        pr.faults.clear();
        for e in &p {
            pr.fold(e);
        }
        if let Some(f) = pr.faults.first() {
            return Err(format!("order [{}]: {f}", short(&p)));
        }
        let o = obs(&pr);
        let full = format!("{}#{o}", pr.canon());
        n += 1;
        PERMS.fetch_add(1, Ordering::SeqCst);
        match &first {
            None => first = Some((p, full, o)),
            Some((p0, f0, o0)) => {
                if *f0 != full {
                    return Err(format!(
                        "DIVERGENCE: order [{}] -> {o0} vs order [{}] -> {o}",
                        short(p0),
                        short(&p)
                    ));
                }
            }
        }
    }
    let (_, _, o) = first.expect("at least one ordering");
    Ok((n, o))
}

// ================================================================ checks

enum Obs {
    Sat(String),
    Viol(String),
    Na(String),
}

#[derive(Default)]
struct Chk {
    fails: Vec<String>,
    notes: Vec<String>,
    na: Option<String>,
}

impl Chk {
    fn req(&mut self, req: &str, ok: bool, what: impl Into<String>) {
        if !ok {
            self.fails.push(format!("{req} VIOLATED: {}", what.into()));
        }
    }
    fn note(&mut self, s: impl Into<String>) {
        self.notes.push(s.into());
    }
    fn conv(&mut self, label: &str, r: Result<(usize, String), String>) -> Option<String> {
        match r {
            Ok((n, o)) => {
                self.note(format!("{label}: {n} orderings converge"));
                Some(o)
            }
            Err(e) => {
                self.req("EI-11/EI-12", false, format!("{label}: {e}"));
                None
            }
        }
    }
    fn same(&mut self, a: &Rep, b: &Rep) {
        self.req(
            "EI-12",
            a.p.canon() == b.p.canon(),
            "replicas differ after sync",
        );
    }
    fn fin(mut self, reps: &[&Rep]) -> Obs {
        for r in reps {
            if let Some(f) = r.p.faults.first() {
                self.fails.push(format!("EI-11 VIOLATED on {}: {f}", r.rid));
            }
        }
        let trace = reps
            .first()
            .map(|r| {
                let n = r.trace.len().saturating_sub(14);
                r.trace[n..].join(" ; ")
            })
            .unwrap_or_default();
        if !self.fails.is_empty() {
            Obs::Viol(format!(
                "{} || NOTES: {} || TRACE: {trace}",
                self.fails.join(" && "),
                self.notes.join("; ")
            ))
        } else if let Some(na) = self.na {
            Obs::Na(format!("{na} | checks: {}", self.notes.join("; ")))
        } else {
            Obs::Sat(self.notes.join("; "))
        }
    }
}

fn yn(b: bool) -> &'static str {
    if b { "Y" } else { "N" }
}

// ================================================================ scenarios

/// S-EI-004: same-ID endpoint change: indexes after both fold orders (F1).
fn s004(c: Cand) -> Obs {
    let mut k = Chk::default();
    let mut r = Rep::boot(c, "ra", "alice");
    for n in ["E", "K1", "K2"] {
        r.create(n, "prov");
    }
    let base = r.p.clone();
    let m = r.mark();
    let h = r
        .assert_edge("E", "K1", "supports", json!({"confidence": 0.9}))
        .unwrap();
    let ev1 = r.since(m);
    let obs = |p: &Proj| {
        format!(
            "ends={:?} K1<-{:?} K2<-{:?}",
            p.ends(&h),
            p.blockers("K1"),
            p.blockers("K2")
        )
    };
    if c.mutable {
        // Legitimate identity-preserving endpoint change.
        let m2 = r.mark();
        r.retarget_in_place(&h, "K2").unwrap().unwrap();
        let mut evs = ev1.clone();
        evs.extend(r.since(m2));
        let o = k.conv("retarget both orders", converge(&base, &evs, obs));
        k.req(
            "EI-11",
            o.as_deref().is_some_and(|o| o.contains("K1<-{}")),
            format!("K1 must not stay blocked after retarget: {o:?}"),
        );
    } else {
        // A same-ID add with a changed `to` can only be a crafted/foreign
        // event: the identity function commits to the endpoints.
        k.na = Some(format!(
            "{}: a same-ID endpoint change is not a state this strategy can write (the id is a function of the endpoints); folded as a crafted replay event instead",
            c.label
        ));
        let crafted = Ev {
            stamp: Stamp {
                lamport: r.lam + 1,
                replica: "ra",
            },
            ns: "prov",
            op: EOp::EdgeAdd {
                id: h.clone(),
                from: "E",
                to: "K2",
                ty: "supports",
                props: canon(&json!({"confidence": 0.9})),
                actor: "alice",
            },
        };
        let mut evs = ev1.clone();
        evs.push(crafted);
        for verify in [true, false] {
            let _g = FlagGuard::set(&VERIFY_IDS, verify);
            let o = k.conv(
                &format!("crafted same-ID add verify_ids={verify}"),
                converge(&base, &evs, obs),
            );
            k.note(format!("verify={verify} -> {}", o.unwrap_or_default()));
        }
    }
    k.fin(&[&r])
}

/// S-EI-004 legacy variants: production replay rule (newest same-ID add
/// replaces wholesale, no id verification) with naive or fixed index.
fn s004_legacy(naive: bool) -> Obs {
    let _g1 = FlagGuard::set(&LEGACY_REPLACE, true);
    let _g2 = FlagGuard::set(&VERIFY_IDS, false);
    let _g3 = FlagGuard::set(&NAIVE_INDEX, naive);
    let mut k = Chk::default();
    let mut r = Rep::boot(CANDS[0], "ra", "alice");
    for n in ["E", "K1", "K2"] {
        r.create(n, "prov");
    }
    let base = r.p.clone();
    let m = r.mark();
    let h = r
        .assert_edge("E", "K1", "supports", json!({"confidence": 0.9}))
        .unwrap();
    let mut evs = r.since(m);
    evs.push(Ev {
        stamp: Stamp {
            lamport: r.lam + 1,
            replica: "ra",
        },
        ns: "prov",
        op: EOp::EdgeAdd {
            id: h.clone(),
            from: "E",
            to: "K2",
            ty: "supports",
            props: canon(&json!({"confidence": 0.5})),
            actor: "alice",
        },
    });
    // Per-order observation (not only convergence) to show the F1 shape.
    for p in perms(&evs) {
        let mut pr = base.clone();
        for e in &p {
            pr.fold(e);
        }
        PERMS.fetch_add(1, Ordering::SeqCst);
        k.note(format!(
            "order [{}]: inn(K1)={:?} K1 blocked by {:?} faults={}",
            short(&p),
            pr.inn.get("K1").cloned().unwrap_or_default(),
            pr.blockers("K1"),
            pr.faults.len()
        ));
    }
    k.conv(
        "legacy replace both orders",
        converge(&base, &evs, |p| format!("{:?}", p.blockers("K1"))),
    );
    k.fin(&[&r])
}

/// S-EI-005: two independent parallel assertions of one relation.
fn s005(c: Cand) -> Obs {
    let mut k = Chk::default();
    let (mut a, mut b) = world(
        c,
        &[("E", "prov"), ("K", "prov"), ("C1", "prov"), ("C2", "prov")],
    );
    let base = a.p.clone();
    let (ma, mb) = (a.mark(), b.mark());
    let h1 = a
        .assert_edge("E", "K", "supports", json!({"confidence": 0.9}))
        .unwrap();
    a.cite("C1", &h1).unwrap();
    let h2 = b
        .assert_edge("E", "K", "supports", json!({"confidence": 0.4}))
        .unwrap();
    b.cite("C2", &h2).unwrap();
    let mut evs = a.since(ma);
    evs.extend(b.since(mb));
    sync(&mut a, &mut b);
    k.conv(
        "4 events",
        converge(&base, &evs, |p| {
            format!("{:?}", p.live_rel("E", "supports", "K"))
        }),
    );
    k.same(&a, &b);
    let live = a.p.live_rel("E", "supports", "K");
    k.req(
        "EI-09",
        live.len() == 2,
        format!("parallel assertions collapsed: live E-supports->K = {live:?}"),
    );
    let c1 = a.p.view(&h1).map(|v| v.payload["confidence"].clone());
    let c2 = a.p.view(&h2).map(|v| v.payload["confidence"].clone());
    k.req(
        "EI-09/EI-16",
        c1 == Some(json!(0.9)) && c2 == Some(json!(0.4)),
        format!("citation C1->{h1} resolves confidence {c1:?}; C2->{h2} resolves {c2:?}"),
    );
    // Individually removable.
    let (mut a2, mut b2) = (a.clone(), b.clone());
    a2.remove(&h1).unwrap();
    sync(&mut a2, &mut b2);
    k.req(
        "EI-09",
        a2.p.present(&h2) && a2.p.blockers("K").contains("E"),
        format!(
            "removing alice's {h1} also removed bob's {h2}: present={} K blockers {:?}",
            a2.p.present(&h2),
            a2.p.blockers("K")
        ),
    );
    // Independent participation (A2 register keyed by the edge id).
    let mut a3 = a.clone();
    a3.exclude(&h1, true).unwrap();
    k.req(
        "EI-09/LC-32",
        a3.p.default_edges().contains(&h2) && a3.p.blockers("K").contains("E"),
        format!(
            "excluding alice's assertion hid bob's: default edges {:?}",
            a3.p.default_edges()
        ),
    );
    // Sequential identical assertion: dedupe profile.
    let mut a4 = a.clone();
    a4.assert_edge("E", "K", "supports", json!({"confidence": 0.4}))
        .unwrap();
    k.note(format!(
        "ids distinct={} asserters={:?}; a third identical assertion -> {} live (dedupe={})",
        yn(h1 != h2),
        a.p.view(&h2).map(|v| v.asserters).unwrap_or_default(),
        a4.p.live_rel("E", "supports", "K").len(),
        yn(a4.p.live_rel("E", "supports", "K").len() == live.len())
    ));
    k.fin(&[&a, &b, &a2, &b2, &a3, &a4])
}

/// S-EI-006: citation of an edge id across update, endpoint change,
/// removal/restore and a second asserter.
fn s006(c: Cand) -> Obs {
    let mut k = Chk::default();
    let (mut a, mut b) = world(
        c,
        &[("E", "prov"), ("K", "prov"), ("K2", "prov"), ("C", "prov")],
    );
    let h = a
        .assert_edge("E", "K", "supports", json!({"confidence": 0.9}))
        .unwrap();
    a.cite("C", &h).unwrap();
    let h1 = a.update(&h, Patch::Set("confidence", json!(0.95))).unwrap();
    let v = a.p.view(&h);
    let fu = v
        .as_ref()
        .is_some_and(|v| v.present && v.payload["confidence"] == json!(0.95));
    k.req("EI-13", v.is_some(), "citation unresolvable after update");
    let h2 = a.retarget(&h1, "K2").unwrap();
    let v = a.p.view(&h);
    let fr = v.as_ref().is_some_and(|v| v.present && v.to == "K2");
    k.req(
        "EI-13",
        v.is_some() && a.p.view(&h1).is_some(),
        "citation unresolvable after endpoint change",
    );
    a.remove(&h2).unwrap();
    k.req(
        "EI-13",
        a.p.view(&h2).is_some_and(|v| !v.present),
        "removed edge not resolvable for audit",
    );
    let h3 = a.restore(&h2, None).unwrap();
    let fs = a.p.view(&h).is_some_and(|v| v.present);
    let hist = a.p.history("E");
    k.req(
        "EI-13/P-HIST",
        [&h, &h1, &h2, &h3].iter().all(|x| hist.contains(*x)),
        format!("history(E) {hist:?} misses a handle"),
    );
    // Second asserter re-asserts the relation C originally cited.
    sync(&mut a, &mut b);
    b.assert_edge("E", "K", "supports", json!({"confidence": 0.1}))
        .unwrap();
    sync(&mut a, &mut b);
    k.same(&a, &b);
    let cited = a.p.view(&h);
    k.req(
        "EI-16/EI-09",
        cited
            .as_ref()
            .is_some_and(|v| v.payload["confidence"] != json!(0.1)),
        format!(
            "C's citation of alice's assertion now resolves bob's payload: {:?}",
            cited
                .as_ref()
                .map(|v| (&v.payload, v.present, &v.asserters))
        ),
    );
    let handles: BTreeSet<&Eid> = [&h, &h1, &h2, &h3].into_iter().collect();
    k.note(format!(
        "PROFILE follows-update={} follows-retarget={} follows-restore={} restore-keeps-id={} distinct-handles={}",
        yn(fu),
        yn(fr),
        yn(fs),
        yn(h3 == h2),
        handles.len()
    ));
    k.fin(&[&a, &b])
}

/// S-EI-007: concurrent edits of two different properties.
fn s007(c: Cand) -> Obs {
    let mut k = Chk::default();
    let (mut a, mut b) = world(c, &[("T", "work"), ("A", "work")]);
    let e = a
        .assert_edge("T", "A", "relates", json!({"p": 0, "q": 0}))
        .unwrap();
    sync(&mut a, &mut b);
    let base = a.p.clone();
    let (ma, mb) = (a.mark(), b.mark());
    a.update(&e, Patch::Set("p", json!(1))).unwrap();
    b.update(&e, Patch::Set("q", json!(2))).unwrap();
    let mut evs = a.since(ma);
    evs.extend(b.since(mb));
    sync(&mut a, &mut b);
    let payloads = |p: &Proj| {
        p.live_rel("T", "relates", "A")
            .iter()
            .map(|i| p.payload(i).to_string())
            .collect::<Vec<_>>()
    };
    k.conv(
        &format!("{} events", evs.len()),
        converge(&base, &evs, |p| format!("{:?}", payloads(p))),
    );
    k.same(&a, &b);
    let live = a.p.live_rel("T", "relates", "A");
    let ok = live.len() == 1 && a.p.payload(&live[0]) == json!({"p": 1, "q": 2});
    k.req(
        "EI-18(DQ) no lost update / no fork",
        ok,
        format!(
            "live assertions after concurrent p/q edits: {:?}",
            payloads(&a.p)
        ),
    );
    k.note(format!("final {:?}", payloads(&a.p)));
    k.fin(&[&a, &b])
}

/// S-EI-008: key removal vs JSON null vs nested value update.
fn s008(c: Cand) -> Obs {
    let mut k = Chk::default();
    let (mut a, mut b) = world(c, &[("T", "work"), ("A", "work")]);
    let e = a
        .assert_edge(
            "T",
            "A",
            "relates",
            json!({"a": 1, "b": {"x": 1, "y": 1}, "c": 1}),
        )
        .unwrap();
    let h = a.update(&e, Patch::Del("a")).unwrap();
    let h = a.update(&h, Patch::Set("c", Value::Null)).unwrap();
    let dist = |p: &Proj, h: &str| {
        let v = p.payload(h);
        v.get("a").is_none() && v.get("c") == Some(&Value::Null)
    };
    k.req(
        "EI-18 removal != null",
        dist(&a.p, &h),
        format!("after Del(a), Set(c,null): {}", a.p.payload(&h)),
    );
    sync(&mut a, &mut b);
    k.req(
        "EI-18 removal != null (replica)",
        dist(&b.p, &h),
        format!("rb sees {}", b.p.payload(&h)),
    );
    let base = a.p.clone();
    let (ma, mb) = (a.mark(), b.mark());
    let ha = a
        .update(&h, Patch::Set("b", json!({"x": 2, "y": 1})))
        .unwrap();
    let hb = b
        .update(&h, Patch::Set("b", json!({"x": 1, "y": 3})))
        .unwrap();
    let mut evs = a.since(ma);
    evs.extend(b.since(mb));
    sync(&mut a, &mut b);
    k.conv(
        &format!("nested {} events", evs.len()),
        converge(&base, &evs, |p| p.all_payload_text()),
    );
    k.same(&a, &b);
    for x in [&ha, &hb] {
        k.req(
            "EI-18 removal != null (after nested edits)",
            dist(&a.p, x),
            format!("{x}: {}", a.p.payload(x)),
        );
    }
    let live = a.p.live_rel("T", "relates", "A");
    let nested: Vec<Value> = live.iter().map(|i| a.p.payload(i)["b"].clone()).collect();
    k.note(format!(
        "PROFILE nested-siblings-both-kept={} live b={nested:?}",
        yn(nested.contains(&json!({"x": 2, "y": 3})))
    ));
    k.fin(&[&a, &b])
}

/// S-EI-009: update/remove race, restore payload ownership, concurrent
/// restores with different payloads.
fn s009(c: Cand) -> Obs {
    let mut k = Chk::default();
    let nodes = [("T", "work"), ("A", "work")];
    // (a) remove vs update, equal clock.
    let (mut a, mut b) = world(c, &nodes);
    let e = a.assert_edge("T", "A", "relates", json!({"v": 1})).unwrap();
    sync(&mut a, &mut b);
    let base = a.p.clone();
    let (ma, mb) = (a.mark(), b.mark());
    a.remove(&e).unwrap();
    b.update(&e, Patch::Set("v", json!(2))).unwrap();
    let mut evs = a.since(ma);
    evs.extend(b.since(mb));
    sync(&mut a, &mut b);
    k.conv(
        "remove-vs-update",
        converge(&base, &evs, |p| {
            format!("{:?}", p.live_rel("T", "relates", "A"))
        }),
    );
    k.same(&a, &b);
    let live: Vec<String> =
        a.p.live_rel("T", "relates", "A")
            .iter()
            .map(|i| format!("{i}={}", a.p.payload(i)))
            .collect();
    k.note(format!(
        "PROFILE remove-vs-update: live={live:?} original-present={} original-payload={}",
        yn(a.p.present(&e)),
        a.p.payload(&e)
    ));
    // (b) sequential remove + restore: whose payload is restored.
    let (mut a2, _) = world(c, &nodes);
    let e2 = a2
        .assert_edge("T", "A", "relates", json!({"v": 1}))
        .unwrap();
    let e2 = a2.update(&e2, Patch::Set("w", json!(5))).unwrap();
    a2.remove(&e2).unwrap();
    let r2 = a2.restore(&e2, None).unwrap();
    k.req(
        "RS-0 restore",
        a2.p.present(&r2) && a2.p.payload(&r2) == json!({"v": 1, "w": 5}),
        format!(
            "restored {r2} present={} payload {}",
            a2.p.present(&r2),
            a2.p.payload(&r2)
        ),
    );
    // (c) concurrent restores with different payloads.
    let (mut a3, mut b3) = world(c, &nodes);
    let e3 = a3
        .assert_edge("T", "A", "relates", json!({"v": 1}))
        .unwrap();
    a3.remove(&e3).unwrap();
    sync(&mut a3, &mut b3);
    let base = a3.p.clone();
    let (ma, mb) = (a3.mark(), b3.mark());
    a3.restore(&e3, Some(json!({"v": 10}))).unwrap();
    b3.restore(&e3, Some(json!({"v": 20}))).unwrap();
    let mut evs = a3.since(ma);
    evs.extend(b3.since(mb));
    sync(&mut a3, &mut b3);
    k.conv(
        "concurrent restores",
        converge(&base, &evs, |p| {
            format!("{:?}", p.live_rel("T", "relates", "A"))
        }),
    );
    k.same(&a3, &b3);
    let live: Vec<String> =
        a3.p.live_rel("T", "relates", "A")
            .iter()
            .map(|i| format!("{i}={}", a3.p.payload(i)))
            .collect();
    k.req(
        "RS-1(DQ) one live assertion after concurrent restores of one edge",
        live.len() == 1,
        format!("live after concurrent restores: {live:?}"),
    );
    k.note(format!("PROFILE concurrent-restore winner: {live:?}"));
    k.fin(&[&a, &b, &a2, &a3, &b3])
}

/// S-EI-010: concurrent replacement of one edge on two replicas.
fn s010(c: Cand) -> Obs {
    let mut k = Chk::default();
    let (mut a, mut b) = world(
        c,
        &[("T", "work"), ("A", "work"), ("A2", "work"), ("A3", "work")],
    );
    let e = a.assert_edge("T", "A", "blocks", json!({"n": 1})).unwrap();
    sync(&mut a, &mut b);
    let (a0, b0) = (a.clone(), b.clone());
    let base = a.p.clone();
    let (ma, mb) = (a.mark(), b.mark());
    a.retarget(&e, "A2").unwrap();
    b.retarget(&e, "A2").unwrap();
    let mut evs = a.since(ma);
    evs.extend(b.since(mb));
    sync(&mut a, &mut b);
    k.conv(
        "same new target",
        converge(&base, &evs, |p| format!("{:?}", p.live_from("T"))),
    );
    k.same(&a, &b);
    let to_a2 = a.p.live_rel("T", "blocks", "A2");
    k.req(
        "REPL-1(DQ) concurrent replacements of one assertion do not fork it",
        to_a2.len() == 1 && a.p.live_rel("T", "blocks", "A").is_empty(),
        format!(
            "live T->* after both replicas replaced e: {:?}",
            a.p.live_from("T")
        ),
    );
    k.req(
        "EI-11",
        a.p.blockers("T") == BTreeSet::from(["A2"]),
        format!("T blockers {:?}", a.p.blockers("T")),
    );
    // Different new targets.
    let (mut a1, mut b1) = (a0, b0);
    a1.retarget(&e, "A2").unwrap();
    b1.retarget(&e, "A3").unwrap();
    sync(&mut a1, &mut b1);
    k.same(&a1, &b1);
    let tgts: BTreeSet<Id> = a1.p.live_from("T").iter().map(|(_, t, _)| *t).collect();
    k.req(
        "REPL-2(DQ) divergent concurrent replacements keep both intents",
        tgts == BTreeSet::from(["A2", "A3"]),
        format!("replicas retargeted e to A2 and A3 concurrently; live targets {tgts:?}"),
    );
    k.note(format!(
        "PROFILE same-target live={} ; different targets A2|A3 -> live {tgts:?}",
        to_a2.len(),
    ));
    k.fin(&[&a, &b, &a1, &b1])
}

/// S-EI-011: endpoint change with concurrent, stale and duplicate events;
/// index checked after every fold of every ordering.
fn s011(c: Cand) -> Obs {
    let mut k = Chk::default();
    let (mut a, mut b) = world(
        c,
        &[("T", "work"), ("A", "work"), ("B", "work"), ("C", "work")],
    );
    let e = a.assert_edge("T", "A", "blocks", json!({})).unwrap();
    sync(&mut a, &mut b);
    let ip = a.clone().retarget_in_place(&e, "B");
    k.req(
        "EI-17 variant",
        matches!(ip, Ok(Some(_))) == c.mutable && ip.is_ok(),
        format!("in-place retarget result {ip:?} (mutable={})", c.mutable),
    );
    k.note(format!(
        "in-place retarget: {}",
        if c.mutable {
            "accepted, same id"
        } else {
            "not representable (immutable endpoints); replacement used"
        }
    ));
    let base = a.p.clone();
    let (ma, mb) = (a.mark(), b.mark());
    let hb_ = a.retarget(&e, "B").unwrap();
    a.retarget(&hb_, "A").unwrap();
    b.retarget(&e, "C").unwrap();
    let mut evs = a.since(ma);
    evs.extend(b.since(mb));
    evs.push(evs[0].clone()); // duplicate delivery
    sync(&mut a, &mut b);
    k.conv(
        &format!("{} events incl. duplicate", evs.len()),
        converge(&base, &evs, |p| {
            format!("{:?} {:?}", p.live_from("T"), p.blockers("T"))
        }),
    );
    k.same(&a, &b);
    let targets: BTreeSet<Id> = a.p.live_from("T").iter().map(|(_, t, _)| *t).collect();
    k.req(
        "EI-11",
        a.p.blockers("T") == targets,
        format!(
            "T blockers {:?} vs live targets {targets:?}",
            a.p.blockers("T")
        ),
    );
    k.note(format!("final live T->{targets:?}"));
    k.fin(&[&a, &b])
}

/// S-EI-012: type change blocking <-> non-blocking; write-time and merged
/// cycles.
fn s012(c: Cand) -> Obs {
    let mut k = Chk::default();
    let nodes = [("W", "work"), ("X", "work"), ("A", "work"), ("B", "work")];
    let (mut a, _) = world(c, &[nodes[0], nodes[1], nodes[2], nodes[3], ("C", "work")]);
    let e = a.assert_edge("W", "X", "relates", json!({})).unwrap();
    a.cite("C", &e).unwrap();
    k.req("EI-08", a.p.blockers("W").is_empty(), "relates blocks");
    let h = a.retype(&e, "blocks").unwrap();
    let cited = a.p.view(&e).map(|v| v.ty);
    k.req(
        "CIT-TY(DQ, EI-16) a citation keeps resolving to the relation type it cited",
        cited == Some("relates"),
        format!("C cited {e} as `relates`; after retype it resolves as {cited:?}"),
    );
    k.req(
        "EI-17",
        a.p.blockers("W") == BTreeSet::from(["X"]),
        format!("after retype to blocks: {:?}", a.p.blockers("W")),
    );
    let h2 = a.retype(&h, "relates").unwrap();
    k.req(
        "EI-17",
        a.p.blockers("W").is_empty(),
        "retype back still blocks",
    );
    a.assert_edge("A", "B", "blocks", json!({})).unwrap();
    let g = a.assert_edge("B", "A", "relates", json!({})).unwrap();
    let n = a.p.log.len();
    let r = a.retype(&g, "blocks");
    k.req(
        "EI-08 write-time cycle rejection",
        r.is_err() && a.p.log.len() == n,
        format!("local retype closing a cycle: {r:?}"),
    );
    // Merged cycle.
    let (mut a2, mut b2) = world(c, &nodes);
    let p = a2.assert_edge("A", "B", "relates", json!({})).unwrap();
    let q = a2.assert_edge("B", "A", "relates", json!({})).unwrap();
    sync(&mut a2, &mut b2);
    let base = a2.p.clone();
    let (ma, mb) = (a2.mark(), b2.mark());
    a2.retype(&p, "blocks").unwrap();
    b2.retype(&q, "blocks").unwrap();
    let mut evs = a2.since(ma);
    evs.extend(b2.since(mb));
    sync(&mut a2, &mut b2);
    k.conv(
        "merged retypes",
        converge(&base, &evs, |p| format!("{:?}", p.cycles())),
    );
    k.same(&a2, &b2);
    k.req(
        "EI-08 merged cycle reported",
        a2.p.cycles() == BTreeSet::from(["A", "B"])
            && a2.p.blockers("A") == BTreeSet::from(["B"])
            && a2.p.blockers("B") == BTreeSet::from(["A"]),
        format!("cycles {:?}", a2.p.cycles()),
    );
    k.note(format!(
        "PROFILE id kept across retype={} (handles {e} -> {h} -> {h2})",
        yn(e == h && h == h2)
    ));
    k.fin(&[&a, &a2, &b2])
}

/// S-EI-013 (+ S-EI-019 model part): edge add concurrent with endpoint
/// tombstone; restore/exclude/update guards around tombstoned endpoints.
fn s013(c: Cand) -> Obs {
    let mut k = Chk::default();
    let (mut a, mut b) = world(
        c,
        &[
            ("M", "work"),
            ("N", "work"),
            ("X", "work"),
            ("Y", "work"),
            ("Z", "work"),
        ],
    );
    let f = a.assert_edge("Y", "X", "blocks", json!({"n": 1})).unwrap();
    let g = a.assert_edge("Z", "X", "blocks", json!({})).unwrap();
    a.remove(&g).unwrap();
    sync(&mut a, &mut b);
    let base = a.p.clone();
    let (ma, mb) = (a.mark(), b.mark());
    a.tomb("X").unwrap();
    let hm = b.assert_edge("M", "X", "blocks", json!({})).unwrap();
    let mut evs = a.since(ma);
    evs.extend(b.since(mb));
    sync(&mut a, &mut b);
    k.conv(
        "tombstone vs add",
        converge(&base, &evs, |p| format!("{:?}", p.inn.get("X"))),
    );
    k.same(&a, &b);
    k.req(
        "EI-07 replay materializes",
        a.p.present(&hm) && a.p.inn.get("X").is_some_and(|s| s.contains(&hm)),
        "merged edge into tombstoned X missing",
    );
    k.req(
        "LC-25 (current)",
        a.p.blockers("M").is_empty(),
        format!("M blockers {:?}", a.p.blockers("M")),
    );
    let r1 = a.assert_edge("N", "X", "blocks", json!({}));
    k.req(
        "EI-07/S-EI-019 local reject",
        r1.is_err(),
        format!("{r1:?}"),
    );
    let r2 = a.restore(&g, None);
    k.req(
        "restore into tombstoned target rejected",
        r2.is_err(),
        format!("{r2:?}"),
    );
    k.req(
        "S-EI-019 pre-existing edge kept",
        a.p.present(&f) && a.p.inn.get("X").is_some_and(|s| s.contains(&f)),
        "pre-existing Y->X lost",
    );
    let upd = a.clone().update(&f, Patch::Set("n", json!(2)));
    let ex = a.exclude(&f, true);
    k.req(
        "PG-2 exclude edge with live from",
        ex.is_ok(),
        format!("{ex:?}"),
    );
    a.tomb("Y").unwrap();
    let ex2 = a.exclude(&f, false);
    k.req(
        "PG-2 exclude edge with tombstoned from",
        ex2.is_err(),
        format!("{ex2:?}"),
    );
    k.note(format!(
        "PROFILE payload edit on edge into tombstoned target: {}",
        match &upd {
            Ok(_) => "allowed".to_string(),
            Err(e) => format!("rejected ({e})"),
        }
    ));
    k.fin(&[&a, &b])
}

/// S-EI-014: edge exclusion vs removal; restore; participation under
/// update and under multiple asserters (lifecycle OD-11).
fn s014(c: Cand) -> Obs {
    let mut k = Chk::default();
    let (mut a0, mut b0) = world(c, &[("T", "work"), ("A", "work")]);
    let e = a0.assert_edge("T", "A", "blocks", json!({"w": 1})).unwrap();
    sync(&mut a0, &mut b0);
    let mut a = a0.clone();
    a.exclude(&e, true).unwrap();
    k.req(
        "LC-13/P-SAT",
        a.p.blockers("T") == BTreeSet::from(["A"]),
        format!("excluded edge stopped blocking: {:?}", a.p.blockers("T")),
    );
    k.req(
        "P-NORMAL/P-HIST",
        !a.p.default_edges().contains(&e)
            && a.p.history("T").contains(&e)
            && a.p.view(&e).is_some(),
        "excluded edge visibility wrong",
    );
    a.exclude_node("A", true).unwrap();
    a.exclude(&e, false).unwrap();
    k.req(
        "LC-13 node exclusion",
        a.p.blockers("T") == BTreeSet::from(["A"]) && !a.p.default_edges().contains(&e),
        "edge into excluded node",
    );
    a.exclude_node("A", false).unwrap();
    a.exclude(&e, true).unwrap();
    let mut ac = a.clone();
    ac.close("A").unwrap();
    k.req(
        "LC-13/S-LC-010 analogue",
        ac.p.blockers("T").is_empty(),
        "excluded edge to a done target still blocks",
    );
    a.remove(&e).unwrap();
    k.req(
        "removal releases",
        a.p.blockers("T").is_empty(),
        "removed edge blocks",
    );
    let r = a.restore(&e, None).unwrap();
    k.note(format!(
        "PROFILE remove+restore: same-id={} still-excluded={}",
        yn(r == e),
        yn(a.p.excluded(&r))
    ));
    // PART-1: concurrent exclude vs payload update.
    let (mut a1, mut b1) = (a0.clone(), b0.clone());
    let base = a1.p.clone();
    let (ma, mb) = (a1.mark(), b1.mark());
    a1.exclude(&e, true).unwrap();
    let hb = b1.update(&e, Patch::Set("w", json!(2))).unwrap();
    let mut evs = a1.since(ma);
    evs.extend(b1.since(mb));
    sync(&mut a1, &mut b1);
    k.conv(
        "exclude vs update",
        converge(&base, &evs, |p| format!("{:?}", p.default_edges())),
    );
    k.same(&a1, &b1);
    k.req(
        "PART-1 (G-P1 analogue) payload update does not change participation",
        a1.p.excluded(&hb) && !a1.p.default_edges().contains(&hb),
        format!(
            "current assertion {hb} excluded={} default={:?}",
            a1.p.excluded(&hb),
            a1.p.default_edges()
        ),
    );
    // PART-2: excluding one asserter's assertion keeps the other's.
    let (mut a2, mut b2) = (a0.clone(), b0.clone());
    let h2 = b2.assert_edge("T", "A", "blocks", json!({"w": 9})).unwrap();
    sync(&mut a2, &mut b2);
    a2.exclude(&e, true).unwrap();
    k.req(
        "PART-2 (EI-09) exclusion is per assertion",
        a2.p.default_edges().contains(&h2),
        format!("bob's {h2} hidden by alice's exclusion of {e}"),
    );
    k.fin(&[&a, &ac, &a1, &b1, &a2])
}

/// S-EI-015: cross-namespace edges under unrestricted and tenant views;
/// foreign-namespace writes; inert pointers.
fn s015(c: Cand) -> Obs {
    let mut k = Chk::default();
    let mut a = Rep::boot(c, "ra", "alice");
    let mut b = Rep::boot(c, "rb", "bob");
    a.create("T", "work");
    b.create("K", "prov");
    b.create("E", "prov");
    sync(&mut a, &mut b);
    let derefs0 = DEREFS.load(Ordering::SeqCst);
    let x = a.assert_edge(
        "T",
        "K",
        "blocks",
        json!({"note": "work-secret", "url": "https://invalid.example/x"}),
    );
    k.req(
        "LC-21 cross-namespace edge allowed",
        x.is_ok(),
        format!("{x:?}"),
    );
    let x = x.unwrap();
    a.ref_add("T", "https://invalid.example/ref").unwrap();
    sync(&mut a, &mut b);
    let y = b
        .assert_edge("E", "T", "supports", json!({"note": "prov-data"}))
        .unwrap();
    sync(&mut a, &mut b);
    let evs = a.events();
    let tw = Proj::rebuild(c, evs.iter().filter(|e| e.ns == "work"));
    let tp = Proj::rebuild(c, evs.iter().filter(|e| e.ns == "prov"));
    let full = a.p.view(&x).unwrap();
    k.req(
        "EI-14 same identity and payload in tenant(work)",
        tw.view(&x)
            .is_some_and(|v| v.payload == full.payload && v.id == full.id),
        "tenant(work) view of x differs",
    );
    let birth = tw.log.values().find_map(|e| match &e.op {
        EOp::EdgeAdd { id, .. } if *id == x => Some(e.clone()),
        _ => None,
    });
    let recomputed = birth.map(|e| match &e.op {
        EOp::EdgeAdd {
            from,
            to,
            ty,
            props,
            actor,
            ..
        } => match c.s {
            Strat::I3 => rel_key(e.ns, from, ty, to),
            _ => birth_id(
                e.ns,
                e.stamp.lamport,
                e.stamp.replica,
                from,
                to,
                ty,
                props,
                actor,
            ),
        },
        _ => unreachable!(),
    });
    k.req(
        "EI-14 id recomputable inside the tenant",
        recomputed.as_ref() == Some(&x),
        format!("recomputed {recomputed:?} vs {x}"),
    );
    k.req(
        "LC-20 foreign target missing -> unsatisfied",
        tw.blockers("T") == BTreeSet::from(["K"]) && !tw.nodes.contains_key("K"),
        format!("tenant(work) T blockers {:?}", tw.blockers("T")),
    );
    k.req(
        "R6 tenant(work) sees no prov edge data",
        !tw.inn.get("T").is_some_and(|s| s.contains(&y))
            && tw.view(&y).is_none()
            && !tw.all_payload_text().contains("prov-data"),
        "prov edge leaked into tenant(work)",
    );
    k.req(
        "R6 tenant(prov) sees no work edge data",
        tp.view(&x).is_none()
            && tp.inn.get("K").is_none_or(|s| s.is_empty())
            && !tp.all_payload_text().contains("work-secret")
            && !tp.history("K").contains(&x),
        "work edge leaked into tenant(prov)",
    );
    // Crafted foreign-namespace events (replay is total; G5 only guards
    // local writes): a payload overwrite and exclusion of x, and an earlier
    // assertion of the same relation from the prov namespace.
    let mut u = a.p.clone();
    let crafted = vec![
        Ev {
            stamp: Stamp {
                lamport: 1,
                replica: "r0",
            },
            ns: "prov",
            op: EOp::EdgeAdd {
                id: match c.s {
                    Strat::I3 => rel_key("prov", "T", "blocks", "K"),
                    _ => birth_id(
                        "prov",
                        1,
                        "r0",
                        "T",
                        "K",
                        "blocks",
                        &canon(&json!({"note": "prov-hijack"})),
                        "mallory",
                    ),
                },
                from: "T",
                to: "K",
                ty: "blocks",
                props: canon(&json!({"note": "prov-hijack"})),
                actor: "mallory",
            },
        },
        Ev {
            stamp: Stamp {
                lamport: 90,
                replica: "r0",
            },
            ns: "prov",
            op: EOp::EdgeSetMap {
                id: x.clone(),
                map: canon(&json!({"note": "prov-overwrite"})),
            },
        },
        Ev {
            stamp: Stamp {
                lamport: 91,
                replica: "r0",
            },
            ns: "prov",
            op: EOp::EdgeSetKey {
                id: x.clone(),
                key: "note".into(),
                val: Some(canon(&json!("prov-overwrite"))),
            },
        },
        Ev {
            stamp: Stamp {
                lamport: 92,
                replica: "r0",
            },
            ns: "prov",
            op: EOp::EdgePart {
                id: x.clone(),
                excluded: true,
            },
        },
    ];
    for e in &crafted {
        u.fold(e);
    }
    let ux = u.view(&x).unwrap();
    k.req(
        "EI-14 foreign-namespace writes never change a work edge",
        ux.payload == full.payload
            && !ux.excluded
            && ux.ns == "work"
            && ux.asserters == full.asserters,
        format!(
            "x after crafted prov events: ns={} payload={} excluded={} asserters={:?}",
            ux.ns, ux.payload, ux.excluded, ux.asserters
        ),
    );
    let tw2 = Proj::rebuild(c, u.log.values().filter(|e| e.ns == "work"));
    k.req(
        "EI-14 tenant(work) unaffected by foreign events",
        tw2.canon() == tw.canon(),
        "tenant(work) changed",
    );
    k.req(
        "ADR0013 inert pointers",
        DEREFS.load(Ordering::SeqCst) == derefs0,
        "a fold/rebuild dereferenced a pointer",
    );
    k.note(format!(
        "x={x} tenant(work) T blockers {:?}; crafted prov assertion folded as {}",
        tw.blockers("T"),
        if u.edges.len() > a.p.edges.len() {
            "a separate prov-owned edge"
        } else {
            "the SAME id as x"
        }
    ));
    k.fin(&[&a, &b])
}

/// S-EI-016: permutations with equal-clock ties, stale and duplicate events.
fn s016(c: Cand) -> Obs {
    let mut k = Chk::default();
    let (mut a, mut b) = world(c, &[("T", "work"), ("A", "work")]);
    let e = a.assert_edge("T", "A", "blocks", json!({"p": 0})).unwrap();
    sync(&mut a, &mut b);
    let base = a.p.clone();
    let (ma, mb) = (a.mark(), b.mark());
    let ha = a.update(&e, Patch::Set("p", json!(1))).unwrap(); // equal clock with rb
    let hb = b.update(&e, Patch::Set("p", json!(2))).unwrap();
    b.remove(&hb).unwrap();
    a.exclude(&ha, true).unwrap();
    let mut evs = a.since(ma);
    let bs = b.since(mb);
    evs.extend(bs.iter().cloned());
    evs.push(bs.last().unwrap().clone()); // duplicate of rb's remove
    sync(&mut a, &mut b);
    let o = k.conv(
        &format!("{} events (tie, stale, duplicate)", evs.len()),
        converge(&base, &evs, |p| {
            format!(
                "{:?} {:?} {:?}",
                p.live_from("T"),
                p.default_edges(),
                p.blockers("T")
            )
        }),
    );
    k.same(&a, &b);
    k.note(format!("final {}", o.unwrap_or_default()));
    k.fin(&[&a, &b])
}

// ================================================================ extra cases

/// Legacy fixtures: recompute every frozen EdgeAdd birth id with the
/// production hash function, then apply each strategy's identity function.
fn mig001(s: Strat) -> Obs {
    let mut k = Chk::default();
    let mut edges: Vec<(String, String, String, String, String)> = Vec::new();
    let legacy: Value = serde_json::from_str(LEGACY_OPS).unwrap();
    let base: Value = serde_json::from_str(BASELINE_OPS).unwrap();
    let mut iotas: Vec<Iota> = Vec::new();
    for r in legacy["records"].as_array().unwrap() {
        iotas.push(serde_json::from_str(r["iota_json"].as_str().unwrap()).unwrap());
    }
    for r in base["ops"].as_array().unwrap() {
        iotas.push(serde_json::from_str(r["iota_json_at0"].as_str().unwrap()).unwrap());
    }
    let mut removed = 0;
    for i in &iotas {
        match &i.op {
            CoreOp::EdgeAdd(e) => {
                // Harness invariant (measured in baseline/compatibility).
                assert_eq!(i.derived_edge_id(), e.id, "frozen birth id must re-derive");
                edges.push((
                    i.ns.to_string(),
                    e.from.to_hex(),
                    e.ty.clone(),
                    e.to.to_hex(),
                    e.id.to_hex(),
                ));
            }
            CoreOp::EdgeRemove { .. } => removed += 1,
            _ => {}
        }
    }
    let n = edges.len();
    assert!(n > 0, "fixtures hold edges");
    let mut groups: BTreeMap<(String, String, String, String), usize> = BTreeMap::new();
    for (ns, f, ty, t, _) in &edges {
        *groups
            .entry((ns.clone(), f.clone(), ty.clone(), t.clone()))
            .or_default() += 1;
    }
    let collisions = groups.values().filter(|c| **c > 1).count();
    match s {
        Strat::I1 | Strat::I2 => {
            k.note(format!(
                "{n} frozen EdgeAdd birth ids re-derived by pim_core (legacy {} + baseline {}); identity = stored birth id for all {n}; {removed} frozen EdgeRemove; reading needs no new op; {}",
                edges.len() - base["ops"].as_array().unwrap().iter().filter(|o| o["op"] == "edge_add").count(),
                base["ops"].as_array().unwrap().iter().filter(|o| o["op"] == "edge_add").count(),
                if s == Strat::I1 {
                    "update = remove + add (existing ops only)"
                } else {
                    "I2 update/restore/retarget need NEW ops (not additive fields: F7; not same-ID EdgeAdd: EI-03 wholesale replace and F1)"
                }
            ));
        }
        Strat::I3 => {
            let same = edges
                .iter()
                .filter(|(ns, f, ty, t, id)| rel_key(ns, f, ty, t) == *id)
                .count();
            k.req(
                "EI-10 legacy citations resolve under the strategy's identity function without a table",
                same == n,
                format!(
                    "{}/{n} legacy EdgeIds equal their relation key; legacy ids need an alias table or a second identity scheme; {collisions} relation groups hold >1 legacy edge (would collapse)",
                    same
                ),
            );
        }
    }
    k.note(format!("relation groups with >1 legacy edge: {collisions}"));
    k.fin(&[])
}

// ================================================================ driver

struct Scen {
    id: &'static str,
    /// Expected dispositions for CANDS [I1-fresh, I2-imm-key, I2-imm-map,
    /// I2-mut-key, I3-key, I3-map]: S satisfies, V expected counterexample,
    /// N unsupported state (reason printed).
    exp: &'static str,
    f: fn(Cand) -> Obs,
}

const SCENS: &[Scen] = &[
    Scen {
        id: "S-EI-004",
        exp: "NNNSNN",
        f: s004,
    },
    Scen {
        id: "S-EI-005",
        exp: "SSSSVV",
        f: s005,
    },
    Scen {
        id: "S-EI-006",
        exp: "SSSSVV",
        f: s006,
    },
    Scen {
        id: "S-EI-007",
        exp: "VSVSSV",
        f: s007,
    },
    Scen {
        id: "S-EI-008",
        exp: "SSSSSS",
        f: s008,
    },
    Scen {
        id: "S-EI-009",
        exp: "VSSSSS",
        f: s009,
    },
    Scen {
        id: "S-EI-010",
        exp: "VVVVSS",
        f: s010,
    },
    Scen {
        id: "S-EI-011",
        exp: "SSSSSS",
        f: s011,
    },
    Scen {
        id: "S-EI-012",
        exp: "SSSVSS",
        f: s012,
    },
    Scen {
        id: "S-EI-013",
        exp: "SSSSSS",
        f: s013,
    },
    Scen {
        id: "S-EI-014",
        exp: "VSSSVV",
        f: s014,
    },
    Scen {
        id: "S-EI-015",
        exp: "SSSSSS",
        f: s015,
    },
    Scen {
        id: "S-EI-016",
        exp: "SSSSSS",
        f: s016,
    },
];

fn disposition(o: Obs) -> (char, String) {
    match o {
        Obs::Sat(s) => ('S', s),
        Obs::Viol(s) => ('V', s),
        Obs::Na(s) => ('N', s),
    }
}

fn word(d: char) -> &'static str {
    match d {
        'S' => "satisfies",
        'V' => "expected-violation",
        'N' => "not-applicable",
        _ => "HARNESS-ERROR",
    }
}

/// Run one model case: observed disposition must equal the declared one.
fn check(exp: char, obs: Obs) -> (char, String) {
    let (got, text) = disposition(obs);
    assert!(
        got == exp,
        "UNEXPECTED disposition: declared {} observed {}: {text}",
        word(exp),
        word(got)
    );
    (got, format!("MODEL {} | {text}", word(got)))
}

#[test]
fn edge_models() {
    let mut c = Cases::new("edge_models");
    println!(
        "MODEL RESULTS: isolated reference models; they add no production operation or public update API and certify nothing about production backends"
    );
    let matrix: RefCell<BTreeMap<&str, Vec<char>>> = RefCell::new(BTreeMap::new());
    let tally: RefCell<BTreeMap<&str, [usize; 3]>> = RefCell::new(BTreeMap::new());
    for s in SCENS {
        for (i, cand) in CANDS.iter().enumerate() {
            let exp = s.exp.as_bytes()[i] as char;
            let id = format!("{}[{}]", s.id, cand.label);
            matrix
                .borrow_mut()
                .entry(s.id)
                .or_insert_with(|| vec!['E'; CANDS.len()]);
            c.run(&id, || {
                let (got, text) = check(exp, (s.f)(*cand));
                matrix.borrow_mut().get_mut(s.id).unwrap()[i] = got;
                let slot = match got {
                    'S' => 0,
                    'V' => 1,
                    _ => 2,
                };
                tally.borrow_mut().entry(cand.label).or_insert([0; 3])[slot] += 1;
                text
            });
        }
    }
    // Production replay rule (EI-03): F1 shape with the production-like
    // naive index (oracle-sensitivity control) and with index repair.
    c.run("S-EI-004[legacy-replace naive-index] ORACLE-EI-001", || {
        check('V', s004_legacy(true)).1
    });
    c.run("S-EI-004[legacy-replace fixed-index]", || {
        check('S', s004_legacy(false)).1
    });
    c.run("ORACLE-EI-002[I2-mut-key naive-index S-EI-011]", || {
        let _g = FlagGuard::set(&NAIVE_INDEX, true);
        check('V', s011(CANDS[3])).1
    });
    c.run("ORACLE-EI-003[I2-imm-key arrival-order S-EI-016]", || {
        let _g = FlagGuard::set(&ARRIVAL_ORDER, true);
        check('V', s016(CANDS[1])).1
    });
    c.run("ORACLE-EI-004[I2-imm-key delete-as-null S-EI-008]", || {
        let _g = FlagGuard::set(&DELETE_AS_NULL, true);
        check('V', s008(CANDS[1])).1
    });
    c.run("S-EI-015[I3-nsless-key]", || {
        let _g = FlagGuard::set(&NSLESS_KEY, true);
        check('V', s015(CANDS[4])).1
    });
    c.run("MIG-001[I1]", || check('S', mig001(Strat::I1)).1);
    c.run("MIG-001[I2]", || check('S', mig001(Strat::I2)).1);
    c.run("MIG-001[I3]", || check('V', mig001(Strat::I3)).1);
    c.run("NC-001", || {
        assert!(
            !negative_control(),
            "negative control: PIM_PROBE_NEGATIVE_CONTROL=1 forces this case to fail"
        );
        "negative control off (PIM_PROBE_NEGATIVE_CONTROL unset)".into()
    });

    println!(
        "MATRIX scenario | {}",
        CANDS.iter().map(|c| c.label).collect::<Vec<_>>().join(" ")
    );
    for (sid, row) in matrix.borrow().iter() {
        println!(
            "MATRIX {sid} | {}",
            row.iter()
                .map(|c| c.to_string())
                .collect::<Vec<_>>()
                .join(" ")
        );
    }
    for (label, [s, v, n]) in tally.borrow().iter() {
        println!("TALLY {label} satisfies={s} expected-violation={v} not-applicable={n}");
    }
    println!("PERMUTATIONS folded={}", PERMS.load(Ordering::SeqCst));
    println!("DEREFS total={}", DEREFS.load(Ordering::SeqCst));
    c.finish();
}
