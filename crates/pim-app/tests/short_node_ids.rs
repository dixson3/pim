//! Deterministic ADR 0002 collision fixtures. Journal replay deliberately uses
//! synthetic IDs: no hash brute force and no changes to production ID generation.
use std::collections::BTreeMap;

use pim_app::store::{NodeIds, Opened, find_node, with_journal_store};
use pim_app::{StoreLocator, appcmd, builtins, context::Context, dag, node, ref_cmd};
use pim_core::{
    Iota, Journal, MemoryJournal, Mutation, Namespace, NodeId, Op, Props, ReplicaId, Store,
};
use serde_json::json;

fn id(prefix: &str) -> NodeId {
    NodeId::parse(&format!("{prefix:0<64}")).unwrap()
}

fn seed(journal: &mut impl Journal, ns: &str, ids: &[(NodeId, &str)]) {
    let ns = Namespace::new(ns);
    for (i, (id, kind)) in ids.iter().enumerate() {
        let mut props = Props::from([("title".into(), json!(format!("node {i}")))]);
        if *kind == "gate" {
            props.insert("gate".into(), json!({"composition": {"mode":"all"}, "conditions": [{"id":"approve", "kind":"human"}]}));
        }
        journal
            .append(
                &ns,
                &[Iota {
                    lamport: i as u64 + 1,
                    replica: ReplicaId::new("fixture"),
                    at: i as i64,
                    ns: ns.clone(),
                    target: *id,
                    by: None,
                    op: Op::Create {
                        kind: (*kind).into(),
                        props,
                    },
                }],
            )
            .unwrap();
    }
}

fn fixture() -> (tempfile::TempDir, Context, NodeId, NodeId, NodeId) {
    let dir = tempfile::tempdir().unwrap();
    let mut journal = MemoryJournal::new();
    let (a, b, c) = (
        id("abcdef012345a"),
        id("abcdef012345b"),
        id("abcdef012345c"),
    );
    seed(&mut journal, "work", &[(a, "task"), (b, "gate")]);
    seed(&mut journal, "other", &[(c, "task")]);
    let cx = reopen(journal, dir.path());
    (dir, cx, a, b, c)
}

/// The one-shot CLI context ([`pim_app::config::Ctx`]) over `cx`'s store.
fn into_ctx(cx: Context) -> pim_app::config::Ctx {
    pim_app::config::Ctx {
        handle: cx.handle,
        view: cx.view,
    }
}

/// The committed journal of a memory store.
fn journal_of(opened: &Opened) -> MemoryJournal {
    match opened {
        Opened::Memory(s) => s.journal().clone(),
        _ => panic!("expected a memory store"),
    }
}

/// Cold-fold `journal` into a fresh memory-store context.
fn reopen(journal: MemoryJournal, cwd: &std::path::Path) -> Context {
    let locator = StoreLocator {
        namespace: Some("work".into()),
        actor: Some("tester".into()),
        ..Default::default()
    };
    let store = Store::open(journal, ReplicaId::new("local")).unwrap();
    Context::in_memory(store, &locator, cwd).unwrap()
}

#[test]
fn resolver_minimum_ambiguity_case_and_namespace() {
    let (_dir, cx, a, b, c) = fixture();
    with_journal_store!(&cx.handle.opened, s => {
        let ns = Namespace::new("work");
        for raw in ["", "a", "abcdef01234", "abcdef01234z", &"a".repeat(65)] {
            assert_eq!(find_node(s, &ns, raw).unwrap_err().code(), "invalid_args", "{raw}");
        }
        let err = find_node(s, &ns, "abcdef012345").unwrap_err();
        assert_eq!(err.code(), "invalid_args");
        assert!(err.to_string().contains("ambiguous"));
        for n in [a, b] {
            for len in 13..=64 {
                assert_eq!(find_node(s, &ns, &n.to_hex()[..len]).unwrap(), n);
            }
        }
        assert_eq!(find_node(s, &ns, " ABCDEF012345A ").unwrap(), a);
        assert_eq!(find_node(s, &ns, "ffffffffffff").unwrap_err().code(), "not_found");
        assert_eq!(find_node(s, &ns, &c.to_hex()).unwrap_err().code(), "not_found");
        assert_eq!(find_node(s, &Namespace::new("other"), "abcdef012345").unwrap(), c);
    });
}

