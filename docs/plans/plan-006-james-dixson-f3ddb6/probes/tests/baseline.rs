//! plan-006 Issue 1.2: assertion-based characterization of CURRENT pim
//! behaviour on real APIs (pim-core `Store` over real SQLite / Git journals,
//! the pim-app in-process verb layer, and the pim-node JSON facade).
//!
//! Every case asserts what the unchanged code does TODAY, including
//! behaviour the investigation may consider undesirable. Nothing here is a
//! fix. Scenario IDs come from `design/scenario-matrix.md`.
//!
//! Run: `bash docs/plans/plan-006-james-dixson-f3ddb6/probes/run.sh baseline`.
//! Fixture freeze (separate setup step, never done by run.sh):
//! `PIM_PROBE_FREEZE=1 cargo test --locked --manifest-path <probes>/Cargo.toml --test baseline`.
//!
//! MIT, James Dixson.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use pim_app::context::Context;
use pim_app::node::{
    CloseArgs, CreateArgs, ListArgs, NodeCommand, ReopenArgs, RmArgs, ShowArgs, UpdateArgs,
};
use pim_app::{OpenMode, StoreLocator};
use pim_core::appspec::readiness::{ReadinessReport, readiness};
use pim_core::appspec::{AppSpec, ReadinessRole};
use pim_core::{
    ActorId, Edge, EdgeId, Iota, Journal, Materializer, MergeTable, Mutation, Namespace, NodeId,
    Op, Projection, Props, RefKind, ReplicaId, Store,
};
use pim_git::GitJournal;
use pim_plan006_probes::{Cases, negative_control, scratch};
use pim_sqlite::SqliteJournal;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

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

// ---------------------------------------------------------------- helpers

fn issue() -> AppSpec {
    AppSpec::from_toml(ISSUE).expect("issue spec")
}
fn guidance() -> AppSpec {
    AppSpec::from_toml(GUIDANCE).expect("guidance spec")
}
fn provenance() -> AppSpec {
    AppSpec::from_toml(PROVENANCE).expect("provenance spec")
}
fn ns(s: &str) -> Namespace {
    Namespace::new(s)
}

fn sqlite_store(label: &str, replica: &str) -> (Store<SqliteJournal>, PathBuf) {
    let path = scratch(label).join("pim.db");
    let j = SqliteJournal::open(&path).expect("sqlite open");
    (
        Store::open(j, ReplicaId::new(replica)).expect("store"),
        path,
    )
}

fn git_store(label: &str, replica: &str) -> (Store<GitJournal>, PathBuf) {
    let path = scratch(label).join("pim.git");
    let j = GitJournal::init_bare(&path).expect("git init");
    (
        Store::open(j, ReplicaId::new(replica)).expect("store"),
        path,
    )
}

fn props(v: Value) -> Props {
    serde_json::from_value(v).expect("props object")
}

fn mk<J: Journal>(s: &mut Store<J>, n: &Namespace, kind: &str, p: Value) -> NodeId {
    s.apply(n, vec![Mutation::create(kind, props(p))])
        .expect("create")
        .created[0]
}

fn task<J: Journal>(s: &mut Store<J>, n: &Namespace, title: &str) -> NodeId {
    mk(s, n, "task", json!({ "title": title }))
}

fn ap<J: Journal>(s: &mut Store<J>, n: &Namespace, m: Mutation) {
    s.apply(n, vec![m]).expect("apply");
}

fn set<J: Journal>(s: &mut Store<J>, n: &Namespace, id: NodeId, field: &str, v: Value) {
    ap(
        s,
        n,
        Mutation::on(
            id,
            Op::Set {
                field: field.into(),
                value: v,
            },
        ),
    );
}

fn close<J: Journal>(s: &mut Store<J>, n: &Namespace, id: NodeId) {
    ap(s, n, Mutation::on(id, Op::Close { reason: None }));
}

fn tomb<J: Journal>(s: &mut Store<J>, n: &Namespace, id: NodeId) {
    ap(s, n, Mutation::on(id, Op::Tombstone));
}

/// Add `from -ty-> to` and return the new edge id.
fn edge<J: Journal>(
    s: &mut Store<J>,
    n: &Namespace,
    from: NodeId,
    to: NodeId,
    ty: &str,
    p: Value,
) -> EdgeId {
    let before: BTreeSet<EdgeId> = s
        .get(&from)
        .unwrap()
        .edges_out
        .iter()
        .map(|e| e.id)
        .collect();
    ap(s, n, Mutation::edge_add(from, to, ty, props(p)));
    let after: Vec<EdgeId> = s
        .get(&from)
        .unwrap()
        .edges_out
        .iter()
        .map(|e| e.id)
        .filter(|id| !before.contains(id))
        .collect();
    assert_eq!(after.len(), 1, "exactly one new edge");
    after[0]
}

fn rep<J: Journal>(spec: &AppSpec, s: &Store<J>, n: &Namespace) -> ReadinessReport {
    readiness(spec, s.projection(), n)
}

fn blocker_nodes(r: &ReadinessReport, id: &NodeId) -> BTreeSet<NodeId> {
    r.nodes[id].blockers.iter().map(|b| b.node).collect()
}

fn in_count<J: Journal>(s: &Store<J>, id: &NodeId) -> usize {
    s.projection().edges_in(id).count()
}

/// Copy every iota of `src` whose stamp `dst` lacks (replica exchange over
/// two real journal handles). Returns the number shipped.
fn ship<A: Journal, B: Journal>(src: &A, dst: &mut B) -> usize {
    let mut n = 0;
    for space in src.namespaces().unwrap() {
        let have: BTreeSet<_> = dst
            .replay(&space)
            .unwrap()
            .iter()
            .map(Iota::stamp)
            .collect();
        let new: Vec<Iota> = src
            .replay(&space)
            .unwrap()
            .into_iter()
            .filter(|i| !have.contains(&i.stamp()))
            .collect();
        n += new.len();
        dst.append(&space, &new).unwrap();
    }
    n
}

fn ship_sqlite(from: &Path, to: &Path) -> usize {
    let src = SqliteJournal::open(from).unwrap();
    let mut dst = SqliteJournal::open(to).unwrap();
    ship(&src, &mut dst)
}

/// Append raw iotas through a second handle (the replay/fold path; no
/// `Store::apply` validation), as a remote replica's sync would.
fn inject_sqlite(path: &Path, n: &Namespace, iotas: &[Iota]) {
    SqliteJournal::open(path).unwrap().append(n, iotas).unwrap();
}

/// A raw iota (at fixed to 0; `at` is display-only).
fn iota(lamport: u64, replica: &str, n: &Namespace, target: NodeId, op: Op) -> Iota {
    Iota {
        lamport,
        replica: ReplicaId::new(replica),
        at: 0,
        ns: n.clone(),
        target,
        by: Some(ActorId::new("probe-remote")),
        op,
    }
}

/// An `EdgeAdd` iota carrying a SUPPLIED edge id (replay accepts it).
#[allow(clippy::too_many_arguments)]
fn edge_add_iota(
    lamport: u64,
    replica: &str,
    n: &Namespace,
    id: EdgeId,
    from: NodeId,
    to: NodeId,
    ty: &str,
    p: Value,
) -> Iota {
    iota(
        lamport,
        replica,
        n,
        from,
        Op::EdgeAdd(Edge {
            id,
            from,
            to,
            ty: ty.into(),
            props: props(p),
        }),
    )
}

/// Two SQLite replicas `a` and `b` sharing a base history.
struct Pair {
    a: Store<SqliteJournal>,
    pa: PathBuf,
    b: Store<SqliteJournal>,
    pb: PathBuf,
}

impl Pair {
    fn new(label: &str, spec: Option<AppSpec>) -> Pair {
        let (mut a, pa) = sqlite_store(&format!("{label}-a"), "a");
        let (mut b, pb) = sqlite_store(&format!("{label}-b"), "b");
        a.set_appspec(spec.clone());
        b.set_appspec(spec);
        Pair { a, pa, b, pb }
    }
    /// Exchange all iotas both ways and rebuild both stores.
    fn sync(&mut self) {
        ship_sqlite(&self.pa, &self.pb);
        ship_sqlite(&self.pb, &self.pa);
        self.a.rebuild().unwrap();
        self.b.rebuild().unwrap();
    }
}

fn op_tag(op: &Op) -> String {
    serde_json::to_value(op).unwrap()["op"]
        .as_str()
        .unwrap()
        .to_string()
}

// ---- pim-app in-process verb layer (same code path as the CLI) ----

fn app_ctx(label: &str, app: Option<&str>, space: &str) -> (Context, PathBuf) {
    let dir = scratch(label);
    let loc = StoreLocator {
        store: Some(format!("sqlite:{}", dir.join("pim.db").display())),
        namespace: Some(space.into()),
        actor: Some("probe".into()),
        replica: Some("probe-r1".into()),
        ..StoreLocator::default()
    };
    let mut cx = pim_app::open(&loc, &dir, OpenMode::Create).expect("open ctx");
    pim_app::init::run_in(&mut cx, &dir, app, &Default::default()).expect("init");
    (cx, dir)
}

fn node_cmd(cx: &mut Context, cmd: NodeCommand) -> pim_core::Result<Value> {
    pim_app::node::run_in(&cmd, cx).map(|(v, _)| v)
}

fn app_cmd(cx: &mut Context, name: &str, args: &[(&str, &str)]) -> pim_core::Result<Value> {
    let a: BTreeMap<String, String> = args
        .iter()
        .map(|(k, v)| (k.to_string(), v.to_string()))
        .collect();
    pim_app::appcmd::run_command(cx, name, &a, None).map(|(v, _)| v)
}

/// Ids of node objects (objects carrying `id` + `kind`) anywhere in `v`.
fn node_ids(v: &Value) -> Vec<String> {
    let mut out = Vec::new();
    fn walk(v: &Value, out: &mut Vec<String>) {
        match v {
            Value::Object(m) => {
                if let (Some(Value::String(id)), Some(_)) = (m.get("id"), m.get("kind"))
                    && id.len() == 64
                {
                    out.push(id.clone());
                }
                for x in m.values() {
                    walk(x, out);
                }
            }
            Value::Array(a) => a.iter().for_each(|x| walk(x, out)),
            _ => {}
        }
    }
    walk(v, &mut out);
    out
}

fn created_id(v: &Value) -> String {
    node_ids(v)
        .into_iter()
        .next()
        .unwrap_or_else(|| panic!("no node id in {v}"))
}

fn list(cx: &mut Context, a: ListArgs) -> BTreeSet<String> {
    let v = node_cmd(cx, NodeCommand::List(a)).expect("list");
    node_ids(&v).into_iter().collect()
}

