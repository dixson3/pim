//! Disposable P0 oracle: parse the PROPOSED process AppSpec sketch with real
//! pim-core and hand-apply fixture F-04's contracts.md §L.3 plan. Not a parser.

use std::collections::BTreeMap;

use pim_core::appspec::readiness::readiness;
use pim_core::{AppSpec, Journal, MemoryJournal, Mutation, Namespace, NodeId, Op, Props, ReplicaId, Store};
use serde_json::{Value, json};

const SPEC: &str = include_str!("../../../fixtures/sketch/process-app.sketch.toml");
const HASH: &str = "5d7efede743c92a5ff5bf12b70f62c23675df0190b3e059bf8a25024105203a7";

fn props(v: Value) -> Props {
    v.as_object().unwrap().clone().into_iter().collect()
}
fn stamped(mut p: Props) -> Props {
    p.insert("app".into(), json!("process"));
    p.insert("app_hash".into(), json!(HASH));
    p
}
fn exec(role: &str) -> Value {
    json!({"kind": "agent", "role": role})
}
fn store() -> Store<MemoryJournal> {
    let spec = AppSpec::from_toml(SPEC).expect("process sketch parses with AppSpec::from_toml");
    Store::new(MemoryJournal::new(), ReplicaId::new("r-test")).with_appspec(spec)
}