#[test]
fn shortest_prefixes_include_closed_nodes_but_not_tombstones_or_other_namespaces() {
    let (_dir, mut cx, a, b, c) = fixture();
    with_journal_store!(&mut cx.handle.opened, s => {
        let ns = Namespace::new("work");
        s.apply(&ns, vec![Mutation::on(b, Op::Close { reason: None })]).unwrap();
        let ids = NodeIds::new(s).unwrap();
        assert_eq!(ids.display(&a), "abcdef012345a");
        assert_eq!(ids.display(&b), "abcdef012345b");
        assert_eq!(ids.display(&c), "abcdef012345");
        s.apply(&ns, vec![Mutation::on(b, Op::Tombstone)]).unwrap();
        let ids = NodeIds::new(s).unwrap();
        assert_eq!(ids.display(&a), "abcdef012345");
        assert_eq!(ids.display(&b), b.to_hex());
        assert_eq!(find_node(s, &ns, &ids.display(&a)).unwrap(), a);
        assert_eq!(find_node(s, &ns, &ids.display(&b)).unwrap(), b);
    });
}

#[test]
fn neighboring_prefixes_extend_independently_up_to_full_hex_and_preview_ids() {
    let mut journal = pim_core::MemoryJournal::new();
    let a = id("abcdef01234500");
    let b = id("abcdef01234501");
    let c = id("abcdef0123451");
    let d = NodeId::parse(&format!("{}1", &a.to_hex()[..63])).unwrap();
    seed(
        &mut journal,
        "work",
        &[(a, "task"), (b, "task"), (c, "task")],
    );
    let store = Store::open(journal, ReplicaId::new("test")).unwrap();
    let ids = NodeIds::new(&store).unwrap();
    assert_eq!(ids.display(&a).len(), 14);
    assert_eq!(ids.display(&b).len(), 14);
    assert_eq!(ids.display(&c).len(), 13);
    let preview = NodeIds::with_planned(&store, &Namespace::new("work"), [a, d]).unwrap();
    assert_eq!(preview.display(&a), a.to_hex());
    assert_eq!(preview.display(&d), d.to_hex());
    assert_eq!(preview.display(&b).len(), 14);
    assert_eq!(preview.display(&c).len(), 13);
    assert_eq!(a.short().len(), 12);
    assert_eq!(serde_json::to_value(a).unwrap(), a.to_hex());
}

#[test]
fn node_filtered_list_show_update_and_deleted_output_preserve_full_json() {
    let (_dir, mut cx, a, b, _) = fixture();
    let (v, human) = node::run_in(
        &node::NodeCommand::List(node::ListArgs {
            kind: Some("task".into()),
            limit: Some(1),
            ..Default::default()
        }),
        &mut cx,
    )
    .unwrap();
    assert_eq!(v["nodes"][0]["id"], a.to_hex());
    assert_eq!(v["count"], 1);
    assert!(human.contains("abcdef012345a"), "{human}");
    assert!(!human.contains("abcdef012345b"));
    let (before, shown) = node::run_in(
        &node::NodeCommand::Show(node::ShowArgs { id: a.to_hex() }),
        &mut cx,
    )
    .unwrap();
    assert!(shown.starts_with("abcdef012345a "));
    let update: node::UpdateArgs =
        serde_json::from_value(json!({"id": "abcdef012345a", "set": ["title=updated"]})).unwrap();
    let (after, human) = node::run_in(&node::NodeCommand::Update(update), &mut cx).unwrap();
    assert_eq!(before["node"]["id"], after["node"]["id"]);
    assert!(human.starts_with("updated abcdef012345a "));
    let (v, human) = node::run_in(
        &node::NodeCommand::Rm(node::RmArgs {
            id: b.to_hex(),
            yes: true,
            by: None,
        }),
        &mut cx,
    )
    .unwrap();
    assert_eq!(v["node"]["id"], b.to_hex());
    assert!(human.contains(&b.to_hex()));
}