fn create_cmd(kind: &str, kv: &[&str]) -> NodeCommand {
    NodeCommand::Create(CreateArgs {
        kind: kind.into(),
        props: vec![],
        prop_strs: kv.iter().map(|s| s.to_string()).collect(),
        labels: vec![],
        by: None,
    })
}

fn show(cx: &mut Context, id: &str) -> Value {
    node_cmd(cx, NodeCommand::Show(ShowArgs { id: id.into() })).expect("show")["node"].clone()
}

// ------------------------------------------------------------ lifecycle

/// S-LC-001: deferred blocker blocks; deferred node is not a candidate;
/// closing it releases the dependent.
fn lc001<J: Journal>(mut s: Store<J>) -> String {
    let n = ns("work");
    s.set_appspec(Some(issue()));
    let a = task(&mut s, &n, "A deferred");
    let b = task(&mut s, &n, "B");
    set(&mut s, &n, a, "status", json!("deferred"));
    edge(&mut s, &n, b, a, "blocks", json!({}));
    let r = rep(&issue(), &s, &n);
    assert!(r.is_blocked(&b) && !r.is_ready(&b));
    assert_eq!(blocker_nodes(&r, &b), BTreeSet::from([a]));
    assert_eq!(r.nodes[&a].status, "deferred");
    assert!(!r.is_ready(&a) && !r.is_blocked(&a));
    close(&mut s, &n, a);
    let r = rep(&issue(), &s, &n);
    assert!(r.is_ready(&b));
    "deferred A: B blocked by A, A not ready/not blocked; after Close(A) B ready".into()
}

/// S-LC-002: in_progress and status-blocked blockers keep dependents blocked
/// and are not candidates.
fn lc002() -> String {
    let (mut s, _) = sqlite_store("lc002", "r1");
    let n = ns("work");
    s.set_appspec(Some(issue()));
    let a1 = task(&mut s, &n, "in progress");
    let a2 = task(&mut s, &n, "status blocked");
    set(&mut s, &n, a1, "status", json!("in_progress"));
    set(&mut s, &n, a2, "status", json!("blocked"));
    let b1 = task(&mut s, &n, "b1");
    let b2 = task(&mut s, &n, "b2");
    edge(&mut s, &n, b1, a1, "blocks", json!({}));
    edge(&mut s, &n, b2, a2, "blocks", json!({}));
    let r = rep(&issue(), &s, &n);
    for (b, a) in [(b1, a1), (b2, a2)] {
        assert!(r.is_blocked(&b) && !r.is_ready(&b));
        assert_eq!(blocker_nodes(&r, &b), BTreeSet::from([a]));
        assert!(!r.is_ready(&a) && !r.is_blocked(&a));
    }
    "in_progress / status=blocked blockers: dependents blocked; blockers neither ready nor blocked"
        .into()
}

/// S-LC-003: tombstoning an unfinished (open or deferred) blocker releases
/// its dependent; tombstoned nodes leave the readiness report.
fn lc003<J: Journal>(mut s: Store<J>) -> String {
    let n = ns("work");
    s.set_appspec(Some(issue()));
    let a = task(&mut s, &n, "A open");
    let d = task(&mut s, &n, "D deferred");
    set(&mut s, &n, d, "status", json!("deferred"));
    let b = task(&mut s, &n, "B");
    let c = task(&mut s, &n, "C");
    edge(&mut s, &n, b, a, "blocks", json!({}));
    edge(&mut s, &n, c, d, "blocks", json!({}));
    let r = rep(&issue(), &s, &n);
    assert!(r.is_blocked(&b) && r.is_blocked(&c));
    tomb(&mut s, &n, a);
    tomb(&mut s, &n, d);
    let r = rep(&issue(), &s, &n);
    assert!(r.is_ready(&b) && r.is_ready(&c));
    assert!(!r.nodes.contains_key(&a) && !r.nodes.contains_key(&d));
    assert_eq!(s.get(&a).unwrap().status, "open");
    "tombstoned unfinished blocker (open and deferred) counts SATISFIED: dependents ready; \
     tombstoned nodes absent from report"
        .into()
}

/// S-LC-004: an edge to a target absent from the projection (materialized
/// only through replay; local apply rejects it) leaves the waiter blocked.
fn lc004() -> String {
    let (mut s, path) = sqlite_store("lc004", "r1");
    let n = ns("work");
    s.set_appspec(Some(issue()));
    let b = task(&mut s, &n, "B");
    let missing = NodeId::from_bytes([7; 32]);
    let err = s
        .apply(
            &n,
            vec![Mutation::edge_add(b, missing, "blocks", Props::new())],
        )
        .unwrap_err();
    assert_eq!(err.code(), "not_found");
    let mut i = edge_add_iota(
        s.clock().lamport() + 1,
        "r2",
        &n,
        EdgeId::ZERO,
        b,
        missing,
        "blocks",
        json!({}),
    );
    let eid = i.derived_edge_id();
    if let Op::EdgeAdd(e) = &mut i.op {
        e.id = eid;
    }
    inject_sqlite(&path, &n, &[i]);
    s.rebuild().unwrap();
    assert_eq!(s.get(&b).unwrap().edges_out.len(), 1);
    assert!(s.get(&missing).is_none());
    let r = rep(&issue(), &s, &n);
    assert!(r.is_blocked(&b) && !r.is_ready(&b));
    assert_eq!(blocker_nodes(&r, &b), BTreeSet::from([missing]));
    "local edge to missing target: not_found; replayed edge to missing target: waiter BLOCKED \
     (missing = unsatisfied)"
        .into()
}

/// S-LC-007 (X0 part): a blocked parent epic propagates to its child.
fn lc007() -> String {
    let (mut s, _) = sqlite_store("lc007", "r1");
    let n = ns("work");
    s.set_appspec(Some(issue()));
    let p = mk(&mut s, &n, "epic", json!({"title": "P"}));
    let a = task(&mut s, &n, "A");
    let c = task(&mut s, &n, "C child");
    edge(&mut s, &n, p, a, "blocks", json!({}));
    edge(&mut s, &n, c, p, "parent-child", json!({}));
    let r = rep(&issue(), &s, &n);
    assert!(r.is_blocked(&p));
    assert!(r.is_blocked(&c));
    let bl = &r.nodes[&c].blockers;
    assert_eq!(bl.len(), 1);
    assert_eq!(bl[0].node, p);
    assert_eq!(bl[0].role, ReadinessRole::Parent);
    assert!(r.is_ready(&a));
    close(&mut s, &n, a);
    let r = rep(&issue(), &s, &n);
    assert!(r.is_ready(&p) && r.is_ready(&c));
    "blocked parent epic blocks child via Parent role; closing the epic's blocker readies both"
        .into()
}

/// S-LC-008 (X0/X2): open evidence `supports` blocks its claim (Blocker
/// role); `cites` has no effect; tombstoned or closed evidence releases.
fn lc008() -> String {
    let (mut s, _) = sqlite_store("lc008", "r1");
    let n = ns("prov");
    s.set_appspec(Some(provenance()));
    let k = mk(&mut s, &n, "claim", json!({"statement": "K"}));
    let e = mk(&mut s, &n, "evidence", json!({"summary": "E"}));
    let src = mk(&mut s, &n, "source", json!({"title": "S"}));
    let k2 = mk(&mut s, &n, "claim", json!({"statement": "K2 cites only"}));
    edge(&mut s, &n, e, k, "supports", json!({"confidence": 0.8}));
    edge(&mut s, &n, k, src, "cites", json!({}));
    edge(&mut s, &n, k2, src, "cites", json!({}));
    let r = rep(&provenance(), &s, &n);
    assert!(r.is_blocked(&k));
    assert_eq!(r.nodes[&k].blockers[0].role, ReadinessRole::Blocker);
    assert_eq!(blocker_nodes(&r, &k), BTreeSet::from([e]));
    assert!(!r.is_ready(&e) && !r.is_ready(&src));
    assert!(r.is_ready(&k2));
    tomb(&mut s, &n, e);
    let r = rep(&provenance(), &s, &n);
    assert!(r.is_ready(&k));
    let k3 = mk(&mut s, &n, "claim", json!({"statement": "K3"}));
    let e3 = mk(&mut s, &n, "evidence", json!({"summary": "E3"}));
    edge(&mut s, &n, e3, k3, "supports", json!({"confidence": 0.5}));
    assert!(rep(&provenance(), &s, &n).is_blocked(&k3));
    close(&mut s, &n, e3);
    assert!(rep(&provenance(), &s, &n).is_ready(&k3));
    "open evidence supports -> claim blocked (Blocker role); cites inert; evidence/source never \
     candidates; tombstoned or closed evidence releases claim"
        .into()
}

/// S-LC-010: a closed blocker is satisfied, and stays satisfied once
/// tombstoned.
fn lc010() -> String {
    let (mut s, _) = sqlite_store("lc010", "r1");
    let n = ns("work");
    s.set_appspec(Some(issue()));
    let a = task(&mut s, &n, "A");
    let b = task(&mut s, &n, "B");
    edge(&mut s, &n, b, a, "blocks", json!({}));
    close(&mut s, &n, a);
    assert!(rep(&issue(), &s, &n).is_ready(&b));
    tomb(&mut s, &n, a);
    assert!(rep(&issue(), &s, &n).is_ready(&b));
    "closed blocker satisfied; closed+tombstoned blocker still satisfied".into()
}

/// S-LC-011: explicit full-ID inspection returns tombstoned nodes; a prefix
/// ignores them.
fn lc011() -> String {
    let (mut s, _) = sqlite_store("lc011", "r1");
    let n = ns("work");
    let t = task(&mut s, &n, "T");
    let live = task(&mut s, &n, "live");
    tomb(&mut s, &n, t);
    let full = t.to_hex();
    let got = pim_app::store::find_node(&s, &n, &full).expect("full id resolves");
    assert_eq!(got, t);
    assert!(s.get(&t).unwrap().tombstoned);
    let json = pim_app::node::node_json(s.get(&t).unwrap());
    assert_eq!(json["tombstoned"], json!(true));
    let e = pim_app::store::find_node(&s, &n, &full[..12]).unwrap_err();
    assert_eq!(e.code(), "not_found");
    assert_eq!(
        pim_app::store::find_node(&s, &n, &live.to_hex()[..12]).unwrap(),
        live
    );
    let e = pim_app::store::find_node(&s, &ns("other"), &full).unwrap_err();
    assert_eq!(e.code(), "not_found");
    "full id resolves tombstoned node (tombstoned=true in JSON); 12-hex prefix -> not_found; \
     wrong ns -> not_found"
        .into()
}

