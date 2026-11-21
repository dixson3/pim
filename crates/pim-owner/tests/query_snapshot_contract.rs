//! query_snapshot_contract: owner-side coarse readiness (plan
//! `ladybugdb-query-memory-repair`, node `repair-queries`, design D7).
//!
//! * A client's readiness pass is ONE owner request (`Request::Readiness`,
//!   protocol 2), evaluated owner-side in one native snapshot, instead of
//!   one RPC per graph primitive.
//! * The result equals the Rust reference projection of the owner's own
//!   export (typed parity), including titles and live ids for display.
//! * Concurrent commits from another client are never half-observed.
//! * A transaction's own pending writes are visible to it, not to others.
//! * Namespace boundaries hold; an owner that is gone is an error, never an
//!   empty report.

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use pim_core::appspec::readiness::{GateRule, ReadinessQuery, ReadinessView};
use pim_core::model::Props;
use pim_core::{
    AppSpec, GraphRead, Iota, Journal, MemoryJournal, Mutation, Namespace, NodeId, ReplicaId,
    Store, Transactional,
};
use pim_owner::client::OwnerCommand;
use pim_owner::{Client, ClientOptions, RemoteSession, Runtime};
use serde_json::{Value, json};

const BIN: &str = env!("CARGO_BIN_EXE_pim-owner");
const ISSUE: &str = include_str!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../apps/compat/issue.toml"
));

struct Env {
    _tmp: tempfile::TempDir,
    root: PathBuf,
    rt: PathBuf,
    st: PathBuf,
    stores: std::sync::Mutex<Vec<PathBuf>>,
}

impl Env {
    fn new() -> Env {
        let tmp = tempfile::Builder::new()
            .prefix("qs")
            .tempdir_in("/tmp")
            .unwrap();
        let root = std::fs::canonicalize(tmp.path()).unwrap();
        Env {
            rt: root.join("rt"),
            st: root.join("st"),
            root,
            _tmp: tmp,
            stores: Default::default(),
        }
    }

    fn cmd(&self, args: &[&str]) -> Command {
        let mut c = Command::new(BIN);
        c.args(args)
            .env("PIM_OWNER_RUNTIME_DIR", &self.rt)
            .env("PIM_OWNER_STATE_DIR", &self.st)
            .env_remove("PIM_OWNER_FAULT")
            .stdin(Stdio::null());
        c
    }

    fn init(&self, name: &str) -> PathBuf {
        let p = self.root.join(name);
        let out = self
            .cmd(&["init", "--store-dir", p.to_str().unwrap()])
            .output()
            .unwrap();
        assert!(out.status.success(), "init: {out:?}");
        self.stores.lock().unwrap().push(p.clone());
        p
    }

    fn session(&self, store: &Path, replica: &str) -> RemoteSession {
        let mut o = ClientOptions::new(replica);
        o.runtime = Some(Runtime::at(self.rt.clone(), self.st.clone()).unwrap());
        o.owner = Some(OwnerCommand::new(BIN, &["serve"]).unwrap());
        o.serve_args = vec!["--idle-timeout-ms".into(), "60000".into()];
        Client::connect(store, o).unwrap().into_session()
    }

    fn stop(&self, store: &Path) {
        let _ = self
            .cmd(&[
                "stop",
                "--store-dir",
                store.to_str().unwrap(),
                "--wait-ms",
                "5000",
            ])
            .stdout(Stdio::null())
            .status();
    }
}

impl Drop for Env {
    fn drop(&mut self) {
        for s in self.stores.lock().unwrap().iter() {
            if s.exists() {
                self.stop(s);
            }
        }
    }
}

fn ns(s: &str) -> Namespace {
    Namespace::new(s)
}

fn titled(t: &str) -> Props {
    serde_json::from_value(json!({ "title": t })).unwrap()
}

fn query(n: &str, display: bool) -> ReadinessQuery {
    ReadinessQuery {
        spec: AppSpec::from_toml(ISSUE).unwrap(),
        ns: ns(n),
        gate: GateRule::ResolvedOrSatisfiedAt { now_ms: 1 },
        display,
        title_props: vec!["title".into(), "text".into()],
    }
}

