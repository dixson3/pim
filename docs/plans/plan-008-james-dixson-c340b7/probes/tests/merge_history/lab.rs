//! Two-replica LABORATORY and neutral history helpers for the merge_history
//! suite (plan-008 Issue 3.1).
//!
//! * [`H`] names the six candidates this suite reports on and routes the
//!   per-candidate READ of a projection (`overlay`) and the per-candidate
//!   decision WRITES to the unchanged Issue 2.1-2.3 model code included by
//!   `#[path]` (`v_model`, `p_model`, `d_model`, `c_derived`, `c_register`).
//!   Nothing here selects, hides, satisfies or classifies on its own
//!   (execution brief rule 5).
//! * Real merges only: SQLite replicas exchange journals with
//!   `fixture::ship` (the library's journal-union by stamp) and rebuild;
//!   git replicas run the shipped `pim-git` `GitJournal::sync` against a
//!   bare remote in both orders. Duplicate delivery re-appends the same
//!   iotas through the real `Journal::append`.
//! * Neutral history helpers (PROBE TECHNIQUES, no shipped history API):
//!   arrival traces (projection after each delivery step), as-of folds of a
//!   lamport prefix, and the spec-binding index `binding_at` (the `_config`
//!   journal prefix folded by the shipped `pim_app::config::fold`).
//!
//! Provenance: `vdef_create` / `vdef_set` / `shared_def` are copied from
//! this bundle's `probes/tests/views_only/fixture.rs` and
//! `views_only/rich.rs` (Issue 2.1, commit 9e2a271) as free functions over
//! the participation fixture `W` (which dropped them in Issue 2.2).
//! Everything else is new for Issue 3.1.
//!
//! MIT, James Dixson.

#![allow(dead_code)]

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use pim_app::node::{CreateArgs, NodeCommand};
use pim_core::{
    Iota, Journal, Materializer, MemoryJournal, MergeTable, Namespace, Op, Projection, ReplicaId,
    Store,
};
use pim_git::GitJournal;
use pim_plan008_probes::{Check, Sink, Suite, canonical, projection_fp, scratch};
use pim_sqlite::SqliteJournal;
use serde_json::{Value, json};

use crate::c_derived as cd;
use crate::c_register as cr;
use crate::common::{Binds, Snap};
use crate::d_model as dm;
use crate::fixture::*;
use crate::layer::v_state;
use crate::p_model as pm;
use crate::v_model as vm;

pub const LIB: &str = "library-limitation";
pub const TECH: &str = "probe-technique: history = Journal::replay lamport prefix folded by the library Materializer (no shipped history API)";

// ================================================================ candidates

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum H {
    B,
    V,
    P,
    D,
    CD,
    CR,
}

pub const ALL: [H; 6] = [H::B, H::V, H::P, H::D, H::CD, H::CR];

impl H {
    pub fn name(self) -> &'static str {
        match self {
            H::B => "baseline",
            H::V => "V-rich",
            H::P => "P",
            H::D => "D",
            H::CD => "C-derived",
            H::CR => "C-register",
        }
    }
    pub fn prefix(self) -> &'static str {
        match self {
            H::B => "H-B",
            H::V => "H-V",
            H::P => "H-P",
            H::D => "H-D",
            H::CD => "H-CD",
            H::CR => "H-CR",
        }
    }
    pub fn layer(self) -> &'static str {
        match self {
            H::B => "current-library",
            _ => "candidate-model",
        }
    }
    pub fn tag(self) -> &'static str {
        match self {
            H::B => "b",
            H::V => "v",
            H::P => "p",
            H::D => "d",
            H::CD => "cd",
            H::CR => "cr",
        }
    }
    pub fn is_model(self) -> bool {
        self != H::B
    }
    /// Base visibility/participation candidate a C result is layered on.
    pub fn base(self) -> &'static str {
        match self {
            H::CD | H::CR => "P (Issue 2.2 participation/p_model.rs) for per-object exclusion",
            _ => "self",
        }
    }
}

// ================================================================ emission + coverage bookkeeping

static EMITTED: Mutex<BTreeSet<(String, String)>> = Mutex::new(BTreeSet::new());

/// Emit `c` and record (candidate, assertion) for the in-suite coverage
/// check (see `merge_history.rs`).
pub fn em(su: &mut Suite, h: H, c: Check) {
    EMITTED
        .lock()
        .unwrap()
        .insert((h.name().to_string(), c.assertion.clone()));
    su.emit(c);
}

