//! query_app_contract: the real app `readiness` verb on LadybugDB (plan
//! `ladybugdb-query-memory-repair`, node `repair-queries`, design D7).
//!
//! History is built only with real app commands (init/bind, node create,
//! edge add incl. cross-namespace, gate resolve, close). Then:
//!
//! * typed parity: the verb's JSON and human output on a `ladybug-memory:`
//!   store equal the same report over the Rust reference projection of the
//!   store's own journal, and equal the pre-repair rendering (per-primitive
//!   `readiness_with` + `NodeIds::new` over every namespace + one `node()`
//!   per title);
//! * the owner path (`ladybug:` served by a private owner) gives the same
//!   output, and a readiness report costs ONE owner request where the
//!   pre-repair shape costs one per primitive;
//! * concurrent commands from another client are never half-observed;
//!   later commits (close, gate resolve) are seen (no stale cache);
//! * namespace boundaries hold; an unreachable owner is an error.

// Every test here runs on a LadybugDB store or its owner.
#![cfg(feature = "ladybug")]

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::time::Duration;

use pim_app::store::{NodeIds, Opened};
use pim_app::{Context, builtins, dag, node};
use pim_core::appspec::readiness::{NodeReadiness, gate_resolved, readiness_with};
use pim_core::gate::{gate_satisfied, now_ms};
use pim_core::{
    AppSpec, GraphRead, Iota, Journal, MemoryJournal, Namespace, NodeId, ReplicaId, Store,
};
use serde_json::{Value, json};

/// Private owner runtime/state directories for this test binary.
fn owner_env() -> (PathBuf, PathBuf) {
    static DIRS: std::sync::OnceLock<(PathBuf, PathBuf)> = std::sync::OnceLock::new();
    DIRS.get_or_init(|| {
        use std::os::unix::fs::DirBuilderExt;
        let base = PathBuf::from(format!(
            "/tmp/pim-qapp-{}",
            std::env::var("USER").unwrap_or_default()
        ));
        let (rt, st) = (base.join("rt"), base.join("st"));
        for d in [&base, &rt, &st] {
            std::fs::DirBuilder::new()
                .recursive(true)
                .mode(0o700)
                .create(d)
                .unwrap();
        }
        // SAFETY: once, under the OnceLock, before any store is opened.
        unsafe {
            std::env::set_var("PIM_OWNER_RUNTIME_DIR", &rt);
            std::env::set_var("PIM_OWNER_STATE_DIR", &st);
        }
        (rt, st)
    })
    .clone()
}

fn locator(store: &str, replica: &str) -> pim_app::StoreLocator {
    pim_app::StoreLocator {
        store: Some(store.into()),
        namespace: Some("work".into()),
        replica: Some(replica.into()),
        actor: Some("tester".into()),
        ..pim_app::StoreLocator::default()
    }
}

fn create(cx: &mut Context, kind: &str, title: &str) -> String {
    let (v, _) = node::run_in(
        &node::NodeCommand::Create(node::CreateArgs {
            kind: kind.into(),
            // A gate carries a human-approval gate spec (`pim_core::gate`).
            props: if kind == "gate" {
                vec![
                    r#"gate={"composition":{"mode":"all"},"conditions":[{"id":"approve","kind":"human"}]}"#
                        .into(),
                ]
            } else {
                vec![]
            },
            prop_strs: vec![format!("title={title}")],
            labels: vec![],
            by: None,
        }),
        cx,
    )
    .unwrap();
    v["node"]["id"].as_str().unwrap().to_string()
}

fn edge(cx: &mut Context, from: &str, to: &str, ty: &str, to_ns: Option<&str>) {
    dag::run_edge_in(
        &dag::EdgeCommand::Add(dag::EdgeAddArgs {
            from: from.into(),
            to: to.into(),
            ty: ty.into(),
            props: vec![],
            to_namespace: to_ns.map(Into::into),
            by: None,
        }),
        cx,
    )
    .unwrap();
}

fn events_of(cx: &Context) -> Vec<Iota> {
    match &cx.handle.opened {
        Opened::Ladybug(l) => l.store().export().unwrap().events(),
        _ => panic!("not a local ladybug handle"),
    }
}

fn reference(events: &[Iota]) -> Store<MemoryJournal> {
    let mut j = MemoryJournal::new();
    for i in events {
        j.append(&i.ns, std::slice::from_ref(i)).unwrap();
    }
    let mut r = Store::open(j, ReplicaId::new("ref")).unwrap();
    r.rebuild().unwrap();
    r
}

