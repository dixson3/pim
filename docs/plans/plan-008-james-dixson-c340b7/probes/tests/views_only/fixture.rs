//! Shared FIXTURES for the views_only suite (both candidates): scratch
//! stores opened through the pim-app verb layer and the frozen logical
//! fixtures FX-ISSUE-A / FX-GUIDE-A / FX-PROV-A / FX-ONTO-A.
//!
//! Fixtures only: nothing here selects, hides, satisfies or classifies a
//! record (execution brief rule 5). Candidate logic lives in
//! `shipped.rs` (V-shipped) and `model.rs` / `rich.rs` (V-rich).
//!
//! Provenance: `W`, `Backend`, `fill_*`, `fx_*`, `ship`, `fork`, `observe`,
//! `as_of`, `status_sets` and the readiness-envelope helpers are copied (not
//! edited in place) from this bundle's `probes/tests/baseline.rs` (Issue 1.2,
//! commit 29c3f67) so the views_only suite builds byte-identical logical
//! fixtures. Additions for Issue 2.1: `W::proj`, `W::vdef_*` (shared view
//! definitions stored as explicit configuration nodes in the generic
//! namespace `vdefs`), `W::edges_of`.
//!
//! MIT, James Dixson.

#![allow(dead_code)]

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use pim_app::app::{AppCommand, BindArgs, ImportArgs};
use pim_app::context::Context;
use pim_app::dag::{EdgeAddArgs, EdgeCommand, EdgeListArgs};
use pim_app::node::{CreateArgs, ListArgs, NodeCommand, ShowArgs, UpdateArgs};
use pim_app::{OpenMode, StoreLocator};
use pim_core::gate::{Condition, GateSpec};
use pim_core::{
    AppSpec, Iota, Journal, Materializer, MergeTable, Mutation, Namespace, NodeId, Op, Projection,
    Props, ReplicaId, Store,
};
use pim_plan008_probes::{
    JournalFp, Labels, Sink, canonical, scratch, sha256_hex, store_fp, strip_time,
};
use pim_sqlite::SqliteJournal;
use serde_json::{Value, json};

pub const ISSUE: &str = include_str!("../../../capture/fixtures/appspecs/issue.toml");
pub const GUIDANCE: &str = include_str!("../../../capture/fixtures/appspecs/guidance.toml");
pub const PROVENANCE: &str = include_str!("../../../capture/fixtures/appspecs/provenance.toml");
pub const ISSUE_V2X: &str =
    include_str!("../../../capture/fixtures/appspecs-variants/issue-v2x.toml");
pub const ISSUE_V3X: &str =
    include_str!("../../../capture/fixtures/appspecs-variants/issue-v3x.toml");

/// Generic namespace holding SHARED view definitions (V-rich candidate
/// configuration objects; never a per-object field of a domain record).
pub const VDEFS: &str = "vdefs";

pub fn set(v: &[&str]) -> Value {
    let s: BTreeSet<&str> = v.iter().copied().collect();
    json!(s)
}

pub fn sorted(v: Vec<String>) -> Value {
    let s: BTreeSet<String> = v.into_iter().collect();
    json!(s)
}

pub fn ns(s: &str) -> Namespace {
    Namespace::new(s)
}

pub fn props(v: Value) -> Props {
    serde_json::from_value(v).expect("props object")
}

pub fn has(v: &[String], x: &str) -> bool {
    v.iter().any(|y| y == x)
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Backend {
    Sqlite,
    Git,
}

impl Backend {
    fn file(self) -> &'static str {
        match self {
            Backend::Sqlite => "pim.db",
            Backend::Git => "pim.git",
        }
    }
    fn uri(self, p: &Path) -> String {
        match self {
            Backend::Sqlite => format!("sqlite:{}", p.display()),
            Backend::Git => format!("git:{}", p.display()),
        }
    }
}

pub fn err_json(e: &pim_core::Error) -> Value {
    json!({"code": e.code(), "rule": e.appspec_rule()})
}

/// Fixture edge record: (label, from hex, to hex, type).
pub type EdgeRec = (String, String, String, String);