pub fn emitted() -> BTreeSet<(String, String)> {
    EMITTED.lock().unwrap().clone()
}

// ================================================================ V-rich shared view config

/// Generic namespace holding SHARED view definitions (V-rich candidate
/// configuration objects; never a per-object field of a domain record).
pub const VDEFS: &str = "vdefs";

pub fn vdef_create(w: &mut W, name: &str, def: &Value, by: &str, back: &str) {
    w.use_ns(VDEFS);
    let label = format!("vdef:{name}");
    let v = w
        .node(NodeCommand::Create(CreateArgs {
            kind: "view-def".into(),
            props: vec![],
            prop_strs: vec![format!("name={name}"), format!("def={}", canonical(def))],
            labels: vec![],
            by: Some(by.into()),
        }))
        .unwrap_or_else(|e| panic!("vdef create {name}: {e}"));
    let id = v["node"]["id"].as_str().unwrap().to_string();
    w.l.add(&label, &id);
    w.use_ns(back);
}

pub fn vdef_set(w: &mut W, name: &str, def: &Value, by: &str, back: &str) {
    w.use_ns(VDEFS);
    let label = format!("vdef:{name}");
    let d = format!("def={}", canonical(def));
    w.update(&label, None, &[&d], Some(by))
        .unwrap_or_else(|e| panic!("vdef set {name}: {e}"));
    w.use_ns(back);
}

/// Shared view definition `name` in a snapshot (None if absent).
pub fn shared_def(st: &Snap, name: &str) -> Option<Value> {
    st.nodes
        .values()
        .find(|n| {
            n.ns == VDEFS
                && n.kind == "view-def"
                && n.props.get("name").and_then(Value::as_str) == Some(name)
        })
        .map(|n| serde_json::from_str(n.props["def"].as_str().unwrap()).unwrap())
}

/// The V-rich shared default work view (POL-ISSUE-DEFAULT-1 as created by
/// [`prep`]) and the planning view (blocking edges).
pub fn v_work() -> Value {
    vm::pol_default1("w", None, false, false, false)
}

// ================================================================ preparation per candidate

/// Candidate-specific configuration on a freshly built base store BEFORE
/// forking (so both replicas share it): V-rich creates its shared view
/// definitions, C-register seeds its registers (CR-SEED). Returns the
/// number of journal writes it made.
pub fn prep(h: H, w: &mut W, b: &Binds) -> usize {
    match h {
        H::V => {
            w.bind(VDEFS, None);
            vdef_create(w, "work", &v_work(), "curator", "w");
            vdef_create(w, "planning", &vm::planning("w"), "curator", "w");
            w.use_ns("w");
            2
        }
        H::CR => {
            let n = cr::seed(w, b);
            w.use_ns("w");
            n
        }
        _ => 0,
    }
}

// ================================================================ per-candidate read (overlay)

/// The candidate's own answer about node `label` on projection `p`
/// (library fields for baseline; the Issue 2.1-2.3 model functions for the
/// others). Pure read.
pub fn overlay(h: H, p: &Projection, w: &W, b: &Binds, label: &str) -> Value {
    let st = Snap::read(p);
    let id = w.hex(label);
    let lib = st.nodes.get(&id).map(|n| {
        json!({"status": n.eff, "assignee": n.props.get("assignee").cloned().unwrap_or(Value::Null)})
    });
    match h {
        H::B => lib.unwrap_or(Value::Null),
        H::V => {
            let space = st
                .nodes
                .get(&id)
                .map(|n| n.ns.clone())
                .unwrap_or_else(|| "w".into());
            let def = if space == "w" {
                shared_def(&st, "work").unwrap_or_else(v_work)
            } else {
                vm::pol_record(&space, None, false)
            };
            let vs = v_state(p, b);
            json!({"in_default_view": vm::eval(&vs, &def).nodes.contains(&id), "view": def["name"].clone()})
        }
        H::P => {
            let r = pm::node_part(&st, &id);
            json!({"participation": r["participation"], "source": r["source"]})
        }
        H::D => {
            let r = dm::node_part(&st, b, &id);
            json!({"participation": r["participation"], "source": r["source"]})
        }
        H::CD => {
            let r = cd::classify(&st, b, &id);
            json!({"class": r["class"], "interpretation": r["interpretation"]})
        }
        H::CR => {
            let r = cr::class_of(&st, b, &id);
            json!({"class": r["class"], "consistency": r["consistency"]})
        }
    }
}