fn main() {
    let mut s = store();
    println!("spec parsed: kinds={:?}", s.appspec().unwrap().kinds.iter().map(|k| k.name.clone()).collect::<Vec<_>>());
    println!("blocking_edge_types={:?}", s.blocking_edge_types);
    let ns = Namespace::new("research-process");
    let desc = "Retrieve sources, assess and triangulate them, synthesize, critique, optionally refine, and package a cited report. Inserted into a plan as a `process` step; never run standalone.";
    let mut nodes: Vec<(String, &str, Value)> = vec![
        ("research".into(), "process", json!({"title": "Research", "version": "1.0.0", "kind": "general",
            "description": desc,
            "parameters": {"question": {"type": "string", "required": true, "description": "The research question."},
                           "min_sources": {"type": "integer", "default": 3, "description": "Minimum independent sources to cite."}},
            "outputs": ["report"]})),
        ("research/start".into(), "start-event", json!({})),
        ("research/retrieve".into(), "task", json!({"title": "Retrieve sources", "executor": exec("agents/retriever.md"), "outputs": ["sources"], "rework": {"max_cycles": 2}})),
        ("research/assess".into(), "task", json!({"title": "Assess and triangulate sources", "executor": exec("agents/assessor.md"), "outputs": ["assessed-sources"]})),
        ("research/synthesize".into(), "task", json!({"title": "Synthesize findings", "executor": exec("agents/synthesizer.md"), "outputs": ["draft"]})),
        ("research/critique".into(), "task", json!({"title": "Critique the synthesis", "description": "Set outputs.route to \"accept\" or \"refine\".", "executor": exec("agents/critic.md")})),
        ("research/sufficient".into(), "exclusive-gateway", json!({"title": "Sufficient?", "outcomes": ["accept", "refine"], "default": "refine"})),
        ("research/refine".into(), "task", json!({"title": "Refine the draft", "executor": exec("agents/refiner.md"), "rework": {"max_cycles": 2}})),
        ("research/package".into(), "task", json!({"title": "Package the cited report", "executor": exec("agents/packager.md"), "outputs": ["report"],
            "checks": [{"name": "citations", "argv": ["{python}", "{process}/scripts/check_citations.py", "{artifacts}", "{param:min_sources}"]}]})),
        ("research/end".into(), "end-event", json!({})),
    ];
    nodes.sort_by(|a, b| a.0.cmp(&b.0)); // §L.3(a)
    let creates: Vec<Mutation> = nodes.iter().map(|(_, k, p)| Mutation::create(*k, stamped(props(p.clone()))).by("planner")).collect();
    let ids = s.predict_create_ids(&ns, &creates).unwrap();
    let alias: BTreeMap<String, NodeId> = nodes.iter().map(|n| n.0.clone()).zip(ids.iter().copied()).collect();
    let mut muts = creates;
    for (a, _, _) in &nodes {
        // §L.3(b): only alias carriers here; sorted by (alias, label)
        muts.push(Mutation::on(alias[a], Op::LabelAdd { label: format!("pim-alias:{a}") }).by("planner"));
    }
    let flows = [("f1", "start", "retrieve", None), ("f2", "retrieve", "assess", None), ("f3", "assess", "synthesize", None),
        ("f4", "synthesize", "critique", None), ("f5", "critique", "sufficient", None), ("f6", "sufficient", "package", Some("accept")),
        ("f7", "sufficient", "refine", Some("refine")), ("f8", "refine", "package", None), ("f9", "package", "end", None)];
    let mut edges: Vec<(String, String, String, &str, Props)> = Vec::new();
    for (f, a, b, o) in flows {
        let mut p = Props::new();
        if let Some(o) = o { p.insert("outcome".into(), json!(o)); }
        edges.push((format!("research/{f}"), format!("research/{a}"), format!("research/{b}"), "sequence-flow", p));
    }
    for (a, _, _) in nodes.iter().filter(|n| n.0 != "research") {
        edges.push((format!("{a}#element-of"), a.clone(), "research".into(), "element-of", Props::new()));
    }
    edges.sort_by(|x, y| x.0.cmp(&y.0)); // §L.3(c)
    for (ea, from, to, ty, mut p) in edges {
        p.insert("pim-alias".into(), json!(ea));
        muts.push(Mutation::edge_add(alias[&from], alias[&to], ty, p).by("planner"));
    }
    let r = s.apply(&ns, muts);
    println!("apply => {:?}", r.as_ref().map(|r| r.iotas).map_err(|e| format!("{} {e}", e.code())));
    let rep = r.unwrap();
    assert_eq!(rep.created, ids);
    println!("iotas={} creates={} predicted==applied", s.journal().len(), rep.created.len());
    for it in s.journal().replay(&ns).unwrap() {
        let tgt = alias.iter().find(|(_, v)| **v == it.target).map(|x| x.0.as_str()).unwrap_or("?");
        let what = match &it.op {
            Op::Create { kind, props } => format!("create {kind} status={}", props["status"]),
            Op::LabelAdd { label } => format!("label_add {label}"),
            Op::EdgeAdd(e) => format!("edge_add {} {}", e.ty, e.props["pim-alias"]),
            o => format!("{o:?}"),
        };
        println!("  {:2} {tgt:20} {what}", it.lamport);
    }
    let rd = readiness(s.appspec().unwrap(), s.projection(), &ns);
    println!("core readiness() (not exposed: no builtin) ready_count={} of {}", rd.nodes.values().filter(|n| n.ready).count(), rd.nodes.len());

    // Core-layer behaviour of a sequence-flow cycle (N-36 shape) and of a flow into a start.
    let ns2 = Namespace::new("pp");
    let mk = |k: &str, p: Value| Mutation::create(k, stamped(props(p)));
    let c = vec![mk("start-event", json!({})), mk("task", json!({"executor": exec("worker")})),
                 mk("exclusive-gateway", json!({"outcomes": ["yes", "no"]})), mk("end-event", json!({}))];
    let ids2 = s.predict_create_ids(&ns2, &c).unwrap();
    s.apply(&ns2, c).unwrap();
    let (begin, work, again, done) = (ids2[0], ids2[1], ids2[2], ids2[3]);
    let e = |a, b, o: Option<&str>| {
        let mut p = Props::new();
        if let Some(o) = o { p.insert("outcome".into(), json!(o)); }
        Mutation::edge_add(a, b, "sequence-flow", p)
    };
    let r = s.apply(&ns2, vec![e(begin, work, None), e(work, again, None), e(again, work, Some("yes")), e(again, done, Some("no"))]);
    println!("sequence-flow cycle work->again->work at core => {:?}", r.map(|r| r.iotas).map_err(|e| e.code()));
    let before = s.journal().len();
    let r = s.apply(&ns2, vec![e(work, begin, None)]);
    println!("flow into start-event at core => {:?}; journal unchanged={}", r.map(|r| r.iotas).map_err(|e| format!("{} {e}", e.code())), before == s.journal().len());
    let r = s.apply(&ns2, vec![Mutation::create("task", stamped(props(json!({"title": "no executor"}))))]);
    println!("task without executor => {:?}", r.map(|r| r.iotas).map_err(|e| format!("{} {e}", e.code())));
}