#[test]
fn dag_labels_comments_and_refs_render_collision_safe_endpoints() {
    let (_dir, mut cx, a, _b, c) = fixture();
    let (v, human) = dag::run_edge_in(
        &dag::EdgeCommand::Add(dag::EdgeAddArgs {
            from: a.to_hex(),
            to: c.to_hex(),
            ty: "relates".into(),
            props: vec![],
            to_namespace: Some("other".into()),
            by: None,
        }),
        &mut cx,
    )
    .unwrap();
    assert!(
        human.contains("abcdef012345a -> abcdef012345 (relates)"),
        "{human}"
    );
    assert_eq!(v["edge"]["from"], a.to_hex());
    assert_eq!(v["edge"]["to"], c.to_hex());
    let (_, shown) = node::run_in(
        &node::NodeCommand::Show(node::ShowArgs { id: a.to_hex() }),
        &mut cx,
    )
    .unwrap();
    assert!(shown.contains("-> abcdef012345 (relates)"), "{shown}");
    for incoming in [false, true] {
        cx.locator.namespace = Some(if incoming { "other" } else { "work" }.into());
        let (_, human) = dag::run_edge_in(
            &dag::EdgeCommand::List(dag::EdgeListArgs {
                id: if incoming { c } else { a }.to_hex(),
                incoming,
            }),
            &mut cx,
        )
        .unwrap();
        assert!(
            human.contains("abcdef012345a -> abcdef012345 (relates)"),
            "{human}"
        );
    }
    // Reverse the namespaces: the target, not the source, now needs extension.
    let (_, human) = dag::run_edge_in(
        &dag::EdgeCommand::Add(dag::EdgeAddArgs {
            from: c.to_hex(),
            to: a.to_hex(),
            ty: "relates".into(),
            props: vec![],
            to_namespace: Some("work".into()),
            by: None,
        }),
        &mut cx,
    )
    .unwrap();
    assert!(
        human.contains("abcdef012345 -> abcdef012345a (relates)"),
        "{human}"
    );
    cx.locator.namespace = Some("work".into());
    let (_, human) = dag::run_label_in(
        &dag::LabelCommand::Add(dag::LabelAddArgs {
            id: a.to_hex(),
            label: "test".into(),
            by: None,
        }),
        &mut cx,
    )
    .unwrap();
    assert!(human.starts_with("labelled abcdef012345a "));
    let (_, human) = dag::run_comment_in(
        &dag::CommentArgs {
            id: a.to_hex(),
            text: "hello".into(),
            by: None,
        },
        &mut cx,
    )
    .unwrap();
    assert!(human.starts_with("commented on abcdef012345a "));
    let (v, human) = ref_cmd::run_in(
        &ref_cmd::RefCommand::Add(ref_cmd::AddArgs {
            node: a.to_hex(),
            kind: "url".into(),
            target: "https://example.test".into(),
            role: None,
            by: None,
        }),
        &mut cx,
    )
    .unwrap();
    assert_eq!(v["node"], a.to_hex());
    assert!(human.contains("to abcdef012345a\n"));
    assert!(human.contains("on abcdef012345a [memory]"), "{human}");
}

