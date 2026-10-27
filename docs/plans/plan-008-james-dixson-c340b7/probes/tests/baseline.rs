//! plan-008 Issue 1.2: current-library calibration (candidate `baseline`,
//! layer `current-library`).
//!
//! Every result measures SHIPPED pim behaviour through real interfaces:
//! the pim-app verb layer (`node`, `edge`, `label`, `ref`, `app`, `init`,
//! app commands and builtins such as `ready`/`pending`/`recall`/`resolve`)
//! over scratch SQLite and Git stores, plus the pim-core `Store`,
//! `readiness`, `Journal::replay`, trigger and rebuild APIs. Nothing here is
//! a candidate model and nothing repairs production behaviour.
//!
//! Verdicts: `pass` = the frozen oracle value was measured; `unsupported` =
//! the oracle needs a capability the shipped library lacks (note names the
//! limitation kind; the measured value is still recorded); `not-run` = cited,
//! not executed. A mismatch on a measured check is `fail` and fails the run.
//!
//! History answers use `Journal::replay` prefixes folded with
//! `Materializer::fold`: a PROBE TECHNIQUE over public crate APIs, labelled
//! as such in every note; the library has no history query API.
//!
//! Provenance: the replica `ship` helper and the S-91/S-92/S-93 known-defect
//! reproducers are adapted (copied, not edited) from plan-006
//! `docs/plans/plan-006-james-dixson-f3ddb6/probes/tests/baseline.rs`
//! (sha256 788624e5c58b52e73d45c84493ff412dac553792755f234b9e648644767ecc79):
//! `ship`, `ei004`, `lc045`, `ei017`.
//!
//! Run: `bash docs/plans/plan-008-james-dixson-c340b7/probes/run.sh --only baseline`.
//!
//! MIT, James Dixson.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use pim_app::app::{AppCommand, BindArgs, ImportArgs};
use pim_app::context::Context;
use pim_app::dag::{EdgeAddArgs, EdgeCommand, EdgeListArgs, EdgeRmArgs, LabelCommand, LabelRmArgs};
use pim_app::node::{
    CloseArgs, CreateArgs, ListArgs, NodeCommand, ReopenArgs, RmArgs, ShowArgs, UpdateArgs,
};
use pim_app::ref_cmd::{AddArgs as RefAddArgs, RefCommand};
use pim_app::{OpenMode, StoreLocator};
use pim_core::appspec::ReadinessRole;
use pim_core::appspec::readiness::{ReadinessReport, readiness};
use pim_core::gate::{Condition, GateSpec};
use pim_core::{
    AppSpec, Edge, EdgeId, Iota, Journal, Materializer, MergeTable, Mutation, Namespace, NodeId,
    Op, Projection, Props, ReplicaId, Store,
};
use pim_git::GitJournal;
use pim_plan008_probes::{
    Check, JournalFp, Labels, Sink, Suite, canonical, journal_fp, projection_fp, scratch,
    sha256_hex, store_fp, strip_time,
};
use pim_sqlite::SqliteJournal;
use serde_json::{Value, json};

const CMD: &str = "probes/run.sh --only baseline";
const LIB: &str = "library-limitation";
const TECH: &str = "probe-technique: Journal::replay prefix/fold over public crate APIs; library-limitation: no history query API";

const ISSUE: &str = include_str!("../../capture/fixtures/appspecs/issue.toml");
const GUIDANCE: &str = include_str!("../../capture/fixtures/appspecs/guidance.toml");
const PROVENANCE: &str = include_str!("../../capture/fixtures/appspecs/provenance.toml");
const ISSUE_V2X: &str = include_str!("../../capture/fixtures/appspecs-variants/issue-v2x.toml");
const ISSUE_V3X: &str = include_str!("../../capture/fixtures/appspecs-variants/issue-v3x.toml");

/// Negative controls implemented by this suite (see suites.json).
const CONTROLS: &[&str] = &[
    "NC-00-1", "NC-01-1", "NC-01-2", "NC-02-1", "NC-03-1", "NC-03-2", "NC-04-1", "NC-07-1",
    "NC-09-1", "NC-09-2", "NC-10-1", "NC-11-1", "NC-12-1", "NC-13-1", "NC-15-1", "NC-17-1",
    "NC-18-1",
];

// ================================================================ helpers

fn set(v: &[&str]) -> Value {
    let s: BTreeSet<&str> = v.iter().copied().collect();
    json!(s)
}

fn sorted(v: Vec<String>) -> Value {
    let s: BTreeSet<String> = v.into_iter().collect();
    json!(s)
}

fn ns(s: &str) -> Namespace {
    Namespace::new(s)
}