/// Candidate-model event stream for node `label` derived from the journal
/// `ops` in replay order (positions `>= from`): ordinary transitions for
/// every candidate; P/D add decision-change events (their register /
/// override value); C-derived adds derived class-boundary events and
/// C-register register-write events (Issue 2.3 `layer::events_from`
/// semantics, reimplemented here over the same neutral fold). Baseline has
/// no candidate events (only dispatched Close/GateResolved effects).
pub fn model_events(h: H, w: &W, b: &Binds, ops: &[Iota], label: &str, from_lamport: u64) -> Value {
    let id = w.nid(label);
    let hex = id.to_hex();
    let mut p = Projection::new();
    let mt = MergeTable::new();
    let mut ordinary = vec![];
    let mut own = vec![];
    for i in ops {
        if i.target != id {
            p.fold(i, &mt);
            continue;
        }
        let before = Snap::read(&p);
        p.fold(i, &mt);
        if i.lamport <= from_lamport {
            continue;
        }
        let after = Snap::read(&p);
        let (Some(nb), Some(na)) = (before.nodes.get(&hex), after.nodes.get(&hex)) else {
            continue;
        };
        let ident = format!("{}@{}", i.lamport, i.replica.as_str());
        let by = i.by.as_ref().map(|a| a.as_str().to_string());
        if nb.eff != na.eff {
            ordinary.push(json!({"from": nb.eff, "to": na.eff, "by": by, "identity": ident}));
        }
        let pair = match h {
            H::B | H::V => None,
            H::P => Some((
                pm::node_part(&before, &hex)["participation"].clone(),
                pm::node_part(&after, &hex)["participation"].clone(),
            )),
            H::D => Some((
                dm::node_part(&before, b, &hex)["participation"].clone(),
                dm::node_part(&after, b, &hex)["participation"].clone(),
            )),
            H::CD => Some((
                cd::classify(&before, b, &hex)["class"].clone(),
                cd::classify(&after, b, &hex)["class"].clone(),
            )),
            H::CR => Some((
                cr::reg(nb).map(Value::from).unwrap_or(Value::Null),
                cr::reg(na).map(Value::from).unwrap_or(Value::Null),
            )),
        };
        if let Some((x, y)) = pair
            && x != y
        {
            own.push(json!({"from": x, "to": y, "by": by, "identity": ident}));
        }
    }
    let kind = match h {
        H::B => "none (library dispatches only Close/GateResolved effects)",
        H::V => "none (views dispatch nothing; ordinary transitions derived on read)",
        H::P => "participation-register change",
        H::D => "effective-participation change (override or derivation)",
        H::CD => "derived class-boundary",
        H::CR => "class-register write",
    };
    json!({"ordinary": ordinary, "candidate_events": own, "candidate_event_kind": kind})
}

/// Events in `v` (model_events output) as compact arrows.
pub fn ev_arrows(v: &Value) -> Value {
    let f = |k: &str| -> Vec<String> {
        v[k].as_array()
            .unwrap()
            .iter()
            .map(|e| format!("{}->{}", show(&e["from"]), show(&e["to"])))
            .collect()
    };
    json!({"ordinary": f("ordinary"), "candidate": f("candidate_events")})
}

fn show(v: &Value) -> String {
    match v {
        Value::String(s) => s.clone(),
        Value::Null => "null".into(),
        x => x.to_string(),
    }
}

// ================================================================ observers / delivery

pub type Obs = Store<SqliteJournal>;

/// Iotas of `src` not yet in the observer (by stamp) for every namespace.
pub fn ship_paths(src: &Path, dst: &Path) -> usize {
    ship_sqlite(src, dst)
}

/// An observer receiving `order` journals one delivery at a time; after
/// each delivery the observer rebuilds and `probe` records the arrival
/// state. A counting sink is attached before the first rebuild.
pub fn observe_steps(
    label: &str,
    order: &[&Path],
    probe: &dyn Fn(&Projection) -> Value,
) -> (Obs, PathBuf, Sink, Vec<Value>) {
    let p = scratch(label).join("obs.db");
    // create the db with the first delivery, then open the store
    ship_sqlite(order[0], &p);
    let mut s = Store::new(SqliteJournal::open(&p).unwrap(), ReplicaId::new("obs"));
    let sink = Sink::attach(&mut s, false);
    s.rebuild().unwrap();
    let mut arrival = vec![probe(s.projection())];
    for src in &order[1..] {
        ship_sqlite(src, &p);
        s.rebuild().unwrap();
        arrival.push(probe(s.projection()));
    }
    (s, p, sink, arrival)
}

