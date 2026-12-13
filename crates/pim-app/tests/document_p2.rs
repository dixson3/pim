//! Plan edn-native-pim P2 (pim-pan.3): instantiate PIM EDN definitions into
//! the in-memory runtime. Covers every `ready-P2` row of
//! docs/plans/edn-native-pim/fixture-matrix.md (F-01, F-02, F-03, N-27,
//! N-28, N-29, N-39) plus the plan's P2 acceptance (equivalence with an
//! existing input path, property-bearing edges via public queries,
//! explicit repeat-load behaviour).
//!
//! Fixtures are read from `crates/pim-document/tests/fixtures`, byte-equal
//! copies of the plan fixtures (sha256-checked by pim-document's
//! `fixtures_integrity` test).

// Helpers and imports used only by the tests that need a LadybugDB store.
#![cfg_attr(not(feature = "ladybug"), allow(unused_imports, dead_code))]

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use pim_app::document::{
    self, AliasMap, AppCatalog, Code, DocumentError, Instance, InstantiateOptions, instantiate,
    instantiate_into, resume,
};
use pim_app::store::{
    GlobalArgs, OpenMode, Opened, StoreUri, open_uri, with_journal_store, with_store,
};
use pim_app::{appcmd, builtins, config, context::Context, dag, init, node};
use pim_core::{Iota, Journal, MemoryJournal, Namespace, NodeId, Op, Props, ReplicaId, Store};
use serde_json::{Value, json};

const ISSUE_TOML: &str = include_str!("../../../apps/compat/issue.toml");
const ISSUE_HASH: &str = "6756aa8d567d2049980ecea6f36a0fbf49f063c389c4d65b9be31804c86664c5";
const ACTOR: &str = "planner";
const REPLICA: &str = "r-test";
const NS: &str = "storage-plan";

const F01: &str = "valid/issue-plan.edn";
const F02: &str = "valid/issue-plan.generic.edn";
const F03: &str = "valid/issue-plan.reformatted.edn";

fn fixture(rel: &str) -> Vec<u8> {
    let p = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../pim-document/tests/fixtures")
        .join(rel);
    std::fs::read(&p).unwrap_or_else(|e| panic!("{}: {e}", p.display()))
}

fn catalog() -> AppCatalog {
    AppCatalog::new().with(ISSUE_TOML.as_bytes()).unwrap()
}

/// Instance id injected with the replica: since P3 correction 1 the
/// instance id is journal data (a `_config` binding prop), so reproducible
/// iotas need both injected.
const INSTANCE_ID: &str = "00000000-0000-4000-8000-0000000000p2";

fn opts() -> InstantiateOptions {
    InstantiateOptions::new(ACTOR)
        .with_replica(REPLICA)
        .with_instance_id(INSTANCE_ID)
}

fn load(rel: &str) -> Instance {
    instantiate(&fixture(rel), &catalog(), &opts()).unwrap_or_else(|e| panic!("{rel}: {e}"))
}

fn ns() -> Namespace {
    Namespace::new(NS)
}

fn cfg() -> Namespace {
    Namespace::new(config::CONFIG_NS)
}

fn replay(s: &Store<impl Journal>, ns: &Namespace) -> Vec<Iota> {
    s.journal().replay(ns).unwrap()
}

/// Every iota of every namespace, as JSON without the wall-clock `at`.
fn iotas_sans_at(s: &Store<impl Journal>) -> Vec<Value> {
    s.journal()
        .namespaces()
        .unwrap()
        .iter()
        .flat_map(|n| replay(s, n))
        .map(|i| {
            let mut v = serde_json::to_value(&i).unwrap();
            v.as_object_mut().unwrap().remove("at");
            v
        })
        .collect()
}

fn alias_label(n: &pim_core::Node) -> String {
    n.labels
        .iter()
        .find_map(|l| l.strip_prefix("pim-alias:"))
        .unwrap()
        .to_string()
}

fn strs(v: &[&str]) -> Vec<String> {
    v.iter().map(|s| s.to_string()).collect()
}

// ---------------------------------------------------------------- F-01