#[test]
fn app_commands_readiness_and_gates_share_the_namespace_index() {
    let (dir, mut cx, a, b, _) = fixture();
    pim_app::init::run_in(&mut cx, dir.path(), Some("issue"), &Default::default()).unwrap();
    // A list template (the bundled issue app currently exposes no such row).
    let spec_file = dir.path().join("issue.toml");
    let text = include_str!("../../../apps/compat/issue.toml");
    std::fs::write(&spec_file, format!("{text}\n[[commands]]\nname = 'scan'\n[commands.list]\n[commands.list.filter]\nkind = 'task'\n")).unwrap();
    pim_app::app::run_in(
        &pim_app::app::AppCommand::Import(pim_app::app::ImportArgs {
            file: spec_file,
            name: None,
            by: None,
        }),
        &mut cx,
    )
    .unwrap();
    pim_app::app::run_in(
        &pim_app::app::AppCommand::Bind(pim_app::app::BindArgs {
            ns: "work".into(),
            app: "issue".into(),
            force: false,
            by: None,
        }),
        &mut cx,
    )
    .unwrap();
    let (v, human) = appcmd::run_command(&mut cx, "scan", &BTreeMap::new(), None).unwrap();
    assert!(
        v["nodes"]
            .as_array()
            .unwrap()
            .iter()
            .any(|n| n["id"] == a.to_hex())
    );
    assert!(human.contains("abcdef012345a"));
    let (_, human) = builtins::readiness::run(&mut cx, true).unwrap();
    assert!(human.contains("abcdef012345a"), "{human}");
    dag::run_edge_in(
        &dag::EdgeCommand::Add(dag::EdgeAddArgs {
            from: a.to_hex(),
            to: b.to_hex(),
            ty: "blocks".into(),
            props: vec![],
            to_namespace: None,
            by: None,
        }),
        &mut cx,
    )
    .unwrap();
    let (v, human) = builtins::readiness::run(&mut cx, true).unwrap();
    assert_eq!(v["blocked"][0]["blockers"][0]["node"], b.to_hex());
    assert!(human.contains("abcdef012345b via blocks"), "{human}");
    let (_, human) = appcmd::run_command(
        &mut cx,
        "claim",
        &BTreeMap::from([("id".into(), "abcdef012345a".into())]),
        None,
    )
    .unwrap();
    assert!(human.contains("abcdef012345a"));
    let (v, human) = builtins::gate_show::run(&mut cx, "abcdef012345b").unwrap();
    assert_eq!(v["gate"], b.to_hex());
    assert!(human.starts_with("gate abcdef012345b:"));
    let (v, human) = builtins::gate_resolve::run(
        &mut cx,
        &builtins::gate_resolve::ResolveOpts {
            gate: "abcdef012345b".into(),
            ..Default::default()
        },
    )
    .unwrap();
    assert_eq!(v["gate"], b.to_hex());
    assert!(human.starts_with("gate abcdef012345b:"));
}

#[test]
fn create_builds_display_index_after_the_new_node_exists() {
    let (dir, mut cx, _, _, _) = fixture();
    let ns = Namespace::new("work");
    let mut create = Mutation::create("task", Props::from([("title".into(), json!("new"))]));
    create.by = Some(pim_core::ActorId::new("tester"));
    let predicted =
        with_journal_store!(&cx.handle.opened, s => s.predict_create_ids(&ns, &[create])).unwrap()
            [0];
    let mut bytes = *predicted.as_bytes();
    bytes[6] ^= 0x10; // Share exactly 12 hex characters with the predicted node.
    let sibling = NodeId::from_bytes(bytes);
    // Adding an older synthetic create does not advance the existing maximum
    // Lamport timestamp, so a cold reopen retains the same prediction.
    let mut journal = journal_of(&cx.handle.opened);
    journal
        .append(
            &ns,
            &[Iota {
                lamport: 1,
                replica: ReplicaId::new("collision"),
                at: 0,
                ns: ns.clone(),
                target: sibling,
                by: None,
                op: Op::Create {
                    kind: "task".into(),
                    props: Props::new(),
                },
            }],
        )
        .unwrap();
    cx = reopen(journal, dir.path());
    let (value, human) = node::run_in(
        &node::NodeCommand::Create(node::CreateArgs {
            kind: "task".into(),
            props: vec!["title=new".into()],
            prop_strs: vec![],
            labels: vec![],
            by: None,
        }),
        &mut cx,
    )
    .unwrap();
    assert_eq!(value["node"]["id"], predicted.to_hex());
    assert!(
        human.starts_with(&format!("created {} ", &predicted.to_hex()[..13])),
        "{human}"
    );
    with_journal_store!(&cx.handle.opened, s => {
        let ids = NodeIds::new(s).unwrap();
        assert_eq!(ids.display(&sibling).len(), 13);
        assert_eq!(find_node(s, &ns, &ids.display(&predicted)).unwrap(), predicted);
    });
}