/// S-LC-012: guidance default views. `recall` shows only effective
/// `active`; generic list shows superseded/retired; `--open` is core status.
fn lc012() -> String {
    let (mut cx, _) = app_ctx("lc012", Some("guidance"), "rules");
    let r1 = created_id(
        &app_cmd(
            &mut cx,
            "remember",
            &[("text", "tabs"), ("scope", "global")],
        )
        .unwrap(),
    );
    let r2 = created_id(
        &app_cmd(
            &mut cx,
            "remember",
            &[("text", "spaces"), ("scope", "global"), ("supersedes", &r1)],
        )
        .unwrap(),
    );
    let r3 =
        created_id(&app_cmd(&mut cx, "remember", &[("text", "old"), ("scope", "repo")]).unwrap());
    app_cmd(&mut cx, "retire", &[("id", &r3)]).unwrap();
    let r4 =
        created_id(&app_cmd(&mut cx, "remember", &[("text", "gone"), ("scope", "repo")]).unwrap());
    node_cmd(
        &mut cx,
        NodeCommand::Rm(RmArgs {
            id: r4.clone(),
            yes: true,
            by: None,
        }),
    )
    .unwrap();
    let recall: BTreeSet<String> = node_ids(&app_cmd(&mut cx, "recall", &[]).unwrap())
        .into_iter()
        .collect();
    assert_eq!(recall, BTreeSet::from([r2.clone()]));
    assert_eq!(show(&mut cx, &r1)["effective_status"], json!("superseded"));
    let all = list(&mut cx, ListArgs::default());
    assert_eq!(all, BTreeSet::from([r1.clone(), r2.clone(), r3.clone()]));
    let retired = list(
        &mut cx,
        ListArgs {
            status: Some("retired".into()),
            ..Default::default()
        },
    );
    assert_eq!(retired, BTreeSet::from([r3.clone()]));
    let open = list(
        &mut cx,
        ListArgs {
            open: true,
            ..Default::default()
        },
    );
    assert_eq!(
        open.len(),
        3,
        "--open filters CORE status: all three are core-open"
    );
    let closed = list(
        &mut cx,
        ListArgs {
            closed: true,
            ..Default::default()
        },
    );
    assert!(closed.is_empty());
    "recall={r2 only}; node list={r1,r2,r3} (tombstoned r4 omitted); --status retired={r3}; \
     --open=3 (core), --closed=0"
        .into()
}

/// S-LC-013: historical traversal along `supersedes` reaches superseded and
/// tombstoned ancestors via live edges; after `edge rm` the link is gone
/// from traversal and only the journal holds it.
fn lc013() -> String {
    let (mut s, _) = sqlite_store("lc013", "r1");
    let n = ns("rules");
    s.set_appspec(Some(guidance()));
    let oldest = mk(&mut s, &n, "rule", json!({"text": "oldest"}));
    let old = mk(&mut s, &n, "rule", json!({"text": "old"}));
    let new = mk(&mut s, &n, "rule", json!({"text": "new"}));
    let e1 = edge(&mut s, &n, old, oldest, "supersedes", json!({}));
    let e2 = edge(&mut s, &n, new, old, "supersedes", json!({}));
    set(&mut s, &n, oldest, "status", json!("retired"));
    set(&mut s, &n, old, "status", json!("superseded"));
    tomb(&mut s, &n, oldest);
    // Follow supersedes from the active head.
    let mut chain = vec![new];
    let mut cur = new;
    while let Some(e) = s
        .get(&cur)
        .unwrap()
        .edges_out
        .iter()
        .find(|e| e.ty == "supersedes")
    {
        cur = e.to;
        chain.push(cur);
    }
    assert_eq!(chain, vec![new, old, oldest]);
    assert!(s.get(&oldest).unwrap().tombstoned);
    assert_eq!(
        AppSpec::effective_status(s.get(&old).unwrap()),
        "superseded"
    );
    let active = pim_app::node::select(
        &s,
        &n,
        &ListArgs {
            status: Some("active".into()),
            ..Default::default()
        },
    );
    assert_eq!(active.iter().map(|x| x.id).collect::<Vec<_>>(), vec![new]);
    assert_eq!(in_count(&s, &oldest), 1);
    // X4: remove the head link.
    ap(&mut s, &n, Mutation::on(new, Op::EdgeRemove { id: e2 }));
    assert!(s.get(&new).unwrap().edges_out.is_empty());
    assert_eq!(in_count(&s, &old), 0);
    let hist: Vec<String> = s
        .journal()
        .replay(&n)
        .unwrap()
        .iter()
        .filter(|i| match &i.op {
            Op::EdgeAdd(e) => e.id == e2,
            Op::EdgeRemove { id } => *id == e2,
            _ => false,
        })
        .map(|i| op_tag(&i.op))
        .collect();
    assert_eq!(hist, vec!["edge_add", "edge_remove"]);
    let _ = e1;
    "supersedes chain new->old(superseded)->oldest(retired+tombstoned) followable by live edges; \
     active view={new}; after edge rm chain broken in traversal, journal keeps add+remove"
        .into()
}

/// S-LC-014: `edge rm` drops the edge from both live indexes and stops
/// blocking; the journal keeps add+remove; no historical edge query API.
fn lc014<J: Journal>(mut s: Store<J>) -> String {
    let n = ns("work");
    s.set_appspec(Some(issue()));
    let a = task(&mut s, &n, "A");
    let b = task(&mut s, &n, "B");
    let e = edge(&mut s, &n, b, a, "blocks", json!({}));
    assert!(rep(&issue(), &s, &n).is_blocked(&b));
    assert_eq!(in_count(&s, &a), 1);
    ap(&mut s, &n, Mutation::on(b, Op::EdgeRemove { id: e }));
    assert!(s.get(&b).unwrap().edges_out.is_empty());
    assert_eq!(in_count(&s, &a), 0);
    assert!(s.projection().find_edge(&b, &e).is_none());
    assert!(rep(&issue(), &s, &n).is_ready(&b));
    let hist: Vec<String> = s
        .journal()
        .replay(&n)
        .unwrap()
        .iter()
        .filter(|i| i.target == b)
        .filter(|i| {
            matches!(&i.op, Op::EdgeAdd(x) if x.id == e)
                || matches!(&i.op, Op::EdgeRemove { id } if *id == e)
        })
        .map(|i| op_tag(&i.op))
        .collect();
    assert_eq!(hist, vec!["edge_add", "edge_remove"]);
    "removed edge absent from edges_out/edges_in/find_edge; dependent ready; journal holds \
     edge_add+edge_remove"
        .into()
}

/// S-LC-017: a tombstoned node keeps outgoing and incoming edges in the live
/// indexes.
fn lc017() -> String {
    let (mut s, _) = sqlite_store("lc017", "r1");
    let n = ns("work");
    s.set_appspec(Some(issue()));
    let t = task(&mut s, &n, "T");
    let x = task(&mut s, &n, "X");
    let y = task(&mut s, &n, "Y");
    edge(&mut s, &n, t, x, "blocks", json!({}));
    edge(&mut s, &n, y, t, "blocks", json!({}));
    tomb(&mut s, &n, t);
    assert_eq!(s.get(&t).unwrap().edges_out.len(), 1);
    assert_eq!(in_count(&s, &t), 1);
    assert_eq!(in_count(&s, &x), 1);
    assert!(rep(&issue(), &s, &n).is_ready(&y));
    "tombstoned T keeps edges_out(1) and edges_in(1); X keeps incoming from T; Y (blocked by T) ready"
        .into()
}

/// S-LC-018: a closed task with an open `blocks` dependency reports
/// blocked=true, ready=false.
fn lc018() -> String {
    let (mut s, _) = sqlite_store("lc018", "r1");
    let n = ns("work");
    s.set_appspec(Some(issue()));
    let a = task(&mut s, &n, "A");
    let b = task(&mut s, &n, "B");
    edge(&mut s, &n, b, a, "blocks", json!({}));
    close(&mut s, &n, b);
    let r = rep(&issue(), &s, &n);
    assert_eq!(r.nodes[&b].status, "closed");
    assert!(r.is_blocked(&b) && !r.is_ready(&b));
    "closed B with open dependency: status=closed blocked=true ready=false (blockers reported)"
        .into()
}

/// S-LC-019: direct `Set status=closed` leaves core open, effective closed;
/// `--closed` misses it, `--status closed` finds it; no Close event.
fn lc019() -> String {
    let (mut cx, _) = app_ctx("lc019", Some("issue"), "work");
    let t = created_id(&node_cmd(&mut cx, create_cmd("task", &["title=T"])).unwrap());
    node_cmd(
        &mut cx,
        NodeCommand::Update(UpdateArgs {
            id: t.clone(),
            sets: vec!["status=closed".into()],
            set_strs: vec![],
            status: None,
            add_labels: vec![],
            rm_labels: vec![],
            by: None,
        }),
    )
    .unwrap();
    let node = show(&mut cx, &t);
    assert_eq!(node["status"], json!("open"));
    assert_eq!(node["effective_status"], json!("closed"));
    assert!(
        list(
            &mut cx,
            ListArgs {
                closed: true,
                ..Default::default()
            }
        )
        .is_empty()
    );
    assert_eq!(
        list(
            &mut cx,
            ListArgs {
                status: Some("closed".into()),
                ..Default::default()
            }
        ),
        BTreeSet::from([t.clone()])
    );
    // Trigger side, on a core store with an on_close trigger.
    let (mut s, _) = sqlite_store("lc019-trig", "r1");
    let n = ns("work");
    s.set_appspec(Some(issue()));
    let fired = Arc::new(AtomicUsize::new(0));
    let f2 = fired.clone();
    s.on_close(move |_, _| {
        f2.fetch_add(1, Ordering::SeqCst);
        Ok(())
    });
    let a = task(&mut s, &n, "A");
    set(&mut s, &n, a, "status", json!("closed"));
    assert_eq!(fired.load(Ordering::SeqCst), 0);
    assert_eq!(AppSpec::effective_status(s.get(&a).unwrap()), "closed");
    let b = task(&mut s, &n, "B");
    close(&mut s, &n, b);
    assert_eq!(fired.load(Ordering::SeqCst), 1);
    "update --set status=closed: JSON status=open effective_status=closed; list --closed=0, \
     --status closed=1; Set fires 0 on_close, Close fires 1"
        .into()
}