/// F-01 P2 row 1: the `_config` closure, exactly 13 user iotas in the
/// pinned order, stamps and status on every create.
#[test]
fn f01_instantiate_config_closure_and_pinned_iotas() {
    let inst = load(F01);
    let s = inst.store();
    assert_eq!(inst.namespace(), NS);
    assert_eq!(inst.app().name, "issue");
    assert_eq!(inst.app().hash, ISSUE_HASH);
    assert_eq!(
        inst.loaded().definition_id.as_deref(),
        Some("example-research-plan")
    );
    assert_eq!(inst.replica(), REPLICA);
    assert_eq!(s.journal().namespaces().unwrap(), vec![cfg(), ns()]);

    // `_config`: import_spec then bind, nothing else.
    let c = replay(s, &cfg());
    assert_eq!(c.len(), 2);
    let spec_node = s.get(&c[0].target).unwrap();
    assert_eq!(spec_node.kind, config::KIND_APPSPEC);
    // `status` is injected by the built-in `_config` spec's `prepare_op`,
    // exactly as for any `pim app import` (K-8 lists the authored props).
    let want: Props = [
        ("name", json!("issue")),
        ("version", json!(1)),
        ("toml", json!(ISSUE_TOML)),
        ("hash", json!(ISSUE_HASH)),
        ("status", json!("open")),
    ]
    .into_iter()
    .map(|(k, v)| (k.to_string(), v))
    .collect();
    assert_eq!(spec_node.props, want);
    let binding = s.get(&c[1].target).unwrap();
    assert_eq!(binding.kind, config::KIND_BINDING);
    // P3 correction 1: the binding also records the instance lineage
    // (ADR 0014).
    let compiled = pim_document::compile_definition(&fixture(F01), &catalog()).unwrap();
    let want: Props = [
        ("namespace", json!(NS)),
        ("appspec", json!(spec_node.id.to_hex())),
        ("active", json!(true)),
        ("status", json!("open")),
        ("document_instance_id", json!(INSTANCE_ID)),
        ("document_definition_id", json!("example-research-plan")),
        ("document_semantic_sha256", json!(compiled.semantic_hash)),
        ("document_source_sha256", json!(compiled.source_hash)),
        ("document_source", Value::Null),
        ("document_definition", compiled.semantic.clone()),
    ]
    .into_iter()
    .map(|(k, v)| (k.to_string(), v))
    .collect();
    assert_eq!(binding.props, want);
    let view = config::fold(s).unwrap();
    assert_eq!(view.specs.len(), 1);
    assert_eq!(view.specs[0].toml, ISSUE_TOML);
    assert_eq!(view.active_bindings(NS).len(), 1);
    assert_eq!(view.active_bindings(NS)[0].appspec, spec_node.id);

    // User namespace: exactly 13 iotas in the pinned order (lamports follow
    // the `_config` closure, consecutively).
    let u = replay(s, &ns());
    assert_eq!(u.len(), 13);
    let alias_of = |id: &NodeId| alias_label(s.get(id).unwrap());
    let got: Vec<String> = u
        .iter()
        .map(|i| {
            let t = alias_of(&i.target);
            match &i.op {
                Op::Create { kind, .. } => format!("create {kind} {t}"),
                Op::LabelAdd { label } => format!("label_add {label} ({t})"),
                Op::EdgeAdd(e) => format!(
                    "edge_add {} {}",
                    e.ty,
                    e.props["pim-alias"].as_str().unwrap()
                ),
                op => panic!("unexpected {op:?}"),
            }
        })
        .collect();
    assert_eq!(
        got,
        strs(&[
            "create epic choose-engine",
            "create task decide",
            "create epic e1",
            "create task research",
            "label_add pim-alias:choose-engine (choose-engine)",
            "label_add pim-alias:decide (decide)",
            "label_add priority:p1 (decide)",
            "label_add pim-alias:e1 (e1)",
            "label_add pim-alias:research (research)",
            "edge_add blocks decision-input",
            "edge_add parent-child membership-decide",
            "edge_add parent-child membership-e1",
            "edge_add parent-child membership-research",
        ])
    );
    let lamports: Vec<u64> = c.iter().chain(&u).map(|i| i.lamport).collect();
    assert_eq!(lamports, (1..=15).collect::<Vec<u64>>());
    for i in c.iter().chain(&u) {
        assert_eq!(i.by.as_ref().map(|a| a.as_str()), Some(ACTOR));
        assert_eq!(i.replica.as_str(), REPLICA);
    }

    // Every create: stamps and status `open`; node props also exact.
    for i in &u {
        if let Op::Create { props, .. } = &i.op {
            assert_eq!(props["app"], json!("issue"));
            assert_eq!(props["app_hash"], json!(ISSUE_HASH));
            assert_eq!(props["status"], json!("open"));
            assert_eq!(s.get(&i.target).unwrap().status, "open");
        }
    }
    assert_eq!(
        inst.loaded().created,
        u[..4].iter().map(|i| i.target).collect::<Vec<_>>()
    );
    let decide = s.get(&u[1].target).unwrap();
    assert_eq!(
        decide.labels,
        BTreeSet::from(["pim-alias:decide".to_string(), "priority:p1".to_string()])
    );
    assert_eq!(
        decide.props["executor"],
        json!({"kind": "agent", "role": "worker"})
    );
    assert_eq!(
        decide.props["checks"],
        json!([{"argv": ["test", "-s", "{artifacts}/decision.md"]}])
    );
    let research = s.get(&u[3].target).unwrap();
    assert_eq!(
        research.props["params"],
        json!({"question": "Which embedded storage engines suit an append-heavy event log?", "min_sources": 3})
    );
}

/// The stamps are exactly what pim-app's own `stamp_props` writes for the
/// namespace's binding (C6.4).
#[test]
fn f01_stamps_equal_pim_app_stamp_props() {
    let mut inst = load(F01);
    let resolved = inst.dispatch(|cx| cx.resolve()).unwrap();
    assert_eq!(resolved.app(), Some("issue"));
    for i in replay(inst.store(), &ns()) {
        if let Op::Create { props, .. } = &i.op {
            let mut restamped = props.clone();
            restamped.remove("app");
            restamped.remove("app_hash");
            config::stamp_props(&mut restamped, &resolved);
            assert_eq!(
                serde_json::to_vec(&restamped).unwrap(),
                serde_json::to_vec(props).unwrap()
            );
        }
    }
}

/// F-01 P2 row 2: readiness through the issue app's enabled builtin.
#[test]
fn f01_ready_through_issue_app_builtin() {
    let mut inst = load(F01);
    assert_eq!(
        inst.ready_aliases().unwrap(),
        strs(&["choose-engine", "e1", "research"])
    );

    // `decide` is blocked by `research` through `blocks` (via `--explain`).
    let args = BTreeMap::from([("explain".to_string(), "true".to_string())]);
    let (v, _) = inst.run_builtin("readiness", &args).unwrap();
    assert_eq!(v["app"], "issue");
    assert_eq!(v["ns"], NS);
    let decide = inst.node_id("decide").unwrap().to_hex();
    let research = inst.node_id("research").unwrap().to_hex();
    let blocked: Vec<&Value> = v["blocked"].as_array().unwrap().iter().collect();
    assert_eq!(blocked.len(), 1);
    assert_eq!(blocked[0]["id"], json!(decide));
    let blockers = blocked[0]["blockers"].as_array().unwrap();
    assert_eq!(blockers.len(), 1);
    assert_eq!(blockers[0]["node"], json!(research));
    assert_eq!(blockers[0]["edge_type"], "blocks");

    // The same through the app's own verb name.
    let (v2, _) = inst.run_command("ready", &BTreeMap::new(), None).unwrap();
    assert_eq!(v2["ready"].as_array().unwrap().len(), 3);
}