/// A scratch store opened through the pim-app verb layer.
pub struct W {
    pub cx: Context,
    pub dir: PathBuf,
    pub path: PathBuf,
    pub l: Labels,
    pub edges: Vec<EdgeRec>,
}

impl W {
    pub fn new(label: &str, b: Backend, space: &str, app: Option<&str>, replica: &str) -> W {
        let dir = scratch(label);
        let path = dir.join(b.file());
        let loc = StoreLocator {
            store: Some(b.uri(&path)),
            namespace: Some(space.into()),
            actor: Some("probe".into()),
            replica: Some(replica.into()),
            ..StoreLocator::default()
        };
        let mut cx = pim_app::open(&loc, &dir, OpenMode::Create).expect("open ctx");
        pim_app::init::run_in(&mut cx, &dir, app, &Default::default()).expect("init");
        let mut w = W {
            cx,
            dir,
            path,
            l: Labels::new(),
            edges: vec![],
        };
        w.l.add("H1", &pim_app::config::spec_hash(ISSUE));
        w.l.add("G1", &pim_app::config::spec_hash(GUIDANCE));
        w.l.add("P1", &pim_app::config::spec_hash(PROVENANCE));
        w
    }

    pub fn open(
        path: &Path,
        b: Backend,
        space: &str,
        replica: &str,
        l: Labels,
        edges: Vec<EdgeRec>,
    ) -> W {
        let dir = path.parent().unwrap().to_path_buf();
        let loc = StoreLocator {
            store: Some(b.uri(path)),
            namespace: Some(space.into()),
            actor: Some("probe".into()),
            replica: Some(replica.into()),
            ..StoreLocator::default()
        };
        let cx = pim_app::open(&loc, &dir, OpenMode::Existing).expect("open existing");
        W {
            cx,
            dir,
            path: path.to_path_buf(),
            l,
            edges,
        }
    }

    pub fn use_ns(&mut self, space: &str) {
        self.cx.locator.namespace = Some(space.into());
    }

    pub fn bind(&mut self, space: &str, app: Option<&str>) {
        self.use_ns(space);
        let dir = self.dir.clone();
        pim_app::init::run_in(&mut self.cx, &dir, app, &Default::default()).expect("init ns");
    }

    pub fn hex(&self, label: &str) -> String {
        self.l.hex(label)
    }
    pub fn nid(&self, label: &str) -> NodeId {
        NodeId::parse(&self.l.hex(label)).unwrap()
    }

    pub fn node(&mut self, cmd: NodeCommand) -> pim_core::Result<Value> {
        pim_app::node::run_in(&cmd, &mut self.cx).map(|(v, _)| v)
    }

    pub fn app(
        &mut self,
        name: &str,
        args: &[(&str, &str)],
        by: Option<&str>,
    ) -> pim_core::Result<Value> {
        let a: BTreeMap<String, String> = args
            .iter()
            .map(|(k, v)| (k.to_string(), v.to_string()))
            .collect();
        pim_app::appcmd::run_command(&mut self.cx, name, &a, by).map(|(v, _)| v)
    }

    pub fn app_create(&mut self, label: &str, verb: &str, args: &[(&str, &str)], by: Option<&str>) {
        let v = self
            .app(verb, args, by)
            .unwrap_or_else(|e| panic!("{verb} {label}: {e}"));
        let id = v["node"]["id"].as_str().expect("created id").to_string();
        self.l.add(label, &id);
    }

    pub fn create(
        &mut self,
        label: &str,
        kind: &str,
        json_props: &[String],
        strs: &[&str],
        labels: &[&str],
    ) {
        let v = self
            .node(NodeCommand::Create(CreateArgs {
                kind: kind.into(),
                props: json_props.to_vec(),
                prop_strs: strs.iter().map(|s| s.to_string()).collect(),
                labels: labels.iter().map(|s| s.to_string()).collect(),
                by: None,
            }))
            .unwrap_or_else(|e| panic!("create {label}: {e}"));
        let id = v["node"]["id"].as_str().unwrap().to_string();
        self.l.add(label, &id);
    }