/// S-LC-020: core-closed then `Set status=open`: effective stays closed.
fn lc020() -> String {
    let (mut s, _) = sqlite_store("lc020", "r1");
    let n = ns("work");
    s.set_appspec(Some(issue()));
    let t = task(&mut s, &n, "T");
    close(&mut s, &n, t);
    set(&mut s, &n, t, "status", json!("open"));
    let node = s.get(&t).unwrap();
    assert_eq!(node.status, "closed");
    assert_eq!(node.props["status"], json!("open"));
    assert_eq!(AppSpec::effective_status(node), "closed");
    "Close then Set status=open (accepted by spec): core closed, props.status=open, effective closed"
        .into()
}

/// S-LC-021: `status_ops` translation; `node reopen` restores the initial
/// status (not the pre-close status).
fn lc021() -> String {
    let (mut s, _) = sqlite_store("lc021", "r1");
    let n = ns("work");
    let t = task(&mut s, &n, "T");
    let tags = |ops: Vec<Op>| ops.iter().map(op_tag).collect::<Vec<_>>();
    assert_eq!(
        tags(pim_app::node::status_ops(
            s.get(&t).unwrap(),
            "in_progress",
            None
        )),
        vec!["set"]
    );
    assert_eq!(
        tags(pim_app::node::status_ops(
            s.get(&t).unwrap(),
            "closed",
            None
        )),
        vec!["close"]
    );
    close(&mut s, &n, t);
    assert_eq!(
        tags(pim_app::node::status_ops(
            s.get(&t).unwrap(),
            "in_progress",
            None
        )),
        vec!["set", "reopen"]
    );
    // App verbs.
    let (mut cx, _) = app_ctx("lc021-app", Some("issue"), "work");
    let id = created_id(&node_cmd(&mut cx, create_cmd("task", &["title=T"])).unwrap());
    node_cmd(
        &mut cx,
        NodeCommand::Update(UpdateArgs {
            id: id.clone(),
            sets: vec![],
            set_strs: vec![],
            status: Some("deferred".into()),
            add_labels: vec![],
            rm_labels: vec![],
            by: None,
        }),
    )
    .unwrap();
    node_cmd(
        &mut cx,
        NodeCommand::Close(CloseArgs {
            id: id.clone(),
            reason: None,
            by: None,
        }),
    )
    .unwrap();
    let c = show(&mut cx, &id);
    assert_eq!(c["status"], json!("closed"));
    assert_eq!(c["props"]["status"], json!("deferred"));
    node_cmd(
        &mut cx,
        NodeCommand::Reopen(ReopenArgs {
            id: id.clone(),
            by: None,
        }),
    )
    .unwrap();
    let o = show(&mut cx, &id);
    assert_eq!(o["status"], json!("open"));
    assert_eq!(o["effective_status"], json!("open"));
    "status_ops: open->in_progress=[set], ->closed=[close], closed->in_progress=[set,reopen]; \
     deferred->close keeps props.status=deferred; reopen yields open (initial), not deferred"
        .into()
}

/// S-LC-022: bound guidance rejects generic close/reopen (unknown_status);
/// `--raw` close succeeds and the rule becomes effective closed.
fn lc022() -> String {
    let (mut cx, _) = app_ctx("lc022", Some("guidance"), "rules");
    let r =
        created_id(&app_cmd(&mut cx, "remember", &[("text", "x"), ("scope", "global")]).unwrap());
    let close_cmd = || {
        NodeCommand::Close(CloseArgs {
            id: r.clone(),
            reason: None,
            by: None,
        })
    };
    let e = node_cmd(&mut cx, close_cmd()).unwrap_err();
    assert_eq!(e.code(), "appspec_violation");
    assert!(e.to_string().contains("unknown_status"), "{e}");
    cx.raw = true;
    node_cmd(&mut cx, close_cmd()).expect("raw close");
    let node = show(&mut cx, &r);
    assert_eq!(node["status"], json!("closed"));
    assert_eq!(node["effective_status"], json!("closed"));
    assert_eq!(node["props"]["status"], json!("active"));
    cx.raw = false;
    let e = node_cmd(
        &mut cx,
        NodeCommand::Reopen(ReopenArgs {
            id: r.clone(),
            by: None,
        }),
    )
    .unwrap_err();
    assert_eq!(e.code(), "appspec_violation");
    let recall = node_ids(&app_cmd(&mut cx, "recall", &[]).unwrap());
    assert!(recall.is_empty());
    "bound close -> appspec_violation[unknown_status]; raw close ok: status=closed, \
     props.status=active, effective closed; bound reopen rejected; recall omits it"
        .into()
}

/// S-LC-023: accepted and retracted claims both satisfy `derived-from`
/// (dependency) and `supports` (blocker).
fn lc023() -> String {
    let (mut s, _) = sqlite_store("lc023", "r1");
    let n = ns("prov");
    s.set_appspec(Some(provenance()));
    let k1 = mk(&mut s, &n, "claim", json!({"statement": "accepted"}));
    let k2 = mk(&mut s, &n, "claim", json!({"statement": "retracted"}));
    set(&mut s, &n, k1, "status", json!("accepted"));
    set(&mut s, &n, k2, "status", json!("retracted"));
    let mut deps = vec![];
    for src in [k1, k2] {
        let d = mk(&mut s, &n, "claim", json!({"statement": "derived"}));
        edge(&mut s, &n, d, src, "derived-from", json!({}));
        let sup = mk(&mut s, &n, "claim", json!({"statement": "supported"}));
        edge(&mut s, &n, src, sup, "supports", json!({"confidence": 0.5}));
        deps.push(d);
        deps.push(sup);
    }
    let r = rep(&provenance(), &s, &n);
    for d in &deps {
        assert!(r.is_ready(d), "dependent of accepted/retracted is ready");
    }
    assert!(!r.is_ready(&k1) && !r.is_ready(&k2));
    "accepted and retracted both satisfy derived-from and supports: all 4 dependents ready; \
     accepted/retracted themselves not candidates"
        .into()
}

/// S-LC-024: the Node facade `query({status})` filters CORE status while
/// the shared `node list --status` filters EFFECTIVE status.
fn lc024() -> String {
    let path = scratch("lc024").join("facade.db");
    let mut f = pim_node::Facade::open(path.to_str().unwrap(), Some("probe-r1"), Some("local"))
        .expect("facade");
    let id = f
        .create("task", Some(&json!({"title": "T", "status": "open"})), None)
        .unwrap();
    f.apply(
        &json!([{"target": id, "op": {"op": "set", "field": "status", "value": "closed"}}]),
        None,
    )
    .unwrap();
    let q_closed = f.query(Some(&json!({"status": "closed"})), None).unwrap();
    let q_open = f.query(Some(&json!({"status": "open"})), None).unwrap();
    assert_eq!(q_closed.as_array().unwrap().len(), 0);
    assert_eq!(q_open.as_array().unwrap().len(), 1);
    drop(f);
    let s = Store::open(SqliteJournal::open(&path).unwrap(), ReplicaId::new("r2")).unwrap();
    let n = ns("local");
    let eff = pim_app::node::select(
        &s,
        &n,
        &ListArgs {
            status: Some("closed".into()),
            ..Default::default()
        },
    );
    let core = pim_app::node::select(
        &s,
        &n,
        &ListArgs {
            closed: true,
            ..Default::default()
        },
    );
    assert_eq!(eff.len(), 1);
    assert_eq!(core.len(), 0);
    "facade query{status:closed}=0, {status:open}=1 (core); node list --status closed=1 \
     (effective), --closed=0"
        .into()
}

/// Shared cross-namespace world for S-LC-025/026/027 and S-EI-015.
struct XWorld {
    t: NodeId,
    k: NodeId,
    e: EdgeId,
}

fn xworld<J: Journal>(s: &mut Store<J>) -> XWorld {
    let work = ns("work");
    let prov = ns("prov");
    s.set_appspec(Some(provenance()));
    let k = mk(s, &prov, "claim", json!({"statement": "K"}));
    set(s, &prov, k, "status", json!("accepted"));
    s.set_appspec(Some(issue()));
    let t = task(s, &work, "T");
    let e = edge(s, &work, t, k, "blocks", json!({}));
    s.set_appspec(None);
    XWorld { t, k, e }
}

/// S-LC-025: issue task `blocks` -> accepted provenance claim in another
/// namespace is unsatisfied under the issue spec.
fn lc025() -> String {
    let (mut s, _) = sqlite_store("lc025", "r1");
    let w = xworld(&mut s);
    let work = ns("work");
    let r = rep(&issue(), &s, &work);
    assert!(r.is_blocked(&w.t));
    assert_eq!(blocker_nodes(&r, &w.t), BTreeSet::from([w.k]));
    // The same projection interpreted with the provenance spec.
    let rp = rep(&provenance(), &s, &work);
    assert!(!rp.is_blocked(&w.t) && !rp.is_ready(&w.t));
    "issue spec: T blocked by accepted claim K (accepted not in issue done_statuses); provenance \
     spec over ns work: `blocks` has no role, T neither blocked nor ready"
        .into()
}

/// S-LC-026: the cross-namespace edge viewed through a tenant handle: the
/// target is missing, the waiter stays blocked, no foreign node is visible.
fn lc026() -> String {
    // SQLite central + tenant.
    let (mut s, path) = sqlite_store("lc026-sqlite", "r1");
    let w = xworld(&mut s);
    drop(s);
    let tenant = SqliteJournal::open_tenant(&path, ns("work")).unwrap();
    let ts = Store::open(tenant, ReplicaId::new("r1")).unwrap();
    // Git central + tenant.
    let (mut g, gpath) = git_store("lc026-git", "r1");
    let gw = xworld(&mut g);
    drop(g);
    let gt = GitJournal::central(&gpath)
        .unwrap()
        .into_tenant(ns("work"))
        .unwrap();
    let gs = Store::open(gt, ReplicaId::new("r1")).unwrap();
    assert_eq!(w.t, gw.t);
    for (name, proj) in [("sqlite", ts.projection()), ("git", gs.projection())] {
        assert!(proj.get(&w.k).is_none(), "{name}: foreign claim invisible");
        assert_eq!(proj.get(&w.t).unwrap().edges_out[0].to, w.k);
        assert_eq!(proj.len(), 1, "{name}: only the work node");
        let r = readiness(&issue(), proj, &ns("work"));
        assert!(r.is_blocked(&w.t));
        assert_eq!(blocker_nodes(&r, &w.t), BTreeSet::from([w.k]));
    }
    "sqlite+git tenant(work): claim K absent, T keeps edge to K, T blocked (missing=unsatisfied); \
     projection holds 1 node"
        .into()
}