/// F-01 P2 row 3: each of the 4 node and 4 edge aliases resolves to
/// exactly one live entity, equal to the ids `apply` produced.
#[test]
fn f01_aliases_resolve_to_applied_ids() {
    let inst = load(F01);
    let s = inst.store();
    let map = inst.aliases();
    assert!(map.ambiguous().is_empty());
    assert_eq!(map.nodes.len(), 4);
    assert_eq!(map.edges.len(), 4);
    // Creates are in alias order; `loaded.created` is `ApplyReport.created`.
    for (alias, id) in ["choose-engine", "decide", "e1", "research"]
        .iter()
        .zip(&inst.loaded().created)
    {
        assert_eq!(map.nodes[*alias], vec![*id]);
        assert_eq!(inst.node_id(alias).unwrap(), *id);
    }
    let id = |a: &str| inst.node_id(a).unwrap();
    // Edge ids equal those born by the applied `edge_add` iotas.
    let born: BTreeMap<String, pim_core::EdgeId> = replay(s, &ns())
        .iter()
        .filter_map(|i| match &i.op {
            Op::EdgeAdd(e) => Some((e.props["pim-alias"].as_str().unwrap().to_string(), e.id)),
            _ => None,
        })
        .collect();
    let want = [
        ("decision-input", "blocks", "decide", "research"),
        ("membership-decide", "parent-child", "decide", "e1"),
        ("membership-e1", "parent-child", "e1", "choose-engine"),
        ("membership-research", "parent-child", "research", "e1"),
    ];
    for (alias, ty, from, to) in want {
        let e = &map.edges[alias];
        assert_eq!(e.len(), 1, "{alias}");
        assert_eq!((e[0].from, e[0].to), (id(from), id(to)), "{alias}");
        assert_eq!(inst.edge_id(alias).unwrap(), born[alias]);
        let edge = s
            .projection()
            .edges_out(&id(from))
            .find(|x| x.id == born[alias])
            .unwrap();
        assert_eq!(edge.ty, ty);
    }
    // Unknown alias.
    let e = inst.node_id("nope").unwrap_err();
    assert_eq!(e.code(), "unresolved_reference");
}

/// Edge props (the `reason` on `decision-input`) are visible through the
/// public `edge list` and `node show` queries.
#[test]
fn f01_property_bearing_edge_via_public_queries() {
    let mut inst = load(F01);
    let decide = inst.node_id("decide").unwrap().to_hex();
    let research = inst.node_id("research").unwrap().to_hex();
    let list = dag::EdgeCommand::List(dag::EdgeListArgs {
        id: decide.clone(),
        incoming: false,
    });
    let (v, _) = inst.dispatch(|cx| dag::run_edge_in(&list, cx)).unwrap();
    let blocks: Vec<&Value> = v["edges"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|e| e["type"] == "blocks")
        .collect();
    assert_eq!(blocks.len(), 1);
    assert_eq!(blocks[0]["to"], json!(research));
    assert_eq!(
        blocks[0]["props"],
        json!({"pim-alias": "decision-input", "reason": "Decision must cite the research"})
    );
    let show = node::NodeCommand::Show(node::ShowArgs { id: decide });
    let (v, _) = inst.dispatch(|cx| node::run_in(&show, cx)).unwrap();
    let text = v.to_string();
    assert!(text.contains("Decision must cite the research"), "{text}");
}

/// F-01 P2 row 4: default replicas give different ids and equal semantic
/// graphs; the same injected replica gives equal ids (and equal iotas
/// apart from `at`).
#[test]
fn f01_replica_per_writer_session() {
    let bytes = fixture(F01);
    let a = instantiate(&bytes, &catalog(), &InstantiateOptions::new(ACTOR)).unwrap();
    let b = instantiate(&bytes, &catalog(), &InstantiateOptions::new(ACTOR)).unwrap();
    for r in [a.replica(), b.replica()] {
        let u = r.strip_prefix("pim-doc-").unwrap();
        let parts: Vec<usize> = u.split('-').map(str::len).collect();
        assert_eq!(parts, vec![8, 4, 4, 4, 12], "{r}");
        assert!(u.chars().all(|c| c == '-' || c.is_ascii_hexdigit()));
        assert_eq!(&u[14..15], "4", "uuid version 4: {r}");
        assert!("89ab".contains(&u[19..20]), "uuid variant: {r}");
    }
    assert_ne!(a.replica(), b.replica());
    let ids = |i: &Instance| i.loaded().created.clone();
    assert!(ids(&a).iter().all(|x| !ids(&b).contains(x)));
    assert_eq!(graph(&a), graph(&b));

    let x = load(F01);
    let y = load(F01);
    assert_eq!(ids(&x), ids(&y));
    assert_eq!(x.aliases(), y.aliases());
    assert_eq!(iotas_sans_at(x.store()), iotas_sans_at(y.store()));
    assert_eq!(graph(&x), graph(&a));
}

/// The id-free graph of an instance, keyed by alias: kinds, props
/// (stamps included), labels, edges with type, endpoints and props.
fn graph(i: &Instance) -> Value {
    let s = i.store();
    let map = i.aliases();
    let name = |id: &NodeId| map.alias_of(id).unwrap();
    let mut nodes = BTreeMap::new();
    for n in s.nodes(&i.ns()) {
        nodes.insert(
            name(&n.id),
            json!({"kind": n.kind, "status": n.status, "props": n.props, "labels": n.labels}),
        );
    }
    let mut edges = BTreeMap::new();
    for (a, e) in &map.edges {
        let edge = s
            .projection()
            .edges_out(&e[0].from)
            .find(|x| x.id == e[0].id)
            .unwrap();
        edges.insert(a.clone(), json!({"type": edge.ty, "from": name(&edge.from), "to": name(&edge.to), "props": edge.props}));
    }
    json!({"nodes": nodes, "edges": edges})
}

