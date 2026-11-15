//! Disposable P0 oracle: hand-lower fixtures/issue-plan.edn (the P0 lowering
//! contract in contracts.md §Lowering) into real pim-core mutations against
//! the shipped issue AppSpec, and print the observable expected results.
//! It does NOT parse EDN; it pins what a P1/P2 implementation must produce.

use std::collections::BTreeMap;

use pim_core::appspec::readiness::readiness;
use pim_core::{AppSpec, Journal, MemoryJournal, Mutation, Namespace, NodeId, Op, Props, ReplicaId, Store};
use serde_json::{Value, json};

const ISSUE_TOML: &str = include_str!("../../../../../../apps/issue.toml");

fn props(v: Value) -> Props {
    v.as_object().unwrap().clone().into_iter().collect()
}

/// Stamp exactly like pim-app `config::stamp_props` would for a binding.
fn stamped(mut p: Props, hash: &str) -> Props {
    p.insert("app".into(), json!("issue"));
    p.insert("app_hash".into(), json!(hash));
    p
}

struct Instance {
    store: Store<MemoryJournal>,
    ns: Namespace,
    alias: BTreeMap<&'static str, NodeId>,
}

fn instantiate(replica: &str, app_hash: &str) -> Instance {
    let spec = AppSpec::from_toml(ISSUE_TOML).expect("issue spec");
    let mut store = Store::new(MemoryJournal::new(), ReplicaId::new(replica)).with_appspec(spec);
    let ns = Namespace::new("storage-plan");
    // Node declarations in document order (contracts.md §Lowering step 1).
    let nodes: Vec<(&'static str, &str, Value)> = vec![
        ("choose-engine", "epic", json!({"title": "Choose a storage engine",
            "objective": "Pick a storage engine for the event log, with cited evidence.",
            "review_process": "planning-review",
            "criteria": [{"id": "c1", "text": "Decision cites the research report", "verified_by": ["decide"]}]})),
        ("e1", "epic", json!({"title": "Decide"})),
        ("research", "task", json!({"title": "Research candidate engines", "status": "open",
            "process": "research",
            "params": {"question": "Which embedded storage engines suit an append-heavy event log?", "min_sources": 3}})),
        ("decide", "task", json!({"title": "Write the decision record", "status": "open",
            "description": "Write a decision record grounded in the research report.",
            "executor": {"kind": "agent", "role": "worker"},
            "checks": [{"argv": ["test", "-s", "{artifacts}/decision.md"]}]})),
    ];
    let mut nodes = nodes;
    nodes.sort_by(|a, b| a.0.cmp(b.0)); // contracts.md L-3: canonical alias order
    let creates: Vec<Mutation> = nodes
        .iter()
        .map(|(_, k, p)| Mutation::create(*k, stamped(props(p.clone()), app_hash)).by("planner"))
        .collect();
    let ids = store.predict_create_ids(&ns, &creates).unwrap();
    let alias: BTreeMap<&'static str, NodeId> = nodes.iter().map(|n| n.0).zip(ids.iter().copied()).collect();
    let mut muts = creates;
    // Step 2: alias labels, then declared labels, in declaration order.
    let mut labels: Vec<(&str, String)> = nodes.iter().map(|(a, _, _)| (*a, format!("pim-alias:{a}"))).collect();
    labels.push(("decide", "priority:p1".into()));
    labels.sort();
    for (a, l) in labels {
        muts.push(Mutation::on(alias[a], Op::LabelAdd { label: l }).by("planner"));
    }
    // Step 3: edges in document order. (contains A C M) => parent-child M -> C.
    // (depends-on A D P) => blocks D -> P.
    let edge = |from: &str, to: &str, ty: &str, a: &str, extra: Value| {
        let mut p = props(extra);
        p.insert("pim-alias".into(), json!(a));
        Mutation::edge_add(alias[from], alias[to], ty, p).by("planner")
    };
    // sorted by edge alias: decision-input, membership-decide, membership-e1, membership-research
    muts.push(edge("decide", "research", "blocks", "decision-input",
        json!({"reason": "Decision must cite the research"})));
    muts.push(edge("decide", "e1", "parent-child", "membership-decide", json!({})));
    muts.push(edge("e1", "choose-engine", "parent-child", "membership-e1", json!({})));
    muts.push(edge("research", "e1", "parent-child", "membership-research", json!({})));
    let rep = store.apply(&ns, muts).expect("instantiate");
    assert_eq!(rep.created, ids, "predicted ids must equal applied ids");
    Instance { store, ns, alias }
}

fn ready(i: &Instance) -> Vec<String> {
    let spec = i.store.appspec().unwrap();
    let r = readiness(spec, i.store.projection(), &i.ns);
    let mut out: Vec<String> = i
        .alias
        .iter()
        .filter(|(_, id)| r.nodes.get(*id).is_some_and(|n| n.ready))
        .map(|(a, _)| a.to_string())
        .collect();
    out.sort();
    out
}