/// S-LC-027: a tenant handle never reaches another tenant's nodes through
/// inspection, traversal or history.
fn lc027() -> String {
    let (mut s, path) = sqlite_store("lc027", "r1");
    let w = xworld(&mut s);
    drop(s);
    let prov_t = SqliteJournal::open_tenant(&path, ns("prov")).unwrap();
    let ps = Store::open(prov_t, ReplicaId::new("r1")).unwrap();
    assert!(ps.get(&w.t).is_none());
    assert_eq!(
        in_count(&ps, &w.k),
        0,
        "incoming cross-ns edge invisible to target tenant"
    );
    let e = pim_app::store::find_node(&ps, &ns("work"), &w.t.to_hex()).unwrap_err();
    assert_eq!(e.code(), "not_found");
    let e = ps.journal().replay(&ns("work")).unwrap_err();
    assert_eq!(e.code(), "invalid_args");
    let mut work_t = SqliteJournal::open_tenant(&path, ns("work")).unwrap();
    let foreign = iota(99, "x", &ns("prov"), w.k, Op::Comment { body: "x".into() });
    let e = work_t.append(&ns("prov"), &[foreign]).unwrap_err();
    assert_eq!(e.code(), "invalid_args");
    // Unrestricted view sees the incoming edge.
    let full = Store::open(SqliteJournal::open(&path).unwrap(), ReplicaId::new("r1")).unwrap();
    assert_eq!(in_count(&full, &w.k), 1);
    "tenant(prov): T invisible, K has 0 incoming (unrestricted: 1), full-id lookup of T not_found, \
     replay(work) and append(prov via work tenant) -> invalid_args"
        .into()
}

/// S-LC-028: an unbound namespace has no `ready` verb; generic list shows
/// any kind.
fn lc028() -> String {
    let (mut cx, _) = app_ctx("lc028", None, "raw1");
    let a = created_id(&node_cmd(&mut cx, create_cmd("anything", &["title=a"])).unwrap());
    let b = created_id(
        &node_cmd(&mut cx, create_cmd("task", &["title=b", "status=deferred"])).unwrap(),
    );
    let e = app_cmd(&mut cx, "ready", &[]).unwrap_err();
    assert_eq!(e.code(), "invalid_args");
    let all = list(&mut cx, ListArgs::default());
    assert_eq!(all, BTreeSet::from([a.clone(), b.clone()]));
    let n = show(&mut cx, &a);
    assert!(
        n["props"].get("status").is_none(),
        "no initial status injected unbound"
    );
    "unbound ns: `ready` -> invalid_args (no such verb); any kind accepted; list shows all; no \
     status prop injected"
        .into()
}

/// S-LC-029: a local Close fires `on_close`; the same closure arriving via
/// git sync + rebuild fires nothing.
fn lc029() -> String {
    let dir = scratch("lc029");
    let remote = dir.join("remote.git");
    GitJournal::init_bare(&remote).unwrap();
    let remote = remote.to_str().unwrap().to_string();
    let mut a = Store::new(
        GitJournal::init_bare(dir.join("a.git")).unwrap(),
        ReplicaId::new("a"),
    );
    let mut b = Store::new(
        GitJournal::init_bare(dir.join("b.git")).unwrap(),
        ReplicaId::new("b"),
    );
    for s in [&mut a, &mut b] {
        s.on_close(|_, _| Ok(()));
    }
    let sync = |s: &mut Store<GitJournal>| {
        let mut h = GitJournal::open(s.journal().repo().git_dir()).unwrap();
        h.sync(&remote).unwrap();
        s.rebuild().unwrap();
    };
    let n = ns("work");
    let t = task(&mut a, &n, "T");
    sync(&mut a);
    sync(&mut b);
    assert!(b.get(&t).is_some());
    close(&mut b, &n, t);
    assert_eq!(b.triggers_dispatched(), 1);
    sync(&mut b);
    sync(&mut a);
    assert!(!a.get(&t).unwrap().is_open());
    assert_eq!(a.triggers_dispatched(), 0);
    a.rebuild().unwrap();
    assert_eq!(a.triggers_dispatched(), 0);
    assert_eq!(a.projection(), b.projection());
    "git: local Close on b dispatches 1; a receives it via sync+rebuild: 0 dispatched, node closed, \
     projections equal"
        .into()
}

/// S-LC-030: cold rebuild equals live projection; no triggers; refs inert.
fn lc030<J: Journal>(mut s: Store<J>, reopen: impl Fn() -> J, label: &str) -> String {
    let n = ns("work");
    let ghost = scratch(&format!("lc030-ghost-{label}")).join("never-created.txt");
    let a = task(&mut s, &n, "closed");
    let b = task(&mut s, &n, "tomb");
    let c = task(&mut s, &n, "edge owner");
    let e = edge(&mut s, &n, c, a, "blocks", json!({"w": 1}));
    close(&mut s, &n, a);
    tomb(&mut s, &n, b);
    ap(&mut s, &n, Mutation::on(c, Op::EdgeRemove { id: e }));
    ap(
        &mut s,
        &n,
        Mutation::ref_add(
            c,
            RefKind::Path,
            ghost.to_str().unwrap(),
            Some("source".into()),
        ),
    );
    ap(
        &mut s,
        &n,
        Mutation::ref_add(c, RefKind::Url, "https://invalid.example/pim-probe", None),
    );
    let live = s.projection().clone();
    s.rebuild().unwrap();
    assert_eq!(s.projection(), &live);
    let mut fresh = Store::new(reopen(), ReplicaId::new("r9"));
    let fired = Arc::new(AtomicUsize::new(0));
    let f2 = fired.clone();
    fresh.on_close(move |_, _| {
        f2.fetch_add(1, Ordering::SeqCst);
        Ok(())
    });
    fresh.rebuild().unwrap();
    assert_eq!(fresh.projection(), &live);
    assert_eq!(fired.load(Ordering::SeqCst), 0);
    assert_eq!(fresh.triggers_dispatched(), 0);
    assert_eq!(fresh.get(&c).unwrap().refs.len(), 2);
    assert!(!ghost.exists());
    format!(
        "{label}: rebuild==live and fresh-handle rebuild==live (closed, tombstoned, removed-edge, \
         2 refs); 0 triggers; path ref target never created"
    )
}

/// S-LC-035: concurrent Close/Reopen at equal lamport: LWW by stamp
/// (replica tiebreak); both replicas converge.
fn lc035() -> String {
    let mut p = Pair::new("lc035", None);
    let n = ns("work");
    let t1 = task(&mut p.a, &n, "t1");
    let t2 = task(&mut p.a, &n, "t2");
    close(&mut p.a, &n, t2);
    p.sync();
    let l = p.a.clock().lamport();
    assert_eq!(l, p.b.clock().lamport());
    // t1: a closes, b reopens (same lamport l+1); t2 (closed): a reopens, b closes.
    close(&mut p.a, &n, t1);
    ap(&mut p.b, &n, Mutation::on(t1, Op::Reopen));
    ap(&mut p.a, &n, Mutation::on(t2, Op::Reopen));
    close(&mut p.b, &n, t2);
    p.sync();
    assert_eq!(p.a.projection(), p.b.projection());
    let st = |id| p.a.get(&id).unwrap().status.clone();
    assert_eq!(st(t1), "open", "b's Reopen (l+1,b) beats a's Close (l+1,a)");
    assert_eq!(st(t2), "closed", "b's Close beats a's Reopen");
    "equal-lamport Close vs Reopen: replica 'b' wins both ways (t1 open, t2 closed); replicas \
     converge"
        .into()
}

/// S-LC-039: every non-create op on a tombstoned node is rejected locally,
/// as is a new edge into it.
fn lc039() -> String {
    let (mut s, _) = sqlite_store("lc039", "r1");
    let n = ns("work");
    let t = task(&mut s, &n, "T");
    let o = task(&mut s, &n, "O");
    let e = edge(&mut s, &n, t, o, "related", json!({}));
    ap(
        &mut s,
        &n,
        Mutation::ref_add(t, RefKind::Url, "https://x.invalid", None),
    );
    let rid = s.get(&t).unwrap().refs[0].id;
    tomb(&mut s, &n, t);
    let before = s.journal().replay(&n).unwrap().len();
    let ops = vec![
        Op::Set {
            field: "x".into(),
            value: json!(1),
        },
        Op::Close { reason: None },
        Op::Reopen,
        Op::Tombstone,
        Op::LabelAdd { label: "l".into() },
        Op::LabelRemove { label: "l".into() },
        Op::Comment { body: "c".into() },
        Op::GateResolve {
            by: ActorId::new("x"),
        },
        Op::EdgeRemove { id: e },
        Op::RefRemove { id: rid },
        Op::EdgeAdd(Edge {
            id: EdgeId::ZERO,
            from: t,
            to: o,
            ty: "related".into(),
            props: Props::new(),
        }),
        Op::RefAdd(pim_core::ExternalRef {
            id: pim_core::RefId::ZERO,
            kind: RefKind::Url,
            target: "https://y.invalid".into(),
            role: None,
        }),
    ];
    let mut tags = vec![];
    for op in ops {
        tags.push(op_tag(&op));
        let err = s.apply(&n, vec![Mutation::on(t, op)]).unwrap_err();
        assert_eq!(err.code(), "conflict");
    }
    let err = s
        .apply(&n, vec![Mutation::edge_add(o, t, "related", Props::new())])
        .unwrap_err();
    assert_eq!(err.code(), "conflict");
    assert_eq!(s.journal().replay(&n).unwrap().len(), before);
    format!(
        "tombstoned node: all {} ops rejected with conflict ({}) plus incoming edge_add; journal \
         unchanged",
        tags.len(),
        tags.join(",")
    )
}

/// S-LC-040: authorized journal replay lists every iota of tombstoned nodes
/// and removed edges; nothing dereferences refs.
fn lc040() -> String {
    let (mut s, _) = sqlite_store("lc040", "r1");
    let n = ns("work");
    let t = task(&mut s, &n, "T");
    let o = task(&mut s, &n, "O");
    let e = edge(&mut s, &n, t, o, "blocks", json!({}));
    let missing = std::path::Path::new("/nonexistent/pim-probe");
    assert!(!missing.exists(), "ref target must not exist for this case");
    ap(
        &mut s,
        &n,
        Mutation::ref_add(t, RefKind::Path, "/nonexistent/pim-probe", None),
    );
    ap(&mut s, &n, Mutation::on(t, Op::EdgeRemove { id: e }));
    tomb(&mut s, &n, t);
    let tags: Vec<String> = s
        .journal()
        .replay(&n)
        .unwrap()
        .iter()
        .filter(|i| i.target == t)
        .map(|i| op_tag(&i.op))
        .collect();
    assert_eq!(
        tags,
        vec!["create", "edge_add", "ref_add", "edge_remove", "tombstone"]
    );
    // R5.1-C7: what is asserted is that replay succeeds although the ref
    // target does not exist (so replay does not REQUIRE resolution). That a
    // dereference was never ATTEMPTED is not observable here and is not claimed.
    assert!(!missing.exists());
    format!(
        "journal replay for tombstoned T: [{}]; replay succeeds with a ref to a nonexistent \
         path (dereference attempt not asserted)",
        tags.join(",")
    )
}