/// Re-append the iotas of replica `rep` targeting `ns_name` that are
/// already present in the observer at `p` (duplicate delivery through the
/// real `Journal::append`). Returns (accepted?, error code).
pub fn dup_append(src: &Path, rep: &str, dst: &Path, from_lamport: u64) -> Value {
    let sj = SqliteJournal::open(src).unwrap();
    let mut dj = SqliteJournal::open(dst).unwrap();
    let mut n = 0;
    let mut outcomes = BTreeSet::new();
    for space in sj.namespaces().unwrap() {
        let iotas: Vec<Iota> = sj
            .replay(&space)
            .unwrap()
            .into_iter()
            .filter(|i| i.replica.as_str() == rep && i.lamport > from_lamport)
            .collect();
        if iotas.is_empty() {
            continue;
        }
        n += iotas.len();
        // one append per iota: a whole-batch refusal must not hide an
        // accepted duplicate
        for i in &iotas {
            let r = dj.append(&space, std::slice::from_ref(i));
            outcomes.insert(match r {
                Ok(()) => "accepted".to_string(),
                Err(e) => e.code().to_string(),
            });
        }
    }
    json!({"duplicated_iotas": n, "append": outcomes.into_iter().collect::<Vec<_>>()})
}

/// Projection fingerprint of an observer.
pub fn ofp(o: &Obs) -> String {
    projection_fp(o.projection())
}

/// Journal stamps (lamport@replica) of `ns` in replay order.
pub fn stamps(ops: &[Iota]) -> Vec<String> {
    ops.iter()
        .map(|i| format!("{}@{}", i.lamport, i.replica.as_str()))
        .collect()
}

/// Max lamport of a SQLite journal (all namespaces).
pub fn max_lamport(p: &Path) -> u64 {
    let j = SqliteJournal::open(p).unwrap();
    let mut m = 0;
    for n in j.namespaces().unwrap() {
        for i in j.replay(&n).unwrap() {
            m = m.max(i.lamport);
        }
    }
    m
}

/// Mutual exchange between two SQLite replicas (A pulls B, B pulls A),
/// then both rebuild.
pub fn exchange(a: &mut W, b: &mut W) {
    ship_sqlite(&b.path, &a.path);
    ship_sqlite(&a.path, &b.path);
    a.rebuild();
    b.rebuild();
}

// ================================================================ git replicas (real pim-git sync)

/// Copy a directory tree (bare git repos) into a fresh scratch location.
pub fn copy_tree(src: &Path, dst: &Path) {
    std::fs::create_dir_all(dst).unwrap();
    for e in std::fs::read_dir(src).unwrap() {
        let e = e.unwrap();
        let to = dst.join(e.file_name());
        if e.file_type().unwrap().is_dir() {
            copy_tree(&e.path(), &to);
        } else {
            std::fs::copy(e.path(), &to).unwrap();
        }
    }
}

pub struct GitPair {
    pub a: W,
    pub b: W,
    pub remote: String,
}

/// Fork FX-ISSUE-A on git: the base is built (replica `base`), pushed to a
/// bare remote and pulled into B; A reopens the base repo as replica `a`.
pub fn git_fork(label: &str, h: H, binds: &Binds) -> GitPair {
    let mut base = fx_issue(&format!("{label}-gbase"), Backend::Git, "base");
    prep(h, &mut base, binds);
    let rd = scratch(&format!("{label}-remote"));
    let remote = rd.join("remote.git");
    GitJournal::init_bare(&remote).unwrap();
    let remote = remote.to_str().unwrap().to_string();
    GitJournal::open(&base.path)
        .unwrap()
        .sync(&remote)
        .expect("sync base");
    let (l, edges, apath) = (base.l.clone(), base.edges.clone(), base.path.clone());
    drop(base);
    let bdir = scratch(&format!("{label}-gb"));
    let bpath = bdir.join("pim.git");
    GitJournal::init_bare(&bpath).unwrap();
    GitJournal::open(&bpath)
        .unwrap()
        .sync(&remote)
        .expect("sync b pull");
    let mut a = W::open(&apath, Backend::Git, "w", "a", l.clone(), edges.clone());
    let mut b = W::open(&bpath, Backend::Git, "w", "b", l, edges);
    a.rebuild();
    b.rebuild();
    GitPair { a, b, remote }
}

pub fn gsync(w: &W, remote: &str) -> Value {
    let r = GitJournal::open(&w.path)
        .unwrap()
        .sync(remote)
        .expect("sync");
    json!(r.namespaces.len())
}