fn set_status(i: &mut Instance, a: &str, s: &str) -> Result<(), String> {
    let m = Mutation::on(i.alias[a], Op::Set { field: "status".into(), value: json!(s) }).by("worker");
    i.store.apply(&i.ns.clone(), vec![m]).map(|_| ()).map_err(|e| format!("{} {e}", e.code()))
}

fn main() {
    let hash = "blake2b-256:<shipped issue.toml hash; resolved at P2>";
    let mut i = instantiate("r-test", hash);
    println!("iotas_after_instantiate={}", i.store.journal().len());
    for it in i.store.journal().replay(&i.ns).unwrap() {
        let what = match &it.op {
            Op::Create { kind, .. } => format!("create {kind}"),
            Op::LabelAdd { label } => format!("label_add {label}"),
            Op::EdgeAdd(e) => format!("edge_add {} {}", e.ty, e.props["pim-alias"]),
            o => format!("{o:?}"),
        };
        let a = i.alias.iter().find(|(_, v)| **v == it.target).map(|x| *x.0).unwrap_or("?");
        println!("  lamport={:2} target={a:14} {what}", it.lamport);
    }
    for (a, id) in &i.alias {
        let n = i.store.get(id).unwrap();
        println!("node {a:14} kind={:5} status={:?} labels={:?}", n.kind, n.props.get("status").unwrap(), n.labels);
    }
    for (a, id) in &i.alias {
        for e in &i.store.get(id).unwrap().edges_out {
            let to = i.alias.iter().find(|(_, v)| **v == e.to).unwrap().0;
            println!("edge {:22} {:12} {a} -> {to} props={}", e.props["pim-alias"], e.ty, serde_json::to_string(&e.props).unwrap());
        }
    }
    println!("ready@instantiate={:?}", ready(&i));
    // claim decide before research is done: issue transitions allow open->in_progress
    // (claim's blocked-check is NOT in core; readiness is advisory). Record it.
    println!("illegal open->open same-status allowed? {:?}", set_status(&mut i, "research", "open"));
    println!("illegal transition closed? deferred->in_progress: {:?}", {
        set_status(&mut i, "decide", "deferred").unwrap();
        let r = set_status(&mut i, "decide", "in_progress");
        set_status(&mut i, "decide", "open").unwrap();
        r
    });
    set_status(&mut i, "research", "in_progress").unwrap();
    println!("ready@research-claimed={:?}", ready(&i));
    set_status(&mut i, "research", "closed").unwrap();
    println!("ready@research-closed={:?}", ready(&i));
    let research_id = i.alias["research"];
    println!("research id unchanged after 3 Sets: {}", i.store.get(&research_id).is_some());
    set_status(&mut i, "decide", "in_progress").unwrap();
    set_status(&mut i, "decide", "closed").unwrap();
    println!("ready@decide-closed={:?}", ready(&i));

    // Cycle: research blocks decide would close a blocking cycle.
    let cyc = Mutation::edge_add(i.alias["research"], i.alias["decide"], "blocks", Props::new());
    let before = i.store.journal().len();
    let r = i.store.apply(&i.ns.clone(), vec![cyc]);
    println!("cycle-edge => {:?}; journal unchanged={}", r.as_ref().err().map(|e| e.code()), before == i.store.journal().len());

    // Unknown kind rejected transactionally.
    let bad = vec![
        Mutation::create("task", stamped(props(json!({"title": "ok"})), hash)),
        Mutation::create("story", stamped(props(json!({"title": "x"})), hash)),
    ];
    let before = i.store.journal().len();
    let r = i.store.apply(&i.ns.clone(), bad);
    println!("unknown-kind batch => {:?}; journal unchanged={}", r.as_ref().err().map(|e| e.code()), before == i.store.journal().len());

    // Parallel edges with identical type/endpoints/props get distinct ids.
    let p1 = Mutation::edge_add(i.alias["decide"], i.alias["research"], "related", Props::new());
    let p2 = Mutation::edge_add(i.alias["decide"], i.alias["research"], "related", Props::new());
    i.store.apply(&i.ns.clone(), vec![p1, p2]).unwrap();
    let rel: Vec<_> = i.store.get(&i.alias["decide"]).unwrap().edges_out.iter().filter(|e| e.ty == "related").map(|e| e.id.short()).collect();
    println!("parallel related edges distinct ids: {rel:?}");

    // Determinism: identical instantiation in a fresh store, same replica => same ids;
    // different replica => different ids.
    let a = instantiate("r-test", hash);
    let b = instantiate("r-other", hash);
    println!("same replica => same research id: {}", a.alias["research"] == research_id);
    println!("other replica => different research id: {}", b.alias["research"] != research_id);
}