    #[allow(clippy::too_many_arguments)]
    pub fn edge(
        &mut self,
        label: &str,
        from: &str,
        to: &str,
        ty: &str,
        p: &[&str],
        to_ns: Option<&str>,
        by: Option<&str>,
    ) -> pim_core::Result<String> {
        let cmd = EdgeCommand::Add(EdgeAddArgs {
            from: self.hex(from),
            to: self.hex(to),
            ty: ty.into(),
            props: p.iter().map(|s| s.to_string()).collect(),
            to_namespace: to_ns.map(String::from),
            by: by.map(String::from),
        });
        let v = pim_app::dag::run_edge_in(&cmd, &mut self.cx).map(|(v, _)| v)?;
        let id = v["edge"]["id"].as_str().unwrap().to_string();
        self.l.add(label, &id);
        self.edges
            .push((label.into(), self.hex(from), self.hex(to), ty.into()));
        Ok(id)
    }

    pub fn edge_ok(&mut self, label: &str, from: &str, to: &str, ty: &str, p: &[&str]) {
        self.edge(label, from, to, ty, p, None, None)
            .unwrap_or_else(|e| panic!("edge {label}: {e}"));
    }

    pub fn edge_label(&self, from: &str, to: &str, ty: &str) -> String {
        let hits: Vec<&String> = self
            .edges
            .iter()
            .filter(|(_, f, t, y)| f == from && t == to && y == ty)
            .map(|(l, ..)| l)
            .collect();
        match hits.as_slice() {
            [one] => (*one).clone(),
            [] => format!("?{ty}"),
            _ => format!("?ambiguous-{ty}"),
        }
    }

    /// Shipped `node list` (ListArgs, the select arguments shared by app
    /// `[commands.list]` templates); labels.
    pub fn list(&mut self, a: ListArgs) -> Vec<String> {
        let v = self.node(NodeCommand::List(a)).expect("list");
        let ids: Vec<String> = v["nodes"]
            .as_array()
            .unwrap()
            .iter()
            .map(|n| n["id"].as_str().unwrap().to_string())
            .collect();
        self.l.names(ids)
    }

    /// Node labels of an app list-command envelope (e.g. `recall`).
    pub fn ids_of(&self, v: &Value) -> Vec<String> {
        let ids: Vec<String> = v["nodes"]
            .as_array()
            .unwrap()
            .iter()
            .map(|n| n["id"].as_str().unwrap().to_string())
            .collect();
        self.l.names(ids)
    }

    pub fn show(&mut self, label: &str) -> pim_core::Result<Value> {
        let id = self.hex(label);
        self.node(NodeCommand::Show(ShowArgs { id }))
            .map(|v| v["node"].clone())
    }

    pub fn update(
        &mut self,
        label: &str,
        status: Option<&str>,
        set_strs: &[&str],
        by: Option<&str>,
    ) -> pim_core::Result<Value> {
        let id = self.hex(label);
        self.node(NodeCommand::Update(UpdateArgs {
            id,
            sets: vec![],
            set_strs: set_strs.iter().map(|s| s.to_string()).collect(),
            status: status.map(String::from),
            add_labels: vec![],
            rm_labels: vec![],
            by: by.map(String::from),
        }))
    }

    pub fn fp(&mut self) -> (JournalFp, String) {
        pim_app::with_store!(self.cx.opened(), s => store_fp(s))
    }

    pub fn ns_fp(&mut self, space: &str) -> JournalFp {
        let n = ns(space);
        pim_app::with_store!(self.cx.opened(), s => ns_journal_fp(s.journal(), &n))
    }

    pub fn lamport(&mut self) -> u64 {
        pim_app::with_store!(self.cx.opened(), s => s.clock().lamport())
    }

    pub fn sink(&mut self, fail: bool) -> Sink {
        pim_app::with_store!(self.cx.opened(), s => Sink::attach(s, fail))
    }

    pub fn rebuild(&mut self) {
        pim_app::with_store!(self.cx.opened(), s => s.rebuild()).expect("rebuild")
    }

