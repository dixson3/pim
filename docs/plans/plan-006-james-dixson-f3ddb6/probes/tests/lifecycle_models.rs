//! plan-006 Issue 2.1: ISOLATED REFERENCE MODELS of the three lifecycle
//! alternatives (MODEL layer).
//!
//! Every result printed by this target is a **MODEL** result. The models are
//! pure Rust, self-contained in this file, and never call a production write
//! path. They add no production operation and certify nothing about pim's
//! backends or any future client. `pim_core::AppSpec` is used only by the
//! calibration case CAL-001, which checks that the model's app vocabularies
//! and readiness sets match the shipped `apps/*.toml`.
//!
//! Alternatives (plan Approach):
//! * A1 app-only domain state + declarative default views (hide = an app
//!   state transition into the kind's declared hide state);
//! * A2 orthogonal reversible participation registers on nodes and edges;
//! * A3 participation derived from AppSpec rules + explicit override register.
//!
//! Placements: `shared` = the hide action is journaled and replicates;
//! `local` = the hide action lands in agent-local, never-journaled view
//! config. AppSpec content (view rules, derivation rules) is always shared:
//! it is bound per namespace and versioned.
//!
//! Every scenario from `design/scenario-matrix.md` tagged `lifecycle_models`
//! runs IDENTICALLY against all six candidates. Each case declares an
//! expected disposition (S satisfies / V expected counterexample / N
//! not-applicable). A case passes when the observed disposition equals the
//! declared one. Any other outcome, or a harness panic, fails the target.
//!
//! Issue 2.2 extensions (declared-expectation cases, same pass rule):
//! * `[A3lw-shared]`: every scenario re-run for A3-shared with TEMPORAL
//!   precedence (the later of the override and the derivation inputs wins)
//!   instead of the static override-always-wins rule;
//! * `S-LC-037[A2-layered]`: A2 with BOTH a shared journaled register and
//!   a never-journaled personal exclusion layer that can only narrow.
//!
//! Run: `bash docs/plans/plan-006-james-dixson-f3ddb6/probes/run.sh lifecycle_models`.
//! MIT, James Dixson.

use std::cell::{Cell, RefCell};
use std::collections::{BTreeMap, BTreeSet};
use std::sync::atomic::{AtomicUsize, Ordering};

use pim_core::appspec::{AppSpec, ReadinessRole};
use pim_plan006_probes::{Cases, negative_control};

const ISSUE: &str = include_str!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../../../apps/issue.toml"
));
const GUIDANCE: &str = include_str!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../../../apps/guidance.toml"
));
const PROVENANCE: &str = include_str!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../../../apps/provenance.toml"
));

type Id = &'static str;

/// Total event orderings folded by every permutation check in this run.
static PERMS: AtomicUsize = AtomicUsize::new(0);

// Issue 2.2 model extensions (variant switches; the #[test] is single-threaded).
thread_local! {
    /// A3 precedence variant: `false` = static (override always wins; the
    /// Issue 2.1 model); `true` = temporal "later of override and
    /// derivation input wins" (derivation inputs = the node's status stamp
    /// and its namespace's AppSpec binding stamp).
    static A3_LATER_WINS: Cell<bool> = const { Cell::new(false) };
    /// A2 layered placement: shared journaled register AND an agent-local
    /// personal exclusion set that can only narrow the default view.
    static A2_LAYERED: Cell<bool> = const { Cell::new(false) };
    /// Issue 5.1 review concern R5.1-C1: the AppSpec configuration bound by
    /// `Rep::boot`, as (issue version, guidance version). (1, 1) is the
    /// Issue 2.1/2.2 configuration every un-suffixed row was declared under;
    /// the spec-configuration sweep re-runs every scenario under (2, 1),
    /// (1, 2) and (2, 2) with its own declared rows (`CFG_SWEEP`).
    static SPEC_CFG: Cell<(u32, u32)> = const { Cell::new((1, 1)) };
}

fn spec_cfg() -> (u32, u32) {
    SPEC_CFG.with(Cell::get)
}

fn a3_later_wins() -> bool {
    A3_LATER_WINS.with(Cell::get)
}