/// S-LC-041: no untombstone/restore/edge-update op exists.
fn lc041() -> String {
    for tag in [
        "untombstone",
        "restore",
        "undelete",
        "edge_update",
        "exclude",
    ] {
        let r: Result<Op, _> = serde_json::from_value(json!({ "op": tag }));
        assert!(r.is_err(), "{tag} must not parse");
    }
    let (mut s, _) = sqlite_store("lc041", "r1");
    let n = ns("work");
    let t = task(&mut s, &n, "T");
    tomb(&mut s, &n, t);
    let e = s.apply(&n, vec![Mutation::on(t, Op::Reopen)]).unwrap_err();
    assert_eq!(e.code(), "conflict");
    assert!(s.get(&t).unwrap().tombstoned);
    "Op has no untombstone/restore/undelete/edge_update/exclude variant (serde rejects); Reopen on \
     tombstoned -> conflict"
        .into()
}

/// S-LC-042: `waits-for` waiter with one tombstoned unfinished child and one
/// open child: the tombstoned child counts satisfied.
fn lc042() -> String {
    let (mut s, _) = sqlite_store("lc042", "r1");
    let n = ns("work");
    s.set_appspec(Some(issue()));
    let ep = mk(&mut s, &n, "epic", json!({"title": "E"}));
    let w = task(&mut s, &n, "W");
    let c1 = task(&mut s, &n, "C1");
    let c2 = task(&mut s, &n, "C2");
    edge(&mut s, &n, c1, ep, "parent-child", json!({}));
    edge(&mut s, &n, c2, ep, "parent-child", json!({}));
    edge(&mut s, &n, w, ep, "waits-for", json!({}));
    let r = rep(&issue(), &s, &n);
    assert_eq!(blocker_nodes(&r, &w), BTreeSet::from([c1, c2]));
    assert!(
        r.nodes[&w]
            .blockers
            .iter()
            .all(|b| b.role == ReadinessRole::Children)
    );
    tomb(&mut s, &n, c1);
    let r = rep(&issue(), &s, &n);
    assert_eq!(blocker_nodes(&r, &w), BTreeSet::from([c2]));
    close(&mut s, &n, c2);
    assert!(rep(&issue(), &s, &n).is_ready(&w));
    "waits-for W blocked by children {C1,C2}; tombstone unfinished C1 -> only C2 blocks; close C2 -> \
     W ready"
        .into()
}

/// S-LC-043: gate never a candidate; open gate blocks; GateResolve (or
/// Close) satisfies.
fn lc043() -> String {
    let (mut s, _) = sqlite_store("lc043", "r1");
    let n = ns("work");
    s.set_appspec(Some(issue()));
    let g = mk(&mut s, &n, "gate", json!({"title": "G"}));
    let t = task(&mut s, &n, "T");
    edge(&mut s, &n, t, g, "blocks", json!({}));
    let r = rep(&issue(), &s, &n);
    assert!(r.is_blocked(&t));
    assert!(!r.is_ready(&g) && !r.is_blocked(&g));
    ap(
        &mut s,
        &n,
        Mutation::on(
            g,
            Op::GateResolve {
                by: ActorId::new("op"),
            },
        ),
    );
    let r = rep(&issue(), &s, &n);
    assert!(r.is_ready(&t));
    assert_eq!(s.get(&g).unwrap().status, "open");
    assert!(!r.is_ready(&g));
    let g2 = mk(&mut s, &n, "gate", json!({"title": "G2"}));
    let t2 = task(&mut s, &n, "T2");
    edge(&mut s, &n, t2, g2, "blocks", json!({}));
    close(&mut s, &n, g2);
    assert!(rep(&issue(), &s, &n).is_ready(&t2));
    "open gate blocks T, gate never ready; GateResolve -> T ready (gate stays core open, still not \
     candidate); Close(gate) also satisfies"
        .into()
}

/// S-LC-044: a Set on a node tombstoned concurrently by another replica
/// materializes after sync (fold does not re-validate).
fn lc044() -> String {
    let mut p = Pair::new("lc044", Some(issue()));
    let n = ns("work");
    let x = task(&mut p.a, &n, "X");
    p.sync();
    tomb(&mut p.a, &n, x);
    set(&mut p.b, &n, x, "title", json!("edited on b"));
    p.sync();
    assert_eq!(p.a.projection(), p.b.projection());
    let node = p.a.get(&x).unwrap();
    assert!(node.tombstoned);
    assert_eq!(node.props["title"], json!("edited on b"));
    let e =
        p.a.apply(
            &n,
            vec![Mutation::on(
                x,
                Op::Set {
                    field: "title".into(),
                    value: json!("again"),
                },
            )],
        )
        .unwrap_err();
    assert_eq!(e.code(), "conflict");
    "concurrent Tombstone(a) + Set(b): merged node tombstoned AND carries b's title; further local \
     Set rejected"
        .into()
}

/// S-LC-045: a parent-child cycle formed by merge is reported in `cycles`.
fn lc045() -> String {
    // Two merged 2-node parent-child cycles. In each, one epic ("P") is
    // also blocked by an open task Z. Pair A: P has the LOWER id of the
    // pair; pair B: P has the HIGHER id. Readiness walks nodes in id order
    // with a shared memo, so the walk enters each cycle at its lower id.
    let mut p = Pair::new("lc045", Some(issue()));
    let n = ns("work");
    let z = task(&mut p.a, &n, "Z open blocker");
    let mut pairs = vec![];
    for tag in ["A", "B"] {
        let u = mk(&mut p.a, &n, "epic", json!({ "title": format!("{tag}1") }));
        let v = mk(&mut p.a, &n, "epic", json!({ "title": format!("{tag}2") }));
        let (lo, hi) = if u < v { (u, v) } else { (v, u) };
        // (blocked parent, child)
        pairs.push(if tag == "A" { (lo, hi) } else { (hi, lo) });
    }
    for &(par, _) in &pairs {
        edge(&mut p.a, &n, par, z, "blocks", json!({}));
    }
    p.sync();
    for &(par, child) in &pairs {
        edge(&mut p.a, &n, child, par, "parent-child", json!({}));
        edge(&mut p.b, &n, par, child, "parent-child", json!({}));
    }
    p.sync();
    assert_eq!(p.a.projection(), p.b.projection());
    let r = rep(&issue(), &p.a, &n);
    let (pa, ca) = pairs[0];
    let (pb, cb) = pairs[1];
    // Both parents are directly blocked by Z.
    assert!(r.is_blocked(&pa) && r.is_blocked(&pb));
    // Pair A (walk enters at the blocked parent): the child is NOT blocked
    // and is reported ready although its parent is blocked.
    assert!(!r.is_blocked(&ca) && r.is_ready(&ca));
    // Pair B (walk enters at the child): the child IS blocked via Parent.
    assert!(r.is_blocked(&cb) && !r.is_ready(&cb));
    assert_eq!(r.nodes[&cb].blockers[0].role, ReadinessRole::Parent);
    // Only the re-entered node of each cycle is listed, not every member.
    assert_eq!(r.cycles, BTreeSet::from([pa, cb]));
    let e =
        p.a.apply(
            &n,
            vec![Mutation::edge_add(ca, pa, "parent-child", Props::new())],
        )
        .unwrap_err();
    assert_eq!(e.code(), "conflict");
    "two merged parent-child cycles, parent blocked by Z in each: cycles lists 1 node per cycle \
     (2 of 4 members); child whose id sorts AFTER the blocked parent is READY (not blocked), child \
     whose id sorts first is blocked via Parent -> id-order-dependent readiness; replicas converge; \
     new local parent-child into the cycle rejected"
        .into()
}

// --------------------------------------------------------- edge identity

/// S-EI-002: public apply ignores a supplied edge id/from and derives a
/// fresh identity with from = target.
fn ei002() -> String {
    let (mut s, _) = sqlite_store("ei002", "r1");
    let n = ns("work");
    let a = task(&mut s, &n, "A");
    let b = task(&mut s, &n, "B");
    let c = task(&mut s, &n, "C");
    let bogus = EdgeId::from_bytes([5; 32]);
    ap(
        &mut s,
        &n,
        Mutation::on(
            a,
            Op::EdgeAdd(Edge {
                id: bogus,
                from: c,
                to: b,
                ty: "blocks".into(),
                props: Props::new(),
            }),
        ),
    );
    let e = s.get(&a).unwrap().edges_out[0].clone();
    assert_ne!(e.id, bogus);
    assert_eq!(e.from, a);
    let last = s.journal().replay(&n).unwrap().pop().unwrap();
    assert_eq!(last.derived_edge_id(), e.id);
    assert!(s.get(&c).unwrap().edges_out.is_empty());
    "supplied id and from ignored: stored id = derived from journal iota, from = target".into()
}

/// S-EI-003: replay of a newer same-ID EdgeAdd after removal restores
/// presence and replaces props wholesale.
fn ei003() -> String {
    let (mut s, path) = sqlite_store("ei003", "r1");
    let n = ns("work");
    let a = task(&mut s, &n, "A");
    let b = task(&mut s, &n, "B");
    let e = edge(&mut s, &n, a, b, "blocks", json!({"w": 1, "note": "x"}));
    ap(&mut s, &n, Mutation::on(a, Op::EdgeRemove { id: e }));
    assert!(s.get(&a).unwrap().edges_out.is_empty());
    let l = s.clock().lamport() + 1;
    inject_sqlite(
        &path,
        &n,
        &[edge_add_iota(
            l,
            "r2",
            &n,
            e,
            a,
            b,
            "blocks",
            json!({"w": 2}),
        )],
    );
    s.rebuild().unwrap();
    let edges = &s.get(&a).unwrap().edges_out;
    assert_eq!(edges.len(), 1);
    assert_eq!(edges[0].id, e);
    assert_eq!(edges[0].props, props(json!({"w": 2})));
    assert_eq!(in_count(&s, &b), 1);
    "newer same-ID EdgeAdd replayed after remove: edge present again with same id, props replaced \
     wholesale ({w:1,note:x} -> {w:2})"
        .into()
}