// ---------------------------------------------------------- F-02, F-03

/// F-02/F-03 P2 rows: the same iota list as F-01 under replica `r-test`
/// (equal ids), because lowering order is canonical.
#[test]
fn f02_f03_ids_equal_f01_under_same_replica() {
    let f01 = load(F01);
    for rel in [F02, F03] {
        let other = load(rel);
        assert_eq!(other.semantic_hash(), f01.semantic_hash(), "{rel}");
        assert_ne!(other.source_hash(), f01.source_hash(), "{rel}");
        assert_eq!(other.loaded().created, f01.loaded().created, "{rel}");
        assert_eq!(other.aliases(), f01.aliases(), "{rel}");
        // The user namespace is identical. `_config` differs only in the
        // binding's recorded source hash (P3 correction 1: lineage is
        // journal data), so compare it with that prop removed.
        let user = |i: &Instance| -> Vec<Iota> {
            replay(i.store(), &ns())
                .into_iter()
                .map(|mut x| {
                    x.at = 0;
                    x
                })
                .collect()
        };
        assert_eq!(user(&other), user(&f01), "{rel}");
        let strip = |i: &Instance| -> Vec<Value> {
            replay(i.store(), &cfg())
                .iter()
                .map(|i| {
                    let mut v = serde_json::to_value(i).unwrap();
                    let o = v.as_object_mut().unwrap();
                    o.remove("at");
                    o.remove("target");
                    if let Some(p) = o["op"]["props"].as_object_mut() {
                        p.remove("document_source_sha256");
                    }
                    v
                })
                .collect()
        };
        assert_eq!(strip(&other), strip(&f01), "{rel}");
    }
}

/// A compiled definition can be instantiated directly; same result.
#[test]
fn compiled_input_equals_bytes_input() {
    let compiled = pim_document::compile_definition(&fixture(F01), &catalog()).unwrap();
    let a = instantiate(&compiled, &catalog(), &opts()).unwrap();
    assert_eq!(iotas_sans_at(a.store()), iotas_sans_at(load(F01).store()));
}

// ------------------------------------------------- repeat load / destination

/// F-01 P2 row 5 and repeat-load behaviour: instantiating into a
/// destination already holding F-01 is `destination_not_empty` and leaves
/// it unchanged (iotas including `at`, projection, clock).
#[test]
fn f01_repeat_load_into_holding_destination_is_destination_not_empty() {
    let mut dest = Some(load(F01));
    let snapshot = |d: &Option<Instance>| {
        let s = d.as_ref().unwrap().store();
        let iotas: Vec<Iota> = [cfg(), ns()].iter().flat_map(|n| replay(s, n)).collect();
        (iotas, s.projection().clone(), s.clock().clone())
    };
    let before = snapshot(&dest);
    for opts in [opts(), InstantiateOptions::new(ACTOR)] {
        let e = instantiate_into(&mut dest, &fixture(F01), &catalog(), &opts).unwrap_err();
        let d = only(&e);
        assert_eq!(d.code, Code::DestinationNotEmpty);
        assert_eq!(e.code(), "destination_not_empty");
        assert!(d.span.is_none());
        assert_eq!(snapshot(&dest), before);
    }
    // A different definition is refused the same way (never merged).
    let e = instantiate_into(&mut dest, &fixture(F02), &catalog(), &opts()).unwrap_err();
    assert_eq!(e.code(), "destination_not_empty");
    assert_eq!(snapshot(&dest), before);
}

/// An empty destination slot receives exactly what `instantiate` would
/// give; the instance store keeps admission's own configuration (a
/// caller-configured store is not an accepted destination type).
#[test]
fn instantiate_into_empty_destination() {
    let mut dest: Option<Instance> = None;
    let inst = instantiate_into(&mut dest, &fixture(F01), &catalog(), &opts()).unwrap();
    assert_eq!(inst.replica(), REPLICA);
    assert_eq!(inst.loaded().created, load(F01).loaded().created);
    let s = dest.as_ref().unwrap().store();
    assert_eq!(s.clock().replica().as_str(), REPLICA);
    assert_eq!(iotas_sans_at(s), iotas_sans_at(load(F01).store()));
    assert_eq!(s.policy(), &pim_core::MergeTable::new());
    assert_eq!(s.blocking_edge_types, load(F01).store().blocking_edge_types);
}

// ------------------------------------------------------ N-27, N-28, N-29

fn only(e: &DocumentError) -> &document::Diagnostic {
    let ds = e.diagnostics();
    assert_eq!(ds.len(), 1, "{e}");
    &ds[0]
}