fn a2_layered() -> bool {
    A2_LAYERED.with(Cell::get)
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
        if let Some((cs, cv)) = &self.0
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

// ================================================================ journal

/// Replicated model operations. `NodePart`/`EdgePart` exist only for A2,
/// `NodeOverride`/`EdgeOverride` only for A3. The model has no untombstone.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Op {
    Create {
        node: Id,
        kind: Id,
        status: Option<Id>,
    },
    SetStatus {
        node: Id,
        status: Id,
    },
    Tombstone {
        node: Id,
    },
    Resolve {
        node: Id,
    },
    EdgeAdd {
        edge: Id,
        from: Id,
        to: Id,
        ty: Id,
    },
    EdgeRemove {
        edge: Id,
    },
    NodePart {
        node: Id,
        excluded: bool,
    },
    EdgePart {
        edge: Id,
        excluded: bool,
    },
    NodeOverride {
        node: Id,
        value: Option<bool>,
    },
    EdgeOverride {
        edge: Id,
        value: Option<bool>,
    },
    Bind {
        app: Id,
        version: u32,
    },
    RefAdd {
        node: Id,
        locator: Id,
    },
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct Ev {
    stamp: Stamp,
    ns: Id,
    op: Op,
}

fn ev(lamport: u64, replica: Id, ns: Id, op: Op) -> Ev {
    Ev {
        stamp: Stamp { lamport, replica },
        ns,
        op,
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct NodeSt {
    born: Option<(Id, Id)>, // (ns, kind)
    status: Lww<Id>,
    tomb: bool,
    resolved: bool,
    part: Lww<bool>,        // A2: excluded?
    ovr: Lww<Option<bool>>, // A3: Some(excluded) / None = cleared
    refs: BTreeSet<Id>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct EdgeSt {
    born: Option<(Id, Id, Id, Id)>, // (ns, from, to, ty)
    present: Lww<bool>,
    part: Lww<bool>,
    ovr: Lww<Option<bool>>,
}

/// Folded projection. Fold is total (no validation), idempotent and
/// order-independent by construction: every field is an LWW register, a
/// monotone flag or a set. `log` keeps every event for audit/history.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct Proj {
    nodes: BTreeMap<Id, NodeSt>,
    edges: BTreeMap<Id, EdgeSt>,
    binds: BTreeMap<Id, Lww<(Id, u32)>>,
    log: BTreeMap<Stamp, Ev>,
}

impl Proj {
    fn fold(&mut self, e: &Ev) {
        self.log.insert(e.stamp.clone(), e.clone());
        let s = &e.stamp;
        match &e.op {
            Op::Create { node, kind, status } => {
                let n = self.nodes.entry(*node).or_default();
                let b = Some((e.ns, *kind));
                if n.born.is_none() || b < n.born {
                    n.born = b;
                }
                if let Some(st) = status {
                    n.status.put(s, st);
                }
            }
            Op::SetStatus { node, status } => {
                self.nodes.entry(*node).or_default().status.put(s, status)
            }
            Op::Tombstone { node } => self.nodes.entry(*node).or_default().tomb = true,
            Op::Resolve { node } => self.nodes.entry(*node).or_default().resolved = true,
            Op::RefAdd { node, locator } => {
                self.nodes.entry(*node).or_default().refs.insert(*locator);
            }
            Op::NodePart { node, excluded } => {
                self.nodes.entry(*node).or_default().part.put(s, excluded)
            }
            Op::NodeOverride { node, value } => {
                self.nodes.entry(*node).or_default().ovr.put(s, value)
            }
            Op::EdgeAdd { edge, from, to, ty } => {
                let x = self.edges.entry(*edge).or_default();
                x.born = Some((e.ns, *from, *to, *ty));
                x.present.put(s, &true);
            }
            Op::EdgeRemove { edge } => self.edges.entry(*edge).or_default().present.put(s, &false),
            Op::EdgePart { edge, excluded } => {
                self.edges.entry(*edge).or_default().part.put(s, excluded)
            }
            Op::EdgeOverride { edge, value } => {
                self.edges.entry(*edge).or_default().ovr.put(s, value)
            }
            Op::Bind { app, version } => self
                .binds
                .entry(e.ns)
                .or_default()
                .put(s, &(*app, *version)),
        }
    }

    fn rebuild<'a>(evs: impl IntoIterator<Item = &'a Ev>) -> Proj {
        let mut p = Proj::default();
        for e in evs {
            p.fold(e);
        }
        p
    }

    fn canon(&self) -> String {
        format!(
            "{:?}|{:?}|{:?}|{:?}",
            self.nodes,
            self.edges,
            self.binds,
            self.log.keys().collect::<Vec<_>>()
        )
    }
}

// ================================================================ AppSpecs

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Role {
    Dependency,
    Blocker,
    Parent,
    Children,
}

#[derive(Clone, Debug)]
struct KindM {
    name: Id,
    statuses: Vec<Id>,
    initial: Id,
    /// A1 only: the state a hide transitions into.
    hide_state: Id,
}

#[derive(Clone, Debug)]
struct ReadyM {
    actionable: Vec<Id>,
    done: Vec<Id>,
    gate_kinds: Vec<Id>,
    exclude_kinds: Vec<Id>,
}

/// Model AppSpec. `default_excluded` is the declarative default-view rule:
/// A1 uses it as the view filter, A3 as its derivation rule; A2 ignores it.
#[derive(Clone, Debug)]
struct MSpec {
    kinds: Vec<KindM>,
    edges: Vec<(Id, Option<Role>)>,
    ready: Option<ReadyM>,
    default_excluded: Vec<Id>,
}

impl MSpec {
    fn kind(&self, k: &str) -> Option<&KindM> {
        self.kinds.iter().find(|x| x.name == k)
    }
    fn role(&self, ty: &str) -> Option<Role> {
        self.edges
            .iter()
            .find(|(n, _)| *n == ty)
            .and_then(|(_, r)| *r)
    }
}

fn km(name: Id, statuses: &[Id], initial: Id, hide_state: Id) -> KindM {
    KindM {
        name,
        statuses: statuses.to_vec(),
        initial,
        hide_state,
    }
}

/// Model AppSpecs mirroring `apps/*.toml` (calibrated by CAL-001), plus the
/// A1 vocabulary extension `archived` where an app has no non-done state a
/// hide could use. Versions: issue v1 (view hides archived), v2 (also closed),
/// v3 (A1d: archived counted done); guidance v1 (view hides retired), v2
/// (also superseded); provenance v1 (view hides archived, retracted).
fn spec(app: &str, version: u32) -> Option<MSpec> {
    use Role::*;
    match app {
        "issue" => {
            let wf: &[Id] = &[
                "open",
                "in_progress",
                "blocked",
                "deferred",
                "closed",
                "archived",
            ];
            Some(MSpec {
                kinds: vec![
                    km("task", wf, "open", "archived"),
                    km("epic", wf, "open", "archived"),
                    km("gate", &["open", "closed", "archived"], "open", "archived"),
                ],
                edges: vec![
                    ("blocks", Some(Dependency)),
                    ("parent-child", Some(Parent)),
                    ("waits-for", Some(Children)),
                    ("discovered-from", None),
                    ("related", None),
                ],
                ready: Some(ReadyM {
                    actionable: vec!["open"],
                    done: if version == 3 {
                        vec!["closed", "archived"]
                    } else {
                        vec!["closed"]
                    },
                    gate_kinds: vec!["gate"],
                    exclude_kinds: vec!["gate"],
                }),
                default_excluded: if version == 2 {
                    vec!["archived", "closed"]
                } else {
                    vec!["archived"]
                },
            })
        }
        "guidance" => {
            let st: &[Id] = &["active", "superseded", "retired"];
            Some(MSpec {
                kinds: vec![
                    km("rule", st, "active", "retired"),
                    km("guidance", st, "active", "retired"),
                ],
                edges: vec![("supersedes", None), ("elaborates", None)],
                ready: None,
                default_excluded: if version == 2 {
                    vec!["retired", "superseded"]
                } else {
                    vec!["retired"]
                },
            })
        }
        "provenance" => {
            let oc: &[Id] = &["open", "closed", "archived"];
            Some(MSpec {
                kinds: vec![
                    km(
                        "claim",
                        &["proposed", "accepted", "contested", "retracted", "archived"],
                        "proposed",
                        "archived",
                    ),
                    km("source", oc, "open", "archived"),
                    km("evidence", oc, "open", "archived"),
                ],
                edges: vec![
                    ("supports", Some(Blocker)),
                    ("refutes", Some(Blocker)),
                    ("cites", None),
                    ("derived-from", Some(Dependency)),
                ],
                ready: Some(ReadyM {
                    actionable: vec!["proposed", "contested"],
                    done: vec!["closed", "accepted", "retracted"],
                    gate_kinds: vec![],
                    exclude_kinds: vec!["source", "evidence"],
                }),
                default_excluded: vec!["archived", "retracted"],
            })
        }
        _ => None,
    }
}

// ================================================================ candidates

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Alt {
    A1,
    A2,
    A3,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Place {
    Shared,
    Local,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Cand {
    alt: Alt,
    place: Place,
}

impl Cand {
    fn label(&self) -> String {
        format!(
            "{:?}-{}",
            self.alt,
            if self.place == Place::Shared {
                "shared"
            } else {
                "local"
            }
        )
    }
    fn shared(&self) -> bool {
        self.place == Place::Shared
    }
}

const CANDS: [Cand; 6] = [
    Cand {
        alt: Alt::A1,
        place: Place::Shared,
    },
    Cand {
        alt: Alt::A1,
        place: Place::Local,
    },
    Cand {
        alt: Alt::A2,
        place: Place::Shared,
    },
    Cand {
        alt: Alt::A2,
        place: Place::Local,
    },
    Cand {
        alt: Alt::A3,
        place: Place::Shared,
    },
    Cand {
        alt: Alt::A3,
        place: Place::Local,
    },
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Interp {
    /// Baseline (LC-10): the queried namespace's spec judges every target.
    Source,
    /// LC-28 alternative: each target judged by its own namespace's spec.
    Dest,
}

/// Readiness policy. The operator-hypothesis policy (P-SAT) never consults
/// participation; `naive` is the ORACLE-001 strawman only.
#[derive(Clone, Copy, Debug)]
struct Policy {
    tomb_satisfies: bool,
    naive: bool,
    interp: Interp,
}

const POLICY: Policy = Policy {
    tomb_satisfies: true,
    naive: false,
    interp: Interp::Source,
};

/// Agent-local, never-journaled view config (local placements).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct Local {
    states: BTreeMap<Id, BTreeSet<Id>>, // A1-local: ns -> filtered states
    nodes: BTreeSet<Id>,                // A2-local
    edges: BTreeSet<Id>,                // A2-local
    novr: BTreeMap<Id, bool>,           // A3-local
    eovr: BTreeMap<Id, bool>,           // A3-local
}

enum Act {
    Done,
    NotRep(String),
}

#[derive(Default)]
struct Report {
    blocked: BTreeMap<Id, Vec<(Id, Role)>>,
    ready_all: BTreeSet<Id>,
    ready_default: BTreeSet<Id>,
    cycles: BTreeSet<Id>,
}

impl Report {
    fn blockers(&self, n: &str) -> Vec<Id> {
        let mut v: Vec<Id> = self
            .blocked
            .get(n)
            .map(|b| b.iter().map(|(x, _)| *x).collect())
            .unwrap_or_default();
        v.sort();
        v.dedup();
        v
    }
}

/// One model replica (journal + projection + local view config).
#[derive(Clone)]
struct Rep {
    name: Id,
    c: Cand,
    lamport: u64,
    proj: Proj,
    local: Local,
    triggers: Vec<String>,
    trace: Vec<String>,
    pol: Policy,
}

impl Rep {
    fn new(c: Cand, name: Id) -> Rep {
        Rep {
            name,
            c,
            lamport: 0,
            proj: Proj::default(),
            local: Local::default(),
            triggers: vec![],
            trace: vec![],
            pol: POLICY,
        }
    }

    /// A replica with the standard bindings: work=issue v{I}, prov=provenance
    /// v1, rules=guidance v{G} where (I, G) = `spec_cfg()` (default (1, 1));
    /// `raw` stays unbound.
    fn boot(c: Cand, name: Id) -> Rep {
        let mut r = Rep::new(c, name);
        let (iv, gv) = spec_cfg();
        for (ns, app, version) in [
            ("work", "issue", iv),
            ("prov", "provenance", 1),
            ("rules", "guidance", gv),
        ] {
            r.apply_in(ns, Op::Bind { app, version }).expect("bind");
        }
        r.trace.clear();
        r
    }

    fn with_proj(&self, p: Proj) -> Rep {
        let mut r = self.clone();
        r.proj = p;
        r
    }

    /// Tenant-restricted view: only events of the allowed namespaces fold.
    fn tenant(&self, allowed: &[Id]) -> Rep {
        let p = Proj::rebuild(self.proj.log.values().filter(|e| allowed.contains(&e.ns)));
        self.with_proj(p)
    }

    fn events(&self) -> Vec<Ev> {
        self.proj.log.values().cloned().collect()
    }

    fn events_since(&self, lamport: u64) -> Vec<Ev> {
        self.proj
            .log
            .values()
            .filter(|e| e.stamp.replica == self.name && e.stamp.lamport > lamport)
            .cloned()
            .collect()
    }

    fn recv(&mut self, evs: &[Ev]) {
        for e in evs {
            self.lamport = self.lamport.max(e.stamp.lamport);
            if !self.proj.log.contains_key(&e.stamp) {
                self.trace.push(format!(
                    "{} recv {}@{} {:?}",
                    self.name, e.stamp.replica, e.stamp.lamport, e.op
                ));
            }
            self.proj.fold(e);
        }
    }

    // ------------------------------------------------------------ lookup

    fn node(&self, id: &str) -> Option<&NodeSt> {
        self.proj.nodes.get(id).filter(|n| n.born.is_some())
    }
    fn ns_of(&self, id: &str) -> Option<Id> {
        self.node(id).and_then(|n| n.born).map(|b| b.0)
    }
    fn status(&self, id: &str) -> Option<Id> {
        self.node(id).and_then(|n| n.status.get().copied())
    }
    fn spec_of(&self, ns: &str) -> Option<MSpec> {
        self.proj
            .binds
            .get(ns)
            .and_then(|l| l.get())
            .and_then(|(a, v)| spec(a, *v))
    }
    fn kind_spec(&self, id: &str) -> Option<KindM> {
        let (ns, kind) = self.node(id)?.born?;
        self.spec_of(ns)?.kind(kind).cloned()
    }

    // ------------------------------------------------------------ writes

    fn live(&self, id: &str) -> Result<&NodeSt, String> {
        let n = self.node(id).ok_or_else(|| format!("not_found: {id}"))?;
        if n.tomb {
            Err(format!("conflict: {id} is tombstoned"))
        } else {
            Ok(n)
        }
    }

    fn edge_role(&self, ns: &str, ty: &str) -> Option<Role> {
        self.spec_of(ns).and_then(|s| s.role(ty))
    }

    /// Present edges with a readiness role (role from the edge's own ns spec).
    fn live_edges(&self) -> Vec<(Id, Id, Id, Role)> {
        self.proj
            .edges
            .iter()
            .filter_map(|(id, e)| {
                let (ns, f, t, ty) = e.born?;
                if e.present.get() != Some(&true) {
                    return None;
                }
                Some((*id, f, t, self.edge_role(ns, ty)?))
            })
            .collect()
    }

    /// "Waits-on" adjacency: Dependency/Parent/Children from->to, Blocker to->from.
    fn waits_adj(&self) -> BTreeMap<Id, BTreeSet<Id>> {
        let mut adj: BTreeMap<Id, BTreeSet<Id>> = BTreeMap::new();
        for (_, f, t, r) in self.live_edges() {
            let (a, b) = if r == Role::Blocker { (t, f) } else { (f, t) };
            adj.entry(a).or_default().insert(b);
        }
        adj
    }

    fn reaches(adj: &BTreeMap<Id, BTreeSet<Id>>, from: Id, to: Id) -> bool {
        let mut seen = BTreeSet::new();
        let mut stack = vec![from];
        while let Some(x) = stack.pop() {
            if x == to {
                return true;
            }
            if seen.insert(x) {
                stack.extend(adj.get(x).into_iter().flatten().copied());
            }
        }
        false
    }

    /// Local validation (mirrors the shape of A14/A29: target must be live;
    /// write-time blocking-cycle rejection). Fold never re-checks (A15).
    fn validate(&self, ns: Id, op: &Op) -> Result<(), String> {
        match op {
            Op::Create { node, .. } => {
                if self.node(node).is_some() {
                    return Err(format!("conflict: {node} exists"));
                }
            }
            Op::SetStatus { node, status } => {
                let n = self.live(node)?;
                if let Some(k) = self.kind_spec(node) {
                    if !k.statuses.contains(status) {
                        return Err(format!("unknown_status {status}"));
                    }
                    let cur = n.status.get().copied();
                    if cur == Some(k.hide_state) && *status != k.initial && Some(*status) != cur {
                        return Err(format!(
                            "transition {}->{status} not declared (hide state exits only to initial)",
                            k.hide_state
                        ));
                    }
                }
            }
            Op::Tombstone { node }
            | Op::Resolve { node }
            | Op::RefAdd { node, .. }
            | Op::NodePart { node, .. }
            | Op::NodeOverride { node, .. } => {
                self.live(node)?;
            }
            Op::EdgeAdd { from, to, ty, .. } => {
                self.live(from)?;
                self.live(to)?;
                if let Some(r) = self.edge_role(ns, ty) {
                    let (a, b) = if r == Role::Blocker {
                        (*to, *from)
                    } else {
                        (*from, *to)
                    };
                    if Rep::reaches(&self.waits_adj(), b, a) {
                        return Err("conflict: blocking cycle".into());
                    }
                }
            }
            Op::EdgeRemove { edge } | Op::EdgePart { edge, .. } | Op::EdgeOverride { edge, .. } => {
                let e = self
                    .proj
                    .edges
                    .get(edge)
                    .and_then(|e| e.born.map(|b| (b, e.present.get() == Some(&true))));
                let ((_, from, _, _), present) =
                    e.ok_or_else(|| format!("not_found: edge {edge}"))?;
                if matches!(op, Op::EdgeRemove { .. }) && !present {
                    return Err(format!("not_found: edge {edge} not present"));
                }
                self.live(from)?;
            }
            Op::Bind { .. } => {}
        }
        Ok(())
    }

    fn apply_in(&mut self, ns: Id, op: Op) -> Result<(), String> {
        if let Err(e) = self.validate(ns, &op) {
            self.trace
                .push(format!("{} REJECT {:?} ({e})", self.name, op));
            return Err(e);
        }
        // Local-apply-only workflow triggers (LC-12): fold never emits.
        if let Op::SetStatus { node, status } = &op {
            let old = self.status(node).unwrap_or("-");
            if old != *status {
                self.triggers.push(format!("status:{node}:{old}->{status}"));
                if *status == "closed" {
                    self.triggers.push(format!("close:{node}"));
                }
                if old == "closed" {
                    self.triggers.push(format!("reopen:{node}"));
                }
            }
        }
        if let Op::Resolve { node } = &op {
            self.triggers.push(format!("gate_resolved:{node}"));
        }
        self.lamport += 1;
        let e = ev(self.lamport, self.name, ns, op);
        self.trace.push(format!(
            "{}@{} [{}] {:?}",
            self.name, self.lamport, ns, e.op
        ));
        self.proj.fold(&e);
        Ok(())
    }

    fn op_ns(&self, op: &Op) -> Result<Id, String> {
        match op {
            Op::Create { .. } | Op::Bind { .. } => Err("namespace required".into()),
            Op::SetStatus { node, .. }
            | Op::Tombstone { node }
            | Op::Resolve { node }
            | Op::RefAdd { node, .. }
            | Op::NodePart { node, .. }
            | Op::NodeOverride { node, .. }
            | Op::EdgeAdd { from: node, .. } => {
                self.ns_of(node).ok_or_else(|| format!("not_found: {node}"))
            }
            Op::EdgeRemove { edge } | Op::EdgePart { edge, .. } | Op::EdgeOverride { edge, .. } => {
                self.proj
                    .edges
                    .get(edge)
                    .and_then(|e| e.born)
                    .map(|b| b.0)
                    .ok_or_else(|| format!("not_found: edge {edge}"))
            }
        }
    }

    fn apply(&mut self, op: Op) -> Result<(), String> {
        match self.op_ns(&op) {
            Ok(ns) => self.apply_in(ns, op),
            Err(e) => {
                self.trace
                    .push(format!("{} REJECT {:?} ({e})", self.name, op));
                Err(e)
            }
        }
    }

    // fixture helpers (a failure here is a harness error -> panic)
    fn mk(&mut self, ns: Id, id: Id, kind: Id) {
        let st = self
            .spec_of(ns)
            .and_then(|s| s.kind(kind).map(|k| k.initial));
        self.apply_in(
            ns,
            Op::Create {
                node: id,
                kind,
                status: st,
            },
        )
        .expect("create");
    }
    fn set(&mut self, id: Id, status: Id) -> Result<(), String> {
        self.apply(Op::SetStatus { node: id, status })
    }
    fn st(&mut self, id: Id, status: Id) {
        self.set(id, status).expect("set status");
    }
    fn edge(&mut self, edge: Id, from: Id, to: Id, ty: Id) {
        self.apply(Op::EdgeAdd { edge, from, to, ty })
            .expect("edge add");
    }
    fn tomb(&mut self, id: Id) {
        self.apply(Op::Tombstone { node: id }).expect("tombstone");
    }
    fn ready(&self, ns: &str) -> Report {
        self.readiness(ns).expect("readiness")
    }

    // ------------------------------------------------------------ participation

    /// Spec-derived participation (A1 view rule / A3 derivation rule).
    fn derived(&self, n: &NodeSt) -> bool {
        let Some((ns, _)) = n.born else { return true };
        match (self.spec_of(ns), n.status.get()) {
            (Some(sp), Some(st)) => !sp.default_excluded.contains(st),
            _ => true,
        }
    }

    /// Default participation of a node (tombstone is separate: existence).
    fn npart(&self, id: &str) -> bool {
        let Some(n) = self.node(id) else { return false };
        match (self.c.alt, self.c.place) {
            (Alt::A1, Place::Shared) => self.derived(n),
            (Alt::A1, Place::Local) => {
                let ns = n.born.map(|b| b.0).unwrap_or("");
                self.derived(n)
                    && !n
                        .status
                        .get()
                        .is_some_and(|st| self.local.states.get(ns).is_some_and(|s| s.contains(st)))
            }
            (Alt::A2, Place::Shared) => {
                !n.part.get().copied().unwrap_or(false)
                    && !(a2_layered() && self.local.nodes.contains(id))
            }
            (Alt::A2, Place::Local) => !self.local.nodes.contains(id),
            (Alt::A3, Place::Shared) if a3_later_wins() => {
                let ds = self.deriv_stamp(n);
                match &n.ovr.0 {
                    Some((s, Some(x))) if ds.as_ref().is_none_or(|d| s > d) => !x,
                    _ => self.derived(n),
                }
            }
            (Alt::A3, Place::Shared) => match n.ovr.get() {
                Some(Some(x)) => !x,
                _ => self.derived(n),
            },
            (Alt::A3, Place::Local) => match self.local.novr.get(id) {
                Some(x) => !x,
                None => self.derived(n),
            },
        }
    }

    /// A3 later-wins variant: stamp of the latest derivation input (the
    /// node's status register and its namespace's binding register).
    fn deriv_stamp(&self, n: &NodeSt) -> Option<Stamp> {
        let st = n.status.0.as_ref().map(|(s, _)| s.clone());
        let bd = n
            .born
            .and_then(|(ns, _)| self.proj.binds.get(ns))
            .and_then(|l| l.0.as_ref().map(|(s, _)| s.clone()));
        st.max(bd)
    }

    fn epart(&self, id: &str) -> bool {
        let e = self.proj.edges.get(id).cloned().unwrap_or_default();
        match (self.c.alt, self.c.place) {
            (Alt::A1, _) => true,
            (Alt::A2, Place::Shared) => {
                !e.part.get().copied().unwrap_or(false)
                    && !(a2_layered() && self.local.edges.contains(id))
            }
            (Alt::A2, Place::Local) => !self.local.edges.contains(id),
            (Alt::A3, Place::Shared) => !matches!(e.ovr.get(), Some(Some(true))),
            (Alt::A3, Place::Local) => !self.local.eovr.get(id).copied().unwrap_or(false),
        }
    }

    fn hide(&mut self, id: Id) -> Result<Act, String> {
        let name = self.name;
        match (self.c.alt, self.c.place) {
            (Alt::A1, place) => {
                let (Some(k), Some(st), Some(ns)) =
                    (self.kind_spec(id), self.status(id), self.ns_of(id))
                else {
                    return Ok(Act::NotRep(format!(
                        "A1 cannot hide {id}: no AppSpec vocabulary/view in its namespace (unbound/raw)"
                    )));
                };
                let n = self.node(id).cloned().unwrap_or_default();
                if !self.derived(&n) && st != k.hide_state {
                    self.trace.push(format!(
                        "{name} hide({id}) no-op: state {st} already view-excluded"
                    ));
                    return Ok(Act::Done);
                }
                if place == Place::Shared {
                    self.apply(Op::SetStatus {
                        node: id,
                        status: k.hide_state,
                    })?;
                } else {
                    self.local.states.entry(ns).or_default().insert(st);
                    self.trace.push(format!(
                        "{name} LOCAL view-filter +state {ns}:{st} (for {id})"
                    ));
                }
            }
            (Alt::A2, Place::Shared) => self.apply(Op::NodePart {
                node: id,
                excluded: true,
            })?,
            (Alt::A2, Place::Local) => {
                self.local.nodes.insert(id);
                self.trace.push(format!("{name} LOCAL exclude {id}"));
            }
            (Alt::A3, Place::Shared) => self.apply(Op::NodeOverride {
                node: id,
                value: Some(true),
            })?,
            (Alt::A3, Place::Local) => {
                self.local.novr.insert(id, true);
                self.trace
                    .push(format!("{name} LOCAL override {id}=excluded"));
            }
        }
        Ok(Act::Done)
    }

    fn restore(&mut self, id: Id) -> Result<Act, String> {
        let name = self.name;
        match (self.c.alt, self.c.place) {
            (Alt::A1, Place::Shared) => {
                let Some(k) = self.kind_spec(id) else {
                    return Ok(Act::NotRep(format!("A1 cannot restore {id}: no AppSpec")));
                };
                if self.status(id) != Some(k.hide_state) {
                    self.trace
                        .push(format!("{name} restore({id}) no-op: not in hide state"));
                    return Ok(Act::Done);
                }
                self.apply(Op::SetStatus {
                    node: id,
                    status: k.initial,
                })?;
            }
            (Alt::A1, Place::Local) => {
                if let (Some(ns), Some(st)) = (self.ns_of(id), self.status(id)) {
                    if let Some(s) = self.local.states.get_mut(ns) {
                        s.remove(st);
                    }
                    self.trace.push(format!(
                        "{name} LOCAL view-filter -state {ns}:{st} (for {id})"
                    ));
                }
            }
            (Alt::A2, Place::Shared) => self.apply(Op::NodePart {
                node: id,
                excluded: false,
            })?,
            (Alt::A2, Place::Local) => {
                self.local.nodes.remove(id);
                self.trace.push(format!("{name} LOCAL include {id}"));
            }
            (Alt::A3, Place::Shared) => self.apply(Op::NodeOverride {
                node: id,
                value: None,
            })?,
            (Alt::A3, Place::Local) => {
                self.local.novr.remove(id);
                self.trace.push(format!("{name} LOCAL clear override {id}"));
            }
        }
        Ok(Act::Done)
    }

    /// A3 only: explicit include override (pins a derived-excluded node).
    fn pin(&mut self, id: Id) -> Result<(), String> {
        match self.c.place {
            Place::Shared => self.apply(Op::NodeOverride {
                node: id,
                value: Some(false),
            }),
            Place::Local => {
                self.local.novr.insert(id, false);
                self.trace
                    .push(format!("{} LOCAL override {id}=included", self.name));
                Ok(())
            }
        }
    }

    fn hide_edge(&mut self, id: Id) -> Result<Act, String> {
        let name = self.name;
        match (self.c.alt, self.c.place) {
            (Alt::A1, _) => {
                return Ok(Act::NotRep(
                    "A1: edges carry no domain state; only EdgeRemove (presence) exists".into(),
                ));
            }
            (Alt::A2, Place::Shared) => self.apply(Op::EdgePart {
                edge: id,
                excluded: true,
            })?,
            (Alt::A2, Place::Local) => {
                self.local.edges.insert(id);
                self.trace.push(format!("{name} LOCAL exclude edge {id}"));
            }
            (Alt::A3, Place::Shared) => self.apply(Op::EdgeOverride {
                edge: id,
                value: Some(true),
            })?,
            (Alt::A3, Place::Local) => {
                self.local.eovr.insert(id, true);
                self.trace
                    .push(format!("{name} LOCAL override edge {id}=excluded"));
            }
        }
        Ok(Act::Done)
    }

    // ------------------------------------------------------------ readiness

    /// Dependency satisfaction. P-SAT: participation is never consulted
    /// (except under the ORACLE-001 `naive` strawman).
    fn sat(&self, t: &str, src: &MSpec) -> bool {
        let Some(n) = self.node(t) else { return false }; // missing => unsatisfied
        if n.tomb {
            return self.pol.tomb_satisfies;
        }
        if self.pol.naive && !self.npart(t) {
            return true;
        }
        let (ns, kind) = n.born.unwrap();
        let sp = match self.pol.interp {
            Interp::Source => Some(src.clone()),
            Interp::Dest => self.spec_of(ns),
        };
        let Some(rd) = sp.and_then(|s| s.ready) else {
            return false;
        };
        let st = n.status.get().copied().unwrap_or("");
        rd.done.contains(&st) || (rd.gate_kinds.contains(&kind) && n.resolved)
    }

    fn readiness(&self, ns: &str) -> Result<Report, String> {
        let sp = self
            .spec_of(ns)
            .ok_or("invalid_args: unbound namespace has no ready verb")?;
        let rd = sp
            .ready
            .clone()
            .ok_or("invalid_args: app declares no readiness")?;
        let edges = self.live_edges();
        let mut blocked: BTreeMap<Id, Vec<(Id, Role)>> = BTreeMap::new();
        for (_, f, t, role) in &edges {
            match role {
                Role::Dependency if !self.sat(t, &sp) => {
                    blocked.entry(*f).or_default().push((*t, *role))
                }
                Role::Blocker if !self.sat(f, &sp) => {
                    blocked.entry(*t).or_default().push((*f, *role))
                }
                Role::Children => {
                    for (_, cf, ct, cr) in &edges {
                        if *cr == Role::Parent && ct == t && !self.sat(cf, &sp) {
                            blocked.entry(*f).or_default().push((*cf, Role::Children));
                        }
                    }
                }
                _ => {}
            }
        }
        loop {
            let mut changed = false;
            for (_, c, p, r) in &edges {
                if *r == Role::Parent && blocked.contains_key(p) && !self.sat(p, &sp) {
                    let v = blocked.entry(*c).or_default();
                    if !v.contains(&(*p, Role::Parent)) {
                        v.push((*p, Role::Parent));
                        changed = true;
                    }
                }
            }
            if !changed {
                break;
            }
        }
        let adj = self.waits_adj();
        let cycles = adj
            .keys()
            .copied()
            .filter(|n| adj[n].iter().any(|s| Rep::reaches(&adj, s, n)))
            .collect();
        let ready_all: BTreeSet<Id> = self
            .proj
            .nodes
            .iter()
            .filter(|(id, n)| {
                let Some((nns, kind)) = n.born else {
                    return false;
                };
                nns == ns
                    && !n.tomb
                    && !rd.exclude_kinds.contains(&kind)
                    && n.status.get().is_some_and(|s| rd.actionable.contains(s))
                    && !blocked.contains_key(*id)
            })
            .map(|(id, _)| *id)
            .collect();
        let ready_default = ready_all
            .iter()
            .copied()
            .filter(|n| self.npart(n))
            .collect();
        Ok(Report {
            blocked,
            ready_all,
            ready_default,
            cycles,
        })
    }

    // ------------------------------------------------------------ views

    fn default_list(&self, ns: &str) -> BTreeSet<Id> {
        self.proj
            .nodes
            .iter()
            .filter(|(id, n)| n.born.is_some_and(|b| b.0 == ns) && !n.tomb && self.npart(id))
            .map(|(id, _)| *id)
            .collect()
    }

    /// Explicit domain-state query: participation is NOT applied.
    fn status_query(&self, ns: &str, st: &str) -> BTreeSet<Id> {
        self.proj
            .nodes
            .iter()
            .filter(|(_, n)| {
                n.born.is_some_and(|b| b.0 == ns) && !n.tomb && n.status.get() == Some(&st)
            })
            .map(|(id, _)| *id)
            .collect()
    }

    /// Explicit full-id inspection: (status, tombstoned, participates).
    fn inspect(&self, id: &str) -> Option<(Option<Id>, bool, bool)> {
        self.node(id)
            .map(|n| (n.status.get().copied(), n.tomb, self.npart(id)))
    }

    /// Prefix resolution: tombstones never match (A21); participation ignored.
    fn inspect_prefix(&self, p: &str) -> Option<Id> {
        let m: Vec<Id> = self
            .proj
            .nodes
            .iter()
            .filter(|(id, n)| n.born.is_some() && !n.tomb && id.starts_with(p))
            .map(|(id, _)| *id)
            .collect();
        (m.len() == 1).then(|| m[0])
    }

    fn traverse(&self, from: Id, historical: bool) -> BTreeSet<Id> {
        let mut seen = BTreeSet::new();
        let mut stack = vec![from];
        while let Some(x) = stack.pop() {
            for (eid, e) in &self.proj.edges {
                let Some((_, f, t, _)) = e.born else { continue };
                if f != x || seen.contains(t) || t == from {
                    continue;
                }
                let ok = if historical {
                    self.node(t).is_some()
                } else {
                    e.present.get() == Some(&true)
                        && self.epart(eid)
                        && self.node(t).is_some_and(|n| !n.tomb)
                        && self.npart(t)
                };
                if ok {
                    seen.insert(t);
                    stack.push(t);
                }
            }
        }
        seen
    }

    /// Audit: every journaled event touching `id` (node or edge), as
    /// (ns, description). Locators are never dereferenced.
    fn audit(&self, id: &str) -> Vec<(Id, String)> {
        let edge_ends = |e: &str| {
            self.proj
                .edges
                .get(e)
                .and_then(|x| x.born)
                .map(|b| (b.1, b.2))
                .unwrap_or(("", ""))
        };
        self.proj
            .log
            .values()
            .filter(|e| match &e.op {
                Op::Create { node, .. }
                | Op::SetStatus { node, .. }
                | Op::Tombstone { node }
                | Op::Resolve { node }
                | Op::RefAdd { node, .. }
                | Op::NodePart { node, .. }
                | Op::NodeOverride { node, .. } => *node == id,
                Op::EdgeAdd { edge, from, to, .. } => *edge == id || *from == id || *to == id,
                Op::EdgeRemove { edge }
                | Op::EdgePart { edge, .. }
                | Op::EdgeOverride { edge, .. } => {
                    let (f, t) = edge_ends(edge);
                    *edge == id || f == id || t == id
                }
                Op::Bind { .. } => false,
            })
            .map(|e| {
                (
                    e.ns,
                    format!("{}@{} {:?}", e.stamp.replica, e.stamp.lamport, e.op),
                )
            })
            .collect()
    }
}

fn sync(a: &mut Rep, b: &mut Rep) {
    let ea = a.events();
    let eb = b.events();
    a.recv(&eb);
    b.recv(&ea);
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

/// Fold every ordering of `evs` on top of `base`; compare the canonical
/// projection plus `obs` (candidate view). Ok((orderings, observation)) or
/// Err(counterexample).
fn converge(
    base: &Proj,
    evs: &[Ev],
    obs: impl Fn(&Proj) -> String,
) -> Result<(usize, String), String> {
    let mut first: Option<(Vec<Ev>, String, String)> = None;
    let mut n = 0;
    for p in perms(evs) {
        let mut pr = base.clone();
        for e in &p {
            pr.fold(e);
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
    /// Hide with recording. Returns true when the hide took effect.
    fn hide(&mut self, r: &mut Rep, id: Id) -> bool {
        match r.hide(id) {
            Ok(Act::Done) => true,
            Ok(Act::NotRep(why)) => {
                self.na.get_or_insert(why);
                false
            }
            Err(e) => {
                self.fails.push(format!("hide({id}) rejected: {e}"));
                false
            }
        }
    }
    fn restore(&mut self, r: &mut Rep, id: Id) -> bool {
        match r.restore(id) {
            Ok(Act::Done) => true,
            Ok(Act::NotRep(why)) => {
                self.na.get_or_insert(why);
                false
            }
            Err(e) => {
                self.fails.push(format!("restore({id}) rejected: {e}"));
                false
            }
        }
    }
    /// Edge exclusion; A1 has none, so its only approximation (EdgeRemove)
    /// is applied and evaluated instead.
    fn hide_edge(&mut self, r: &mut Rep, id: Id) {
        match r.hide_edge(id) {
            Ok(Act::Done) => {}
            Ok(Act::NotRep(why)) => {
                self.note(format!("{why}; approximated by EdgeRemove({id})"));
                if let Err(e) = r.apply(Op::EdgeRemove { edge: id }) {
                    self.fails
                        .push(format!("approximation EdgeRemove({id}) failed: {e}"));
                }
            }
            Err(e) => self.fails.push(format!("hide_edge({id}) rejected: {e}")),
        }
    }
    fn fin(self, r: &Rep) -> Obs {
        let tail: Vec<&String> = r
            .trace
            .iter()
            .rev()
            .take(18)
            .collect::<Vec<_>>()
            .into_iter()
            .rev()
            .collect();
        let trace = tail
            .iter()
            .map(|s| s.as_str())
            .collect::<Vec<_>>()
            .join(" ; ");
        if !self.fails.is_empty() {
            Obs::Viol(format!("{} || TRACE: {trace}", self.fails.join(" && ")))
        } else if let Some(na) = self.na {
            Obs::Na(na)
        } else {
            Obs::Sat(self.notes.join("; "))
        }
    }
}

fn set_of(v: &[Id]) -> BTreeSet<Id> {
    v.iter().copied().collect()
}

const LOCAL_NO_REPLICATION: &str = "local placement: participation is never journaled or replicated, so no cross-replica participation events exist to order, duplicate or replay";

// ================================================================ scenarios

/// S-LC-001: deferred blocker (X0 calibration against baseline).
fn s001(c: Cand) -> Obs {
    let (mut r, mut k) = (Rep::boot(c, "r1"), Chk::default());
    r.mk("work", "A", "task");
    r.st("A", "deferred");
    r.mk("work", "B", "task");
    r.edge("e1", "B", "A", "blocks");
    let rp = r.ready("work");
    k.req(
        "LC-05",
        rp.blockers("B") == ["A"],
        format!("B blockers {:?}", rp.blockers("B")),
    );
    k.req(
        "LC-04",
        !rp.ready_all.contains("A") && !rp.blocked.contains_key("A"),
        "deferred A neither ready nor blocked",
    );
    r.st("A", "closed");
    k.req(
        "LC-05",
        r.ready("work").ready_all.contains("B"),
        "closing A readies B",
    );
    k.note("model reproduces baseline S-LC-001");
    k.fin(&r)
}

/// S-LC-002: in_progress / blocked-status blockers.
fn s002(c: Cand) -> Obs {
    let (mut r, mut k) = (Rep::boot(c, "r1"), Chk::default());
    for (a, b, st) in [("A1", "B1", "in_progress"), ("A2", "B2", "blocked")] {
        r.mk("work", a, "task");
        r.st(a, st);
        r.mk("work", b, "task");
        r.edge(if a == "A1" { "e1" } else { "e2" }, b, a, "blocks");
    }
    let rp = r.ready("work");
    k.req(
        "LC-04",
        rp.blockers("B1") == ["A1"] && rp.blockers("B2") == ["A2"],
        "dependents blocked",
    );
    k.req(
        "LC-04",
        !rp.ready_all.contains("A1") && !rp.ready_all.contains("A2"),
        "blockers not candidates",
    );
    k.fin(&r)
}

/// S-LC-003: tombstoning an unfinished blocker releases (current LC-25);
/// hide != tombstone.
fn s003(c: Cand) -> Obs {
    let (mut r, mut k) = (Rep::boot(c, "r1"), Chk::default());
    for (a, b, e) in [("A", "B", "e1"), ("Ad", "Bd", "e2"), ("H", "C", "e3")] {
        r.mk("work", a, "task");
        r.mk("work", b, "task");
        r.edge(e, b, a, "blocks");
    }
    r.st("Ad", "deferred");
    r.tomb("A");
    r.tomb("Ad");
    k.hide(&mut r, "H");
    let rp = r.ready("work");
    k.req(
        "LC-25",
        rp.ready_all.contains("B") && rp.ready_all.contains("Bd"),
        "tombstone satisfies (current semantics)",
    );
    k.req(
        "LC-16",
        rp.blockers("C") == ["H"],
        "hidden H must keep blocking C (hide != tombstone)",
    );
    let mut alt = r.clone();
    alt.pol.tomb_satisfies = false;
    let rp2 = alt.ready("work");
    k.req(
        "LC-25",
        rp2.blockers("B") == ["A"],
        "with tomb_satisfies=false B stays blocked",
    );
    k.note(
        "LC-25 is orthogonal to A1/A2/A3: both tombstone policies evaluated; hide never releases",
    );
    k.fin(&r)
}

/// S-LC-004: missing target (never created / pre-create replay), with
/// permutations of [create T, hide T, edge W->T].
fn s004(c: Cand) -> Obs {
    let (mut r0, mut k) = (Rep::boot(c, "r0"), Chk::default());
    r0.mk("work", "W", "task");
    let base_l = r0.lamport;
    let base = r0.proj.clone();
    r0.mk("work", "T", "task");
    r0.edge("e1", "W", "T", "blocks");
    k.hide(&mut r0, "T");
    let evs = r0.events_since(base_l);
    let edge_ev = evs
        .iter()
        .find(|e| matches!(e.op, Op::EdgeAdd { .. }))
        .cloned()
        .expect("edge event");
    let mut pm = base.clone();
    pm.fold(&edge_ev);
    let o = r0.with_proj(pm);
    k.req(
        "LC-05",
        o.ready("work").blockers("W") == ["T"],
        "edge to a missing target leaves W blocked",
    );
    k.req(
        "LC-05",
        o.inspect("T").is_none(),
        "missing target is not inspectable",
    );
    match converge(&base, &evs, |p| {
        let o = r0.with_proj(p.clone());
        format!("{:?}|{}", o.ready("work").blockers("W"), o.npart("T"))
    }) {
        Ok((n, out)) => {
            k.req(
                "LC-13",
                out == "[\"T\"]|false",
                format!("final observation {out}"),
            );
            k.note(format!(
                "{n} orderings of {} events converge to W blocked by hidden T",
                evs.len()
            ));
        }
        Err(e) => k.req("LC-18", false, e),
    }
    k.fin(&r0)
}

/// S-LC-005 core: excluded unfinished dependency still blocks.
fn s005_with(c: Cand, pol: Policy, issue_version: u32) -> Obs {
    let (mut r, mut k) = (Rep::boot(c, "r1"), Chk::default());
    r.pol = pol;
    if issue_version != spec_cfg().0 {
        r.apply_in(
            "work",
            Op::Bind {
                app: "issue",
                version: issue_version,
            },
        )
        .expect("rebind");
    }
    r.mk("work", "O", "task"); // bystander, measures collateral hiding
    let mut collateral = 0;
    for (a, b, e, st) in [
        ("Ao", "Bo", "e1", "open"),
        ("Ai", "Bi", "e2", "in_progress"),
        ("Ad", "Bd", "e3", "deferred"),
    ] {
        r.mk("work", a, "task");
        r.st(a, st);
        r.mk("work", b, "task");
        r.edge(e, b, a, "blocks");
        let before = r.default_list("work");
        if !k.hide(&mut r, a) {
            continue;
        }
        let after = r.default_list("work");
        collateral += before.difference(&after).filter(|x| **x != a).count();
        let rp = r.ready("work");
        k.req(
            "LC-13",
            rp.blockers(b) == [a],
            format!("hide({a}:{st}) released {b}: blockers {:?}", rp.blockers(b)),
        );
        k.req(
            "LC-24",
            !rp.ready_default.contains(a) && !r.npart(a),
            format!("{a} still in default view"),
        );
        if st == "open" {
            k.note(format!(
                "LC-23 candidacy of hidden open {a}: ready_all={} ready_default=false",
                rp.ready_all.contains(a)
            ));
        }
    }
    k.note(format!("collateral nodes hidden by 3 hides: {collateral}"));
    k.fin(&r)
}

fn s005(c: Cand) -> Obs {
    s005_with(c, POLICY, spec_cfg().0)
}

/// S-LC-006: excluded unfinished child under waits-for (children role).
fn s006(c: Cand) -> Obs {
    let (mut r, mut k) = (Rep::boot(c, "r1"), Chk::default());
    r.mk("work", "W", "task");
    r.mk("work", "P", "epic");
    r.mk("work", "C1", "task");
    r.st("C1", "in_progress");
    r.mk("work", "C2", "task");
    r.st("C2", "closed");
    r.edge("e0", "W", "P", "waits-for");
    r.edge("e1", "C1", "P", "parent-child");
    r.edge("e2", "C2", "P", "parent-child");
    k.hide(&mut r, "C1");
    let rp = r.ready("work");
    k.req(
        "LC-13",
        rp.blockers("W") == ["C1"],
        format!("W blockers {:?}", rp.blockers("W")),
    );
    k.req(
        "LC-13",
        rp.blocked["W"].iter().all(|(_, ro)| *ro == Role::Children),
        "role is children",
    );
    k.fin(&r)
}

/// S-LC-007: excluded blocked parent epic still propagates to the child.
fn s007(c: Cand) -> Obs {
    let (mut r, mut k) = (Rep::boot(c, "r1"), Chk::default());
    r.mk("work", "P", "epic");
    r.mk("work", "A", "task");
    r.mk("work", "C", "task");
    r.edge("e1", "P", "A", "blocks");
    r.edge("e2", "C", "P", "parent-child");
    k.hide(&mut r, "P");
    let rp = r.ready("work");
    k.req(
        "LC-13",
        rp.blocked
            .get("C")
            .is_some_and(|v| v.contains(&("P", Role::Parent))),
        "hidden blocked parent P must still block child C",
    );
    k.hide(&mut r, "A");
    let rp = r.ready("work");
    k.req(
        "LC-13",
        rp.blockers("P") == ["A"] && rp.blocked.contains_key("C"),
        "hiding A too keeps P and C blocked",
    );
    k.fin(&r)
}

/// S-LC-008: excluded open evidence keeps the claim pending; cites inert.
fn s008(c: Cand) -> Obs {
    let (mut r, mut k) = (Rep::boot(c, "r1"), Chk::default());
    r.mk("prov", "E", "evidence");
    r.mk("prov", "K", "claim");
    r.mk("prov", "S", "source");
    r.edge("e1", "E", "K", "supports");
    r.edge("e2", "K", "S", "cites");
    k.hide(&mut r, "E");
    k.hide(&mut r, "S");
    let rp = r.ready("prov");
    k.req(
        "LC-13",
        rp.blockers("K") == ["E"],
        format!("K blockers {:?}", rp.blockers("K")),
    );
    k.req(
        "LC-04",
        !rp.ready_all.contains("K") && !rp.ready_all.contains("E") && !rp.ready_all.contains("S"),
        "evidence/source never candidates; K pending",
    );
    k.fin(&r)
}

/// S-LC-009: excluded unresolved gate still blocks; exclusion is not a predicate.
fn s009(c: Cand) -> Obs {
    let (mut r, mut k) = (Rep::boot(c, "r1"), Chk::default());
    for (g, t, e) in [("G", "T", "e1"), ("G2", "T2", "e2")] {
        r.mk("work", g, "gate");
        r.mk("work", t, "task");
        r.edge(e, t, g, "blocks");
    }
    k.hide(&mut r, "G");
    let rp = r.ready("work");
    k.req(
        "LC-13",
        rp.blockers("T") == ["G"],
        "hidden unresolved gate must block T",
    );
    k.req(
        "LC-34",
        r.node("G").is_some_and(|n| !n.resolved),
        "exclusion did not resolve the gate",
    );
    if r.apply(Op::Resolve { node: "G" }).is_err() {
        k.req("LC-34", false, "GateResolve rejected on an excluded gate");
    }
    k.req(
        "LC-34",
        r.ready("work").ready_all.contains("T"),
        "GateResolve satisfies even while excluded",
    );
    r.tomb("G2");
    k.note(format!(
        "tombstoned unresolved gate G2 satisfies T2 under current LC-25: {}",
        r.ready("work").ready_all.contains("T2")
    ));
    k.fin(&r)
}

/// S-LC-010: excluded or tombstoned CLOSED blocker remains satisfied.
fn s010(c: Cand) -> Obs {
    let (mut r, mut k) = (Rep::boot(c, "r1"), Chk::default());
    for (a, b, e) in [("A", "B", "e1"), ("A2", "B2", "e2")] {
        r.mk("work", a, "task");
        r.st(a, "closed");
        r.mk("work", b, "task");
        r.edge(e, b, a, "blocks");
    }
    k.hide(&mut r, "A");
    r.tomb("A2");
    let rp = r.ready("work");
    k.req(
        "LC-13",
        rp.ready_all.contains("B"),
        format!(
            "hiding closed A re-blocked B (A status now {:?}; blockers {:?})",
            r.status("A"),
            rp.blockers("B")
        ),
    );
    k.req(
        "LC-13",
        rp.ready_all.contains("B2"),
        "tombstoned closed blocker satisfied",
    );
    k.fin(&r)
}

/// S-LC-011: explicit full-id inspection of excluded and tombstoned nodes.
fn s011(c: Cand) -> Obs {
    let (mut r, mut k) = (Rep::boot(c, "r1"), Chk::default());
    r.mk("work", "excl-1", "task");
    r.st("excl-1", "in_progress");
    r.mk("work", "tomb-1", "task");
    r.mk("work", "live-1", "task");
    r.tomb("tomb-1");
    k.hide(&mut r, "excl-1");
    k.req(
        "LC-14",
        r.inspect("excl-1").is_some_and(|i| !i.2),
        "excluded node resolvable by full id",
    );
    k.req(
        "LC-08",
        r.inspect("tomb-1").is_some_and(|i| i.1),
        "tombstoned node resolvable by full id",
    );
    k.req(
        "LC-08",
        r.inspect_prefix("tomb").is_none(),
        "prefix ignores tombstones",
    );
    k.req(
        "LC-14",
        r.inspect_prefix("excl") == Some("excl-1") && r.inspect_prefix("live") == Some("live-1"),
        "prefix resolves live and excluded",
    );
    k.note(format!(
        "inspection of excluded node shows status {:?}",
        r.status("excl-1")
    ));
    k.fin(&r)
}

/// S-LC-012: default list vs guidance recall; hiding is not retirement.
fn s012(c: Cand) -> Obs {
    let (mut r, mut k) = (Rep::boot(c, "r1"), Chk::default());
    for id in ["r1", "r2", "r3", "r4", "r5"] {
        r.mk("rules", id, "rule");
    }
    r.st("r1", "superseded");
    r.st("r3", "retired");
    r.tomb("r4");
    k.hide(&mut r, "r5");
    let dl = r.default_list("rules");
    let recall: BTreeSet<Id> = r
        .status_query("rules", "active")
        .intersection(&dl)
        .copied()
        .collect();
    k.req(
        "LC-24",
        !dl.contains("r4") && !dl.contains("r5"),
        format!("default list {dl:?}"),
    );
    k.req(
        "LC-24",
        dl.contains("r2"),
        format!("unhidden active r2 vanished from default list {dl:?} (collateral)"),
    );
    k.req(
        "LC-15",
        r.status_query("rules", "active").contains("r5"),
        format!(
            "hiding r5 changed its domain state to {:?} (hide conflated with retirement)",
            r.status("r5")
        ),
    );
    k.req(
        "LC-15",
        recall == set_of(&["r2"]),
        format!("recall {recall:?}"),
    );
    k.req(
        "LC-14",
        r.inspect("r3").is_some() && r.inspect("r5").is_some(),
        "retired/excluded inspectable",
    );
    k.note(format!("default list {dl:?}"));
    k.fin(&r)
}

/// S-LC-013: historical traversal over supersedes lineage with X1/X2/X4/X5.
fn s013(c: Cand) -> Obs {
    let (mut r, mut k) = (Rep::boot(c, "r1"), Chk::default());
    for id in ["new", "old", "oldest"] {
        r.mk("rules", id, "rule");
    }
    r.st("old", "superseded");
    r.st("oldest", "retired");
    r.edge("e1", "new", "old", "supersedes");
    r.edge("e2", "old", "oldest", "supersedes");
    r.tomb("oldest");
    k.hide(&mut r, "old");
    k.hide_edge(&mut r, "e1");
    r.apply(Op::EdgeRemove { edge: "e2" }).expect("remove e2");
    let hist = r.traverse("new", true);
    let norm = r.traverse("new", false);
    k.req(
        "LC-14",
        hist.contains("old") && hist.contains("oldest"),
        format!("history from new {hist:?}"),
    );
    k.req(
        "LC-24",
        !norm.contains("old"),
        format!("normal traversal from new {norm:?}"),
    );
    k.req(
        "LC-15",
        r.status("old") == Some("superseded"),
        format!(
            "hidden superseded rule now {:?} (supersession lost)",
            r.status("old")
        ),
    );
    k.req(
        "LC-08",
        r.inspect("oldest").is_some_and(|i| i.1),
        "tombstoned ancestor inspectable",
    );
    k.fin(&r)
}

/// S-LC-014: removed edge leaves normal traversal, stays historical.
fn s014(c: Cand) -> Obs {
    let (mut r, mut k) = (Rep::boot(c, "r1"), Chk::default());
    r.mk("work", "A", "task");
    r.mk("work", "B", "task");
    r.edge("e1", "B", "A", "blocks");
    r.apply(Op::EdgeRemove { edge: "e1" }).expect("remove");
    k.req(
        "LC-09",
        r.ready("work").ready_all.contains("B"),
        "removed edge stops blocking",
    );
    k.req(
        "LC-09",
        !r.traverse("B", false).contains("A") && r.traverse("B", true).contains("A"),
        "normal vs historical traversal",
    );
    k.req("LC-35", r.audit("e1").len() == 2, "audit keeps add+remove");
    k.fin(&r)
}

/// S-LC-015: edge excluded independently (R1 / R2 / R5).
fn s015(c: Cand) -> Obs {
    let (mut r, mut k) = (Rep::boot(c, "r1"), Chk::default());
    r.mk("work", "W", "task");
    r.mk("work", "T", "task");
    r.edge("e1", "W", "T", "blocks");
    r.mk("prov", "E", "evidence");
    r.mk("prov", "K", "claim");
    r.edge("e2", "E", "K", "supports");
    r.mk("rules", "new", "rule");
    r.mk("rules", "old", "rule");
    r.st("old", "superseded");
    r.edge("e3", "new", "old", "supersedes");
    for e in ["e1", "e2", "e3"] {
        k.hide_edge(&mut r, e);
    }
    k.req(
        "LC-13",
        r.ready("work").blockers("W") == ["T"],
        format!(
            "excluding blocking edge e1 released W: blockers {:?}",
            r.ready("work").blockers("W")
        ),
    );
    k.req(
        "LC-13",
        r.ready("prov").blockers("K") == ["E"],
        "excluding blocker edge e2 released K",
    );
    k.req(
        "LC-32",
        !r.traverse("new", false).contains("old"),
        "excluded edge leaves normal traversal",
    );
    k.req(
        "LC-14",
        r.traverse("new", true).contains("old"),
        "excluded edge stays historically followable",
    );
    k.fin(&r)
}

/// S-LC-016: normal node with edges into excluded nodes.
fn s016(c: Cand) -> Obs {
    let (mut r, mut k) = (Rep::boot(c, "r1"), Chk::default());
    for id in ["N", "X", "Y"] {
        r.mk("work", id, "task");
    }
    r.edge("e1", "N", "X", "blocks");
    r.edge("e2", "N", "Y", "related");
    k.hide(&mut r, "X");
    k.hide(&mut r, "Y");
    let norm = r.traverse("N", false);
    let rp = r.ready("work");
    k.req(
        "LC-23",
        !norm.contains("X") && !norm.contains("Y"),
        format!("normal traversal {norm:?}"),
    );
    k.req(
        "LC-13",
        rp.blockers("N") == ["X"] && !r.npart("X"),
        "explain lists hidden X as blocker, flagged excluded",
    );
    k.req(
        "LC-24",
        r.default_list("work").contains("N"),
        format!(
            "N itself vanished from the default list (collateral): {:?}",
            r.default_list("work")
        ),
    );
    k.req(
        "LC-14",
        r.traverse("N", true).is_superset(&set_of(&["X", "Y"])),
        "history reaches X and Y",
    );
    k.fin(&r)
}

/// S-LC-018: closed-but-blocked explanation, also when hidden.
fn s018(c: Cand) -> Obs {
    let (mut r, mut k) = (Rep::boot(c, "r1"), Chk::default());
    r.mk("work", "A", "task");
    r.mk("work", "B", "task");
    r.st("B", "closed");
    r.edge("e1", "B", "A", "blocks");
    let rp = r.ready("work");
    k.req(
        "LC-06",
        rp.blockers("B") == ["A"] && !rp.ready_all.contains("B"),
        "closed B reported blocked",
    );
    k.hide(&mut r, "B");
    let rp = r.ready("work");
    k.req(
        "LC-26",
        rp.blockers("B") == ["A"],
        "hidden closed B still explained as blocked",
    );
    k.req(
        "LC-24",
        !r.default_list("work").contains("B"),
        "hidden B out of default list",
    );
    k.fin(&r)
}

/// S-LC-019 (model part): domain state queries are independent of participation.
fn s019(c: Cand) -> Obs {
    let (mut r, mut k) = (Rep::boot(c, "r1"), Chk::default());
    r.mk("work", "D", "task");
    r.st("D", "closed");
    k.hide(&mut r, "D");
    k.req(
        "LC-16",
        r.status_query("work", "closed").contains("D"),
        format!(
            "hidden closed D is no longer closed: status {:?}",
            r.status("D")
        ),
    );
    k.req(
        "LC-16",
        r.status("D") == Some("closed"),
        "domain status unchanged by hide",
    );
    k.fin(&r)
}

/// S-LC-023: accepted and retracted claims satisfy; hiding keeps that and
/// keeps the assessment distinct.
fn s023(c: Cand) -> Obs {
    let (mut r, mut k) = (Rep::boot(c, "r1"), Chk::default());
    for id in ["K1", "K2", "K3", "D1", "D2", "D3"] {
        r.mk("prov", id, "claim");
    }
    r.st("K1", "accepted");
    r.st("K2", "retracted");
    r.st("K3", "accepted");
    r.edge("e1", "D1", "K1", "derived-from");
    r.edge("e2", "D2", "K2", "derived-from");
    r.edge("e3", "K3", "D3", "supports");
    let before = r.ready("prov").ready_all;
    k.req(
        "LC-15",
        before.is_superset(&set_of(&["D1", "D2", "D3"])),
        "baseline: accepted and retracted satisfy",
    );
    for id in ["K1", "K2", "K3"] {
        k.hide(&mut r, id);
    }
    let rp = r.ready("prov");
    k.req(
        "LC-13",
        rp.ready_all.is_superset(&set_of(&["D1", "D2", "D3"])),
        format!(
            "hiding done claims re-blocked dependents: D1 {:?} D3 {:?}",
            rp.blockers("D1"),
            rp.blockers("D3")
        ),
    );
    k.req(
        "LC-15",
        r.status("K1") == Some("accepted") && r.status("K2") == Some("retracted"),
        format!(
            "assessments changed: K1 {:?} K2 {:?}",
            r.status("K1"),
            r.status("K2")
        ),
    );
    k.fin(&r)
}

/// S-LC-025: mixed-app satisfaction under source vs destination spec.
fn s025(c: Cand) -> Obs {
    let (mut r, mut k) = (Rep::boot(c, "r1"), Chk::default());
    r.mk("work", "T", "task");
    r.mk("prov", "K", "claim");
    r.st("K", "accepted");
    r.edge("e1", "T", "K", "blocks");
    let view = |r: &Rep, i: Interp| {
        let mut o = r.clone();
        o.pol.interp = i;
        o.ready("work").ready_all.contains("T")
    };
    let (s0, d0) = (view(&r, Interp::Source), view(&r, Interp::Dest));
    k.req(
        "LC-10",
        !s0 && d0,
        format!("before hide: source-spec ready={s0} dest-spec ready={d0}"),
    );
    k.hide(&mut r, "K");
    let (s1, d1) = (view(&r, Interp::Source), view(&r, Interp::Dest));
    k.req(
        "LC-13",
        s1 == s0 && d1 == d0,
        format!("hiding K changed mixed-app satisfaction: source {s0}->{s1}, dest {d0}->{d1}"),
    );
    k.note("LC-28: source-spec leaves T blocked by an accepted claim; dest-spec satisfies it");
    k.fin(&r)
}

/// S-LC-026: tenant view of a cross-ns edge: target missing, no leak.
fn s026(c: Cand) -> Obs {
    let (mut r, mut k) = (Rep::boot(c, "r1"), Chk::default());
    r.mk("work", "T", "task");
    r.mk("prov", "K", "claim");
    r.edge("e1", "T", "K", "blocks");
    k.hide(&mut r, "K");
    let t = r.tenant(&["work"]);
    k.req(
        "LC-20",
        t.ready("work").blockers("T") == ["K"],
        "foreign target missing => T blocked",
    );
    k.req(
        "LC-20",
        t.inspect("K").is_none() && !t.proj.nodes.contains_key("K"),
        "no foreign node state (incl. participation) in tenant view",
    );
    k.req(
        "LC-20",
        t.proj.log.values().all(|e| e.ns == "work"),
        "tenant log holds only work events",
    );
    k.fin(&r)
}

/// S-LC-027: tenant inspection / history / audit never reach other tenants.
fn s027(c: Cand) -> Obs {
    let (mut r, mut k) = (Rep::boot(c, "r1"), Chk::default());
    r.mk("work", "T", "task");
    r.mk("prov", "K", "claim");
    r.mk("rules", "R", "rule");
    r.edge("e1", "T", "K", "blocks");
    r.edge("e2", "R", "K", "supersedes");
    r.edge("e3", "R", "K", "elaborates");
    k.hide(&mut r, "T");
    k.hide(&mut r, "K");
    k.req(
        "LC-21",
        r.traverse("R", true).contains("K"),
        "unrestricted history follows cross-ns lineage",
    );
    let p = r.tenant(&["prov"]);
    k.req(
        "LC-20",
        p.inspect("T").is_none() && p.inspect("R").is_none(),
        "foreign nodes not inspectable",
    );
    k.req(
        "LC-20",
        p.proj.edges.is_empty(),
        "no foreign incoming edges visible in prov tenant",
    );
    k.req(
        "LC-35",
        p.audit("K").iter().all(|(ns, _)| *ns == "prov"),
        "audit limited to prov",
    );
    let w = r.tenant(&["work"]);
    k.req(
        "LC-20",
        w.traverse("T", true).is_empty(),
        "history from T stops at missing foreign K",
    );
    k.note("R5/R6 cross-tenant covered at model level (baseline measured R1 only)");
    k.fin(&r)
}

/// S-LC-028: unbound/raw namespace.
fn s028(c: Cand) -> Obs {
    let (mut r, mut k) = (Rep::boot(c, "r1"), Chk::default());
    r.mk("raw", "n1", "note");
    r.mk("raw", "n2", "note");
    r.mk("work", "T", "task");
    r.edge("e1", "T", "n1", "blocks");
    k.req(
        "LC-30",
        r.readiness("raw").is_err(),
        "no ready verb on unbound ns",
    );
    k.req(
        "LC-30",
        r.default_list("raw") == set_of(&["n1", "n2"]),
        "default list shows all raw nodes",
    );
    k.req(
        "LC-28",
        r.ready("work").blockers("T") == ["n1"],
        "raw target without done status is unsatisfied",
    );
    if k.hide(&mut r, "n1") {
        k.req(
            "LC-30",
            r.default_list("raw") == set_of(&["n2"]),
            "raw hide excludes n1 only",
        );
        k.req(
            "LC-13",
            r.ready("work").blockers("T") == ["n1"],
            "hidden raw target still blocks",
        );
        k.req(
            "LC-14",
            r.inspect("n1").is_some() && r.traverse("T", true).contains("n1"),
            "raw hidden node inspectable/followable",
        );
    }
    k.fin(&r)
}

/// S-LC-029: triggers. Local Close fires; hide/restore fire nothing;
/// sync + fold fires nothing.
fn s029(c: Cand) -> Obs {
    let (mut r, mut k) = (Rep::boot(c, "r1"), Chk::default());
    r.mk("work", "A", "task");
    r.st("A", "closed");
    k.req(
        "LC-12",
        r.triggers.iter().filter(|t| *t == "close:A").count() == 1,
        "local close fires once",
    );
    r.mk("work", "B", "task");
    r.mk("work", "C", "task");
    r.st("C", "closed");
    let before = r.triggers.len();
    for id in ["B", "C"] {
        k.hide(&mut r, id);
        k.restore(&mut r, id);
    }
    let fired: Vec<String> = r.triggers[before..].to_vec();
    k.req(
        "LC-12",
        fired.is_empty(),
        format!("hide/restore fired workflow triggers {fired:?}"),
    );
    let mut r2 = Rep::new(c, "r2");
    r2.recv(&r.events());
    k.req("LC-19", r2.triggers.is_empty(), "sync + fold fires nothing");
    k.fin(&r)
}

/// S-LC-030: cold rebuild equals live; refs inert; local config untouched.
fn s030(c: Cand) -> Obs {
    let (mut r, mut k) = (Rep::boot(c, "r1"), Chk::default());
    for id in ["A", "B", "C", "D", "X"] {
        r.mk("work", id, "task");
    }
    r.st("A", "closed");
    r.tomb("B");
    r.edge("e1", "C", "D", "blocks");
    r.apply(Op::EdgeRemove { edge: "e1" }).expect("rm");
    k.hide(&mut r, "X");
    r.apply(Op::RefAdd {
        node: "A",
        locator: "file:///nonexistent/pim-probe-model",
    })
    .expect("ref");
    let local_before = r.local.clone();
    let rebuilt = Proj::rebuild(r.proj.log.values());
    k.req(
        "LC-19",
        rebuilt.canon() == r.proj.canon(),
        "cold rebuild equals live projection",
    );
    let o = r.with_proj(rebuilt);
    k.req(
        "LC-19",
        o.default_list("work") == r.default_list("work"),
        "default view equal after rebuild",
    );
    k.req(
        "LC-22",
        o.local == local_before,
        "rebuild never touches local view config",
    );
    let mut r2 = Rep::new(c, "r2");
    r2.recv(&r.events());
    k.req(
        "LC-19",
        r2.proj.canon() == r.proj.canon() && r2.triggers.is_empty(),
        "fresh replica fold equal, no triggers",
    );
    k.req(
        "LC-19",
        r2.node("A")
            .is_some_and(|n| n.refs.contains("file:///nonexistent/pim-probe-model")),
        "locator stored inert (model has no resolver)",
    );
    k.fin(&r)
}

/// S-LC-031: concurrent exclude vs restore at equal lamport; replica tiebreak;
/// plus sequential lossless restore (LC-17).
fn s031(c: Cand) -> Obs {
    if !c.shared() {
        return Obs::Na(LOCAL_NO_REPLICATION.into());
    }
    let (mut r1, mut k) = (Rep::boot(c, "r1"), Chk::default());
    r1.mk("work", "A", "task");
    r1.st("A", "in_progress");
    k.hide(&mut r1, "A");
    let mut r2 = Rep::new(c, "r2");
    sync(&mut r1, &mut r2);
    let base = r1.proj.clone();
    let m = r1.lamport;
    let mut total = 0;
    // variant 1: r1 restores, r2 re-asserts exclusion; variant 2 swapped.
    for (restorer_is_r1, expect_part) in [(true, false), (false, true)] {
        let (mut a, mut b) = (r1.clone(), r2.clone());
        if restorer_is_r1 {
            k.restore(&mut a, "A");
            k.hide(&mut b, "A");
        } else {
            k.hide(&mut a, "A");
            k.restore(&mut b, "A");
        }
        let mut evs = a.events_since(m);
        evs.extend(b.events_since(m));
        k.req(
            "LC-18",
            evs.len() == 2 && evs[0].stamp.lamport == evs[1].stamp.lamport,
            "two equal-lamport events",
        );
        match converge(&base, &evs, |p| {
            let o = r1.with_proj(p.clone());
            format!("{}|{:?}", o.npart("A"), o.status("A"))
        }) {
            Ok((n, out)) => {
                total += n;
                let want = format!("{expect_part}|Some(\"in_progress\")");
                k.req(
                    "LC-17",
                    out == want,
                    format!("tiebreak (r2 wins) gave {out}, want {want}"),
                );
            }
            Err(e) => k.req("LC-18", false, e),
        }
    }
    let mut s = r1.clone();
    k.restore(&mut s, "A");
    k.req(
        "LC-17",
        s.npart("A") && s.status("A") == Some("in_progress"),
        format!(
            "sequential hide->restore lost domain state: {:?}",
            s.status("A")
        ),
    );
    k.note(format!(
        "{total} orderings; replica r2 wins equal-lamport ties"
    ));
    k.fin(&r1)
}

fn hide_op(r: &Rep, id: Id) -> Op {
    match r.c.alt {
        Alt::A1 => Op::SetStatus {
            node: id,
            status: r.kind_spec(id).unwrap().hide_state,
        },
        Alt::A2 => Op::NodePart {
            node: id,
            excluded: true,
        },
        Alt::A3 => Op::NodeOverride {
            node: id,
            value: Some(true),
        },
    }
}

fn restore_op(r: &Rep, id: Id) -> Op {
    match r.c.alt {
        Alt::A1 => Op::SetStatus {
            node: id,
            status: r.kind_spec(id).unwrap().initial,
        },
        Alt::A2 => Op::NodePart {
            node: id,
            excluded: false,
        },
        Alt::A3 => Op::NodeOverride {
            node: id,
            value: None,
        },
    }
}

/// S-LC-032: duplicated, stale and equal-clock participation events, all
/// 720 orderings of 6 events.
fn s032(c: Cand) -> Obs {
    if !c.shared() {
        return Obs::Na(LOCAL_NO_REPLICATION.into());
    }
    let (mut r, mut k) = (Rep::boot(c, "r1"), Chk::default());
    r.mk("work", "A", "task");
    r.st("A", "in_progress");
    let b = r.lamport;
    let (h, rs) = (hide_op(&r, "A"), restore_op(&r, "A"));
    let close = Op::SetStatus {
        node: "A",
        status: "closed",
    };
    let evs = vec![
        ev(b + 1, "r1", "work", h.clone()),
        ev(b + 1, "r1", "work", h.clone()), // duplicate
        ev(b + 1, "r3", "work", close),     // concurrent close
        ev(b + 2, "r3", "work", h.clone()), // stale relative to the restore
        ev(b + 3, "r2", "work", rs),        // winner of the equal-clock tie
        ev(b + 3, "r1", "work", h),         // equal clock, loses to r2
    ];
    match converge(&r.proj, &evs, |p| {
        let o = r.with_proj(p.clone());
        format!("{}|{:?}", o.npart("A"), o.status("A"))
    }) {
        Ok((n, out)) => {
            k.req("LC-18", out.starts_with("true|"), format!("final {out}"));
            k.note(format!(
                "{n} orderings converge; final participates|status = {out}"
            ));
        }
        Err(e) => k.req("LC-18", false, e),
    }
    k.fin(&r)
}

/// S-LC-033: concurrent exclude and Close: independent outcomes.
fn s033(c: Cand) -> Obs {
    let (mut r1, mut k) = (Rep::boot(c, "r1"), Chk::default());
    r1.mk("work", "A", "task");
    r1.st("A", "in_progress");
    let mut r2 = Rep::new(c, "r2");
    sync(&mut r1, &mut r2);
    let base = r1.proj.clone();
    let m = r1.lamport;
    for hider_is_r1 in [true, false] {
        let (mut a, mut b) = (r1.clone(), r2.clone());
        let (hider, closer) = if hider_is_r1 {
            (&mut a, &mut b)
        } else {
            (&mut b, &mut a)
        };
        k.hide(hider, "A");
        closer.st("A", "closed");
        let mut evs = a.events_since(m);
        evs.extend(b.events_since(m));
        let obs_rep = if hider_is_r1 { a.clone() } else { b.clone() };
        match converge(&base, &evs, |p| {
            let o = obs_rep.with_proj(p.clone());
            format!("{:?}|{}", o.status("A"), o.npart("A"))
        }) {
            Ok((n, out)) => {
                k.req("LC-16", out == "Some(\"closed\")|false", format!("hider={} -> status|participates = {out} over {n} orderings (want closed AND excluded)", if hider_is_r1 { "r1" } else { "r2" }));
            }
            Err(e) => k.req("LC-18", false, e),
        }
    }
    k.fin(&r1)
}

/// S-LC-034: concurrent tombstone and restore.
fn s034(c: Cand) -> Obs {
    let (mut r1, mut k) = (Rep::boot(c, "r1"), Chk::default());
    r1.mk("work", "A", "task");
    let mut r2 = Rep::new(c, "r2");
    sync(&mut r1, &mut r2);
    k.hide(&mut r2, "A");
    sync(&mut r1, &mut r2);
    let base = r1.proj.clone();
    let (m1, m2) = (r1.lamport, r2.lamport);
    r1.tomb("A");
    k.restore(&mut r2, "A");
    let mut evs = r1.events_since(m1);
    evs.extend(r2.events_since(m2));
    match converge(&base, &evs, |p| {
        let o = r2.with_proj(p.clone());
        format!(
            "{}|{}|{}",
            o.inspect("A").is_some_and(|i| i.1),
            o.default_list("work").contains("A"),
            o.inspect("A").is_some()
        )
    }) {
        Ok((n, out)) => {
            k.req(
                "LC-07",
                out == "true|false|true",
                format!("tombstoned|in-default|inspectable = {out}"),
            );
            k.note(format!("{n} orderings; restore never undeletes"));
        }
        Err(e) => k.req("LC-18", false, e),
    }
    k.fin(&r2)
}

/// S-LC-036: AppSpec version change (guidance v1 -> v2) concurrent with a hide.
fn s036(c: Cand) -> Obs {
    if spec_cfg().1 == 2 {
        // Configuration-inapplicable: the scenario IS the v1 -> v2 change.
        return Obs::Na(
            "spec configuration binds guidance v2 at boot: there is no v1->v2 version change left to test (configuration-inapplicable)".into(),
        );
    }
    let (mut r1, mut k) = (Rep::boot(c, "r1"), Chk::default());
    for id in ["g1", "g2", "g3", "g4"] {
        r1.mk("rules", id, "rule");
    }
    r1.st("g1", "superseded");
    r1.st("g3", "superseded");
    k.hide(&mut r1, "g4");
    if c.alt == Alt::A3 {
        r1.pin("g3").expect("pin");
    }
    let mut r2 = Rep::new(c, "r2");
    sync(&mut r1, &mut r2);
    let before = r1.default_list("rules");
    let base = r1.proj.clone();
    let (m1, m2) = (r1.lamport, r2.lamport);
    k.hide(&mut r1, "g2");
    r2.apply_in(
        "rules",
        Op::Bind {
            app: "guidance",
            version: 2,
        },
    )
    .expect("rebind");
    let mut evs = r1.events_since(m1);
    evs.extend(r2.events_since(m2));
    let out = converge(&base, &evs, |p| {
        format!("{:?}", r1.with_proj(p.clone()).default_list("rules"))
    });
    let mut all = base.clone();
    for e in &evs {
        all.fold(e);
    }
    let after_rep = r1.with_proj(all);
    let after = after_rep.default_list("rules");
    match out {
        Ok((n, _)) => k.note(format!("{n} orderings of [hide, Bind v2] converge")),
        Err(e) => k.req("LC-18", false, e),
    }
    k.req(
        "LC-29",
        !after.contains("g4") && !after.contains("g2"),
        format!("explicit hides survive the version change: {after:?}"),
    );
    k.req(
        "LC-29",
        after_rep.status("g1") == Some("superseded")
            && after_rep.status("g3") == Some("superseded"),
        "domain states unchanged",
    );
    match c.alt {
        Alt::A1 | Alt::A3 => k.req("LC-29", before.contains("g1") && !after.contains("g1"), format!("declared: v2 rule hides superseded g1 retroactively (before {before:?} after {after:?})")),
        Alt::A2 => k.req("LC-29", before.contains("g1") && after.contains("g1"), "declared: registers are spec-independent"),
    }
    if c.alt == Alt::A3 {
        k.req(
            "LC-31",
            after.contains("g3"),
            "include-override beats v2 derivation",
        );
    }
    let changed: Vec<Id> = before
        .symmetric_difference(&after)
        .copied()
        .filter(|x| *x != "g2")
        .collect();
    k.note(format!(
        "nodes whose default participation changed only because of the spec change: {changed:?}"
    ));
    k.fin(&r1)
}

/// S-LC-037: personal filter vs shared exclusion.
fn s037(c: Cand) -> Obs {
    let (mut r1, mut k) = (Rep::boot(c, "r1"), Chk::default());
    r1.mk("work", "A", "task");
    r1.mk("work", "B", "task");
    r1.edge("e1", "B", "A", "blocks");
    let mut r2 = Rep::new(c, "r2");
    sync(&mut r1, &mut r2);
    let j = r1.proj.log.len();
    k.hide(&mut r1, "A");
    sync(&mut r1, &mut r2);
    k.req(
        "LC-24",
        !r1.default_list("work").contains("A"),
        "hider's view excludes A",
    );
    if c.shared() {
        k.req(
            "LC-22",
            r1.proj.log.len() == j + 1 && !r2.default_list("work").contains("A"),
            "shared hide journals once and replicates",
        );
    } else {
        k.req(
            "LC-22",
            r1.proj.log.len() == j && r2.default_list("work").contains("A"),
            "personal filter never journaled; other agent unaffected",
        );
    }
    k.req(
        "LC-13",
        r1.ready("work").blocked == r2.ready("work").blocked,
        "shared readiness identical on both agents",
    );
    k.fin(&r1)
}

/// S-LC-038: A3 override precedence and clearing.
fn s038(c: Cand) -> Obs {
    if c.alt != Alt::A3 {
        return Obs::Na(format!(
            "{:?} has no derivation-plus-override layering (A1: view rule only, no per-node override; A2: register only, no derivation)",
            c.alt
        ));
    }
    let (mut r, mut k) = (Rep::boot(c, "r1"), Chk::default());
    r.mk("rules", "x", "rule");
    r.mk("rules", "y", "rule");
    k.hide(&mut r, "x");
    k.req("LC-31", !r.npart("x"), "override Excluded on active x");
    r.st("x", "retired");
    k.req("LC-31", !r.npart("x"), "still excluded after status change");
    k.restore(&mut r, "x");
    k.req(
        "LC-31",
        !r.npart("x"),
        "cleared: derived (retired => excluded)",
    );
    r.st("x", "active");
    k.req("LC-31", r.npart("x"), "derived: active => included");
    r.st("y", "retired");
    k.req("LC-31", !r.npart("y"), "derived: retired => excluded");
    r.pin("y").expect("pin");
    k.req("LC-31", r.npart("y"), "include override beats derivation");
    k.restore(&mut r, "y");
    k.req("LC-31", !r.npart("y"), "clearing reverts to derived");
    if a3_later_wins() {
        k.note("precedence: later of override and derivation input (status / binding stamp) wins (temporal variant, Issue 2.2)");
    } else {
        k.note(
            "precedence: override > AppSpec derivation > default Included (static, not temporal)",
        );
    }
    k.fin(&r)
}

/// S-LC-039: mutation permissions on excluded vs tombstoned nodes.
fn s039(c: Cand) -> Obs {
    let (mut r, mut k) = (Rep::boot(c, "r1"), Chk::default());
    r.mk("work", "A", "task");
    r.st("A", "in_progress");
    r.mk("work", "X", "task");
    r.mk("work", "T", "task");
    r.tomb("T");
    k.hide(&mut r, "A");
    let blocked = r.set("A", "blocked");
    k.req(
        "LC-34",
        blocked.is_ok() && !r.npart("A"),
        format!(
            "workflow move on hidden A: {blocked:?}, participates={}",
            r.npart("A")
        ),
    );
    let closed = r.set("A", "closed");
    k.req(
        "LC-34",
        closed.is_ok() && !r.npart("A"),
        format!(
            "close on hidden A: {closed:?}, participates={}",
            r.npart("A")
        ),
    );
    k.restore(&mut r, "A");
    k.req(
        "LC-17",
        r.npart("A") && r.status("A") == Some("closed"),
        format!(
            "restore after close: participates={} status={:?}",
            r.npart("A"),
            r.status("A")
        ),
    );
    let j = r.proj.log.len();
    let tries = [
        r.set("T", "in_progress"),
        r.set("T", "closed"),
        r.apply(Op::Resolve { node: "T" }),
        r.apply(Op::EdgeAdd {
            edge: "eT",
            from: "X",
            to: "T",
            ty: "blocks",
        }),
        r.apply(Op::NodePart {
            node: "T",
            excluded: true,
        }),
        r.apply(Op::NodeOverride {
            node: "T",
            value: Some(false),
        }),
    ];
    let _ = r.hide("T");
    let _ = r.restore("T");
    k.req(
        "LC-07",
        tries.iter().all(|t| t.is_err()),
        "every journaled op on tombstoned T rejected",
    );
    k.req(
        "LC-07",
        r.proj.log.len() == j
            && r.node("T").is_some_and(|n| n.tomb)
            && !r.default_list("work").contains("T"),
        "journal unchanged; T stays tombstoned",
    );
    k.fin(&r)
}

/// S-LC-040: audit history of tombstoned, removed-edge and excluded objects.
fn s040(c: Cand) -> Obs {
    let (mut r, mut k) = (Rep::boot(c, "r1"), Chk::default());
    for id in ["T", "X", "U"] {
        r.mk("work", id, "task");
    }
    r.edge("e1", "T", "U", "blocks");
    r.tomb("T");
    r.edge("e2", "X", "U", "blocks");
    r.apply(Op::EdgeRemove { edge: "e2" }).expect("rm");
    let m = r.lamport;
    k.hide(&mut r, "X");
    k.req(
        "LC-35",
        r.audit("T").len() == 3,
        format!("audit(T) {:?}", r.audit("T")),
    );
    k.req("LC-35", r.audit("e2").len() == 2, "audit(e2) add+remove");
    let hide_events = r.proj.log.values().filter(|e| e.stamp.lamport > m).count();
    if c.shared() {
        k.req(
            "LC-35",
            hide_events == 1 && r.audit("X").len() == 4,
            "shared hide is in the audit trail",
        );
    } else {
        k.req(
            "LC-22",
            hide_events == 0 && r.audit("X").len() == 3,
            "personal hide is never journaled (not auditable by design)",
        );
        k.note("personal hides are invisible to shared audit");
    }
    k.fin(&r)
}

/// S-LC-041: restore is not undelete.
fn s041(c: Cand) -> Obs {
    let (mut r, mut k) = (Rep::boot(c, "r1"), Chk::default());
    r.mk("work", "A", "task");
    r.tomb("A");
    let j = r.proj.log.len();
    let res = r.restore("A");
    k.req(
        "LC-33",
        r.node("A").is_some_and(|n| n.tomb) && r.proj.log.len() == j,
        "A stays tombstoned; nothing journaled",
    );
    k.note(format!(
        "restore on tombstoned A: {}; the model Op set has no untombstone",
        match res {
            Ok(Act::Done) => "accepted as a no-op/personal change".to_string(),
            Ok(Act::NotRep(w)) => w,
            Err(e) => format!("rejected ({e})"),
        }
    ));
    k.fin(&r)
}

/// S-LC-042: waits-for with tombstoned, open and hidden children.
fn s042(c: Cand) -> Obs {
    let (mut r, mut k) = (Rep::boot(c, "r1"), Chk::default());
    r.mk("work", "W", "task");
    r.mk("work", "P", "epic");
    r.edge("e0", "W", "P", "waits-for");
    for (ch, e) in [("C1", "e1"), ("C2", "e2"), ("C3", "e3")] {
        r.mk("work", ch, "task");
        r.edge(e, ch, "P", "parent-child");
    }
    r.st("C3", "in_progress");
    r.tomb("C1");
    k.hide(&mut r, "C3");
    k.req(
        "LC-13",
        r.ready("work").blockers("W") == ["C2", "C3"],
        format!("W blockers {:?}", r.ready("work").blockers("W")),
    );
    r.st("C2", "closed");
    k.req(
        "LC-13",
        r.ready("work").blockers("W") == ["C3"],
        "hidden unfinished child keeps blocking",
    );
    k.fin(&r)
}

/// S-LC-044: concurrent tombstone and hide; replay materializes the hide.
fn s044(c: Cand) -> Obs {
    if !c.shared() {
        return Obs::Na(LOCAL_NO_REPLICATION.into());
    }
    let (mut r1, mut k) = (Rep::boot(c, "r1"), Chk::default());
    r1.mk("work", "A", "task");
    let mut r2 = Rep::new(c, "r2");
    sync(&mut r1, &mut r2);
    let m2 = r2.lamport;
    r1.tomb("A");
    k.hide(&mut r2, "A");
    let hid = r2.events_since(m2);
    sync(&mut r1, &mut r2);
    k.req(
        "CM-14",
        hid.len() == 1 && r1.proj.log.contains_key(&hid[0].stamp),
        "remote hide materializes on the tombstoned node",
    );
    k.req(
        "LC-07",
        r1.node("A").is_some_and(|n| n.tomb) && r1.proj.canon() == r2.proj.canon(),
        "tombstone wins existence; replicas converge",
    );
    k.req(
        "LC-07",
        r1.hide("A").is_err(),
        "a new local hide on tombstoned A is rejected",
    );
    k.fin(&r1)
}

/// S-LC-045: merged blocking cycle with an excluded member.
fn s045(c: Cand) -> Obs {
    let (mut r1, mut k) = (Rep::boot(c, "r1"), Chk::default());
    r1.mk("work", "A", "task");
    r1.mk("work", "B", "task");
    let mut r2 = Rep::new(c, "r2");
    sync(&mut r1, &mut r2);
    r1.edge("e1", "A", "B", "blocks");
    r2.edge("e2", "B", "A", "blocks");
    sync(&mut r1, &mut r2);
    let rp = r1.ready("work");
    k.req(
        "EI-08",
        rp.blockers("A") == ["B"] && rp.blockers("B") == ["A"],
        "mutual block",
    );
    k.req(
        "EI-08",
        rp.cycles == set_of(&["A", "B"]),
        format!("model reports every member: {:?}", rp.cycles),
    );
    k.hide(&mut r1, "A");
    let rp = r1.ready("work");
    k.req(
        "LC-13",
        rp.blockers("B") == ["A"] && rp.cycles.contains("A"),
        "hidden cycle member still blocks and is still reported",
    );
    k.req(
        "EI-08",
        r1.apply(Op::EdgeAdd {
            edge: "e3",
            from: "A",
            to: "B",
            ty: "blocks",
        })
        .is_err(),
        "local cycle-closing edge rejected",
    );
    k.note("MODEL reports all cycle members; production differs (baseline F2/F3)");
    k.fin(&r1)
}

// ================================================================ extra cases

/// Issue 2.2 extension. S-LC-037/S-LC-005/S-LC-015 under the A2 *layered*
/// placement: the shared journaled register AND a never-journaled personal
/// exclusion set; default participation = shared-included AND not
/// personally excluded. The personal layer can only narrow the view.
fn a2_layered_case() -> Obs {
    let c = CANDS[2]; // A2-shared; personal layer enabled by A2_LAYERED
    assert!(a2_layered(), "harness: A2_LAYERED must be set");
    let (mut r1, mut k) = (Rep::boot(c, "r1"), Chk::default());
    for id in ["A", "B", "C", "D"] {
        r1.mk("work", id, "task");
    }
    r1.edge("e1", "B", "A", "blocks");
    r1.edge("e2", "D", "C", "blocks");
    let mut r2 = Rep::new(c, "r2");
    sync(&mut r1, &mut r2);
    let j = r1.proj.log.len();
    // 1. personal hide of C (never journaled)
    r1.local.nodes.insert("C");
    r1.trace.push("r1 LOCAL exclude C".into());
    sync(&mut r1, &mut r2);
    k.req(
        "LC-22",
        r1.proj.log.len() == j
            && !r1.default_list("work").contains("C")
            && r2.default_list("work").contains("C"),
        "personal hide: no journal write; only r1's default view narrows",
    );
    // 2. shared hide of A (journaled once, replicates)
    k.hide(&mut r1, "A");
    sync(&mut r1, &mut r2);
    k.req(
        "LC-22",
        r1.proj.log.len() == j + 1
            && !r1.default_list("work").contains("A")
            && !r2.default_list("work").contains("A"),
        "shared hide journals once and replicates",
    );
    // 3. P-SAT: neither layer satisfies; readiness identical on both agents
    let (q1, q2) = (r1.ready("work"), r2.ready("work"));
    k.req(
        "LC-13",
        q1.blockers("B") == vec!["A"] && q1.blockers("D") == vec!["C"] && q1.blocked == q2.blocked,
        format!(
            "B blockers {:?}, D blockers {:?}; r1==r2 blocked: {}",
            q1.blockers("B"),
            q1.blockers("D"),
            q1.blocked == q2.blocked
        ),
    );
    k.req(
        "LC-23",
        q1.ready_all.contains("A")
            && q1.ready_all.contains("C")
            && !q1.ready_default.contains("A")
            && !q1.ready_default.contains("C")
            && q2.ready_default.contains("C"),
        format!(
            "r1 ready_all {:?} ready_default {:?}; r2 ready_default {:?}",
            q1.ready_all, q1.ready_default, q2.ready_default
        ),
    );
    // 4. a shared restore of C does not clear r1's personal exclusion
    r1.apply(Op::NodePart {
        node: "C",
        excluded: false,
    })
    .expect("shared restore C");
    sync(&mut r1, &mut r2);
    k.req(
        "LC-22",
        !r1.default_list("work").contains("C") && r2.default_list("work").contains("C"),
        "personal layer survives a shared restore (layers are independent)",
    );
    // 5. clearing the personal layer cannot override a shared exclusion
    r1.local.nodes.remove("A");
    k.req(
        "LC-22",
        !r1.default_list("work").contains("A"),
        "personal layer only narrows; it cannot re-include a shared exclusion",
    );
    // 6. personal edge hide: traversal narrows, blocking unaffected
    r1.local.edges.insert("e2");
    k.req(
        "LC-13",
        r1.ready("work").blockers("D") == vec!["C"] && !r1.traverse("D", false).contains("C"),
        "personally excluded blocking edge still blocks; normal traversal omits it",
    );
    k.req(
        "LC-14",
        r1.traverse("D", true).contains("C") && r1.inspect("C").is_some(),
        "history and full-id inspection ignore both layers",
    );
    // 7. rebuild from the journal: shared state reproduced, personal layer untouched
    let rebuilt = r1.with_proj(Proj::rebuild(r1.proj.log.values()));
    k.req(
        "LC-19",
        rebuilt.proj == r1.proj && rebuilt.local == r1.local,
        "cold rebuild equals live; local config is not journal state",
    );
    k.req(
        "LC-35",
        r1.audit("C").len() == r2.audit("C").len()
            && !r1
                .audit("C")
                .iter()
                .any(|(_, d)| d.contains("excluded: true")),
        format!("audit(C) carries no personal hide: {:?}", r1.audit("C")),
    );
    k.note("layered A2: default = shared-included AND NOT personally-excluded; P-SAT holds");
    k.fin(&r1)
}

/// ORACLE-002: an arrival-order participation register (no stamps) is
/// detected as divergent by the permutation checker; the LWW model is not.
fn oracle002() -> Obs {
    let evs = vec![
        ev(
            5,
            "r1",
            "work",
            Op::NodePart {
                node: "A",
                excluded: true,
            },
        ),
        ev(
            5,
            "r2",
            "work",
            Op::NodePart {
                node: "A",
                excluded: false,
            },
        ),
    ];
    let mut outcomes = BTreeSet::new();
    for p in perms(&evs) {
        PERMS.fetch_add(1, Ordering::SeqCst);
        let mut v = None;
        for e in &p {
            if let Op::NodePart { excluded, .. } = e.op {
                v = Some(excluded); // arrival order wins
            }
        }
        outcomes.insert(v);
    }
    let lww = converge(&Proj::default(), &evs, |_| String::new());
    assert!(lww.is_ok(), "LWW fold must converge on the same events");
    if outcomes.len() > 1 {
        Obs::Viol(format!(
            "arrival-order register DIVERGES over 2 orderings: outcomes {outcomes:?}; LWW register converges"
        ))
    } else {
        Obs::Sat("no divergence detected".into())
    }
}

/// CAL-001: model AppSpecs equal the shipped apps/*.toml (minus the A1
/// `archived` extension).
fn cal001() -> String {
    let conv = |r: ReadinessRole| match r {
        ReadinessRole::Dependency => Role::Dependency,
        ReadinessRole::Blocker => Role::Blocker,
        ReadinessRole::Parent => Role::Parent,
        ReadinessRole::Children => Role::Children,
    };
    let mut checked = 0;
    for (app, text) in [
        ("issue", ISSUE),
        ("guidance", GUIDANCE),
        ("provenance", PROVENANCE),
    ] {
        let real = AppSpec::from_toml(text).expect("shipped spec parses");
        let m = spec(app, 1).expect("model spec");
        assert_eq!(real.kinds.len(), m.kinds.len(), "{app} kind count");
        for k in &real.kinds {
            let mk = m
                .kind(&k.name)
                .unwrap_or_else(|| panic!("{app}: model lacks kind {}", k.name));
            let ms: Vec<&str> = mk
                .statuses
                .iter()
                .copied()
                .filter(|s| *s != "archived")
                .collect();
            assert_eq!(
                ms,
                k.statuses.iter().map(String::as_str).collect::<Vec<_>>(),
                "{app}/{} statuses",
                k.name
            );
            assert_eq!(mk.initial, k.initial_status(), "{app}/{} initial", k.name);
            checked += 1;
        }
        assert_eq!(
            real.edge_types.len(),
            m.edges.len(),
            "{app} edge type count"
        );
        for e in &real.edge_types {
            assert_eq!(
                m.role(&e.name),
                e.readiness_role().map(conv),
                "{app} edge {} role",
                e.name
            );
            checked += 1;
        }
        if let Some(rd) = &m.ready {
            fn s(v: &[String]) -> Vec<&str> {
                v.iter().map(String::as_str).collect()
            }
            assert_eq!(
                rd.actionable,
                s(&real.readiness.actionable_statuses),
                "{app} actionable"
            );
            assert_eq!(rd.done, s(&real.readiness.done_statuses), "{app} done");
            assert_eq!(
                rd.gate_kinds,
                s(&real.readiness.gate_kinds),
                "{app} gate kinds"
            );
            assert_eq!(
                rd.exclude_kinds,
                s(&real.readiness.exclude_kinds),
                "{app} exclude kinds"
            );
            checked += 4;
        }
    }
    format!(
        "model specs match shipped apps/*.toml on {checked} kind/edge/readiness facts (guidance has no ready verb, model ready=None)"
    )
}

// ================================================================ driver

struct Scen {
    id: &'static str,
    /// Expected dispositions for [A1-shared, A1-local, A2-shared, A2-local,
    /// A3-shared, A3-local]: S satisfies, V expected counterexample, N n/a.
    exp: &'static str,
    f: fn(Cand) -> Obs,
}

const SCENS: &[Scen] = &[
    Scen {
        id: "S-LC-001",
        exp: "SSSSSS",
        f: s001,
    },
    Scen {
        id: "S-LC-002",
        exp: "SSSSSS",
        f: s002,
    },
    Scen {
        id: "S-LC-003",
        exp: "SSSSSS",
        f: s003,
    },
    Scen {
        id: "S-LC-004",
        exp: "SSSSSS",
        f: s004,
    },
    Scen {
        id: "S-LC-005",
        exp: "SSSSSS",
        f: s005,
    },
    Scen {
        id: "S-LC-006",
        exp: "SSSSSS",
        f: s006,
    },
    Scen {
        id: "S-LC-007",
        exp: "SSSSSS",
        f: s007,
    },
    Scen {
        id: "S-LC-008",
        exp: "SSSSSS",
        f: s008,
    },
    Scen {
        id: "S-LC-009",
        exp: "SSSSSS",
        f: s009,
    },
    Scen {
        id: "S-LC-010",
        exp: "VSSSSS",
        f: s010,
    },
    Scen {
        id: "S-LC-011",
        exp: "SSSSSS",
        f: s011,
    },
    Scen {
        id: "S-LC-012",
        exp: "VVSSSS",
        f: s012,
    },
    Scen {
        id: "S-LC-013",
        exp: "VSSSSS",
        f: s013,
    },
    Scen {
        id: "S-LC-014",
        exp: "SSSSSS",
        f: s014,
    },
    Scen {
        id: "S-LC-015",
        exp: "VVSSSS",
        f: s015,
    },
    Scen {
        id: "S-LC-016",
        exp: "SVSSSS",
        f: s016,
    },
    Scen {
        id: "S-LC-018",
        exp: "SSSSSS",
        f: s018,
    },
    Scen {
        id: "S-LC-019",
        exp: "VSSSSS",
        f: s019,
    },
    Scen {
        id: "S-LC-023",
        exp: "VSSSSS",
        f: s023,
    },
    Scen {
        id: "S-LC-025",
        exp: "VSSSSS",
        f: s025,
    },
    Scen {
        id: "S-LC-026",
        exp: "SSSSSS",
        f: s026,
    },
    Scen {
        id: "S-LC-027",
        exp: "SSSSSS",
        f: s027,
    },
    Scen {
        id: "S-LC-028",
        exp: "NNSSSS",
        f: s028,
    },
    Scen {
        id: "S-LC-029",
        exp: "VSSSSS",
        f: s029,
    },
    Scen {
        id: "S-LC-030",
        exp: "SSSSSS",
        f: s030,
    },
    Scen {
        id: "S-LC-031",
        exp: "VNSNSN",
        f: s031,
    },
    Scen {
        id: "S-LC-032",
        exp: "SNSNSN",
        f: s032,
    },
    Scen {
        id: "S-LC-033",
        exp: "VVSSSS",
        f: s033,
    },
    Scen {
        id: "S-LC-034",
        exp: "SSSSSS",
        f: s034,
    },
    Scen {
        id: "S-LC-036",
        exp: "SSSSSS",
        f: s036,
    },
    Scen {
        id: "S-LC-037",
        exp: "SSSSSS",
        f: s037,
    },
    Scen {
        id: "S-LC-038",
        exp: "NNNNSS",
        f: s038,
    },
    Scen {
        id: "S-LC-039",
        exp: "VVSSSS",
        f: s039,
    },
    Scen {
        id: "S-LC-040",
        exp: "SSSSSS",
        f: s040,
    },
    Scen {
        id: "S-LC-041",
        exp: "SSSSSS",
        f: s041,
    },
    Scen {
        id: "S-LC-042",
        exp: "SSSSSS",
        f: s042,
    },
    Scen {
        id: "S-LC-044",
        exp: "SNSNSN",
        f: s044,
    },
    Scen {
        id: "S-LC-045",
        exp: "SSSSSS",
        f: s045,
    },
];

/// Issue 2.2: declared dispositions of A3-shared under the later-wins
/// precedence variant, one char per SCENS entry (same order). Expected
/// counterexamples: S-LC-033 (a concurrent Close that wins the tiebreak
/// re-includes a hidden node), S-LC-036 (a later AppSpec rebind silently
/// drops explicit hides and pins), S-LC-039 (any workflow move on a hidden
/// node re-includes it).
const A3LW_EXP: &str = "SSSSSSSSSSSSSSSSSSSSSSSSSSSVSVSSVSSSSS";

/// Issue 5.1 review concern R5.1-C1: declared SPEC-CONFIGURATION SWEEP.
/// Every SCENS scenario is re-run against all six candidates AND the
/// A3 later-wins variant under three further AppSpec configurations bound by
/// `Rep::boot` (the un-suffixed rows above are configuration i1g1 =
/// issue v1 + guidance v1):
/// * `i2g1`: issue v2 (`default_excluded = {archived, closed}`), guidance v1;
/// * `i1g2`: issue v1, guidance v2 (`default_excluded = {retired, superseded}`);
/// * `i2g2`: issue v2, guidance v2.
///
/// Row format: (scenario id, 6 chars in CANDS order, A3lw-shared char). The
/// scenario id is asserted against SCENS (same order). Rows that differ
/// from i1g1 are the configuration-dependent dispositions published in
/// `evidence/lifecycle.md` section 11.
struct CfgSweep {
    label: &'static str,
    issue: u32,
    guidance: u32,
    rows: &'static [(&'static str, &'static str, char)],
}

const CFG_SWEEP: &[CfgSweep] = &[
    CfgSweep {
        label: "i2g1",
        issue: 2,
        guidance: 1,
        rows: &[
            ("S-LC-001", "SSSSSS", 'S'),
            ("S-LC-002", "SSSSSS", 'S'),
            ("S-LC-003", "SSSSSS", 'S'),
            ("S-LC-004", "SSSSSS", 'S'),
            ("S-LC-005", "SSSSSS", 'S'),
            ("S-LC-006", "SSSSSS", 'S'),
            ("S-LC-007", "SSSSSS", 'S'),
            ("S-LC-008", "SSSSSS", 'S'),
            ("S-LC-009", "SSSSSS", 'S'),
            ("S-LC-010", "SSSSSS", 'S'),
            ("S-LC-011", "SSSSSS", 'S'),
            ("S-LC-012", "VVSSSS", 'S'),
            ("S-LC-013", "VSSSSS", 'S'),
            ("S-LC-014", "SSSSSS", 'S'),
            ("S-LC-015", "VVSSSS", 'S'),
            ("S-LC-016", "SVSSSS", 'S'),
            ("S-LC-018", "SSSSSS", 'S'),
            ("S-LC-019", "SSSSSS", 'S'),
            ("S-LC-023", "VSSSSS", 'S'),
            ("S-LC-025", "VSSSSS", 'S'),
            ("S-LC-026", "SSSSSS", 'S'),
            ("S-LC-027", "SSSSSS", 'S'),
            ("S-LC-028", "NNSSSS", 'S'),
            ("S-LC-029", "VSSSSS", 'S'),
            ("S-LC-030", "SSSSSS", 'S'),
            ("S-LC-031", "VNSNSN", 'S'),
            ("S-LC-032", "SNSNVN", 'V'),
            ("S-LC-033", "VSSSSS", 'S'),
            ("S-LC-034", "SSSSSS", 'S'),
            ("S-LC-036", "SSSSSS", 'V'),
            ("S-LC-037", "SSSSSS", 'S'),
            ("S-LC-038", "NNNNSS", 'S'),
            ("S-LC-039", "VVSSVV", 'V'),
            ("S-LC-040", "SSSSSS", 'S'),
            ("S-LC-041", "SSSSSS", 'S'),
            ("S-LC-042", "SSSSSS", 'S'),
            ("S-LC-044", "SNSNSN", 'S'),
            ("S-LC-045", "SSSSSS", 'S'),
        ],
    },
    CfgSweep {
        label: "i1g2",
        issue: 1,
        guidance: 2,
        rows: &[
            ("S-LC-001", "SSSSSS", 'S'),
            ("S-LC-002", "SSSSSS", 'S'),
            ("S-LC-003", "SSSSSS", 'S'),
            ("S-LC-004", "SSSSSS", 'S'),
            ("S-LC-005", "SSSSSS", 'S'),
            ("S-LC-006", "SSSSSS", 'S'),
            ("S-LC-007", "SSSSSS", 'S'),
            ("S-LC-008", "SSSSSS", 'S'),
            ("S-LC-009", "SSSSSS", 'S'),
            ("S-LC-010", "VSSSSS", 'S'),
            ("S-LC-011", "SSSSSS", 'S'),
            ("S-LC-012", "VVSSSS", 'S'),
            ("S-LC-013", "SSSSSS", 'S'),
            ("S-LC-014", "SSSSSS", 'S'),
            ("S-LC-015", "VVSSSS", 'S'),
            ("S-LC-016", "SVSSSS", 'S'),
            ("S-LC-018", "SSSSSS", 'S'),
            ("S-LC-019", "VSSSSS", 'S'),
            ("S-LC-023", "VSSSSS", 'S'),
            ("S-LC-025", "VSSSSS", 'S'),
            ("S-LC-026", "SSSSSS", 'S'),
            ("S-LC-027", "SSSSSS", 'S'),
            ("S-LC-028", "NNSSSS", 'S'),
            ("S-LC-029", "VSSSSS", 'S'),
            ("S-LC-030", "SSSSSS", 'S'),
            ("S-LC-031", "VNSNSN", 'S'),
            ("S-LC-032", "SNSNSN", 'S'),
            ("S-LC-033", "VVSSSS", 'V'),
            ("S-LC-034", "SSSSSS", 'S'),
            ("S-LC-036", "NNNNNN", 'N'),
            ("S-LC-037", "SSSSSS", 'S'),
            ("S-LC-038", "NNNNSS", 'S'),
            ("S-LC-039", "VVSSSS", 'V'),
            ("S-LC-040", "SSSSSS", 'S'),
            ("S-LC-041", "SSSSSS", 'S'),
            ("S-LC-042", "SSSSSS", 'S'),
            ("S-LC-044", "SNSNSN", 'S'),
            ("S-LC-045", "SSSSSS", 'S'),
        ],
    },
    CfgSweep {
        label: "i2g2",
        issue: 2,
        guidance: 2,
        rows: &[
            ("S-LC-001", "SSSSSS", 'S'),
            ("S-LC-002", "SSSSSS", 'S'),
            ("S-LC-003", "SSSSSS", 'S'),
            ("S-LC-004", "SSSSSS", 'S'),
            ("S-LC-005", "SSSSSS", 'S'),
            ("S-LC-006", "SSSSSS", 'S'),
            ("S-LC-007", "SSSSSS", 'S'),
            ("S-LC-008", "SSSSSS", 'S'),
            ("S-LC-009", "SSSSSS", 'S'),
            ("S-LC-010", "SSSSSS", 'S'),
            ("S-LC-011", "SSSSSS", 'S'),
            ("S-LC-012", "VVSSSS", 'S'),
            ("S-LC-013", "SSSSSS", 'S'),
            ("S-LC-014", "SSSSSS", 'S'),
            ("S-LC-015", "VVSSSS", 'S'),
            ("S-LC-016", "SVSSSS", 'S'),
            ("S-LC-018", "SSSSSS", 'S'),
            ("S-LC-019", "SSSSSS", 'S'),
            ("S-LC-023", "VSSSSS", 'S'),
            ("S-LC-025", "VSSSSS", 'S'),
            ("S-LC-026", "SSSSSS", 'S'),
            ("S-LC-027", "SSSSSS", 'S'),
            ("S-LC-028", "NNSSSS", 'S'),
            ("S-LC-029", "VSSSSS", 'S'),
            ("S-LC-030", "SSSSSS", 'S'),
            ("S-LC-031", "VNSNSN", 'S'),
            ("S-LC-032", "SNSNVN", 'V'),
            ("S-LC-033", "VSSSSS", 'S'),
            ("S-LC-034", "SSSSSS", 'S'),
            ("S-LC-036", "NNNNNN", 'N'),
            ("S-LC-037", "SSSSSS", 'S'),
            ("S-LC-038", "NNNNSS", 'S'),
            ("S-LC-039", "VVSSVV", 'V'),
            ("S-LC-040", "SSSSSS", 'S'),
            ("S-LC-041", "SSSSSS", 'S'),
            ("S-LC-042", "SSSSSS", 'S'),
            ("S-LC-044", "SNSNSN", 'S'),
            ("S-LC-045", "SSSSSS", 'S'),
        ],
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
fn lifecycle_models() {
    let mut c = Cases::new("lifecycle_models");
    println!(
        "MODEL RESULTS: isolated reference models; they add no production operation and certify nothing about production backends"
    );
    let matrix: RefCell<BTreeMap<&str, Vec<char>>> = RefCell::new(BTreeMap::new());
    let tally: RefCell<BTreeMap<String, [usize; 3]>> = RefCell::new(BTreeMap::new());
    for s in SCENS {
        for (i, cand) in CANDS.iter().enumerate() {
            let exp = s.exp.as_bytes()[i] as char;
            let id = format!("{}[{}]", s.id, cand.label());
            matrix
                .borrow_mut()
                .entry(s.id)
                .or_insert_with(|| vec!['E'; 6])[i] = 'E';
            c.run(&id, || {
                let (got, text) = check(exp, (s.f)(*cand));
                matrix.borrow_mut().get_mut(s.id).unwrap()[i] = got;
                let slot = match got {
                    'S' => 0,
                    'V' => 1,
                    _ => 2,
                };
                tally.borrow_mut().entry(cand.label()).or_insert([0; 3])[slot] += 1;
                text
            });
        }
    }
    // Extra cases: the other horn of A1, checker sensitivity, calibration.
    c.run("S-LC-005[A1d-shared]", || {
        // A1 variant whose hide state `archived` counts as DONE (issue v3).
        check('V', s005_with(CANDS[0], POLICY, 3)).1
    });
    c.run("ORACLE-001[A2-shared naive]", || {
        // Strawman policy "excluded satisfies": the LC-13 checker must fire.
        let naive = Policy {
            naive: true,
            ..POLICY
        };
        check('V', s005_with(CANDS[2], naive, 1)).1
    });
    c.run("ORACLE-002[arrival-order register]", || {
        check('V', oracle002()).1
    });
    // Issue 2.2 extension 1: A3 with temporal (later-wins) precedence, every
    // scenario, shared placement. Declared row in A3LW_EXP (same order as SCENS).
    A3_LATER_WINS.with(|f| f.set(true));
    for (i, s) in SCENS.iter().enumerate() {
        let exp = A3LW_EXP.as_bytes()[i] as char;
        let id = format!("{}[A3lw-shared]", s.id);
        c.run(&id, || {
            let (got, text) = check(exp, (s.f)(CANDS[4]));
            let slot = match got {
                'S' => 0,
                'V' => 1,
                _ => 2,
            };
            tally
                .borrow_mut()
                .entry("A3lw-shared".into())
                .or_insert([0; 3])[slot] += 1;
            println!("MATRIX-A3LW {} | {got}", s.id);
            text
        });
    }
    A3_LATER_WINS.with(|f| f.set(false));
    // Issue 5.1 R5.1-C1: spec-configuration sweep (declared rows in CFG_SWEEP).
    for cfg in CFG_SWEEP {
        assert_eq!(
            cfg.rows.len(),
            SCENS.len(),
            "CFG_SWEEP {} row count",
            cfg.label
        );
        SPEC_CFG.with(|f| f.set((cfg.issue, cfg.guidance)));
        let mut diffs = 0usize;
        for (i, s) in SCENS.iter().enumerate() {
            let (rid, exp6, explw) = cfg.rows[i];
            assert_eq!(rid, s.id, "CFG_SWEEP {} row order", cfg.label);
            let mut got_row = String::new();
            let lanes: Vec<(String, char, Cand, bool)> = CANDS
                .iter()
                .enumerate()
                .map(|(j, cand)| (cand.label(), exp6.as_bytes()[j] as char, *cand, false))
                .chain(std::iter::once((
                    "A3lw-shared".to_string(),
                    explw,
                    CANDS[4],
                    true,
                )))
                .collect();
            for (j, (lab, exp, cand, lw)) in lanes.into_iter().enumerate() {
                let base = if j < 6 {
                    s.exp.as_bytes()[j] as char
                } else {
                    A3LW_EXP.as_bytes()[i] as char
                };
                if exp != base {
                    diffs += 1;
                }
                let id = format!("{}[{lab}@{}]", s.id, cfg.label);
                A3_LATER_WINS.with(|f| f.set(lw));
                let mut got = 'E';
                c.run(&id, || {
                    let (g, text) = check(exp, (s.f)(cand));
                    got = g;
                    let slot = match g {
                        'S' => 0,
                        'V' => 1,
                        _ => 2,
                    };
                    tally
                        .borrow_mut()
                        .entry(format!("{lab}@{}", cfg.label))
                        .or_insert([0; 3])[slot] += 1;
                    let flag = if exp != base {
                        format!(" | CONFIG-DEPENDENT: i1g1 declares {} here", word(base))
                    } else {
                        String::new()
                    };
                    format!("{text}{flag}")
                });
                A3_LATER_WINS.with(|f| f.set(false));
                got_row.push(got);
                got_row.push(' ');
            }
            println!("MATRIX-CFG {} {} | {}", cfg.label, s.id, got_row.trim_end());
        }
        println!(
            "CFG-SWEEP {} issue=v{} guidance=v{} declared-dispositions-differing-from-i1g1={diffs}",
            cfg.label, cfg.issue, cfg.guidance
        );
    }
    SPEC_CFG.with(|f| f.set((1, 1)));
    // Issue 2.2 extension 2: A2 layered placement (shared + personal).
    A2_LAYERED.with(|f| f.set(true));
    c.run("S-LC-037[A2-layered]", || check('S', a2_layered_case()).1);
    A2_LAYERED.with(|f| f.set(false));
    c.run("CAL-001", cal001);
    c.run("NC-001", || {
        assert!(
            !negative_control(),
            "negative control: PIM_PROBE_NEGATIVE_CONTROL=1 forces this case to fail"
        );
        "negative control off (PIM_PROBE_NEGATIVE_CONTROL unset)".into()
    });

    println!("MATRIX scenario | A1-shared A1-local A2-shared A2-local A3-shared A3-local");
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
    c.finish();
}