fn spec_ns(cx: &mut Context) -> (AppSpec, Namespace) {
    let r = cx.enter_user().unwrap().clone();
    (r.spec.unwrap(), r.ns)
}

/// The pre-repair rendering of the readiness verb (point primitives,
/// all-namespace id index, one `node()` per title), human text only.
fn legacy_human<R: GraphRead + ?Sized>(store: &R, ns: &Namespace, spec: &AppSpec) -> String {
    let now = now_ms();
    let gate = |n: &pim_core::Node| gate_resolved(n) || gate_satisfied(n, now);
    let report = readiness_with(spec, store, ns, &gate).unwrap();
    let title = |n: &NodeReadiness| -> String {
        store
            .node(&n.id)
            .unwrap()
            .as_ref()
            .and_then(|node| node.props.get("title").or(node.props.get("text")))
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string()
    };
    let ready: Vec<&NodeReadiness> = report.nodes.values().filter(|n| n.ready).collect();
    let blocked: Vec<&NodeReadiness> = report.nodes.values().filter(|n| n.blocked).collect();
    let ids = NodeIds::new(store).unwrap();
    let mut human = format!("{} ready ({}):", ready.len(), spec.app.name);
    for n in &ready {
        human.push_str(&format!(
            "\n  {} [{}] {}",
            ids.display(&n.id),
            n.kind,
            title(n)
        ));
    }
    human.push_str(&format!("\n{} blocked:", blocked.len()));
    for n in &blocked {
        let by: Vec<String> = n
            .blockers
            .iter()
            .map(|b| format!("{} via {}", ids.display(&b.node), b.edge_type))
            .collect();
        human.push_str(&format!(
            "\n  {} [{}] {} <- {}",
            ids.display(&n.id),
            n.kind,
            title(n),
            by.join(", ")
        ));
    }
    human
}

struct Fixture {
    work: BTreeMap<String, String>,
    other: String,
}

/// Issue app bound to `work`; a dependency chain, an open and a resolved
/// gate, a closed blocker, a parent/children epic and a blocker in the
/// unbound namespace `other`.
fn build(cx: &mut Context, dir: &Path) -> Fixture {
    pim_app::init::run_in(cx, dir, Some("issue"), &Default::default()).unwrap();
    let mut work = BTreeMap::new();
    for (name, kind) in [
        ("a", "task"),
        ("b", "task"),
        ("c", "task"),
        ("done", "task"),
        ("g-open", "gate"),
        ("g-res", "gate"),
        ("t-gate", "task"),
        ("t-res", "task"),
        ("epic", "epic"),
        ("child", "task"),
        ("waiter", "task"),
        ("x-blocked", "task"),
    ] {
        work.insert(name.to_string(), create(cx, kind, name));
    }
    cx.locator.namespace = Some("other".into());
    let other = create(cx, "task", "o-open");
    cx.locator.namespace = Some("work".into());
    let w = |k: &str| work[k].clone();
    edge(cx, &w("a"), &w("b"), "blocks", None);
    edge(cx, &w("b"), &w("c"), "blocks", None);
    edge(cx, &w("c"), &w("done"), "blocks", None);
    edge(cx, &w("t-gate"), &w("g-open"), "blocks", None);
    edge(cx, &w("t-res"), &w("g-res"), "blocks", None);
    edge(cx, &w("child"), &w("epic"), "parent-child", None);
    edge(cx, &w("waiter"), &w("epic"), "waits-for", None);
    edge(cx, &w("x-blocked"), &other, "blocks", Some("other"));
    node::run_in(
        &node::NodeCommand::Close(node::CloseArgs {
            id: w("done"),
            reason: None,
            by: None,
        }),
        cx,
    )
    .unwrap();
    builtins::gate_resolve::run(
        cx,
        &builtins::gate_resolve::ResolveOpts {
            gate: w("g-res"),
            condition: Some("approve".into()),
            ..Default::default()
        },
    )
    .unwrap();
    Fixture { work, other }
}

fn ids_of(v: &Value, key: &str) -> BTreeSet<String> {
    v[key]
        .as_array()
        .unwrap()
        .iter()
        .map(|n| n["id"].as_str().unwrap().to_string())
        .collect()
}