/// Core apply errors located at the first failing declaration (C9.5),
/// with zero partial writes in a fresh destination.
#[test]
fn n27_n28_n29_core_errors_located_with_zero_partial_writes() {
    let cases = [
        (
            "invalid/blocking-cycle.edn",
            Code::Conflict,
            None,
            (7, 5),
            "b-needs-a",
        ),
        (
            "invalid/unknown-status.edn",
            Code::AppspecViolation,
            Some("unknown_status"),
            (4, 5),
            "research",
        ),
        (
            "invalid/missing-required-prop.edn",
            Code::AppspecViolation,
            Some("missing_required_prop"),
            (4, 5),
            "research",
        ),
    ];
    for (rel, code, rule, at, alias) in cases {
        let bytes = fixture(rel);
        // The document itself compiles; only the apply fails.
        pim_document::compile_definition(&bytes, &catalog()).unwrap();
        let mut dest: Option<Instance> = None;
        let e = instantiate_into(&mut dest, &bytes, &catalog(), &opts()).unwrap_err();
        let d = only(&e);
        assert_eq!(d.code, code, "{rel}: {d}");
        assert_eq!(d.rule.as_deref(), rule, "{rel}");
        assert_eq!(d.line_col(), Some(at), "{rel}");
        assert_eq!(d.alias.as_deref(), Some(alias), "{rel}");
        assert!(dest.is_none(), "{rel}: destination written");
        // Deterministic: the same diagnostic for the same replica, also via
        // instantiate; under another replica only the ids in the message
        // differ.
        let e2 = instantiate(&bytes, &catalog(), &opts()).unwrap_err();
        assert_eq!(only(&e2), d, "{rel}");
        let e3 = instantiate(&bytes, &catalog(), &InstantiateOptions::new(ACTOR)).unwrap_err();
        let d3 = only(&e3);
        assert_eq!(
            (d3.code, &d3.rule, d3.span, &d3.alias),
            (d.code, &d.rule, d.span, &d.alias)
        );
    }
}

// ----------------------------------------------------------------- N-39

/// N-39: `instantiate` refuses an `:instance` document with `role_mismatch`
/// @ 3:46, before the body; `resume` is a distinct operation, refusing a
/// `:definition` (and, since P3, validating an `:instance` strictly).
#[test]
fn n39_role_mismatch_and_resume_is_distinct() {
    let bytes = fixture("invalid/instance-role-to-instantiate.edn");
    let e = instantiate(&bytes, &catalog(), &opts()).unwrap_err();
    let d = only(&e);
    assert_eq!(d.code, Code::RoleMismatch);
    assert_eq!(d.line_col(), Some((3, 46)));
    let mut dest: Option<Instance> = None;
    instantiate_into(&mut dest, &bytes, &catalog(), &opts()).unwrap_err();
    assert!(dest.is_none());

    // P3: `resume` is real; this header-only instance lacks `:definition`.
    let ro = document::ResumeOptions::new(ACTOR);
    let e = resume(&bytes, &ro).unwrap_err();
    assert_eq!(only(&e).code, Code::MissingHeaderKey);
    let e = resume(&fixture(F01), &ro).unwrap_err();
    assert_eq!(only(&e).code, Code::RoleMismatch);
}

// ------------------------------------------------------ ambiguous alias

/// C4.3: generic writes can forge a `pim-alias:` label (B-8); the derived
/// map then reports `ambiguous_alias` instead of picking one.
#[test]
fn forged_alias_is_ambiguous() {
    let mut inst = load(F01);
    let create = node::NodeCommand::Create(node::CreateArgs {
        kind: "task".into(),
        props: vec![],
        prop_strs: vec!["title=forged".into()],
        labels: vec!["pim-alias:research".into()],
        by: None,
    });
    inst.dispatch(|cx| node::run_in(&create, cx)).unwrap();
    let e = inst.node_id("research").unwrap_err();
    assert_eq!(e.code(), "ambiguous_alias");
    assert_eq!(only(&e).alias.as_deref(), Some("research"));
    let amb = inst.aliases().ambiguous();
    assert_eq!(amb.len(), 1);
    assert_eq!(amb[0].code, Code::AmbiguousAlias);
    // Unaffected aliases still resolve.
    inst.node_id("decide").unwrap();
    // A tombstoned carrier is not live.
    let id = AliasMap::derive(inst.store(), &inst.ns()).unwrap().nodes["research"]
        .iter()
        .copied()
        .find(|id| inst.store().get(id).unwrap().props["title"] == "forged")
        .unwrap();
    let rm = node::NodeCommand::Rm(node::RmArgs {
        id: id.to_hex(),
        yes: true,
        by: None,
    });
    inst.dispatch(|cx| node::run_in(&rm, cx)).unwrap();
    assert_eq!(inst.node_id("research").unwrap(), inst.loaded().created[3]);
}

// ------------------------------------------------- in-memory dispatch (K-7)

#[test]
fn memory_backend_is_not_openable_by_uri() {
    let e = match open_uri(&StoreUri::Memory, "r", OpenMode::Create) {
        Err(e) => e,
        Ok(_) => panic!("memory opened by uri"),
    };
    assert_eq!(e.code(), "unsupported");
    assert!(StoreUri::parse("memory:x", Path::new("/")).is_err());
    let mut inst = load(F01);
    let n = inst
        .dispatch(|cx| {
            assert_eq!(cx.store_uri, "memory:");
            assert_eq!(cx.opened().backend(), "memory");
            assert!(matches!(cx.opened(), Opened::Memory(_)));
            Ok(with_journal_store!(cx.opened(), s => s.nodes(&Namespace::new(NS)).count()))
        })
        .unwrap();
    assert_eq!(n, 4);
}

// ------------------------------------------------- equivalence (P2 acceptance)