/// S-EI-004: replay of a same-ID EdgeAdd with a CHANGED `to`. Measures the
/// incoming index of the old destination and fold-order dependence.
fn ei004() -> String {
    let (mut s, path) = sqlite_store("ei004", "r1");
    let n = ns("prov");
    s.set_appspec(Some(provenance()));
    let k1 = mk(&mut s, &n, "claim", json!({"statement": "K1 old dest"}));
    let k2 = mk(&mut s, &n, "claim", json!({"statement": "K2 new dest"}));
    let ev = mk(&mut s, &n, "evidence", json!({"summary": "E"}));
    let e = edge(&mut s, &n, ev, k1, "supports", json!({"confidence": 0.5}));
    let l = s.clock().lamport() + 1;
    let repl = edge_add_iota(
        l,
        "r2",
        &n,
        e,
        ev,
        k2,
        "supports",
        json!({"confidence": 0.5}),
    );
    inject_sqlite(&path, &n, std::slice::from_ref(&repl));
    s.rebuild().unwrap();
    let out = &s.get(&ev).unwrap().edges_out;
    assert_eq!(out.len(), 1);
    assert_eq!(out[0].to, k2);
    let into_k2: Vec<Edge> = s.projection().edges_in(&k2).cloned().collect();
    let into_k1: Vec<Edge> = s.projection().edges_in(&k1).cloned().collect();
    assert_eq!(into_k2.len(), 1);
    // MEASURED: the old destination keeps an index entry that resolves to
    // the replaced edge, whose `to` is now K2 (stale incoming entry).
    assert_eq!(into_k1.len(), 1, "stale incoming entry on old destination");
    assert_eq!(into_k1[0].to, k2);
    // Consequence: readiness (Blocker role reads edges_in) still blocks K1.
    let r = rep(&provenance(), &s, &n);
    assert!(r.is_blocked(&k1), "K1 blocked through the stale entry");
    assert!(r.is_blocked(&k2));
    // Fold-order dependence: fold the same iota set in two orders.
    let all = s.journal().replay(&n).unwrap();
    let orig = all
        .iter()
        .find(|i| matches!(&i.op, Op::EdgeAdd(x) if x.id == e && x.to == k1))
        .unwrap()
        .clone();
    let base: Vec<&Iota> = all
        .iter()
        .filter(|i| !matches!(&i.op, Op::EdgeAdd(x) if x.id == e))
        .collect();
    let fold = |order: &[&Iota]| {
        let mut p = Projection::new();
        for i in &base {
            p.fold(i, &MergeTable::new());
        }
        for i in order {
            p.fold(i, &MergeTable::new());
        }
        p
    };
    let p1 = fold(&[&orig, &repl]);
    let p2 = fold(&[&repl, &orig]);
    let stale1 = p1.edges_in(&k1).count();
    let stale2 = p2.edges_in(&k1).count();
    assert_eq!((stale1, stale2), (1, 0));
    assert_ne!(p1, p2, "projection depends on fold order");
    assert_eq!(p1.get(&ev), p2.get(&ev), "nodes themselves agree");
    "CONFIRMED stale entry: after same-ID EdgeAdd E->K1 replaced by E->K2, edges_in(K1) yields 1 \
     edge whose to=K2; readiness still blocks K1 via it; fold order orig->repl gives stale=1, \
     repl->orig gives 0 -> projections differ (order-dependent)"
        .into()
}

/// S-EI-005: two parallel `supports` edges (same from/type/to) stay distinct
/// and individually removable.
fn ei005() -> String {
    let (mut s, _) = sqlite_store("ei005", "r1");
    let n = ns("prov");
    s.set_appspec(Some(provenance()));
    let k = mk(&mut s, &n, "claim", json!({"statement": "K"}));
    let ev = mk(&mut s, &n, "evidence", json!({"summary": "E"}));
    let e1 = edge(&mut s, &n, ev, k, "supports", json!({"confidence": 0.9}));
    let e2 = edge(&mut s, &n, ev, k, "supports", json!({"confidence": 0.4}));
    assert_ne!(e1, e2);
    assert_eq!(in_count(&s, &k), 2);
    ap(&mut s, &n, Mutation::on(ev, Op::EdgeRemove { id: e1 }));
    let out = &s.get(&ev).unwrap().edges_out;
    assert_eq!(out.len(), 1);
    assert_eq!(out[0].id, e2);
    assert_eq!(out[0].props["confidence"], json!(0.4));
    assert!(rep(&provenance(), &s, &n).is_blocked(&k));
    "two supports E->K (0.9, 0.4) get distinct ids, 2 incoming; removing the first leaves the 0.4 \
     edge; K still blocked"
        .into()
}

/// S-EI-007: concurrent edits of two different edge props via same-ID
/// EdgeAdd: whole-map LWW loses one; node props merge per field.
fn ei007() -> String {
    let (mut s, path) = sqlite_store("ei007", "r1");
    let n = ns("work");
    let a = task(&mut s, &n, "A");
    let b = task(&mut s, &n, "B");
    let e = edge(&mut s, &n, a, b, "related", json!({"p": 1, "q": 1}));
    let l = s.clock().lamport() + 1;
    inject_sqlite(
        &path,
        &n,
        &[
            edge_add_iota(l, "ra", &n, e, a, b, "related", json!({"p": 2, "q": 1})),
            edge_add_iota(l, "rb", &n, e, a, b, "related", json!({"p": 1, "q": 2})),
            iota(
                l + 1,
                "ra",
                &n,
                b,
                Op::Set {
                    field: "p".into(),
                    value: json!(2),
                },
            ),
            iota(
                l + 1,
                "rb",
                &n,
                b,
                Op::Set {
                    field: "q".into(),
                    value: json!(2),
                },
            ),
        ],
    );
    s.rebuild().unwrap();
    let ed = &s.get(&a).unwrap().edges_out[0];
    assert_eq!(
        ed.props,
        props(json!({"p": 1, "q": 2})),
        "rb's whole map wins; ra's p=2 lost"
    );
    let node = s.get(&b).unwrap();
    assert_eq!(node.props["p"], json!(2));
    assert_eq!(node.props["q"], json!(2));
    "edge: concurrent same-ID adds {p:2,q:1}@ra and {p:1,q:2}@rb -> {p:1,q:2} (ra's p lost); node: \
     concurrent Set p@ra, q@rb -> both kept"
        .into()
}

/// S-EI-010: concurrent "replacement" (remove + fresh add) on two replicas
/// yields parallel edges under the current fresh-id strategy.
fn ei010() -> String {
    let mut p = Pair::new("ei010", Some(issue()));
    let n = ns("work");
    let t = task(&mut p.a, &n, "T");
    let a = task(&mut p.a, &n, "A");
    let a2 = task(&mut p.a, &n, "A2");
    let e = edge(&mut p.a, &n, t, a, "blocks", json!({}));
    p.sync();
    for (s, tag) in [(&mut p.a, "a"), (&mut p.b, "b")] {
        s.apply(
            &n,
            vec![
                Mutation::on(t, Op::EdgeRemove { id: e }),
                Mutation::edge_add(t, a2, "blocks", props(json!({"by": tag}))),
            ],
        )
        .unwrap();
    }
    p.sync();
    assert_eq!(p.a.projection(), p.b.projection());
    let out = &p.a.get(&t).unwrap().edges_out;
    assert_eq!(out.len(), 2);
    assert!(out.iter().all(|x| x.to == a2 && x.id != e));
    assert_ne!(out[0].id, out[1].id);
    assert_eq!(in_count(&p.a, &a2), 2);
    "concurrent remove(e)+add(T->A2) on a and b: merged has 2 parallel T->A2 edges (distinct fresh \
     ids), e gone; replicas converge"
        .into()
}

/// S-EI-013: edge add concurrent with tombstone of its endpoint: local
/// reject vs replay materializes.
fn ei013() -> String {
    let mut p = Pair::new("ei013", Some(issue()));
    let n = ns("work");
    let x = task(&mut p.a, &n, "X");
    let m = task(&mut p.a, &n, "M");
    p.sync();
    tomb(&mut p.a, &n, x);
    let e = edge(&mut p.b, &n, m, x, "blocks", json!({}));
    p.sync();
    assert_eq!(p.a.projection(), p.b.projection());
    assert!(p.a.get(&x).unwrap().tombstoned);
    assert!(p.a.projection().find_edge(&m, &e).is_some());
    assert_eq!(in_count(&p.a, &x), 1);
    assert!(rep(&issue(), &p.a, &n).is_ready(&m));
    let err =
        p.a.apply(&n, vec![Mutation::edge_add(m, x, "related", Props::new())])
            .unwrap_err();
    assert_eq!(err.code(), "conflict");
    "tombstone(X)@a || edge M->X@b: merged edge into tombstoned X materializes (edges_in(X)=1), M \
     ready; new local edge into X rejected"
        .into()
}

/// S-EI-015: cross-namespace edge identity is the same in unrestricted and
/// source-tenant views; the target tenant sees no incoming edge.
fn ei015() -> String {
    let (mut s, path) = sqlite_store("ei015", "r1");
    let w = xworld(&mut s);
    let full_edge = s.projection().find_edge(&w.t, &w.e).unwrap().clone();
    drop(s);
    let ws = Store::open(
        SqliteJournal::open_tenant(&path, ns("work")).unwrap(),
        ReplicaId::new("r1"),
    )
    .unwrap();
    let tenant_edge = ws.projection().find_edge(&w.t, &w.e).unwrap().clone();
    assert_eq!(full_edge, tenant_edge);
    let add = ws
        .journal()
        .replay(&ns("work"))
        .unwrap()
        .into_iter()
        .find(|i| matches!(&i.op, Op::EdgeAdd(x) if x.id == w.e))
        .unwrap();
    assert_eq!(add.derived_edge_id(), w.e);
    let ps = Store::open(
        SqliteJournal::open_tenant(&path, ns("prov")).unwrap(),
        ReplicaId::new("r1"),
    )
    .unwrap();
    assert_eq!(in_count(&ps, &w.k), 0);
    "cross-ns edge T(work)->K(prov): same id+payload in unrestricted and work-tenant views; id \
     recomputable inside the tenant; prov tenant sees no incoming edge"
        .into()
}