/// One committed command creating `titles` in `n`; returns their ids.
fn create(s: &mut RemoteSession, n: &str, titles: &[&str]) -> Vec<NodeId> {
    s.begin().unwrap();
    let ids = s
        .apply(
            &ns(n),
            titles
                .iter()
                .map(|t| Mutation::create("task", titled(t)))
                .collect(),
        )
        .unwrap()
        .created;
    s.commit().unwrap();
    ids
}

fn edges(s: &mut RemoteSession, n: &str, e: &[(NodeId, NodeId, &str)]) {
    s.begin().unwrap();
    s.apply(
        &ns(n),
        e.iter()
            .map(|(a, b, t)| Mutation::edge_add(*a, *b, *t, Props::new()))
            .collect(),
    )
    .unwrap();
    s.commit().unwrap();
}

/// Reference projection of the owner's consistent export.
fn reference(s: &RemoteSession) -> Store<MemoryJournal> {
    let v: Value = s.with_client(|c| c.export()).unwrap();
    let events: Vec<Iota> = serde_json::from_value(v["events"].clone()).unwrap();
    let mut j = MemoryJournal::new();
    for i in &events {
        j.append(&i.ns, std::slice::from_ref(i)).unwrap();
    }
    let mut r = Store::open(j, ReplicaId::new("ref")).unwrap();
    r.rebuild().unwrap();
    r
}

/// Same answer through point RPCs (the pre-repair access shape).
struct PointRpc<'a>(&'a RemoteSession);

impl GraphRead for PointRpc<'_> {
    fn node(&self, id: &NodeId) -> pim_core::Result<Option<pim_core::Node>> {
        self.0.node(id)
    }
    fn merge_record(&self, id: &NodeId) -> pim_core::Result<Option<pim_core::NodeRecord>> {
        self.0.merge_record(id)
    }
    fn scan_nodes(
        &self,
        ns: Option<&Namespace>,
        after: Option<&NodeId>,
        limit: usize,
    ) -> pim_core::Result<Vec<pim_core::Node>> {
        self.0.scan_nodes(ns, after, limit)
    }
    fn outgoing(&self, id: &NodeId) -> pim_core::Result<Vec<pim_core::Edge>> {
        self.0.outgoing(id)
    }
    fn incoming(&self, id: &NodeId) -> pim_core::Result<Vec<pim_core::Edge>> {
        self.0.incoming(id)
    }
}

#[test]
fn readiness_is_one_owner_request_with_reference_parity() {
    let env = Env::new();
    let store = env.init("s");
    let mut w = env.session(&store, "w");
    let work = create(&mut w, "work", &["a", "b", "c", "d"]);
    let other = create(&mut w, "other", &["o1", "o2"]);
    edges(
        &mut w,
        "work",
        &[
            (work[0], work[1], "blocks"),
            (work[1], other[0], "blocks"),
            (work[3], work[2], "related"),
        ],
    );
    let r = env.session(&store, "r");
    let reference = reference(&r);
    let p = reference.projection();

    for n in ["work", "other", "absent"] {
        for display in [false, true] {
            let q = query(n, display);
            let before = r.request_count();
            let remote = r.readiness_view(&q).unwrap();
            assert_eq!(r.request_count() - before, 1, "{n}: one round trip");
            assert_eq!(remote, p.readiness_view(&q).unwrap(), "{n} parity");
            let before = r.request_count();
            let points = PointRpc(&r).readiness_view(&q).unwrap();
            assert_eq!(points, remote, "{n}: same as point RPCs");
            if n == "work" {
                assert!(r.request_count() - before > 4, "point shape is per node");
            }
        }
    }
    let v = r.readiness_view(&query("work", true)).unwrap();
    // a <- b <- o1 (other namespace): both a and b blocked.
    assert!(v.report.is_blocked(&work[0]) && v.report.is_blocked(&work[1]));
    assert!(v.report.is_ready(&work[2]) && v.report.is_ready(&work[3]));
    assert_eq!(v.titles[&work[0]], "a");
    // Namespace boundary: `work` holds only work nodes; the other
    // namespace's live ids come along only because it holds a blocker.
    assert!(v.report.nodes.keys().all(|id| work.contains(id)));
    assert_eq!(v.live_ids[&ns("other")], {
        let mut o = other.clone();
        o.sort();
        o
    });
    let o = r.readiness_view(&query("other", true)).unwrap();
    assert!(o.report.nodes.keys().all(|id| other.contains(id)));
    assert!(!o.live_ids.contains_key(&ns("work")));
}