// ================================================================ history helpers (probe technique)

/// Projection folded from every namespace's journal prefix with
/// `lamport <= k` (all namespaces, replay order).
pub fn as_of_all(w: &mut W, k: u64) -> Projection {
    let mut p = Projection::new();
    for i in w.all_ops().iter().filter(|i| i.lamport <= k) {
        p.fold(i, &MergeTable::new());
    }
    p
}

/// SB-PIN (spec-binding index, candidate-neutral MODEL): the spec bound to
/// namespace `space` at logical position `k` = the active binding(s) of the
/// `_config` journal PREFIX `lamport <= k`, folded by the shipped
/// `pim_app::config::fold` over an in-memory store (probe technique).
/// Returns `{library, sbpin, ambiguous, active}` as spec-hash LABELS:
/// `library` = the shipped winner rule (greatest wall-clock `created_at`,
/// ADR 0012), `sbpin` = the proposed rule (greatest create STAMP
/// (lamport, replica) among active bindings). Unbound -> nulls.
pub fn binding_at(w: &mut W, space: &str, k: u64) -> Value {
    let cfg: Vec<Iota> = w
        .ops("_config")
        .into_iter()
        .filter(|i| i.lamport <= k)
        .collect();
    binding_of(w, &cfg, space)
}

/// [`binding_at`] over an explicit `_config` iota list.
pub fn binding_of(w: &W, cfg: &[Iota], space: &str) -> Value {
    let mut j = MemoryJournal::new();
    j.append(&Namespace::new("_config"), cfg).unwrap();
    let mut s = Store::new(j, ReplicaId::new("sbpin"));
    s.rebuild().unwrap();
    let Ok(view) = pim_app::config::fold(&s) else {
        return json!({"library": null, "sbpin": null, "ambiguous": false, "active": 0});
    };
    let lab = |b: &pim_app::config::BindingEntry| -> Value {
        view.spec_by_node(&b.appspec)
            .map(|e| json!(w.l.name(&e.hash)))
            .unwrap_or(Value::Null)
    };
    let active = view.active_bindings(space);
    let lib = view.binding(space).map(lab).unwrap_or(Value::Null);
    let stamp_of = |b: &pim_app::config::BindingEntry| {
        cfg.iter()
            .find(|i| i.target == b.node && i.op.is_create())
            .map(Iota::stamp)
    };
    let pin = active
        .iter()
        .max_by_key(|b| stamp_of(b))
        .map(|b| lab(b))
        .unwrap_or(Value::Null);
    json!({"library": lib, "sbpin": pin, "ambiguous": view.is_ambiguous(space), "active": active.len()})
}

/// AppSpec text of a spec-hash label.
pub fn spec_text(label: &str) -> &'static str {
    match label {
        "H1" => ISSUE,
        "H2" => ISSUE_V2X,
        "H3" => ISSUE_V3X,
        "G1" => GUIDANCE,
        "P1" => PROVENANCE,
        other => panic!("unknown spec label {other}"),
    }
}

/// Bindings for the models built from PINNED spec labels (the labels come
/// from [`binding_at`], i.e. from the journal, not from the probe).
pub fn binds_for(pairs: &[(&str, &str)]) -> Binds {
    pairs
        .iter()
        .map(|(space, l)| {
            crate::cand::bind(
                space,
                l,
                pim_core::AppSpec::from_toml(spec_text(l)).unwrap(),
            )
        })
        .collect()
}

/// Keyed map helper.
pub fn kv(pairs: &[(&str, Value)]) -> Value {
    let m: BTreeMap<String, Value> = pairs
        .iter()
        .map(|(k, v)| (k.to_string(), v.clone()))
        .collect();
    json!(m)
}

/// sha256 hex of a file's bytes.
pub fn file_sha(p: &Path) -> String {
    use sha2::{Digest, Sha256};
    hex::encode(Sha256::digest(std::fs::read(p).unwrap()))
}

/// Rendered iota `{op, field?, by, replica}` for history listings.
pub fn hist_entry(w: &W, i: &Iota) -> Value {
    let by = i.by.as_ref().map(|a| a.as_str().to_string());
    let target = w.l.name(&i.target.to_hex());
    match &i.op {
        Op::Set { field, value } => {
            json!({"op": "set", "field": crate::cand::relabel(w, field), "value": value, "target": target, "by": by, "replica": i.replica.as_str()})
        }
        o => json!({"op": op_tag(o), "target": target, "by": by, "replica": i.replica.as_str()}),
    }
}