/// Plan P2 acceptance: the same issue plan written through an existing
/// non-EDN input path — `pim init --app issue` then the generic `node
/// create` / `edge add` verbs (as `pim node create --kind ... --prop
/// k=JSON --label ...` / `pim edge add FROM TO --type ... --prop ...`) on a
/// LadybugDB store — behaves the same as the EDN instance under the issue
/// app: kinds, props (stamps included), labels, edge types, directions and
/// props, and the ready-set evolution through `claim` / `close`. Birth ids
/// differ. Representational gap: the old path has no source aliases, so
/// the `pim-alias:` label and `pim-alias` edge prop carriers are excluded
/// from the comparison; nodes are matched by title.
#[cfg(feature = "ladybug")]
#[test]
fn equivalent_to_generic_verb_input_on_ladybug() {
    let dir = tempfile::tempdir().unwrap();
    let locator = GlobalArgs {
        store: Some("ladybug-memory:".into()),
        namespace: Some(NS.into()),
        actor: Some(ACTOR.into()),
        ..GlobalArgs::default()
    };
    let mut old = Context::open(&locator, dir.path(), OpenMode::Create).unwrap();
    init::run_in(
        &mut old,
        dir.path(),
        Some("issue"),
        &init::InitArgs::default(),
    )
    .unwrap();

    let mut create = |kind: &str, props: &[(&str, Value)], labels: &[&str]| -> String {
        let cmd = node::NodeCommand::Create(node::CreateArgs {
            kind: kind.into(),
            props: props.iter().map(|(k, v)| format!("{k}={v}")).collect(),
            prop_strs: vec![],
            labels: labels.iter().map(|l| l.to_string()).collect(),
            by: None,
        });
        let (v, _) = node::run_in(&cmd, &mut old).unwrap();
        v["node"]["id"].as_str().unwrap().to_string()
    };
    let choose = create(
        "epic",
        &[
            ("title", json!("Choose a storage engine")),
            (
                "objective",
                json!("Pick a storage engine for the event log, with cited evidence."),
            ),
            ("review_process", json!("planning-review")),
            (
                "criteria",
                json!([{"id": "c1", "text": "Decision cites the research report", "verified_by": ["decide"]}]),
            ),
        ],
        &[],
    );
    let e1 = create("epic", &[("title", json!("Decide"))], &[]);
    let research = create(
        "task",
        &[
            ("title", json!("Research candidate engines")),
            ("status", json!("open")),
            ("process", json!("research")),
            (
                "params",
                json!({"question": "Which embedded storage engines suit an append-heavy event log?", "min_sources": 3}),
            ),
        ],
        &[],
    );
    let decide = create(
        "task",
        &[
            ("title", json!("Write the decision record")),
            ("status", json!("open")),
            (
                "description",
                json!("Write a decision record grounded in the research report."),
            ),
            ("executor", json!({"kind": "agent", "role": "worker"})),
            (
                "checks",
                json!([{"argv": ["test", "-s", "{artifacts}/decision.md"]}]),
            ),
        ],
        &["priority:p1"],
    );
    let mut edge = |from: &str, to: &str, ty: &str, props: &[&str]| {
        let cmd = dag::EdgeCommand::Add(dag::EdgeAddArgs {
            from: from.into(),
            to: to.into(),
            ty: ty.into(),
            props: props.iter().map(|p| p.to_string()).collect(),
            to_namespace: None,
            by: None,
        });
        dag::run_edge_in(&cmd, &mut old).unwrap();
    };
    edge(&e1, &choose, "parent-child", &[]);
    edge(&research, &e1, "parent-child", &[]);
    edge(&decide, &e1, "parent-child", &[]);
    edge(
        &decide,
        &research,
        "blocks",
        &["reason=Decision must cite the research"],
    );

    // The EDN instance under the shipped default (the embedded catalog,
    // compiled from apps/issue.app.edn) is bound to the same app document as
    // `pim init --app issue`.
    let mut new = instantiate(&fixture(F01), &AppCatalog::embedded(), &opts()).unwrap();
    let shipped_hash = config::spec_hash(init::shipped("issue").unwrap());

    // Same app binding on both.
    let (a, b) = (
        old.resolve().unwrap(),
        new.dispatch(|cx| cx.resolve()).unwrap(),
    );
    assert_eq!(
        (a.app(), a.binding.as_ref().unwrap().hash.as_str()),
        (Some("issue"), shipped_hash.as_str())
    );
    assert_ne!(shipped_hash, ISSUE_HASH);
    assert_eq!(b.app(), a.app());
    assert_eq!(
        b.binding.as_ref().unwrap().hash,
        a.binding.as_ref().unwrap().hash
    );

    // Same id-free graph.
    let old_graph = with_store!(old.opened(), s => titled_graph(s));
    let new_graph = titled_graph(new.store());
    assert_eq!(old_graph, new_graph);
    assert_eq!(old_graph["nodes"].as_object().unwrap().len(), 4);
    assert_eq!(old_graph["edges"].as_array().unwrap().len(), 4);

    // Same ready-set evolution through the app's own commands, on both
    // backends (LadybugDB and memory) through the same dispatch.
    let r = "Research candidate engines";
    let d = "Write the decision record";
    let steps: [(&str, Option<&str>, &[&str]); 5] = [
        ("ready", None, &["Choose a storage engine", "Decide", r]),
        ("claim", Some(r), &["Choose a storage engine", "Decide"]),
        ("close", Some(r), &["Choose a storage engine", "Decide", d]),
        ("claim", Some(d), &["Choose a storage engine", "Decide"]),
        ("close", Some(d), &["Choose a storage engine", "Decide"]),
    ];
    let step = |cx: &mut Context, cmd: &str, target: Option<&str>, want: &[&str]| {
        if let Some(t) = target {
            let id = with_store!(cx.opened(), s => by_title(s, t));
            let args = BTreeMap::from([("id".to_string(), id)]);
            appcmd::run_command(cx, cmd, &args, None).unwrap();
        }
        assert_eq!(
            ready_titles(cx),
            strs(want),
            "{cmd} {target:?} on {}",
            cx.store_uri
        );
    };
    for (cmd, target, want) in steps {
        step(&mut old, cmd, target, want);
        new.dispatch(|cx| {
            step(cx, cmd, target, want);
            Ok(())
        })
        .unwrap();
    }
    // The claim set status and assignee the same way on both.
    let user = ns();
    let old_state = with_store!(old.opened(), s => {
        let n = pim_core::GraphRead::nodes_in(s, &user)
            .unwrap()
            .into_iter()
            .find(|n| n.props["title"] == d)
            .unwrap();
        (n.status.clone(), n.props.get("assignee").cloned())
    });
    let n = new
        .store()
        .nodes(&user)
        .find(|n| n.props["title"] == d)
        .unwrap();
    let new_state = (n.status.clone(), n.props.get("assignee").cloned());
    assert_eq!(old_state, ("closed".to_string(), Some(json!(ACTOR))));
    assert_eq!(new_state, old_state);
}