#[test]
fn concurrent_commits_are_never_half_observed_by_a_readiness_pass() {
    const PAIRS: usize = 15;
    let env = Env::new();
    let store = env.init("s");
    let mut w = env.session(&store, "w");
    let r = env.session(&store, "r");
    let check = |v: &ReadinessView| {
        let ready = v.report.nodes.values().filter(|n| n.ready).count();
        let blocked = v.report.nodes.values().filter(|n| n.blocked).count();
        assert_eq!(ready, blocked, "half a pair: {v:?}");
        assert_eq!(v.report.nodes.len(), ready + blocked);
        assert_eq!(v.live_ids[&ns("pairs")].len(), v.report.nodes.len());
    };
    std::thread::scope(|sc| {
        let writer = sc.spawn(move || {
            for i in 0..PAIRS {
                w.begin().unwrap();
                let ids = w
                    .apply(
                        &ns("pairs"),
                        vec![
                            Mutation::create("task", titled(&format!("t{i}"))),
                            Mutation::create("task", titled(&format!("d{i}"))),
                        ],
                    )
                    .unwrap()
                    .created;
                w.apply(
                    &ns("pairs"),
                    vec![Mutation::edge_add(ids[0], ids[1], "blocks", Props::new())],
                )
                .unwrap();
                w.commit().unwrap();
            }
        });
        let mut sizes = std::collections::BTreeSet::new();
        loop {
            let done = writer.is_finished();
            let v = r.readiness_view(&query("pairs", true)).unwrap();
            check(&v);
            sizes.insert(v.report.nodes.len());
            if done {
                assert_eq!(v.report.nodes.len(), 2 * PAIRS);
                break;
            }
        }
        writer.join().unwrap();
        assert!(sizes.len() >= 2, "reader overlapped the writer: {sizes:?}");
    });
}

#[test]
fn a_transaction_sees_its_own_pending_writes_and_others_do_not() {
    let env = Env::new();
    let store = env.init("s");
    let mut a = env.session(&store, "a");
    let b = env.session(&store, "b");
    let head = create(&mut a, "work", &["head"])[0];
    let q = query("work", true);
    let committed = b.readiness_view(&q).unwrap();
    assert!(committed.report.is_ready(&head));

    a.begin().unwrap();
    let n = a
        .apply(
            &ns("work"),
            vec![Mutation::create("task", titled("pending"))],
        )
        .unwrap()
        .created[0];
    a.apply(
        &ns("work"),
        vec![Mutation::edge_add(head, n, "blocks", Props::new())],
    )
    .unwrap();
    let inside = a.readiness_view(&q).unwrap();
    assert!(inside.report.is_blocked(&head) && inside.report.is_ready(&n));
    assert_eq!(inside.titles[&n], "pending");
    assert_eq!(b.readiness_view(&q).unwrap(), committed, "isolation");
    a.rollback().unwrap();
    assert_eq!(a.readiness_view(&q).unwrap(), committed, "rolled back");
}

#[test]
fn an_unreachable_owner_is_an_error_not_an_empty_report() {
    let env = Env::new();
    let store = env.init("s");
    let mut w = env.session(&store, "w");
    create(&mut w, "work", &["x"]);
    let r = env.session(&store, "r");
    assert_eq!(
        r.readiness_view(&query("work", false))
            .unwrap()
            .report
            .nodes
            .len(),
        1
    );
    env.stop(&store);
    assert!(r.readiness_view(&query("work", false)).is_err());
    assert!(r.readiness_view(&query("work", true)).is_err());
}