#[test]
fn formula_preview_and_pour_render_ids_and_accept_extended_attach_prefix() {
    use pim_app::formula::{FormulaArgs, FormulaCommand, PourArgs};
    let (dir, cx, a, _, _) = fixture();
    let locator = cx.locator.clone();
    let ctx = std::cell::RefCell::new(into_ctx(cx));
    let path = dir.path().join("demo.formula.toml");
    std::fs::write(
        &path,
        "formula = 'demo'\n[[steps]]\nid = 'step'\ntitle = 'Work'\n",
    )
    .unwrap();
    let run = |dry_run| {
        pim_app::formula::run_with(
            &FormulaArgs {
                command: FormulaCommand::Pour(PourArgs {
                    formula: path.to_string_lossy().into_owned(),
                    vars: vec![],
                    actor: None,
                    attach_to: Some("abcdef012345a".into()),
                    root_kind: "epic".into(),
                    dry_run,
                }),
            },
            &locator,
            &mut ctx.borrow_mut(),
        )
        .unwrap()
    };
    let (preview, preview_human) = run(true);
    let (actual, human) = run(false);
    assert_eq!(preview, actual);
    assert_eq!(preview_human.replacen("would create", "created", 1), human);
    let reopened = reopen(journal_of(&ctx.borrow().handle.opened), dir.path());
    with_journal_store!(&reopened.handle.opened, s => {
        let ids = NodeIds::new(s).unwrap();
        for (name, value) in actual["id_mapping"].as_object().unwrap() {
            let full = value.as_str().unwrap();
            assert_eq!(full.len(), 64);
            let id = NodeId::parse(full).unwrap();
            assert!(human.contains(&format!("{name} -> {}", ids.display(&id))));
            assert_eq!(find_node(s, &Namespace::new("work"), &ids.display(&id)).unwrap(), id);
        }
        let root = NodeId::parse(actual["new_epic_id"].as_str().unwrap()).unwrap();
        assert!(s.get(&root).unwrap().edges_out.iter().any(|e| e.to == a));
    });
}

#[test]
fn formula_full_id_attachment_preserves_cross_namespace_behavior() {
    use pim_app::formula::{FormulaArgs, FormulaCommand, PourArgs};
    let (dir, cx, _, _, target) = fixture();
    let locator = cx.locator.clone();
    let mut ctx = into_ctx(cx);
    let path = dir.path().join("cross.formula.toml");
    std::fs::write(
        &path,
        "formula = 'cross'\n[[steps]]\nid = 'step'\ntitle = 'Work'\n",
    )
    .unwrap();
    let mut results = Vec::new();
    for dry_run in [true, false] {
        let (data, _) = pim_app::formula::run_with(
            &FormulaArgs {
                command: FormulaCommand::Pour(PourArgs {
                    formula: path.to_string_lossy().into_owned(),
                    vars: vec![],
                    actor: None,
                    attach_to: Some(target.to_hex()),
                    root_kind: "epic".into(),
                    dry_run,
                }),
            },
            &locator,
            &mut ctx,
        )
        .unwrap();
        results.push(data);
    }
    assert_eq!(results[0], results[1]);
    let reopened = reopen(journal_of(&ctx.handle.opened), dir.path());
    with_journal_store!(&reopened.handle.opened, s => {
        let root = NodeId::parse(results[1]["new_epic_id"].as_str().unwrap()).unwrap();
        assert_eq!(s.get(&root).unwrap().ns, Namespace::new("work"));
        assert_eq!(s.get(&target).unwrap().ns, Namespace::new("other"));
        assert!(s.get(&root).unwrap().edges_out.iter().any(|e| e.to == target));
    });
}