    /// A clone of the current projection (authoritative app state as
    /// materialised by the shipped library).
    pub fn proj(&mut self) -> Projection {
        pim_app::with_store!(self.cx.opened(), s => s.projection().clone())
    }

    pub fn apply(
        &mut self,
        space: &str,
        muts: Vec<Mutation>,
    ) -> pim_core::Result<pim_core::ApplyReport> {
        self.use_ns(space);
        self.cx.enter_user().expect("enter user");
        let n = ns(space);
        pim_app::with_store!(self.cx.opened(), s => s.apply(&n, muts))
    }

    pub fn ops(&mut self, space: &str) -> Vec<Iota> {
        let n = ns(space);
        pim_app::with_store!(self.cx.opened(), s => s.journal().replay(&n)).expect("replay")
    }

    /// Every iota of every namespace (sorted namespace order).
    pub fn all_ops(&mut self) -> Vec<Iota> {
        pim_app::with_store!(self.cx.opened(), s => {
            let mut v = vec![];
            for n in s.journal().namespaces().expect("namespaces") {
                v.extend(s.journal().replay(&n).expect("replay"));
            }
            v
        })
    }

    pub fn ready_explain(&mut self, verb: &str) -> Value {
        self.app(verb, &[("explain", "true")], None)
            .expect("readiness builtin")
    }

    pub fn ready_set(&self, v: &Value) -> Vec<String> {
        let ids: Vec<String> = v["ready"]
            .as_array()
            .unwrap()
            .iter()
            .map(|n| n["id"].as_str().unwrap().to_string())
            .collect();
        self.l.names(ids)
    }

    pub fn blocked_map(&self, v: &Value) -> Value {
        let mut out = BTreeMap::new();
        for n in v["blocked"].as_array().cloned().unwrap_or_default() {
            let me = n["id"].as_str().unwrap().to_string();
            let mut bs = BTreeSet::new();
            for b in n["blockers"].as_array().unwrap() {
                let other = b["node"].as_str().unwrap().to_string();
                let ty = b["edge_type"].as_str().unwrap().to_string();
                let role = b["role"].as_str().unwrap_or("").to_string();
                let edge = match role.as_str() {
                    "blocker" => self.edge_label(&other, &me, &ty),
                    "children" => {
                        let via = b["via"].as_str().unwrap_or("").to_string();
                        self.edge_label(&me, &via, &ty)
                    }
                    _ => self.edge_label(&me, &other, &ty),
                };
                bs.insert(canonical(&json!({
                    "node": self.l.name(&other),
                    "edge": edge,
                    "type": ty,
                })));
            }
            let arr: Vec<Value> = bs
                .iter()
                .map(|s| serde_json::from_str(s).unwrap())
                .collect();
            out.insert(self.l.name(&me), Value::Array(arr));
        }
        json!(out)
    }

    /// `pim edge list` of `label` (incoming or outgoing) as edge labels.
    pub fn edges_of(&mut self, label: &str, incoming: bool) -> Vec<String> {
        let v = pim_app::dag::run_edge_in(
            &EdgeCommand::List(EdgeListArgs {
                id: self.hex(label),
                incoming,
            }),
            &mut self.cx,
        )
        .unwrap()
        .0;
        self.l.names(
            v["edges"]
                .as_array()
                .unwrap()
                .iter()
                .map(|e| e["id"].as_str().unwrap().to_string()),
        )
    }

    // ------------------------------------------- V-rich shared view config

    /// Create the shared view-definition config object `name` (generic
    /// node, kind `view-def`, in namespace `vdefs`). Configuration, not a
    /// field of any domain record. Returns to namespace `back`.
    pub fn vdef_create(&mut self, name: &str, def: &Value, by: &str, back: &str) {
        self.use_ns(VDEFS);
        let label = format!("vdef:{name}");
        let v = self
            .node(NodeCommand::Create(CreateArgs {
                kind: "view-def".into(),
                props: vec![],
                prop_strs: vec![format!("name={name}"), format!("def={}", canonical(def))],
                labels: vec![],
                by: Some(by.into()),
            }))
            .unwrap_or_else(|e| panic!("vdef create {name}: {e}"));
        let id = v["node"]["id"].as_str().unwrap().to_string();
        self.l.add(&label, &id);
        self.use_ns(back);
    }