fn by_title<R: pim_core::GraphRead + ?Sized>(s: &R, title: &str) -> String {
    s.nodes_in(&ns())
        .unwrap()
        .into_iter()
        .find(|n| n.props["title"] == title)
        .unwrap()
        .id
        .to_hex()
}

fn ready_titles(cx: &mut Context) -> Vec<String> {
    let (v, _) = builtins::run_builtin(cx, "readiness", &BTreeMap::new()).unwrap();
    let ids: Vec<String> = v["ready"]
        .as_array()
        .unwrap()
        .iter()
        .map(|n| n["id"].as_str().unwrap().to_string())
        .collect();
    let mut titles: Vec<String> = with_store!(cx.opened(), s => ids
        .iter()
        .map(|id| {
            pim_core::GraphRead::node(s, &NodeId::parse(id).unwrap()).unwrap().unwrap().props["title"]
                .as_str()
                .unwrap()
                .to_string()
        })
        .collect());
    titles.sort();
    titles
}

/// Kinds, status, props, labels (minus alias carriers) by title; edges by
/// (type, from title, to title) with props minus the `pim-alias` carrier.
fn titled_graph<R: pim_core::GraphRead + ?Sized>(s: &R) -> Value {
    let title = |id: &NodeId| {
        s.node(id).unwrap().unwrap().props["title"]
            .as_str()
            .unwrap()
            .to_string()
    };
    let mut nodes = BTreeMap::new();
    let mut edges = Vec::new();
    for n in s.nodes_in(&ns()).unwrap() {
        let labels: BTreeSet<&String> = n
            .labels
            .iter()
            .filter(|l| !l.starts_with("pim-alias:"))
            .collect();
        nodes.insert(
            title(&n.id),
            json!({"kind": n.kind, "status": n.status, "props": n.props, "labels": labels}),
        );
        for e in s.outgoing(&n.id).unwrap() {
            let mut props = e.props.clone();
            props.remove("pim-alias");
            edges.push(json!([e.ty, title(&e.from), title(&e.to), props]));
        }
    }
    edges.sort_by_key(|e| e.to_string());
    json!({"nodes": nodes, "edges": edges})
}

// ------------------------------------------- correction 1: dispatch pinning

fn journal_snapshot(i: &Instance) -> (Vec<Iota>, pim_core::Projection, pim_core::Clock) {
    let s = i.store();
    let iotas = s
        .journal()
        .namespaces()
        .unwrap()
        .iter()
        .flat_map(|n| replay(s, n))
        .collect();
    (iotas, s.projection().clone(), s.clock().clone())
}

/// Replacing the handle inside a dispatch (with another memory store or a
/// LadybugDB store) is refused and rolled back; `store()` / `into_parts()`
/// keep working on the instance's own store (reviewer probe item 4).
#[cfg(feature = "ladybug")]
#[test]
fn dispatch_handle_swap_is_rolled_back() {
    let mut inst = load(F01);
    let before = journal_snapshot(&inst);
    let swaps: Vec<Box<dyn FnOnce() -> Opened>> = vec![
        Box::new(|| Opened::Memory(Store::new(MemoryJournal::new(), ReplicaId::new(REPLICA)))),
        Box::new(|| open_uri(&StoreUri::LadybugMemory, REPLICA, OpenMode::Create).unwrap()),
    ];
    for swap in swaps {
        let e = inst
            .dispatch(|cx| {
                cx.handle.opened = swap();
                Ok(())
            })
            .unwrap_err();
        assert_eq!(e.code(), "invalid_args", "{e}");
        assert_eq!(journal_snapshot(&inst), before);
        assert_eq!(
            inst.ready_aliases().unwrap(),
            strs(&["choose-engine", "e1", "research"])
        );
    }
    // A write made before the swap is rolled back too.
    let create = node::NodeCommand::Create(node::CreateArgs {
        kind: "task".into(),
        props: vec![],
        prop_strs: vec!["title=late".into()],
        labels: vec![],
        by: None,
    });
    inst.dispatch(|cx| {
        node::run_in(&create, cx)?;
        cx.handle.opened =
            Opened::Memory(Store::new(MemoryJournal::new(), ReplicaId::new(REPLICA)));
        Ok(())
    })
    .unwrap_err();
    assert_eq!(journal_snapshot(&inst), before);
    let (store, _) = inst.into_parts();
    assert_eq!(store.journal().len(), 15);
}

/// Changing the namespace (or app, raw, store) inside a dispatch is
/// refused and rolled back, and never redirects a later call (reviewer
/// probe item 4, `ready` after a namespace swap).
#[test]
fn dispatch_locator_change_is_rolled_back_and_repinned() {
    let mut inst = load(F01);
    let before = journal_snapshot(&inst);
    let changes: Vec<fn(&mut Context)> = vec![
        |cx| cx.locator.namespace = Some("elsewhere".into()),
        |cx| cx.locator.app = None,
        |cx| cx.locator.raw = true,
        |cx| cx.raw = true,
        |cx| cx.locator.store = Some("ladybug:/tmp/x".into()),
    ];
    for change in changes {
        let e = inst
            .dispatch(|cx| {
                change(cx);
                Ok(())
            })
            .unwrap_err();
        assert_eq!(e.code(), "invalid_args");
        assert_eq!(journal_snapshot(&inst), before);
        assert_eq!(
            inst.ready_aliases().unwrap(),
            strs(&["choose-engine", "e1", "research"])
        );
    }
    // Writing into another namespace by redirecting is rolled back.
    let create = node::NodeCommand::Create(node::CreateArgs {
        kind: "anything".into(),
        props: vec![],
        prop_strs: vec![],
        labels: vec![],
        by: None,
    });
    inst.dispatch(|cx| {
        cx.locator.namespace = Some("elsewhere".into());
        node::run_in(&create, cx).map(|_| ())
    })
    .unwrap_err();
    assert_eq!(journal_snapshot(&inst), before);
}