/// Serve `store` in this process (no owner executable in this crate's
/// tests); returns the join handle once the owner is ready.
fn serve(store: &Path) -> std::thread::JoinHandle<pim_owner::Result<pim_owner::ServeOutcome>> {
    let (rt, st) = owner_env();
    let mut cfg = pim_owner::OwnerConfig::new(store);
    cfg.runtime = Some(pim_owner::Runtime::at(rt, st).unwrap());
    let (tx, rx) = std::sync::mpsc::channel();
    let h = std::thread::spawn(move || {
        pim_owner::serve(cfg, move |_| {
            let _ = tx.send(());
        })
    });
    rx.recv_timeout(Duration::from_secs(30))
        .expect("owner ready");
    h
}

#[test]
fn readiness_verb_parity_on_memory_and_owner_paths_with_one_owner_request() {
    owner_env();
    let tmp = tempfile::tempdir().unwrap();
    let d = tmp.path();
    let mut m = pim_app::open(
        &locator("ladybug-memory:", "r-m"),
        d,
        pim_app::OpenMode::Create,
    )
    .unwrap();
    let f = build(&mut m, d);
    let (spec, ns) = spec_ns(&mut m);
    assert_eq!(ns, Namespace::new("work"));

    // Memory path vs the Rust reference and vs the pre-repair rendering.
    let (mv, mh) = builtins::readiness::run(&mut m, true).unwrap();
    let events = events_of(&m);
    let reference = reference(&events);
    let p = reference.projection();
    let (rv, rh) = builtins::readiness::report(true, p, &ns, &spec).unwrap();
    assert_eq!(mv, rv, "typed parity with the reference");
    assert_eq!(mh, rh);
    assert_eq!(mh, legacy_human(p, &ns, &spec), "pre-repair rendering");
    let local = match &m.handle.opened {
        Opened::Ladybug(l) => l,
        _ => unreachable!(),
    };
    assert_eq!(mh, legacy_human(local, &ns, &spec));

    // What the fixture claims.
    let w = |k: &str| f.work[k].clone();
    let blocked = ids_of(&mv, "blocked");
    let ready = ids_of(&mv, "ready");
    for k in ["a", "b", "t-gate", "x-blocked", "waiter"] {
        assert!(blocked.contains(&w(k)), "{k} blocked: {mh}");
    }
    for k in ["c", "t-res", "child"] {
        assert!(ready.contains(&w(k)), "{k} ready: {mh}");
    }
    // Namespace boundary: only `work` nodes are reported; the `other`
    // blocker is displayed but never listed as work.
    let all_work: BTreeSet<String> = f.work.values().cloned().collect();
    assert!(ready.union(&blocked).all(|id| all_work.contains(id)));
    assert!(!ready.contains(&f.other) && !blocked.contains(&f.other));
    let x = mv["blocked"]
        .as_array()
        .unwrap()
        .iter()
        .find(|n| n["id"] == json!(w("x-blocked")))
        .unwrap();
    assert_eq!(x["blockers"][0]["node"], json!(f.other));

    // Owner path: the same journal in a persistent store, served by an
    // owner; the app opens it as `ladybug:PATH`.
    let path = d.join("store");
    pim_ladybug::LadybugStore::create_journal_from_events(
        &path,
        &pim_ladybug::EngineConfig::default(),
        &events,
        |_| Ok(()),
    )
    .unwrap();
    let owner = serve(&path);
    let uri = format!("ladybug:{}", path.display());
    let mut o = pim_app::open(&locator(&uri, "r-o"), d, pim_app::OpenMode::Existing).unwrap();
    assert!(matches!(o.handle.opened, Opened::Owner(_)));
    let (ov, oh) = builtins::readiness::run(&mut o, true).unwrap();
    assert_eq!(ov, mv, "owner path typed parity");
    assert_eq!(oh, mh);

    // One owner request for the whole report; the per-primitive shape it
    // replaces makes a request per primitive.
    let (spec_o, ns_o) = spec_ns(&mut o);
    let s = match &o.handle.opened {
        Opened::Owner(s) => s,
        _ => unreachable!(),
    };
    let before = s.remote().request_count();
    let (v1, h1) = builtins::readiness::report(true, s, &ns_o, &spec_o).unwrap();
    let coarse = s.remote().request_count() - before;
    assert_eq!(coarse, 1, "one owner round trip");
    assert_eq!((v1, h1.clone()), (ov.clone(), oh.clone()));
    let before = s.remote().request_count();
    assert_eq!(legacy_human(s, &ns_o, &spec_o), h1);
    let points = s.remote().request_count() - before;
    assert!(points > 3 * f.work.len() as u64, "point shape: {points}");

    // Later commits are seen (no stale statement/result cache): resolving
    // the open gate unblocks its task, closing `c` unblocks `b`.
    // A second client of the same owner (own connection, replica, actor).
    let mut writer = pim_app::open(&locator(&uri, "r-w"), d, pim_app::OpenMode::Existing).unwrap();
    builtins::gate_resolve::run(
        &mut writer,
        &builtins::gate_resolve::ResolveOpts {
            gate: w("g-open"),
            condition: Some("approve".into()),
            ..Default::default()
        },
    )
    .unwrap();
    node::run_in(
        &node::NodeCommand::Close(node::CloseArgs {
            id: w("c"),
            reason: None,
            by: None,
        }),
        &mut writer,
    )
    .unwrap();
    let (v2, _) = builtins::readiness::run(&mut o, true).unwrap();
    assert!(ids_of(&v2, "ready").contains(&w("t-gate")));
    assert!(ids_of(&v2, "ready").contains(&w("b")));
    assert!(ids_of(&v2, "blocked").contains(&w("a")));

    // Concurrent app commands from another client: each adds a blocked
    // task and its open blocker in one command; a reader never sees half.
    let base_ready = ids_of(&v2, "ready").len();
    let base_blocked = ids_of(&v2, "blocked").len();
    const PAIRS: usize = 10;
    std::thread::scope(|sc| {
        let wr = sc.spawn(move || {
            for i in 0..PAIRS {
                writer
                    .transact(|cx| {
                        let t = create(cx, "task", &format!("t{i}"));
                        let dd = create(cx, "task", &format!("d{i}"));
                        edge(cx, &t, &dd, "blocks", None);
                        Ok(())
                    })
                    .unwrap();
            }
        });
        let mut sizes = BTreeSet::new();
        loop {
            let done = wr.is_finished();
            let (v, _) = builtins::readiness::run(&mut o, true).unwrap();
            let r = ids_of(&v, "ready").len() - base_ready;
            let b = ids_of(&v, "blocked").len() - base_blocked;
            assert_eq!(r, b, "half a command observed");
            sizes.insert(r);
            if done {
                assert_eq!(r, PAIRS);
                break;
            }
        }
        wr.join().unwrap();
        assert!(sizes.len() >= 2, "reader overlapped the writer: {sizes:?}");
    });

    // An owner that is gone is an error, never an empty report.
    let s = match &o.handle.opened {
        Opened::Owner(s) => s,
        _ => unreachable!(),
    };
    s.remote().with_client(|c| c.shutdown()).unwrap();
    owner.join().unwrap().unwrap();
    assert!(builtins::readiness::report(true, s, &ns_o, &spec_o).is_err());
    assert!(builtins::readiness::run(&mut o, true).is_err());
}