    /// Redefine the shared view `name` (one `Set def` on its config node).
    pub fn vdef_set(&mut self, name: &str, def: &Value, by: &str, back: &str) {
        self.use_ns(VDEFS);
        let label = format!("vdef:{name}");
        let d = format!("def={}", canonical(def));
        self.update(&label, None, &[&d], Some(by))
            .unwrap_or_else(|e| panic!("vdef set {name}: {e}"));
        self.use_ns(back);
    }
}

pub fn ns_journal_fp<J: Journal>(j: &J, n: &Namespace) -> JournalFp {
    let all: Vec<Value> = j
        .replay(n)
        .expect("replay")
        .iter()
        .map(|i| strip_time(&serde_json::to_value(i).unwrap()))
        .collect();
    JournalFp {
        len: all.len(),
        hash: sha256_hex(&canonical(&Value::Array(all))),
    }
}

pub fn op_tag(op: &Op) -> String {
    serde_json::to_value(op).unwrap()["op"]
        .as_str()
        .unwrap()
        .to_string()
}

pub fn ship<A: Journal, B: Journal>(src: &A, dst: &mut B) -> usize {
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

pub fn ship_sqlite(from: &Path, to: &Path) -> usize {
    let src = SqliteJournal::open(from).unwrap();
    let mut dst = SqliteJournal::open(to).unwrap();
    ship(&src, &mut dst)
}

pub fn issue() -> AppSpec {
    AppSpec::from_toml(ISSUE).unwrap()
}
pub fn guidance() -> AppSpec {
    AppSpec::from_toml(GUIDANCE).unwrap()
}
pub fn provenance() -> AppSpec {
    AppSpec::from_toml(PROVENANCE).unwrap()
}

// ================================================================ fixtures

pub fn fx_issue(label: &str, b: Backend, replica: &str) -> W {
    let mut w = W::new(label, b, "w", Some("issue"), replica);
    fill_issue(&mut w, "");
    w
}

pub fn fx_issue_mixed(label: &str, b: Backend) -> W {
    let mut w = W::new(label, b, "w", Some("issue"), "probe-r1");
    fill_issue(&mut w, "w/");
    w
}

pub fn fill_issue(w: &mut W, q: &str) {
    w.use_ns("w");
    for (l, t) in [
        ("t1", "a"),
        ("t2", "b"),
        ("t3", "t3"),
        ("t4", "t4"),
        ("t5", "t5"),
    ] {
        w.app_create(l, "create", &[("title", t)], None);
    }
    w.app_create("e1", "create", &[("title", "e1"), ("kind", "epic")], None);
    w.app_create("t6", "create", &[("title", "t6")], None);
    w.app_create("t7", "create", &[("title", "t7")], None);
    let gate = GateSpec::single(Condition::human("human")).to_value();
    w.create(
        "g1",
        "gate",
        &[format!("gate={}", canonical(&gate))],
        &["title=g1"],
        &["await:human"],
    );
    w.app_create("t8", "create", &[("title", "t8")], None);
    w.app_create("t9", "create", &[("title", "t9")], None);
    w.create("w1", "task", &[], &["title=w1"], &["wisp"]);
    for (l, f, t, ty) in [
        ("d1", "t4", "t2", "blocks"),
        ("d2", "t5", "t3", "blocks"),
        ("c1", "t6", "e1", "parent-child"),
        ("c2", "t7", "e1", "parent-child"),
        ("d3", "t8", "g1", "blocks"),
        ("r1", "t9", "t2", "related"),
        ("x1", "t9", "t1", "discovered-from"),
    ] {
        w.edge_ok(&format!("{q}{l}"), f, t, ty, &[]);
    }
    let t6 = w.hex("t6");
    w.app("claim", &[("id", &t6)], Some("alice"))
        .expect("claim t6");
    let t3 = w.hex("t3");
    w.app(
        "close",
        &[("id", &t3), ("reason", "postmortem: root cause X")],
        None,
    )
    .expect("close t3");
}

pub fn fill_guide(w: &mut W) {
    w.use_ns("g");
    w.app_create(
        "r1",
        "remember",
        &[("text", "use bd batch for dep wiring"), ("scope", "repo")],
        None,
    );
    let r1 = w.hex("r1");
    w.app_create(
        "r2",
        "remember",
        &[
            ("text", "use bd batch for all dep wiring"),
            ("scope", "repo"),
            ("supersedes", &r1),
        ],
        None,
    );
    let r2 = w.show("r2").unwrap();
    let s1 = r2["edges_out"][0]["id"].as_str().unwrap().to_string();
    w.l.add("s1", &s1);
    w.edges
        .push(("s1".into(), w.hex("r2"), r1.clone(), "supersedes".into()));
    w.app_create(
        "gd1",
        "remember",
        &[("text", "gd1"), ("scope", "repo"), ("kind", "guidance")],
        None,
    );
    w.edge_ok("el1", "gd1", "r2", "elaborates", &[]);
    w.app_create(
        "r3",
        "remember",
        &[("text", "r3"), ("scope", "global")],
        None,
    );
    let r3 = w.hex("r3");
    w.app("retire", &[("id", &r3)], None).expect("retire r3");
}

pub fn fill_prov(w: &mut W) {
    w.use_ns("p");
    w.create("c1", "claim", &[], &["statement=c1"], &[]);
    w.create("ev1", "evidence", &[], &["summary=ev1"], &[]);
    w.create("ev2", "evidence", &[], &["summary=ev2"], &[]);
    w.create("src1", "source", &[], &["title=src1"], &[]);
    w.create("c2", "claim", &[], &["statement=c2"], &[]);
    w.edge_ok("sp1", "ev1", "c1", "supports", &["confidence=0.8"]);
    w.edge_ok("rf1", "ev2", "c1", "refutes", &["confidence=0.6"]);
    w.edge_ok("ct1", "c1", "src1", "cites", &[]);
    w.edge_ok("df1", "c2", "c1", "derived-from", &[]);
}

pub fn fx_prov(label: &str) -> W {
    let mut w = W::new(label, Backend::Sqlite, "p", Some("provenance"), "probe-r1");
    fill_prov(&mut w);
    w
}

pub fn fx_guide(label: &str) -> W {
    let mut w = W::new(label, Backend::Sqlite, "g", Some("guidance"), "probe-r1");
    fill_guide(&mut w);
    w
}

pub fn fx_onto(label: &str) -> (W, Vec<Value>) {
    let mut w = W::new(label, Backend::Sqlite, "o", None, "probe-r1");
    for c in ["dog", "canine", "mammal", "organ"] {
        let t = format!("title={c}");
        w.create(c, "concept", &[], &[&t], &[]);
    }
    let mut outcomes = vec![];
    for (l, f, t, ty) in [
        ("o1", "dog", "canine", "subClassOf"),
        ("o2", "canine", "dog", "equivalentTo"),
        ("o3", "dog", "canine", "equivalentTo"),
        ("o4", "mammal", "organ", "hasPart"),
        ("o5", "organ", "mammal", "partOf"),
    ] {
        let r = w.edge(l, f, t, ty, &[], None, None);
        outcomes.push(json!({"edge": l, "accepted": r.is_ok()}));
    }
    (w, outcomes)
}

pub fn fx_combined(label: &str, b: Backend) -> W {
    let mut w = fx_issue_mixed(label, b);
    w.bind("g", Some("guidance"));
    fill_guide(&mut w);
    w.bind("p", Some("provenance"));
    fill_prov(&mut w);
    w.use_ns("w");
    w
}

pub fn kind(k: &str) -> ListArgs {
    ListArgs {
        kind: Some(k.into()),
        ..ListArgs::default()
    }
}

pub fn status(s: &str) -> ListArgs {
    ListArgs {
        status: Some(s.into()),
        ..ListArgs::default()
    }
}

/// Closest shipped approximation of the default work listing of kind task:
/// `node list --kind task --open` (core register filter; no negation).
pub fn default_task() -> ListArgs {
    ListArgs {
        kind: Some("task".into()),
        open: true,
        ..ListArgs::default()
    }
}

// ================================================================ replicas

pub fn fork(label: &str) -> (W, W, PathBuf) {
    let base = fx_issue(&format!("{label}-base"), Backend::Sqlite, "base");
    fork_from(label, base)
}

/// Fork an already-built base store into replicas `a` and `b`.
pub fn fork_from(label: &str, base: W) -> (W, W, PathBuf) {
    let mk = |r: &str| -> W {
        let dir = scratch(&format!("{label}-{r}"));
        let p = dir.join("pim.db");
        ship_sqlite(&base.path, &p);
        W::open(
            &p,
            Backend::Sqlite,
            "w",
            r,
            base.l.clone(),
            base.edges.clone(),
        )
    };
    let a = mk("a");
    let b = mk("b");
    let bp = base.path.clone();
    (a, b, bp)
}

pub fn observe(label: &str, order: &[&Path]) -> (Store<SqliteJournal>, PathBuf, Sink) {
    let p = scratch(label).join("obs.db");
    for src in order {
        ship_sqlite(src, &p);
    }
    let mut s = Store::new(SqliteJournal::open(&p).unwrap(), ReplicaId::new("obs"));
    let sink = Sink::attach(&mut s, false);
    s.rebuild().unwrap();
    (s, p, sink)
}

pub fn prop(s: &Store<SqliteJournal>, id: &NodeId, k: &str) -> Value {
    s.get(id)
        .and_then(|n| n.props.get(k).cloned())
        .unwrap_or(Value::Null)
}

// ================================================================ history (probe technique)

/// Projection of `space` folded from the journal prefix with lamport <= k.
/// PROBE TECHNIQUE over public crate APIs (no history API exists).
pub fn as_of(w: &mut W, space: &str, k: u64) -> Projection {
    let mut p = Projection::new();
    for i in w.ops(space).iter().filter(|i| i.lamport <= k) {
        p.fold(i, &MergeTable::new());
    }
    p
}

/// Status writes / Close / Reopen of `label` in journal order.
pub fn status_sets(w: &mut W, space: &str, label: &str) -> Vec<Value> {
    let id = w.nid(label);
    w.ops(space)
        .iter()
        .filter(|i| i.target == id)
        .filter_map(|i| match &i.op {
            Op::Set { field, value } if field == "status" => Some(
                json!({"op": "set-status", "to": value, "by": i.by.as_ref().map(|a| a.as_str())}),
            ),
            Op::Close { .. } => {
                Some(json!({"op": "close", "by": i.by.as_ref().map(|a| a.as_str())}))
            }
            Op::Reopen => Some(json!({"op": "reopen", "by": i.by.as_ref().map(|a| a.as_str())})),
            _ => None,
        })
        .collect()
}

/// Rebind namespace `w` to the spec `text` via `app import` + `app bind`.
pub fn rebind(w: &mut W, file: &str, text: &str, by: &str) -> (Value, String) {
    let path = w.dir.join(file);
    std::fs::write(&path, text).unwrap();
    let imp = pim_app::app::run_in(
        &AppCommand::Import(ImportArgs {
            file: path,
            name: None,
            by: Some(by.into()),
        }),
        &mut w.cx,
    );
    let imp = match imp {
        Ok((v, _)) => v,
        Err(e) => return (json!({"import": err_json(&e)}), String::new()),
    };
    let hash = imp["hash"].as_str().unwrap().to_string();
    let b = pim_app::app::run_in(
        &AppCommand::Bind(BindArgs {
            ns: "w".into(),
            app: format!("issue@{}", &hash[..12]),
            force: false,
            by: Some(by.into()),
        }),
        &mut w.cx,
    );
    (
        json!({"import": "ok", "bind": b.as_ref().err().map(err_json)}),
        hash,
    )
}