/// S-EI-017: two replicas each add a non-cyclic `blocks` edge; the merge
/// forms a dependency cycle. Measures what readiness reports.
fn ei017() -> String {
    let mut p = Pair::new("ei017", Some(issue()));
    let n = ns("work");
    let a = task(&mut p.a, &n, "A");
    let b = task(&mut p.a, &n, "B");
    p.sync();
    edge(&mut p.a, &n, a, b, "blocks", json!({}));
    edge(&mut p.b, &n, b, a, "blocks", json!({}));
    p.sync();
    let r = rep(&issue(), &p.a, &n);
    assert!(r.is_blocked(&a) && r.is_blocked(&b));
    assert_eq!(blocker_nodes(&r, &a), BTreeSet::from([b]));
    assert_eq!(blocker_nodes(&r, &b), BTreeSet::from([a]));
    assert!(
        r.cycles.is_empty(),
        "dependency-role cycles are not listed in `cycles` (only Parent recursion)"
    );
    "merged blocks cycle A<->B: both blocked by each other (deadlock); report.cycles EMPTY \
     (cycles only tracks parent propagation)"
        .into()
}

/// S-EI-018: Node facade `parse_mutation` fills EdgeAdd placeholders; the
/// store then derives a fresh id.
fn ei018() -> String {
    let path = scratch("ei018").join("facade.db");
    let mut f =
        pim_node::Facade::open(path.to_str().unwrap(), Some("probe-r1"), Some("local")).unwrap();
    let a = f
        .create("task", Some(&json!({"title": "A"})), None)
        .unwrap();
    let b = f
        .create("task", Some(&json!({"title": "B"})), None)
        .unwrap();
    let m = pim_node::facade::parse_mutation(
        &json!({"target": a, "op": {"op": "edge_add", "to": b, "type": "blocks"}}),
    )
    .unwrap();
    match &m.op {
        Op::EdgeAdd(e) => {
            assert!(e.id.is_zero());
            assert_eq!(e.from.to_hex(), a);
        }
        _ => panic!("not an edge add"),
    }
    let bogus = "ab".repeat(32);
    f.apply(
        &json!([{"target": a, "op": {"op": "edge_add", "id": bogus, "to": b, "type": "blocks"}}]),
        None,
    )
    .unwrap();
    let node = f.get(&a).unwrap().unwrap();
    let id = node["edges_out"][0]["id"].as_str().unwrap().to_string();
    assert_ne!(id, bogus);
    assert_ne!(id, "0".repeat(64));
    "parse_mutation fills id=ZERO and from=target; facade apply with a supplied id stores a fresh \
     derived id"
        .into()
}

/// S-EI-019: a new edge to a tombstoned target is rejected locally; a
/// pre-existing edge to it is retained.
fn ei019() -> String {
    let (mut s, _) = sqlite_store("ei019", "r1");
    let n = ns("work");
    let a = task(&mut s, &n, "A");
    let b = task(&mut s, &n, "B");
    let c = task(&mut s, &n, "C");
    let pre = edge(&mut s, &n, c, b, "blocks", json!({}));
    tomb(&mut s, &n, b);
    let e = s
        .apply(&n, vec![Mutation::edge_add(a, b, "blocks", Props::new())])
        .unwrap_err();
    assert_eq!(e.code(), "conflict");
    assert!(s.projection().find_edge(&c, &pre).is_some());
    assert_eq!(in_count(&s, &b), 1);
    "edge_add into tombstoned B -> conflict; pre-existing C->B kept in edges_out and edges_in"
        .into()
}

// -------------------------------------------------- frozen bytes (FRZ)

/// The canonical op sequence frozen in `fixtures/baseline-ops.json`.
fn freeze_sequence<J: Journal>(s: &mut Store<J>) -> Vec<Value> {
    let n = ns("probe");
    let actor = |m: Mutation| m.by("probe-actor");
    let a = s
        .apply(
            &n,
            vec![actor(Mutation::create(
                "task",
                props(json!({"title": "A"})),
            ))],
        )
        .unwrap()
        .created[0];
    let b = s
        .apply(
            &n,
            vec![actor(Mutation::create(
                "task",
                props(json!({"title": "B"})),
            ))],
        )
        .unwrap()
        .created[0];
    let steps: Vec<Mutation> = vec![
        Mutation::on(
            a,
            Op::Set {
                field: "title".into(),
                value: json!("A2"),
            },
        ),
        Mutation::edge_add(a, b, "blocks", props(json!({"note": "n"}))),
        Mutation::on(
            a,
            Op::Close {
                reason: Some("done".into()),
            },
        ),
        Mutation::on(a, Op::Reopen),
    ];
    for m in steps {
        s.apply(&n, vec![actor(m)]).unwrap();
    }
    let eid = s.get(&a).unwrap().edges_out[0].id;
    s.apply(&n, vec![actor(Mutation::on(a, Op::EdgeRemove { id: eid }))])
        .unwrap();
    s.apply(&n, vec![actor(Mutation::on(b, Op::Tombstone))])
        .unwrap();
    s.journal()
        .replay(&n)
        .unwrap()
        .into_iter()
        .map(|mut i| {
            // S-EI-001: recompute the derived id from the stored iota.
            let derived = match &i.op {
                Op::Create { .. } => {
                    assert_eq!(i.derived_node_id(), i.target);
                    Some(i.target.to_hex())
                }
                Op::EdgeAdd(e) => {
                    assert_eq!(i.derived_edge_id(), e.id);
                    Some(e.id.to_hex())
                }
                _ => None,
            };
            let canonical = i.canonical_bytes();
            i.at = 0;
            json!({
                "lamport": i.lamport,
                "op": op_tag(&i.op),
                "canonical": String::from_utf8(canonical.clone()).unwrap(),
                "canonical_sha256": hex::encode(Sha256::digest(&canonical)),
                "derived_id": derived,
                "iota_json_at0": serde_json::to_string(&i).unwrap(),
            })
        })
        .collect()
}

fn fixture_path() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("fixtures/baseline-ops.json")
}

/// FRZ-001 (+ S-EI-001): canonical bytes and birth ids for create, set,
/// edge_add, close, reopen, edge_remove, tombstone, identical on SQLite and
/// Git, compared to the frozen fixture.
fn frz001() -> String {
    let (mut sq, _) = sqlite_store("frz-sqlite", "probe-r1");
    let (mut gi, _) = git_store("frz-git", "probe-r1");
    let a = freeze_sequence(&mut sq);
    let b = freeze_sequence(&mut gi);
    assert_eq!(a, b, "SQLite and Git produce identical bytes and ids");
    let doc = json!({
        "description": "plan-006 baseline: canonical hash-input bytes (at excluded), sha256, \
                        derived ids and journal JSON (at zeroed) for a fixed op sequence; \
                        ns=probe replica=probe-r1 actor=probe-actor; pim @ e0d3abc",
        "ops": a,
    });
    let path = fixture_path();
    if std::env::var("PIM_PROBE_FREEZE").as_deref() == Ok("1") {
        std::fs::write(&path, serde_json::to_string_pretty(&doc).unwrap() + "\n").unwrap();
        return format!("FROZE {} ({} ops)", path.display(), a.len());
    }
    let text = std::fs::read_to_string(&path).unwrap_or_else(|e| {
        panic!(
            "missing fixture {} ({e}); run the freeze step",
            path.display()
        )
    });
    let frozen: Value = serde_json::from_str(&text).unwrap();
    assert_eq!(frozen, doc, "bytes/ids differ from frozen fixture");
    let tags: Vec<&str> = a.iter().map(|v| v["op"].as_str().unwrap()).collect();
    format!(
        "{} ops [{}] match fixture byte-for-byte on SQLite and Git; derived node/edge ids \
         recomputed from stored iotas",
        a.len(),
        tags.join(",")
    )
}

// ------------------------------------------------------------- driver

#[test]
fn baseline() {
    let mut c = Cases::new("baseline");
    c.run("S-LC-001[sqlite]", || lc001(sqlite_store("lc001", "r1").0));
    c.run("S-LC-001[git]", || lc001(git_store("lc001", "r1").0));
    c.run("S-LC-002", lc002);
    c.run("S-LC-003[sqlite]", || lc003(sqlite_store("lc003", "r1").0));
    c.run("S-LC-003[git]", || lc003(git_store("lc003", "r1").0));
    c.run("S-LC-004", lc004);
    c.run("S-LC-007", lc007);
    c.run("S-LC-008", lc008);
    c.run("S-LC-010", lc010);
    c.run("S-LC-011", lc011);
    c.run("S-LC-012", lc012);
    c.run("S-LC-013", lc013);
    c.run("S-LC-014[sqlite]", || lc014(sqlite_store("lc014", "r1").0));
    c.run("S-LC-014[git]", || lc014(git_store("lc014", "r1").0));
    c.run("S-LC-017", lc017);
    c.run("S-LC-018", lc018);
    c.run("S-LC-019", lc019);
    c.run("S-LC-020", lc020);
    c.run("S-LC-021", lc021);
    c.run("S-LC-022", lc022);
    c.run("S-LC-023", lc023);
    c.run("S-LC-024", lc024);
    c.run("S-LC-025", lc025);
    c.run("S-LC-026", lc026);
    c.run("S-LC-027", lc027);
    c.run("S-LC-028", lc028);
    c.run("S-LC-029", lc029);
    c.run("S-LC-030[sqlite]", || {
        let (s, path) = sqlite_store("lc030", "r1");
        lc030(s, move || SqliteJournal::open(&path).unwrap(), "sqlite")
    });
    c.run("S-LC-030[git]", || {
        let (s, path) = git_store("lc030", "r1");
        lc030(s, move || GitJournal::open(&path).unwrap(), "git")
    });
    c.run("S-LC-035", lc035);
    c.run("S-LC-039", lc039);
    c.run("S-LC-040", lc040);
    c.run("S-LC-041", lc041);
    c.run("S-LC-042", lc042);
    c.run("S-LC-043", lc043);
    c.run("S-LC-044", lc044);
    c.run("S-LC-045", lc045);
    c.run("S-EI-001+FRZ-001", frz001);
    c.run("S-EI-002", ei002);
    c.run("S-EI-003", ei003);
    c.run("S-EI-004", ei004);
    c.run("S-EI-005", ei005);
    c.run("S-EI-007", ei007);
    c.run("S-EI-010", ei010);
    c.run("S-EI-013", ei013);
    c.run("S-EI-015", ei015);
    c.run("S-EI-017", ei017);
    c.run("S-EI-018", ei018);
    c.run("S-EI-019", ei019);
    c.run("NC-001", || {
        assert!(
            !negative_control(),
            "negative control: PIM_PROBE_NEGATIVE_CONTROL=1 forces this case to fail"
        );
        "negative control off (PIM_PROBE_NEGATIVE_CONTROL unset)".into()
    });
    c.finish();
}