/// A node shown by the verb but absent from its namespace's live set
/// (tombstoned) does not affect the ids displayed for live nodes, and the
/// verb's index equals the all-namespace index the old code built.
#[test]
fn display_ids_equal_the_all_namespace_index() {
    let tmp = tempfile::tempdir().unwrap();
    let d = tmp.path();
    let mut m = pim_app::open(
        &locator("ladybug-memory:", "r-m"),
        d,
        pim_app::OpenMode::Create,
    )
    .unwrap();
    let f = build(&mut m, d);
    let (spec, ns) = spec_ns(&mut m);
    let local = match &m.handle.opened {
        Opened::Ladybug(l) => l,
        _ => unreachable!(),
    };
    let view = local
        .readiness_view(&pim_core::appspec::readiness::ReadinessQuery {
            spec: spec.clone(),
            ns: ns.clone(),
            gate: pim_core::appspec::readiness::GateRule::Resolved,
            display: true,
            title_props: vec!["title".into()],
        })
        .unwrap();
    let ours = NodeIds::from_groups(view.live_ids.clone());
    let all = NodeIds::new(local).unwrap();
    let shown: BTreeSet<NodeId> = view
        .report
        .nodes
        .values()
        .filter(|n| n.ready || n.blocked)
        .flat_map(|n| std::iter::once(n.id).chain(n.blockers.iter().map(|b| b.node)))
        .collect();
    assert!(shown.contains(&NodeId::parse(&f.other).unwrap()));
    for id in shown {
        assert_eq!(ours.display(&id), all.display(&id), "{id}");
    }
}
