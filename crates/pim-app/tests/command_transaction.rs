//! Complete-command transactions at the application layer
//! (`Context::transact`): every store write of one command — several
//! `apply` calls, `_config` updates (app import, namespace, settings,
//! binding) and user-namespace writes — commits together or not at all.
//! Checked against the store's committed original events and through a
//! second client session on the same LadybugDB store (it reads committed
//! state only). Durable reopen of persistent stores is covered by
//! `ladybug_documents` and the CLI suites.

// Every test here runs on a LadybugDB store or its owner.
#![cfg(feature = "ladybug")]

use std::path::Path;

use pim_app::node::{CreateArgs, NodeCommand};
use pim_app::store::{OpenMode, Opened};
use pim_app::{Context, StoreLocator, open};
use pim_core::{Error, GraphRead, Namespace};

fn locator() -> StoreLocator {
    StoreLocator {
        store: Some("ladybug-memory:".into()),
        namespace: Some("work".into()),
        actor: Some("tester".into()),
        ..StoreLocator::default()
    }
}

fn new_store(dir: &Path) -> Context {
    open(&locator(), dir, OpenMode::Create).unwrap()
}

fn create(kind: &str, title: &str) -> NodeCommand {
    NodeCommand::Create(CreateArgs {
        kind: kind.into(),
        props: vec![],
        prop_strs: vec![format!("title={title}")],
        labels: vec![],
        by: None,
    })
}

/// Committed original events of the store (not the command's pending
/// writes).
fn journal_len(cx: &Context) -> usize {
    match &cx.handle.opened {
        Opened::Ladybug(l) => l.store().export().unwrap().events().len(),
        _ => panic!("expected an in-process LadybugDB store"),
    }
}

fn titles(cx: &Context, ns: &str) -> Vec<String> {
    let nodes =
        pim_app::with_store!(&cx.handle.opened, s => s.nodes_in(&Namespace::new(ns))).unwrap();
    let mut t: Vec<String> = nodes
        .iter()
        .filter_map(|n| {
            n.props
                .get("title")
                .and_then(|v| v.as_str())
                .map(String::from)
        })
        .collect();
    t.sort();
    t
}

/// A fresh client session on the same store: committed state only.
fn reopen(cx: &Context) -> Context {
    cx.new_session("fresh", Some("tester".into())).unwrap()
}

#[test]
fn real_multi_stage_init_commits_all_config_and_namespace_writes() {
    let dir = tempfile::tempdir().unwrap();
    let mut cx = new_store(dir.path());
    assert_eq!(journal_len(&cx), 0);
    // `init` imports the spec, records the namespace, settings and binding:
    // several `_config` applies in one command.
    pim_app::init::run_in(&mut cx, dir.path(), Some("issue"), &Default::default()).unwrap();
    assert!(
        !cx.handle.opened.in_transaction(),
        "command closed its transaction"
    );
    let after_init = journal_len(&cx);
    assert!(
        after_init >= 3,
        "init wrote spec, namespace and binding ({after_init})"
    );

    // A fresh handle sees the binding: everything was committed.
    let mut fresh = reopen(&cx);
    let resolved = fresh.enter_user().unwrap().clone();
    assert_eq!(resolved.app(), Some("issue"));
    let (v, _) = pim_app::node::run_in(&create("task", "t1"), &mut fresh).unwrap();
    assert_eq!(v["app"], "issue");
    assert_eq!(journal_len(&cx), after_init + 1);
}

#[test]
fn failure_after_earlier_stages_rolls_back_config_and_user_writes() {
    let dir = tempfile::tempdir().unwrap();
    let mut cx = new_store(dir.path());
    pim_app::node::run_in(&create("anything", "seed"), &mut cx).unwrap();
    let before = journal_len(&cx);
    assert_eq!(before, 1);

    // One composite command: init (config stages) + a user write, then a
    // refusal from a later stage (the newly bound app has no `anything`).
    let err = cx
        .transact(|cx| {
            pim_app::init::run_in(cx, dir.path(), Some("issue"), &Default::default())?;
            pim_app::node::run_in(&create("task", "inside"), cx)?;
            assert_eq!(cx.resolved.as_ref().unwrap().app(), Some("issue"));
            pim_app::node::run_in(&create("anything", "refused"), cx)?;
            Ok(())
        })
        .unwrap_err();
    assert_eq!(err.code(), "appspec_violation");
    assert!(!cx.handle.opened.in_transaction());

    // Nothing from any stage is durable or visible; the cached `_config`
    // view was re-folded from committed state.
    assert_eq!(journal_len(&cx), before);
    assert_eq!(titles(&cx, "work"), vec!["seed"]);
    assert!(cx.view.bindings.is_empty());
    assert!(cx.view.specs.is_empty());
    let mut fresh = reopen(&cx);
    assert_eq!(fresh.enter_user().unwrap().app(), None);
    assert_eq!(titles(&fresh, "work"), vec!["seed"]);

    // The same handle keeps working in generic mode afterwards.
    pim_app::node::run_in(&create("anything", "after"), &mut cx).unwrap();
    assert_eq!(journal_len(&cx), before + 1);
}

#[test]
fn non_store_error_in_a_command_rolls_back_its_writes() {
    let dir = tempfile::tempdir().unwrap();
    let mut cx = new_store(dir.path());
    let err = cx
        .transact(|cx| {
            pim_app::node::run_in(&create("anything", "a"), cx)?;
            pim_app::node::run_in(&create("anything", "b"), cx)?;
            Err::<(), _>(Error::InvalidArgs("caller refused after writing".into()))
        })
        .unwrap_err();
    assert_eq!(err.code(), "invalid_args");
    assert_eq!(journal_len(&cx), 0);
    assert!(titles(&cx, "work").is_empty());
}

#[test]
fn nested_command_failure_keeps_outer_command_writes() {
    let dir = tempfile::tempdir().unwrap();
    let mut cx = new_store(dir.path());
    cx.transact(|cx| {
        pim_app::node::run_in(&create("anything", "outer"), cx)?;
        // A nested verb that fails runs under a savepoint: only it rolls back.
        let inner = pim_app::node::run_in(
            &NodeCommand::Create(CreateArgs {
                kind: String::new(),
                props: vec![],
                prop_strs: vec![],
                labels: vec![],
                by: None,
            }),
            cx,
        );
        assert_eq!(inner.unwrap_err().code(), "invalid_args");
        // Reads inside the command see its own uncommitted writes.
        assert_eq!(titles(cx, "work"), vec!["outer"]);
        assert_eq!(journal_len(cx), 0, "nothing durable before commit");
        pim_app::node::run_in(&create("anything", "second"), cx)?;
        Ok(())
    })
    .unwrap();
    assert_eq!(journal_len(&cx), 2);
    assert_eq!(titles(&reopen(&cx), "work"), vec!["outer", "second"]);
}