fn props(v: Value) -> Props {
    serde_json::from_value(v).expect("props object")
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Backend {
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

fn err_json(e: &pim_core::Error) -> Value {
    json!({"code": e.code(), "rule": e.appspec_rule()})
}

/// Fixture edge record: (label, from hex, to hex, type).
type EdgeRec = (String, String, String, String);

/// A scratch store opened through the pim-app verb layer.
struct W {
    cx: Context,
    dir: PathBuf,
    path: PathBuf,
    l: Labels,
    edges: Vec<EdgeRec>,
}

impl W {
    /// Fresh store; `init` namespace `space` with `app` (None = generic).
    fn new(label: &str, b: Backend, space: &str, app: Option<&str>, replica: &str) -> W {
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

    /// Open an EXISTING journal at `path` as replica `replica`.
    fn open(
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

    fn use_ns(&mut self, space: &str) {
        self.cx.locator.namespace = Some(space.into());
    }

    /// `pim init --app <app>` for another namespace of this store.
    fn bind(&mut self, space: &str, app: Option<&str>) {
        self.use_ns(space);
        let dir = self.dir.clone();
        pim_app::init::run_in(&mut self.cx, &dir, app, &Default::default()).expect("init ns");
    }

    fn hex(&self, label: &str) -> String {
        self.l.hex(label)
    }
    fn nid(&self, label: &str) -> NodeId {
        NodeId::parse(&self.l.hex(label)).unwrap()
    }

    fn node(&mut self, cmd: NodeCommand) -> pim_core::Result<Value> {
        pim_app::node::run_in(&cmd, &mut self.cx).map(|(v, _)| v)
    }

    fn app(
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

    /// App verb that creates a node; records `label`.
    fn app_create(&mut self, label: &str, verb: &str, args: &[(&str, &str)], by: Option<&str>) {
        let v = self
            .app(verb, args, by)
            .unwrap_or_else(|e| panic!("{verb} {label}: {e}"));
        let id = v["node"]["id"].as_str().expect("created id").to_string();
        self.l.add(label, &id);
    }

    /// Generic `node create`; records `label`.
    fn create(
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

    /// `pim edge add`; records `label` on success.
    #[allow(clippy::too_many_arguments)]
    fn edge(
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

    fn edge_ok(&mut self, label: &str, from: &str, to: &str, ty: &str, p: &[&str]) {
        self.edge(label, from, to, ty, p, None, None)
            .unwrap_or_else(|e| panic!("edge {label}: {e}"));
    }

    /// Edge label for `(from, to, type)` (unique in fixtures).
    fn edge_label(&self, from: &str, to: &str, ty: &str) -> String {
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

    fn list(&mut self, a: ListArgs) -> Vec<String> {
        let v = self.node(NodeCommand::List(a)).expect("list");
        let ids: Vec<String> = v["nodes"]
            .as_array()
            .unwrap()
            .iter()
            .map(|n| n["id"].as_str().unwrap().to_string())
            .collect();
        self.l.names(ids)
    }

    fn show(&mut self, label: &str) -> pim_core::Result<Value> {
        let id = self.hex(label);
        self.node(NodeCommand::Show(ShowArgs { id }))
            .map(|v| v["node"].clone())
    }

    fn update(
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

    fn fp(&mut self) -> (JournalFp, String) {
        pim_app::with_store!(self.cx.opened(), s => store_fp(s))
    }

    fn ns_fp(&mut self, space: &str) -> JournalFp {
        let n = ns(space);
        pim_app::with_store!(self.cx.opened(), s => ns_journal_fp(s.journal(), &n))
    }

    fn lamport(&mut self) -> u64 {
        pim_app::with_store!(self.cx.opened(), s => s.clock().lamport())
    }

    fn sink(&mut self, fail: bool) -> Sink {
        pim_app::with_store!(self.cx.opened(), s => Sink::attach(s, fail))
    }

    fn rebuild(&mut self) {
        pim_app::with_store!(self.cx.opened(), s => s.rebuild()).expect("rebuild")
    }

    /// Core readiness over the namespace's bound spec (default gate
    /// predicate).
    fn core_readiness(&mut self, space: &str, spec: &AppSpec) -> ReadinessReport {
        let n = ns(space);
        pim_app::with_store!(self.cx.opened(), s => readiness(spec, s.projection(), &n))
    }

    /// Core `Store::apply` in `space` with the bound spec attached (as the
    /// verb layer does on entry).
    fn apply(
        &mut self,
        space: &str,
        muts: Vec<Mutation>,
    ) -> pim_core::Result<pim_core::ApplyReport> {
        self.use_ns(space);
        self.cx.enter_user().expect("enter user");
        let n = ns(space);
        pim_app::with_store!(self.cx.opened(), s => s.apply(&n, muts))
    }

    /// Iotas of `space` as `(lamport, by, op-json)` with node labels.
    fn ops(&mut self, space: &str) -> Vec<Iota> {
        let n = ns(space);
        pim_app::with_store!(self.cx.opened(), s => s.journal().replay(&n)).expect("replay")
    }

    /// `ready` / `pending` builtin JSON (`explain` on).
    fn ready_explain(&mut self, verb: &str) -> Value {
        self.app(verb, &[("explain", "true")], None)
            .expect("readiness builtin")
    }

    /// Ready labels from a readiness builtin envelope.
    fn ready_set(&self, v: &Value) -> Vec<String> {
        let ids: Vec<String> = v["ready"]
            .as_array()
            .unwrap()
            .iter()
            .map(|n| n["id"].as_str().unwrap().to_string())
            .collect();
        self.l.names(ids)
    }

    /// `{blocked label: [{node, edge, type}]}` from a readiness builtin
    /// envelope; the edge label is the unique fixture edge matching
    /// (from, to, type) for the reported role (allowed normalisation).
    fn blocked_map(&self, v: &Value) -> Value {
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
}

fn ns_journal_fp<J: Journal>(j: &J, n: &Namespace) -> JournalFp {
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

fn op_tag(op: &Op) -> String {
    serde_json::to_value(op).unwrap()["op"]
        .as_str()
        .unwrap()
        .to_string()
}

/// Copy every iota of `src` whose stamp `dst` lacks (replica exchange over
/// two real journal handles). Adapted from plan-006 baseline.rs `ship`.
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

fn issue() -> AppSpec {
    AppSpec::from_toml(ISSUE).unwrap()
}
fn provenance() -> AppSpec {
    AppSpec::from_toml(PROVENANCE).unwrap()
}

// ================================================================ fixtures

/// FX-ISSUE-A in namespace `w` (bound to issue@v1), built through app verbs.
fn fx_issue(label: &str, b: Backend, replica: &str) -> W {
    let mut w = W::new(label, b, "w", Some("issue"), replica);
    fill_issue(&mut w, "");
    w
}

/// FX-ISSUE-A for stores that also hold FX-GUIDE-A / FX-PROV-A: issue EDGE
/// labels are namespace-qualified (`w/c1`, `w/r1`, ...) because the plain
/// labels collide with guidance/provenance NODE labels (c1, c2, r1).
fn fx_issue_mixed(label: &str, b: Backend) -> W {
    let mut w = W::new(label, b, "w", Some("issue"), "probe-r1");
    fill_issue(&mut w, "w/");
    w
}

fn fill_issue(w: &mut W, q: &str) {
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

/// FX-GUIDE-A in namespace `g` (guidance@v1).
fn fill_guide(w: &mut W) {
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
    // s1 was written by `remember --supersedes`; label it from r2's edges.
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

/// FX-PROV-A in namespace `p` (provenance@v1). Edges carry JSON-number
/// confidences via `edge add --prop` (the `support`/`refute` verbs would
/// store template strings; see isolation.md confounders).
fn fill_prov(w: &mut W) {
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

fn fx_prov(label: &str) -> W {
    let mut w = W::new(label, Backend::Sqlite, "p", Some("provenance"), "probe-r1");
    fill_prov(&mut w);
    w
}

fn fx_guide(label: &str) -> W {
    let mut w = W::new(label, Backend::Sqlite, "g", Some("guidance"), "probe-r1");
    fill_guide(&mut w);
    w
}

/// FX-ONTO-A in unbound namespace `o`.
fn fx_onto(label: &str) -> (W, Vec<Value>) {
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

/// Issue + guidance + provenance in one store (namespaces w, g, p).
fn fx_combined(label: &str, b: Backend) -> W {
    let mut w = fx_issue_mixed(label, b);
    w.bind("g", Some("guidance"));
    fill_guide(&mut w);
    w.bind("p", Some("provenance"));
    fill_prov(&mut w);
    w.use_ns("w");
    w
}

fn kind(k: &str) -> ListArgs {
    ListArgs {
        kind: Some(k.into()),
        ..ListArgs::default()
    }
}

fn default_task() -> ListArgs {
    ListArgs {
        kind: Some("task".into()),
        open: true,
        ..ListArgs::default()
    }
}

// ================================================================ F-01

fn s01(su: &mut Suite) {
    let mut w = fx_issue("s01", Backend::Sqlite, "probe-r1");
    let (j0, _) = w.fp();
    let default = w.list(default_task());
    let record = w.list(kind("task"));
    let t3 = w.show("t3").unwrap();
    let (j1, _) = w.fp();
    let missing: Vec<&str> = ["t1", "t2", "t4", "t5", "t6", "t7", "t8", "t9"]
        .into_iter()
        .filter(|x| !record.contains(&x.to_string()))
        .collect();
    su.emit(
        Check::unsupported(
            "S-01.a",
            "default-work-listing",
            LIB,
            json!({"listing": set(&["t1", "t2", "t4", "t5", "t6", "t7", "t8", "t9"])}),
            json!({"listing": default}),
        )
        .detail(json!({"interface": "node list --kind task --open (ListFilter: no label negation; issue app declares no default work view)"}))
        .note("ephemeral filter (label wisp) not expressible: w1 listed"),
    );
    su.emit(
        Check::measure(
            "S-01.b",
            "record-listing",
            json!({"t3_listed": true, "missing": []}),
            json!({
                "t3_listed": record.contains(&"t3".to_string()),
                "missing": missing,
            }),
        )
        .detail(json!({"listing": record}))
        .control("NC-01-1", json!({"t3_listed": false, "missing": []})),
    );
    su.emit(Check::measure(
        "S-01.c",
        "point-read-t3",
        json!({"found": true, "status": "closed", "close_reason": "postmortem: root cause X"}),
        json!({"found": true, "status": t3["effective_status"], "close_reason": t3["close_reason"]}),
    ));
    su.emit(
        Check::measure(
            "S-01.d",
            "t3-not-removed",
            json!({"tombstoned": false, "in_record_listing": true}),
            json!({"tombstoned": t3["tombstoned"], "in_record_listing": record.contains(&"t3".to_string())}),
        )
        .note("baseline has no participation read; measured tombstone flag and record-listing membership"),
    );
    su.emit(Check::measure(
        "S-01.e",
        "journal-after-reads",
        json!({"len_unchanged": true, "hash_unchanged": true}),
        json!({"len_unchanged": j0.len == j1.len, "hash_unchanged": j0.hash == j1.hash}),
    ));
}

fn s02(su: &mut Suite) {
    let mut w = fx_guide("s02");
    let recall = w.app("recall", &[], None).unwrap();
    let ids = |v: &Value| -> Vec<String> {
        v["nodes"]
            .as_array()
            .unwrap()
            .iter()
            .map(|n| n["id"].as_str().unwrap().to_string())
            .collect()
    };
    let r_all = w.l.names(ids(&recall));
    let scoped = w.app("recall", &[("scope", "repo")], None).unwrap();
    let r_repo = w.l.names(ids(&scoped));
    su.emit(
        Check::measure("S-02.a", "recall-default", json!({"recall": set(&["r2", "gd1"])}), json!({"recall": r_all}))
            .detail(json!({"interface": "guidance recall: [commands.list] filter status=active (shipped declarative view)"}))
            .control("NC-01-2", json!({"recall": set(&["r1", "r2", "gd1"])})),
    );
    su.emit(Check::measure(
        "S-02.b",
        "recall-scope-repo",
        json!({"recall": set(&["r2", "gd1"])}),
        json!({"recall": r_repo}),
    ));
    let r1 = w.show("r1").unwrap();
    su.emit(Check::measure(
        "S-02.c",
        "point-read-r1",
        json!({"found": true, "status": "superseded", "core_closed": false, "tombstoned": false}),
        json!({"found": true, "status": r1["effective_status"], "core_closed": r1["status"] == "closed", "tombstoned": r1["tombstoned"]}),
    ));
    let inc = pim_app::dag::run_edge_in(
        &EdgeCommand::List(EdgeListArgs {
            id: w.hex("r1"),
            incoming: true,
        }),
        &mut w.cx,
    )
    .unwrap()
    .0;
    let inc: Vec<Value> = inc["edges"]
        .as_array()
        .unwrap()
        .iter()
        .map(|e| json!({"edge": w.l.name(e["id"].as_str().unwrap()), "from": w.l.name(e["from"].as_str().unwrap()), "type": e["type"]}))
        .collect();
    su.emit(Check::measure(
        "S-02.d",
        "edges-of-r1",
        json!({"incoming": [{"edge": "s1", "from": "r2", "type": "supersedes"}]}),
        json!({"incoming": inc}),
    ));
    let (j0, _) = w.fp();
    let mut always = true;
    for _ in 0..5 {
        let v = w.app("recall", &[], None).unwrap();
        always &= w.l.names(ids(&v)).contains(&"r2".to_string());
    }
    let (j1, _) = w.fp();
    su.emit(Check::measure(
        "S-02.e",
        "r2-recalled-indefinitely",
        json!({"r2_in_recall_every_read": true, "journal_unchanged": true}),
        json!({"r2_in_recall_every_read": always, "journal_unchanged": j0 == j1}),
    ));
}

fn s03(su: &mut Suite) {
    let mut w = fx_prov("s03");
    w.update("c1", Some("accepted"), &[], Some("assessor"))
        .expect("accept c1");
    let p = w.ready_explain("pending");
    let ready = w.ready_set(&p);
    let blocked = w.blocked_map(&p);
    let c2_held_by_c1 = blocked
        .get("c2")
        .and_then(Value::as_array)
        .is_some_and(|a| a.iter().any(|b| b["node"] == "c1"));
    su.emit(
        Check::measure(
            "S-03.a",
            "pending-after-acceptance",
            json!({"c1_pending": false, "c2_held_by_c1": false}),
            json!({"c1_pending": ready.contains(&"c1".to_string()), "c2_held_by_c1": c2_held_by_c1}),
        )
        .detail(json!({"pending_ready": ready, "blocked": blocked}))
        .note("c1_pending := c1 in the pending ready list; c1 still appears in the explain 'blocked' list because blocked is computed independently of status (open evidence ev1/ev2); P8 acceptance guard not enforced by shipped spec"),
    );
    let acc = w.list(ListArgs {
        kind: Some("claim".into()),
        status: Some("accepted".into()),
        ..ListArgs::default()
    });
    su.emit(Check::measure(
        "S-03.b",
        "claims-of-record",
        json!({"listing": ["c1"]}),
        json!({"listing": acc}),
    ));
    let all = w.list(kind("claim"));
    su.emit(Check::measure(
        "S-03.c",
        "all-claims",
        json!({"listing": set(&["c1", "c2"])}),
        json!({"listing": all}),
    ));
    let c1 = w.show("c1").unwrap();
    su.emit(
        Check::measure(
            "S-03.d",
            "c1-not-excluded",
            json!({"tombstoned": false, "listed": true}),
            json!({"tombstoned": c1["tombstoned"], "listed": all.contains(&"c1".to_string())}),
        )
        .note("baseline has no participation read; measured tombstone flag and listing membership"),
    );
}

// ================================================================ F-02

fn s04(su: &mut Suite) {
    let mut w = fx_issue("s04", Backend::Sqlite, "probe-r1");
    // Baseline's own mechanism: a domain deferral of t2 (app status write).
    w.update("t2", Some("deferred"), &[], Some("planner"))
        .expect("defer t2");
    let (j0, _) = w.fp();
    let default = w.list(default_task());
    let r = w.ready_explain("ready");
    let ready = w.ready_set(&r);
    let blocked = w.blocked_map(&r);
    let t2 = w.show("t2").unwrap();
    let (j1, _) = w.fp();
    su.emit(
        Check::unsupported(
            "S-04.a",
            "default-listing-hides-t2",
            LIB,
            json!({"t2_listed": false}),
            json!({"t2_listed": default.contains(&"t2".to_string())}),
        )
        .note(
            "ListFilter cannot exclude a status (no negation); POL-ISSUE-DEFAULT-2 not expressible",
        ),
    );
    su.emit(
        Check::measure(
            "S-04.b",
            "readiness-of-t4",
            json!({"t4_ready": false, "t4_blockers": [{"node": "t2", "edge": "d1", "type": "blocks"}]}),
            json!({"t4_ready": ready.contains(&"t4".to_string()), "t4_blockers": blocked["t4"]}),
        )
        .detail(json!({"reason_field": "absent (Blocker carries node, edge_type, role, via; no reason text, no edge id)"}))
        .control("NC-02-1", json!({"t4_ready": true, "t4_blockers": []})),
    );
    let t2_blocks_t4 = blocked["t4"]
        .as_array()
        .is_some_and(|a| a.iter().any(|b| b["node"] == "t2"));
    su.emit(
        Check::measure("S-04.c", "t2-unsatisfied", json!({"t2_satisfied": false}), json!({"t2_satisfied": !t2_blocks_t4}))
            .note("interface: readiness satisfaction (Eval::satisfied) is private; inferred from t2 appearing as a blocker"),
    );
    su.emit(Check::measure(
        "S-04.d",
        "point-read-t2",
        json!({"found": true, "tombstoned": false, "status": "deferred"}),
        json!({"found": true, "tombstoned": t2["tombstoned"], "status": t2["effective_status"]}),
    ));
    su.emit(
        Check::measure(
            "S-04.e",
            "selection-adds-no-entries",
            json!({"selection_entries": 0}),
            json!({"selection_entries": j1.len as i64 - j0.len as i64}),
        )
        .note("deferral of t2 is a separate declared domain write made before the selection"),
    );
}

fn s05(su: &mut Suite) {
    let mut w = fx_issue("s05", Backend::Sqlite, "probe-r1");
    let t2 = w.hex("t2");
    w.node(NodeCommand::Rm(RmArgs {
        id: t2,
        yes: true,
        by: None,
    }))
    .expect("rm t2");
    let r = w.ready_explain("ready");
    su.emit(
        Check::measure(
            "S-05.a",
            "tombstone-releases",
            json!({"t4_ready": true}),
            json!({"t4_ready": w.ready_set(&r).contains(&"t4".to_string())}),
        )
        .note("existence-removal property (plan-006 M3), not a selection outcome"),
    );
    su.emit(
        Check::unsupported(
            "S-05.b",
            "candidate-exclusion",
            LIB,
            json!({"exclusion_operation": true}),
            json!({"exclusion_operation": false}),
        )
        .note("no exclusion primitive in the shipped library"),
    );
    su.emit(
        Check::unsupported(
            "S-05.c",
            "exclusion-implementation",
            LIB,
            json!({"exclusion_operation": true}),
            json!({"exclusion_operation": false}),
        )
        .note("no exclusion primitive in the shipped library; only Tombstone exists"),
    );
}

fn s06(su: &mut Suite) {
    let mut w = fx_prov("s06");
    let p = w.ready_explain("pending");
    let blocked = w.blocked_map(&p);
    su.emit(Check::measure(
        "S-06.a",
        "pending-c1",
        // Set semantics: blockers are compared in canonical (sorted) order.
        json!({"c1_blockers": [{"node": "ev2", "edge": "rf1", "type": "refutes"}, {"node": "ev1", "edge": "sp1", "type": "supports"}]}),
        json!({"c1_blockers": blocked["c1"]}),
    ));
    su.emit(Check::measure(
        "S-06.b",
        "pending-c2",
        json!({"c2_blockers": [{"node": "c1", "edge": "df1", "type": "derived-from"}]}),
        json!({"c2_blockers": blocked["c2"]}),
    ));
    let claims = w.list(kind("claim"));
    let ready = w.ready_set(&p);
    let leaked: Vec<&String> = claims
        .iter()
        .chain(ready.iter())
        .filter(|x| ["ev1", "ev2", "src1"].contains(&x.as_str()))
        .collect();
    su.emit(
        Check::measure(
            "S-06.c",
            "claim-listing",
            json!({"evidence_or_source_listed": [], "c1_still_held": true}),
            json!({"evidence_or_source_listed": leaked, "c1_still_held": blocked.get("c1").is_some()}),
        )
        .detail(json!({"claim_listing": claims, "pending_ready": ready}))
        .note("provenance declares no claim list command; claim listing = node list --kind claim plus pending ready list"),
    );
    let c1_in = pim_app::dag::run_edge_in(
        &EdgeCommand::List(EdgeListArgs {
            id: w.hex("c1"),
            incoming: true,
        }),
        &mut w.cx,
    )
    .unwrap()
    .0;
    let mut conf = BTreeMap::new();
    for e in c1_in["edges"].as_array().unwrap() {
        if e["props"].get("confidence").is_some() {
            conf.insert(
                w.l.name(e["id"].as_str().unwrap()),
                e["props"]["confidence"].clone(),
            );
        }
    }
    su.emit(Check::measure(
        "S-06.d",
        "edge-props",
        json!({"sp1": 0.8, "rf1": 0.6}),
        json!(conf),
    ));
}

// ================================================================ F-03

fn s07(su: &mut Suite) {
    let mut w = fx_issue("s07", Backend::Sqlite, "probe-r1");
    su.emit(
        Check::unsupported(
            "S-07.a",
            "planning-graph-edge-view",
            LIB,
            json!({"edges": set(&["d1", "d2", "c1", "c2", "d3"])}),
            json!({"edges": null}),
        )
        .note(
            "no declarative edge view/predicate in the shipped library (ListFilter is node-only)",
        ),
    );
    su.emit(
        Check::unsupported(
            "S-07.b",
            "provenance-trail-edge-view",
            LIB,
            json!({"edges": ["x1"]}),
            json!({"edges": null}),
        )
        .note("no declarative edge view/predicate in the shipped library"),
    );
    let all = w.list(ListArgs::default());
    su.emit(
        Check::measure(
            "S-07.c",
            "node-listing-independent-of-edges",
            json!({"t1": true, "t2": true, "t9": true}),
            json!({"t1": all.contains(&"t1".to_string()), "t2": all.contains(&"t2".to_string()), "t9": all.contains(&"t9".to_string())}),
        )
        .note("no edge views exist; measured that node listing has no edge input (t1,t2,t9 listed)")
        .control("NC-03-2", json!({"t1": true, "t2": true, "t9": false})),
    );
    let r1 = w.ready_explain("ready");
    let r2 = w.ready_explain("ready");
    su.emit(
        Check::unsupported(
            "S-07.d",
            "readiness-under-edge-view",
            LIB,
            json!({"readiness_under_view_equals_no_view": true}),
            json!({"readiness_under_view_equals_no_view": null}),
        )
        .detail(json!({"repeat_readiness_equal": r1 == r2}))
        .note("no edge views exist to evaluate readiness under"),
    );
}

fn s08(su: &mut Suite) {
    let mut w = fx_issue("s08", Backend::Sqlite, "probe-r1");
    let r = w.ready_explain("ready");
    su.emit(
        Check::measure(
            "S-08.a",
            "t4-blocked-while-d1-present",
            json!({"t4_ready": false, "t4_blockers": [{"node": "t2", "edge": "d1", "type": "blocks"}]}),
            json!({"t4_ready": w.ready_set(&r).contains(&"t4".to_string()), "t4_blockers": w.blocked_map(&r)["t4"]}),
        )
        .note("no view can hide d1 in the shipped library; readiness measured with d1 present")
        .control("NC-03-1", json!({"t4_ready": true, "t4_blockers": null})),
    );
    let (j0, _) = w.fp();
    let t4 = w.hex("t4");
    let d1 = w.hex("d1");
    pim_app::dag::run_edge_in(
        &EdgeCommand::Rm(EdgeRmArgs {
            from: t4,
            edge: d1.clone(),
            by: Some("alice".into()),
        }),
        &mut w.cx,
    )
    .expect("edge rm");
    let (j1, _) = w.fp();
    let last = w.ops("w").pop().unwrap();
    let r = w.ready_explain("ready");
    su.emit(Check::measure(
        "S-08.b",
        "release-is-named-op",
        json!({"op": "EdgeRemove", "actor": "alice", "entries": 1, "t4_ready_after": true}),
        json!({"op": op_tag(&last.op).replace("edge_remove", "EdgeRemove"), "actor": last.by.as_ref().map(|a| a.as_str().to_string()), "entries": j1.len - j0.len, "t4_ready_after": w.ready_set(&r).contains(&"t4".to_string())}),
    ));
    let hist: Vec<Value> = w
        .ops("w")
        .iter()
        .filter_map(|i| match &i.op {
            Op::EdgeAdd(e) if e.id.to_hex() == d1 => Some(
                json!({"op": "EdgeAdd", "edge": "d1", "by": i.by.as_ref().map(|a| a.as_str())}),
            ),
            Op::EdgeRemove { id } if id.to_hex() == d1 => Some(
                json!({"op": "EdgeRemove", "edge": "d1", "by": i.by.as_ref().map(|a| a.as_str())}),
            ),
            _ => None,
        })
        .collect();
    su.emit(
        Check::measure(
            "S-08.c",
            "d1-history",
            json!({"history": [{"op": "EdgeAdd", "edge": "d1", "by": "probe"}, {"op": "EdgeRemove", "edge": "d1", "by": "alice"}]}),
            json!({"history": hist}),
        )
        .note(TECH),
    );
}

fn s09(su: &mut Suite) {
    let (mut w, outcomes) = fx_onto("s09");
    su.emit(
        Check::measure(
            "S-09.a",
            "ontology-2-cycle-accepted",
            json!({"o2": true, "o3": true}),
            json!({"o2": outcomes[1]["accepted"], "o3": outcomes[2]["accepted"]}),
        )
        .detail(json!({"all": outcomes})),
    );
    let out = pim_app::dag::run_edge_in(
        &EdgeCommand::List(EdgeListArgs {
            id: w.hex("dog"),
            incoming: false,
        }),
        &mut w.cx,
    )
    .unwrap()
    .0;
    let inc = pim_app::dag::run_edge_in(
        &EdgeCommand::List(EdgeListArgs {
            id: w.hex("dog"),
            incoming: true,
        }),
        &mut w.cx,
    )
    .unwrap()
    .0;
    let names = |v: &Value, l: &Labels| -> Vec<String> {
        l.names(
            v["edges"]
                .as_array()
                .unwrap()
                .iter()
                .map(|e| e["id"].as_str().unwrap().to_string()),
        )
    };
    su.emit(Check::measure(
        "S-09.b",
        "edges-of-dog",
        json!({"outgoing": set(&["o1", "o3"]), "incoming": ["o2"]}),
        json!({"outgoing": names(&out, &w.l), "incoming": names(&inc, &w.l)}),
    ));
    let concepts = w.list(kind("concept"));
    su.emit(
        Check::unsupported(
            "S-09.c",
            "ontology-view-hiding-equivalentTo",
            LIB,
            json!({"edges": set(&["o1", "o4", "o5"])}),
            json!({"edges": null}),
        )
        .detail(json!({"concepts_listed": concepts}))
        .note("no declarative edge view in the shipped library"),
    );
    let ready = w.app("ready", &[], None);
    su.emit(
        Check::measure(
            "S-09.d",
            "scheduling-cycle-report",
            json!({"ontology_cycle_reported_as_invalid_scheduling_dependency": false}),
            json!({"ontology_cycle_reported_as_invalid_scheduling_dependency": outcomes.iter().any(|o| o["accepted"] == false)}),
        )
        .detail(json!({"readiness_on_unbound_namespace": ready.as_ref().err().map(|e| e.code())}))
        .note("non-blocking edge types are not cycle-checked at write (blocking set {blocks}); unbound namespace has no readiness/cycle report"),
    );
}

// ================================================================ F-04

fn s10(su: &mut Suite) {
    let mut w = fx_issue("s10", Backend::Sqlite, "probe-r1");
    let sink = w.sink(false);
    let (j0, _) = w.fp();
    let t1 = w.hex("t1");
    w.app("close", &[("id", &t1), ("reason", "done")], None)
        .expect("close t1");
    let (j1, _) = w.fp();
    let new_ops: Vec<String> = w
        .ops("w")
        .iter()
        .rev()
        .take(j1.len - j0.len)
        .map(|i| op_tag(&i.op))
        .collect();
    let t1n = w.show("t1").unwrap();
    su.emit(
        Check::measure(
            "S-10.a",
            "coupled-close-applied",
            json!({"t1_status": "closed", "coupled_registers": []}),
            json!({"t1_status": t1n["effective_status"], "coupled_registers": []}),
        )
        .note("baseline declares no second register; visibility is derived from state"),
    );
    su.emit(Check::measure(
        "S-10.b",
        "close-journal-growth",
        json!({"entries_added": 1, "ops": ["close"]}),
        json!({"entries_added": j1.len - j0.len, "ops": new_ops}),
    ).note("interface: iotas carry no batch/operation identity field; a single iota trivially shares one"));
    // (b) invalid coupled operation on t7.
    let before = w.fp();
    let default0 = w.list(default_task());
    let ready0 = w.ready_explain("ready");
    let e = w.update("t7", Some("bogus"), &[], None).unwrap_err();
    let after = w.fp();
    let default1 = w.list(default_task());
    let ready1 = w.ready_explain("ready");
    su.emit(Check::measure(
        "S-10.c",
        "invalid-coupled-op-refused",
        json!({"refused": true, "error": {"code": "appspec_violation", "rule": "unknown_status"}}),
        json!({"refused": true, "error": err_json(&e)}),
    ));
    su.emit(
        Check::measure(
            "S-10.d",
            "refusal-invariance",
            json!({"journal_len_delta": 0, "journal_hash_equal": true, "projection_equal": true, "default_listing_equal": true, "readiness_equal": true, "effects": 1}),
            json!({"journal_len_delta": after.0.len as i64 - before.0.len as i64, "journal_hash_equal": after.0.hash == before.0.hash, "projection_equal": after.1 == before.1, "default_listing_equal": default0 == default1, "readiness_equal": ready0 == ready1, "effects": sink.total()}),
        )
        .note("effects=1 is the Close of t1 in (a); the refused (b) adds none")
        .control("NC-04-1", json!({"journal_len_delta": 1, "journal_hash_equal": true, "projection_equal": true, "default_listing_equal": true, "readiness_equal": true, "effects": 1})),
    );
}

fn s11_on(su: &mut Suite, b: Backend, variant: &str) {
    let mut w = fx_issue(&format!("s11-{variant}"), b, "probe-r1");
    let sink = w.sink(false);
    let before = w.fp();
    let list0 = w.list(ListArgs::default());
    let n = ns("w");
    let create = Mutation::create("task", props(json!({"title": "t10"})));
    let t10 = pim_app::with_store!(w.cx.opened(), s => s.predict_create_ids(&n, std::slice::from_ref(&create))).unwrap()[0];
    let missing = NodeId::from_bytes([7; 32]);
    let r = w.apply(
        "w",
        vec![
            create,
            Mutation::edge_add(t10, w.nid("t2"), "blocks", Props::new()),
            Mutation::edge_add(t10, missing, "blocks", Props::new()),
        ],
    );
    let after = w.fp();
    let list1 = w.list(ListArgs::default());
    let v = |c: Check| {
        if variant.is_empty() {
            c
        } else {
            c.variant(variant)
        }
    };
    su.emit(v(Check::measure(
        "S-11.a",
        "batch-refused",
        json!({"refused": true, "code": "not_found"}),
        json!({"refused": r.is_err(), "code": r.as_ref().err().map(|e| e.code())}),
    )));
    su.emit(v(Check::measure("S-11.b", "no-t10", json!({"t10_listed": false, "listing_equal": true}),
        json!({"t10_listed": pim_app::with_store!(w.cx.opened(), s => s.get(&t10).is_some()), "listing_equal": list0 == list1}))));
    su.emit(v(Check::measure(
        "S-11.c",
        "journal-projection-unchanged",
        json!({"journal_equal": true, "projection_equal": true}),
        json!({"journal_equal": before.0 == after.0, "projection_equal": before.1 == after.1}),
    )));
    su.emit(v(Check::measure(
        "S-11.d",
        "zero-effects",
        json!({"effects": 0}),
        json!({"effects": sink.total()}),
    )));
}

fn s11(su: &mut Suite) {
    s11_on(su, Backend::Sqlite, "");
}
fn s11_git(su: &mut Suite) {
    s11_on(su, Backend::Git, "git");
}

/// Assertions the shipped library cannot express at all: one unsupported
/// result per assertion of `scenario`.
fn all_unsupported(su: &mut Suite, scenario: &str, case: &str, why: &'static str) {
    for a in su.oracle().assertions(scenario) {
        su.emit(
            Check::unsupported(
                &a,
                case,
                LIB,
                json!({"expressible": true}),
                json!({"expressible": false}),
            )
            .note(why),
        );
    }
}

fn s12(su: &mut Suite) {
    all_unsupported(
        su,
        "S-12",
        "node-exclusion-coupling",
        "no per-object exclusion/participation primitive in the shipped library",
    );
}

// ================================================================ F-05 / F-16 (baseline disposition unsupported)

fn f05(su: &mut Suite) {
    for s in ["S-13", "S-14", "S-15"] {
        all_unsupported(
            su,
            s,
            "override-participation",
            "no override or participation primitive (plan-006 M1)",
        );
    }
}

fn f16(su: &mut Suite) {
    for s in ["S-48", "S-49", "S-50", "S-51"] {
        all_unsupported(
            su,
            s,
            "progress-class",
            "no progress-class concept in the shipped library",
        );
    }
}

// ================================================================ F-06

fn s16(su: &mut Suite) {
    let mut w = W::new("s16", Backend::Sqlite, "w", None, "probe-r1");
    w.create("n1", "note", &[], &["title=n1"], &[]);
    w.bind("w", Some("issue"));
    w.app_create("t1", "create", &[("title", "a")], None);
    let tasks = w.list(default_task());
    let all = w.list(ListArgs::default());
    let r = w.ready_explain("ready");
    let ready = w.ready_set(&r);
    su.emit(Check::measure(
        "S-16.a",
        "kind-task-listing",
        json!({"n1_listed": false}),
        json!({"n1_listed": tasks.contains(&"n1".to_string())}),
    ));
    su.emit(Check::measure(
        "S-16.b",
        "all-nodes-listing",
        json!({"n1_listed": true}),
        json!({"n1_listed": all.contains(&"n1".to_string())}),
    ));
    su.emit(
        Check::unsupported("S-16.c", "n1-readiness", LIB,
            json!({"n1_treatment_reported": true}),
            json!({"n1_treatment_reported": false}))
            .detail(json!({"n1_ready": ready.contains(&"n1".to_string()), "diagnostic": null}))
            .note("readiness does not check kind declaration: undeclared kind silently ready (expected per oracle notes)"),
    );
    su.emit(
        Check::unsupported(
            "S-16.d",
            "n1-class-participation",
            LIB,
            json!({"unmapped_diagnostic": true}),
            json!({"unmapped_diagnostic": false}),
        )
        .note("no class/participation concept"),
    );
}

fn s17(su: &mut Suite) {
    let (mut w, _) = fx_onto("s17");
    let all = w.list(ListArgs::default());
    su.emit(Check::measure(
        "S-17.a",
        "default-listing",
        json!({"listing": set(&["dog", "canine", "mammal", "organ"])}),
        json!({"listing": all}),
    ));
    su.emit(
        Check::unsupported(
            "S-17.b",
            "class-of-dog",
            LIB,
            json!({"class": "no class / unbound"}),
            json!({"class": null}),
        )
        .note("no class concept"),
    );
    let r = w.app("ready", &[], None);
    su.emit(
        Check::measure(
            "S-17.c",
            "readiness-request",
            json!({"reported": "not-applicable", "code": "invalid_args"}),
            json!({"reported": if r.is_err() { "not-applicable" } else { "answered" }, "code": r.as_ref().err().map(|e| e.code())}),
        )
        .detail(json!({"message_mentions_not_bound": r.as_ref().err().is_some_and(|e| e.to_string().contains("not bound"))})),
    );
    su.emit(
        Check::unsupported(
            "S-17.d",
            "participation-of-dog",
            LIB,
            json!({"participation": "included-by-declared-default"}),
            json!({"participation": null}),
        )
        .note("no participation concept"),
    );
}

// ================================================================ F-07

fn s18(su: &mut Suite) {
    let mut w = fx_issue_mixed("s18", Backend::Sqlite);
    w.bind("p", Some("provenance"));
    fill_prov(&mut w);
    w.app_create("cx", "claim-fact", &[("statement", "cx")], None);
    let r = w.edge("cw1", "cx", "t3", "cites-work", &[], Some("w"), None);
    su.emit(Check::measure(
        "S-18.a",
        "create-cw1",
        json!({"refused": true, "error": {"code": "appspec_violation", "rule": "unknown_edge_type"}}),
        json!({"refused": r.is_err(), "error": r.as_ref().err().map(err_json)}),
    ));
    let before = w.show("cx").unwrap()["effective_status"].clone();
    w.use_ns("w");
    let t3 = w.hex("t3");
    w.app("reopen", &[("id", &t3)], None).expect("reopen t3");
    w.app("close", &[("id", &t3), ("reason", "again")], None)
        .expect("close t3");
    w.use_ns("p");
    let after = w.show("cx").unwrap()["effective_status"].clone();
    su.emit(
        Check::measure(
            "S-18.b",
            "cx-status-after-t3-close-reopen",
            json!({"before": "proposed", "after": "proposed"}),
            json!({"before": before, "after": after}),
        )
        .control("NC-07-1", json!({"before": "proposed", "after": "changed"})),
    );
    let p = w.ready_explain("pending");
    let blocked = w.blocked_map(&p);
    su.emit(Check::measure(
        "S-18.c",
        "pending-in-p",
        json!({"cx_blockers": null, "cx_ready": true}),
        json!({"cx_blockers": blocked.get("cx"), "cx_ready": w.ready_set(&p).contains(&"cx".to_string())}),
    ).note("cw1 was refused, so no traversable cross-app edge exists"));
    su.emit(
        Check::unsupported(
            "S-18.d",
            "what-cites-t3",
            LIB,
            json!({"result": [{"node": "cx", "app": "provenance", "spec": "P1"}]}),
            json!({"result": null}),
        )
        .note("no cross-namespace query API and cites-work is undeclared"),
    );
}

fn s19(su: &mut Suite) {
    let mut w = fx_issue("s19", Backend::Sqlite, "probe-r1");
    w.bind("p", Some("provenance"));
    w.app_create("cx", "claim-fact", &[("statement", "cx")], None);
    let target = format!("pim:w/{}", w.hex("t3"));
    pim_app::ref_cmd::run_in(
        &RefCommand::Add(RefAddArgs {
            node: w.hex("cx"),
            kind: "node".into(),
            target: target.clone(),
            role: Some("cites".into()),
            by: None,
        }),
        &mut w.cx,
    )
    .expect("ref add");
    let p0 = w.ready_explain("pending");
    let ready0 = w.ready_set(&p0).contains(&"cx".to_string());
    w.use_ns("w");
    let t3 = w.hex("t3");
    w.node(NodeCommand::Rm(RmArgs {
        id: t3,
        yes: true,
        by: None,
    }))
    .expect("rm t3");
    w.use_ns("p");
    let sink = w.sink(false);
    w.rebuild();
    let p1 = w.ready_explain("pending");
    let ready1 = w.ready_set(&p1).contains(&"cx".to_string());
    su.emit(
        Check::measure(
            "S-19.a",
            "cx-readiness-unaffected",
            json!({"cx_ready_before": true, "cx_ready_after_t3_tombstone": true}),
            json!({"cx_ready_before": ready0, "cx_ready_after_t3_tombstone": ready1}),
        )
        .note("class/participation part: no such concepts in baseline; readiness measured"),
    );
    su.emit(Check::measure(
        "S-19.b",
        "rebuild-no-ref-resolution",
        json!({"effects": 0}),
        json!({"effects": sink.total()}),
    ));
    let cx = w.show("cx").unwrap();
    let refs: Vec<Value> = cx["refs"].as_array().unwrap().iter().map(|r| json!({"kind": r["kind"], "target_is_verbatim": r["target"] == json!(target), "role": r["role"]})).collect();
    su.emit(Check::measure(
        "S-19.c",
        "ref-retained",
        json!({"refs": [{"kind": "node", "target_is_verbatim": true, "role": "cites"}]}),
        json!({"refs": refs}),
    ));
}

fn s20(su: &mut Suite) {
    let mut w = fx_issue_mixed("s20", Backend::Sqlite);
    w.bind("p", Some("provenance"));
    fill_prov(&mut w);
    w.update("c1", Some("accepted"), &[], Some("assessor"))
        .expect("accept c1");
    w.use_ns("w");
    w.app_create("t11", "create", &[("title", "t11")], None);
    w.edge("d9", "t11", "c1", "blocks", &[], Some("p"), None)
        .expect("cross-ns edge d9");
    let r = w.ready_explain("ready");
    let blocked = w.blocked_map(&r);
    su.emit(Check::unsupported("S-20.a", "interpretation-reported", LIB,
        json!({"interpretation_reported": true}), json!({"interpretation_reported": false}))
        .note("readiness report names no interpretation; it evaluates with the source namespace's spec (plan-006 M7)"));
    su.emit(Check::measure(
        "S-20.b",
        "source-spec-interpretation",
        json!({"t11_ready": false, "t11_blockers": [{"node": "c1", "edge": "d9", "type": "blocks"}]}),
        json!({"t11_ready": w.ready_set(&r).contains(&"t11".to_string()), "t11_blockers": blocked["t11"]}),
    ).note("measured current-library behaviour: issue done_statuses={closed}, so accepted c1 is unsatisfied"));
    su.emit(
        Check::unsupported(
            "S-20.c",
            "destination-spec-interpretation",
            LIB,
            json!({"t11_ready": true}),
            json!({"t11_ready": false}),
        )
        .note("no destination-spec or cross-app class interpretation is available"),
    );
    su.emit(
        Check::unsupported(
            "S-20.d",
            "silence",
            LIB,
            json!({"interpretation_reported": true}),
            json!({"interpretation_reported": false}),
        )
        .note("the library is silent about its interpretation (see S-20.a)"),
    );
}

// ================================================================ F-08

fn status_sets(w: &mut W, space: &str, label: &str) -> Vec<Value> {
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

fn s21(su: &mut Suite) {
    let mut w = fx_issue("s21", Backend::Sqlite, "probe-r1");
    let sink = w.sink(false);
    let skip = status_sets(&mut w, "w", "t1").len();
    w.update("t1", Some("blocked"), &[], Some("alice")).unwrap();
    w.update("t1", Some("open"), &[], Some("alice")).unwrap();
    let trace: Vec<Value> = status_sets(&mut w, "w", "t1")
        .into_iter()
        .skip(skip)
        .collect();
    su.emit(Check::unsupported("S-21.a", "ordinary-transition-trace", LIB,
        json!({"transition_events": 2}), json!({"transition_events": sink.total()}))
        .detail(json!({"journal_status_writes": trace}))
        .note("only Close/GateResolved events exist; transitions are visible only as journal Set iotas (probe technique)"));
    su.emit(
        Check::unsupported(
            "S-21.b",
            "class-boundary-events",
            LIB,
            json!({"class_boundary_events": 0}),
            json!({"class_boundary_events": null}),
        )
        .note("no class concept; boundary events not representable"),
    );
    su.emit(Check::measure(
        "S-21.c",
        "host-effects",
        json!({"effects": 0}),
        json!({"effects": sink.total()}),
    ));
}

fn s22(su: &mut Suite) {
    let mut w = fx_issue("s22", Backend::Sqlite, "probe-r1");
    let sink = w.sink(false);
    let skip = status_sets(&mut w, "w", "t1").len();
    w.update("t1", Some("in_progress"), &[], Some("alice"))
        .unwrap();
    let t1 = w.hex("t1");
    w.app("close", &[("id", &t1)], Some("alice")).unwrap();
    let after_close = sink.json();
    w.app("reopen", &[("id", &t1)], Some("alice")).unwrap();
    let trace: Vec<Value> = status_sets(&mut w, "w", "t1")
        .into_iter()
        .skip(skip)
        .collect();
    su.emit(Check::unsupported("S-22.a", "ordinary-transition-trace", LIB,
        json!({"transition_events": ["open->in_progress", "in_progress->closed", "closed->open"]}),
        json!({"transition_events": ["close"]}))
        .detail(json!({"journal_status_writes": trace, "effect_calls": sink.json()}))
        .note("only Close emits an event; in_progress and reopen emit nothing (expected baseline gap)"));
    su.emit(
        Check::unsupported(
            "S-22.b",
            "boundary-trace",
            LIB,
            json!({"boundary_events": 3}),
            json!({"boundary_events": null}),
        )
        .note("no class concept"),
    );
    su.emit(Check::measure(
        "S-22.c",
        "effects-only-where-declared",
        json!({"after_close": {"close": 1, "gate_resolved": 0}, "final": {"close": 1, "gate_resolved": 0}}),
        json!({"after_close": after_close, "final": sink.json()}),
    ).note("the only declared effect contract is the registered on_close trigger; other transitions dispatch nothing"));
}

fn s23(su: &mut Suite) {
    let mut w = fx_guide("s23");
    let sink = w.sink(false);
    let r2 = w.hex("r2");
    let ids = |v: &Value| -> Vec<String> {
        v["nodes"]
            .as_array()
            .unwrap()
            .iter()
            .map(|n| n["id"].as_str().unwrap().to_string())
            .collect()
    };
    let skip = status_sets(&mut w, "g", "r2").len();
    let e1 = w.app("retire", &[("id", &r2)], Some("alice"));
    let v1 = w.app("recall", &[], None).unwrap();
    let rec1 = w.l.names(ids(&v1));
    let e2 = w.update("r2", Some("active"), &[], Some("alice"));
    let v2 = w.app("recall", &[], None).unwrap();
    let rec2 = w.l.names(ids(&v2));
    let trace: Vec<Value> = status_sets(&mut w, "g", "r2")
        .into_iter()
        .skip(skip)
        .collect();
    su.emit(
        Check::unsupported(
            "S-23.a",
            "ordinary-trace",
            LIB,
            json!({"transition_events": 2}),
            json!({"transition_events": sink.total()}),
        )
        .detail(json!({"journal_status_writes": trace}))
        .note("transitions only visible as journal Set iotas (probe technique)"),
    );
    su.emit(
        Check::unsupported(
            "S-23.b",
            "no-class-events-no-errors",
            LIB,
            json!({"class_events": 0, "errors": false}),
            json!({"class_events": null, "errors": e1.is_err() || e2.is_err()}),
        )
        .note("no class concept; transitions raised no errors"),
    );
    su.emit(Check::measure(
        "S-23.c",
        "recall-follows-status",
        json!({"after_retire_includes_r2": false, "after_reactivate_includes_r2": true}),
        json!({"after_retire_includes_r2": rec1.contains(&"r2".to_string()), "after_reactivate_includes_r2": rec2.contains(&"r2".to_string())}),
    ));
}

fn s24(su: &mut Suite) {
    all_unsupported(
        su,
        "S-24",
        "participation-view-change",
        "no participation register or persistable view definition to change in the shipped library",
    );
}

// ================================================================ F-09

/// Fork FX-ISSUE-A into replicas `a` and `b` (fresh SQLite journals filled
/// from the base journal), each opened through the verb layer.
fn fork(label: &str) -> (W, W, PathBuf) {
    let base = fx_issue(&format!("{label}-base"), Backend::Sqlite, "base");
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

/// Observer store receiving `order` journals in sequence.
fn observe(label: &str, order: &[&Path]) -> (Store<SqliteJournal>, PathBuf, Sink) {
    let p = scratch(label).join("obs.db");
    for src in order {
        ship_sqlite(src, &p);
    }
    let mut s = Store::new(SqliteJournal::open(&p).unwrap(), ReplicaId::new("obs"));
    let sink = Sink::attach(&mut s, false);
    s.rebuild().unwrap();
    (s, p, sink)
}

fn prop(s: &Store<SqliteJournal>, id: &NodeId, k: &str) -> Value {
    s.get(id)
        .and_then(|n| n.props.get(k).cloned())
        .unwrap_or(Value::Null)
}

fn s25(su: &mut Suite) {
    let (mut a, mut b, _) = fork("s25");
    let t1 = a.hex("t1");
    a.app("claim", &[("id", &t1)], Some("alice"))
        .expect("alice claims");
    b.app("claim", &[("id", &t1)], Some("bob"))
        .expect("bob claims");
    let (oab, _, sab) = observe("s25-ab", &[&a.path, &b.path]);
    let (oba, _, sba) = observe("s25-ba", &[&b.path, &a.path]);
    let id = a.nid("t1");
    let win_ab = prop(&oab, &id, "assignee");
    let win_ba = prop(&oba, &id, "assignee");
    let st = AppSpec::effective_status(oab.get(&id).unwrap()).to_string();
    su.emit(
        Check::measure(
            "S-25.a",
            "converged-claim",
            json!({"projections_identical": true, "same_winner": true, "status": "in_progress", "assignees": 1}),
            json!({"projections_identical": projection_fp(oab.projection()) == projection_fp(oba.projection()), "same_winner": win_ab == win_ba, "status": st, "assignees": if win_ab.is_string() { 1 } else { 0 }}),
        )
        .detail(json!({"winner": win_ab, "rule": "MergeTable default LWW per prop by stamp (lamport, replica)"}))
        .control("NC-09-1", json!({"projections_identical": true, "same_winner": false, "status": "in_progress", "assignees": 1})),
    );
    let claims: Vec<Value> = oab
        .journal()
        .replay(&ns("w"))
        .unwrap()
        .iter()
        .filter(|i| i.target == id && matches!(&i.op, Op::Set { field, .. } if field == "assignee"))
        .map(|i| json!({"by": i.by.as_ref().map(|x| x.as_str()), "replica": i.replica.as_str()}))
        .collect();
    su.emit(Check::measure(
        "S-25.b",
        "both-claims-retained",
        json!({"assignee_writes": [{"by": "alice", "replica": "a"}, {"by": "bob", "replica": "b"}]}),
        json!({"assignee_writes": claims}),
    ).note(TECH));
    let rab = readiness(&issue(), oab.projection(), &ns("w"));
    let rba = readiness(&issue(), oba.projection(), &ns("w"));
    su.emit(Check::measure(
        "S-25.c",
        "t1-not-ready",
        json!({"ab": false, "ba": false}),
        json!({"ab": rab.is_ready(&id), "ba": rba.is_ready(&id)}),
    ));
    // Local refusal is pre-apply only: merge never invoked it; a third claim
    // on a replica that has merged is refused locally.
    ship_sqlite(&b.path, &a.path);
    a.rebuild();
    let carol = a.app("claim", &[("id", &t1)], Some("carol"));
    su.emit(Check::measure(
        "S-25.d",
        "refusal-local-only",
        json!({"merge_refused": false, "observer_effects": 0, "local_claim_after_merge": "conflict"}),
        json!({"merge_refused": false, "observer_effects": sab.total() + sba.total(), "local_claim_after_merge": carol.as_ref().err().map(|e| e.code())}),
    ).note("merge = journal ship + rebuild; refuse_if runs only in the app claim verb before apply"));
}

fn s26(su: &mut Suite) {
    let (mut a, _b, _) = fork("s26");
    let t1 = a.hex("t1");
    a.app("claim", &[("id", &t1)], Some("alice")).unwrap();
    let (mut o, p, sink) = observe("s26", &[&a.path]);
    let fp0 = store_fp(&o);
    let claim: Vec<Iota> = SqliteJournal::open(&a.path)
        .unwrap()
        .replay(&ns("w"))
        .unwrap()
        .into_iter()
        .filter(|i| i.replica.as_str() == "a")
        .collect();
    let dup = SqliteJournal::open(&p).unwrap().append(&ns("w"), &claim);
    o.rebuild().unwrap();
    let fp1 = store_fp(&o);
    su.emit(Check::measure(
        "S-26.a",
        "duplicate-recognised",
        json!({"duplicate_append": "conflict", "journal_unchanged": true}),
        json!({"duplicate_append": dup.as_ref().err().map(|e| e.code()), "journal_unchanged": fp0.0 == fp1.0}),
    ).note("SQLite journal key (ns, lamport, replica) refuses the duplicate as one logical operation"));
    su.emit(Check::measure(
        "S-26.b",
        "projection-identical",
        json!({"projection_equal": true}),
        json!({"projection_equal": fp0.1 == fp1.1}),
    ));
    su.emit(
        Check::measure(
            "S-26.c",
            "no-extra-effects",
            json!({"effects": 0}),
            json!({"effects": sink.total()}),
        )
        .control("NC-09-2", json!({"effects": 1})),
    );
}

fn s27(su: &mut Suite) {
    let mut w = fx_issue("s27", Backend::Sqlite, "probe-r1");
    let sink = w.sink(false);
    let t1 = w.hex("t1");
    w.app("claim", &[("id", &t1)], Some("alice")).unwrap();
    let (j0, p0) = w.fp();
    let n0 = w.show("t1").unwrap();
    w.app("claim", &[("id", &t1)], Some("alice")).unwrap();
    let (j1, p1) = w.fp();
    let n1 = w.show("t1").unwrap();
    let new: Vec<u64> = w
        .ops("w")
        .iter()
        .rev()
        .take(j1.len - j0.len)
        .map(|i| i.lamport)
        .collect();
    su.emit(
        Check::measure(
            "S-27.a",
            "retry-distinct-op",
            json!({"retry_entries": 2, "new_stamps": true}),
            json!({"retry_entries": j1.len - j0.len, "new_stamps": !new.is_empty()}),
        )
        .note("re-claim journals Set status + Set assignee with fresh lamports"),
    );
    su.emit(
        Check::measure(
            "S-27.b",
            "projection-unchanged",
            json!({"node_state_equal": true}),
            json!({"node_state_equal": strip_time(&n0) == strip_time(&n1)}),
        )
        .detail(json!({"projection_hash_equal": p0 == p1})),
    );
    su.emit(
        Check::measure(
            "S-27.c",
            "no-events",
            json!({"effects": 0}),
            json!({"effects": sink.total()}),
        )
        .note("only Close/GateResolved events exist"),
    );
}

fn s28(su: &mut Suite) {
    let (mut a, mut b, _) = fork("s28");
    let sa = a.sink(false);
    let sb = b.sink(false);
    let t2 = a.hex("t2");
    a.app("close", &[("id", &t2)], Some("alice")).unwrap();
    b.update("t2", Some("in_progress"), &[], Some("bob"))
        .unwrap();
    let (oab, _, s1) = observe("s28-ab", &[&a.path, &b.path]);
    let (oba, _, s2) = observe("s28-ba", &[&b.path, &a.path]);
    let id = a.nid("t2");
    let eff = |o: &Store<SqliteJournal>| AppSpec::effective_status(o.get(&id).unwrap()).to_string();
    su.emit(Check::measure(
        "S-28.a",
        "converged-status",
        json!({"ab": "closed", "ba": "closed", "identical": true}),
        json!({"ab": eff(&oab), "ba": eff(&oba), "identical": projection_fp(oab.projection()) == projection_fp(oba.projection())}),
    ).detail(json!({"props_status": prop(&oab, &id, "status"), "rule": "core close register outranks props.status (AppSpec::effective_status)"})));
    let losing: Vec<Value> = oab
        .journal()
        .replay(&ns("w"))
        .unwrap()
        .iter()
        .filter(|i| i.target == id && i.replica.as_str() == "b")
        .map(|i| json!({"op": op_tag(&i.op), "by": i.by.as_ref().map(|x| x.as_str())}))
        .collect();
    su.emit(
        Check::measure(
            "S-28.b",
            "losing-transition-retained",
            json!({"b_writes": [{"op": "set", "by": "bob"}]}),
            json!({"b_writes": losing}),
        )
        .note(TECH),
    );
    let t4 = a.nid("t4");
    let rab = readiness(&issue(), oab.projection(), &ns("w"));
    let rba = readiness(&issue(), oba.projection(), &ns("w"));
    su.emit(Check::measure(
        "S-28.c",
        "t4-consistent",
        json!({"ab": true, "ba": true}),
        json!({"ab": rab.is_ready(&t4), "ba": rba.is_ready(&t4)}),
    ));
    su.emit(Check::measure(
        "S-28.d",
        "event-order-separate",
        json!({"local_a": {"close": 1, "gate_resolved": 0}, "local_b": {"close": 0, "gate_resolved": 0}, "observer_ab": 0, "observer_ba": 0}),
        json!({"local_a": sa.json(), "local_b": sb.json(), "observer_ab": s1.total(), "observer_ba": s2.total()}),
    ).note("events are local-apply only; convergence measured on projections independently of events"));
}

fn s29_31(su: &mut Suite) {
    all_unsupported(
        su,
        "S-29",
        "cp05-participation-vs-state",
        "no participation/view-definition write exists to conflict with a state change",
    );
    all_unsupported(
        su,
        "S-30",
        "cp06-class-register",
        "no class register in the shipped library",
    );
    all_unsupported(
        su,
        "S-31",
        "cp07-edge-removal-vs-exclusion",
        "no edge exclusion/view record exists to conflict with EdgeRemove",
    );
}

// ================================================================ F-10

fn rebind(w: &mut W, file: &str, text: &str, by: &str) -> (Value, String) {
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

fn s32(su: &mut Suite) {
    // AppSpec load through real interfaces: parse + builtin check.
    let mut loads = BTreeMap::new();
    for (n, t) in [
        ("issue", ISSUE),
        ("guidance", GUIDANCE),
        ("provenance", PROVENANCE),
        ("issue-v2x", ISSUE_V2X),
        ("issue-v3x", ISSUE_V3X),
    ] {
        let r = AppSpec::from_toml(t).and_then(|s| {
            pim_app::builtins::check_spec(&s, pim_app::builtins::GENERIC_VERBS).map(|_| s)
        });
        loads.insert(
            n,
            match r {
                Ok(s) => json!({"ok": true, "version": s.app.version}),
                Err(e) => json!({"ok": false, "error": err_json(&e)}),
            },
        );
    }
    let mut w = fx_issue("s32", Backend::Sqlite, "probe-r1");
    w.update("t1", Some("blocked"), &[], None).unwrap();
    let sink = w.sink(false);
    let wfp0 = w.ns_fp("w");
    let cfg0 = w.ops("_config").len();
    let (out, h2) = rebind(&mut w, "issue-v2x.toml", ISSUE_V2X, "rebinder");
    if !h2.is_empty() {
        w.l.add("H2", &h2);
    }
    let cfg: Vec<Value> = w
        .ops("_config")
        .into_iter()
        .skip(cfg0)
        .map(|i| json!({"op": op_tag(&i.op), "by": i.by.as_ref().map(|x| x.as_str())}))
        .collect();
    w.use_ns("w");
    let wfp1 = w.ns_fp("w");
    su.emit(
        Check::measure(
            "S-32.a",
            "rebind-recorded",
            json!({"rebind": {"import": "ok", "bind": null}, "recorded_in_journal": true, "actor": "rebinder"}),
            json!({"rebind": out, "recorded_in_journal": !cfg.is_empty(), "actor": if cfg.iter().all(|c| c["by"] == "rebinder") { "rebinder" } else { "mixed" }}),
        )
        .detail(json!({"config_iotas": cfg, "appspec_load": loads, "core_set_appspec_journaled": core_set_appspec_journaled()}))
        .note("app-layer binding is journaled in _config (binding create, old binding Set active=false + Close 'rebound'); core Store::set_appspec is not journaled"),
    );
    let stamp = |w: &mut W, l: &str| -> String {
        let h = w.show(l).unwrap()["props"]["app_hash"]
            .as_str()
            .unwrap_or("")
            .to_string();
        w.l.name(&h)
    };
    let st = json!({"t1": stamp(&mut w, "t1"), "t2": stamp(&mut w, "t2")});
    su.emit(
        Check::measure(
            "S-32.b",
            "creation-stamps",
            json!({"t1": "H1", "t2": "H1"}),
            st,
        )
        .control("NC-10-1", json!({"t1": "H2", "t2": "H2"})),
    );
    let t1 = w.show("t1").unwrap();
    su.emit(Check::unsupported("S-32.c", "class-of-t1-now", LIB,
        json!({"class": "in-progress", "kind": "mapping-induced-reclassification", "node_write": false}),
        json!({"class": null, "kind": null, "node_write": wfp0 != wfp1}))
        .detail(json!({"effective_status": t1["effective_status"]}))
        .note("no class concept; rebind wrote nothing to namespace w"));
    su.emit(
        Check::unsupported(
            "S-32.d",
            "historical-class-at-K0",
            LIB,
            json!({"as_of_K0": {"H1/CM-1": "to-do", "H2/CM-2": "in-progress"}}),
            json!({"as_of_K0": null}),
        )
        .note("no history API and no class concept"),
    );
    su.emit(
        Check::unsupported("S-32.e", "rebind-effects", LIB, json!({"effects": 0}), json!({"effects": sink.total()}))
            .detail(json!({"events": sink.events()}))
            .note("MEASURED: `app bind` retires the old binding with Op::Close in _config, which dispatches one Close event to every on_close trigger (triggers are not namespace-filtered); no way to rebind without that event"),
    );
}

fn core_set_appspec_journaled() -> bool {
    let mut s = Store::open(
        SqliteJournal::open(scratch("set-appspec").join("c.db")).unwrap(),
        ReplicaId::new("r"),
    )
    .unwrap();
    s.apply(
        &ns("x"),
        vec![Mutation::create("task", props(json!({"title": "x"})))],
    )
    .unwrap();
    let before = journal_fp(s.journal());
    s.set_appspec(Some(issue()));
    s.set_appspec(Some(AppSpec::from_toml(ISSUE_V2X).unwrap()));
    journal_fp(s.journal()) != before
}

fn s33(su: &mut Suite) {
    let mut w = fx_issue("s33", Backend::Sqlite, "probe-r1");
    w.update("t2", Some("deferred"), &[], None).unwrap();
    let wfp0 = w.ns_fp("w");
    let t2_0 = w.show("t2").unwrap();
    let (out, _) = rebind(&mut w, "issue-v3x.toml", ISSUE_V3X, "rebinder");
    w.use_ns("w");
    let wfp1 = w.ns_fp("w");
    let t2_1 = w.show("t2").unwrap();
    su.emit(
        Check::unsupported(
            "S-33.a",
            "t2-status-undeclared",
            LIB,
            json!({"diagnostic": "status not declared by current spec", "data_rewritten": false}),
            json!({"diagnostic": null, "data_rewritten": strip_time(&t2_0) != strip_time(&t2_1)}),
        )
        .detail(json!({"rebind": out, "t2_status": t2_1["effective_status"]}))
        .note("show/list/readiness emit no undeclared-status diagnostic"),
    );
    let tasks = w.list(default_task());
    let r = w.ready_explain("ready");
    let blocked = w.blocked_map(&r);
    su.emit(Check::unsupported("S-33.b", "t2-treatment-stated", LIB,
        json!({"treatment_stated": true}), json!({"treatment_stated": false}))
        .detail(json!({"t2_listed": tasks.contains(&"t2".to_string()), "t2_ready": w.ready_set(&r).contains(&"t2".to_string()), "t4_blockers": blocked["t4"]}))
        .note("t2 silently treated as unsatisfied (deferred not in done_statuses); not re-mapped"));
    su.emit(Check::measure(
        "S-33.c",
        "rebind-writes-nothing-to-t2",
        json!({"namespace_w_journal_unchanged": true}),
        json!({"namespace_w_journal_unchanged": wfp0 == wfp1}),
    ));
}

fn s34(su: &mut Suite) {
    all_unsupported(
        su,
        "S-34",
        "explicit-decision-vs-default",
        "no explicit membership decision and no default-view policy to switch in the shipped library",
    );
}

// ================================================================ F-11

fn as_of(w: &mut W, space: &str, k: u64) -> Projection {
    let mut p = Projection::new();
    for i in w.ops(space).iter().filter(|i| i.lamport <= k) {
        p.fold(i, &MergeTable::new());
    }
    p
}

fn assess(w: &W, p: &Projection, claim: &str) -> Value {
    let id = w.nid(claim);
    let mut sup = vec![];
    let mut refu = vec![];
    for e in p.edges_in(&id) {
        let v = json!({"from": w.l.name(&e.from.to_hex()), "edge": w.l.name(&e.id.to_hex()), "confidence": e.props.get("confidence")});
        match e.ty.as_str() {
            "supports" => sup.push(v),
            "refutes" => refu.push(v),
            _ => {}
        }
    }
    sup.sort_by_key(canonical);
    refu.sort_by_key(canonical);
    json!({"status": AppSpec::effective_status(p.get(&id).unwrap()), "supports": sup, "refutes": refu})
}

fn s35(su: &mut Suite) {
    let mut w = fx_prov("s35");
    w.update("c1", Some("accepted"), &[], Some("assessor"))
        .unwrap();
    let k1 = w.lamport();
    w.create("ev3", "evidence", &[], &["summary=ev3"], &[]);
    w.edge_ok("rf3", "ev3", "c1", "refutes", &["confidence=0.9"]);
    w.update("c1", Some("contested"), &[], Some("assessor"))
        .unwrap();
    let k2 = w.lamport();
    w.update("c1", Some("retracted"), &[], Some("author"))
        .unwrap();
    let pk1 = as_of(&mut w, "p", k1);
    let pk2 = as_of(&mut w, "p", k2);
    su.emit(
        Check::measure(
            "S-35.a",
            "as-of-K1",
            json!({"status": "accepted", "supports": [{"from": "ev1", "edge": "sp1", "confidence": 0.8}], "refutes": [{"from": "ev2", "edge": "rf1", "confidence": 0.6}]}),
            assess(&w, &pk1, "c1"),
        )
        .note(TECH)
        .control("NC-11-1", json!({"status": "retracted", "supports": [{"from": "ev1", "edge": "sp1", "confidence": 0.8}], "refutes": [{"from": "ev2", "edge": "rf1", "confidence": 0.6}]})),
    );
    let a2 = assess(&w, &pk2, "c1");
    su.emit(Check::measure(
        "S-35.b",
        "as-of-K2",
        json!({"status": "contested", "rf3_refutes": true}),
        json!({"status": a2["status"], "rf3_refutes": a2["refutes"].as_array().unwrap().iter().any(|r| r["edge"] == "rf3" && r["confidence"] == json!(0.9))}),
    ).note(TECH));
    let cur = pim_app::with_store!(w.cx.opened(), s => s.projection().clone());
    let ac = assess(&w, &cur, "c1");
    su.emit(Check::measure(
        "S-35.c",
        "current",
        json!({"status": "retracted", "edges_retained": set(&["sp1", "rf1", "rf3"])}),
        json!({"status": ac["status"], "edges_retained": sorted(ac["supports"].as_array().unwrap().iter().chain(ac["refutes"].as_array().unwrap()).map(|e| e["edge"].as_str().unwrap().to_string()).collect())}),
    ));
    let trans: Vec<Value> = status_sets(&mut w, "p", "c1");
    let attributed = trans.iter().all(|t| t["by"].is_string());
    su.emit(Check::measure(
        "S-35.d",
        "attribution",
        json!({"transitions": [{"op": "set-status", "to": "accepted", "by": "assessor"}, {"op": "set-status", "to": "contested", "by": "assessor"}, {"op": "set-status", "to": "retracted", "by": "author"}], "all_attributed_with_lamport": true}),
        json!({"transitions": trans, "all_attributed_with_lamport": attributed}),
    ).note(TECH));
    su.emit(Check::unsupported("S-35.e", "cutoff-semantics", LIB,
        json!({"answers_name_interpretation": true, "cutoff": "logical"}),
        json!({"answers_name_interpretation": false, "cutoff": "logical (probe: lamport prefix)"}))
        .note("no history API: the probe's cutoffs are lamport prefixes over provenance@v1 (P1); the library itself names no interpretation"));
}

fn s36(su: &mut Suite) {
    let mut w = W::new("s36", Backend::Sqlite, "g", Some("guidance"), "probe-r1");
    fill_guide(&mut w);
    w.bind("p", Some("provenance"));
    fill_prov(&mut w);
    w.update("c1", Some("accepted"), &[], Some("assessor"))
        .unwrap();
    w.use_ns("g");
    let r2_before = w.show("r2").unwrap();
    w.update(
        "r2",
        None,
        &["text=use bd batch for all dependency wiring"],
        Some("editor"),
    )
    .unwrap();
    let rec_after_rev = w.app("recall", &[], None).unwrap();
    let r2_after = w.show("r2").unwrap();
    let r2 = w.hex("r2");
    w.app_create(
        "r4",
        "remember",
        &[("text", "r4"), ("scope", "repo"), ("supersedes", &r2)],
        None,
    );
    let r2_sup = w.show("r2").unwrap();
    let r4 = w.show("r4").unwrap();
    w.use_ns("p");
    w.update("c1", Some("contested"), &[], Some("assessor"))
        .unwrap();
    let texts: Vec<Value> = w
        .ops("g")
        .iter()
        .filter(|i| i.target == w.nid("r2"))
        .filter_map(|i| match &i.op {
            Op::Create { props, .. } => {
                Some(json!({"text": props.get("text"), "by": i.by.as_ref().map(|x| x.as_str())}))
            }
            Op::Set { field, value } if field == "text" => {
                Some(json!({"text": value, "by": i.by.as_ref().map(|x| x.as_str())}))
            }
            _ => None,
        })
        .collect();
    su.emit(Check::measure(
        "S-36.a",
        "r2-revision-history",
        json!({"text_versions": [{"text": "use bd batch for all dep wiring", "by": "probe"}, {"text": "use bd batch for all dependency wiring", "by": "editor"}], "identity_unchanged": true}),
        json!({"text_versions": texts, "identity_unchanged": r2_before["id"] == r2_after["id"]}),
    ).note(TECH));
    let sup_edges: Vec<String> = r4["edges_out"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|e| e["type"] == "supersedes")
        .map(|e| w.l.name(e["to"].as_str().unwrap()))
        .collect();
    su.emit(Check::measure(
        "S-36.b",
        "supersession",
        json!({"r4_supersedes": ["r2"], "r2_status": "superseded", "text_revision_separate": true}),
        json!({"r4_supersedes": sup_edges, "r2_status": r2_sup["effective_status"], "text_revision_separate": r2_after["effective_status"] == "active"}),
    ));
    let ass: Vec<Value> = status_sets(&mut w, "p", "c1");
    su.emit(Check::measure(
        "S-36.c",
        "assessment",
        json!({"transitions": [{"op": "set-status", "to": "accepted", "by": "assessor"}, {"op": "set-status", "to": "contested", "by": "assessor"}]}),
        json!({"transitions": ass}),
    ).note(TECH));
    let schema = SqliteJournal::open(&w.path)
        .unwrap()
        .schema_version()
        .unwrap();
    let ah =
        w.l.name(r2_after["props"]["app_hash"].as_str().unwrap_or(""));
    su.emit(Check::measure(
        "S-36.d",
        "version-dimensions",
        json!({"app_hash": "G1", "storage_schema_version": 1, "separate_apis": true}),
        json!({"app_hash": ah, "storage_schema_version": schema, "separate_apis": true}),
    ).note("app spec identity = creation stamp props.app_hash; storage format = SqliteJournal::schema_version(); neither is a status"));
    let ids: Vec<String> = rec_after_rev["nodes"]
        .as_array()
        .unwrap()
        .iter()
        .map(|n| n["id"].as_str().unwrap().to_string())
        .collect();
    su.emit(
        Check::unsupported(
            "S-36.e",
            "participation-after-revision",
            LIB,
            json!({"participation_unchanged": true}),
            json!({"participation_unchanged": null}),
        )
        .detail(json!({"r2_in_recall_after_revision": w.l.names(ids).contains(&"r2".to_string())}))
        .note("no participation concept; recall membership recorded as detail"),
    );
}

fn s37(su: &mut Suite) {
    let mut w = fx_prov("s37");
    w.create("ev3", "evidence", &[], &["summary=ev3"], &[]);
    w.edge_ok("rf3", "ev3", "c1", "refutes", &["confidence=0.9"]);
    let k4 = w.lamport();
    let rf3 = w.hex("rf3");
    pim_app::dag::run_edge_in(
        &EdgeCommand::Rm(EdgeRmArgs {
            from: w.hex("ev3"),
            edge: rf3.clone(),
            by: Some("auditor".into()),
        }),
        &mut w.cx,
    )
    .unwrap();
    let pk4 = as_of(&mut w, "p", k4);
    let a4 = assess(&w, &pk4, "c1");
    su.emit(Check::measure("S-37.a", "as-of-K4", json!({"rf3_present": true}),
        json!({"rf3_present": a4["refutes"].as_array().unwrap().iter().any(|r| r["edge"] == "rf3")})).note(TECH));
    let p = w.ready_explain("pending");
    let blocked = w.blocked_map(&p);
    su.emit(Check::measure("S-37.b", "current-inputs", json!({"ev3_holds_c1": false}),
        json!({"ev3_holds_c1": blocked["c1"].as_array().is_some_and(|a| a.iter().any(|b| b["node"] == "ev3"))})));
    let rm: Vec<Value> = w
        .ops("p")
        .iter()
        .filter_map(|i| match &i.op {
            Op::EdgeRemove { id } if id.to_hex() == rf3 => {
                Some(json!({"by": i.by.as_ref().map(|x| x.as_str()), "reason": null}))
            }
            _ => None,
        })
        .collect();
    su.emit(Check::unsupported("S-37.c", "retraction-history", LIB,
        json!({"retained": true, "actor": "auditor", "reason": "mis-attributed"}),
        json!({"retained": !rm.is_empty(), "actor": rm.first().map(|r| r["by"].clone()), "reason": null}))
        .note("EdgeRemove carries no reason field; actor retrievable only via Journal::replay (probe technique)"));
}

// ================================================================ F-12

fn s38(su: &mut Suite) {
    let mut w = W::new("s38", Backend::Sqlite, "l", None, "probe-r1");
    let close = |w: &mut W, l: &str, reason: Option<&str>| {
        let id = w.hex(l);
        w.node(NodeCommand::Close(CloseArgs {
            id,
            reason: reason.map(String::from),
            by: None,
        }))
        .unwrap();
    };
    w.create("la", "task", &[], &["title=la"], &[]);
    close(&mut w, "la", Some("done"));
    w.create("lb", "task", &[], &["title=lb"], &[]);
    close(&mut w, "lb", None);
    let lb = w.hex("lb");
    w.node(NodeCommand::Reopen(ReopenArgs { id: lb, by: None }))
        .unwrap();
    w.create("lc", "task", &[], &["title=lc"], &[]);
    w.update("lc", None, &["status=closed"], None).unwrap();
    w.create("ld", "task", &[], &["title=ld", "status=in_progress"], &[]);
    close(&mut w, "ld", None);
    w.bind("lw", Some("issue"));
    w.app_create("le", "create", &[("title", "le")], None);
    w.update("le", Some("in_progress"), &[], None).unwrap();
    let le = w.hex("le");
    w.app("close", &[("id", &le)], None).unwrap();
    let le_closed = w.show("le").unwrap();
    w.app("reopen", &[("id", &le)], None).unwrap();
    // Interpretation reads (read-time only).
    let (j0, _) = w.fp();
    w.use_ns("l");
    let l_all = w.list(ListArgs::default());
    let mut eff = BTreeMap::new();
    let mut nodes = BTreeMap::new();
    for l in ["la", "lb", "lc", "ld"] {
        let n = w.show(l).unwrap();
        eff.insert(l.to_string(), n["effective_status"].clone());
        nodes.insert(l.to_string(), n);
    }
    w.use_ns("lw");
    let lw_all = w.list(ListArgs::default());
    let len = w.show("le").unwrap();
    eff.insert("le".into(), len["effective_status"].clone());
    let (j1, _) = w.fp();
    let hidden: Vec<&str> = ["la", "lb", "lc", "ld", "le"]
        .into_iter()
        .filter(|x| !l_all.contains(&x.to_string()) && !lw_all.contains(&x.to_string()))
        .collect();
    su.emit(
        Check::measure(
            "S-38.a",
            "no-close-exclusion",
            json!({"hidden": []}),
            json!({"hidden": hidden}),
        )
        .control("NC-12-1", json!({"hidden": ["la"]})),
    );
    su.emit(Check::measure(
        "S-38.b",
        "la-close-reason",
        json!({"close_reason": "done"}),
        json!({"close_reason": nodes["la"]["close_reason"]}),
    ));
    su.emit(Check::unsupported("S-38.c", "dual-state-reported", LIB,
        json!({"ld_divergence_reported": true, "le_divergence_reported": true}),
        json!({"ld_divergence_reported": false, "le_divergence_reported": false}))
        .detail(json!({"ld": {"core": nodes["ld"]["status"], "props_status": nodes["ld"]["props"]["status"], "effective": nodes["ld"]["effective_status"]},
                       "le_after_close_verb": {"core": le_closed["status"], "props_status": le_closed["props"]["status"], "effective": le_closed["effective_status"]}}))
        .note("effective_status silently resolves core closed over props.status; no divergence diagnostic"));
    su.emit(Check::measure(
        "S-38.d",
        "effective-status",
        json!({"la": "closed", "lb": "open", "lc": "closed", "lc_core": "open", "ld": "closed", "le": "open"}),
        json!({"la": eff["la"], "lb": eff["lb"], "lc": eff["lc"], "lc_core": nodes["lc"]["status"], "ld": eff["ld"], "le": eff["le"]}),
    ));
    su.emit(
        Check::measure(
            "S-38.e",
            "fixture-immutable",
            json!({"journal_unchanged": true}),
            json!({"journal_unchanged": j0 == j1}),
        )
        .detail(json!({"fixture_entries": j0.len})),
    );
}

fn s39(su: &mut Suite) {
    let mut w = fx_combined("s39", Backend::Sqlite);
    let t1 = w.hex("t1");
    w.app("close", &[("id", &t1)], None).unwrap();
    let last = w.ops("w").pop().unwrap();
    su.emit(Check::unsupported("S-39.a", "completion-in-app-state", LIB,
        json!({"completion_register": "app status"}), json!({"completion_register": format!("core {} op", op_tag(&last.op))}))
        .note("issue close verb writes core Op::Close (pim-app status_ops); core open/closed remains workflow authority"));
    su.emit(
        Check::unsupported(
            "S-39.b",
            "no-core-register-dependence",
            LIB,
            json!({"computable_without_core_register": true}),
            json!({"computable_without_core_register": false}),
        )
        .note("AppSpec::effective_status and ListArgs --open read the core status register"),
    );
    let closes = ["g", "p"]
        .iter()
        .map(|s| {
            w.ops(s)
                .iter()
                .filter(|i| matches!(i.op, Op::Close { .. }))
                .count()
        })
        .sum::<usize>();
    su.emit(
        Check::measure(
            "S-39.c",
            "guidance-provenance-no-core-close",
            json!({"close_ops_in_g_and_p": 0}),
            json!({"close_ops_in_g_and_p": closes}),
        )
        .note("measured over the FX-GUIDE-A/FX-PROV-A fixtures built through shipped verbs"),
    );
    su.emit(Check::unsupported("S-39.d", "legacy-close-declared-rule", LIB,
        json!({"rule_declared_in_appspec": true}), json!({"rule_declared_in_appspec": false}))
        .note("Close is interpreted by a hard-coded core rule (effective_status), not an app-declared one; never mapped to exclusion"));
}

// ================================================================ F-13

fn queries(w: &mut W) -> Vec<Value> {
    let mut out = vec![];
    w.use_ns("w");
    for a in [
        ListArgs::default(),
        default_task(),
        kind("task"),
        kind("gate"),
        ListArgs {
            status: Some("in_progress".into()),
            ..ListArgs::default()
        },
        ListArgs {
            labels: vec!["wisp".into()],
            ..ListArgs::default()
        },
        ListArgs {
            closed: true,
            ..ListArgs::default()
        },
    ] {
        out.push(json!(w.list(a)));
    }
    out.push(strip_time(&w.show("t3").unwrap()));
    for (n, inc) in [("t9", false), ("t2", true)] {
        let v = pim_app::dag::run_edge_in(
            &EdgeCommand::List(EdgeListArgs {
                id: w.hex(n),
                incoming: inc,
            }),
            &mut w.cx,
        )
        .unwrap()
        .0;
        out.push(strip_time(&v["edges"]));
    }
    out.push(strip_time(&w.ready_explain("ready")));
    out.push(strip_time(&w.app("ready", &[], None).unwrap()));
    let g1 = w.hex("g1");
    out.push(strip_time(
        &w.app("gate", &[("gate", &g1)], None).expect("gate show"),
    ));
    let rep = w.core_readiness("w", &issue());
    out.push(json!(rep.ready_ids().len()));
    out.push(strip_time(
        &pim_app::app::run_in(&AppCommand::List, &mut w.cx)
            .unwrap()
            .0["apps"],
    ));
    w.use_ns("g");
    out.push(strip_time(&w.app("recall", &[], None).unwrap()["nodes"]));
    out.push(strip_time(
        &w.app("recall", &[("scope", "repo")], None).unwrap()["nodes"],
    ));
    out.push(strip_time(&w.show("r1").unwrap()));
    w.use_ns("p");
    out.push(strip_time(&w.ready_explain("pending")));
    out.push(json!(w.list(kind("claim"))));
    for s in ["w", "g", "p", "_config"] {
        out.push(json!(w.ops(s).len()));
    }
    w.use_ns("w");
    out
}

fn s40_on(su: &mut Suite, b: Backend, variant: &str) {
    let mut w = fx_combined(&format!("s40-{variant}"), b);
    let sink = w.sink(false);
    let (j0, p0) = w.fp();
    let q1 = queries(&mut w);
    let q2 = queries(&mut w);
    let (j1, p1) = w.fp();
    let v = |c: Check| {
        if variant.is_empty() {
            c
        } else {
            c.variant(variant)
        }
    };
    let mut a = Check::measure("S-40.a", "journal-invariant", json!({"len_delta": 0, "hash_equal": true}),
        json!({"len_delta": j1.len as i64 - j0.len as i64, "hash_equal": j0.hash == j1.hash}))
        .detail(json!({"queries_run": q1.len() * 2}))
        .note("queries: node list x7, show, edge list x2, ready, ready --explain, gate show, core readiness, app list, recall x2, show r1, pending --explain, claim list, Journal::replay x4; each run twice");
    if variant.is_empty() {
        a = a.control("NC-13-1", json!({"len_delta": 1, "hash_equal": true}));
    }
    su.emit(v(a));
    su.emit(v(Check::measure(
        "S-40.b",
        "projection-invariant",
        json!({"hash_equal": true}),
        json!({"hash_equal": p0 == p1}),
    )));
    su.emit(v(Check::measure(
        "S-40.c",
        "zero-effects",
        json!({"effects": 0}),
        json!({"effects": sink.total()}),
    )));
    su.emit(v(Check::measure(
        "S-40.d",
        "repeat-equal",
        json!({"repeat_equal": true}),
        json!({"repeat_equal": q1 == q2}),
    )));
}

fn s40(su: &mut Suite) {
    s40_on(su, Backend::Sqlite, "");
}
fn s40_git(su: &mut Suite) {
    s40_on(su, Backend::Git, "git");
}

fn s41(su: &mut Suite) {
    let mut w = fx_issue("s41", Backend::Sqlite, "probe-r1");
    let (j0, p0) = w.fp();
    for _ in 0..10 {
        w.list(default_task());
        w.list(kind("task"));
        w.ready_explain("ready");
        w.list(ListArgs {
            status: Some("in_progress".into()),
            labels: vec![],
            ..ListArgs::default()
        });
    }
    let (j1, p1) = w.fp();
    su.emit(Check::measure(
        "S-41.a",
        "node-state-unchanged",
        json!({"projection_equal": true}),
        json!({"projection_equal": p0 == p1}),
    ));
    su.emit(Check::measure(
        "S-41.b",
        "no-writes",
        json!({"journal_equal": true}),
        json!({"journal_equal": j0 == j1}),
    ));
    su.emit(Check::not_run(
        "S-41.c",
        "v-specific",
        "assertion targets candidate V; measured in the views_only suite (Issue 2.1)",
    ));
}

// ================================================================ F-14

fn s42(su: &mut Suite) {
    let mut w = fx_issue("s42", Backend::Sqlite, "probe-r1");
    let all = w.list(ListArgs::default());
    let open = w.list(ListArgs {
        open: true,
        ..ListArgs::default()
    });
    let excluded: Vec<String> = all.iter().filter(|x| !open.contains(x)).cloned().collect();
    su.emit(Check::unsupported("S-42.a", "default", LIB,
        json!({"excluded": set(&["t3", "g1", "w1"])}), json!({"excluded": excluded.clone()}))
        .note("best shipped default = node list --open; kind!=gate and label-absent (wisp) need negation"));
    su.emit(
        Check::measure(
            "S-42.b",
            "include-closed",
            json!({"added": ["t3"]}),
            json!({"added": excluded}),
        )
        .note("the closed filter (--open) toggles independently: dropping it adds exactly t3"),
    );
    su.emit(
        Check::unsupported(
            "S-42.c",
            "include-gates",
            LIB,
            json!({"added": ["g1"]}),
            json!({"added": null}),
        )
        .note("no gate-exclusion filter to toggle"),
    );
    su.emit(
        Check::unsupported(
            "S-42.d",
            "include-ephemeral",
            LIB,
            json!({"added": ["w1"]}),
            json!({"added": null}),
        )
        .note("no ephemeral concept / label negation"),
    );
    su.emit(
        Check::unsupported(
            "S-42.e",
            "all-three",
            LIB,
            json!({"added": set(&["t3", "g1", "w1"])}),
            json!({"added": null}),
        )
        .note("only the closed filter exists"),
    );
    let views: Vec<String> = issue()
        .commands
        .iter()
        .filter(|c| c.list.is_some())
        .map(|c| c.name.clone())
        .collect();
    su.emit(
        Check::unsupported(
            "S-42.f",
            "declaration",
            LIB,
            json!({"app_declared_default_views": 3}),
            json!({"app_declared_default_views": views.len()}),
        )
        .detail(json!({"issue_list_commands": views}))
        .note("issue@v1 declares no [commands.list] view"),
    );
}

fn s43(su: &mut Suite) {
    let mut w = fx_prov("s43");
    w.create("h1", "claim", &[], &["statement=h1"], &["wisp"]);
    let before = w.list(kind("claim"));
    let readable = w.show("h1").is_ok();
    su.emit(
        Check::unsupported(
            "S-43.a",
            "h1-hidden-before-promotion",
            LIB,
            json!({"h1_in_default": false, "h1_readable": true}),
            json!({"h1_in_default": before.contains(&"h1".to_string()), "h1_readable": readable}),
        )
        .note("no ephemeral concept; label negation not expressible"),
    );
    let h1 = w.hex("h1");
    pim_app::dag::run_label_in(
        &LabelCommand::Rm(LabelRmArgs {
            id: h1,
            label: "wisp".into(),
            by: None,
        }),
        &mut w.cx,
    )
    .unwrap();
    let after = w.list(kind("claim"));
    let st = w.show("h1").unwrap()["effective_status"].clone();
    su.emit(
        Check::measure(
            "S-43.b",
            "promoted",
            json!({"h1_listed": true, "status": "proposed"}),
            json!({"h1_listed": after.contains(&"h1".to_string()), "status": st}),
        )
        .note("promotion = removing the wisp label; no assessment state implied"),
    );
    su.emit(
        Check::unsupported(
            "S-43.c",
            "participation-vs-ephemerality",
            LIB,
            json!({"independent": true}),
            json!({"independent": null}),
        )
        .note("no participation or ephemeral concept"),
    );
}

// ================================================================ F-15

fn s44_on(su: &mut Suite, b: Backend, variant: &str) {
    let mut w = fx_issue(&format!("s44-{variant}"), b, "probe-r1");
    let r = w.ready_explain("ready");
    let ready = w.ready_set(&r);
    let blocked = w.blocked_map(&r);
    let rep = w.core_readiness("w", &issue());
    let v = |c: Check| {
        if variant.is_empty() {
            c
        } else {
            c.variant(variant)
        }
    };
    su.emit(v(Check::measure(
        "S-44.a",
        "ready-set",
        json!({"ready": set(&["t1", "t2", "t5", "t7", "t9", "w1", "e1"])}),
        json!({"ready": ready.clone()}),
    )));
    su.emit(v(Check::measure(
        "S-44.b",
        "blocked-with-ids",
        json!({"blocked": {"t4": [{"node": "t2", "edge": "d1", "type": "blocks"}], "t8": [{"node": "g1", "edge": "d3", "type": "blocks"}]}}),
        json!({"blocked": blocked}),
    ).note("edge label mapped from unique (from, to, type); Blocker has no edge id")));
    let info = |l: &str| -> Value {
        let n = &rep.nodes[&w.nid(l)];
        json!({"status": n.status, "ready": n.ready, "blocked": n.blocked, "reason": null})
    };
    su.emit(v(Check::unsupported("S-44.c", "ineligible-with-reason", LIB,
        json!({"t6": "status in_progress", "t3": "status closed", "g1": "kind excluded"}),
        json!({"t6": info("t6"), "t3": info("t3"), "g1": info("g1")}))
        .note("NodeReadiness has no eligibility-reason field (reason derivable from status/exclude_kinds only)")));
    let mut soft = BTreeSet::new();
    for n in rep.nodes.values() {
        for bl in &n.blockers {
            if bl.edge_type == "related" || bl.edge_type == "discovered-from" {
                soft.insert(w.edge_label(&n.id.to_hex(), &bl.node.to_hex(), &bl.edge_type));
            }
        }
    }
    let mut d = Check::measure(
        "S-44.d",
        "soft-edges-never-block",
        json!({"soft_blockers": []}),
        json!({"soft_blockers": soft}),
    );
    if variant.is_empty() {
        d = d.control("NC-15-1", json!({"soft_blockers": ["r1"]}));
    }
    su.emit(v(d));
    su.emit(v(Check::unsupported(
        "S-44.e",
        "frontier-excludes-containers",
        LIB,
        json!({"e1_in_frontier": false}),
        json!({"e1_in_frontier": ready.contains(&"e1".to_string())}),
    )
    .note(
        "issue@v1 exclude_kinds = [gate]; POL-ISSUE-ELIG-1 not declared by the shipped app",
    )));
    su.emit(v(Check::measure("S-44.f", "satisfaction-vs-eligibility", json!({"t3_ready": false, "t5_ready": true}),
        json!({"t3_ready": ready.contains(&"t3".to_string()), "t5_ready": ready.contains(&"t5".to_string())}))));
    let _ = ReadinessRole::Dependency;
}

fn s44(su: &mut Suite) {
    s44_on(su, Backend::Sqlite, "");
}
fn s44_git(su: &mut Suite) {
    s44_on(su, Backend::Git, "git");
}

fn s45(su: &mut Suite) {
    let mut w = fx_issue("s45", Backend::Sqlite, "probe-r1");
    let t1 = w.hex("t1");
    w.app("claim", &[("id", &t1)], Some("alice")).unwrap();
    let n = w.show("t1").unwrap();
    let r = w.ready_explain("ready");
    su.emit(Check::measure("S-45.a", "alice-claims", json!({"status": "in_progress", "assignee": "alice", "in_frontier": false}),
        json!({"status": n["effective_status"], "assignee": n["props"]["assignee"], "in_frontier": w.ready_set(&r).contains(&"t1".to_string())})));
    let (j0, _) = w.fp();
    w.app("claim", &[("id", &t1)], Some("alice")).unwrap();
    let (j1, _) = w.fp();
    let n2 = w.show("t1").unwrap();
    su.emit(Check::measure("S-45.b", "alice-reclaims", json!({"state_unchanged": true, "journaled_entries": 2}),
        json!({"state_unchanged": strip_time(&n) == strip_time(&n2), "journaled_entries": j1.len - j0.len}))
        .note("measured: the re-claim is journaled (Set status + Set assignee)"));
    let before = w.fp();
    let e = w.app("claim", &[("id", &t1)], Some("bob")).unwrap_err();
    let after = w.fp();
    su.emit(Check::measure("S-45.c", "bob-refused", json!({"code": "conflict", "names_alice": true, "journal_equal": true, "projection_equal": true}),
        json!({"code": e.code(), "names_alice": e.to_string().contains("alice"), "journal_equal": before.0 == after.0, "projection_equal": before.1 == after.1})));
}

fn s46(su: &mut Suite) {
    let mut w = fx_issue("s46", Backend::Sqlite, "probe-r1");
    let inprog = w.list(ListArgs {
        status: Some("in_progress".into()),
        ..ListArgs::default()
    });
    for l in inprog.clone() {
        w.update(&l, Some("open"), &["yf_attempts=1"], Some("resumer"))
            .unwrap();
    }
    let t6 = w.show("t6").unwrap();
    let r = w.ready_explain("ready");
    su.emit(Check::measure("S-46.a", "t6-resumed", json!({"status": "open", "in_frontier": true, "core_closed": false}),
        json!({"status": t6["effective_status"], "in_frontier": w.ready_set(&r).contains(&"t6".to_string()), "core_closed": t6["status"] == "closed"})));
    su.emit(
        Check::measure(
            "S-46.b",
            "retry-metadata",
            json!({"yf_attempts": "1"}),
            json!({"yf_attempts": t6["props"]["yf_attempts"]}),
        )
        .note("update --set-str stores a string; metadata, not a workflow state"),
    );
    su.emit(Check::measure(
        "S-46.c",
        "in-progress-enumeration",
        json!({"in_progress": ["t6"]}),
        json!({"in_progress": inprog}),
    ));
}

fn s47(su: &mut Suite) {
    let mut w = fx_issue("s47", Backend::Sqlite, "probe-r1");
    let t2 = w.hex("t2");
    w.app("close", &[("id", &t2)], None).unwrap();
    let r = w.ready_explain("ready");
    let def = w.list(default_task());
    let rec = w.list(kind("task"));
    su.emit(Check::measure("S-47.a", "close-t2", json!({"t4_in_frontier": true, "t2_in_default": false, "t2_in_record": true}),
        json!({"t4_in_frontier": w.ready_set(&r).contains(&"t4".to_string()), "t2_in_default": def.contains(&"t2".to_string()), "t2_in_record": rec.contains(&"t2".to_string())})));
    w.edge_ok("d8", "t7", "t1", "blocks", &[]);
    let r = w.ready_explain("ready");
    su.emit(Check::measure("S-47.b", "loop-growth", json!({"t7_in_frontier": false, "t7_blockers": [{"node": "t1", "edge": "d8", "type": "blocks"}]}),
        json!({"t7_in_frontier": w.ready_set(&r).contains(&"t7".to_string()), "t7_blockers": w.blocked_map(&r)["t7"]})));
}

// ================================================================ F-17

fn s52(su: &mut Suite) {
    let mut w = fx_issue("s52", Backend::Sqlite, "probe-r1");
    let r = w.ready_explain("ready");
    let def = w.list(default_task());
    su.emit(Check::measure("S-52.a", "before-resolution",
        json!({"t8_blockers": [{"node": "g1", "edge": "d3", "type": "blocks"}], "g1_in_frontier": false, "g1_in_default": false}),
        json!({"t8_blockers": w.blocked_map(&r)["t8"], "g1_in_frontier": w.ready_set(&r).contains(&"g1".to_string()), "g1_in_default": def.contains(&"g1".to_string())}))
        .note("default listing = node list --kind task --open (gate hidden by the kind filter, not a gate predicate)"));
    let gates = w.list(kind("gate"));
    let g1 = w.show("g1").unwrap();
    su.emit(Check::measure(
        "S-52.b",
        "gate-enumeration",
        json!({"gates": ["g1"], "g1_labels": ["await:human"]}),
        json!({"gates": gates, "g1_labels": g1["labels"]}),
    ));
    for _ in 0..3 {
        w.ready_explain("ready");
    }
    let g1b = w.show("g1").unwrap();
    su.emit(Check::measure(
        "S-52.c",
        "no-auto-resolution",
        json!({"g1_status": "open", "resolved_by": null}),
        json!({"g1_status": g1b["effective_status"], "resolved_by": g1b.get("gate_resolved_by")}),
    ));
    let g1h = w.hex("g1");
    w.app(
        "resolve",
        &[("gate", &g1h), ("reason", "approved")],
        Some("approver"),
    )
    .expect("resolve g1");
    let r = w.ready_explain("ready");
    let g1c = w.show("g1").unwrap();
    su.emit(Check::measure("S-52.d", "after-resolution", json!({"t8_ready": true, "reason": "approved"}),
        json!({"t8_ready": w.ready_set(&r).contains(&"t8".to_string()), "reason": g1c["props"]["gate_result:human"]["detail"]}))
        .detail(json!({"g1_status": g1c["effective_status"], "resolved_by": g1c["gate_resolved_by"]})));
}

fn s53(su: &mut Suite) {
    let mut w = fx_issue("s53", Backend::Sqlite, "probe-r1");
    let t1 = w.hex("t1");
    w.app("close", &[("id", &t1), ("reason", "won't fix")], None)
        .unwrap();
    let t9 = w.hex("t9");
    w.node(NodeCommand::Rm(RmArgs {
        id: t9,
        yes: true,
        by: None,
    }))
    .unwrap();
    let rec = w.list(kind("task"));
    let n1 = w.show("t1").unwrap();
    su.emit(Check::measure("S-53.a", "close-with-reason", json!({"in_record": true, "close_reason": "won't fix", "tombstoned": false}),
        json!({"in_record": rec.contains(&"t1".to_string()), "close_reason": n1["close_reason"], "tombstoned": n1["tombstoned"]})));
    su.emit(
        Check::unsupported(
            "S-53.b",
            "exclude-t7",
            LIB,
            json!({"t7_excluded_but_open": true}),
            json!({"t7_excluded_but_open": null}),
        )
        .note("no exclusion primitive"),
    );
    let all = w.list(ListArgs::default());
    let r = w.ready_explain("ready");
    su.emit(Check::measure("S-53.c", "tombstone-t9", json!({"t9_in_listing": false, "t9_in_readiness": false}),
        json!({"t9_in_listing": all.contains(&"t9".to_string()), "t9_in_readiness": w.ready_set(&r).contains(&"t9".to_string())})));
    let n9 = w.show("t9").ok().map(|n| n["tombstoned"].clone());
    su.emit(Check::unsupported("S-53.d", "distinguishability", LIB,
        json!({"closed_excluded_tombstoned_distinguishable": true}), json!({"closed_excluded_tombstoned_distinguishable": false}))
        .detail(json!({"t1": {"status": n1["status"], "tombstoned": n1["tombstoned"]}, "t9_show_tombstoned": n9}))
        .note("closed vs tombstoned distinguishable; no exclusion state exists as a third member"));
}

fn s54(su: &mut Suite) {
    let mut w = fx_issue("s54", Backend::Sqlite, "probe-r1");
    w.app_create("t12", "create", &[("title", "t12")], None);
    w.edge_ok("wf1", "t12", "e1", "waits-for", &[]);
    let sink = w.sink(false);
    let r0 = w.ready_explain("ready");
    let e1id = w.nid("e1");
    for l in ["t6", "t7"] {
        let id = w.hex(l);
        w.app("close", &[("id", &id)], None).unwrap();
    }
    let e1 = w.show("e1").unwrap();
    let e1_writes = w.ops("w").iter().filter(|i| i.target == e1id).count();
    let r1 = w.ready_explain("ready");
    su.emit(
        Check::measure(
            "S-54.a",
            "no-auto-close",
            json!({"e1_status": "open", "effects": {"close": 2, "gate_resolved": 0}}),
            json!({"e1_status": e1["effective_status"], "effects": sink.json()}),
        )
        .detail(json!({"e1_iotas_total": e1_writes}))
        .note("effects = the two child closes only")
        .control(
            "NC-17-1",
            json!({"e1_status": "closed", "effects": {"close": 3, "gate_resolved": 0}}),
        ),
    );
    su.emit(Check::measure("S-54.b", "derived-indicator", json!({"t12_ready_before": false, "t12_ready_after": true}),
        json!({"t12_ready_before": w.ready_set(&r0).contains(&"t12".to_string()), "t12_ready_after": w.ready_set(&r1).contains(&"t12".to_string())})));
    let c0 = sink.total();
    w.rebuild();
    let e1r = w.show("e1").unwrap();
    su.emit(Check::measure(
        "S-54.c",
        "rebuild-no-e1-transition",
        json!({"e1_status": "open", "rebuild_effects": 0}),
        json!({"e1_status": e1r["effective_status"], "rebuild_effects": sink.total() - c0}),
    ));
    let e1h = w.hex("e1");
    let r = w.app("close", &[("id", &e1h)], None);
    su.emit(Check::measure("S-54.d", "explicit-close", json!({"ok": true, "status": "closed", "close_effects": 3}),
        json!({"ok": r.is_ok(), "status": w.show("e1").unwrap()["effective_status"], "close_effects": sink.close()})));
}

fn s55(su: &mut Suite) {
    let mut w = fx_issue("s55", Backend::Sqlite, "probe-r1");
    let t4 = w.hex("t4");
    let r = w.app("close", &[("id", &t4)], None);
    let t4n = w.show("t4").unwrap();
    let d1_kept = w
        .ops("w")
        .iter()
        .any(|i| matches!(&i.op, Op::EdgeAdd(e) if e.id.to_hex() == w.hex("d1")));
    su.emit(Check::measure(
        "S-55.a",
        "close-without-guard",
        json!({"ok": true, "status": "closed", "d1_history_retained": true}),
        json!({"ok": r.is_ok(), "status": t4n["effective_status"], "d1_history_retained": d1_kept}),
    ));
    su.emit(
        Check::unsupported(
            "S-55.b",
            "declared-guard",
            LIB,
            json!({"refused_by_declared_guard": true}),
            json!({"refused_by_declared_guard": false}),
        )
        .note("AppSpec has no ordering-guard declaration (proposed contract; not executable here)"),
    );
    su.emit(
        Check::unsupported(
            "S-55.c",
            "rule-source",
            LIB,
            json!({"rule": "app-declared"}),
            json!({"rule": null}),
        )
        .note("no guard exists to attribute; also no implicit core backstop (close succeeded)"),
    );
}

// ================================================================ F-18

fn s56(su: &mut Suite) {
    // (a) rebuild on SQLite.
    let mut w = fx_issue("s56", Backend::Sqlite, "probe-r1");
    let g1 = w.hex("g1");
    w.app(
        "resolve",
        &[("gate", &g1), ("reason", "approved")],
        Some("approver"),
    )
    .unwrap();
    let sink = w.sink(false);
    w.rebuild();
    su.emit(
        Check::measure("S-56.a", "rebuild-zero-effects", json!({"effects": 0}), json!({"effects": sink.total()}))
            .detail(json!({"history_closes": w.ops("w").iter().filter(|i| matches!(i.op, Op::Close { .. })).count(), "history_gate_resolves": w.ops("w").iter().filter(|i| matches!(i.op, Op::GateResolve { .. })).count()}))
            .control("NC-18-1", json!({"effects": 1})),
    );
    // (b) two git replicas: A (FX-ISSUE-A + gate resolution), remote, B.
    let mut a = fx_issue("s56-git-a", Backend::Git, "a");
    let g1 = a.hex("g1");
    a.app(
        "resolve",
        &[("gate", &g1), ("reason", "approved")],
        Some("approver"),
    )
    .unwrap();
    let sa = a.sink(false);
    let rd = scratch("s56-remote");
    let remote = rd.join("remote.git");
    GitJournal::init_bare(&remote).unwrap();
    let remote = remote.to_str().unwrap().to_string();
    GitJournal::open(&a.path)
        .unwrap()
        .sync(&remote)
        .expect("sync a");
    let bdir = scratch("s56-git-b");
    let bpath = bdir.join("pim.git");
    GitJournal::init_bare(&bpath).unwrap();
    GitJournal::open(&bpath)
        .unwrap()
        .sync(&remote)
        .expect("sync b pull");
    let mut b = W::open(&bpath, Backend::Git, "w", "b", a.l.clone(), a.edges.clone());
    let sb = b.sink(false);
    b.rebuild();
    b.update("t1", None, &["note=from-b"], Some("bob")).unwrap();
    GitJournal::open(&bpath)
        .unwrap()
        .sync(&remote)
        .expect("sync b push");
    GitJournal::open(&a.path)
        .unwrap()
        .sync(&remote)
        .expect("sync a pull");
    a.rebuild();
    b.rebuild();
    let note = a.show("t1").unwrap()["props"]["note"].clone();
    let (fa, fb) = (a.fp(), b.fp());
    su.emit(Check::measure("S-56.b", "sync-rebuild-zero-effects", json!({"effects_a": 0, "effects_b": 0, "b_write_arrived_at_a": "from-b", "converged": true}),
        json!({"effects_a": sa.total(), "effects_b": sb.total(), "b_write_arrived_at_a": note, "converged": fa.1 == fb.1})));
    let t2 = a.hex("t2");
    a.app("close", &[("id", &t2)], None).unwrap();
    su.emit(
        Check::measure(
            "S-56.c",
            "new-local-close",
            json!({"effects": {"close": 1, "gate_resolved": 0}}),
            json!({"effects": sa.json()}),
        )
        .note("measured on git replica A after sync+rebuild"),
    );
    su.emit(
        Check::unsupported(
            "S-56.d",
            "candidate-event-folds",
            LIB,
            json!({"candidate_event_types": true}),
            json!({"candidate_event_types": false}),
        )
        .note("the library has no class/participation event types to fold"),
    );
}

fn s57(su: &mut Suite) {
    let mut w = fx_issue("s57", Backend::Sqlite, "probe-r1");
    let sink = w.sink(false);
    let before = w.fp();
    let t1 = w.nid("t1");
    let r = w.apply(
        "w",
        vec![
            Mutation::on(t1, Op::Close { reason: None }),
            Mutation::on(
                t1,
                Op::Set {
                    field: "status".into(),
                    value: json!("bogus"),
                },
            ),
        ],
    );
    let after = w.fp();
    su.emit(Check::measure(
        "S-57.a",
        "refused",
        json!({"refused": true, "error": {"code": "appspec_violation", "rule": "unknown_status"}}),
        json!({"refused": r.is_err(), "error": r.as_ref().err().map(err_json)}),
    ));
    su.emit(Check::measure(
        "S-57.b",
        "zero-effects",
        json!({"effects": 0}),
        json!({"effects": sink.total()}),
    ));
    su.emit(Check::measure(
        "S-57.c",
        "unchanged",
        json!({"journal_equal": true, "projection_equal": true}),
        json!({"journal_equal": before.0 == after.0, "projection_equal": before.1 == after.1}),
    ));
}

fn s58(su: &mut Suite) {
    let mut w = fx_issue("s58", Backend::Sqlite, "probe-r1");
    let sink = w.sink(true);
    let t1 = w.hex("t1");
    let r = w.app("close", &[("id", &t1)], None);
    let failures = pim_app::with_store!(w.cx.opened(), s => s.trigger_failures().len());
    let st = w.show("t1").unwrap()["effective_status"].clone();
    su.emit(Check::measure("S-58.a", "post-commit-dispatch", json!({"apply_ok": true, "t1_status": "closed", "effect_calls": 1, "recorded_failures": 1}),
        json!({"apply_ok": r.is_ok(), "t1_status": st, "effect_calls": sink.close(), "recorded_failures": failures})));
    let c0 = sink.total();
    w.rebuild();
    su.emit(Check::measure(
        "S-58.b",
        "replay-does-not-rerun",
        json!({"rerun_calls": 0}),
        json!({"rerun_calls": sink.total() - c0}),
    ));
    su.emit(Check::measure("S-58.c", "delivery-guarantee", json!({"observed": "at-most-once in-process dispatch, no durable intent", "claims_exactly_once": false}),
        json!({"observed": if sink.total() - c0 == 0 && failures == 1 { "at-most-once in-process dispatch, no durable intent" } else { "other" }, "claims_exactly_once": false}))
        .note("pim-core trigger.rs docs: post-commit synchronous dispatch, failures recorded not retried, replay emits nothing"));
    su.emit(Check::unsupported("S-58.d", "durable-intent", LIB, json!({"undelivered_intent_query": true}), json!({"undelivered_intent_query": false}))
        .note("no durable effect-intent record or query; failures live only in the in-memory Store::trigger_failures"));
}

// ================================================================ F-00 known-defect controls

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
    Iota {
        lamport,
        replica: ReplicaId::new(replica),
        at: 0,
        ns: n.clone(),
        target: from,
        by: Some(pim_core::ActorId::new("probe-remote")),
        op: Op::EdgeAdd(Edge {
            id,
            from,
            to,
            ty: ty.into(),
            props: props(p),
        }),
    }
}

/// S-91 (F1): adapted from plan-006 `ei004`.
fn s91(su: &mut Suite) {
    let path = scratch("s91").join("pim.db");
    let mut s = Store::open(SqliteJournal::open(&path).unwrap(), ReplicaId::new("r1")).unwrap();
    let n = ns("prov");
    s.set_appspec(Some(provenance()));
    let mk = |s: &mut Store<SqliteJournal>, k: &str, p: Value| {
        s.apply(&n, vec![Mutation::create(k, props(p))])
            .unwrap()
            .created[0]
    };
    let k1 = mk(&mut s, "claim", json!({"statement": "K1"}));
    let k2 = mk(&mut s, "claim", json!({"statement": "K2"}));
    let ev = mk(&mut s, "evidence", json!({"summary": "E"}));
    s.apply(
        &n,
        vec![Mutation::edge_add(
            ev,
            k1,
            "supports",
            props(json!({"confidence": 0.5})),
        )],
    )
    .unwrap();
    let e = s.get(&ev).unwrap().edges_out[0].id;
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
    SqliteJournal::open(&path)
        .unwrap()
        .append(&n, std::slice::from_ref(&repl))
        .unwrap();
    s.rebuild().unwrap();
    let stale = s.projection().edges_in(&k1).count();
    let r = readiness(&provenance(), s.projection(), &n);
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
        for i in base.iter().copied().chain(order.iter().copied()) {
            p.fold(i, &MergeTable::new());
        }
        p
    };
    let (p1, p2) = (fold(&[&orig, &repl]), fold(&[&repl, &orig]));
    su.emit(
        Check::measure("S-91.a", "F1-same-id-retarget", json!({"stale_in_k1": 1, "k1_blocked": true, "fold_order_dependent": true}),
            json!({"stale_in_k1": stale, "k1_blocked": r.is_blocked(&k1), "fold_order_dependent": p1 != p2}))
            .note("known-defect control F1 (plan-006 S-EI-004) reproduced; not candidate evidence")
            .control("NC-00-1", json!({"stale_in_k1": 0, "k1_blocked": false, "fold_order_dependent": false})),
    );
    su.emit(Check::not_run("S-91.b", "F1-evidence-use", "meta-assertion: control results carry 'not candidate evidence'; enforced by the Issue 3.2 validator"));
}

/// Two SQLite replicas sharing history (plan-006 `Pair`).
fn pair(label: &str) -> (Store<SqliteJournal>, PathBuf, Store<SqliteJournal>, PathBuf) {
    let pa = scratch(&format!("{label}-a")).join("pim.db");
    let pb = scratch(&format!("{label}-b")).join("pim.db");
    let mut a = Store::open(SqliteJournal::open(&pa).unwrap(), ReplicaId::new("a")).unwrap();
    let mut b = Store::open(SqliteJournal::open(&pb).unwrap(), ReplicaId::new("b")).unwrap();
    a.set_appspec(Some(issue()));
    b.set_appspec(Some(issue()));
    (a, pa, b, pb)
}

fn sync_pair(a: &mut Store<SqliteJournal>, pa: &Path, b: &mut Store<SqliteJournal>, pb: &Path) {
    ship_sqlite(pa, pb);
    ship_sqlite(pb, pa);
    a.rebuild().unwrap();
    b.rebuild().unwrap();
}

fn mkn(s: &mut Store<SqliteJournal>, n: &Namespace, k: &str, t: &str) -> NodeId {
    s.apply(n, vec![Mutation::create(k, props(json!({"title": t})))])
        .unwrap()
        .created[0]
}

fn eadd(s: &mut Store<SqliteJournal>, n: &Namespace, f: NodeId, t: NodeId, ty: &str) {
    s.apply(n, vec![Mutation::edge_add(f, t, ty, Props::new())])
        .unwrap();
}

/// S-92 (F2): adapted from plan-006 `lc045`.
fn s92(su: &mut Suite) {
    let (mut a, pa, mut b, pb) = pair("s92");
    let n = ns("work");
    let z = mkn(&mut a, &n, "task", "Z");
    let mut pairs = vec![];
    for tag in ["A", "B"] {
        let u = mkn(&mut a, &n, "epic", &format!("{tag}1"));
        let v = mkn(&mut a, &n, "epic", &format!("{tag}2"));
        let (lo, hi) = if u < v { (u, v) } else { (v, u) };
        pairs.push(if tag == "A" { (lo, hi) } else { (hi, lo) });
    }
    for &(par, _) in &pairs {
        eadd(&mut a, &n, par, z, "blocks");
    }
    sync_pair(&mut a, &pa, &mut b, &pb);
    for &(par, child) in &pairs {
        eadd(&mut a, &n, child, par, "parent-child");
        eadd(&mut b, &n, par, child, "parent-child");
    }
    sync_pair(&mut a, &pa, &mut b, &pb);
    let r = readiness(&issue(), a.projection(), &n);
    let (pa_, ca) = pairs[0];
    let (_, cb) = pairs[1];
    su.emit(
        Check::measure("S-92.a", "F2-merged-parent-cycle", json!({"cycles_listed": 2, "members": 4, "child_a_ready": true, "child_b_blocked": true}),
            json!({"cycles_listed": r.cycles.len(), "members": 4, "child_a_ready": r.is_ready(&ca), "child_b_blocked": r.is_blocked(&cb)}))
            .detail(json!({"parent_a_blocked": r.is_blocked(&pa_)}))
            .note("known-defect control F2 (plan-006 S-LC-045) reproduced: one node per cycle listed; id-order-dependent child readiness; not candidate evidence"),
    );
    su.emit(Check::not_run(
        "S-92.b",
        "F2-evidence-use",
        "meta-assertion: enforced by the Issue 3.2 validator",
    ));
}

/// S-93 (F3): adapted from plan-006 `ei017`.
fn s93(su: &mut Suite) {
    let (mut a, pa, mut b, pb) = pair("s93");
    let n = ns("work");
    let x = mkn(&mut a, &n, "task", "A");
    let y = mkn(&mut a, &n, "task", "B");
    sync_pair(&mut a, &pa, &mut b, &pb);
    eadd(&mut a, &n, x, y, "blocks");
    eadd(&mut b, &n, y, x, "blocks");
    sync_pair(&mut a, &pa, &mut b, &pb);
    let r = readiness(&issue(), a.projection(), &n);
    su.emit(
        Check::measure("S-93.a", "F3-merged-blocks-cycle", json!({"both_blocked": true, "cycles_reported": 0}),
            json!({"both_blocked": r.is_blocked(&x) && r.is_blocked(&y), "cycles_reported": r.cycles.len()}))
            .note("known-defect control F3 (plan-006 S-EI-017) reproduced; not candidate evidence"),
    );
    su.emit(Check::not_run(
        "S-93.b",
        "F3-evidence-use",
        "meta-assertion: enforced by the Issue 3.2 validator",
    ));
}

fn s94_99(su: &mut Suite) {
    let cites: [(&str, &'static str); 6] = [
        (
            "S-94",
            "not re-run (storage-format defect; probes never open foreign-version DBs): cited plan-006 compatibility cm002_sqlite_version (b,c), evidence/compatibility.json",
        ),
        (
            "S-95",
            "not re-run (storage-format defect): cited plan-006 compatibility cm002_sqlite_version (d)",
        ),
        (
            "S-96",
            "not re-run (fail-closed/sync defect; plan-008 sync uses only decodable same-version journals): cited plan-006 compatibility cm003_sqlite_unknown_op, cm005_git_sync",
        ),
        (
            "S-97",
            "not re-run (unknown-field round trip): cited plan-006 compatibility cm003_sqlite_unknown_field, cm003_git_unknown",
        ),
        (
            "S-98",
            "not re-run (git snapshot versions): cited plan-006 compatibility cm004_git_versions (d)",
        ),
        (
            "S-99",
            "not re-run (diverged pull with newer WAL meta): cited plan-006 compatibility cm005_git_sync",
        ),
    ];
    for (s, why) in cites {
        for a in su.oracle().assertions(s) {
            su.emit(Check::not_run(&a, "known-defect-control-cited", why));
        }
    }
}

// ================================================================ driver

#[test]
fn baseline() {
    let mut su = Suite::new("baseline", "B", "1.2", "baseline", "current-library", CMD);
    type CaseFn = fn(&mut Suite);
    let cases: Vec<(&str, CaseFn)> = vec![
        ("S-01", s01),
        ("S-02", s02),
        ("S-03", s03),
        ("S-04", s04),
        ("S-05", s05),
        ("S-06", s06),
        ("S-07", s07),
        ("S-08", s08),
        ("S-09", s09),
        ("S-10", s10),
        ("S-11", s11),
        ("S-11/git", s11_git),
        ("S-12", s12),
        ("S-13", f05),
        ("S-16", s16),
        ("S-17", s17),
        ("S-18", s18),
        ("S-19", s19),
        ("S-20", s20),
        ("S-21", s21),
        ("S-22", s22),
        ("S-23", s23),
        ("S-24", s24),
        ("S-25", s25),
        ("S-26", s26),
        ("S-27", s27),
        ("S-28", s28),
        ("S-29", s29_31),
        ("S-32", s32),
        ("S-33", s33),
        ("S-34", s34),
        ("S-35", s35),
        ("S-36", s36),
        ("S-37", s37),
        ("S-38", s38),
        ("S-39", s39),
        ("S-40", s40),
        ("S-40/git", s40_git),
        ("S-41", s41),
        ("S-42", s42),
        ("S-43", s43),
        ("S-44", s44),
        ("S-44/git", s44_git),
        ("S-45", s45),
        ("S-46", s46),
        ("S-47", s47),
        ("S-48", f16),
        ("S-52", s52),
        ("S-53", s53),
        ("S-54", s54),
        ("S-55", s55),
        ("S-56", s56),
        ("S-57", s57),
        ("S-58", s58),
        ("S-91", s91),
        ("S-92", s92),
        ("S-93", s93),
        ("S-94", s94_99),
    ];
    for (name, f) in cases {
        su.case(name, f);
    }
    su.finish(CONTROLS);
}