/// The spec is re-pinned at each entry by exact app hash: rebinding the
/// namespace to another app inside one dispatch makes the next dispatch
/// refuse instead of silently running the other app.
#[test]
fn dispatch_repins_app_hash() {
    let mut inst = load(F01);
    let guidance = include_str!("../../../apps/compat/guidance.toml");
    inst.dispatch(|cx| {
        cx.enter_config()?;
        let s = match cx.opened() {
            Opened::Memory(s) => s,
            _ => unreachable!(),
        };
        let imp = config::import_spec(s, guidance, None, Some(ACTOR))?;
        config::bind(s, NS, imp.node, Some(ACTOR))?;
        Ok(())
    })
    .unwrap();
    let e = inst.ready().unwrap_err();
    assert_eq!(e.code(), "invalid_args", "{e}");
    assert!(e.to_string().contains("not \"issue@"), "{e}");
}

// --------------------------------------- correction 1: one alias space

/// A node label equal to an edge alias makes both lookups ambiguous
/// (reviewer probe item 3: forged `pim-alias:membership-e1` node label).
#[test]
fn node_and_edge_share_one_alias_space() {
    let mut inst = load(F01);
    let edge = inst.edge_id("membership-e1").unwrap();
    let create = node::NodeCommand::Create(node::CreateArgs {
        kind: "task".into(),
        props: vec![],
        prop_strs: vec!["title=x".into()],
        labels: vec!["pim-alias:membership-e1".into()],
        by: None,
    });
    inst.dispatch(|cx| node::run_in(&create, cx)).unwrap();
    for e in [
        inst.node_id("membership-e1").unwrap_err(),
        inst.edge_id("membership-e1").unwrap_err(),
    ] {
        assert_eq!(e.code(), "ambiguous_alias");
        assert_eq!(only(&e).alias.as_deref(), Some("membership-e1"));
    }
    let amb = inst.aliases().ambiguous();
    assert_eq!(amb.len(), 1);
    assert_eq!(amb[0].alias.as_deref(), Some("membership-e1"));
    assert!(amb[0].message.contains("1 live node(s) and 1 live edge(s)"));
    // A node alias looked up as an edge (and vice versa) is unresolved,
    // not silently the other kind.
    assert_eq!(
        inst.edge_id("decide").unwrap_err().code(),
        "unresolved_reference"
    );
    assert_eq!(
        inst.node_id("decision-input").unwrap_err().code(),
        "unresolved_reference"
    );
    // The original edge is still there; only resolution is ambiguous.
    assert!(
        inst.aliases().edges["membership-e1"]
            .iter()
            .any(|e| e.id == edge)
    );
}

/// A forged parallel edge alias is ambiguous (reviewer probe item 1).
#[test]
fn forged_edge_alias_is_ambiguous() {
    let mut inst = load(F01);
    let e1 = inst.node_id("e1").unwrap().to_hex();
    let research = inst.node_id("research").unwrap().to_hex();
    let add = dag::EdgeCommand::Add(dag::EdgeAddArgs {
        from: e1,
        to: research,
        ty: "related".into(),
        props: vec!["pim-alias=decision-input".into()],
        to_namespace: None,
        by: None,
    });
    inst.dispatch(|cx| dag::run_edge_in(&add, cx)).unwrap();
    assert_eq!(
        inst.edge_id("decision-input").unwrap_err().code(),
        "ambiguous_alias"
    );
    assert_eq!(inst.aliases().ambiguous().len(), 1);
}

// ----------------------------------- correction 1: malformed edge carrier

/// A non-string `pim-alias` edge value is a malformed carrier: it carries
/// no alias, is listed in `AliasMap::malformed` and reported by
/// `AliasMap::diagnostics()` as `invalid_alias`; it is not ambiguity.
#[test]
fn non_string_edge_carrier_is_reported() {
    let mut inst = load(F01);
    let e1 = inst.node_id("e1").unwrap();
    let research = inst.node_id("research").unwrap();
    for (i, value) in ["7", "{\"a\":1}", "null"].iter().enumerate() {
        let add = dag::EdgeCommand::Add(dag::EdgeAddArgs {
            from: e1.to_hex(),
            to: research.to_hex(),
            ty: "related".into(),
            props: vec![format!("pim-alias={value}"), format!("n={i}")],
            to_namespace: None,
            by: None,
        });
        inst.dispatch(|cx| dag::run_edge_in(&add, cx)).unwrap();
    }
    let map = inst.aliases();
    assert_eq!(map.malformed.len(), 3);
    let mut values: Vec<String> = map.malformed.iter().map(|m| m.value.to_string()).collect();
    values.sort();
    assert_eq!(values, strs(&["7", "null", "{\"a\":1}"]));
    assert!(
        map.malformed
            .iter()
            .all(|m| m.edge.from == e1 && m.edge.to == research)
    );
    assert!(map.ambiguous().is_empty());
    assert_eq!(map.edges.len(), 4, "malformed carriers add no alias");
    let diags = map.diagnostics();
    assert_eq!(diags.len(), 3);
    assert!(
        diags
            .iter()
            .all(|d| d.code == Code::InvalidAlias && d.alias.is_none())
    );
    assert!(diags[0].message.contains("non-string `pim-alias`"));
    // A clean instance reports nothing.
    assert!(load(F01).aliases().diagnostics().is_empty());
}
